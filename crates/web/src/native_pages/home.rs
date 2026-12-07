//! Native home and same-origin widget fragment representations.
use std::{fmt::Write, path::Path};

use axum::{
    http::{HeaderMap, StatusCode, Uri, header},
    response::{Html, IntoResponse, Response},
};
use sea_orm::DatabaseConnection;
use sloray_auth::profile::{self, PublicOwner};
use sloray_content::{
    dto::PostPage,
    guestbook, posts,
    tag_network::{self, TagNetwork},
    theme_dto::{HomeWidget, ThemePackage},
    themes,
};

use super::{
    home_guestbook_list, home_posts, home_rows, home_widget_body,
    public_shell::{PageView, PublicChrome, PublicShell},
    template::Template,
    theme,
};
use crate::{html::escape, page_response, routes::content, state::AppState};

pub(crate) struct HomeShell {
    document: PublicShell,
    guestbook: Template,
}

impl HomeShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        let guestbook = std::fs::read_to_string(dir.join("partials/home-guestbook-loading.html"))?;
        Ok(Self {
            document: PublicShell::load_home(dir)?,
            guestbook: Template::parse(
                &guestbook,
                &[
                    ("<!--sl:slot:home-guestbook-intro-->", 1),
                    ("<!--sl:slot:home-guestbook-list-->", 1),
                ],
            )?,
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Response {
        // A visitor carrying a session gets the session-aware page (admin
        // navigation, edit affordances). Anonymous visitors — and every repeat
        // read afterwards — share one set of bytes keyed by the public content
        // epoch, so the six database round trips happen once per write.
        if !page_response::anonymous(headers) {
            let (rendered, csrf) = self.render(state, uri, headers, true).await;
            return page_response::private(rendered.html, csrf.as_deref());
        }
        // Countdown dates are computed in Shanghai. At midnight, use a fresh
        // document even if no content write has advanced the epoch.
        let day = (chrono::Utc::now() + chrono::Duration::hours(8)).date_naive();
        let key = page_response::key(&format!("home:{day}"), uri.query());
        page_response::respond(state, headers, key, async {
            self.render(state, uri, headers, false).await.0
        })
        .await
    }

    /// Render the complete home document. `signed_in` decides whether the
    /// session-dependent parts (admin navigation, CSRF cookie) are included;
    /// only the anonymous rendering may be cached or shared.
    async fn render(
        &self,
        state: &AppState,
        uri: &Uri,
        headers: &HeaderMap,
        signed_in: bool,
    ) -> (page_response::Rendered, Option<String>) {
        let query = params(uri);
        let cursor = query
            .iter()
            .find(|(key, _)| key == "cursor")
            .map(|(_, value)| value.as_str())
            .filter(|value| !value.is_empty());
        let previous_year = query
            .iter()
            .find(|(key, _)| key == "previous_year")
            .map(|(_, value)| value.as_str());
        let db = state.db_optional().await;
        let (chrome, listing, author, network) = tokio::join!(
            PublicChrome::load_public(state, headers, signed_in),
            post_page(state, db.as_ref(), cursor),
            async { profile::public_owner(db.as_ref()?).await.ok() },
            async { tag_network::network(db.as_ref()?).await.ok() },
        );
        let rows = home_rows::rows(&chrome.theme);
        let has_hero = rows.iter().any(|row| row.kind == "hero");
        // A failed sub-read renders a placeholder instead of its data. Such a page
        // must not be stored for the whole epoch: the epoch only moves on content
        // writes, so a transient database error would be served until the next
        // publish. Treat a missing article listing or tag network as degraded.
        let complete =
            chrome.complete && author.is_some() && listing.is_some() && network.is_some();
        let mut body = String::from(r#"<ol class="home-stream" role="list">"#);
        for (index, row) in rows.iter().enumerate() {
            body.push_str(r#"<li class="home-row">"#);
            match row.kind.as_str() {
                "hero" => hero(&mut body, &row.title, &chrome.theme, &chrome.site.site_name),
                "posts" => body.push_str(&home_posts::render(
                    listing.as_ref(),
                    has_hero,
                    &row.title,
                    cursor.and(previous_year),
                )),
                "widgets" => {
                    let title = if row.title.is_empty() {
                        "首页小组件"
                    } else {
                        &row.title
                    };
                    let _ = write!(
                        body,
                        r#"<section class="widget-region" aria-label="{}">"#,
                        escape(title)
                    );
                    if !row.title.is_empty() {
                        let _ = write!(body, "<h2>{}</h2>", escape(&row.title));
                    }
                    body.push_str(r#"<div class="widget-grid">"#);
                    for (offset, widget) in row.widgets.iter().enumerate() {
                        body.push_str(&self.card(
                            widget,
                            index,
                            offset,
                            !row.title.is_empty(),
                            network.as_ref(),
                        ));
                    }
                    body.push_str("</div></section>");
                }
                _ => {}
            }
            body.push_str("</li>");
        }
        body.push_str("</ol>");
        let masthead = masthead(
            author.flatten().as_ref(),
            &chrome.theme,
            &chrome.site.site_name,
        );
        let page = PageView {
            title: chrome.site.site_name.clone(),
            description: None,
            canonical_path: "/".into(),
            body,
            status: StatusCode::OK,
            dock_kind: "home",
        };
        let html = self.document.render_home(&page, &chrome, &masthead);
        // The CSRF cookie is only issued to a session-bearing visitor; the
        // anonymous bytes must stay identical for every reader so they can be
        // shared between requests.
        let csrf = signed_in.then(|| {
            crate::routes::session::csrf_cookie(
                &crate::routes::session::csrf_token(headers),
                sloray_auth::cookie_is_secure(chrome.config.public_site_url.as_deref()),
            )
        });
        let rendered = if complete {
            page_response::Rendered::complete(html)
        } else {
            page_response::Rendered::degraded(html)
        };
        (rendered, csrf)
    }

    pub(crate) async fn fragment(
        &self,
        state: &AppState,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Response {
        let key = page_response::key("/fragments/widgets", uri.query());
        page_response::respond_try(state, headers, key, async {
            let query = params(uri);
            let index = |wanted: &str| {
                query
                    .iter()
                    .find(|(key, _)| key == wanted)
                    .map(|(_, v)| v.as_str())
                    .filter(|v| {
                        !v.is_empty() && v.len() <= 2 && v.bytes().all(|b| b.is_ascii_digit())
                    })
                    .and_then(|v| v.parse::<usize>().ok())
            };
            let db = state.db_optional().await;
            let theme = match &db {
                Some(db) => themes::state(db).await.ok().map(|item| item.package),
                None => None,
            };
            let theme_complete = theme.is_some();
            let theme = theme.unwrap_or_default();
            let rows = home_rows::rows(&theme);
            let row = index("row").and_then(|index| rows.get(index));
            let found = row.and_then(|row| {
                index("widget")
                    .and_then(|index| row.widgets.get(index))
                    .map(|widget| (row, widget))
            });
            let Some((row, widget)) = found else {
                return Err(Box::new(
                    (
                        StatusCode::NOT_FOUND,
                        [(header::CACHE_CONTROL, "no-store")],
                        Html("<p>小组件配置已变化，请刷新首页。</p>"),
                    )
                        .into_response(),
                ));
            };
            let subheading = !row.title.is_empty();
            // The countdown prints a day difference derived from the wall clock, not
            // from the content epoch, so it cannot share a cache entry across a
            // midnight boundary. Every other widget is a pure function of the DB.
            if widget.kind == "countdown" {
                let body = self.widget_body(widget, false, None, None);
                return Err(Box::new(
                    (
                        StatusCode::OK,
                        [(header::CACHE_CONTROL, "no-store")],
                        Html(widget_heading(widget, subheading) + &body),
                    )
                        .into_response(),
                ));
            }
            let network = if widget.kind == "tags" {
                match &db {
                    Some(db) => tag_network::network(db).await.ok(),
                    None => None,
                }
            } else {
                None
            };
            let messages = if widget.kind == "messages" {
                match &db {
                    Some(db) => guestbook::list(db, None, 6).await.ok(),
                    None => None,
                }
            } else {
                None
            };
            let complete = match widget.kind.as_str() {
                "tags" => network.is_some(),
                "messages" => messages.is_some(),
                _ => true,
            };
            let body = self.widget_body(widget, false, network.as_ref(), messages.as_ref());
            let html = widget_heading(widget, subheading) + &body;
            if complete && theme_complete && page_response::anonymous(headers) {
                Ok(html)
            } else {
                Err(Box::new(
                    ([(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
                ))
            }
        })
        .await
    }

    fn card(
        &self,
        widget: &HomeWidget,
        row: usize,
        index: usize,
        subheading: bool,
        network: Option<&TagNetwork>,
    ) -> String {
        let Some((label, _)) = home_rows::widget_meta(&widget.kind) else {
            return String::new();
        };
        let title = if widget.title.is_empty() {
            label
        } else {
            &widget.title
        };
        let deferred = matches!(widget.kind.as_str(), "messages" | "note");
        let marker = if deferred {
            r#" data-widget-deferred="true""#
        } else {
            ""
        };
        let heading = widget_heading(widget, subheading);
        let body = self.widget_body(widget, deferred, network, None);
        format!(
            r#"<widget-card class="home-widget card-filled" data-source="/fragments/widgets?row={row}&amp;widget={index}"{marker}>{heading}<div data-widget-content>{body}</div><button type="button" class="icon-button text widget-refresh" disabled aria-label="刷新{}" data-widget-refresh>{}</button></widget-card>"#,
            escape(title),
            icon("refresh")
        )
    }

    fn widget_body(
        &self,
        widget: &HomeWidget,
        loading: bool,
        network: Option<&TagNetwork>,
        messages: Option<&guestbook::GuestbookPage>,
    ) -> String {
        let missing = (widget.kind == "tags" && network.is_none())
            || (widget.kind == "messages" && !loading && messages.is_none());
        let marker = if loading {
            r#" data-widget-placeholder="true""#
        } else {
            r#" data-widget-loaded="true""#
        };
        let error = if missing {
            r#" data-widget-error="true""#
        } else {
            ""
        };
        let content = match widget.kind.as_str() {
            "messages" => {
                let intro = if widget.text.is_empty() {
                    String::new()
                } else {
                    format!(r#"<p class="guestbook-intro">{}</p>"#, escape(&widget.text))
                };
                let state = if loading {
                    home_guestbook_list::GuestbookListState::Loading
                } else if let Some(messages) = messages {
                    home_guestbook_list::GuestbookListState::Loaded(messages)
                } else {
                    home_guestbook_list::GuestbookListState::Unavailable
                };
                self.guestbook
                    .render(&[&intro, &home_guestbook_list::render(state)])
            }
            "tags" => network.map_or_else(
                || home_widget_body::TAG_NETWORK_UNAVAILABLE.into(),
                home_widget_body::tag_network,
            ),
            "countdown" => home_widget_body::countdown(&widget.items, chrono::Utc::now()),
            "note" => home_widget_body::note(&widget.text),
            _ => String::new(),
        };
        format!(
            r#"<div class="widget-body" data-kind="{}"{marker}{error}>{content}</div>"#,
            escape(&widget.kind)
        )
    }
}

async fn post_page(
    state: &AppState,
    db: Option<&DatabaseConnection>,
    cursor: Option<&str>,
) -> Option<PostPage> {
    let db = db?;
    let mut page = posts::list(db, cursor, None, 20).await.ok()?;
    content::attach_cover_variants(state, db, &mut page).await;
    Some(page)
}

fn params(uri: &Uri) -> Vec<(String, String)> {
    url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
        .into_owned()
        .collect()
}

fn hero(body: &mut String, title: &str, theme: &ThemePackage, site: &str) {
    let title = [title, &theme.layout.hero_title, site]
        .into_iter()
        .find(|title| !title.is_empty())
        .unwrap_or("静缐数据库");
    let _ = write!(body, r#"<section class="hero"><h1>{}</h1>"#, escape(title));
    if !theme.layout.hero_description.is_empty() {
        let _ = write!(body, "<p>{}</p>", escape(&theme.layout.hero_description));
    }
    body.push_str("</section>");
}

fn masthead(author: Option<&PublicOwner>, theme: &ThemePackage, site: &str) -> String {
    let name = author
        .map(|author| author.display_name.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or(site);
    let monogram = escape(&name.trim().chars().next().unwrap_or('静').to_string());
    let slogan = theme.layout.hero_description.trim();
    let slogan = if slogan.is_empty() {
        "刻印无法保存的记忆。"
    } else {
        slogan
    };
    let wallpaper = theme
        .background
        .as_ref()
        .is_some_and(|background| theme::safe_image_url(&background.image_url));
    let (marker, layer) = if wallpaper {
        (
            " data-has-wallpaper",
            r#"<div class="home-masthead-wallpaper" aria-hidden="true"><div class="home-masthead-wallpaper-media"></div></div>"#,
        )
    } else {
        ("", "")
    };
    let avatar = if author.is_some_and(|author| author.has_avatar) {
        r#"<img src="/api/v1/site/avatar" alt="" width="76" height="76" decoding="async">"#
    } else {
        ""
    };
    format!(
        r#"<home-masthead class="home-masthead" role="region" aria-label="作者简介"{marker}>{layer}<div class="home-masthead-inner"><div class="home-masthead-profile"><span class="home-masthead-avatar" aria-hidden="true"><span class="home-masthead-monogram">{monogram}</span>{avatar}</span><div class="home-masthead-copy"><p class="home-masthead-name">{}</p><p class="home-masthead-slogan">{}</p></div></div></div></home-masthead>"#,
        escape(name),
        escape(slogan)
    )
}

fn widget_heading(widget: &HomeWidget, subheading: bool) -> String {
    let Some((label, glyph)) = home_rows::widget_meta(&widget.kind) else {
        return String::new();
    };
    let tag = if subheading { "h3" } else { "h2" };
    let title = if widget.title.is_empty() {
        label
    } else {
        &widget.title
    };
    format!(
        r#"<div class="widget-heading"><span class="widget-icon">{}</span><{tag}>{}</{tag}></div>"#,
        icon(glyph),
        escape(title)
    )
}

fn icon(name: &'static str) -> String {
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}
