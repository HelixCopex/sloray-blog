//! Request-time editor and page previews.
//!
//! Previews share the persisted renderer's tree and sanitizer but differ in
//! three ways, all matching the Node worker: CRLF normalization before editor
//! previews, source-position attributes, and media hydration from a caller-
//! supplied map. Persisted artifacts never fetch media; they emit typed slots.

use serde::Serialize;

use crate::rich_render::{
    self, ContentImage, DiagramMeasurement, Heading, MediaMode, RenderKind, RenderOptions,
};
pub use crate::rich_render::{PreviewMedia, PreviewMediaMap, PreviewVariant};

const READING_MARKER: &str = "<!--sloray-reading-section-->";

#[derive(Clone, Copy, Debug, Default)]
pub struct PreviewOptions {
    pub source_positions: bool,
    pub measure_diagrams: bool,
    pub all_images: bool,
}

#[derive(Debug, Serialize)]
pub struct Preview {
    pub html: String,
    pub images: Vec<ContentImage>,
    pub character_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagrams: Option<Vec<DiagramMeasurement>>,
}

#[derive(Debug, Serialize)]
pub struct BlockRender {
    pub code: String,
    pub headings: Vec<Heading>,
}

/// Render an editor preview. The caller hydrates media first via
/// [`rich_render::preview_media_ids`].
pub fn render_preview(source: &str, options: &PreviewOptions, media: &PreviewMediaMap) -> Preview {
    // A native textarea exposes LF offsets even when the stored source uses CRLF.
    let normalized = normalize_newlines(source);
    let rendered = rich_render::render(
        &normalized,
        &RenderOptions {
            kind: RenderKind::Post,
            source_positions: options.source_positions,
            measure_diagrams: options.measure_diagrams,
            defer_large_images: false,
            prioritize_lead_photo: false,
            block_anchor_prefix: None,
            media: MediaMode::Preview(media),
        },
    );
    let images = rendered
        .images
        .into_iter()
        .filter(|image| options.all_images || needs_image_thumbnail(image))
        .collect();
    Preview {
        html: rendered.html.replace(READING_MARKER, ""),
        images,
        character_count: rendered.character_count,
        diagrams: options.measure_diagrams.then_some(rendered.diagrams),
    }
}

/// Render one independent page design block for the editor. The stored text is
/// not newline-normalized, matching the Node page-preview path.
pub fn render_page_block(
    source: &str,
    anchor_prefix: Option<&str>,
    media: &PreviewMediaMap,
) -> BlockRender {
    let rendered = rich_render::render(
        source,
        &RenderOptions {
            kind: RenderKind::Page,
            source_positions: false,
            measure_diagrams: false,
            defer_large_images: false,
            prioritize_lead_photo: false,
            block_anchor_prefix: anchor_prefix.map(str::to_owned),
            media: MediaMode::Preview(media),
        },
    );
    BlockRender {
        code: rendered.html.replace(READING_MARKER, ""),
        headings: rendered.headings,
    }
}

/// Mirrors `needsImageThumbnail` in `web/src/lib/markdown-images.ts`.
pub fn needs_image_thumbnail(image: &ContentImage) -> bool {
    image.thumbnail.is_none()
        && (!valid_dimensions(image.width, image.height)
            || image.width.is_some_and(|width| width > 3840)
            || image.height.is_some_and(|height| height > 3840))
}

fn valid_dimensions(width: Option<u32>, height: Option<u32>) -> bool {
    let (Some(width), Some(height)) = (width, height) else {
        return false;
    };
    width > 0
        && height > 0
        && width <= 65_535
        && height <= 65_535
        && u64::from(width) * u64::from(height) <= 268_435_456
}

fn normalize_newlines(source: &str) -> String {
    if !source.contains('\r') {
        return source.to_owned();
    }
    let mut output = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            output.push('\n');
        } else {
            output.push(character);
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_crlf_and_cr() {
        assert_eq!(normalize_newlines("a\r\nb\rc\n"), "a\nb\nc\n");
        assert_eq!(normalize_newlines("a\nb"), "a\nb");
    }

    #[test]
    fn thumbnail_filter_requires_small_valid_dimensions() {
        let image = ContentImage {
            url: "https://example.test/a.png".into(),
            start: 0,
            end: 1,
            width: Some(800),
            height: Some(600),
            placeholder: None,
            thumbnail: None,
            gallery: false,
            attribute_start: None,
            media_id: None,
            photo: None,
        };
        assert!(!needs_image_thumbnail(&image));
        let mut huge = image.clone();
        huge.width = Some(8000);
        huge.height = Some(6000);
        assert!(needs_image_thumbnail(&huge));
        let mut capped = image;
        capped.thumbnail = Some("/thumb.webp".into());
        assert!(!needs_image_thumbnail(&capped));
    }
}
