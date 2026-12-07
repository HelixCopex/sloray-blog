# ADR-0010: Object storage for media + browser presigned direct upload

**Status:** Accepted

## Context

The blog needs to store images. Options:

1. Store images on local disk and serve static files directly from Caddy.
2. Upload through the API, which then transfers the files to object storage.
3. Object storage (R2 / S3) with browser presigned direct upload.

## Decision

**Option 3.** Hosted S3-compatible object storage (Cloudflare R2). The browser uploads directly using a presigned URL issued by the API. The API only issues presigned URLs and records metadata. For details, see [`docs/media.md`](../media.md).

## Rationale

1. **Option 1 directly breaks "process statelessness".** Local disk becomes state that cannot be rebuilt. After you add a second node, users randomly see broken images. You also need a separate backup setup. Item 1 of the "distributed-ready" checklist in ADR-0001 explicitly prohibits this.
2. **Option 2 forces the API to move bytes.** The entire file passes through API process memory. Large images or slow networks cause timeouts and fill up connections. The API should handle only metadata.
3. **R2 egress traffic is free.** Images are the main traffic. This directly determines long-term cost.
4. **Presigned direct upload fits naturally with statelessness**: the API needs no temporary directory, no multipart upload, and does not need to hold anything beyond the request lifecycle.

## Consequences

* **The two stores cannot commit atomically**, so upload is two-phase. Upload the object directly first, then record the database row. On inconsistency, allow only "object exists but no row" (orphan), and let GC reconcile it. **Never allow the reverse** (row points to a nonexistent object). That directly produces broken images that cannot self-heal.
* **A presigned PUT cannot limit file size.** You must verify the actual `Content-Length` with `HEAD` when you record the row. To block before upload, switch to POST Policy.
* **Expose only derived images; archive originals to a private prefix.** Image re-encoding naturally strips EXIF (including GPS), avoiding privacy leaks.
* **Prohibit SVG uploads.** SVG can embed `<script>`; serving it same-origin is equivalent to stored XSS.
* The caching strategy depends on immutability: **the key contains uuidv7, and content never overwrites the same key**. To change an image, generate a new key. Otherwise, long-lived immutable caching continues to serve old content.
* Deletion must explicitly purge the CDN (the same class of problem as cache invalidation in ADR-0003).

## Re-evaluation triggers

* You need image processing capabilities (on-demand cropping, format negotiation, face detection) → consider introducing imgproxy or Cloudflare Images, keeping the API out of it.
* The operational cost of self-hosted MinIO is lower than the managed fee (not currently true; single-machine self-hosting also adds a backup responsibility).
