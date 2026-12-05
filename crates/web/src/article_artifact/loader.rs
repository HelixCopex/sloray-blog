//! Direct article snapshot + live media loader (no HTTP).
//!
//! Flow: `posts::by_slug` (already restricted to public, published, non-deleted
//! rows) → `post.render_key` → `render_public::artifacts` (snapshot-gated) →
//! `format: 1` post artifact → batch live media → materialize.
//!
//! Two deliberate properties:
//! * **Header independent.** Nothing here reads or varies on HTTP headers. The
//!   `X-Sloray-Render-Manifest` header belongs only to the JSON API's
//!   representation and never changes what this loader returns.
//! * **No source rendering.** When a post has no published artifact (rendering
//!   disabled), the loader returns [`ArticleSnapshot::Legacy`] with the public
//!   post untouched. It never parses Markdown and never exposes a draft; a
//!   draft or unpublished slug is already a `NotFound` from `posts::by_slug`.

use std::collections::{BTreeMap, BTreeSet};

use sea_orm::DatabaseConnection;
use sloray_config::Config;
use sloray_content::{dto::Post, posts, render_public};
use sloray_media::{dto::Media, uploads};
use uuid::Uuid;

use super::artifact::{ArtifactBlock, ArtifactError, ArtifactPart, RenderArtifact};
use super::materialize::{RenderedBlock, materialize_block};

/// `uploads::published_batch` accepts at most 100 ids per request.
pub(crate) const MEDIA_BATCH: usize = 100;

#[derive(Debug, thiserror::Error)]
pub enum ArticleLoadError {
    /// The slug is not public, or its previously public artifact key was
    /// withdrawn/removed. Either way the caller must answer 404 (not a stale
    /// rendering and not a source re-render of an unpublished post).
    #[error("article not found")]
    NotFound,
    #[error(transparent)]
    Content(#[from] sloray_content::Error),
    #[error(transparent)]
    Artifact(#[from] ArtifactError),
}

/// Typed result for a later route to turn into HTTP without re-reading anything.
pub enum ArticleSnapshot {
    /// A published, public artifact was resolved and materialized.
    Rendered(ArticleView),
    /// No artifact is published for this public post. Hand off to the existing
    /// per-request source renderer; do not render from `body_md` here.
    Legacy(Post),
}

pub struct ArticleView {
    pub post: Post,
    pub body: RenderedBlock,
    /// Ready cover media, if the post has one. A missing/deleted cover never
    /// fails the body read.
    pub cover: Option<Media>,
}

/// Load one public article snapshot from Postgres and current media rows.
pub async fn load_article(
    db: &DatabaseConnection,
    config: &Config,
    slug: &str,
    group_sections: bool,
) -> Result<ArticleSnapshot, ArticleLoadError> {
    let post = posts::by_slug(db, slug).await.map_err(content_error)?;
    let Some(key) = post.render_key else {
        // Rendering is disabled (or not yet published): explicit legacy handoff.
        return Ok(ArticleSnapshot::Legacy(post));
    };

    let mut artifacts = render_public::artifacts(db, &[key]).await?;
    // The key can have been withdrawn between the post read and this read.
    let block = read_post_block(artifacts.remove(&key).as_ref())?;
    let ids = media_ids(&block);
    let (media, cover) = tokio::join!(
        load_media(db, config, &ids),
        load_cover(db, config, post.cover_media_id)
    );
    Ok(rendered(post, &block, &media, cover, group_sections))
}

pub(super) fn read_post_block(
    value: Option<&serde_json::Value>,
) -> Result<ArtifactBlock, ArticleLoadError> {
    let value = value.ok_or(ArticleLoadError::NotFound)?;
    Ok(RenderArtifact::parse(value)?.into_post_block()?)
}

pub(super) fn rendered(
    post: Post,
    block: &ArtifactBlock,
    media: &BTreeMap<Uuid, Media>,
    cover: Option<Media>,
    group_sections: bool,
) -> ArticleSnapshot {
    ArticleSnapshot::Rendered(ArticleView {
        post,
        body: materialize_block(block, media, group_sections),
        cover: cover.filter(|item| item.ready && !item.variants.is_empty()),
    })
}

fn content_error(error: sloray_content::Error) -> ArticleLoadError {
    match error {
        sloray_content::Error::NotFound => ArticleLoadError::NotFound,
        other => ArticleLoadError::Content(other),
    }
}

/// Unique media ids, in first-use order as in the existing Astro reader.
pub(super) fn media_ids(block: &ArtifactBlock) -> Vec<Uuid> {
    collect_media_ids(std::iter::once(block))
}

/// Unique media ids across several blocks (page bodies), first-use order.
pub(super) fn collect_media_ids<'a>(
    blocks: impl IntoIterator<Item = &'a ArtifactBlock>,
) -> Vec<Uuid> {
    let mut seen = BTreeSet::new();
    let mut ids = Vec::new();
    for block in blocks {
        for part in &block.parts {
            if let ArtifactPart::Slot(slot) = part
                && seen.insert(slot.id)
            {
                ids.push(slot.id);
            }
        }
    }
    ids
}

/// Split ids into comma-separated request strings of at most [`MEDIA_BATCH`].
pub(super) fn media_id_chunks(ids: &[Uuid]) -> impl Iterator<Item = String> {
    ids.chunks(MEDIA_BATCH).map(|chunk| {
        chunk
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    })
}

pub(super) async fn load_media(
    db: &DatabaseConnection,
    config: &Config,
    ids: &[Uuid],
) -> BTreeMap<Uuid, Media> {
    let mut media = BTreeMap::new();
    for chunk in media_id_chunks(ids) {
        match uploads::published_batch(db, config, &chunk).await {
            Ok(items) => media.extend(items.into_iter().map(|item| (item.id, item))),
            Err(error) => {
                tracing::warn!(%error, "读取正文媒体失败，未解析的图片使用占位");
                break;
            }
        }
    }
    media
}

async fn load_cover(
    db: &DatabaseConnection,
    config: &Config,
    cover: Option<Uuid>,
) -> Option<Media> {
    let id = cover?;
    // A deleted or not-yet-ready cover must not block reading the body.
    uploads::get(db, config, id).await.ok()
}
