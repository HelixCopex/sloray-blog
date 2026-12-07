# ADR-0049: Read cross-origin original images when saving the article body to generate thumbnails

- **Status:** Accepted
- **Date:** 2026-11-26
- Extends the thumbnail generation flow in [ADR-0048](0048-deferred-article-image-originals.md).

The browser can display external images. Without CORS authorization, the article editor cannot use Canvas to read pixels and generate thumbnails. If cross-origin reads ran during public article rendering, every visit could be subject to the origin site's latency and availability. Any reader could also indirectly trigger a read.

Saving and bulk backfill still prefer images that the browser can read directly. When cross-origin fallback is required, the existing Astro service reads public bitmaps for logged-in authoring requests that pass CSRF checks. It validates the address at every hop and binds the connection to the validated DNS result. The fallback limits ports, response size, total duration, redirects, and concurrency, and does not forward user credentials. The browser remains responsible for encoding WebP, and the thumbnail is saved together with the article body. Public article rendering uses only saved thumbnails and metadata. When a thumbnail is unavailable, show an explicit message and allow the original image to be read in the lightbox.
