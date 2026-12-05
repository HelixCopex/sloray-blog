//! Markup for the native discussion section, mirroring `Discussion.astro`,
//! `CommentAuthor.astro` and `CommentBody.astro`.

use std::collections::BTreeMap;
use std::fmt::Write;

use chrono::{DateTime, Datelike, Duration, SecondsFormat, Timelike, Utc};
use sloray_content::activity_dto::{Comment, CommentPage};
use sloray_content::dto::Post;
use uuid::Uuid;

use super::DiscussionQuery;
use crate::html::escape;

/// Build the discussion section, or `None` when a visible keyless Markdown
/// comment has no persisted body (i.e. the caller must hand off to Astro).
pub(super) fn render_section(
    post: &Post,
    path: &str,
    query: &DiscussionQuery,
    page: &CommentPage,
    bodies: &BTreeMap<Uuid, String>,
) -> Option<String> {
    let thread = query.thread;
    let mut out = open_section(post, path, thread);

    if page.items.is_empty() {
        out.push_str(if thread.is_some() {
            "<p>此处没有可见评论。</p>"
        } else {
            "<p>还没有评论。</p>"
        });
    } else {
        for comment in &page.items {
            // A withdrawn key is filtered out by `Discussion.astro`, never
            // rendered and never forced back to source.
            if let Some(key) = comment.render_key
                && !bodies.contains_key(&key)
            {
                continue;
            }
            render_comment(&mut out, comment, thread, bodies)?;
        }
    }

    if let Some(cursor) = &page.next_cursor {
        let mut params = Vec::new();
        if let Some(thread) = thread {
            params.push(format!("thread={thread}"));
        }
        params.push(format!("comments={cursor}"));
        let _ = write!(
            out,
            r#"<a href="?{}#discussion">{}</a>"#,
            escape(&params.join("&")),
            if thread.is_some() {
                "更多讨论"
            } else {
                "更早的评论"
            }
        );
    }

    out.push_str("</section>");
    Some(out)
}

/// The "评论暂时不可用。" section used for comment-read and parser failures.
pub(super) fn unavailable_section(post: &Post, path: &str, thread: Option<Uuid>) -> String {
    let mut out = open_section(post, path, thread);
    out.push_str("<p>评论暂时不可用。</p></section>");
    out
}

/// Section start, heading and optional "返回全部评论" link (no closing tag).
fn open_section(post: &Post, path: &str, thread: Option<Uuid>) -> String {
    let mut out = String::new();
    out.push_str(r#"<section id="discussion" class="discussion" data-post-id=""#);
    out.push_str(&escape(&post.id.to_string()));
    out.push_str(r#"" data-post-slug=""#);
    out.push_str(&escape(&post.slug));
    out.push('"');
    if let Some(thread) = thread {
        let _ = write!(out, r#" data-thread="{thread}""#);
    }
    out.push_str(r#" aria-label="读者讨论">"#);

    out.push_str(r#"<div class="discussion-heading"><h2>"#);
    out.push_str(if thread.is_some() {
        "讨论串"
    } else {
        "评论"
    });
    out.push_str(concat!(
        r#"</h2><button type="button" class="icon-button text" data-comment-help-open"#,
        r#" aria-controls="comment-help" aria-haspopup="dialog" aria-label="评论帮助""#,
        r#" title="评论帮助">"#,
    ));
    out.push_str(&icon("help"));
    out.push_str("</button></div>");

    if thread.is_some() {
        let _ = write!(
            out,
            r#"<a href="{}#discussion">返回全部评论</a>"#,
            escape(path)
        );
    }
    out
}

/// One `<article>` for a comment. Returns `None` (→ Legacy) only when a keyless
/// Markdown comment has no body.
fn render_comment(
    out: &mut String,
    comment: &Comment,
    thread: Option<Uuid>,
    bodies: &BTreeMap<Uuid, String>,
) -> Option<()> {
    let id = comment.id;
    let _ = write!(
        out,
        r#"<article id="comment-{id}" data-comment-id="{id}" data-thread-id="{}" aria-label="{}的评论">"#,
        comment.thread_id,
        escape(&comment.author_name),
    );

    out.push_str(r#"<p class="comment-meta">"#);
    out.push_str(&render_author(comment));
    out.push(' ');
    let _ = write!(
        out,
        r#"<time datetime="{}">{}</time></p>"#,
        escape(&iso(comment.created_at)),
        local_time(comment.created_at),
    );

    for quote in &comment.quotes {
        out.push_str(r#"<blockquote class="quote-card">"#);
        match quote.target_id {
            Some(target) => {
                let href = match quote.thread_id {
                    Some(quote_thread) => {
                        format!("?thread={quote_thread}&focus={target}#comment-{target}")
                    }
                    None => format!("?focus={target}#comment-{target}"),
                };
                let _ = write!(
                    out,
                    r#"<a href="{}">{}：{}</a>"#,
                    escape(&href),
                    escape(quote.author_name.as_deref().unwrap_or("")),
                    escape(quote.excerpt.as_deref().unwrap_or("")),
                );
            }
            None => out.push_str("引用的评论已不可见"),
        }
        out.push_str("</blockquote>");
    }

    render_body(out, comment, bodies)?;

    out.push_str(r#"<footer><button type="button" class="text" data-quote=""#);
    out.push_str(&id.to_string());
    out.push_str(r#"">"#);
    out.push_str(&icon("format_quote"));
    out.push_str("引用</button>");
    if thread.is_none() {
        let _ = write!(
            out,
            r#"<a class="button-link text" href="?thread={}#discussion">只看此串</a>"#,
            comment.thread_id,
        );
    }
    out.push_str("</footer></article>");
    Some(())
}

/// `CommentAuthor.astro`: avatar (link when a safe personal website exists),
/// name, email/role badge and role label.
fn render_author(comment: &Comment) -> String {
    let role = match comment.site_role.as_deref() {
        Some("admin") => "站长",
        Some("author") => "本站作者",
        _ => "",
    };
    let proof = if !role.is_empty() {
        role
    } else if comment.email_verified {
        "本条评论由经 GitHub 验证的邮箱所有者发表"
    } else {
        ""
    };
    let href = if role.is_empty() {
        comment_website(comment.personal_website_url.as_deref())
    } else {
        None
    };
    let label = href
        .as_ref()
        .map(|_| format!("访问{}的个人网站", comment.author_name));

    let mut out = String::new();
    out.push_str(r#"<span class="comment-identity">"#);
    match &href {
        Some(url) => {
            let label = label.as_deref().unwrap_or("");
            let _ = write!(
                out,
                r#"<a class="comment-avatar" href="{}" target="_blank" rel="ugc nofollow noopener noreferrer" aria-label="{}" title="{}">"#,
                escape(url),
                escape(label),
                escape(label),
            );
        }
        None => out.push_str(r#"<span class="comment-avatar">"#),
    }
    out.push_str(r#"<span aria-hidden="true">"#);
    if let Some(first) = comment.author_name.chars().next() {
        out.push_str(&escape(&first.to_string()));
    }
    out.push_str("</span>");
    if comment.has_avatar {
        let _ = write!(
            out,
            r#"<img width="40" height="40" loading="lazy" src="/api/v1/comments/{}/avatar" alt="">"#,
            comment.id,
        );
    }
    out.push_str(if href.is_some() { "</a>" } else { "</span>" });

    out.push_str(r#"<span class="comment-byline"><strong>"#);
    out.push_str(&escape(&comment.author_name));
    out.push_str("</strong>");
    if !proof.is_empty() {
        let class = if role.is_empty() {
            "email-proof"
        } else {
            "email-proof site-proof"
        };
        let _ = write!(
            out,
            r#"<span class="{class}" role="img" aria-label="{}" title="{}">"#,
            escape(proof),
            escape(proof),
        );
        out.push_str(&icon("check"));
        out.push_str("</span>");
    }
    if !role.is_empty() {
        let _ = write!(out, "<small>{}</small>", escape(role));
    }
    out.push_str("</span></span>");
    out
}

/// `CommentBody.astro`: persisted Markdown HTML, or the legacy plain-text /
/// Markdown fallbacks. A keyless `markdown_v1` comment yields `None`.
fn render_body(out: &mut String, comment: &Comment, bodies: &BTreeMap<Uuid, String>) -> Option<()> {
    let html = comment.render_key.and_then(|key| bodies.get(&key));
    if comment.body_format == "markdown_v1" {
        out.push_str(r#"<div class="comment-markdown">"#);
        out.push_str(html?);
        out.push_str("</div>");
    } else if let Some(html) = html {
        out.push_str(r#"<p class="comment-body">"#);
        out.push_str(html);
        out.push_str("</p>");
    } else {
        out.push_str(r#"<p class="comment-body">"#);
        out.push_str(&escape(&comment.body_md));
        out.push_str("</p>");
    }
    Some(())
}

/// `commentWebsite` in `web/src/lib/comment-website.ts`: only a complete,
/// credential-free HTTP(S) URL becomes an interactive avatar link.
pub(super) fn comment_website(value: Option<&str>) -> Option<String> {
    let raw = value?.trim();
    if raw.is_empty()
        || raw.len() > 2048
        || raw
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || ch == '\\')
    {
        return None;
    }
    let (scheme, rest) = raw.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let parsed = url::Url::parse(raw).ok()?;
    if !parsed.has_host()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.as_str().len() > 2048
    {
        return None;
    }
    Some(parsed.into())
}

/// Global sprite icon, matching `Icon.astro`.
fn icon(name: &'static str) -> String {
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}

/// Raw serialized timestamp for the `datetime` attribute, matching chrono's
/// serde output (and therefore what Astro writes today).
fn iso(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

/// Visible `toLocaleString('zh-CN', {timeZone:'Asia/Shanghai'})` text. The zone
/// has no DST, so a fixed +08:00 matches `Intl`; month and day are unpadded.
fn local_time(value: DateTime<Utc>) -> String {
    let Some(local) = value.checked_add_signed(Duration::hours(8)) else {
        return String::new();
    };
    format!(
        "{}/{}/{} {:02}:{:02}:{:02}",
        local.year(),
        local.month(),
        local.day(),
        local.hour(),
        local.minute(),
        local.second(),
    )
}
