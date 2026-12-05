//! Read side of a persisted `format: 1` render artifact (post / page / comment).
//!
//! The render worker turns Markdown into a manifest of sanitized HTML fragments
//! and typed media slots. This module rebuilds the final HTML from one of those
//! manifests plus the *current* media rows. It deliberately does **not** parse
//! Markdown, run a sanitizer, or touch the database.
//!
//! Security boundary:
//! * Artifact string parts are already-sanitized HTML produced by our worker.
//!   They are concatenated verbatim and must never come from an untrusted source.
//! * Only typed [`MediaSlot`] values are escaped here, through the crate's
//!   existing [`crate::html::escape`].
//! * Public visibility is the caller's responsibility. This module accepts any
//!   manifest it is given. A real caller must read it through
//!   `sloray_content::render_public::artifacts`, which only returns artifacts
//!   owned by a current public snapshot.
//!
//! HTTP note (for the later route phase): the article page's ETag must hash the
//! **final assembled HTML document** (template + materialized body), while the
//! JSON API keeps its separate `render_key`-based representation ETag. This
//! module only produces the body fragment; it does not compute either ETag.

mod artifact;
mod materialize;
mod media;

#[cfg(test)]
mod tests;

pub use artifact::{
    ArtifactBlock, ArtifactError, ArtifactKind, ArtifactPart, GallerySlot, Layout, MediaSlot,
    PhotoAttributes, RenderArtifact, TocHeading,
};
pub use materialize::{RenderedBlock, materialize, materialize_block};
