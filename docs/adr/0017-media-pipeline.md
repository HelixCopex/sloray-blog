# ADR-0017: Isolate the media pipeline and make object operations recoverable

**Status:** Accepted
**Date:** 2026-10-09

Media signing, object operations, and image encoding/decoding have stable responsibilities, and both HTTP and background tasks need to call them. The AWS SDK/image dependencies differ clearly. Following AGENTS.md 2.2, add sloray-media, which depends on config/store. Do not put object storage or encoding/decoding into HTTP handlers or the store.

Presigned PUTs write to the `private/` prefix for original images. The signature includes `If-None-Match:*`, `Content-Type`, and the SHA-256 checksum. Upload intents are stored in a separate table. During registration, verify ownership, expiration, the actual size from a `HEAD` request, and magic bytes read through a bounded `Range` request. Original images are not proxied through the API. The few bytes read for verification are a necessary exception to the earlier statement, "bytes never pass through the process."

Only after a worker verifies the full SHA-256 and safely decodes the image does it publish a re-encoded WebP. Original images always remain private. When object storage is not configured, writing and text publishing can work independently.

Media metadata and outbox tasks commit in the same transaction. Object writes, deletes, and CDN purges are repeatable deliveries. On failure, keep the task and back off; do not treat an error as completion.

The generated version goes into the variant key. Within a version, create objects only conditionally; use a new key when the specification changes.

Soft deletion immediately stops public references. It deletes the object asynchronously and requests a CDN purge.

Orphan GC outputs only candidates by default. An explicit `--apply` is required to delete `private/` original images older than 24 hours that have no registration or active intent. It does not scan other bucket prefixes.

Use SigV4 from the official AWS SDK and use rustls. Explicit credentials do not read instance metadata or the credential chain, so you do not need aws-config. Image types are limited to PNG/JPEG/WebP. Do not add infer or an EXIF parser. The existing `image` crate provides format detection. Re-encoding discards metadata. You can verify this by constructing a sample that contains metadata.

Superseded by ADR-0018 (the bucket isolation convention for original images and public derived images).
