//! Shared build-time shell for public pages with request-time navigation.
pub(super) use super::public_chrome::PublicChrome;
use super::public_footer::footer;
use super::{template::Template, theme};
use crate::{html, page_response, state::AppState};
use axum::{
    http::{HeaderMap, StatusCode},
    response::Response,
};
use sloray_content::{
    dto::Post,
    page_dto::{Page, PageSummary},
};
use std::{fmt::Write, path::Path};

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
    masthead: bool,
    admin_layout: bool,
    account: bool,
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

    pub(super) fn load_home(dir: &Path) -> anyhow::Result<Self> {
        Self::load_parts(dir, "home.html", Some("<!--sl:slot:home-body-->"), None)
    }

    pub(super) fn load_admin(
        dir: &Path,
        file: &'static str,
        body_slot: &'static str,
    ) -> anyhow::Result<Self> {
        Self::load_parts(dir, file, Some(body_slot), None)
    }

    pub(super) fn load_admin_themes(dir: &Path, forbidden: bool) -> anyhow::Result<Self> {
        let file = if forbidden {
            "admin-themes-forbidden.html"
        } else {
            "admin-themes.html"
        };
        Self::load_parts(dir, file, None, None)
    }

    pub(super) fn load_admin_media(dir: &Path, file: &'static str) -> anyhow::Result<Self> {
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
        let admin_layout = file.starts_with("admin-");
        let account = admin_layout
            && file != "admin-themes-forbidden.html"
            && !file.ends_with("-unavailable.html");
        if admin_layout {
            slots.pop(); // BaseLayout omits the public footer in the admin shell.
        }
        if let Some(body_slot) = body_slot {
            slots.push((body_slot, 1));
        }
        let masthead = file == "home.html";
        if masthead {
            slots.push(("<!--sl:slot:home-masthead-->", 1));
        }
        if account {
            slots.push(("__SLORAY_ADMIN_ACCOUNT_NAME__", 1));
        }
        match file {
            "admin-post-editor.html" => slots.push(("<!--sl:slot:post-editor-dock-delete-->", 1)),
            "admin-page-editor.html" => slots.push(("<!--sl:slot:page-editor-dock-delete-->", 1)),
            _ => {}
        }
        let link = std::fs::read_to_string(dir.join("partials/nav-link.html"))?;
        let admin_file =
            if account || matches!(file, "page-preview.html" | "page-preview-unavailable.html") {
                "partials/admin-current-nav-link.html"
            } else {
                "partials/nav-admin-link.html"
            };
        let admin = std::fs::read_to_string(dir.join(admin_file))?;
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
            masthead,
            admin_layout,
            account,
        })
    }

    /// Serve a public read-only page.
    ///
    /// Anonymous visitors share one cached rendering per URL and content epoch;
    /// a session-bearing visitor always gets a freshly rendered, private
    /// response because the navigation and edit affordances depend on them.
    pub(super) async fn respond(
        &self,
        state: &AppState,
        uri: &axum::http::Uri,
        headers: &HeaderMap,
        page: PageView,
    ) -> Response {
        let status = page.status;
        if !page_response::anonymous(headers) {
            let chrome = PublicChrome::load(state, headers).await;
            let body = self.render(&page, &chrome, None);
            return chrome.response(status, body, "private, no-store", headers);
        }
        if status != StatusCode::OK {
            // Error and partial states stay uncached: they must recover as soon
            // as the underlying read succeeds again.
            let chrome = PublicChrome::load_public(state, headers, false).await;
            let body = self.render(&page, &chrome, None);
            return chrome.response(status, body, "no-store", headers);
        }
        let key = page_response::key(uri.path(), uri.query());
        page_response::respond(state, headers, key, async {
            let chrome = PublicChrome::load_public(state, headers, false).await;
            // These pages render from a single read; a failure surfaces as a
            // non-OK status and is handled before reaching the cache.
            page_response::Rendered::complete(self.render(&page, &chrome, None))
        })
        .await
    }

    pub(super) fn render(
        &self,
        page: &PageView,
        chrome: &PublicChrome,
        resource: Option<Resource<'_>>,
    ) -> String {
        self.render_parts(page, chrome, resource, "", None)
    }

    pub(super) fn render_home(
        &self,
        page: &PageView,
        chrome: &PublicChrome,
        masthead: &str,
    ) -> String {
        self.render_parts(page, chrome, None, masthead, None)
    }

    pub(super) fn render_admin(
        &self,
        page: &PageView,
        chrome: &PublicChrome,
        account_name: &str,
    ) -> String {
        self.render_parts(page, chrome, None, account_name, None)
    }

    pub(super) fn render_editor(
        &self,
        page: &PageView,
        chrome: &PublicChrome,
        name: &str,
        delete: &str,
    ) -> String {
        self.render_parts(page, chrome, None, name, Some(delete))
    }

    fn render_parts(
        &self,
        page: &PageView,
        chrome: &PublicChrome,
        resource: Option<Resource<'_>>,
        masthead: &str,
        editor_delete: Option<&str>,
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
                } else if matches!(page.dock_kind, "post-editor" | "page-editor") {
                    r#"["home","search","editor-save","editor-publish"]"#.into()
                } else {
                    r#"["home","search"]"#.into()
                }
            });
        let current = match resource {
            Some(Resource::Page(page)) => Some(page.slug.as_str()),
            _ => None,
        };
        let links = self.nav_links(pages, signed_in, current);
        let title = if self.masthead {
            site.site_name.clone()
        } else {
            format!("{} - {}", page.title, site.site_name)
        };
        let fallback_description = format!("{title}。刻印无法保存的记忆。");
        let context = match resource {
            Some(Resource::Post(post)) => {
                serde_json::json!({"kind":"post", "id":post.id, "slug":post.slug, "author_id":post.author_id})
            }
            Some(Resource::Page(page)) => {
                serde_json::json!({"kind":"page", "id":page.id, "slug":page.slug})
            }
            None => {
                serde_json::json!({"kind": if matches!(page.dock_kind, "post-editor" | "page-editor") { "admin" } else { page.dock_kind }})
            }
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
        ];
        if !self.admin_layout {
            slots.push(&footer);
        }
        if self.body {
            slots.push(&page.body);
        }
        if self.masthead {
            slots.push(masthead);
        }
        let account_name;
        if self.account {
            account_name = html::escape(masthead);
            slots.push(&account_name);
        }
        if let Some(delete) = editor_delete {
            slots.push(delete);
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
