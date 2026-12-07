# ADR-0075: Cache public pages by content epoch and use conditional requests for repeat visits

- **Status:** Accepted
- **Date:** 2026-12-06
- Partially supersedes the "dynamic pages are always `public, no-cache` and never share caches" rule in [ADR-0014](0014-content-contract-and-ssr-build.md) and the `s-maxage` approach in [ADR-0003](0003-ssr-with-http-caching.md) (neither is the current implementation).

## Context

The v1.1.3 home page performs six database round trips for every reader: site identity, theme snapshot, site owner information, navigation pages, post list, and tag network. These queries usually do not change a single row between two requests. The measured composition of one anonymous `GET /` (release binary, isolated database, local loopback):

| Item | Value |
|---|---|
| Handler time p50 | 1.088 ms |
| SQL statements | 6.00 per request |
| Response body | 75,659 B (19,525 B after gzip) |
| gzip compression time | About 2.7 ms (longer than the handler itself) |
| `Cache-Control` | `no-store`, no `ETag`, no 304 possible |

`no-store` was the conservative choice in [ADR-0014](../adr/0014-content-contract-and-ssr-build.md) while CDN purge remained unverified. The cost is that every reader pays the full cost on every refresh, even though the blog's read-to-write ratio is very high.

At the same time, Lighthouse's `render-blocking` and LCP both point to the same thing: **the sooner the first-screen bytes arrive, the better**. The server already takes only 1 ms; what can be compressed is "paying this cost repeatedly", not "making this one request faster".

## Decision

1. **Postgres is the sole invalidation authority.** Add a single-row `content_epoch` table. A statement-level trigger runs `epoch + 1` after any write that affects public HTML and issues `NOTIFY sloray_content` in the same transaction. The trigger increments only once (not per row), and deliberately does **not** watch `post_stats`, `post_view_daily`, or `likes`: views and likes are high-frequency writes that do not change the bytes of public HTML.
2. **The in-process cache is keyed by epoch.** Each instance holds a byte cache capped at 64 MiB, discarded wholesale whenever the epoch changes. There is no per-entry invalidation: that would require a URL dependency graph, and missing one edge would serve a stale page. Blog writes are rare, so "invalidate everything" is both the simplest and the hardest to get wrong. The cache is not written to disk and does not go into a second store; after a restart, the first request goes back to the origin (consistent with AGENTS.md 3.2 / 3.3).
3. **The epoch is synchronized to memory through `LISTEN/NOTIFY`, and a cache hit does not query the database.** If the listening connection drops, the system degrades to "query the epoch once per request"; if that also fails, it bypasses the cache entirely. Better slow than to keep serving stale pages because of a dropped connection.
4. **Only anonymous requests enter the shared cache.** The criterion is "no session cookie of any kind". A reader carrying only a CSRF cookie sees exactly the same bytes as an anonymous reader (the CSRF cookie is never used to *read* a page), so it can still hit the cache. Requests with a session cookie go through full rendering and return `private, no-store`; admin navigation and edit entry points can never be sent to anyone else.
5. **Responses become revalidatable.** Successful public pages return `public, no-cache`, `Vary: Cookie, Accept-Encoding`, and a strong `ETag` covering the final bytes; an `If-None-Match` hit returns 304 with no response body. Error and degraded states (503/404/422) stay `no-store`, so they self-heal as soon as the upstream recovers.
6. **The gzip artifact is stored alongside the cache.** Compression happens once on a miss; on a hit, the already-compressed bytes are sent directly. The `ETag` always covers the uncompressed bytes, meeting RFC 9110's validation requirements for content negotiation.

## Degraded renders stay out of the cache

A render can "succeed but be incomplete": if the home page's tag network or post list fails to read, the page still returns 200, with that region replaced by a placeholder notice. Those bytes **do not enter the cache**, the response header is `no-store`, and the next request renders again.

The reason is that the epoch only advances on content writes. If an incomplete page were cached by epoch, a transient database error would be frozen in place until the site owner next published; readers would see "service temporarily unavailable" while the service had in fact recovered long ago. The renderer reports whether a render is complete or incomplete (`Rendered::complete` / `Rendered::degraded`), and the cache layer only decides whether to store based on that.

On a cache hit, the reverse applies: a hit means the previous render was complete, so even if the underlying read fails at this moment, those complete bytes continue to be sent. Readers would rather see correct content from a few seconds ago than a broken widget. Both paths are covered by `web/scripts/tag-network-browser.mjs`: first verify that a hit preserves the previous complete page, then advance the epoch (simulating a content write) and verify that the placeholder notice appears and is not cached.

## Tradeoffs

- There is one extra "epoch read", but it happens only on a cache miss or when the listener is disconnected.
- Wholesale discard means one post publication invalidates the cache for all pages, including pages unrelated to that post. At blog scale this is the right tradeoff: rebuilding 20 pages is much cheaper than maintaining a dependency graph.
- With multiple instances, each instance keeps its own cache. The epoch is broadcast through `NOTIFY`, so invalidation is still global and no shared memory between instances is needed.
- `no-cache` does not mean "do not cache". A shared cache (CDN) still has to go back to the origin to validate, but validation is a 304, cutting bandwidth cost from 19.5 KB to about 200 B. It can be enabled safely without purge because every request is validated.

## Acceptance

Measured (same machine, same isolated database, release binary, 3 repeated rounds):

| Concurrency | Before | After | Multiple |
|---|---|---|---|
| 1 (new connection) | 819 req/s, p50 1.088 ms | 3,045 req/s, p50 0.293 ms | 3.7× |
| 8 (new connection) | 2,865 req/s | 5,120 req/s | 1.8× |
| 32 (new connection) | 2,960 req/s | 4,866 req/s | 1.6× |
| 1 (keep-alive + gzip, the browser's actual shape) | — | 11,515 req/s, p50 0.16 ms | — |
| Repeat visit (conditional request) | 200 + 75,659 B | 304 + 0 B | — |

The new-connection tiers are dominated by fixed overhead beyond TCP and gzip, which dilutes the gain; the keep-alive figure of 11,515 req/s is the throughput a browser actually gets, roughly 14× the 819 req/s before the change.

Supporting changes on the style and script side (same round, all confirmed by A/B comparison with the same fixture):

| Page (mobile) | Before | After |
|---|---:|---:|
| Post | 84 | 90 |
| Album | 85 | 89 |
| Image lightbox | 85 | 92 |
| Comment step-up verification | 84 | 86 |
| Home | 91 | 94 |

The changes were: inline all styles (render-blocking requests 4 → 0; repeat visits pay only one 304 thanks to the `ETag` in this ADR), stop unconditionally prefetching the Mermaid engine, and move home-page-specific styles out of the shared layout. Reverting to external styles dropped the post page from 93 back to 85, confirming that inlining is the source of the gain. The remaining 1–4 points on comment pages come from interaction script execution, unrelated to styles, and are recorded in [KI-0005](../known-issues.md).

Correctness is guarded by these tests: `scripts/smoke-native-home.py` (304, invalidation on publish, session isolation, no admin navigation in anonymous pages), `scripts/smoke-native-tags.py`, `scripts/smoke-native-search.py`, `scripts/smoke-tag-links.py`, and the unit tests in `crates/web/src/page_cache.rs` (epoch discard, per-URL keying, oversized entries, compressed artifacts are decodable).

## Not adopted

- **`s-maxage` + `stale-while-revalidate`** (the original approach in ADR-0003): after a post is retracted, the shared cache would keep serving the old page for the TTL. `no-cache` + a strong `ETag` buys the same bandwidth benefit with one 304, without a window in which retracted content is visible.
- **Redis or a separate cache process**: the trigger conditions in ADR-0008 are still unmet. The epoch is single-row, single-read, rebuildable derived data, so keeping it in-process is enough.
- **Persisting render results into Postgres**: that would turn "rendering" into a second data source requiring migration, backup, and rollback, when it can be rebuilt entirely from existing data.
