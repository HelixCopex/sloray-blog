//! Native Markdown renderer for persisted articles/pages and editor previews.
//!
//! ADR-0076 keeps artifact format 1: this module owns the HTML, headings, image
//! metadata, Mermaid measurements and typed media slots; `crate::render` owns
//! the artifact envelope and block cache. The pipeline mirrors
//! `web/src/lib/render-markdown.ts`:
//!
//! parse MDT -> HAST-like tree -> raw HTML/sanitize -> Shiki-style code ->
//! article decorations -> alerts -> image frames/gallery -> math -> preview
//! positions -> reading sections -> heading ids -> page anchors -> serialize.
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use uuid::Uuid;

mod alerts;
mod code;
mod code_markup;
mod code_tokens;
mod flow;
mod footnotes;
mod gallery;
mod headings;
mod images;
mod inline;
mod inline_text;
mod math;
mod math_scan;
mod media_frames;
mod mermaid;
mod parse;
mod photo;
mod photo_attrs;
mod raw;
mod sanitize;
mod sections;
mod source_positions;
mod table;
mod tree;
mod util;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderKind {
    Post,
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SlotLayout {
    Inline,
    Figure,
}

pub struct RenderOptions<'a> {
    pub kind: RenderKind,
    pub source_positions: bool,
    pub measure_diagrams: bool,
    pub defer_large_images: bool,
    pub prioritize_lead_photo: bool,
    pub block_anchor_prefix: Option<String>,
    pub media: MediaMode<'a>,
}

pub enum MediaMode<'a> {
    Artifact,
    Preview(&'a PreviewMediaMap),
}

pub type PreviewMediaMap = BTreeMap<Uuid, PreviewMedia>;

#[derive(Clone, Debug, Default)]
pub struct PreviewMedia {
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub variants: Vec<PreviewVariant>,
    pub detail_variants: Vec<PreviewVariant>,
}

#[derive(Clone, Debug, Default)]
pub struct PreviewVariant {
    pub width: i32,
    pub url: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Heading {
    pub depth: u8,
    pub slug: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentImage {
    pub url: String,
    pub start: usize,
    pub end: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub gallery: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attribute_start: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<PhotoAttributes>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PhotoAttributes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lens: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focal_length: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aperture: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shutter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iso: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct GalleryInfo {
    pub count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct MediaSlot {
    pub kind: &'static str,
    pub id: Uuid,
    pub layout: SlotLayout,
    pub alt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<PhotoAttributes>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gallery: Option<GalleryInfo>,
    pub eager: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct DiagramMeasurement {
    pub source: String,
    pub start: usize,
    pub end: usize,
    pub fingerprint: String,
}

#[cfg(test)]
mod golden;
#[cfg(test)]
mod golden_corpus;
#[cfg(test)]
mod math_tests;

#[derive(Debug, Default)]
pub struct Rendered {
    pub html: String,
    pub headings: Vec<Heading>,
    /// External images with their sanitized `src`; media references are
    /// represented by [`MediaSlot`]s instead. Offsets are UTF-16 code units.
    pub images: Vec<ContentImage>,
    pub diagrams: Vec<DiagramMeasurement>,
    /// Push order, which is also the `data-index` order used by artifacts.
    pub media_slots: Vec<MediaSlot>,
    /// `countPreviewCharacters` value at the point the TS pipeline computes it.
    pub character_count: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct GalleryData {
    pub title: String,
    pub place: Option<String>,
    pub photos: Vec<usize>,
}

/// Mutable state shared by the pipeline stages.
pub(crate) struct Render<'a> {
    pub source: &'a str,
    pub line_starts: Vec<usize>,
    pub options: &'a RenderOptions<'a>,
    pub formulas: Vec<String>,
    pub images: Vec<ContentImage>,
    pub emitted: BTreeMap<usize, String>,
    pub galleries: BTreeMap<usize, GalleryData>,
    pub gallery_images: BTreeSet<usize>,
    pub diagrams: Vec<DiagramMeasurement>,
    pub slots: Vec<MediaSlot>,
    /// Formulas of the inline container currently being converted.
    pub regions: Vec<math_scan::Region>,
    /// Next unemitted formula in `regions`; traversal is document order.
    pub region_cursor: usize,
    /// Formula content continues until this source offset.
    pub suppress_until: Option<usize>,
    /// Source offset just past the last converted text node.
    pub text_cursor: usize,
    pub footnotes: Vec<footnotes::Definition>,
    pub footnote_order: Vec<String>,
    pub footnote_counts: BTreeMap<String, usize>,
    /// Byte span of the consumed attribute suffix; the next inline text sibling
    /// skips this prefix (mdast's `next.value = next.value.slice(...)`).
    pub trim_until: usize,
}

/// Render one Markdown block. The source is assumed LF-only; editor callers
/// normalize CRLF before calling, and persisted sources are stored that way.
pub fn render(source: &str, options: &RenderOptions<'_>) -> Rendered {
    let mut state = Render {
        source,
        line_starts: parse::line_starts(source),
        options,
        formulas: Vec::new(),
        images: Vec::new(),
        emitted: BTreeMap::new(),
        galleries: BTreeMap::new(),
        gallery_images: BTreeSet::new(),
        diagrams: Vec::new(),
        slots: Vec::new(),
        regions: Vec::new(),
        region_cursor: 0,
        suppress_until: None,
        text_cursor: 0,
        footnotes: Vec::new(),
        footnote_order: Vec::new(),
        footnote_counts: BTreeMap::new(),
        trim_until: 0,
    };

    let mut nodes = parse::document(&mut state);
    // `rehype-raw` + `rehype-sanitize`.
    nodes = sanitize::sanitize(nodes);
    // Shiki and the article-level wrappers run after sanitization.
    code::highlight(&mut state, &mut nodes);
    mermaid::transform(&mut state, &mut nodes);
    sections::article_components(&mut state, &mut nodes);
    alerts::apply(&mut state, &mut nodes);
    // `countPreviewCharacters` runs before image frames and MathML insertion.
    let character_count = source_positions::character_count(&nodes);
    images::frames(&mut state, &mut nodes);
    math::insert(&mut nodes);
    source_positions::mark(&state, &mut nodes);
    sections::reading_breaks(&mut nodes);
    let mut headings = headings::assign(&mut state, &mut nodes);
    sections::page_anchors(&state, &mut nodes, &mut headings);

    let html = tree::serialize(&nodes, &state.formulas);
    let images = media_frames::external(&state);
    Rendered {
        html,
        headings,
        images,
        diagrams: state.diagrams,
        media_slots: state.slots,
        character_count,
    }
}

impl<'a> Render<'a> {
    pub(crate) fn media(&self, id: Uuid) -> Option<&PreviewMedia> {
        match &self.options.media {
            MediaMode::Artifact => None,
            MediaMode::Preview(map) => map.get(&id),
        }
    }
}

/// Unique `media:` UUIDs in first-use order for preview hydration.
///
/// Only inline images (`![alt](media:…)`) count: `remark` keeps
/// `imageReference` as a distinct node type and `imageDimensions` never turns a
/// reference-style `media:` URL into a media slot, so the editor does not need
/// those images resolved either.
pub fn preview_media_ids(source: &str) -> Vec<Uuid> {
    parse::media_ids(source)
}
