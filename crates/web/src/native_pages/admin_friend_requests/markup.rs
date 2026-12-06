//! Review-queue markup for the native friend-request admin page.
//!
//! Kept out of the shell so the request orchestration file stays below the
//! repository's per-file limit. The filter/notice/list/feedback semantics mirror
//! `web/src/pages/admin/friend-requests.astro`; all dynamic values still go
//! through [`crate::html::escape`].

use std::fmt::Write;

use chrono::Duration as TimeSpan;
use sloray_content::friend_requests::{FriendRequestList, RequestStatus};

use super::status_str;
use crate::html::escape;

fn icon(name: &str) -> String {
    let name = escape(name);
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}

pub(super) fn body_html(
    status: RequestStatus,
    problem: Option<(axum::http::StatusCode, String)>,
    list: Option<&FriendRequestList>,
    result: Option<&str>,
    csrf: &str,
    action: &str,
) -> String {
    let mut body =
        String::from(r#"<nav class="filters" data-admin-friend-requests aria-label="筛选申请">"#);
    for (key, label) in [
        ("pending", "待审核"),
        ("approved", "已收录"),
        ("rejected", "已拒绝"),
    ] {
        let current = key == status_str(status);
        if current {
            let _ = write!(
                body,
                r##"<a data-admin-friend-requests href="?status={key}" aria-current="page">{}{label}</a>"##,
                icon("check")
            );
        } else {
            let _ = write!(
                body,
                r#"<a data-admin-friend-requests href="?status={key}">{label}</a>"#
            );
        }
    }
    body.push_str("</nav>");
    if let Some((_, message)) = &problem {
        let _ = write!(
            body,
            r#"<p role="alert" class="notice err">{}</p>"#,
            escape(message)
        );
    } else if result == Some("generating") {
        body.push_str(
            r#"<p role="status" class="notice ok">已收录，页面生成后会自动显示友链。</p>"#,
        );
    } else if result == Some("approve") {
        body.push_str(r#"<p role="status" class="notice ok">已收录，友链已显示在所选分组。</p>"#);
    } else if result == Some("reject") {
        body.push_str(r#"<p role="status" class="notice ok">已拒绝这条申请。</p>"#);
    }
    let empty = match status {
        RequestStatus::Pending => "暂无待审核的友链申请。",
        RequestStatus::Approved => "还没有通过审核的申请。",
        RequestStatus::Rejected => "还没有被拒绝的申请。",
    };
    match list {
        Some(list) if list.items.is_empty() => {
            let _ = write!(
                body,
                r#"<div class="empty" data-admin-friend-requests>{}<p>{empty}</p></div>"#,
                icon("groups")
            );
        }
        Some(list) => {
            body.push_str(r#"<ul class="requests" data-admin-friend-requests>"#);
            for item in &list.items {
                render_item(&mut body, item, status, csrf, action);
            }
            body.push_str("</ul>");
            if let Some(cursor) = list.next_after {
                let mut next = url::form_urlencoded::Serializer::new(String::new());
                next.append_pair("status", status_str(status));
                next.append_pair("after", &cursor.to_string());
                let _ = write!(
                    body,
                    r#"<a class="button-link outlined" href="?{}">下一页</a>"#,
                    escape(&next.finish())
                );
            }
        }
        None => {}
    }
    body
}

fn render_item(
    body: &mut String,
    item: &sloray_content::friend_requests::FriendRequest,
    status: RequestStatus,
    csrf: &str,
    action: &str,
) {
    let name = escape(&item.name);
    let url = escape(&item.url);
    body.push_str("<li data-admin-friend-requests>");
    let _ = write!(
        body,
        r##"<div class="request-title" data-admin-friend-requests><span class="site-icon" data-admin-friend-requests>{}</span><div><h2 data-admin-friend-requests>{name}</h2><a data-admin-friend-requests href="{url}" target="_blank" rel="noopener noreferrer ugc">{url}{}</a></div></div>"##,
        icon("language"),
        icon("arrow_outward")
    );
    if !item.description.is_empty() {
        let _ = write!(body, "<p>{}</p>", escape(&item.description));
    }
    if let Some(avatar) = &item.avatar_url {
        let avatar = escape(avatar);
        let _ = write!(
            body,
            r#"<p class="avatar-url" data-admin-friend-requests>头像地址 · <a href="{avatar}" target="_blank" rel="noopener noreferrer ugc">{avatar}</a></p>"#
        );
    }
    let created = item
        .created_at
        .checked_add_signed(TimeSpan::hours(8))
        .unwrap_or(item.created_at);
    let _ = write!(
        body,
        r#"<div class="origin" data-admin-friend-requests><a href="/admin/pages/{}">{}</a><time datetime="{}">{}</time></div>"#,
        item.page_id,
        escape(&item.page_title),
        item.created_at.to_rfc3339(),
        created.format("%Y/%-m/%-d")
    );
    if matches!(status, RequestStatus::Pending) {
        let groups = item.groups.items();
        let _ = write!(
            body,
            r#"<form data-admin-friend-requests method="post" enctype="application/x-www-form-urlencoded" action="{}">"#,
            escape(action)
        );
        let _ = write!(
            body,
            r#"<input type="hidden" name="id" value="{}" /><input type="hidden" name="version" value="{}" /><input type="hidden" name="csrf_token" value="{}" />"#,
            item.id,
            item.page_version,
            escape(csrf)
        );
        if groups.is_empty() {
            body.push_str(
                r#"<p class="hint">请在该页面保留申请入口和有余位的友链分组，再发布页面。</p>"#,
            );
        } else {
            body.push_str(r#"<label data-admin-friend-requests>收录到<select data-admin-friend-requests name="group">"#);
            for group in groups {
                let _ = write!(
                    body,
                    r#"<option value="{}">{}</option>"#,
                    group.index,
                    escape(&group.title)
                );
            }
            body.push_str("</select></label>");
        }
        let _ = write!(
            body,
            r##"<div class="actions" data-admin-friend-requests><button class="filled" name="decision" value="approve"{}>{}收录</button><button class="outlined" name="decision" value="reject">{}拒绝</button></div>"##,
            if groups.is_empty() { " disabled" } else { "" },
            icon("check"),
            icon("close")
        );
        body.push_str("</form>");
    }
    body.push_str("</li>");
}
