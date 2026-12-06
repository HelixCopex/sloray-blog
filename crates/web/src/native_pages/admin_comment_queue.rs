//! Read-only view of the comment queue. The caller authenticates and loads it.

use std::{collections::BTreeMap, fmt::Write};

use chrono::{Duration, SecondsFormat};
use sloray_content::activity_dto::{Comment, ReviewPage};
use uuid::Uuid;

use super::public_shell::encode_component;
use crate::html::escape;

const STATES: [(&str, &str, &str); 3] = [
    ("pending", "待审核", "没有待审核的评论"),
    ("approved", "已通过", "还没有已通过的评论"),
    ("spam", "垃圾评论", "没有垃圾评论"),
];

/// Renders the queue portion after its page header. `previews` is keyed by
/// comment ID and must contain only sanitized output from the comment preview
/// worker. Raw Markdown is never treated as HTML.
pub(super) fn render(
    page: Option<&ReviewPage>,
    status: &str,
    has_cursor: bool,
    previews: &BTreeMap<Uuid, String>,
) -> String {
    let &(status, _, empty) = STATES
        .iter()
        .find(|(id, _, _)| *id == status)
        .unwrap_or(&STATES[0]);
    let mut out = String::from(r#"<nav class="review-tabs" aria-label="评论状态">"#);
    for (id, label, _) in STATES {
        let current = if id == status {
            r#" aria-current="page""#
        } else {
            ""
        };
        let _ = write!(out, r#"<a href="?status={id}"{current}>{label}</a>"#);
    }
    out.push_str("</nav>");
    let Some(page) = page else {
        out.push_str(r#"<p role="alert">评论暂时不可用。</p>"#);
        return out;
    };

    let _ = write!(
        out,
        r#"<ul class="review-list" data-moderation data-queue="{status}">"#
    );
    for comment in &page.items {
        row(
            &mut out,
            page,
            comment,
            status,
            previews.get(&comment.id).map(String::as_str),
        );
    }
    out.push_str("</ul>");

    let hidden = if page.items.is_empty() { "" } else { " hidden" };
    let empty = if has_cursor {
        "本页没有更多评论"
    } else {
        empty
    };
    let _ = write!(
        out,
        r#"<div class="review-empty" data-review-empty{hidden}>{}<p>{empty}</p></div>"#,
        icon("comment")
    );
    if let Some(cursor) = page
        .next_cursor
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        let _ = write!(
            out,
            r#"<a class="button-link outlined" data-review-next href="?status={status}&amp;cursor={}">下一页</a>"#,
            escape(&encode_component(cursor))
        );
    }
    if has_cursor {
        let _ = write!(
            out,
            r#"<a class="button-link text" href="?status={status}">返回第一页</a>"#
        );
    }
    out
}

fn row(
    out: &mut String,
    page: &ReviewPage,
    comment: &Comment,
    status: &str,
    preview: Option<&str>,
) {
    let id = comment.id;
    let _ = write!(
        out,
        r#"<li class="review-surface review-item" data-id="{id}"><header>"#
    );
    author(out, comment);
    let local = comment
        .created_at
        .checked_add_signed(Duration::hours(8))
        .unwrap_or(comment.created_at);
    let _ = write!(
        out,
        r#"<time datetime="{}">{}</time></header>"#,
        comment
            .created_at
            .to_rfc3339_opts(SecondsFormat::AutoSi, true),
        local.format("%-Y年%-m月%-d日 %H:%M")
    );

    let detail = page.context.get(&id.to_string());
    if let Some(detail) = detail {
        let _ = write!(
            out,
            r#"<a class="review-post" href="/admin/posts/{}">{}{}</a>"#,
            comment.post_id,
            icon("article"),
            escape(&detail.post_title)
        );
    }
    if let Some(website) = comment
        .personal_website_url
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        let _ = write!(
            out,
            r#"<p class="review-website"><span>个人网站</span> {}</p>"#,
            escape(website)
        );
    }
    for quote in &comment.quotes {
        out.push_str(r#"<blockquote class="quote-card">"#);
        if quote.target_id.is_some() {
            let _ = write!(
                out,
                "{}：{}",
                escape(quote.author_name.as_deref().unwrap_or("null")),
                escape(quote.excerpt.as_deref().unwrap_or("null"))
            );
        } else {
            out.push_str("引用的评论已不可见");
        }
        out.push_str("</blockquote>");
    }
    if comment.body_format == "markdown_v1" {
        let _ = write!(
            out,
            r#"<div class="comment-markdown">{}</div>"#,
            preview.map_or_else(|| escape(&comment.body_md), str::to_owned)
        );
    } else {
        let _ = write!(
            out,
            r#"<p class="comment-body">{}</p>"#,
            escape(&comment.body_md)
        );
    }

    out.push_str("<footer>");
    if let Some(detail) = detail
        && let Some(reason) = detail
            .submission_reason
            .as_deref()
            .filter(|value| !value.is_empty())
    {
        let _ = write!(
            out,
            r#"<small class="review-reason">提交时{}"#,
            reason_label(reason)
        );
        if let Some(version) = detail.policy_version.filter(|value| *value != 0) {
            let _ = write!(out, "<span>（规则 v{version}）</span>");
        }
        out.push_str("</small>");
    }
    out.push_str(r#"<div class="review-actions">"#);
    if status != "approved" {
        let _ = write!(
            out,
            r#"<button type="button" class="tonal" data-status="approved">{}通过</button>"#,
            icon("check")
        );
    }
    if status != "pending" {
        out.push_str(
            r#"<button type="button" class="text" data-status="pending">移回待审核</button>"#,
        );
    }
    if status != "spam" {
        out.push_str(
            r#"<button type="button" class="text danger" data-status="spam">标记垃圾</button>"#,
        );
    }
    // Permanent deletion is offered only inside the spam tab, so a misplaced
    // click in the pending or approved lists stays reversible.
    if status == "spam" {
        let _ = write!(
            out,
            r#"<button type="button" class="text danger" data-delete>{}删除</button>"#,
            icon("delete")
        );
    }
    out.push_str("</div></footer></li>");
}

fn author(out: &mut String, comment: &Comment) {
    let first = comment
        .author_name
        .chars()
        .next()
        .map_or_else(String::new, |ch| ch.to_string());
    let _ = write!(
        out,
        r#"<span class="comment-identity"><span class="comment-avatar"><span aria-hidden="true">{}</span>"#,
        escape(&first)
    );
    if comment.has_avatar {
        let _ = write!(
            out,
            r#"<img width="40" height="40" loading="lazy" src="/api/v1/comments/{}/avatar" alt="">"#,
            comment.id
        );
    }
    let _ = write!(
        out,
        r#"</span><span class="comment-byline"><strong>{}</strong>"#,
        escape(&comment.author_name)
    );
    let role = match comment.site_role.as_deref() {
        Some("admin") => Some("站长"),
        Some("author") => Some("本站作者"),
        _ => None,
    };
    if let Some(proof) = role.or(comment
        .email_verified
        .then_some("本条评论由经 GitHub 验证的邮箱所有者发表"))
    {
        let class = if role.is_some() {
            "email-proof site-proof"
        } else {
            "email-proof"
        };
        let _ = write!(
            out,
            r#"<span class="{class}" role="img" aria-label="{proof}" title="{proof}">{}</span>"#,
            icon("check")
        );
    }
    if let Some(role) = role {
        let _ = write!(out, "<small>{role}</small>");
    }
    out.push_str("</span></span>");
}

fn reason_label(reason: &str) -> &'static str {
    match reason {
        "site_account" => "本站账号直接发布",
        "auto_approved" => "符合规则，自动放行",
        "manual" => "已转人工审核",
        "identity" => "发言身份需人工审核",
        "length" => "正文字数超限",
        "urls" => "网址数量超限",
        "quotes" => "引用评论数量超限",
        "term" => "命中留审词",
        _ => "已记录审核决定",
    }
}

fn icon(name: &'static str) -> String {
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}

#[cfg(test)]
mod tests;
