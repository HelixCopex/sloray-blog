//! Load a complete, immutable Axum web bundle before accepting requests.
use crate::native_pages::*;
use anyhow::{Context, ensure};
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(crate) struct WebBundle {
    pub client: PathBuf,
    pub not_found: NotFoundShell,
    pub tags: TagsShell,
    pub tag_detail: TagDetailShell,
    pub search: SearchShell,
    pub article: ArticleShell,
    pub standalone: StandaloneShell,
    pub theme_workbench: ThemeWorkbench,
    pub home: HomeShell,
    pub admin_posts: AdminPostsShell,
    pub admin_themes: AdminThemesShell,
    pub admin_media: AdminMediaShell,
    pub admin_pages: AdminPagesShell,
    pub admin_messages: AdminMessagesShell,
    pub admin_comments: AdminCommentsShell,
    pub admin_tags: AdminTagsShell,
    pub admin_friend_requests: AdminFriendRequestsShell,
    pub admin_users: AdminUsersShell,
    pub admin_settings: AdminSettingsShell,
    pub post_editor: PostEditorShell,
    pub page_editor: PageEditorShell,
    pub page_preview: PagePreviewShell,
}

impl WebBundle {
    fn load(root: &Path, listener: SocketAddr) -> anyhow::Result<Self> {
        let root = root
            .canonicalize()
            .with_context(|| format!("无法打开站点构建目录 {}", root.display()))?;
        let client = root.join("client").canonicalize()?;
        ensure!(
            client.starts_with(&root) && client.join("_astro").is_dir(),
            "站点缺少客户端构建资源"
        );
        let server = root.join("server");
        for name in [
            "render-worker.mjs",
            "render-worker.version",
            "render-reader.format",
            "embed-worker.mjs",
        ] {
            ensure!(server.join(name).is_file(), "站点缺少私有渲染产物 {name}");
        }
        let dir = server.join("native-shell");
        let compiler = Compiler::load(&server.join("embed-worker.mjs"), listener)
            .context("站点缺少私有预览编译器入口")?;
        Ok(Self {
            client,
            not_found: NotFoundShell::parse(&std::fs::read_to_string(dir.join("404.html"))?)?,
            tags: TagsShell::load(&dir)?,
            tag_detail: TagDetailShell::load(&dir)?,
            search: SearchShell::load(&dir)?,
            article: ArticleShell::load(&dir)?,
            standalone: StandaloneShell::load(&dir, Some(compiler.clone()))?,
            theme_workbench: ThemeWorkbench::load(&dir)?,
            home: HomeShell::load(&dir)?,
            admin_posts: AdminPostsShell::load(&dir)?,
            admin_themes: AdminThemesShell::load(&dir)?,
            admin_media: AdminMediaShell::load(&dir)?,
            admin_pages: AdminPagesShell::load(&dir)?,
            admin_messages: AdminMessagesShell::load(&dir)?,
            admin_comments: AdminCommentsShell::load(&dir, Some(compiler.clone()))?,
            admin_tags: AdminTagsShell::load(&dir)?,
            admin_friend_requests: AdminFriendRequestsShell::load(&dir)?,
            admin_users: AdminUsersShell::load(&dir)?,
            admin_settings: AdminSettingsShell::load(&dir)?,
            post_editor: PostEditorShell::load(&dir, Some(compiler.clone()))?,
            page_editor: PageEditorShell::load(&dir, Some(compiler.clone()))?,
            page_preview: PagePreviewShell::load(&dir, Some(compiler))?,
        })
    }
}

pub(crate) fn load(listener: SocketAddr) -> anyhow::Result<Option<Arc<WebBundle>>> {
    let root = if let Some(path) = std::env::var_os("SLORAY_WEB_DIR") {
        Some(PathBuf::from(path))
    } else {
        let executable = std::env::current_exe()?;
        executable
            .parent()
            .and_then(Path::parent)
            .map(|prefix| prefix.join("web/dist"))
            .filter(|root| root.exists())
    };
    root.as_deref()
        .map(|root| WebBundle::load(root, listener))
        .transpose()
        .map(|site| site.map(Arc::new))
}
