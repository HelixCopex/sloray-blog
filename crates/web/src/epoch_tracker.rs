//! 本地内容纪元：把「这次请求要不要回源」变成一次原子读。
//!
//! 缓存命中时只剩一次内存读，这是首页从「六次数据库往返」变成「零次」的关键。
//! 正确性来自两件事：
//!
//! 1. 纪元由数据库触发器维护（见迁移 `content_epoch`），任何实例的写入都会改变它。
//! 2. 触发器在同一事务里 `NOTIFY sloray_content`，提交时才投递。本模块持有一条
//!    独立监听连接，收到通知就把新纪元写进原子变量。
//!
//! 监听断开时**必须降级**：把纪元标记为未知，让每个请求直接查数据库。
//! 宁可慢，也不能因为一条断掉的连接把过期页面一直发出去。
//!
//! 数据库地址在运行中被改写（setup 向导、`/admin/settings`）时同样降级：
//! 旧连接上的纪元对新数据库毫无意义，`reconfigure` 会断开重连并清空本地值。
//! 这里刻意不做定时轮询：`NOTIFY` 在连接存活时是可靠的，而断线后我们已经退回
//! 「每请求查一次」，没有第三种状态需要兜底。
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI64, Ordering},
    },
    time::Duration,
};

use sea_orm::sqlx::{pool::PoolOptions as PgPoolOptions, postgres::PgListener};
use sloray_content::epoch;
use tokio::sync::watch;

/// `0` means "unknown". The database starts its counter at 1, so a real epoch is
/// always positive and the sentinel can never collide with a valid value.
const UNKNOWN: i64 = 0;

/// How long a listener without a database URL waits before looking again.
const RECONNECT_DELAY: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(crate) struct EpochTracker {
    local: Arc<AtomicI64>,
    /// Whether the listener currently holds a live connection.
    live: Arc<AtomicBool>,
    /// The database to listen on; rewritten by [`Self::reconfigure`].
    url: Arc<tokio::sync::RwLock<Option<String>>>,
    /// Bumped to force a reconnect (the current connection is to a stale URL).
    generation: Arc<watch::Sender<u64>>,
}

impl EpochTracker {
    pub(crate) fn new() -> Self {
        let (generation, _) = watch::channel(0);
        Self {
            local: Arc::new(AtomicI64::new(UNKNOWN)),
            live: Arc::new(AtomicBool::new(false)),
            url: Arc::new(tokio::sync::RwLock::new(None)),
            generation: Arc::new(generation),
        }
    }

    /// The epoch to key a cache lookup with, or `None` when it cannot be known.
    ///
    /// A live listener answers from memory. Otherwise the caller's database
    /// handle is used for one cheap single-row read; if even that fails the
    /// caller must bypass the cache entirely.
    pub(crate) async fn current(&self, db: Option<&sea_orm::DatabaseConnection>) -> Option<i64> {
        if self.live.load(Ordering::Acquire) {
            let local = self.local.load(Ordering::Acquire);
            if local != UNKNOWN {
                return Some(local);
            }
        }
        let epoch = epoch::read(db?).await.ok().flatten()?;
        // Do not promote a value read without a listener into the local slot:
        // nothing would invalidate it afterwards.
        Some(epoch)
    }

    /// Record an epoch read after a successful write by *this* process.
    ///
    /// `NOTIFY` is delivered asynchronously: the write transaction can commit
    /// and the HTTP handler return before the listener task drains the
    /// notification. Without this, the very next read on the same instance can
    /// still see the old epoch and serve pre-write cached HTML. Promoting the
    /// value we just read from Postgres is safe while the listener is live:
    /// every later write still produces a notification with a higher epoch.
    pub(crate) fn observe(&self, epoch: i64) {
        if epoch > 0 && self.live.load(Ordering::Acquire) {
            self.local.fetch_max(epoch, Ordering::AcqRel);
        }
    }

    /// Point the listener at a new database and forget every local value.
    ///
    /// Called by `AppState::refresh` whenever the configured URL changes. The
    /// running listener notices the generation bump, drops its connection and
    /// reconnects to the new URL; until it has re-seeded, `current` falls back
    /// to a direct read against the caller's (new) database handle.
    pub(crate) async fn reconfigure(&self, url: Option<String>) {
        let mut current_url = self.url.write().await;
        *current_url = url;
        self.generation.send_modify(|generation| {
            *generation = generation.wrapping_add(1);
            self.live.store(false, Ordering::Release);
            self.local.store(UNKNOWN, Ordering::Release);
        });
    }

    /// Spawn the reconnect loop. One task per process, started at boot; it also
    /// covers "setup finished and a database appeared" by watching the URL slot.
    pub(crate) fn spawn(self: &Arc<Self>) {
        let tracker = Arc::clone(self);
        let mut generation = self.generation.subscribe();
        tokio::spawn(async move {
            loop {
                let reconfigured = Self::listen(&tracker, &mut generation).await.is_ok();
                // Dropping to unknown makes every request read the epoch from
                // Postgres until the listener is back.
                tracker.live.store(false, Ordering::Release);
                tracker.local.store(UNKNOWN, Ordering::Release);
                if reconfigured {
                    continue;
                }
                tokio::select! {
                    _ = tokio::time::sleep(RECONNECT_DELAY) => {}
                    _ = generation.changed() => {}
                }
            }
        });
    }

    /// Connect once and pump notifications until the generation changes.
    async fn listen(
        tracker: &Arc<Self>,
        generation: &mut watch::Receiver<u64>,
    ) -> Result<(), anyhow::Error> {
        let (url, version) = {
            let guard = tracker.url.read().await;
            (guard.clone(), *generation.borrow_and_update())
        };
        let Some(url) = url else {
            // No database yet (setup mode). Wait for the next generation bump.
            generation.changed().await?;
            return Ok(());
        };
        // Exactly one connection: a `PgListener` holds its connection for the whole
        // session, so a default pool would reserve a second idle connection per
        // instance for nothing and eat into the server's connection budget.
        let pool = PgPoolOptions::new()
            .min_connections(1)
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect(&url)
            .await?;
        let mut listener = PgListener::connect_with(&pool).await?;
        listener.eager_reconnect(false);
        listener.listen("sloray_content").await?;
        // Seed from the database so the first cached page is keyed correctly;
        // any write between this read and the first notification bumps the epoch
        // again and produces a notification we will receive.
        let seeded: i64 = sea_orm::sqlx::query_scalar("SELECT epoch FROM content_epoch")
            .fetch_one(&mut listener)
            .await?;
        {
            let active = generation.borrow();
            if *active != version {
                return Ok(());
            }
            tracker.local.store(seeded, Ordering::Release);
            tracker.live.store(true, Ordering::Release);
        }
        tracing::debug!(epoch = seeded, "内容纪元监听已就绪");
        loop {
            tokio::select! {
                notification = listener.try_recv() => {
                    let notification = notification?.ok_or_else(|| anyhow::anyhow!("epoch listener disconnected"))?;
                    let active = generation.borrow();
                    if *active != version { return Ok(()); }
                    match notification.payload().trim().parse::<i64>() {
                        Ok(epoch) if epoch > 0 => {
                            tracker.local.fetch_max(epoch, Ordering::AcqRel);
                        }
                        _ => {
                            // An unparseable payload still means "something changed";
                            // fall back to a direct read for the next request.
                            anyhow::bail!("invalid epoch notification");
                        }
                    }
                }
                _ = generation.changed() => {
                    // The URL moved: this connection can no longer be trusted.
                    tracker.live.store(false, Ordering::Release);
                    tracker.local.store(UNKNOWN, Ordering::Release);
                    return Ok(());
                }
            }
        }
    }
}

impl std::fmt::Debug for EpochTracker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EpochTracker")
            .field("local", &self.local.load(Ordering::Relaxed))
            .field("live", &self.live.load(Ordering::Relaxed))
            .finish()
    }
}
