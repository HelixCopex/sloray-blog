//! Assemble a document body from a parsed artifact plus resolved media.

use std::collections::BTreeMap;

use sloray_media::dto::Media;
use uuid::Uuid;

use super::artifact::{ArtifactBlock, ArtifactPart, Layout, MediaSlot, RenderArtifact, TocHeading};
use super::media;

/// The HTML fragment for one block and its table-of-contents headings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedBlock {
    pub code: String,
    pub headings: Vec<TocHeading>,
}

/// Materialize every block, keyed by its original `index`. Pure: it performs no
/// visibility check and no I/O. The caller must pass an artifact obtained from a
/// public-snapshot-gated read.
pub fn materialize(
    artifact: &RenderArtifact,
    media: &BTreeMap<Uuid, Media>,
    group_sections: bool,
) -> BTreeMap<i32, RenderedBlock> {
    artifact
        .blocks
        .iter()
        .map(|block| (block.index, materialize_block(block, media, group_sections)))
        .collect()
}

/// Materialize one block. `group_sections` wraps each reading-section run in
/// `<div class="reading-section">` exactly like the Astro reader does when the
/// active theme has no custom CSS.
pub fn materialize_block(
    block: &ArtifactBlock,
    media: &BTreeMap<Uuid, Media>,
    group_sections: bool,
) -> RenderedBlock {
    const START: &str = "<div class=\"reading-section\">";
    let groups = group_sections
        && block
            .parts
            .iter()
            .any(|part| matches!(part, ArtifactPart::Section));
    let mut code = if groups {
        START.to_owned()
    } else {
        String::new()
    };
    for part in &block.parts {
        match part {
            ArtifactPart::Text(text) => code.push_str(text),
            ArtifactPart::Section => {
                if groups {
                    code.push_str("</div>");
                    code.push_str(START);
                }
            }
            ArtifactPart::Slot(slot) => {
                code.push_str(&media_html(slot.as_ref(), media.get(&slot.id)));
            }
        }
    }
    if groups {
        code.push_str("</div>");
    }
    RenderedBlock {
        code,
        headings: block.headings.clone(),
    }
}

fn media_html(slot: &MediaSlot, media: Option<&Media>) -> String {
    match slot.layout {
        Layout::Inline => media::inline_media(
            &slot.alt,
            slot.title.as_deref(),
            slot.placeholder.as_deref(),
            media,
        ),
        Layout::Figure => media::photo_figure(
            &slot.alt,
            slot.title.as_deref(),
            slot.photo.as_ref(),
            slot.placeholder.as_deref(),
            slot.gallery.as_ref(),
            slot.eager,
            media,
        ),
    }
}
