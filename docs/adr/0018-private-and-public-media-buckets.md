# ADR-0018: Original images and public derived images use different buckets

**Status:** Accepted
**Date:** 2026-10-09

This ADR supersedes the deployment convention in ADR-0017 that used a path prefix to indicate that original images were private.

## Constraints and problem

Original images may contain metadata such as location. A custom domain on R2 enables public access at the bucket level; the `private/` prefix is not access control by itself. If original images and derived images share a public bucket, a visitor who knows the object key can still read the original image.

## Decision

`s3.bucket` stores only original images, with its custom domain and r2.dev public access disabled. `media_public_bucket` stores only WebP re-encoded by the worker and is bound to `media_public_base_url`. The two buckets must be different. The public bucket and its address must be configured as a pair. API-signed PUT requests always target the private bucket; the worker's writes and deletions of derived images target the public bucket.

## Consequences

Operations must create two buckets, and application credentials need read and write access to both. For original images that have already been made public, you must close the public entry point and clear historical caches. Upgrading the application alone cannot retract external caches. Postgres still records authoritative media information, and derived images can still be rebuilt from original images.

Basis: [Cloudflare R2 public buckets](https://developers.cloudflare.com/r2/buckets/public-buckets/).

Superseded by [ADR-0054](0054-browser-rendered-media-and-galleries.md).
