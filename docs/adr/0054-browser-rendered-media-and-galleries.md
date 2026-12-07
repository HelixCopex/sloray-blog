# ADR-0054: Upload finished photographs directly and compose galleries in Markdown

**Status:** Accepted
**Date:** 2026-11-27

## Constraints

The site owner manages camera source files, needs to deliver high-quality finished images in batches, and organizes galleries with the same writing workflow. Public access uses a smaller variant to preserve composition; the lightbox uses high-resolution pixels. Two buckets add maintenance work for deployment, backups, and upload configuration. R2's public domain grants read access to the entire bucket, so the new flow sends only bytes that have completed local processing to object storage.

## Decision

- Keep the browser presigned direct upload from ADR-0010, but change it to upload rendered image artifacts directly. The admin backend uses browser image decoding, sRGB Canvas, WebAssembly encoding from `@jsquash/webp`, and a field allowlist from `exifr`. Bundle only the pixel encoding entry point. The Photography and Standard presets let authors choose only overall quality and provide quality parameters that can be reliably re-verified. Public pages load only photos and reading interactions.
- Postgres records the authoritative media manifest and upload status, and the public bucket stores the authoritative rendered artifact bytes. Anyone who has obtained a rendered artifact URL can access it directly. Full validation during registration determines availability in the media library. Object keys and checksums are fixed. Partial failures can be re-signed. Deletion and CDN operations remain retryable. Backups store both the database and the public bucket; the author manages the original files. This ADR updates the conventions in ADR-0005, ADR-0010, and ADR-0017 regarding the source of new media bytes, rebuilding, and when media becomes public, and supersedes ADR-0018.
- `:::gallery` groups Markdown images. Stable `media:<UUID>` references let the server batch-read variants. External links continue to use ordinary Markdown image syntax; the author decides which parameters to make public. Alt text, captions, locations, and confirmed shooting parameters are part of the body content and are saved with the article and revisions.
- The expand migration preserves old media records and `v1` URLs. First deploy a version that can read both formats, then enable `v2` uploads. The compatible version keeps the old worker and old private bucket configuration for use during upgrades. New writes use only the public media bucket.

See the [media handbook](../media.md) for object storage migration and CORS settings. Browser dependency licenses are provided with the release package. [Encoding dependency license](../../web/public/licenses/media-encoding.txt)
