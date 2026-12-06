//! 运行时配置与连接池以同一把锁切换，避免读取到新配置与旧连接池的组合。
use crate::error::AppError;
use sea_orm::DatabaseConnection;
use sloray_config::Config;
use std::sync::Arc;
use tokio::sync::RwLock;

struct Snapshot {
    config: Config,
    db: Option<DatabaseConnection>,
}

#[derive(Clone)]
pub struct AppState {
    snapshot: Arc<RwLock<Snapshot>>,
    pub(crate) web: Option<Arc<crate::native_start::WebBundle>>,
    /// 公开 HTML 的进程内缓存。派生数据，可随时丢弃（见 `page_cache`）。
    pub(crate) pages: Arc<crate::page_cache::PageCache>,
    /// 内容纪元的本地镜像；命中缓存时无需再访问数据库。
    pub(crate) epochs: Arc<crate::epoch_tracker::EpochTracker>,
}

impl AppState {
    pub fn new(config: Config, db: Option<DatabaseConnection>) -> Self {
        Self {
            snapshot: Arc::new(RwLock::new(Snapshot { config, db })),
            web: None,
            pages: Arc::new(crate::page_cache::PageCache::new()),
            epochs: Arc::new(crate::epoch_tracker::EpochTracker::new()),
        }
    }

    /// The cache is keyed by the public content epoch, which only exists while a
    /// database is reachable. No database means no cache, never a stale page.
    pub(crate) async fn content_epoch(&self) -> Option<i64> {
        let db = self.db_optional().await;
        self.epochs.current(db.as_ref()).await
    }

    /// Point the epoch listener at `database_url` and start it. Called at boot
    /// and again whenever the configured database changes.
    pub(crate) async fn watch_epochs(&self, database_url: Option<String>) {
        self.epochs.reconfigure(database_url).await;
        self.epochs.spawn();
    }

    pub async fn config(&self) -> Config {
        self.snapshot.read().await.config.clone()
    }

    pub async fn db(&self) -> Result<DatabaseConnection, AppError> {
        self.snapshot
            .read()
            .await
            .db
            .clone()
            .ok_or(AppError::SetupRequired)
    }

    pub async fn db_optional(&self) -> Option<DatabaseConnection> {
        self.snapshot.read().await.db.clone()
    }

    /// 写入者持有共享目录锁，直到校验、数据库准备和配置切换一起完成。
    pub(crate) async fn begin_settings_update(
        &self,
    ) -> Result<(std::fs::File, Config, Option<DatabaseConnection>), AppError> {
        let snapshot = self.snapshot.read().await;
        let writer = sloray_config::atomic::try_lock_parent(&snapshot.config.config_file)
            .map_err(anyhow::Error::from)?
            .ok_or(AppError::Conflict)?;
        let mut current = Config::load(&snapshot.config.config_file)?;
        current.bind_addr = snapshot.config.bind_addr;
        // 热加载前，旧连接池和表单不能覆盖另一实例刚保存的部署配置。
        if current != snapshot.config {
            let mut effective = snapshot.config.effective_snapshot()?;
            effective.bind_addr = current.bind_addr;
            if current != effective || current.database_url != snapshot.config.database_url {
                return Err(AppError::Conflict);
            }
        }
        Ok((writer, current, snapshot.db.clone()))
    }

    pub async fn is_configured(&self) -> bool {
        self.snapshot.read().await.config.is_configured()
    }

    pub async fn set_db(&self, db: Option<DatabaseConnection>) {
        self.snapshot.write().await.db = db;
    }

    pub async fn save_config(&self, config: Config) -> anyhow::Result<()> {
        let mut snapshot = self.snapshot.write().await;
        config.save()?;
        snapshot.config = config;
        Ok(())
    }

    pub async fn reconfigure(
        &self,
        config: Config,
        db: Option<DatabaseConnection>,
    ) -> anyhow::Result<()> {
        let database_url = config.database_url.clone();
        let moved = {
            let mut snapshot = self.snapshot.write().await;
            let moved = snapshot.config.database_url != database_url;
            config.save()?;
            snapshot.config = config;
            snapshot.db = db;
            moved
        };
        // Canonical URLs and the theme base are baked into cached bytes; a
        // configuration change must never leave them behind.
        self.pages.clear();
        if moved {
            self.epochs.reconfigure(database_url).await;
        }
        Ok(())
    }

    /// 其他实例通过共享配置文件发现向导/设置写入；启动时 DB 不可达也会重试。
    pub async fn refresh(&self) -> anyhow::Result<()> {
        let previous = self.config().await;
        let mut config = Config::load(previous.config_file.clone())?;
        // 实际监听 socket 在启动时已经确定；共享配置不能覆盖实例专属的端口。
        config.bind_addr = previous.bind_addr;
        let database_moved = config.database_url != previous.database_url;
        let needs_connection = database_moved || self.db_optional().await.is_none();
        let db = if needs_connection {
            match config.database_url.as_deref() {
                Some(url) => Some(sloray_store::connect_database(url, &config).await?),
                None => None,
            }
        } else {
            self.db_optional().await
        };
        let database_url = config.database_url.clone();
        {
            let mut snapshot = self.snapshot.write().await;
            // 等待新连接期间可能刚好完成设置写入；不以过时结果覆盖它。
            if snapshot.config == previous {
                snapshot.config = config;
                snapshot.db = db;
            }
        }
        // 缓存键是新库的纪元，旧库的监听值对它毫无意义：换库必须重连并清空。
        if database_moved {
            self.pages.clear();
            self.epochs.reconfigure(database_url).await;
        }
        Ok(())
    }
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState").finish_non_exhaustive()
    }
}
