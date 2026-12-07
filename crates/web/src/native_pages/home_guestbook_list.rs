//! Request-time guestbook result area for the native home page.
//!
//! Mirrors the conditional after the composer in `GuestbookWidget.astro`
//! (lines ~89–129): the loading skeleton, the unavailable notice, the message
//! `<ol data-guestbook-list>` with its optional "查看更多留言" button, and the
//! empty-state paragraph.
//!
//! The shared generated template keeps the `.guestbook` wrapper, the intro
//! paragraph and the `details.guestbook-compose` composer. This module only
//! produces the fragment that is spliced in after them, so it must not repeat
//! those wrappers.
//!
//! Every dynamic value goes through [`escape`]. Safe links reuse the same
//! credential-free HTTP(S) rule as `commentWebsite` in
//! `web/src/lib/comment-website.ts`; timestamps use `chrono`, already a
//! dependency, matching the `Intl.DateTimeFormat('zh-CN', …)` output.

use std::fmt::Write;

use chrono::{DateTime, Datelike, Duration, SecondsFormat, Timelike, Utc};
use sloray_content::guestbook::{GuestbookMessage, GuestbookPage};

use crate::html::escape;

/// The SSR state of the guestbook result area.
pub(super) enum GuestbookListState<'a> {
    /// Deferred widget: render the skeleton until the client fetches messages.
    Loading,
    /// The message read failed; render the refresh notice.
    Unavailable,
    /// A loaded page. An empty `items` list renders the empty-state paragraph.
    Loaded(&'a GuestbookPage),
}

/// Render the guestbook result-area fragment (no `.guestbook` wrapper, intro or
/// composer).
pub(super) fn render(state: GuestbookListState<'_>) -> String {
    match state {
        GuestbookListState::Loading => loading(),
        GuestbookListState::Unavailable => unavailable(),
        GuestbookListState::Loaded(page) if page.items.is_empty() => empty(),
        GuestbookListState::Loaded(page) => list(page),
    }
}

fn loading() -> String {
    concat!(
        r#"<div class="guestbook-skeleton" aria-hidden="true"><span></span></div>"#,
        r#"<span class="widget-loading-label" role="status">正在载入留言…</span>"#,
        r#"<noscript><p class="hint">启用 JavaScript 后可查看留言列表。</p></noscript>"#,
    )
    .to_owned()
}

fn unavailable() -> String {
    r#"<p role="alert">暂时无法读取留言，点击刷新重试。</p>"#.to_owned()
}

fn empty() -> String {
    r#"<p class="guestbook-empty">还没有留言，来写下第一条吧。</p>"#.to_owned()
}

fn list(page: &GuestbookPage) -> String {
    let mut out = String::from(r#"<ol class="guestbook-list" data-guestbook-list role="list">"#);
    for item in &page.items {
        render_item(&mut out, item);
    }
    out.push_str("</ol>");
    if let Some(cursor) = page
        .next_cursor
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        let _ = write!(
            out,
            r#"<button type="button" class="tonal guestbook-more" data-guestbook-more data-cursor="{}">查看更多留言</button>"#,
            escape(cursor),
        );
    }
    out
}

fn render_item(out: &mut String, item: &GuestbookMessage) {
    // `site_role || undefined`: an empty role behaves like null everywhere.
    let site_role = item.site_role.as_deref().filter(|value| !value.is_empty());

    out.push_str(r#"<li class="guestbook-item"><div class="guestbook-item-head">"#);

    out.push_str(r#"<span class="guestbook-avatar""#);
    if let Some(role) = site_role {
        let _ = write!(out, r#" data-role="{}""#, escape(role));
    }
    out.push_str(r#" aria-hidden="true">"#);
    // `Array.from(item.author_name.trim())[0] ?? '客'`.
    let initial = item.author_name.trim().chars().next().unwrap_or('客');
    out.push_str(&escape(&initial.to_string()));
    if item.has_avatar {
        // The initial stays underneath as the fallback while the image loads and
        // when the provider had no image. The image is decorative: the author
        // name next to it is the accessible label.
        let _ = write!(
            out,
            r#"<img width="32" height="32" loading="lazy" decoding="async" src="/api/v1/messages/{}/avatar" alt="">"#,
            item.id,
        );
    }
    out.push_str("</span>");

    out.push_str(r#"<span class="guestbook-author-group">"#);
    match comment_website(item.personal_website_url.as_deref()) {
        Some(url) => {
            let _ = write!(
                out,
                r#"<a class="guestbook-author" href="{}" target="_blank" rel="noopener noreferrer ugc">{}</a>"#,
                escape(&url),
                escape(&item.author_name),
            );
        }
        None => {
            let _ = write!(
                out,
                r#"<strong class="guestbook-author">{}</strong>"#,
                escape(&item.author_name),
            );
        }
    }
    if let Some(label) = role_label(site_role) {
        badge(out, label, true);
    } else if item.email_verified {
        badge(out, "GitHub 已验证邮箱", false);
    }
    out.push_str("</span>");

    let _ = write!(
        out,
        r#"<time class="guestbook-time" datetime="{}" title="{}">{}</time>"#,
        escape(&iso(item.created_at)),
        escape(&full_date(item.created_at)),
        escape(&short_date(item.created_at)),
    );

    out.push_str(r#"</div><p class="guestbook-body">"#);
    out.push_str(&escape(&item.body));
    out.push_str("</p></li>");
}

/// Role badge label: `站长` for admin, `作者` for any other non-empty role.
fn role_label(site_role: Option<&str>) -> Option<&'static str> {
    match site_role {
        Some("admin") => Some("站长"),
        Some(_) => Some("作者"),
        None => None,
    }
}

fn badge(out: &mut String, label: &str, site: bool) {
    let class = if site {
        "email-proof site-proof"
    } else {
        "email-proof"
    };
    let _ = write!(
        out,
        r#"<span class="{class}" role="img" aria-label="{}" title="{}">"#,
        escape(label),
        escape(label),
    );
    out.push_str(&icon("check"));
    out.push_str("</span>");
}

/// Global sprite icon, matching `Icon.astro`.
fn icon(name: &'static str) -> String {
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}

/// Raw serialized timestamp for the `datetime` attribute, matching chrono's
/// serde output (and therefore the JSON the browser's `new Date()` receives).
fn iso(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

/// `Intl.DateTimeFormat('zh-CN', {timeZone:'Asia/Shanghai', year:'numeric',
/// month:'2-digit', day:'2-digit'})`, i.e. `2026/12/05`. Asia/Shanghai has no
/// DST, so a fixed +08:00 matches `Intl`.
fn short_date(value: DateTime<Utc>) -> String {
    match value.checked_add_signed(Duration::hours(8)) {
        Some(local) => format!("{}/{:02}/{:02}", local.year(), local.month(), local.day()),
        None => String::new(),
    }
}

/// `Intl.DateTimeFormat('zh-CN', {timeZone:'Asia/Shanghai', dateStyle:'medium',
/// timeStyle:'short'})`, i.e. `2026年12月5日 19:37` (month/day unpadded, clock
/// zero-padded).
fn full_date(value: DateTime<Utc>) -> String {
    match value.checked_add_signed(Duration::hours(8)) {
        Some(local) => format!(
            "{}年{}月{}日 {:02}:{:02}",
            local.year(),
            local.month(),
            local.day(),
            local.hour(),
            local.minute(),
        ),
        None => String::new(),
    }
}

/// `commentWebsite` in `web/src/lib/comment-website.ts`: only a complete,
/// credential-free HTTP(S) URL becomes a link target. Mirrors
/// `article_discussion::render::comment_website` so both readers agree.
fn comment_website(value: Option<&str>) -> Option<String> {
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

#[cfg(test)]
mod tests;
