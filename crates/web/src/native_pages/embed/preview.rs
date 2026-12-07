//! Request-time Markdown previews rendered by the native renderer.
//!
//! Media references (`media:<uuid>`) are hydrated from Postgres before
//! rendering, exactly like the previous private worker's local media lookup.
//! A missing database, lookup failure, or unknown/deleted row leaves a readable
//! placeholder instead of failing the editor.

use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::{Result, bail, ensure};
use serde_json::Value;
use sloray_content::render::{self, PreviewMedia, PreviewOptions, PreviewVariant};
use sloray_media::{dto::Media, uploads};
use uuid::Uuid;

use super::PageMarkdown;
use crate::{
    article_artifact::{RenderedBlock, TocHeading},
    state::AppState,
};

const MARKDOWN_LIMIT: usize = 2_100_000;
const MAX_BLOCKS: usize = 32;
const MEDIA_BATCH: usize = 100;
const EDITOR_TIMEOUT: Duration = Duration::from_secs(5);
const PAGE_TIMEOUT: Duration = Duration::from_secs(15);

/// The JSON shape consumed by the editor scripts and every preview route.
pub(crate) struct EditorPreview {
    pub html: String,
    pub images: Value,
    pub character_count: usize,
    pub diagrams: Option<Vec<Value>>,
}

impl From<render::Preview> for EditorPreview {
    fn from(preview: render::Preview) -> Self {
        Self {
            html: preview.html,
            images: serde_json::to_value(preview.images)
                .unwrap_or_else(|_| Value::Array(Vec::new())),
            character_count: preview.character_count,
            diagrams: preview.diagrams.map(|diagrams| {
                diagrams
                    .into_iter()
                    .filter_map(|diagram| serde_json::to_value(diagram).ok())
                    .collect()
            }),
        }
    }
}

pub(super) async fn render(
    state: &AppState,
    markdown: &str,
    source_positions: bool,
    measure_diagrams: bool,
    all_images: bool,
) -> Result<EditorPreview> {
    ensure!(
        markdown.len() <= MARKDOWN_LIMIT,
        "editor preview source too large"
    );
    let media = media_map(state, render::preview_media_ids(markdown)).await;
    let source = markdown.to_owned();
    let preview = bounded(EDITOR_TIMEOUT, move || {
        render::render_preview(
            &source,
            &PreviewOptions {
                source_positions,
                measure_diagrams,
                all_images,
            },
            &media,
        )
    })
    .await?;
    Ok(preview.into())
}

pub(super) async fn page(
    state: &AppState,
    blocks: Vec<PageMarkdown<'_>>,
) -> Result<BTreeMap<i32, RenderedBlock>> {
    if blocks.is_empty() {
        return Ok(BTreeMap::new());
    }
    ensure!(
        blocks.len() <= MAX_BLOCKS,
        "page preview block count too large"
    );
    let mut seen = std::collections::BTreeSet::new();
    let mut bytes = 0usize;
    for block in &blocks {
        ensure!(
            (0..MAX_BLOCKS as i32).contains(&block.index) && seen.insert(block.index),
            "page preview block index is out of range or duplicated"
        );
        if let Some(prefix) = &block.anchor_prefix {
            ensure!(
                prefix == &format!("page:{}:", block.index + 1),
                "page preview anchor prefix does not match its block"
            );
        }
        bytes = bytes.saturating_add(block.markdown.len());
    }
    ensure!(bytes <= MARKDOWN_LIMIT, "page preview source too large");
    let mut seen = std::collections::BTreeSet::new();
    let mut ids = Vec::new();
    for block in &blocks {
        for id in render::preview_media_ids(block.markdown) {
            if seen.insert(id) {
                ids.push(id);
            }
        }
    }
    let media = media_map(state, ids).await;
    let inputs = blocks
        .into_iter()
        .map(|block| (block.index, block.markdown.to_owned(), block.anchor_prefix))
        .collect::<Vec<_>>();
    bounded(PAGE_TIMEOUT, move || {
        inputs
            .into_iter()
            .map(|(index, markdown, anchor_prefix)| {
                let rendered =
                    render::render_page_block(&markdown, anchor_prefix.as_deref(), &media);
                (
                    index,
                    RenderedBlock {
                        code: rendered.code,
                        headings: rendered
                            .headings
                            .into_iter()
                            .map(|heading| TocHeading {
                                depth: i32::from(heading.depth),
                                slug: heading.slug,
                                text: heading.text,
                            })
                            .collect(),
                    },
                )
            })
            .collect()
    })
    .await
}

/// Run CPU-bound rendering off the request thread. The semaphore permit is
/// moved into the blocking closure, so a timeout or a disconnected caller
/// cannot free capacity while the computation is still running.
async fn bounded<T: Send + 'static>(
    budget: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T> {
    let permit = super::WORK_PERMITS
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| anyhow::anyhow!("preview renderer is shutting down"))?;
    match tokio::time::timeout(
        budget,
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        }),
    )
    .await
    {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(error.into()),
        Err(_) => bail!("preview renderer timed out"),
    }
}

async fn media_map(state: &AppState, ids: Vec<Uuid>) -> render::PreviewMediaMap {
    let mut map = render::PreviewMediaMap::new();
    if ids.is_empty() {
        return map;
    }
    let Ok(db) = state.db().await else {
        return map;
    };
    let config = state.config().await;
    for chunk in ids.chunks(MEDIA_BATCH) {
        let joined = chunk
            .iter()
            .map(Uuid::to_string)
            .collect::<Vec<_>>()
            .join(",");
        match uploads::published_batch(&db, &config, &joined).await {
            Ok(items) => {
                for item in items {
                    map.insert(item.id, preview_media(item));
                }
            }
            Err(_) => break,
        }
    }
    map
}

fn preview_media(media: Media) -> PreviewMedia {
    PreviewMedia {
        width: media.width,
        height: media.height,
        variants: media
            .variants
            .into_iter()
            .map(|variant| PreviewVariant {
                width: variant.width,
                url: variant.url,
            })
            .collect(),
        detail_variants: media
            .detail_variants
            .into_iter()
            .map(|variant| PreviewVariant {
                width: variant.width,
                url: variant.url,
            })
            .collect(),
    }
}
