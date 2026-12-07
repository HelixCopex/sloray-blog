//! Request-time discussion section for a public article, read directly from
//! Postgres instead of through the JSON API.
//!
//! Mirrors `web/src/components/Discussion.astro`. The visible list
//! (`comments::list`) and the persisted comment bodies
//! (`render_public::artifacts`) are read with the same visibility gates the API
//! uses, so nothing here can disclose a hidden or withdrawn comment.
//!
//! Rendering contract:
//! * Comment Markdown is **only** taken from a persisted `format: 1`
//!   `ArtifactKind::Comment` manifest. Its string parts were sanitized by the
//!   render worker and are concatenated verbatim.
//! * Every other value is escaped through [`crate::html::escape`].
//! * A comment whose `render_key` is present but whose artifact was withdrawn is
//!   **skipped** — `Discussion.astro` filters those out and never renders them
//!   nor falls back to source.
//! * A visible but *keyless* Markdown comment cannot be reproduced here (there
//!   is no Markdown parser in this crate): the loader reports
//!   [`DiscussionOutcome::Legacy`] so the article route hands the page back to
//!   Astro, which runs `commentMarkdown` in JS. Keyless plain text is escaped
//!   and rendered inline.
//! * A comment read or an unusable (parser) artifact renders the existing
//!   "评论暂时不可用。" section via [`unavailable`], never a hard article error.
//!
//! The returned fragment is the `<section id="discussion">…</section>` block
//! only; it ends before the `CommentHelp` dialog/script part, which the article
//! shell supplies separately.

use std::collections::BTreeMap;

use axum::http::Uri;
use sea_orm::DatabaseConnection;
use serde_json::Value;
use sloray_content::dto::Post;
use sloray_content::{comments, render_public};
use uuid::Uuid;

use crate::article_artifact::{ArtifactKind, ArtifactPart, RenderArtifact};

mod render;
#[cfg(test)]
mod tests;

use render::{render_section, unavailable_section};

/// The API default page size, matching `default_limit` in `routes/activity.rs`
/// and the limit `Discussion.astro` implicitly relies on.
const PAGE_SIZE: u32 = 20;

/// `thread`, `focus` and `cursor` exactly as `Discussion.astro` forwards them.
#[derive(Debug, Default, Clone)]
pub(crate) struct DiscussionQuery {
    pub(crate) thread: Option<Uuid>,
    pub(crate) focus: Option<Uuid>,
    pub(crate) cursor: Option<String>,
}

impl DiscussionQuery {
    /// Parse the browser query string. `Discussion.astro` drops `focus` whenever
    /// a `cursor` is present (the API rejects that combination), so we do too.
    pub(crate) fn from_uri(uri: &Uri) -> Self {
        let mut query = Self::default();
        for (key, value) in url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
        {
            match key.as_ref() {
                "thread" if query.thread.is_none() => query.thread = Uuid::parse_str(&value).ok(),
                "focus" if query.focus.is_none() => query.focus = Uuid::parse_str(&value).ok(),
                // `Discussion.astro` reads the browser cursor from `comments`
                // and forwards it to the API as `cursor`.
                "comments" if query.cursor.is_none() && !value.is_empty() => {
                    query.cursor = Some(value.into_owned());
                }
                _ => {}
            }
        }
        if query.cursor.is_some() {
            query.focus = None;
        }
        query
    }
}

/// Result of trying to render the discussion natively.
#[derive(Debug)]
pub(crate) enum DiscussionOutcome {
    /// A complete `<section id="discussion">…</section>` fragment.
    Html(String),
    Degraded(String),
    /// A keyless Markdown comment has no persisted body. The article route must
    /// fall back to the Astro renderer for the whole page.
    Legacy,
}

/// Load and render the discussion for `post` from the request URI.
///
/// Never returns `Err`: the article route matches `Html`/`Legacy` directly. A
/// content or database error is logged and rendered as the existing
/// "评论暂时不可用。" section (see [`unavailable`]) so the article itself still
/// loads.
pub(crate) async fn load(db: &DatabaseConnection, post: &Post, uri: &Uri) -> DiscussionOutcome {
    match load_query(db, post, uri.path(), &DiscussionQuery::from_uri(uri)).await {
        Ok(outcome) => outcome,
        Err(error) => {
            tracing::warn!(%error, "native discussion unavailable; showing the unavailable section");
            DiscussionOutcome::Degraded(unavailable(post, uri))
        }
    }
}

/// Loader with explicit query parameters and page path, used by [`load`] and by
/// tests. `path` is the article's own pathname (for the "返回全部评论" link).
pub(crate) async fn load_query(
    db: &DatabaseConnection,
    post: &Post,
    path: &str,
    query: &DiscussionQuery,
) -> sloray_content::Result<DiscussionOutcome> {
    // The API rejects `focus` together with `cursor`; normalise here as well so
    // an explicit caller cannot trip that validation by accident.
    let focus = if query.cursor.is_some() {
        None
    } else {
        query.focus
    };
    let page = comments::list(
        db,
        &post.slug,
        query.thread,
        focus,
        query.cursor.as_deref(),
        PAGE_SIZE,
    )
    .await?;

    let keys: Vec<Uuid> = page
        .items
        .iter()
        .filter_map(|comment| comment.render_key)
        .collect();
    let artifacts = render_public::artifacts(db, &keys).await?;
    let mut bodies = BTreeMap::new();
    let mut unusable = false;
    for key in &keys {
        if let Some(value) = artifacts.get(key) {
            match artifact_html(value) {
                Some(html) => {
                    bodies.insert(*key, html);
                }
                None => unusable = true,
            }
        }
    }
    // A present-but-unusable artifact is a parser failure: show the existing
    // unavailable section instead of serving unrendered source or breaking the
    // article. (A *missing* key is handled per comment and simply skipped.)
    if unusable {
        tracing::warn!("comment render artifact is not usable; showing the unavailable section");
        return Ok(DiscussionOutcome::Degraded(unavailable_section(
            post,
            path,
            query.thread,
        )));
    }

    Ok(match render_section(post, path, query, &page, &bodies) {
        Some(html) => DiscussionOutcome::Html(html),
        None => DiscussionOutcome::Legacy,
    })
}

/// The "评论暂时不可用。" discussion section, exposed so the route can render it
/// for a failed comment read without breaking the article.
pub(crate) fn unavailable(post: &Post, uri: &Uri) -> String {
    let query = DiscussionQuery::from_uri(uri);
    unavailable_section(post, uri.path(), query.thread)
}

/// Extract concatenated HTML from a persisted comment artifact. Returns `None`
/// for any other format, kind, block layout or non-text part.
fn artifact_html(value: &Value) -> Option<String> {
    let artifact = RenderArtifact::parse(value).ok()?;
    if artifact.kind != ArtifactKind::Comment {
        return None;
    }
    let [block] = artifact.blocks.as_slice() else {
        return None;
    };
    if block.index != 0 {
        return None;
    }
    let mut html = String::new();
    for part in &block.parts {
        match part {
            ArtifactPart::Text(text) => html.push_str(text),
            ArtifactPart::Slot(_) | ArtifactPart::Section => return None,
        }
    }
    Some(html)
}
