//! Request-time renderers for the article cover and attribution/license
//! blocks, mirroring `web/src/components/ArticleCover.astro` and
//! `web/src/components/ArticleLicense.astro`.
//!
//! The public article page is rendered by Rust from the same build CSS as the
//! Astro components. Scoped component styles were replaced by stable data
//! attributes, so every element that the stylesheet targets carries
//! `data-article-cover` or `data-article-license`. Global `Icon`/`LoadingImage`
//! output is left unmarked: those widgets are shared and must not be captured
//! by the article rules.
//!
//! Everything that reaches HTML goes through [`crate::html::escape`]. No new
//! dependencies: date formatting uses `chrono`, which the crate already has.

use std::fmt::Write;

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use sloray_content::dto::Post;
use sloray_media::dto::Media;

use crate::html::escape;

/// A parsed Creative Commons license, mirroring `getPostLicense` in
/// `web/src/lib/post-license.ts`.
///
/// Returned only for a known code with a recognised version; an unspecified or
/// legacy-unknown license yields `None` so callers render the "未注明" branch.
pub(super) struct License {
    /// Human-readable name, e.g. `CC BY-NC-SA 4.0`.
    pub name: String,
    /// Chinese terms summary, e.g. `署名—非商业性使用—相同方式共享`.
    pub terms: &'static str,
    /// Sprite symbol ids in deed order, e.g. `["by", "nc", "sa"]`.
    pub marks: Vec<&'static str>,
    /// Canonical deed URL (also reused by JSON-LD `license`).
    pub url: String,
}

/// Render the visible cover hero, mirroring `ArticleCover.astro`.
///
/// Returns an empty string when the media is not usable (`ready` is false or it
/// has no variants), so a deleted or half-processed cover can never leak a
/// broken image into the page. `max_width` is the theme reading width; it is
/// clamped to 1120 to match the component's `Math.min`.
pub(super) fn cover(media: &Media, title: &str, summary: &str, max_width: u32) -> String {
    if !media.ready || media.variants.is_empty() {
        return String::new();
    }
    let Some(largest) = media.variants.last() else {
        return String::new();
    };
    let max_width = max_width.min(1120);
    let srcset = media
        .variants
        .iter()
        .map(|variant| format!("{} {}w", variant.url, variant.width))
        .collect::<Vec<_>>()
        .join(", ");
    let sizes =
        format!("(min-width: 1000px) min(100vw - 112px, {max_width}px), min(100vw, {max_width}px)");
    let alt = format!("{title}封面");

    let mut out = String::new();
    out.push_str(r#"<div class="reading-hero" data-article-cover>"#);
    out.push_str(r#"<focus-image class="image-frame reading-cover""#);
    if let (Some(width), Some(height)) = (media.width, media.height) {
        let _ = write!(
            out,
            r#" style="--image-aspect:{width}/{height};--image-width:{width}px""#
        );
    }
    let _ = write!(
        out,
        r#"><img src="{}" srcset="{}" sizes="{}""#,
        escape(&largest.url),
        escape(&srcset),
        escape(&sizes)
    );
    let _ = write!(
        out,
        r#" alt="{}" class="cover" fetchpriority="high""#,
        escape(&alt)
    );
    if let Some(width) = media.width {
        let _ = write!(out, r#" width="{width}""#);
    }
    if let Some(height) = media.height {
        let _ = write!(out, r#" height="{height}""#);
    }
    out.push_str(r#" decoding="async"></focus-image>"#);

    let trimmed = summary.trim();
    if !trimmed.is_empty() {
        let _ = write!(
            out,
            concat!(
                r#"<cover-summary data-article-cover>"#,
                r#"<p class="reading-summary" id="cover-summary-text" data-article-cover>{}</p>"#,
                r#"<button type="button" class="icon-button text" aria-label="展开概要" title="展开概要""#,
                r#" aria-controls="cover-summary-text" aria-expanded="false" hidden data-article-cover>"#,
                r##"<svg class="icon" data-icon="expand" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-expand"></use></svg>"##,
                r#"</button></cover-summary>"#,
            ),
            escape(summary)
        );
    }
    out.push_str("</div>");
    out
}

/// Render the visible attribution and license card, mirroring
/// `ArticleLicense.astro`.
///
/// `article_url` is the canonical href; it is shown decoded in the permalink.
/// `marks_url` is the hashed Creative Commons sprite (built asset), passed in so
/// this renderer never hardcodes a fingerprint.
pub(super) fn attribution(post: &Post, article_url: &str, marks_url: &str) -> String {
    let kind = source_kind(post);
    let role = match kind {
        "reprint" => "转载者",
        "translation" => "译者",
        _ => "作者",
    };
    let kind_label = match kind {
        "reprint" => "转载",
        "translation" => "翻译",
        _ => "原创",
    };
    let license_label = if kind == "original" {
        "文章许可"
    } else {
        "原作许可"
    };
    let license = license(post);
    let marks = escape(marks_url);

    let mut out = String::new();
    out.push_str(
        r#"<section class="article-license" aria-label="文章署名与许可" data-article-license>"#,
    );
    out.push_str(r#"<div class="attribution" data-article-license>"#);
    if license.is_some() {
        let _ = write!(
            out,
            r#"<svg class="watermark" aria-hidden="true" data-article-license><use href="{marks}#cc"></use></svg>"#
        );
    }
    let _ = write!(
        out,
        concat!(
            r#"<a class="permalink" href="{}" rel="bookmark" data-article-license>"#,
            r#"<span class="work-heading" data-article-license>"#,
            r#"<span class="work-kind" data-article-license>{}</span>"#,
            r#"<span class="work-title">{}</span></span>"#,
            r#"<span class="work-url" data-article-license>"#,
            r##"<svg class="icon" data-icon="link" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-link"></use></svg>"##,
            r#"<span>{}</span></span></a>"#,
        ),
        escape(article_url),
        kind_label,
        escape(&post.title),
        escape(&decode_uri(article_url)),
    );

    out.push_str(r#"<dl class="credits" data-article-license>"#);
    let _ = write!(
        out,
        r#"<div data-article-license><dt data-article-license>{role}</dt><dd data-article-license>{}</dd></div>"#,
        escape(&post.author_name)
    );
    if let Some(published) = post.published_at {
        let _ = write!(
            out,
            r#"<div data-article-license><dt data-article-license>发布于</dt><dd data-article-license>{}</dd></div>"#,
            post_date(published)
        );
    }
    let _ = write!(
        out,
        r#"<div data-article-license><dt data-article-license>更新于</dt><dd data-article-license>{}</dd></div>"#,
        post_date(post.updated_at)
    );
    out.push_str("</dl>");

    if kind != "original" {
        out.push_str(r#"<dl class="source" data-article-license>"#);
        let author = post.source_author.as_deref().unwrap_or("");
        let _ = write!(
            out,
            r#"<div data-article-license><dt data-article-license>原作者</dt><dd data-article-license>{}</dd></div>"#,
            escape(author)
        );
        if let Some(url) = post.source_url.as_deref() {
            // `post.source_title || post.source_url`: an empty title is falsy.
            let text = post
                .source_title
                .as_deref()
                .filter(|title| !title.is_empty())
                .unwrap_or(url);
            let _ = write!(
                out,
                r#"<div data-article-license><dt data-article-license>原文</dt><dd data-article-license><a href="{}" data-article-license>{}</a></dd></div>"#,
                escape(url),
                escape(text)
            );
        }
        out.push_str("</dl>");
    }
    out.push_str("</div>");

    match license {
        Some(license) => {
            let rel = if kind == "original" {
                r#" rel="license""#
            } else {
                ""
            };
            let _ = write!(
                out,
                r#"<a class="license-link" href="{}"{rel} data-article-license><span class="license-description" data-article-license><span class="license-name" data-article-license><span class="license-label" data-article-license>{license_label}</span><strong data-article-license>{}</strong></span><span class="terms" data-article-license>{}</span></span><span class="marks" aria-hidden="true" data-article-license>"#,
                escape(&license.url),
                escape(&license.name),
                escape(license.terms),
            );
            for mark in &license.marks {
                let _ = write!(
                    out,
                    r#"<svg data-article-license><use href="{marks}#{mark}"></use></svg>"#
                );
            }
            out.push_str(concat!(
                r#"</span>"#,
                r##"<svg class="icon outbound" data-icon="up" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-up"></use></svg>"##,
                r#"</a>"#,
            ));
        }
        None => {
            let _ = write!(
                out,
                r#"<p class="unspecified" data-article-license>{license_label}<span>未注明 CC 协议</span></p>"#
            );
        }
    }
    out.push_str("</section>");
    out
}

/// Mirror `getSourceKind`: anything other than reprint/translation is original.
pub(super) fn source_kind(post: &Post) -> &'static str {
    match post.source_kind.as_str() {
        "reprint" => "reprint",
        "translation" => "translation",
        _ => "original",
    }
}

/// Mirror `getPostLicense`. Returns `None` when the license is unspecified or
/// the code/version is unknown, which is exactly when Astro renders the
/// "未注明 CC 协议" branch.
pub(super) fn license(post: &Post) -> Option<License> {
    let code = post.license_code.as_str();
    let terms = license_terms(code)?;
    let version = license_version(post.license_version.as_deref())?;
    // Creative Commons published the 1.0 edition of BY-NC-ND under ND-NC.
    let deed = if code == "by-nc-nd" && version == "1.0" {
        "by-nd-nc"
    } else {
        code
    };
    let terms = if deed == "by-nd-nc" {
        "署名—禁止演绎—非商业性使用"
    } else {
        terms
    };
    let marks = deed_marks(deed)?;
    let short_name = format!("CC {}", deed.to_ascii_uppercase());
    Some(License {
        name: format!("{short_name} {version}"),
        terms,
        marks,
        url: format!("https://creativecommons.org/licenses/{deed}/{version}/deed.zh-hans"),
    })
}

/// Convenience for JSON-LD metadata (`license`).
pub(super) fn license_url(post: &Post) -> Option<String> {
    license(post).map(|license| license.url)
}

/// Mirror `PostDate.astro`: a `<time>` whose text is the Asia/Shanghai calendar
/// date. `Intl`'s `Asia/Shanghai` has no DST, so a fixed +08:00 equals it.
pub(super) fn post_date(value: DateTime<Utc>) -> String {
    let Some(local) = value.checked_add_signed(Duration::hours(8)) else {
        return String::new();
    };
    format!(
        r#"<time datetime="{}">{}</time>"#,
        escape(&value.to_rfc3339_opts(SecondsFormat::AutoSi, true)),
        local.format("%Y/%m/%d")
    )
}

/// The Chinese terms summary for a known CC code (`licenseTerms`).
fn license_terms(code: &str) -> Option<&'static str> {
    Some(match code {
        "by" => "署名",
        "by-sa" => "署名—相同方式共享",
        "by-nd" => "署名—禁止演绎",
        "by-nc" => "署名—非商业性使用",
        "by-nc-sa" => "署名—非商业性使用—相同方式共享",
        "by-nc-nd" => "署名—非商业性使用—禁止演绎",
        _ => return None,
    })
}

/// `licenseVersions.find(value => value === …)`.
fn license_version(value: Option<&str>) -> Option<&'static str> {
    Some(match value? {
        "4.0" => "4.0",
        "3.0" => "3.0",
        "2.5" => "2.5",
        "2.0" => "2.0",
        "1.0" => "1.0",
        _ => return None,
    })
}

/// `deed.split('-')`, but limited to the deeds Creative Commons actually ships.
fn deed_marks(deed: &str) -> Option<Vec<&'static str>> {
    Some(match deed {
        "by" => vec!["by"],
        "by-sa" => vec!["by", "sa"],
        "by-nd" => vec!["by", "nd"],
        "by-nc" => vec!["by", "nc"],
        "by-nc-sa" => vec!["by", "nc", "sa"],
        "by-nc-nd" => vec!["by", "nc", "nd"],
        "by-nd-nc" => vec!["by", "nd", "nc"],
        _ => return None,
    })
}

/// `decodeURI`: percent-decode, but leave escapes of reserved characters
/// (`; , / ? : @ & = + $ #`) and everything invalid untouched.
fn decode_uri(input: &str) -> String {
    fn hex(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    fn reserved(byte: u8) -> bool {
        matches!(
            byte,
            b';' | b',' | b'/' | b'?' | b':' | b'@' | b'&' | b'=' | b'+' | b'$' | b'#'
        )
    }

    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && let (Some(high), Some(low)) = (
                bytes.get(index + 1).copied().and_then(hex),
                bytes.get(index + 2).copied().and_then(hex),
            )
        {
            let decoded = high << 4 | low;
            if reserved(decoded) {
                out.extend_from_slice(&bytes[index..index + 3]);
            } else {
                out.push(decoded);
            }
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests;
