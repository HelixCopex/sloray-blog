# ADR-0009: Initially use Postgres FTS + pg_jieba for Chinese search instead of Meilisearch

**Status:** Accepted

## Context

The blog needs full-text search, and the content is primarily Chinese. Options:

1. Postgres's built-in full-text search plus a Chinese tokenization extension (pg_jieba / zhparser).
2. Introduce Meilisearch / Elasticsearch as a separate search engine.
3. MySQL-style ngram full-text indexes (the project's data layer is already Postgres, so this option does not apply).

## Decision

**Preferred option A: Postgres FTS + `pg_jieba`.** Prepare two levels of fallback explicitly:

| Option | Dependency | Activation condition |
|---|---|---|
| A. `pg_jieba` | Compile the extension (`postgresql-server-dev-N`) | It compiles on the target PG major version |
| B. `zhparser` | Additional dependency on SCWS | A fails to compile |
| C. **Application-side `jieba-rs` tokenization + built-in `simple` configuration** | Pure Rust, **zero extension dependencies** | Neither A nor B is viable |

For details, see [`docs/search.md`](../search.md).

## Rationale

1. **Transactional consistency is the biggest advantage.** The search index is updated in the same transaction and never drifts. Switching to an external engine requires outbox + worker to achieve eventual consistency, plus handling duplicate delivery and rebuilds.
2. **One fewer long-running process.** On a single VPS, each additional service adds memory, monitoring, upgrades, and failure surface. ADR-0008 already rejected Redis using the same logic.
3. **Scale is not a reason.** Articles number in the thousands, and writes happen daily. A GIN index is entirely sufficient.
4. **The existence of option C keeps the risk of option A manageable.** Even if the extension fails to compile, only tokenization moves from the database to the application layer. The index remains fully rebuildable from authoritative columns, and the architectural principles are unaffected.

## Consequences

* `posts.search_vector` (tsvector) + GIN index, maintained by a **trigger**. Using a trigger here rather than application-layer writes does not conflict with using the application layer for `updated_at`. `updated_at` is business semantics, while `search_vector` is a derived index. The database must guarantee its invariant. Otherwise, manual data fixes would make search silently inaccurate.
* Provide a full rebuild function (derived data must be rebuildable, ADR-0005).
* Use `websearch_to_tsquery` rather than `to_tsquery`. The latter throws a syntax error on user input containing `&`, effectively exposing a 500 to the search box.
* Add a **tokenization self-check** to CI and deployment scripts: `to_tsvector('jiebacfg', '分布式博客')` must output multiple lexemes. Otherwise the extension is not in effect.
* Abstract a `SearchIndex` trait as the seam for swapping engines, but **do not implement a second one now**.

## Re-evaluation triggers

1. You need spelling tolerance, synonyms, or faceted counts.
2. Chinese tokenization quality is insufficient, and custom dictionaries need frequent adjustments (option C is actually better suited to this scenario).
3. Data volume grows large enough that GIN index write amplification becomes a bottleneck (far away).

If you do need to switch, use outbox + worker delivery, and **never dual-write** (ADR-0005).

**Superseded in part by ADR-0016** (extension installation prerequisites and fallback maintenance approach)
