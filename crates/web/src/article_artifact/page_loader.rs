//! Read-only `/​[slug]` page snapshot loader (no HTTP, no Markdown parsing).
//!
//! Flow: `pages::by_slug` (public, published, non-deleted) → whether the design
//! can be rendered natively → `render_public::artifacts` by the page's
//! `render_key` → `format: 1` `ArtifactKind::Page` blocks, each keyed by its
//! original zero-based design-block index → batch live media → materialize.
//!
//! `Embed` is not materialized here. The caller can handle it with the private
//! transpile-only compiler, otherwise use the explicit legacy handoff.

use std::collections::{BTreeMap, BTreeSet};

use sea_orm::DatabaseConnection;
use sloray_config::Config;
use sloray_content::page_dto::{Page, PageBlock, PageDesign};
use sloray_content::{pages, render_public};
use sloray_media::dto::Media;
use uuid::Uuid;

use super::artifact::{ArtifactError, ArtifactKind, RenderArtifact};
use super::loader::{collect_media_ids, load_media};
use super::materialize::{RenderedBlock, materialize_block};

#[derive(Debug, thiserror::Error)]
pub enum PageLoadError {
    /// The slug is not public, or its selected artifact key was withdrawn.
    #[error("page not found")]
    NotFound,
    /// A public page has a render key but its artifact is missing a block,
    /// carries the wrong kind, or has an invalid layout. Transient/corrupt:
    /// answer 503, never fall back to rendering `body_md` here.
    #[error("page content is temporarily unavailable")]
    Unavailable,
    #[error(transparent)]
    Content(#[from] sloray_content::Error),
}

/// Typed result for a later route to turn into HTTP.
pub enum PageSnapshot {
    /// Every design block is native-safe and every Markdown-bearing block was
    /// materialized from the public artifact.
    Rendered(PageView),
    /// No artifact (rendering disabled), or an Embed without a native compiler.
    /// Hand off to the existing source renderer; do not materialize here.
    Legacy(Page),
}

pub struct PageView {
    pub page: Page,
    /// Materialized `Body`/`Markdown` blocks keyed by the **original zero-based
    /// design-block index**. `Action`/`Links`/`Applications` blocks are read
    /// from `page.design` by the route; they have no artifact block.
    pub rendered: BTreeMap<i32, RenderedBlock>,
}

/// Load one public page snapshot from Postgres and current media rows.
pub async fn load_page(
    db: &DatabaseConnection,
    config: &Config,
    slug: &str,
    group_sections: bool,
    embed_capable: bool,
) -> Result<PageSnapshot, PageLoadError> {
    let page = pages::by_slug(db, slug).await.map_err(content_error)?;
    if requires_legacy(&page, embed_capable) {
        return Ok(PageSnapshot::Legacy(page));
    }
    let key = page
        .render_key
        .expect("requires_legacy is true when render_key is absent");
    let mut artifacts = render_public::artifacts(db, &[key])
        .await
        .map_err(content_error)?;
    let value = artifacts.remove(&key).ok_or(PageLoadError::NotFound)?;
    let artifact = RenderArtifact::parse(&value).map_err(unavailable)?;
    validate_page_artifact(&artifact, &page.design, &page.body_md)?;
    let ids = collect_media_ids(artifact.blocks.iter());
    let media = load_media(db, config, &ids).await;
    assemble_page(page, artifact, &media, group_sections)
}

/// `Embed` is not translatable to safe static markup here, and a page with no
/// render key has no artifact. Both are explicit legacy handoffs.
pub(super) fn requires_legacy(page: &Page, embed_capable: bool) -> bool {
    page.render_key.is_none()
        || (!embed_capable
            && page
                .design
                .blocks
                .iter()
                .any(|block| matches!(block, PageBlock::Embed { .. })))
}

/// Pure assembly: validate the artifact against the design, then materialize.
pub(super) fn assemble_page(
    page: Page,
    artifact: RenderArtifact,
    media: &BTreeMap<Uuid, Media>,
    group_sections: bool,
) -> Result<PageSnapshot, PageLoadError> {
    validate_page_artifact(&artifact, &page.design, &page.body_md)?;
    let rendered = artifact
        .blocks
        .iter()
        .map(|block| (block.index, materialize_block(block, media, group_sections)))
        .collect();
    Ok(PageSnapshot::Rendered(PageView { page, rendered }))
}

/// The original zero-based indexes of design blocks the compiler should have
/// emitted: non-empty `Body`/`Markdown` blocks only.
pub(super) fn expected_indexes(design: &PageDesign, body_md: &str) -> BTreeSet<i32> {
    let mut indexes = BTreeSet::new();
    for (index, block) in design.blocks.iter().enumerate() {
        let text = match block {
            PageBlock::Body => body_md,
            PageBlock::Markdown { text } => text.as_str(),
            _ => continue,
        };
        if !text.trim().is_empty() {
            indexes.insert(index as i32);
        }
    }
    indexes
}

fn validate_page_artifact(
    artifact: &RenderArtifact,
    design: &PageDesign,
    body_md: &str,
) -> Result<(), PageLoadError> {
    if artifact.kind != ArtifactKind::Page {
        return Err(PageLoadError::Unavailable);
    }
    let mut actual = BTreeSet::new();
    for block in &artifact.blocks {
        if block.index < 0 {
            return Err(PageLoadError::Unavailable);
        }
        match design.blocks.get(block.index as usize) {
            Some(PageBlock::Body) | Some(PageBlock::Markdown { .. }) => {}
            _ => return Err(PageLoadError::Unavailable),
        }
        if !actual.insert(block.index) {
            return Err(PageLoadError::Unavailable);
        }
    }
    if actual != expected_indexes(design, body_md) {
        return Err(PageLoadError::Unavailable);
    }
    Ok(())
}

fn content_error(error: sloray_content::Error) -> PageLoadError {
    match error {
        sloray_content::Error::NotFound => PageLoadError::NotFound,
        other => PageLoadError::Content(other),
    }
}

fn unavailable(error: ArtifactError) -> PageLoadError {
    tracing::warn!(%error, "页面渲染成品不可用");
    PageLoadError::Unavailable
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, Utc};
    use serde_json::json;
    use sloray_content::page_dto::{PageBlock, PageDesign, PageHeader, PageWidth};

    use super::*;

    fn page(render_key: Option<Uuid>, blocks: Vec<PageBlock>, body_md: &str) -> Page {
        Page {
            id: Uuid::parse_str("44444444-4444-4444-8444-444444444444").unwrap(),
            render_key,
            slug: "about".into(),
            title: "关于".into(),
            summary: String::new(),
            body_md: body_md.into(),
            design: PageDesign {
                width: PageWidth::Reading,
                header: PageHeader::Plain,
                blocks,
            },
            editor_note: None,
            status: "published".into(),
            show_in_nav: true,
            nav_order: 0,
            dock_icon: "article".into(),
            version: 1,
            updated_at: DateTime::<Utc>::UNIX_EPOCH,
        }
    }

    fn artifact(blocks: serde_json::Value) -> RenderArtifact {
        RenderArtifact::parse(&json!({
            "format": 1, "kind": "page", "renderer_version": "fixture",
            "blocks": blocks
        }))
        .unwrap()
    }

    fn text_block(index: i32, html: &str) -> serde_json::Value {
        json!({"index": index, "parts": [html], "headings": []})
    }

    fn rendered_keys(snapshot: &PageSnapshot) -> Vec<i32> {
        match snapshot {
            PageSnapshot::Rendered(view) => view.rendered.keys().copied().collect(),
            PageSnapshot::Legacy(_) => panic!("expected rendered page"),
        }
    }

    #[test]
    fn body_and_markdown_keep_original_zero_based_indexes() {
        let key = Uuid::nil();
        let blocks = vec![
            PageBlock::Body,
            PageBlock::Action {
                label: "按钮".into(),
                url: "/go".into(),
            },
            PageBlock::Markdown {
                text: "# 第二段".into(),
            },
        ];
        let page = page(Some(key), blocks, "# 页面正文");
        assert!(!requires_legacy(&page, false));
        let artifact = artifact(json!([
            text_block(0, "<h2>页面正文</h2>"),
            text_block(2, "<h2>第二段</h2>")
        ]));
        let snapshot = assemble_page(page, artifact, &BTreeMap::new(), false).unwrap();
        let PageSnapshot::Rendered(view) = snapshot else {
            panic!("expected rendered page")
        };
        assert_eq!(
            view.rendered.keys().copied().collect::<Vec<_>>(),
            vec![0, 2]
        );
        assert_eq!(view.rendered[&0].code, "<h2>页面正文</h2>");
        assert_eq!(view.rendered[&2].code, "<h2>第二段</h2>");
        assert!(
            !view.rendered.contains_key(&1),
            "Action block has no artifact block"
        );
    }

    #[test]
    fn embed_or_missing_key_is_an_explicit_legacy_handoff() {
        let with_embed = page(
            Some(Uuid::nil()),
            vec![
                PageBlock::Body,
                PageBlock::Embed {
                    title: "组件".into(),
                    html: "<b>x</b>".into(),
                    css: String::new(),
                    ts: String::new(),
                    height: 300,
                },
            ],
            "正文",
        );
        assert!(requires_legacy(&with_embed, false));
        assert!(!requires_legacy(&with_embed, true));
        let no_key = page(None, vec![PageBlock::Body], "正文");
        assert!(requires_legacy(&no_key, false));
        assert!(requires_legacy(&no_key, true));
    }

    #[test]
    fn action_links_and_applications_are_native_without_artifact_blocks() {
        let blocks = vec![
            PageBlock::Body,
            PageBlock::Action {
                label: "按钮".into(),
                url: "/go".into(),
            },
            PageBlock::Links {
                title: "友链".into(),
                items: Vec::new(),
            },
            PageBlock::Applications,
        ];
        let page = page(Some(Uuid::nil()), blocks, "正文段落");
        assert!(!requires_legacy(&page, false));
        let artifact = artifact(json!([text_block(0, "<p>正文段落</p>")]));
        let snapshot = assemble_page(page, artifact, &BTreeMap::new(), false).unwrap();
        assert_eq!(rendered_keys(&snapshot), vec![0]);
    }

    #[test]
    fn non_page_artifact_is_unavailable() {
        let post = RenderArtifact::parse(&json!({
            "format": 1, "kind": "post",
            "blocks": [{"index": 0, "parts": ["<p>x</p>"], "headings": []}]
        }))
        .unwrap();
        let page = page(Some(Uuid::nil()), vec![PageBlock::Body], "正文");
        let result = assemble_page(page, post, &BTreeMap::new(), false);
        assert!(matches!(result, Err(PageLoadError::Unavailable)));
    }

    #[test]
    fn artifact_block_on_a_non_markdown_index_is_unavailable() {
        let blocks = vec![
            PageBlock::Body,
            PageBlock::Action {
                label: "按钮".into(),
                url: "/go".into(),
            },
        ];
        let page = page(Some(Uuid::nil()), blocks, "正文");
        let artifact = artifact(json!([
            text_block(0, "<p>正文</p>"),
            text_block(1, "<p>坏</p>")
        ]));
        assert!(matches!(
            assemble_page(page, artifact, &BTreeMap::new(), false),
            Err(PageLoadError::Unavailable)
        ));
    }

    #[test]
    fn missing_expected_block_is_unavailable() {
        let blocks = vec![
            PageBlock::Body,
            PageBlock::Markdown {
                text: "# 第二段".into(),
            },
        ];
        let page = page(Some(Uuid::nil()), blocks, "# 正文");
        let artifact = artifact(json!([text_block(0, "<h2>正文</h2>")]));
        assert!(matches!(
            assemble_page(page, artifact, &BTreeMap::new(), false),
            Err(PageLoadError::Unavailable)
        ));
    }

    #[test]
    fn empty_markdown_block_needs_no_artifact_block() {
        let blocks = vec![PageBlock::Body, PageBlock::Markdown { text: "   ".into() }];
        let page = page(Some(Uuid::nil()), blocks, "# 正文");
        let artifact = artifact(json!([text_block(0, "<h2>正文</h2>")]));
        let snapshot = assemble_page(page, artifact, &BTreeMap::new(), false).unwrap();
        assert_eq!(rendered_keys(&snapshot), vec![0]);
    }

    #[test]
    fn empty_body_page_renders_with_no_blocks() {
        let page = page(Some(Uuid::nil()), vec![PageBlock::Body], "   ");
        let artifact = artifact(json!([]));
        let snapshot = assemble_page(page, artifact, &BTreeMap::new(), false).unwrap();
        assert_eq!(rendered_keys(&snapshot), Vec::<i32>::new());
    }

    #[test]
    fn duplicate_artifact_index_is_unavailable() {
        let page = page(Some(Uuid::nil()), vec![PageBlock::Body], "正文");
        let artifact = artifact(json!([
            text_block(0, "<p>a</p>"),
            text_block(0, "<p>b</p>")
        ]));
        assert!(matches!(
            assemble_page(page, artifact, &BTreeMap::new(), false),
            Err(PageLoadError::Unavailable)
        ));
    }

    #[test]
    fn expected_indexes_ignore_non_markdown_and_blank_blocks() {
        let design = PageDesign {
            width: PageWidth::Reading,
            header: PageHeader::Plain,
            blocks: vec![
                PageBlock::Markdown { text: "x".into() },
                PageBlock::Action {
                    label: "a".into(),
                    url: "/a".into(),
                },
                PageBlock::Markdown { text: "  ".into() },
                PageBlock::Body,
            ],
        };
        assert_eq!(expected_indexes(&design, "body"), BTreeSet::from([0, 3]));
    }
}
