//! Tag directory body, independent from the shared layout and its controls.

use std::{fmt::Write, path::Path};

use axum::{
    http::{HeaderMap, StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
};
use sloray_content::{
    page_dto::PageSummary,
    site::SiteIdentity,
    tag_directory::{self, TagDirectory},
    theme_dto::ThemePackage,
};
use url::Url;
use uuid::Uuid;

use super::{template::Template, theme};
use crate::{
    html,
    routes::{feeds, session},
    state::AppState,
};

const PAGE_SIZE: u32 = 48;

pub(super) struct TagsPage {
    cursor: Option<String>,
    directory: Option<TagDirectory>,
    pub(super) status: StatusCode,
}

impl TagsPage {
    pub(super) async fn load(state: &AppState, query: Option<&str>) -> Self {
        let cursor = query.and_then(|query| {
            url::form_urlencoded::parse(query.as_bytes())
                .find(|(key, _)| key == "cursor")
                .and_then(|(_, value)| (!value.is_empty()).then(|| value.into_owned()))
        });
        let token = match cursor.as_deref().map(Uuid::parse_str).transpose() {
            Ok(token) => token,
            Err(_) => {
                return Self {
                    cursor,
                    directory: None,
                    status: StatusCode::BAD_REQUEST,
                };
            }
        };
        let directory = match state.db().await {
            Ok(db) => tag_directory::list(&db, token, PAGE_SIZE).await.ok(),
            Err(_) => None,
        };
        let status = if directory.is_some() {
            StatusCode::OK
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        };
        Self {
            cursor,
            directory,
            status,
        }
    }

    pub(super) fn canonical_path(&self) -> String {
        if let Some(cursor) = &self.cursor {
            format!("/tags?cursor={}", encode_component(cursor))
        } else {
            "/tags".into()
        }
    }

    pub(super) fn content(&self) -> String {
        let mut content = String::new();
        if let Some(directory) = self.directory.as_ref().filter(|d| !d.items.is_empty()) {
            content.push_str(r#"<ul class="tag-list tag-directory-list">"#);
            for tag in &directory.items {
                let slug = html::escape(&encode_component(&tag.slug));
                let _ = write!(
                    content,
                    r#"<li><a href="/tags/{slug}">{}</a></li>"#,
                    html::escape(&tag.name)
                );
            }
            content.push_str("</ul>");
        } else {
            let message = match (self.status, self.cursor.is_some()) {
                (StatusCode::OK, true) => "已经浏览完所有标签。",
                (StatusCode::OK, false) => "还没有公开标签。",
                (StatusCode::BAD_REQUEST, _) => "这个分页链接无效。",
                _ => "暂时无法读取标签，请稍后再试。",
            };
            let _ = write!(content, r#"<p class="muted">{message}</p>"#);
        }
        content.push_str(r#"<nav class="tag-directory-nav" aria-label="标签目录分页">"#);
        if self.cursor.is_some() {
            content.push_str(r#"<a class="button-link text" href="/tags">返回第一页</a>"#);
        }
        if let Some(next) = self.directory.as_ref().and_then(|page| page.next_cursor) {
            let _ = write!(
                content,
                r#"<a class="button-link tonal" rel="next" href="/tags?cursor={next}">下一页</a>"#
            );
        }
        content.push_str("</nav>");
        content
    }
}

pub(crate) struct TagsShell {
    document: Template,
    link: Template,
    admin: String,
}

const DOCUMENT: [(&str, usize); 17] = [
    ("__SLORAY_TAGS_TITLE__", 1),
    ("__SLORAY_TAGS_DESCRIPTION__", 1),
    ("__SLORAY_TAGS_CANONICAL__", 1),
    ("__SLORAY_SITE_FAVICON__", 1),
    ("__SLORAY_DOCK_FAVICON__", 1),
    ("__SLORAY_SITE_NAME__", 3),
    ("__SLORAY_STYLE_BASE__", 1),
    ("__SLORAY_STYLE_CUSTOM__", 1),
    ("__SLORAY_BODY_POST_STYLE__", 1),
    (" __SLORAY_WALLPAPER_SRC_ATTR__", 1),
    (" __SLORAY_WALLPAPER_BACKGROUND_ATTR__", 1),
    ("__SLORAY_WALLPAPER_KEY__", 1),
    ("__SLORAY_NAV_CONTEXT__", 1),
    ("__SLORAY_NAV_PINNED__", 1),
    ("<!--sl:slot:nav-links-->", 1),
    ("<!--sl:slot:footer-content-->", 1),
    ("<!--sl:slot:tags-body-->", 1),
];

const NAV_LINK: [(&str, usize); 4] = [
    ("__SLORAY_NAV_HREF__", 2),
    ("__SLORAY_NAV_LABEL__", 2),
    ("__SLORAY_NAV_ICON__", 2),
    ("__SLORAY_NAV_CHOICE__", 1),
];

impl TagsShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        let document = std::fs::read_to_string(dir.join("tags.html"))?;
        let link = std::fs::read_to_string(dir.join("partials/nav-link.html"))?;
        let admin = std::fs::read_to_string(dir.join("partials/nav-admin-link.html"))?;
        Template::parse(&admin, &[])?;
        Ok(Self {
            document: Template::parse(&document, &DOCUMENT)?,
            link: Template::parse(&link, &NAV_LINK)?,
            admin,
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Response {
        let config = state.config().await;
        let db = state.db_optional().await;
        let (tags, (theme, site, pages), signed_in) = tokio::join!(
            TagsPage::load(state, uri.query()),
            async {
                if let Some(db) = db {
                    let (theme, site, pages) = tokio::join!(
                        sloray_content::themes::state(&db),
                        sloray_content::site::get(&db),
                        feeds::list_pages(&db)
                    );
                    (
                        theme.ok().map(|t| t.package).unwrap_or_default(),
                        site.unwrap_or_default(),
                        pages.unwrap_or_default(),
                    )
                } else {
                    (ThemePackage::default(), SiteIdentity::default(), Vec::new())
                }
            },
            async {
                if headers
                    .get(header::COOKIE)
                    .is_some_and(|cookie| !cookie.is_empty())
                {
                    session::optional_user(state, headers)
                        .await
                        .ok()
                        .map(|user| user.is_some())
                } else {
                    None
                }
            }
        );
        let base = config
            .public_site_url
            .as_deref()
            .and_then(|url| Url::parse(url).ok())
            .unwrap_or_else(|| {
                Url::parse("http://localhost:4321").expect("fixed default site URL")
            });
        let canonical = base
            .join(&tags.canonical_path())
            .expect("fixed path with encoded cursor");
        let body = self.render(
            &tags,
            &canonical,
            &theme,
            &site,
            &pages,
            signed_in == Some(true),
        );
        let mut response = (
            tags.status,
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::VARY, "Cookie"),
            ],
            Html(body),
        )
            .into_response();
        if signed_in.is_some() {
            let cookie = session::csrf_cookie(
                &session::csrf_token(headers),
                sloray_auth::cookie_is_secure(config.public_site_url.as_deref()),
            );
            if let Ok(value) = cookie.parse() {
                response.headers_mut().append(header::SET_COOKIE, value);
            }
        }
        response
    }

    fn render(
        &self,
        tags: &TagsPage,
        canonical: &Url,
        theme: &ThemePackage,
        site: &SiteIdentity,
        pages: &[PageSummary],
        signed_in: bool,
    ) -> String {
        let favicon = site
            .favicon_url
            .as_deref()
            .filter(|value| sloray_content::site::validate("站点", Some(value)).is_ok());
        let wallpaper = theme
            .background
            .as_ref()
            .map(|b| b.image_url.as_str())
            .filter(|value| theme::safe_image_url(value))
            .unwrap_or("");
        let source_attr = if wallpaper.is_empty() {
            String::new()
        } else {
            format!(r#" data-src="{}""#, html::escape(wallpaper))
        };
        let background_attr = if wallpaper.is_empty() {
            ""
        } else {
            r#" data-background="image""#
        };
        let wallpaper_key = format!("wallpaper-{}", encode_component(wallpaper));
        let pinned = theme
            .mobile_dock
            .get("other")
            .map(|items| serde_json::to_string(items).expect("string list"))
            .unwrap_or_else(|| r#"["home","search"]"#.into());
        let links = self.nav_links(pages, signed_in);
        self.document.render(&[
            &html::escape(&format!("全部标签 - {}", site.site_name)),
            "按标签浏览已发布的文章。",
            &html::escape(canonical.as_str()),
            &html::escape(favicon.unwrap_or("/favicon.svg")),
            &html::escape(favicon.unwrap_or("/still-ray.svg")),
            &html::escape(&site.site_name),
            &theme::base_css(theme),
            &theme::for_style(&theme.css),
            if theme.layout.posts == "cards" {
                "cards"
            } else {
                "list"
            },
            &source_attr,
            background_attr,
            &html::escape(&wallpaper_key),
            &html::escape(r#"{"kind":"other"}"#),
            &html::escape(&pinned),
            &links,
            &footer(theme, &site.site_name),
            &tags.content(),
        ])
    }

    fn nav_links(&self, pages: &[PageSummary], signed_in: bool) -> String {
        let mut links = String::new();
        for page in pages.iter().filter(|page| page.show_in_nav) {
            let href = format!("/{}", encode_component(&page.slug));
            let choice = format!("page:{}", page.slug);
            links.push_str(&self.link.render(&[
                &html::escape(&href),
                &html::escape(&page.title),
                &html::escape(&page.dock_icon),
                &html::escape(&choice),
            ]));
        }
        if signed_in {
            links.push_str(&self.admin);
        }
        links
    }
}

fn footer(theme: &ThemePackage, site_name: &str) -> String {
    let mut links = String::new();
    for link in theme
        .footer_links
        .iter()
        .flatten()
        .filter(|link| !link.label.trim().is_empty())
    {
        if let Some(url) = sloray_content::site_link(&link.url) {
            let _ = write!(
                links,
                r#"<a href="{}">{}</a>"#,
                html::escape(&url),
                html::escape(&link.label)
            );
        }
    }
    if theme.layout.footer.is_empty() && !links.is_empty() {
        links
    } else {
        let text = if theme.layout.footer.is_empty() {
            site_name
        } else {
            &theme.layout.footer
        };
        format!("<span>{}</span>{links}", html::escape(text))
    }
}

/// Match encodeURIComponent for URL components and transition persistence IDs.
fn encode_component(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            result.push(char::from(byte));
        } else {
            let _ = write!(result, "%{byte:02X}");
        }
    }
    result
}
