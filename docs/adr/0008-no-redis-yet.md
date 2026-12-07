# ADR-0008: Do not introduce Redis yet, and document the trigger conditions

**Status:** Accepted

## Context

The default technology checklist for a "distributed blog" usually includes Redis. People use it for caching, sessions, counters, rate limiting, and queues. But every additional long-running process adds memory footprint, monitoring, backups, upgrades, and failure surface. On a single VPS, that cost is real.

## Decision

**M0–M5 do not introduce Redis.** Each need is met with existing means first:

| Need | Current approach | Why it is enough |
|---|---|---|
| Page caching | HTTP caching (`Cache-Control` + CDN/Caddy) | Read traffic is skewed, and the HTTP layer gives the highest cache hit rate without requiring application involvement |
| Sessions | Postgres `sessions` table (ADR-0007) | The database already exists, and it is naturally shared across multiple instances |
| Rate limiting | In-process `tower_governor` | On a single machine with one instance, this is equivalent to global rate limiting |
| View counts | Deduplication with the `post_view_daily` unique constraint + atomic increments on `post_stats` | Uses a unique constraint to gain correctness, with no row-lock contention path |
| Async jobs | Postgres `outbox` + `FOR UPDATE SKIP LOCKED` | SKIP LOCKED naturally lets a single-machine queue support multiple consumers |

## Rationale

* Each item above works correctly **without introducing a new failure source**.
* `SKIP LOCKED` and unique constraints replace middleware with the database's correctness guarantees. At single-machine scale, total complexity is lower. And **behavior does not change when you later run multiple nodes**.
* Introducing Redis early would hide the real bottleneck.

## Consequences and triggers

When any of the following conditions is met, re-evaluate this decision (write a new ADR that supersedes it):

1. **A second API node appears**: in-process rate limiting is no longer equivalent to global rate limiting.
2. **Counter writes become a bottleneck**: hot-row increments on `post_stats` start to queue noticeably. At that point, switch to Redis `INCR` plus periodic write-back, and **accept** the semantics of losing in-flight counts on process restart (this must be written into the documentation, not left for operators to guess).
3. **Short-lived state must span requests**: for example, verification codes, one-time tokens, and replay-prevention windows.
4. **Cache hit rates prove the HTTP layer is insufficient**: large numbers of repeated computations appear that cannot use a URL as a key.

When you introduce Redis, it **can only be a cache or derived store** in this architecture and must not become the sole storage location for any data (ADR-0005).
