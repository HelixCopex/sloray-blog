//! Selects the release's complete native web bundle or individual shadow routes.
use crate::state::AppState;
use anyhow::Context;
use std::{path::PathBuf, sync::Arc};

struct Paths {
    all: Option<PathBuf>,
}

impl Paths {
    fn dir(&self, key: &str) -> Option<PathBuf> {
        self.all
            .clone()
            .or_else(|| std::env::var_os(key).map(PathBuf::from))
    }

    fn file(&self, key: &str, name: &str) -> Option<PathBuf> {
        self.all
            .as_ref()
            .map(|dir| dir.join(name))
            .or_else(|| std::env::var_os(key).map(PathBuf::from))
    }
}

pub(crate) fn load(state: &mut AppState) -> anyhow::Result<()> {
    let all = std::env::var_os("SLORAY_NATIVE_WEB_DIR")
        .map(PathBuf::from)
        .map(|path| {
            path.canonicalize()
                .with_context(|| format!("无法打开原生站点目录 {}", path.display()))
        })
        .transpose()?;
    let mut compilers = crate::native_pages::Compilers::default();
    if let Some(dir) = &all {
        let compiler = compilers.for_shell(dir).is_some();
        anyhow::ensure!(compiler, "原生站点缺少私有预览编译器入口");
    }
    let paths = Paths { all };
    if let Some(path) = paths.file("SLORAY_NATIVE_404_TEMPLATE", "404.html") {
        let source = std::fs::read_to_string(path)?;
        state.native_404 = Some(Arc::new(crate::native_pages::NotFoundShell::parse(
            &source,
        )?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_TAGS_TEMPLATE_DIR") {
        state.native_tags = Some(Arc::new(crate::native_pages::TagsShell::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_TAG_DETAIL_TEMPLATE_DIR") {
        state.native_tag_detail = Some(Arc::new(crate::native_pages::TagDetailShell::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_SEARCH_TEMPLATE_DIR") {
        state.native_search = Some(Arc::new(crate::native_pages::SearchShell::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ARTICLE_TEMPLATE_DIR") {
        state.native_article = Some(Arc::new(crate::native_pages::ArticleShell::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_STANDALONE_TEMPLATE_DIR") {
        state.native_standalone = Some(Arc::new(crate::native_pages::StandaloneShell::load(
            &path,
            compilers.for_shell(&path),
        )?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_THEME_TEMPLATE_DIR") {
        state.native_theme_workbench =
            Some(Arc::new(crate::native_pages::ThemeWorkbench::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_HOME_TEMPLATE_DIR") {
        state.native_home = Some(Arc::new(crate::native_pages::HomeShell::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ADMIN_POSTS_TEMPLATE_DIR") {
        state.native_admin_posts =
            Some(Arc::new(crate::native_pages::AdminPostsShell::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ADMIN_THEMES_TEMPLATE_DIR") {
        state.native_admin_themes = Some(Arc::new(crate::native_pages::AdminThemesShell::load(
            &path,
        )?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ADMIN_MEDIA_TEMPLATE_DIR") {
        state.native_admin_media =
            Some(Arc::new(crate::native_pages::AdminMediaShell::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ADMIN_PAGES_TEMPLATE_DIR") {
        state.native_admin_pages =
            Some(Arc::new(crate::native_pages::AdminPagesShell::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ADMIN_MESSAGES_TEMPLATE_DIR") {
        state.native_admin_messages = Some(Arc::new(
            crate::native_pages::AdminMessagesShell::load(&path)?,
        ));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ADMIN_COMMENTS_TEMPLATE_DIR") {
        state.native_admin_comments = Some(Arc::new(
            crate::native_pages::AdminCommentsShell::load(&path, compilers.for_shell(&path))?,
        ));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ADMIN_TAGS_TEMPLATE_DIR") {
        state.native_admin_tags = Some(Arc::new(crate::native_pages::AdminTagsShell::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ADMIN_FRIEND_REQUESTS_TEMPLATE_DIR") {
        state.native_admin_friend_requests = Some(Arc::new(
            crate::native_pages::AdminFriendRequestsShell::load(&path)?,
        ));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ADMIN_USERS_TEMPLATE_DIR") {
        state.native_admin_users =
            Some(Arc::new(crate::native_pages::AdminUsersShell::load(&path)?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_ADMIN_SETTINGS_TEMPLATE_DIR") {
        state.native_admin_settings = Some(Arc::new(
            crate::native_pages::AdminSettingsShell::load(&path)?,
        ));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_POST_EDITOR_TEMPLATE_DIR") {
        state.native_post_editor = Some(Arc::new(crate::native_pages::PostEditorShell::load(
            &path,
            compilers.for_shell(&path),
        )?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_PAGE_EDITOR_TEMPLATE_DIR") {
        state.native_page_editor = Some(Arc::new(crate::native_pages::PageEditorShell::load(
            &path,
            compilers.for_shell(&path),
        )?));
    }
    if let Some(path) = paths.dir("SLORAY_NATIVE_PAGE_PREVIEW_TEMPLATE_DIR") {
        state.native_page_preview = Some(Arc::new(crate::native_pages::PagePreviewShell::load(
            &path,
            compilers.for_shell(&path),
        )?));
    }
    state.native_image_source =
        paths.all.is_some() || std::env::var("SLORAY_NATIVE_IMAGE_SOURCE").as_deref() == Ok("1");
    state.complete_native_profile = paths.all.is_some();
    Ok(())
}
