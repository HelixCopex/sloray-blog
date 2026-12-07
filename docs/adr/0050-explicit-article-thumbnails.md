# ADR-0050: Generate article body image thumbnails explicitly in the editor

- **Status:** Accepted
- **Date:** 2026-11-26
- Adjusts the per-article generation timing in [ADR-0048](0048-deferred-article-image-originals.md) and [ADR-0049](0049-cross-origin-article-thumbnails.md).

Automatic generation lengthens the save flow and also makes it difficult for authors to inspect or replace generated results before saving. The article edit page fills in missing thumbnails through a separate action in the Dock and writes the results into the editor area. Saving and publishing continue to use the existing submission entry point. Existing `thumbnail` values are controlled by the author. Explicit generation and batch fill both preserve them.

Long Base64 strings are collapsed only in the editor. Preview, save, copy, and revision use the complete Markdown. You can close the lightbox immediately while it waits for the original image. Closing it ends the current load and restores the thumbnail and focus in the article body.
