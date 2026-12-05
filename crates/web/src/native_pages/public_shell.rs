//! Shared build-time shell for public pages with request-time navigation.
use super::{template::Template, theme};
use crate::{
    html,
    routes::{feeds, session},
    state::AppState,
};
use axum::{
    http::{HeaderMap, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use sloray_content::{page_dto::PageSummary, site::SiteIdentity, theme_dto::ThemePackage};
use std::{fmt::Write, path::Path};
use url::Url;

pub(super) struct PageView {
    pub(super) title: String,
    pub(super) description: Option<&'static str>,
    pub(super) canonical_path: String,
    pub(super) body: String,
    pub(super) status: StatusCode,
    pub(super) dock_kind: &'static str,
}

pub(crate) struct PublicShell {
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

impl PublicShell {
    pub(super) fn load(dir: &Path, file: &str, body_slot: &'static str) -> anyhow::Result<Self> {
        let document = std::fs::read_to_string(dir.join(file))?;
        let mut slots = DOCUMENT;
        slots[DOCUMENT.len() - 1] = (body_slot, 1);
        let link = std::fs::read_to_string(dir.join("partials/nav-link.html"))?;
        let admin = std::fs::read_to_string(dir.join("partials/nav-admin-link.html"))?;
        Template::parse(&admin, &[])?;
        Ok(Self {
            document: Template::parse(&document, &slots)?,
            link: Template::parse(&link, &NAV_LINK)?,
            admin,
        })
    }

    pub(super) async fn respond(
        &self,
        state: &AppState,
        headers: &HeaderMap,
        page: PageView,
    ) -> Response {
        let config = state.config().await;
        let db = state.db_optional().await;
        let ((theme, site, pages), signed_in) = tokio::join!(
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
            .join(&page.canonical_path)
            .expect("fixed path with encoded cursor");
        let body = self.render(
            &page,
            &canonical,
            &theme,
            &site,
            &pages,
            signed_in == Some(true),
        );
        let mut response = (
            page.status,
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
        page: &PageView,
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
            .get(page.dock_kind)
            .map(|items| serde_json::to_string(items).expect("string list"))
            .unwrap_or_else(|| r#"["home","search"]"#.into());
        let links = self.nav_links(pages, signed_in);
        let title = format!("{} - {}", page.title, site.site_name);
        let fallback_description = format!("{title}。刻印无法保存的记忆。");
        let context = serde_json::json!({"kind": page.dock_kind}).to_string();
        self.document.render(&[
            &html::escape(&title),
            &html::escape(page.description.unwrap_or(&fallback_description)),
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
            &html::escape(&context),
            &html::escape(&pinned),
            &links,
            &footer(theme, &site.site_name),
            &page.body,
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
pub(super) fn encode_component(value: &str) -> String {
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
