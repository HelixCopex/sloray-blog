//! Home "posts" row: the request-time timeline rendered by the Astro index page.
//!
//! This mirrors `web/src/pages/index.astro` together with
//! `web/src/components/PostCard.astro` for the posts row:
//!
//! * year-grouped `<cover-timeline>` list, with continuation across pages via
//!   `previous_year`;
//! * **whole-card** links (`a.post-card-inner`) labelled by the card heading;
//! * optional summaries and `post-thumbnail` cover frames, keeping the DOM the
//!   `timeline-covers` script measures (`cover-timeline`, `.post-card`,
//!   `.post-card-text`, `.post-thumbnail`, `.post-card-date`);
//! * the cursor pagination link back into `#posts`.
//!
//! The renderer is pure: it takes already-loaded data and returns the complete
//! `<section id="posts">` row. Nothing here touches state, the database or the
//! network.

use std::fmt::Write;

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use sloray_content::dto::{PostPage, PostSummary};

use super::public_shell::encode_component;
use crate::html::escape;

/// A post date on the site calendar, matching `postDate()` in
/// `web/src/lib/post-dates.mjs` (Asia/Shanghai).
struct PostDay {
    /// Four-digit year, e.g. `2026`.
    year: String,
    /// `MM/DD` for the floating date capsule.
    month_day: String,
    /// `YYYY/MM/DD` for the `title`/`aria-label` of the capsule.
    full: String,
}

/// One timeline entry: a post plus its date and whether it opens a new year.
struct Entry<'a> {
    post: &'a PostSummary,
    day: Option<PostDay>,
    starts_year: bool,
}

/// Convert an instant to the site calendar at the current Asia/Shanghai offset.
///
/// Posts are stored in UTC. Asia/Shanghai has no daylight saving time today, so
/// the fixed +08:00 offset used elsewhere in the native pages is exact here.
fn post_day(value: Option<DateTime<Utc>>) -> Option<PostDay> {
    let local = value?.checked_add_signed(Duration::hours(8))?;
    Some(PostDay {
        year: local.format("%Y").to_string(),
        month_day: local.format("%m/%d").to_string(),
        full: local.format("%Y/%m/%d").to_string(),
    })
}

/// Port of `timelineEntries()`: thread `previous_year` through the page so a
/// year marker appears exactly when the calendar year changes.
///
/// Reproduced faithfully, including the upstream quirk that the very first year
/// of the first page (where `previous_year` is absent) gets no marker: the JS
/// `startsYear` test requires a non-null running year.
fn timeline<'a>(posts: &'a [PostSummary], previous_year: Option<&str>) -> Vec<Entry<'a>> {
    let mut year = previous_year
        .filter(|value| value.len() == 4 && value.bytes().all(|byte| byte.is_ascii_digit()))
        .map(str::to_owned);
    posts
        .iter()
        .map(|post| {
            let day = post_day(post.published_at);
            let starts_year = match (&day, &year) {
                (Some(day), Some(year)) => &day.year != year,
                _ => false,
            };
            if let Some(day) = &day {
                year = Some(day.year.clone());
            }
            Entry {
                post,
                day,
                starts_year,
            }
        })
        .collect()
}

/// Render the home posts row.
///
/// * `page` — the loaded page, or `None` when the upstream content service
///   failed (renders the alert state).
/// * `has_hero` — whether the home layout has a hero row; selects the section
///   heading (`h2`/`h1`) and card heading (`h3`/`h2`) levels.
/// * `title` — the posts row title; empty means the visually hidden default.
/// * `previous_year` — the `previous_year` query value from the current URL,
///   used to continue year grouping across pagination.
///
/// The returned string is the complete `<section id="posts" aria-label="文章列表">`
/// that lives inside one `<li class="home-row">` of the home stream.
pub(super) fn render(
    page: Option<&PostPage>,
    has_hero: bool,
    title: &str,
    previous_year: Option<&str>,
) -> String {
    let mut out = String::new();
    out.push_str(r#"<section id="posts" aria-label="文章列表">"#);
    render_heading(&mut out, has_hero, title);

    match page {
        None => out.push_str(r#"<p role="alert">文章服务暂时不可达，请稍后重试。</p>"#),
        Some(page) if page.items.is_empty() => {
            out.push_str(r#"<p class="muted">还没有已发布的文章。</p>"#);
        }
        Some(page) => {
            render_timeline(&mut out, page, has_hero, previous_year);
            render_next_page(&mut out, page, previous_year);
        }
    }

    out.push_str("</section>");
    out
}

fn render_heading(out: &mut String, has_hero: bool, title: &str) {
    let heading = if has_hero { "h2" } else { "h1" };
    if title.is_empty() {
        let _ = write!(
            out,
            r#"<{heading} class="visually-hidden">文章列表</{heading}>"#
        );
    } else {
        let _ = write!(out, "<{heading}>{}</{heading}>", escape(title));
    }
}

fn render_timeline(out: &mut String, page: &PostPage, has_hero: bool, previous_year: Option<&str>) {
    let entries = timeline(&page.items, previous_year);
    let card_heading = if has_hero { "h3" } else { "h2" };
    out.push_str(r#"<cover-timeline><ol class="post-list post-timeline" role="list">"#);
    for entry in &entries {
        if entry.starts_year
            && let Some(day) = &entry.day
        {
            let year = escape(&day.year);
            let _ = write!(
                out,
                r#"<li class="timeline-year"><time datetime="{year}">{year}</time></li>"#
            );
        }
        out.push_str("<li>");
        render_card(out, entry.post, card_heading, entry.day.as_ref());
        out.push_str("</li>");
    }
    out.push_str("</ol></cover-timeline>");
}

/// Whole-card variant of `PostCard.astro` (`wholeCard`, `showDate=false`,
/// `timelineDate=date`).
fn render_card(out: &mut String, post: &PostSummary, heading: &str, day: Option<&PostDay>) {
    let slug = escape(&encode_component(&post.slug));
    let title = escape(&post.title);
    let title_id = escape(&format!("post-title-{}", post.id));
    let _ = write!(
        out,
        r#"<article class="post-card card-filled"><a class="post-card-inner" href="/posts/{slug}" aria-labelledby="{title_id}"><div class="post-card-text"><{heading} class="post-card-title post-title" id="{title_id}">{title}</{heading}>"#
    );
    let summary = post.summary.trim();
    if !summary.is_empty() {
        let _ = write!(
            out,
            r#"<p class="post-card-summary">{}</p>"#,
            escape(summary)
        );
    }
    out.push_str("</div>");
    if let Some(src) = &post.cover_thumbnail_url {
        let _ = write!(
            out,
            r#"<div class="post-card-cover"><focus-image class="image-frame post-thumbnail"><img src="{}""#,
            escape(src)
        );
        if let Some(srcset) = &post.cover_srcset {
            let _ = write!(out, r#" srcset="{}""#, escape(srcset));
        }
        out.push_str(r#" sizes="auto, (width < 48rem) 100vw, min(50vw, 50rem)" alt="" loading="lazy" decoding="async"></focus-image></div>"#);
    }
    if let (Some(day), Some(published_at)) = (day, post.published_at) {
        // The JSON value Astro receives is chrono's RFC 3339 serialization.
        let iso = published_at.to_rfc3339_opts(SecondsFormat::AutoSi, true);
        let full = escape(&day.full);
        let _ = write!(
            out,
            r#"<time class="post-card-date" datetime="{}" title="{full}" aria-label="{full}">{}</time>"#,
            escape(&iso),
            escape(&day.month_day),
        );
    }
    out.push_str("</a></article>");
}

fn render_next_page(out: &mut String, page: &PostPage, previous_year: Option<&str>) {
    let Some(cursor) = &page.next_cursor else {
        return;
    };
    // `entries.at(-1)?.date?.year`: the last post that actually has a date.
    let year = timeline(&page.items, previous_year)
        .last()
        .and_then(|entry| entry.day.as_ref())
        .map(|day| day.year.clone());
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("cursor", cursor);
    if let Some(year) = year {
        query.append_pair("previous_year", &year);
    }
    let _ = write!(
        out,
        r#"<a class="button-link tonal" href="/?{}#posts">下一页</a>"#,
        escape(&query.finish())
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use uuid::Uuid;

    fn summary(
        id: u128,
        slug: &str,
        title: &str,
        summary: &str,
        published: Option<DateTime<Utc>>,
    ) -> PostSummary {
        PostSummary {
            id: Uuid::from_u128(id),
            slug: slug.into(),
            title: title.into(),
            summary: summary.into(),
            cover_media_id: None,
            cover_thumbnail_url: None,
            cover_srcset: None,
            published_at: published,
            author_id: Uuid::nil(),
            author_name: "作者".into(),
            version: 1,
            updated_at: Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
            status: "published".into(),
            view_count: 0,
            like_count: 0,
        }
    }

    fn at(year: i32, month: u32, day: u32) -> Option<DateTime<Utc>> {
        Some(Utc.with_ymd_and_hms(year, month, day, 1, 0, 0).unwrap())
    }

    #[test]
    fn failure_renders_alert_and_accessible_heading() {
        let html = render(None, false, "", None);
        assert!(html.starts_with(r#"<section id="posts" aria-label="文章列表">"#));
        assert!(html.contains(r#"<h1 class="visually-hidden">文章列表</h1>"#));
        assert!(html.contains(r#"<p role="alert">文章服务暂时不可达，请稍后重试。</p>"#));
        assert!(!html.contains("<cover-timeline>"));
        assert!(!html.contains("下一页"));
        assert!(html.ends_with("</section>"));
    }

    #[test]
    fn empty_page_uses_row_title_and_muted_message() {
        let page = PostPage {
            items: Vec::new(),
            next_cursor: None,
        };
        let html = render(Some(&page), true, "最新文章", None);
        assert!(html.contains("<h2>最新文章</h2>"));
        assert!(html.contains(r#"<p class="muted">还没有已发布的文章。</p>"#));
        assert!(!html.contains("<cover-timeline>"));
    }

    #[test]
    fn whole_card_preserves_links_cover_and_floating_date() {
        let published = Utc.with_ymd_and_hms(2026, 10, 9, 12, 0, 0).unwrap();
        let mut post = summary(
            1,
            "hello world",
            "<标题>",
            "  摘要 & 更多  ",
            Some(published),
        );
        post.cover_thumbnail_url = Some("/media/thumb.webp?a=1&b=2".into());
        post.cover_srcset = Some("/media/a.webp 320w, /media/b.webp 640w".into());
        let page = PostPage {
            items: vec![post],
            next_cursor: None,
        };
        let html = render(Some(&page), false, "", None);

        // Exactly one link, wrapping the whole card and labelled by the heading.
        assert!(html.contains(r#"<article class="post-card card-filled"><a class="post-card-inner" href="/posts/hello%20world" aria-labelledby="post-title-00000000-0000-0000-0000-000000000001">"#));
        // h2 card heading (no hero) with the title as a text node, not a nested link.
        assert!(html.contains(r#"<h2 class="post-card-title post-title" id="post-title-00000000-0000-0000-0000-000000000001">&lt;标题&gt;</h2>"#));
        // Summary is trimmed and escaped.
        assert!(html.contains(r#"<p class="post-card-summary">摘要 &amp; 更多</p>"#));
        // Cover keeps the frame the timeline-covers script measures.
        assert!(html.contains(r#"<div class="post-card-cover"><focus-image class="image-frame post-thumbnail"><img src="/media/thumb.webp?a=1&amp;b=2" srcset="/media/a.webp 320w, /media/b.webp 640w" sizes="auto, (width < 48rem) 100vw, min(50vw, 50rem)" alt="" loading="lazy" decoding="async"></focus-image></div>"#));
        // Floating date capsule in the site calendar; showDate=false hides the meta line.
        assert!(html.contains(r#"<time class="post-card-date" datetime="2026-10-09T12:00:00Z" title="2026/10/09" aria-label="2026/10/09">10/09</time>"#));
        assert!(!html.contains("post-card-meta"));
    }

    #[test]
    fn hero_switches_section_and_card_heading_levels() {
        let page = PostPage {
            items: vec![summary(1, "a", "A", "", at(2026, 1, 1))],
            next_cursor: None,
        };
        let html = render(Some(&page), true, "文章", None);
        assert!(html.contains("<h2>文章</h2>"));
        assert!(html.contains(r#"<h3 class="post-card-title post-title" id="post-title-00000000-0000-0000-0000-000000000001">A</h3>"#));
    }

    #[test]
    fn year_markers_follow_date_order_and_previous_year() {
        let page = PostPage {
            items: vec![
                summary(1, "a", "A", "", at(2026, 10, 9)),
                summary(2, "b", "B", "", at(2026, 10, 5)),
                summary(3, "c", "C", "", at(2025, 12, 28)),
            ],
            next_cursor: None,
        };

        // First page: the newest year gets no marker, the change to 2025 does.
        let first = render(Some(&page), false, "", None);
        assert!(!first.contains(r#"<time datetime="2026">2026</time>"#));
        assert!(
            first.contains(r#"<li class="timeline-year"><time datetime="2025">2025</time></li>"#)
        );
        assert_eq!(first.matches("timeline-year").count(), 1);

        // A page that starts in a new year relative to previous_year gets a leading marker.
        let page2 = PostPage {
            items: vec![summary(4, "d", "D", "", at(2025, 6, 1))],
            next_cursor: None,
        };
        let continued = render(Some(&page2), false, "", Some("2026"));
        assert!(
            continued
                .contains(r#"<li class="timeline-year"><time datetime="2025">2025</time></li>"#)
        );
        // Same year as previous_year: no marker for the first post.
        let same = render(Some(&page2), false, "", Some("2025"));
        assert!(!same.contains("timeline-year"));
        // Invalid previous_year falls back to null, so the first post is unmarked.
        let ignored = render(Some(&page2), false, "", Some("abcd"));
        assert!(!ignored.contains("timeline-year"));
    }

    #[test]
    fn pagination_carries_cursor_and_last_year() {
        let page = PostPage {
            items: vec![summary(1, "a", "A", "", at(2025, 12, 28))],
            next_cursor: Some("abc-123".into()),
        };
        let html = render(Some(&page), false, "", None);
        assert!(html.contains(r#"<a class="button-link tonal" href="/?cursor=abc-123&amp;previous_year=2025#posts">下一页</a>"#));

        let last = PostPage {
            items: vec![summary(1, "a", "A", "", at(2025, 12, 28))],
            next_cursor: None,
        };
        assert!(!render(Some(&last), false, "", None).contains("下一页"));
    }

    #[test]
    fn calendar_uses_the_asia_shanghai_offset() {
        // 2025-12-31T16:00:00Z is 2026-01-01 00:00 in Shanghai.
        let page = PostPage {
            items: vec![summary(
                1,
                "new-year",
                "跨年",
                "",
                Some(Utc.with_ymd_and_hms(2025, 12, 31, 16, 0, 0).unwrap()),
            )],
            next_cursor: None,
        };
        let html = render(Some(&page), true, "", None);
        assert!(html.contains(r#"datetime="2025-12-31T16:00:00Z" title="2026/01/01" aria-label="2026/01/01">01/01</time>"#));
    }
}
