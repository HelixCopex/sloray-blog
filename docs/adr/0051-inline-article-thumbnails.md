# ADR-0051: Provide a single-image thumbnail action after image Markdown

- **Status:** Accepted
- **Date:** 2026-11-26
- Adjusts the operation entry point and batch scope of [ADR-0050](0050-explicit-article-thumbnails.md).

The generate button in the Dock and the media picker use the same image icon. Authors also have trouble telling which images in the body an action will change.
When the editor detects an image whose long edge exceeds 3840px and that lacks `thumbnail`, it shows a "Thumbnail" button after the image's Markdown.
The button changes only the editor content for that image; the author still triggers the save. Existing inline WebP or manually specified thumbnail URLs remain in use.

Batch completion in the article list processes only large images that meet the same conditions. Images without specified dimensions are measured first; on successful generation, the width and height required for rendering are also written.
Thumbnail generation and batch completion preserve the existing gradient. Normal saves in the editor continue to use the existing dimension and gradient completion flow.
