# ADR-0074: Deploy only Axum Web and retire the private original image bucket

- **Status:** Accepted. Native Web is no longer in a trial phase. This decision supersedes the dual-mode deployment in [ADR-0072](0072-axum-pages-and-direct-static-assets.md) and the legacy reader fallback in [ADR-0073](0073-embed-compiler-without-astro-http.md).
- **Date:** 2026-12-06

## Context

The signed bundle for `v1.0.0` contains both native pages and the Astro HTTP entry point. On 2026-12-06, after SV1 switched to native mode, two Axum instances serve pages and APIs, OpenResty serves static assets directly from the release directory, and 4321 no longer listens. The signed bundle's legacy HTTP entry point, manual enablement flag, and per-route trial switches no longer serve production traffic.

For media, [ADR-0054](0054-browser-rendered-media-and-galleries.md) has moved the authoritative image bytes to the public rendered-artifact bucket. The existence of public `v1` WebP URLs is not a reason to retain the ability to issue, read, write, and rebuild private camera originals. SV1 has no active legacy upload grants, unprocessed legacy media tasks, or legacy private bucket configuration, and the length and SHA-256 of every in-use rendered artifact match the database manifest.

## Decision

1. Axum takes over dynamic HTTP. Astro continues to build private page shells and public browser assets, and Node continues to perform Markdown rendering and embed previews through a private process. The runtime has no Astro HTTP service. Refuse activation when required artifacts are missing, and return a non-cacheable 503 when a single request temporarily cannot obtain a rendered artifact. The production proxy maps only the public allowlist to `current` and `previous` and does not fall back to Astro. Existing page URLs, trailing slashes, sessions, forms, and caching semantics remain supported.
2. The minimum rollback baseline is the signed `v1.0.0` running natively. First verify receivers and proxies in an isolated environment and against the existing baseline, then install a new signed bundle. Switching back still uses the release lock, recovery log, render read-side override check, and two generations of assets. Deployments that still use Astro first run the native cutover procedure for `v1.0.0`.
3. The application manages only the public rendered-artifact bucket. Before exiting the legacy private bucket, you must inventory in-flight legacy grants, valid media that has not been generated, historical references, and pending tasks. Existing `v1` rendered artifacts keep their original domain and object keys. Retain read, delete, and public bucket cleanup protections. Keep the database structures that let `v1.0.0` switch back; do not drop legacy tables or columns in this release. The database and authoritative media continue to be backed up separately and restored together. The application does not archive or destroy the physical private bucket.
4. This release explicitly retires the POST on `/api/v1/admin/media/presign`, the POST on `/api/v1/admin/media`, and the `s3_bucket` field in the settings contract. `GET /api/v1/admin/media` and the existing `/api/v1/admin/media/uploads` manifest upload contract remain. Release notes list this incompatible change and the migration method. Compatibility checks continue to compare other `/api/v1` contracts.

---

This decision also supersedes the arrangements for a separate Astro HTTP process in [ADR-0001](0001-two-deployables.md), [ADR-0003](0003-ssr-with-http-caching.md), and [ADR-0013](0013-nginx-reverse-proxy.md). It does not change the public snapshot and renderer boundary in [ADR-0068](0068-persisted-markdown.md).
