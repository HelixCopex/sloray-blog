//! List cards use the same data attributes as the build-time PostCard.
use std::fmt::Write;

use chrono::{Duration, SecondsFormat};
use sloray_content::dto::PostSummary;

use super::public_shell::encode_component;
use crate::html::escape;

pub(super) fn render(output: &mut String, post: &PostSummary) {
    let slug = escape(&encode_component(&post.slug));
    let title = escape(&post.title);
    let _ = write!(
        output,
        r#"<article class="post-card card-filled"><div class="post-card-inner"><div class="post-card-text"><h2 class="post-card-title post-title"><a href="/posts/{slug}">{title}</a></h2>"#
    );
    let summary = post.summary.trim();
    if !summary.is_empty() {
        let _ = write!(
            output,
            r#"<p class="post-card-summary">{}</p>"#,
            escape(summary)
        );
    }
    if let Some(date) = post.published_at
        && let Some(local) = date.checked_add_signed(Duration::hours(8))
    {
        // Match the site calendar at the current Asia/Shanghai offset.
        let iso = date.to_rfc3339_opts(SecondsFormat::AutoSi, true);
        let _ = write!(
            output,
            r#"<p class="post-card-meta"><time datetime="{iso}">{}</time></p>"#,
            local.format("%Y/%m/%d")
        );
    }
    output.push_str("</div>");
    if let Some(src) = &post.cover_thumbnail_url {
        let _ = write!(
            output,
            r#"<div class="post-card-cover"><focus-image class="image-frame post-thumbnail"><img src="{}""#,
            escape(src)
        );
        if let Some(srcset) = &post.cover_srcset {
            let _ = write!(output, r#" srcset="{}""#, escape(srcset));
        }
        output.push_str(r#" sizes="auto, (width < 48rem) 100vw, min(50vw, 50rem)" alt="" loading="lazy" decoding="async"></focus-image></div>"#);
    }
    output.push_str("</div></article>");
}
