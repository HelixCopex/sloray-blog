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
use sloray_config::Config;
use sloray_content::{
    dto::Post,
    page_dto::{Page, PageSummary},
    site::SiteIdentity,
    theme_dto::ThemePackage,
};
use std::{fmt::Write, path::Path};
use url::Url;
use uuid::Uuid;

pub(super) struct PageView {
    pub(super) title: String,
    pub(super) description: Option<String>,
    pub(super) canonical_path: String,
    pub(super) body: String,
    pub(super) status: StatusCode,
    pub(super) dock_kind: &'static str,
}

pub(crate) struct PublicShell {
    document: Template,
    link: Template,
    admin: String,
    edit: Option<Template>,
    current_link: Option<Template>,
    body: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Resource<'a> {
    Post(&'a Post),
    Page(&'a Page),
}

enum Editable {
    Article,
    StandalonePage,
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
        Self::load_parts(dir, file, Some(body_slot), None)
    }

    pub(super) fn load_article(dir: &Path) -> anyhow::Result<Self> {
        Self::load_parts(
            dir,
            "article.html",
            Some("<!--sl:slot:article-body-->"),
            Some(Editable::Article),
        )
    }

    pub(super) fn load_standalone(dir: &Path) -> anyhow::Result<Self> {
        Self::load_parts(
            dir,
            "page.html",
            Some("<!--sl:slot:page-body-->"),
            Some(Editable::StandalonePage),
        )
    }

    pub(super) fn load_fixed(dir: &Path, file: &str) -> anyhow::Result<Self> {
        Self::load_parts(dir, file, None, None)
    }

    fn load_parts(
        dir: &Path,
        file: &str,
        body_slot: Option<&'static str>,
        editable: Option<Editable>,
    ) -> anyhow::Result<Self> {
        let document = std::fs::read_to_string(dir.join(file))?;
        let mut slots = DOCUMENT.to_vec();
        slots.pop();
        if let Some(body_slot) = body_slot {
            slots.push((body_slot, 1));
        }
        let link = std::fs::read_to_string(dir.join("partials/nav-link.html"))?;
        let admin = std::fs::read_to_string(dir.join("partials/nav-admin-link.html"))?;
        Template::parse(&admin, &[])?;
        let current_link = if matches!(editable, Some(Editable::StandalonePage)) {
            let template =
                std::fs::read_to_string(dir.join("partials/page-current-nav-link.html"))?;
            Some(Template::parse(&template, &NAV_LINK)?)
        } else {
            None
        };
        let edit = if let Some(editable) = editable {
            let (slot, file, href) = match editable {
                Editable::Article => (
                    "<!--sl:slot:post-edit-action-->",
                    "partials/post-edit-link.html",
                    "__SLORAY_POST_EDIT_HREF__",
                ),
                Editable::StandalonePage => (
                    "<!--sl:slot:page-edit-action-->",
                    "partials/page-edit-link.html",
                    "__SLORAY_PAGE_EDIT_HREF__",
                ),
            };
            slots.push((slot, 1));
            let partial = std::fs::read_to_string(dir.join(file))?;
            Some(Template::parse(&partial, &[(href, 1)])?)
        } else {
            None
        };
        Ok(Self {
            document: Template::parse(&document, &slots)?,
            link: Template::parse(&link, &NAV_LINK)?,
            admin,
            edit,
            current_link,
            body: body_slot.is_some(),
        })
    }

    pub(super) async fn respond(
        &self,
        state: &AppState,
        headers: &HeaderMap,
        page: PageView,
    ) -> Response {
        let chrome = PublicChrome::load(state, headers).await;
        let body = self.render(&page, &chrome, None);
        chrome.response(page.status, body, "no-store", headers)
    }

    pub(super) fn render(
        &self,
        page: &PageView,
        chrome: &PublicChrome,
        resource: Option<Resource<'_>>,
    ) -> String {
        let PublicChrome {
            theme,
            site,
            pages,
            session,
            ..
        } = chrome;
        let canonical = chrome.canonical(&page.canonical_path);
        let signed_in = matches!(session, Some(Some(_)));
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
            .unwrap_or_else(|| {
                if matches!(resource, Some(Resource::Post(_))) {
                    r#"["home","search","like","comment"]"#.into()
                } else {
                    r#"["home","search"]"#.into()
                }
            });
        let current = match resource {
            Some(Resource::Page(page)) => Some(page.slug.as_str()),
            _ => None,
        };
        let links = self.nav_links(pages, signed_in, current);
        let title = format!("{} - {}", page.title, site.site_name);
        let fallback_description = format!("{title}。刻印无法保存的记忆。");
        let context = match resource {
            Some(Resource::Post(post)) => {
                serde_json::json!({"kind":"post", "id":post.id, "slug":post.slug, "author_id":post.author_id})
            }
            Some(Resource::Page(page)) => {
                serde_json::json!({"kind":"page", "id":page.id, "slug":page.slug})
            }
            None => serde_json::json!({"kind": page.dock_kind}),
        };
        let title = html::escape(&title);
        let description = html::escape(
            page.description
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .map(str::trim)
                .unwrap_or(&fallback_description),
        );
        let canonical = html::escape(canonical.as_str());
        let favicon_head = html::escape(favicon.unwrap_or("/favicon.svg"));
        let favicon_dock = html::escape(favicon.unwrap_or("/still-ray.svg"));
        let site_name = html::escape(&site.site_name);
        let base_css = theme::base_css(theme);
        let custom_css = theme::for_style(&theme.css);
        let wallpaper_key = html::escape(&wallpaper_key);
        let context = html::escape(&context.to_string());
        let pinned = html::escape(&pinned);
        let footer = footer(theme, &site.site_name);
        let mut slots = vec![
            title.as_str(),
            &description,
            &canonical,
            &favicon_head,
            &favicon_dock,
            &site_name,
            &base_css,
            &custom_css,
            if theme.layout.posts == "cards" {
                "cards"
            } else {
                "list"
            },
            &source_attr,
            background_attr,
            &wallpaper_key,
            &context,
            &pinned,
            &links,
            &footer,
        ];
        if self.body {
            slots.push(&page.body);
        }
        let edit_link;
        if let Some(edit) = &self.edit {
            edit_link = match (session, resource) {
                (Some(Some((id, admin))), Some(Resource::Post(post)))
                    if *admin || *id == post.author_id =>
                {
                    edit.render(&[&format!("/admin/posts/{}", post.id)])
                }
                (Some(Some((_, true))), Some(Resource::Page(page))) => {
                    edit.render(&[&format!("/admin/pages/{}", page.id)])
                }
                _ => String::new(),
            };
            slots.push(&edit_link);
        }
        self.document.render(&slots)
    }

    fn nav_links(&self, pages: &[PageSummary], signed_in: bool, current: Option<&str>) -> String {
        let mut links = String::new();
        for page in pages.iter().filter(|page| page.show_in_nav) {
            let href = format!("/{}", encode_component(&page.slug));
            let choice = format!("page:{}", page.slug);
            let template = if current == Some(page.slug.as_str()) {
                self.current_link.as_ref().unwrap_or(&self.link)
            } else {
                &self.link
            };
            links.push_str(&template.render(&[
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

pub(super) struct PublicChrome {
    pub(super) config: Config,
    pub(super) theme: ThemePackage,
    site: SiteIdentity,
    pages: Vec<PageSummary>,
    // Outer option records a successful lookup for a cookie-bearing request.
    // An invalid or absent session does not produce administrative controls.
    session: Option<Option<(Uuid, bool)>>,
}

impl PublicChrome {
    pub(super) async fn load(state: &AppState, headers: &HeaderMap) -> Self {
        let config = state.config().await;
        let ((theme, site, pages), session) = tokio::join!(
            async {
                if let Some(db) = state.db_optional().await {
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
                        .map(|user| user.map(|user| (user.id, user.role == "admin")))
                } else {
                    None
                }
            }
        );
        Self {
            config,
            theme,
            site,
            pages,
            session,
        }
    }

    pub(super) fn canonical(&self, path: &str) -> Url {
        let base = self
            .config
            .public_site_url
            .as_deref()
            .and_then(|url| Url::parse(url).ok())
            .unwrap_or_else(|| {
                Url::parse("http://localhost:4321").expect("fixed default site URL")
            });
        let (path, query) = path
            .split_once('?')
            .map_or((path, None), |(path, query)| (path, Some(query)));
        let mut result = base;
        result.set_path(path);
        result.set_fragment(None);
        result.set_query(query);
        result
    }

    pub(super) fn response(
        &self,
        status: StatusCode,
        body: String,
        cache: &'static str,
        headers: &HeaderMap,
    ) -> Response {
        let mut response = (
            status,
            [(header::CACHE_CONTROL, cache), (header::VARY, "Cookie")],
            Html(body),
        )
            .into_response();
        if self.session.is_some() {
            let cookie = session::csrf_cookie(
                &session::csrf_token(headers),
                sloray_auth::cookie_is_secure(self.config.public_site_url.as_deref()),
            );
            if let Ok(value) = cookie.parse() {
                response.headers_mut().append(header::SET_COOKIE, value);
            }
        }
        response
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
