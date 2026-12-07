# ADR-0005: Postgres as the single source of truth; derived data must be rebuildable

**Status:** Accepted

## Context

The system holds several kinds of "data": body text, comments, sessions, media files, search indexes, view counters, and HTTP caches. Their consistency and durability requirements differ sharply.

## Decision

1. **Postgres is the single source of truth for all business data.**
2. **All derived data must be fully rebuildable from Postgres**: search indexes, caches, aggregate counters, and thumbnails.
3. **Never dual-write.** When data must be synchronized to a second store, use an `outbox` table plus a worker to deliver it. The table was created in the initial migration but is not in use yet.
4. **The original images in object storage are authoritative for the original media**, and the `media` table records only metadata. Derived images (at different sizes) are rebuildable and may be garbage-collected and regenerated.

## Rationale

* As long as derived data can be rebuilt from the authoritative source, caches, indexes, and replicas all become **disposable**. Failure handling also degrades from "it must be recovered" to "rebuild it."
* Dual writes cause the classic partial failure problem. If the Postgres commit succeeds but the Meilisearch write fails, the two sides stay permanently inconsistent and cannot self-heal. The outbox turns a cross-store write into a local transaction plus retryable delivery.
* This decision is a **prerequisite for adding read replicas, adding nodes, and swapping search engines** in the future.

## Consequences

* Every derived store needs a rebuild entry point, such as the full search index rebuild command in M4.
* `post_stats` (counters) is derived data. Its authority is `post_view_daily` and `likes`. When counters are incorrect, you can recompute them instead of correcting the numbers manually.
* When a second store such as Meilisearch is introduced, the `outbox` table comes into use, and the worker must be idempotent: delivering the same event twice must not produce duplicate index entries.
