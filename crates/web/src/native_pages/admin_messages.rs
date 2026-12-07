//! Authenticated administrator guestbook-message queue. Reads the same
//! `guestbook::queue` data the JSON API serves and renders the review list,
//! tabs and pagination, mirroring `web/src/pages/admin/messages.astro`.
//!
//! Mutations stay JSON API operations: the rendered list carries the
//! `data-moderation` contract (`data-queue`, `data-endpoint`, `data-noun`) that
//! `web/src/lib/moderation.ts` binds to. Only the read path is native here.

use std::fmt::Write;
use std::path::Path;

use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Datelike, Duration, SecondsFormat, Timelike, Utc};
use sloray_content::Actor;
use sloray_content::guestbook::{self, GuestbookMessage, GuestbookReviewPage};

use super::public_shell::{PageView, PublicChrome, PublicShell, encode_component};
use crate::{error::AppError, html::escape, routes::session, state::AppState};

/// `default_limit` in `routes/guestbook.rs`; the queue clamps to 1..=50.
const PAGE_SIZE: u32 = 20;

struct ReviewState {
    id: &'static str,
    label: &'static str,
    empty: &'static str,
}

const STATES: [ReviewState; 3] = [
    ReviewState {
        id: "pending",
        label: "待审核",
        empty: "没有待审核的留言",
    },
    ReviewState {
        id: "approved",
        label: "已通过",
        empty: "还没有已通过的留言",
    },
    ReviewState {
        id: "spam",
        label: "垃圾留言",
        empty: "没有垃圾留言",
    },
];

pub(crate) struct AdminMessagesShell {
    allowed: PublicShell,
    unavailable: PublicShell,
}

impl AdminMessagesShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            allowed: PublicShell::load_admin(
                dir,
                "admin-messages.html",
                "<!--sl:slot:admin-messages-body-->",
            )?,
            unavailable: PublicShell::load_admin(
                dir,
                "admin-messages-unavailable.html",
                "<!--sl:slot:admin-messages-body-->",
            )?,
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
            Ok(Some(_)) => return guarded(StatusCode::FORBIDDEN, "权限不足"),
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
                // A failed session lookup is a server fault, not a login: render
                // the account-less unavailable shell instead of redirecting.
                tracing::warn!(%error, "administrator message page session unavailable");
                let current = current_state(query(uri, "status").as_deref());
                let cursor = query(uri, "cursor");
                let body = unavailable_body(current, cursor.as_deref());
                let chrome = PublicChrome::load_admin_guest(state).await;
                let page = view(body, StatusCode::SERVICE_UNAVAILABLE);
                return chrome.response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    self.unavailable.render_admin(&page, &chrome, ""),
                    "no-store",
                    headers,
                );
            }
        };

        let current = current_state(query(uri, "status").as_deref());
        let cursor = query(uri, "cursor");
        let chrome = PublicChrome::load_admin(state, user.id).await;
        let (body, status) = match load_queue(state, user.id, current.id, cursor.as_deref()).await {
            Ok(page) => (list_body(&page, current, cursor.as_deref()), StatusCode::OK),
            Err(error) => {
                tracing::warn!(%error, "administrator message queue unavailable");
                (
                    unavailable_body(current, cursor.as_deref()),
                    StatusCode::SERVICE_UNAVAILABLE,
                )
            }
        };
        let page = view(body, status);
        chrome.response(
            status,
            self.allowed
                .render_admin(&page, &chrome, &user.display_name),
            "no-store",
            headers,
        )
    }
}

async fn load_queue(
    state: &AppState,
    user_id: uuid::Uuid,
    status: &str,
    cursor: Option<&str>,
) -> Result<GuestbookReviewPage, AppError> {
    let db = state.db().await?;
    Ok(guestbook::queue(
        &db,
        Actor {
            id: user_id,
            admin: true,
        },
        status,
        cursor,
        PAGE_SIZE,
    )
    .await?)
}

fn view(body: String, status: StatusCode) -> PageView {
    PageView {
        title: "首页留言审核".into(),
        description: None,
        canonical_path: "/admin/messages".into(),
        body,
        status,
        dock_kind: "admin",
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

/// First value of `name` in the query string, ignoring empty values.
fn query(uri: &Uri, name: &str) -> Option<String> {
    url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
        .filter(|value| !value.is_empty())
}

/// Unknown or missing status falls back to the first tab, like `states[0]`.
fn current_state(status: Option<&str>) -> &'static ReviewState {
    status
        .and_then(|status| STATES.iter().find(|state| state.id == status))
        .unwrap_or(&STATES[0])
}

fn tabs(current: &ReviewState) -> String {
    let mut out = String::from(r#"<nav class="review-tabs" aria-label="留言状态">"#);
    for state in &STATES {
        if state.id == current.id {
            let _ = write!(
                out,
                r#"<a href="?status={}" aria-current="page">{}</a>"#,
                state.id, state.label
            );
        } else {
            let _ = write!(out, r#"<a href="?status={}">{}</a>"#, state.id, state.label);
        }
    }
    out.push_str("</nav>");
    out
}

fn unavailable_body(current: &ReviewState, _cursor: Option<&str>) -> String {
    let mut out = tabs(current);
    out.push_str(r#"<p role="alert">留言列表暂时不可用。</p>"#);
    out
}

fn list_body(page: &GuestbookReviewPage, current: &ReviewState, cursor: Option<&str>) -> String {
    let mut out = tabs(current);
    let _ = write!(
        out,
        r#"<ul class="review-list" data-moderation data-queue="{}" data-endpoint="/admin/messages" data-noun="留言">"#,
        current.id
    );
    for item in &page.items {
        render_item(&mut out, item, page, current);
    }
    out.push_str("</ul>");

    let hidden = if page.items.is_empty() { "" } else { " hidden" };
    let _ = write!(
        out,
        r#"<div class="review-empty" data-review-empty{hidden}>"#
    );
    out.push_str(&icon("comment"));
    let empty = if cursor.is_some() {
        "本页没有更多留言"
    } else {
        current.empty
    };
    let _ = write!(out, "<p>{}</p></div>", escape(empty));

    let queue_url = format!("?status={}", current.id);
    if let Some(next) = &page.next_cursor {
        let _ = write!(
            out,
            r#"<a class="button-link outlined" data-review-next href="{}&amp;cursor={}">下一页</a>"#,
            escape(&queue_url),
            escape(&encode_component(next)),
        );
    }
    if cursor.is_some() {
        let _ = write!(
            out,
            r#"<a class="button-link text" href="{}">返回第一页</a>"#,
            escape(&queue_url)
        );
    }
    out
}

fn render_item(
    out: &mut String,
    item: &GuestbookMessage,
    page: &GuestbookReviewPage,
    current: &ReviewState,
) {
    let role = match item.site_role.as_deref() {
        Some("admin") => Some("站长"),
        Some(value) if !value.is_empty() => Some("作者"),
        _ => None,
    };
    let first = item
        .author_name
        .trim()
        .chars()
        .next()
        .map_or_else(|| "客".to_string(), |ch| ch.to_string());

    let _ = write!(
        out,
        r#"<li class="review-surface review-item" data-id="{}">"#,
        item.id
    );
    out.push_str(r#"<header><span class="comment-identity">"#);
    let _ = write!(
        out,
        r#"<span class="comment-avatar"><span aria-hidden="true">{}</span>"#,
        escape(&first),
    );
    if item.has_avatar {
        let _ = write!(
            out,
            r#"<img width="40" height="40" loading="lazy" decoding="async" src="/api/v1/messages/{}/avatar" alt="">"#,
            item.id,
        );
    }
    out.push_str("</span>");
    out.push_str(r#"<span class="comment-byline"><strong>"#);
    out.push_str(&escape(&item.author_name));
    out.push_str("</strong>");
    if let Some(role) = role {
        out.push_str(r#"<span class="email-proof site-proof" aria-hidden="true">"#);
        out.push_str(&icon("check"));
        out.push_str("</span>");
        let _ = write!(out, "<small>{}</small>", escape(role));
    } else if item.email_verified {
        out.push_str(r#"<span class="email-proof" role="img" aria-label="GitHub 已验证邮箱" title="GitHub 已验证邮箱">"#);
        out.push_str(&icon("check"));
        out.push_str("</span>");
    }
    out.push_str("</span></span>");
    let _ = write!(
        out,
        r#"<time datetime="{}">{}</time>"#,
        escape(&iso(item.created_at)),
        local_date_time(item.created_at)
    );
    out.push_str("</header>");

    if let Some(url) = item.personal_website_url.as_deref() {
        let _ = write!(
            out,
            r#"<p class="review-website"><span>个人网站</span> {}</p>"#,
            escape(url)
        );
    }
    let _ = write!(out, r#"<p class="comment-body">{}</p>"#, escape(&item.body));

    out.push_str("<footer>");
    if let Some(detail) = page.context.get(&item.id.to_string())
        && let Some(reason) = detail.submission_reason.as_deref()
    {
        let _ = write!(
            out,
            r#"<small class="review-reason">提交时{}"#,
            escape(reason_label(reason))
        );
        if let Some(version) = detail.policy_version {
            let _ = write!(out, "<span>（规则 v{version}）</span>");
        }
        out.push_str("</small>");
    }
    out.push_str(r#"<div class="review-actions">"#);
    if current.id != "approved" {
        out.push_str(r#"<button type="button" class="tonal" data-status="approved">"#);
        out.push_str(&icon("check"));
        out.push_str("通过</button>");
    }
    if current.id != "pending" {
        out.push_str(
            r#"<button type="button" class="text" data-status="pending">移回待审核</button>"#,
        );
    }
    if current.id != "spam" {
        out.push_str(
            r#"<button type="button" class="text danger" data-status="spam">标记垃圾</button>"#,
        );
    }
    // Permanent deletion is offered only inside the spam tab, so a misplaced
    // click in the pending or approved lists stays reversible.
    if current.id == "spam" {
        out.push_str(r#"<button type="button" class="text danger" data-delete>"#);
        out.push_str(&icon("delete"));
        out.push_str("删除</button>");
    }
    out.push_str("</div></footer></li>");
}

fn reason_label(reason: &str) -> &'static str {
    match reason {
        "site_account" => "本站账号直接发布",
        "auto_approved" => "符合规则，自动放行",
        "manual" => "已转人工审核",
        "identity" => "发言身份需人工审核",
        "length" => "正文字数超限",
        "urls" => "网址数量超限",
        "quotes" => "引用数量超限",
        "term" => "命中留审词",
        _ => "已记录审核决定",
    }
}

/// Global sprite icon, matching `Icon.astro`.
fn icon(name: &'static str) -> String {
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}

/// Raw serialized timestamp for `datetime`, matching the API/chrono output.
fn iso(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

/// `Intl.DateTimeFormat('zh-CN', {dateStyle:'medium', timeStyle:'short'})` in
/// Asia/Shanghai: `2026年12月5日 19:13` (no DST; month/day unpadded).
fn local_date_time(value: DateTime<Utc>) -> String {
    let Some(local) = value.checked_add_signed(Duration::hours(8)) else {
        return String::new();
    };
    format!(
        "{}年{}月{}日 {:02}:{:02}",
        local.year(),
        local.month(),
        local.day(),
        local.hour(),
        local.minute(),
    )
}

#[cfg(test)]
mod tests;
