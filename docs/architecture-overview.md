# Architecture overview

This page is the end-to-end picture: which half of the repository owns what, how a request
travels, and where memory, database connections, and bandwidth actually go. It summarizes
rather than replaces the normative documents — the hard rules are in [AGENTS.md](../AGENTS.md),
the data model and contracts are in [Architecture and implementation](architecture.md), and
the host procedure is in the [deployment manual](deployment.md).

## 1. One binary, four units, one proxy

The runtime is a single `sloray` binary. Astro is a **build-time** tool: it emits page shells
and browser assets, and it does not run in production. There is no Node runtime, no second
HTTP service, and no port 4321 (see [ADR-0074](adr/0074-axum-only-and-single-media-bucket.md)
and [ADR-0076](adr/0076-rust-renderer-to-remove-node.md)).

```mermaid
flowchart TB
    accTitle: Production topology
    accDescr: Readers and the site owner reach Nginx over HTTPS. Nginx serves hashed assets from the release directory and forwards every other request to one of two Axum instances. Both instances, the render worker, and the timer worker use Postgres. Image bytes never pass through the proxy or the API: the browser encodes them and uploads them straight to the public bucket.

    subgraph users["Users"]
        reader["Reader browser<br/>anonymous"]
        owner["Owner browser<br/>Admin, session cookie"]
    end

    nginx["Nginx / OpenResty<br/>TLS and same-origin split<br/>static allowlist, passive failover"]
    assets["releases/&lt;version&gt;/web/dist/client<br/>hashed assets, current then previous"]

    subgraph app["Application: one binary, four systemd units"]
        api1["sloray serve<br/>127.0.0.1:8080"]
        api2["sloray serve<br/>127.0.0.1:8081"]
        render["sloray-render<br/>render-worker --bootstrap"]
        worker["sloray-worker.timer<br/>worker --once, every 5 s"]
    end

    pg[("PostgreSQL 16+<br/>authoritative state")]
    bucket[("Public bucket + CDN<br/>WebP artifacts")]

    reader -->|HTTPS| nginx
    owner -->|HTTPS| nginx
    nginx -->|dynamic requests| api1
    nginx -->|dynamic requests| api2
    nginx -.->|read only| assets
    api1 -->|SQL| pg
    api2 --> pg
    render -->|"claim job, write artifact"| pg
    worker -->|outbox| pg
    worker -.->|"delete object, purge CDN"| bucket
    reader -.->|image GET| bucket
    owner -.->|"presigned PUT"| bucket
```

Two Axum instances exist so releases can restart them one at a time behind the proxy. That
works only because the process keeps no unrecoverable local state: sessions, rate limits, and
configuration live in Postgres and `shared/config.json`. `ProtectSystem=strict` plus a single
`ReadWritePaths=shared/` makes that a hard boundary rather than a convention.

## 2. What each half owns

| Concern | Front end (`web/`) | Back end (`crates/`, `src/`) |
|---|---|---|
| Page structure | 41 `.astro` sources → 38 page shells and 56 partials, with `__SLORAY_*__` slots | Fills the slots from live data on every request |
| Styling | 41 stylesheets, inlined into the document at build time | Chooses theme tokens and custom CSS per site |
| Interaction | 117 TypeScript modules and 5 `.mjs` helpers: editor, lightbox, Dock, galleries, comments | Enforces permissions, moderation, CSRF, version locks |
| Media encoding | Decodes, resamples, and encodes WebP in a worker, then uploads directly | Issues presigned permits and verifies the uploaded bytes |
| Contracts | Types generated from `docs/api/openapi.json` | Produces the schema: 62 paths, 82 operations |
| Persistence | None | Postgres only; the browser never sees a connection string |

The split is deliberate: **the front end decides how a page looks, the back end decides what
may appear on it.** Anything that must not be forged — who may edit, whether a comment is
approved, whether a save wins a version race — is server-side and has no browser counterpart.

Rust is organized as nine crates plus the root binary, and dependencies point one way:

```text
config ← store ← auth ← setup ← web
   ↑                              ↑
   └──────── migration ───────────┘

content → store          media → config, store
captcha → (none)         web   → everything above
```

`routes → business crate → store → Postgres`. The HTTP layer parses, authenticates, calls a
business function, and builds a response; it holds no business rules. `store` knows table
shapes and nothing else. Public contracts are DTOs, never SeaORM models.

## 3. Data flow

Three paths share Postgres and differ everywhere else.

```mermaid
flowchart TB
    accTitle: Read, write, and media paths
    accDescr: An anonymous read is answered from the in-process page cache keyed by the content epoch, or rendered from Postgres on a miss. A write commits content and outbox rows in one transaction, advances the epoch, and invalidates every instance. Media bytes are encoded in the browser and uploaded straight to the public bucket, with only the manifest registered in Postgres.

    subgraph read["Read path"]
        r1["GET /posts/x"] --> r2{"session cookie?"}
        r2 -->|no| r3["page cache<br/>keyed by content epoch"]
        r3 -->|hit, no SQL| r4["200 with ETag<br/>or 304, zero bytes"]
        r3 -->|miss| r5["about 6 SQL reads<br/>site, theme, posts, tags"]
        r5 --> r6["load format-1 artifact<br/>and media rows"]
        r6 --> r7["assemble, gzip once<br/>store in cache"]
        r7 --> r4
        r2 -->|yes| r8["full render<br/>private, no-store"]
    end

    subgraph write["Write path"]
        w1["POST /api/v1/...<br/>plus CSRF"] --> w2["one transaction:<br/>content plus outbox"]
        w2 --> w3["statement trigger<br/>epoch + 1, NOTIFY"]
        w3 --> w4["every instance<br/>drops all cached pages"]
        w2 --> w5["render job"]
        w5 --> w6["native renderer<br/>writes format-1 artifact"]
        w6 --> w7["cdn.purge enqueued"]
    end

    subgraph media["Media path"]
        m1["browser decodes<br/>and encodes WebP"] --> m2["PUT presigned URL<br/>to public bucket"]
        m2 --> m3["POST register:<br/>bytes, size, SHA-256"]
        m3 --> m4["media manifest<br/>in Postgres"]
    end

    read ~~~ write
    write ~~~ media
```

### Read path

The only branch that matters is whether the request carries a session cookie
([`page_response::anonymous`](../crates/web/src/page_response.rs)). Anonymous responses are
byte-identical for every reader, so they may be shared and revalidated; anything with a
session may contain admin navigation and is never shared.

A miss performs roughly six reads (site identity, theme snapshot, owner profile, navigation
pages, post list, tag network), loads the persisted `format-1` artifact instead of parsing
Markdown, batch-loads the media rows that artifact references, assembles the document, and
compresses it once. Compression happens on the miss because it costs more than the reads the
cache exists to remove. The cache stores both the identity bytes and the gzip bytes, so a hit
is a memory copy.

A hit performs **zero** database reads. The epoch is held in memory and refreshed by a
dedicated `LISTEN` connection, so even the "is this still current" question is local.

Degraded renders — a sub-read failed and a placeholder was substituted — are returned with
`no-store` and never enter the cache. The epoch only moves on writes, so caching an
incomplete page would freeze a transient database error until the owner next publishes.

### Write path

Content and outbox rows commit in one transaction, with optimistic version checks. A
statement-level trigger increments `content_epoch` and issues `NOTIFY sloray_content` in the
same transaction, so the notification is delivered only on commit. Each instance holds one
listener connection; on notification it discards the whole cache rather than invalidating
entries individually. Maintaining a URL dependency graph is more code and one missing edge
serves stale HTML, while writes are rare enough that rebuilding a handful of pages is cheap.

After the commit, a render job turns Markdown into the artifact that readers will load. The
worker claims jobs with `FOR UPDATE SKIP LOCKED`, so several workers never take the same job,
and a failed delivery keeps its row and backs off exponentially up to 900 seconds.

### Media path

Image bytes never pass through the site proxy. The browser decodes, corrects orientation,
resamples, and encodes WebP in a worker thread, then uploads each tier with a presigned PUT
that is valid for ten minutes and pins `Content-Type`, `If-None-Match`, and the SHA-256.
Registration reads the object back and verifies byte count, full checksum, WebP pixels, and
dimensions before the manifest becomes authoritative. Public media is served from the media
domain, so image traffic does not consume API bandwidth or database connections.

## 4. How invalidation reaches both instances

```mermaid
sequenceDiagram
    accTitle: Publish to invalidation
    accDescr: The owner saves a post; the API commits content and outbox rows and the trigger advances the epoch; Postgres notifies both listeners after commit; each instance drops its cache; the next read re-renders once and the artifact is reused until the next write.

    participant B as Owner browser
    participant A as sloray serve
    participant P as PostgreSQL
    participant R as sloray-render
    participant C as Other instance

    B->>A: POST /api/v1/admin/posts with CSRF
    A->>P: BEGIN, write post and revision, enqueue outbox
    P->>P: epoch + 1, NOTIFY sloray_content
    A->>P: COMMIT
    P-->>A: notification
    P-->>C: notification
    A->>A: drop cached pages
    C->>C: drop cached pages
    R->>P: claim render job
    R->>P: write format-1 artifact
    B->>A: immediate read
    A->>P: render once, store under new epoch
```

The API also promotes the epoch it just read before responding, because `NOTIFY` is
asynchronous: without that, the writer's own next request could still hit bytes rendered
before the write.

If the listener disconnects, the instance falls back to one epoch read per request, and if
that also fails it bypasses the cache entirely. Slower, never stale.

## 5. Resource footprint

Measured on the release binary unless noted. The memory figure is a local measurement without
a database attached; it shows the process floor, not a production ceiling.

| Resource | Value | Where it comes from |
|---|---|---|
| Binary | 37 MB | `target/release/sloray` |
| Browser assets | 4.6 MB client, 4.9 MB page shells | `web/dist` |
| Shipped server payload | 4.9 MB, down from 26 MB | node-free finalize drops `.mjs` and `chunks/` |
| `serve` resident memory | about 18 MB idle, 21 MB after 50 home requests | measured locally, no database |
| Page cache | 64 MiB per instance, 2 MiB per entry, 600 s maximum age | [`page_cache`](../crates/web/src/page_cache.rs) |
| Database pool | 10 connections per instance, 5 s acquire timeout | [`store`](../crates/store/src/lib.rs) |
| Epoch listener | exactly 1 connection per instance | [`epoch_tracker`](../crates/web/src/epoch_tracker.rs) |
| Render worker | about 15 MiB resident, 45 s per job | [verification record](verification.md) |
| Worker interval | every 5 s, 20 outbox jobs per tick | `sloray-worker.timer` |
| Anonymous HTML | 75.6 KB, 19.5 KB after gzip | home page fixture |
| Repeat visit | 304, about 200 bytes | strong `ETag` over final bytes |

Connection budget on a 2 GB host: two pools of ten, two listener connections, and one or two
each for the worker and the renderer — roughly 25 of `max_connections=50`. The rest is
headroom for `psql`, backups, and restores.

Per-request cost is dominated by what the request has to do, not by the framework:

| Request | SQL | CPU | Bytes out |
|---|---|---|---|
| Anonymous, cache hit | 0 | memory copy | 19.5 KB, or 0 on 304 |
| Anonymous, miss | ~6 | assembly plus one gzip | 19.5 KB |
| Signed in | ~6+ | full render | uncached |
| Write | 1 transaction | auth, validation | small |

## 6. Failure behavior

| Failure | Behavior |
|---|---|
| Database unreachable at boot | `serve` still starts, `/readyz` returns 503, `/setup` stays available |
| Database unreachable later | reads fail closed; the epoch listener degrades to per-request reads, then to no cache |
| One instance down | Nginx fails over for GET and HEAD; already-sent writes are not replayed |
| Render artifact missing | non-cacheable 503 for that request; nothing is rendered from source at read time |
| Sub-read fails | degraded page with a placeholder, `no-store`, retried on the next request |
| Outbox delivery fails | row retained, exponential backoff to 900 s, idempotent retry |
| Configuration changed | other instances pick it up within about 2 s from the shared file |

## 7. What is deliberately absent

No microservices, no message broker, no Redis, no separate search engine, no Kubernetes, and
no local file storage for the API. Search runs in Postgres with an optional Chinese extension
and an application tokenizer fallback; caching is a process-local map; background work is a
timer over an outbox table. Each of those is a decision with a recorded rationale in
[`docs/adr/`](adr/README.md), and each answers the same question: if this is lost, can it be
rebuilt from Postgres?

The one exception is authoritative media, which lives in the public bucket. That is why the
database and the bucket are backed up and restored together, never separately.

## 8. Where to read next

| Question | Document |
|---|---|
| Why the layers and crates are shaped this way | [Architecture and implementation](architecture.md) |
| Why a decision was made | [Decision records](adr/README.md) |
| How to install, upgrade, and roll back | [Deployment manual](deployment.md) |
| How search ranks and paginates | [Search design](search.md) |
| How uploads, derivatives, and galleries work | [Media and object storage](media.md) |
| What has actually been verified | [Verification record](verification.md) |
