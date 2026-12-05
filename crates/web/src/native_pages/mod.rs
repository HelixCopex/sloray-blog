//! Request-time substitutions into the private, build-rendered public shell.
mod admin_comment_queue;
mod admin_comments;
mod admin_friend_requests;
mod admin_media;
mod admin_messages;
mod admin_pages;
mod admin_posts;
mod admin_settings;
mod admin_tags;
mod admin_themes;
mod admin_users;
mod article;
mod article_discussion;
mod article_toc;
mod article_visuals;
mod editor_revisions;
mod embed;
mod home;
mod home_guestbook_list;
mod home_posts;
mod home_rows;
mod home_widget_body;
mod page_editor;
mod page_preview;
mod post_card;
mod post_editor;
mod public_chrome;
mod public_shell;
mod search;
mod standalone;
mod standalone_body;
mod tag_detail;
mod tags;
mod template;
mod theme;
mod theme_workbench;

pub(crate) use admin_comments::AdminCommentsShell;
pub(crate) use admin_friend_requests::AdminFriendRequestsShell;
pub(crate) use admin_media::AdminMediaShell;
pub(crate) use admin_messages::AdminMessagesShell;
pub(crate) use admin_pages::AdminPagesShell;
pub(crate) use admin_posts::AdminPostsShell;
pub(crate) use admin_settings::AdminSettingsShell;
pub(crate) use admin_tags::AdminTagsShell;
pub(crate) use admin_themes::AdminThemesShell;
pub(crate) use admin_users::AdminUsersShell;
pub(crate) use article::ArticleShell;
pub(crate) use home::HomeShell;
pub(crate) use page_editor::PageEditorShell;
pub(crate) use page_preview::{MAX_PREVIEW_BYTES, PagePreviewShell};
pub(crate) use post_editor::PostEditorShell;
pub(crate) use search::SearchShell;
pub(crate) use standalone::StandaloneShell;
pub(crate) use tag_detail::TagDetailShell;
pub(crate) use tags::TagsShell;
pub(crate) use theme_workbench::ThemeWorkbench;

use axum::{
    http::{StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
};
use sloray_content::{site::SiteIdentity, theme_dto::ThemePackage, themes};
use url::Url;

use crate::{html, state::AppState};

const PREFIX: &str = "__SLORAY_404_";

/// The generated file contains only these substitutions. Values are written
/// once into a parsed template, never interpreted as a second template.
pub(crate) struct NotFoundShell(Vec<Part>, &'static str);

enum Part {
    Literal(String),
    Slot(Slot),
}

#[derive(Clone, Copy)]
#[repr(u8)]
enum Slot {
    Title,
    Description,
    Canonical,
    Favicon,
    RssTitle,
    BaseCss,
    CustomCss,
    PostStyle,
}

impl Slot {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "TITLE" => Self::Title,
            "DESCRIPTION" => Self::Description,
            "CANONICAL" => Self::Canonical,
            "FAVICON" => Self::Favicon,
            "RSS_TITLE" => Self::RssTitle,
            "BASE_CSS" => Self::BaseCss,
            "CUSTOM_CSS" => Self::CustomCss,
            "POST_STYLE" => Self::PostStyle,
            _ => return None,
        })
    }
}

impl NotFoundShell {
    pub(crate) fn parse(mut source: &str) -> anyhow::Result<Self> {
        let mut parts = Vec::new();
        let mut encountered: u8 = 0;
        while let Some((literal, rest)) = source.split_once(PREFIX) {
            let (name, after) = rest
                .split_once("__")
                .ok_or_else(|| anyhow::anyhow!("unterminated native 404 slot"))?;
            let slot = Slot::parse(name)
                .ok_or_else(|| anyhow::anyhow!("unknown native 404 slot: {name}"))?;
            let bit = 1_u8 << slot as u8;
            anyhow::ensure!(encountered & bit == 0, "duplicate native 404 slot: {name}");
            encountered |= bit;
            parts.push(Part::Literal(literal.to_owned()));
            parts.push(Part::Slot(slot));
            source = after;
        }
        anyhow::ensure!(encountered == u8::MAX, "missing native 404 slots");
        parts.push(Part::Literal(source.to_owned()));
        Ok(Self(parts, "页面不存在"))
    }

    fn titled(mut self, title: &'static str) -> Self {
        self.1 = title;
        self
    }

    fn render(&self, theme: &ThemePackage, site: &SiteIdentity, canonical: &Url) -> String {
        let title = format!("{} - {}", self.1, site.site_name);
        let favicon = site
            .favicon_url
            .as_deref()
            .filter(|value| sloray_content::site::validate("站点", Some(value)).is_ok())
            .unwrap_or("/favicon.svg");
        let mut output = String::new();
        for part in &self.0 {
            let escaped;
            let value = match part {
                Part::Literal(text) => text.as_str(),
                Part::Slot(slot) => {
                    escaped = match slot {
                        Slot::Title => html::escape(&title),
                        Slot::Description => {
                            html::escape(&format!("{title}。刻印无法保存的记忆。"))
                        }
                        Slot::Canonical => html::escape(canonical.as_str()),
                        Slot::Favicon => html::escape(favicon),
                        Slot::RssTitle => html::escape(&site.site_name),
                        Slot::BaseCss => theme::base_css(theme),
                        Slot::CustomCss => theme::for_style(&theme.css),
                        Slot::PostStyle if theme.layout.posts == "cards" => "cards".into(),
                        Slot::PostStyle => "list".into(),
                    };
                    &escaped
                }
            };
            output.push_str(value);
        }
        output
    }

    pub(crate) async fn respond(&self, state: &AppState, uri: &Uri, head: bool) -> Response {
        let body = if head {
            String::new()
        } else {
            let config = state.config().await;
            // Setting a path does not treat `//` as a replacement authority.
            let mut canonical = config
                .public_site_url
                .as_deref()
                .and_then(|base| Url::parse(base).ok())
                .unwrap_or_else(|| {
                    Url::parse("http://localhost:4321").expect("fixed default site URL")
                });
            canonical.set_path(uri.path());
            canonical.set_query(None);
            canonical.set_fragment(None);
            let (theme, identity) = match state.db_optional().await {
                Some(db) => {
                    let (theme, identity) =
                        tokio::join!(themes::state(&db), sloray_content::site::get(&db));
                    (
                        theme.ok().map(|theme| theme.package).unwrap_or_default(),
                        identity.unwrap_or_default(),
                    )
                }
                None => (ThemePackage::default(), SiteIdentity::default()),
            };
            self.render(&theme, &identity, &canonical)
        };
        (
            StatusCode::NOT_FOUND,
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::VARY, "Cookie"),
            ],
            Html(body),
        )
            .into_response()
    }
}

pub(crate) fn embed_entry_available(dir: &std::path::Path) -> bool {
    embed::Compiler::for_shell(dir).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELL: &str = concat!(
        "<title>__SLORAY_404_TITLE__</title>",
        "<meta content=\"__SLORAY_404_DESCRIPTION__\">",
        "<link href=\"__SLORAY_404_CANONICAL__\">",
        "<link href=\"__SLORAY_404_FAVICON__\">",
        "<link title=\"__SLORAY_404_RSS_TITLE__\">",
        "<style>__SLORAY_404_BASE_CSS__</style>",
        "<style>__SLORAY_404_CUSTOM_CSS__</style>",
        "<body data-post-style=\"__SLORAY_404_POST_STYLE__\">"
    );

    #[test]
    fn invalid_or_incomplete_artifacts_are_rejected() {
        for source in [
            SHELL.replace("__SLORAY_404_FAVICON__", ""),
            SHELL.replace("__SLORAY_404_FAVICON__", "__SLORAY_404_FUTURE__"),
            format!("{SHELL}__SLORAY_404_FAVICON__"),
        ] {
            assert!(NotFoundShell::parse(&source).is_err());
        }
    }

    #[test]
    fn html_and_css_use_separate_escaping_and_values_are_not_rescanned() {
        let identity = SiteIdentity {
            site_name: "<主站> __SLORAY_404_FAVICON__".into(),
            ..SiteIdentity::default()
        };
        let theme = ThemePackage {
            css: "/* </style> */".into(),
            ..ThemePackage::default()
        };
        let html = NotFoundShell::parse(SHELL).unwrap().render(
            &theme,
            &identity,
            &Url::parse("https://blog.example/404").unwrap(),
        );
        assert!(html.contains("<title>页面不存在 - &lt;主站&gt; __SLORAY_404_FAVICON__</title>"));
        assert!(html.contains(r#"<style>/* \3c /style> */</style>"#));
        assert!(html.contains(r#"href="/favicon.svg""#));
    }

    #[tokio::test]
    async fn fallback_changes_only_browser_routes_when_configured() {
        use axum::{body::Body, http::Request};
        use tower::ServiceExt;

        let mut state = AppState::new(sloray_config::Config::default(), None);
        state.native_404 = Some(std::sync::Arc::new(NotFoundShell::parse(SHELL).unwrap()));
        let app = crate::routes::build(state);
        for (path, media_type) in [
            ("/missing", "text/html"),
            ("/api", "application/json"),
            ("/api/v1/missing", "application/json"),
            ("/_astro/missing", "application/json"),
        ] {
            let response = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
            assert!(
                response.headers()[header::CONTENT_TYPE]
                    .to_str()
                    .unwrap()
                    .starts_with(media_type)
            );
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
    }
}
