//! 公开 HTML 的进程内缓存：以内容纪元为键，写入即失效。
//!
//! 这个模块解决的问题不是"渲染慢"，而是"每个请求都要跑六次数据库往返"。
//! 首页一次请求要读站点标识、主题、站长、导航页、文章列表和标签网络；
//! 读者刷新一次页面，这些数据一行都没变，却全部重读一遍。
//!
//! 设计约束（AGENTS.md 3.2 / 3.3）：
//!
//! * 缓存是**派生数据**。丢掉它只会慢，不会错 —— 所以它不落盘、不进第二个存储。
//! * Postgres 仍是唯一权威源。键是 `content_epoch.epoch`，由数据库触发器维护；
//!   任何实例的任何写入都会让所有实例的下一次读取自然失效，无需广播。
//! * 进程无状态。缓存只存在于内存，重启即清空，重启后第一次请求回源。
//!
//! 为什么按纪元整段丢弃而不是逐条失效：博客的写入频率远低于读取，
//! "全部作废"是最简单也最难写错的策略。逐条失效需要一张 URL 依赖图，
//! 而这张图一旦漏了一条边，读者就会看到过期的 HTML。
//!
//! 缓存只保存**与 Cookie 无关**的字节。带会话的请求仍走完整渲染路径
//! （管理员导航、编辑链接、CSRF Cookie 都随会话变化），因此不会把管理界面
//! 泄漏给匿名读者。
use std::{
    collections::HashMap,
    sync::{
        Arc, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// gzip a document once, on the miss that produced it.
///
/// Compression measured 2.7 ms against a 0.9 ms uncompressed response — more
/// than the database reads this cache exists to remove — so a hit must reuse
/// these bytes instead of recompressing.
fn gzip_bytes(source: &[u8]) -> Option<Vec<u8>> {
    use std::io::Write as _;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(6));
    encoder.write_all(source).ok()?;
    encoder.finish().ok()
}

/// Total bytes one process may hold. Deliberately small: the cache exists to
/// absorb repeat reads of a handful of pages, not to mirror the whole site.
const BYTE_BUDGET: usize = 64 * 1024 * 1024;

/// A single entry larger than this is not worth its own weight in the budget.
const MAX_ENTRY_BYTES: usize = 2 * 1024 * 1024;

/// Compressing eagerly only pays off for documents that fit comfortably in one
/// block; anything larger keeps streaming through the response layer.
const MAX_COMPRESSED_SOURCE: usize = 512 * 1024;

/// Entries older than this are dropped even when the epoch is unchanged.
/// The epoch already guarantees correctness; this only bounds staleness of
/// values that the epoch does not watch (for example a rebuilt CDN URL).
const MAX_AGE: Duration = Duration::from_secs(600);

pub(crate) struct PageCache {
    inner: RwLock<Inner>,
    /// Hits and misses are reported through `/readyz`-adjacent telemetry only;
    /// they never influence behaviour.
    hits: AtomicU64,
    misses: AtomicU64,
}

impl std::fmt::Debug for PageCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (hits, misses) = self.counters();
        f.debug_struct("PageCache")
            .field("hits", &hits)
            .field("misses", &misses)
            .finish_non_exhaustive()
    }
}

struct Inner {
    epoch: i64,
    entries: HashMap<String, Arc<Cached>>,
    bytes: usize,
}

struct Cached {
    body: Arc<str>,
    /// gzip of `body`, produced once on a miss. Compression was 2.7 ms of a
    /// 0.9 ms response — more than the database reads this cache removes — so a
    /// hit must not recompress. `None` means the entry was too large to compress
    /// eagerly; the response layer then falls back to the streaming encoder.
    gzip: Option<Arc<[u8]>>,
    written: Instant,
}

/// A cached document and its pre-compressed form.
pub(crate) struct CachedPage {
    pub(crate) body: Arc<str>,
    pub(crate) gzip: Option<Arc<[u8]>>,
}

/// What the caller must do after asking for a cached page.
pub(crate) enum Lookup {
    /// The cached bytes are valid for this epoch.
    Hit(CachedPage),
    /// Nothing cached (or the epoch moved). Render, then [`PageCache::store`].
    Miss,
}

impl PageCache {
    pub(crate) fn new() -> Self {
        Self {
            inner: RwLock::new(Inner {
                epoch: 0,
                entries: HashMap::new(),
                bytes: 0,
            }),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    /// Read a page for the given epoch.
    ///
    /// `epoch` comes from `sloray_content::epoch::read`. A different epoch than
    /// the stored one drops **everything**: the write that moved the epoch could
    /// be any of the tables the triggers watch, so no entry can be trusted.
    pub(crate) fn get(&self, key: &str, epoch: i64) -> Lookup {
        let mut inner = self
            .inner
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if inner.epoch != epoch {
            inner.entries.clear();
            inner.bytes = 0;
            inner.epoch = epoch;
        }
        let Some(entry) = inner.entries.get(key) else {
            self.misses.fetch_add(1, Ordering::Relaxed);
            return Lookup::Miss;
        };
        if entry.written.elapsed() > MAX_AGE {
            let removed = inner.entries.remove(key);
            inner.bytes -= removed.map_or(0, |entry| entry.body.len());
            self.misses.fetch_add(1, Ordering::Relaxed);
            return Lookup::Miss;
        }
        let page = CachedPage {
            body: entry.body.clone(),
            gzip: entry.gzip.clone(),
        };
        self.hits.fetch_add(1, Ordering::Relaxed);
        Lookup::Hit(page)
    }

    /// Store freshly rendered bytes for `epoch` and return the cached entry, so
    /// the caller can serve the same compressed bytes it just produced.
    pub(crate) fn store(&self, key: String, epoch: i64, body: Arc<str>) -> Option<CachedPage> {
        if body.len() > MAX_ENTRY_BYTES {
            return None;
        }
        let gzip = (body.len() <= MAX_COMPRESSED_SOURCE)
            .then(|| gzip_bytes(body.as_bytes()).map(Arc::from))
            .flatten();
        let mut inner = self
            .inner
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if inner.epoch != epoch {
            inner.entries.clear();
            inner.bytes = 0;
            inner.epoch = epoch;
        }
        let stored_key = key.clone();
        if let Some(previous) = inner.entries.insert(
            key,
            Arc::new(Cached {
                body,
                gzip,
                written: Instant::now(),
            }),
        ) {
            inner.bytes -= previous.body.len();
        }
        inner.bytes = inner.entries.values().map(|entry| entry.body.len()).sum();
        let stored = inner.entries.get(&stored_key).map(|entry| CachedPage {
            body: entry.body.clone(),
            gzip: entry.gzip.clone(),
        });
        while inner.bytes > BYTE_BUDGET && !inner.entries.is_empty() {
            // Oldest first; the site has few distinct public pages, so a linear
            // scan over a handful of entries is cheaper than an LRU bookkeeping.
            let oldest = inner
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.written)
                .map(|(key, _)| key.clone());
            let Some(oldest) = oldest else { break };
            if let Some(removed) = inner.entries.remove(&oldest) {
                inner.bytes -= removed.body.len();
            }
        }
        stored
    }

    /// Drop everything. Called when the runtime configuration changes, because
    /// a new `public_site_url` changes canonical URLs inside the cached bytes.
    pub(crate) fn clear(&self) {
        let mut inner = self
            .inner
            .write()
            .unwrap_or_else(|error| error.into_inner());
        inner.entries.clear();
        inner.bytes = 0;
        inner.epoch = 0;
    }

    /// `(hits, misses)` for the readiness probe; never used for decisions.
    pub(crate) fn counters(&self) -> (u64, u64) {
        (
            self.hits.load(Ordering::Relaxed),
            self.misses.load(Ordering::Relaxed),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;

    fn body(text: &str) -> Arc<str> {
        Arc::from(text)
    }

    #[test]
    fn a_moved_epoch_drops_every_entry() {
        let cache = PageCache::new();
        cache.store("/".into(), 7, body("seven"));
        assert!(matches!(cache.get("/", 7), Lookup::Hit(page) if &*page.body == "seven"));
        // Any write anywhere bumps the epoch; nothing from the old epoch survives.
        assert!(matches!(cache.get("/", 8), Lookup::Miss));
        assert!(matches!(cache.get("/", 7), Lookup::Miss));
    }

    #[test]
    fn entries_are_keyed_by_path() {
        let cache = PageCache::new();
        cache.store("/".into(), 1, body("home"));
        cache.store("/tags".into(), 1, body("tags"));
        assert!(matches!(cache.get("/", 1), Lookup::Hit(page) if &*page.body == "home"));
        assert!(matches!(cache.get("/tags", 1), Lookup::Hit(page) if &*page.body == "tags"));
        assert!(matches!(cache.get("/search?q=x", 1), Lookup::Miss));
    }

    #[test]
    fn oversized_entries_are_not_stored() {
        let cache = PageCache::new();
        assert!(
            cache
                .store("/big".into(), 1, body(&"x".repeat(MAX_ENTRY_BYTES + 1)))
                .is_none()
        );
        assert!(matches!(cache.get("/big", 1), Lookup::Miss));
    }

    #[test]
    fn a_stored_page_carries_its_compressed_form() {
        let cache = PageCache::new();
        let stored = cache.store("/".into(), 1, body("compress me")).unwrap();
        let gzip = stored.gzip.expect("small documents are compressed eagerly");
        let mut decoded = String::new();
        flate2::read::GzDecoder::new(&gzip[..])
            .read_to_string(&mut decoded)
            .unwrap();
        assert_eq!(decoded, "compress me");
        // The validator covers the identity bytes, never the compressed ones.
        assert_eq!(&*stored.body, "compress me");
    }
}
