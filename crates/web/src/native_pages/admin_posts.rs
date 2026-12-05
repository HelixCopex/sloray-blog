//! Read-only administrator post index. All editor forms and writes remain separate.
use std::{fmt::Write, path::Path};

use axum::{
    http::{HeaderMap, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use chrono::Duration;
use sloray_content::{Actor, dto::PostPage, posts};

use super::{
    public_shell::{PageView, PublicChrome, PublicShell, encode_component},
    template::Template,
};
use crate::{html::escape, routes::session, state::AppState};

pub(crate) struct AdminPostsShell {
    document: PublicShell,
    actions: Template,
    backfill: Template,
}

impl AdminPostsShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        let actions = std::fs::read_to_string(dir.join("partials/admin-posts-actions.html"))?;
        let backfill = std::fs::read_to_string(dir.join("partials/admin-posts-backfill.html"))?;
        Ok(Self {
            document: PublicShell::load_admin(
                dir,
                "admin-posts.html",
                "<!--sl:slot:admin-posts-body-->",
            )?,
            actions: Template::parse(&actions, &[("<!--sl:slot:admin-posts-backfill-->", 1)])?,
            backfill: Template::parse(&backfill, &[])?,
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
            Ok(Some(_)) => return guarded(StatusCode::FORBIDDEN, "请使用管理员账号登录。"),
            Ok(None) => {
                let chrome = PublicChrome::load_admin_redirect(state).await;
                let mut response =
                    chrome.response(StatusCode::FOUND, String::new(), "no-store", headers);
                response
                    .headers_mut()
                    .insert(header::LOCATION, header::HeaderValue::from_static("/login"));
                return response;
            }
            Err(error) => {
                tracing::warn!(%error, "administrator post list session unavailable");
                return guarded(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "服务暂时不可用，请稍后重试。",
                );
            }
        };
        let cursor = url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
            .find(|(key, _)| key == "cursor")
            .map(|(_, cursor)| cursor)
            .filter(|cursor| !cursor.is_empty());
        let (chrome, listing) = tokio::join!(PublicChrome::load_admin(state, user.id), async {
            let db = state.db().await?;
            Ok::<_, crate::AppError>(
                posts::admin_list(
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
        let mut body = self.actions.render(&[&if listing
            .as_ref()
            .is_ok_and(|page| !page.items.is_empty())
        {
            self.backfill.render(&[])
        } else {
            String::new()
        }]);
        let status = match listing {
            Ok(page) => {
                render_list(&mut body, page);
                StatusCode::OK
            }
            Err(error) => {
                tracing::warn!(%error, "administrator post list unavailable");
                body.push_str(r#"<p role="alert">服务暂时不可用，请稍后重试。</p>"#);
                StatusCode::SERVICE_UNAVAILABLE
            }
        };
        let page = PageView {
            title: "文章管理".into(),
            description: None,
            canonical_path: "/admin/posts".into(),
            body,
            status,
            dock_kind: "admin",
        };
        let body = self
            .document
            .render_admin(&page, &chrome, &user.display_name);
        chrome.response(status, body, "no-store", headers)
    }
}

fn guarded(status: StatusCode, message: &'static str) -> Response {
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::VARY, "Cookie"),
        ],
        message,
    )
        .into_response()
}

fn render_list(out: &mut String, page: PostPage) {
    if page.items.is_empty() {
        out.push_str(r#"<p class="card card-filled">还没有文章，点击“新建文章”开始写作。</p>"#);
    }
    out.push_str(r#"<ul class="content-list">"#);
    for post in page.items {
        let updated = post
            .updated_at
            .checked_add_signed(Duration::hours(8))
            .unwrap_or(post.updated_at);
        let status = match post.status.as_str() {
            "draft" => "草稿",
            "published" => "已发布",
            "scheduled" => "定时发布",
            _ => "",
        };
        let _ = write!(
            out,
            r#"<li><div><a href="/admin/posts/{}" data-astro-prefetch="false">{}</a><p class="hint meta-items"><span>{status}</span><span>版本 {}</span><span>更新于 {}</span></p></div>"#,
            post.id,
            escape(&post.title),
            post.version,
            updated.format("%-Y/%-m/%-d %H:%M:%S")
        );
        if post.status == "published" {
            let _ = write!(
                out,
                r#"<a href="/posts/{}" target="_blank" rel="noopener">查看文章</a>"#,
                escape(&encode_component(&post.slug))
            );
        }
        out.push_str("</li>");
    }
    out.push_str("</ul>");
    if let Some(cursor) = page.next_cursor {
        let _ = write!(
            out,
            r#"<a href="?cursor={}">下一页</a>"#,
            escape(&encode_component(&cursor))
        );
    }
}
