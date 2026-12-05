//! The read-only standalone page index never exposes editor notes or draft bodies.
use std::{fmt::Write, path::Path};

use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use sloray_content::{Actor, page_dto::PageList, pages};

use super::public_shell::{PageView, PublicChrome, PublicShell, encode_component};
use crate::{html::escape, routes::session, state::AppState};

pub(crate) struct AdminPagesShell {
    allowed: PublicShell,
    forbidden: PublicShell,
    unavailable: PublicShell,
}

impl AdminPagesShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            allowed: PublicShell::load_admin(
                dir,
                "admin-pages.html",
                "<!--sl:slot:admin-pages-body-->",
            )?,
            forbidden: PublicShell::load_fixed(dir, "admin-pages-forbidden.html")?,
            unavailable: PublicShell::load_fixed(dir, "admin-pages-unavailable.html")?,
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Response {
        let user = match session::optional_user(state, headers).await {
            Ok(Some(user)) if user.is_admin() => user,
            Ok(Some(user)) => {
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = Some(Some((user.id, false)));
                return render(
                    &self.forbidden,
                    &chrome,
                    headers,
                    &user.display_name,
                    StatusCode::FORBIDDEN,
                    String::new(),
                );
            }
            Ok(None) => {
                let chrome = PublicChrome::load_admin_redirect(state).await;
                let mut response =
                    chrome.response(StatusCode::FOUND, String::new(), "no-store", headers);
                response
                    .headers_mut()
                    .insert(header::LOCATION, HeaderValue::from_static("/login"));
                return response;
            }
            Err(error) => {
                tracing::warn!(%error, "administrator page list session unavailable");
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = None;
                return render(
                    &self.unavailable,
                    &chrome,
                    headers,
                    "",
                    StatusCode::SERVICE_UNAVAILABLE,
                    String::new(),
                );
            }
        };
        let cursor = url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
            .find(|(key, _)| key == "cursor")
            .map(|(_, value)| value)
            .filter(|value| !value.is_empty());
        let (chrome, result) = tokio::join!(PublicChrome::load_admin(state, user.id), async {
            let db = state.db().await?;
            Ok::<_, crate::AppError>(
                pages::admin_list(
                    &db,
                    Actor {
                        id: user.id,
                        admin: true,
                    },
                    cursor.as_deref(),
                    20,
                )
                .await?,
            )
        });
        let (status, body) = match result {
            Ok(page) => (StatusCode::OK, render_list(page)),
            Err(error) => (
                error.into_response().status(),
                r#"<p role="alert">页面服务暂时不可用，请稍后重试。</p>"#.into(),
            ),
        };
        render(
            &self.allowed,
            &chrome,
            headers,
            &user.display_name,
            status,
            body,
        )
    }
}

fn render(
    template: &PublicShell,
    chrome: &PublicChrome,
    headers: &HeaderMap,
    name: &str,
    status: StatusCode,
    body: String,
) -> Response {
    let page = PageView {
        title: "页面管理".into(),
        description: None,
        canonical_path: "/admin/pages".into(),
        body,
        status,
        dock_kind: "admin",
    };
    chrome.response(
        status,
        template.render_admin(&page, chrome, name),
        "no-store",
        headers,
    )
}

fn render_list(page: PageList) -> String {
    let mut output = String::new();
    if page.items.is_empty() {
        output.push_str(r#"<p class="card card-filled">还没有页面，点击「新建页面」开始。</p>"#);
    }
    output.push_str(r#"<ul class="content-list admin-page-list">"#);
    for page in page.items {
        let published = page.status == "published";
        let status = if published { "已发布" } else { "草稿" };
        let navigation = if page.show_in_nav {
            format!("导航排序 {}", page.nav_order)
        } else {
            "不显示在导航".into()
        };
        let title = escape(&page.title);
        let _ = write!(
            output,
            r#"<li><div class="page-list-symbol">{}</div><div class="page-list-detail"><a href="/admin/pages/{}" data-astro-prefetch="false">{title}</a><p class="hint meta-items"><span>/{}</span><span>{status}</span><span>{navigation}</span><span>版本 {}</span></p></div>"#,
            icon(&page.dock_icon),
            page.id,
            escape(&page.slug),
            page.version
        );
        if published {
            let href = escape(&encode_component(&page.slug));
            let _ = write!(
                output,
                r#"<a class="button-link text" href="/{href}" target="_blank" rel="noopener" aria-label="查看页面：{title}">{}查看页面</a>"#,
                icon("preview")
            );
        }
        output.push_str("</li>");
    }
    output.push_str("</ul>");
    if let Some(cursor) = page.next_cursor {
        let _ = write!(
            output,
            r#"<a href="?cursor={}">下一页</a>"#,
            escape(&encode_component(&cursor))
        );
    }
    output
}

fn icon(name: &str) -> String {
    let name = escape(name);
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}
