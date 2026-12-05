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
    pub(crate) native_404: Option<Arc<crate::native_pages::NotFoundShell>>,
    pub(crate) native_tags: Option<Arc<crate::native_pages::TagsShell>>,
    pub(crate) native_tag_detail: Option<Arc<crate::native_pages::TagDetailShell>>,
    pub(crate) native_search: Option<Arc<crate::native_pages::SearchShell>>,
    pub(crate) native_article: Option<Arc<crate::native_pages::ArticleShell>>,
    pub(crate) native_standalone: Option<Arc<crate::native_pages::StandaloneShell>>,
    pub(crate) native_theme_workbench: Option<Arc<crate::native_pages::ThemeWorkbench>>,
    pub(crate) native_home: Option<Arc<crate::native_pages::HomeShell>>,
    pub(crate) native_admin_posts: Option<Arc<crate::native_pages::AdminPostsShell>>,
    pub(crate) native_admin_themes: Option<Arc<crate::native_pages::AdminThemesShell>>,
    pub(crate) native_admin_media: Option<Arc<crate::native_pages::AdminMediaShell>>,
    pub(crate) native_admin_pages: Option<Arc<crate::native_pages::AdminPagesShell>>,
    pub(crate) native_admin_messages: Option<Arc<crate::native_pages::AdminMessagesShell>>,
    pub(crate) native_admin_comments: Option<Arc<crate::native_pages::AdminCommentsShell>>,
    pub(crate) native_admin_tags: Option<Arc<crate::native_pages::AdminTagsShell>>,
    pub(crate) native_admin_friend_requests:
        Option<Arc<crate::native_pages::AdminFriendRequestsShell>>,
    pub(crate) native_admin_users: Option<Arc<crate::native_pages::AdminUsersShell>>,
    pub(crate) native_admin_settings: Option<Arc<crate::native_pages::AdminSettingsShell>>,
    pub(crate) native_post_editor: Option<Arc<crate::native_pages::PostEditorShell>>,
    pub(crate) native_page_editor: Option<Arc<crate::native_pages::PageEditorShell>>,
    pub(crate) native_page_preview: Option<Arc<crate::native_pages::PagePreviewShell>>,
    pub(crate) native_image_source: bool,
    pub(crate) complete_native_profile: bool,
}

impl AppState {
    pub fn new(config: Config, db: Option<DatabaseConnection>) -> Self {
        Self {
            snapshot: Arc::new(RwLock::new(Snapshot { config, db })),
            native_404: None,
            native_tags: None,
            native_tag_detail: None,
            native_search: None,
            native_article: None,
            native_standalone: None,
            native_theme_workbench: None,
            native_home: None,
            native_admin_posts: None,
            native_admin_themes: None,
            native_admin_media: None,
            native_admin_pages: None,
            native_admin_messages: None,
            native_admin_comments: None,
            native_admin_tags: None,
            native_admin_friend_requests: None,
            native_admin_users: None,
            native_admin_settings: None,
            native_post_editor: None,
            native_page_editor: None,
            native_page_preview: None,
            native_image_source: false,
            complete_native_profile: false,
        }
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
        let mut snapshot = self.snapshot.write().await;
        config.save()?;
        snapshot.config = config;
        snapshot.db = db;
        Ok(())
    }

    /// 其他实例通过共享配置文件发现向导/设置写入；启动时 DB 不可达也会重试。
    pub async fn refresh(&self) -> anyhow::Result<()> {
        let previous = self.config().await;
        let mut config = Config::load(previous.config_file.clone())?;
        // 实际监听 socket 在启动时已经确定；共享配置不能覆盖实例专属的端口。
        config.bind_addr = previous.bind_addr;
        let needs_connection =
            config.database_url != previous.database_url || self.db_optional().await.is_none();
        let db = if needs_connection {
            match config.database_url.as_deref() {
                Some(url) => Some(sloray_store::connect_database(url, &config).await?),
                None => None,
            }
        } else {
            self.db_optional().await
        };
        let mut snapshot = self.snapshot.write().await;
        // 等待新连接期间可能刚好完成设置写入；不以过时结果覆盖它。
        if snapshot.config == previous {
            snapshot.config = config;
            snapshot.db = db;
        }
        Ok(())
    }
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState").finish_non_exhaustive()
    }
}
