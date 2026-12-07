//! Native Markdown rendering: format-1 artifact compilation.
//!
//! The document renderer lives in [`crate::rich_render`]; this module owns the
//! persisted-artifact contract around it: block hashing, the page/comment
//! branches, media-slot splitting and the renderer fingerprint. Keeping the
//! two apart lets the artifact boundary stay stable while rendering evolves.
#![allow(clippy::module_name_repetitions)]

pub mod artifact;
pub mod preview;

pub use crate::rich_render::preview_media_ids;
pub use artifact::{compile, compile_document, split_parts};
pub use preview::{
    BlockRender, Preview, PreviewMedia, PreviewMediaMap, PreviewOptions, PreviewVariant,
    needs_image_thumbnail, render_page_block, render_preview,
};

/// The version stamped into artifacts and reported by the render worker.
///
/// `crates/content/build.rs` recomputes it from the renderer sources,
/// configuration and lockfile on every build. Release tooling asserts that the
/// packaged value equals `sloray render-worker --print-version`.
pub const fn fingerprint() -> &'static str {
    env!("SLORAY_RENDERER_FINGERPRINT")
}
