# ADR-0003: Article pages use SSR with HTTP caching, not "rebuild on publish"

**Status:** Accepted. The part that generates article bodies per request after publication has been superseded by [ADR-0068](0068-persisted-markdown.md). The cache TTL portion has been superseded by [ADR-0014](0014-content-contract-and-ssr-build.md). The SSR decision remains in effect.

## Context

Astro's default mental model is static site generation (SSG). Pages are rendered to HTML at build time. Content sites usually work this way because the output can go directly to a CDN.

But this project is positioned as a **dynamic blog**. Comments, view counters, likes, full-text search, and authoring in the admin interface all need real-time data.

## Decision

* Astro uses `output: 'server'` (`@astrojs/node` standalone), and pages are SSR by default.
* Use `export const prerender = true` to make a few purely static pages (`/about`, 404) static individually.
* The read path for article pages relies on **HTTP caching** as a fallback, not prerendering:

  ```
  Cache-Control: public, s-maxage=60, stale-while-revalidate=600
  ```

  Also pass through the `ETag` / `If-None-Match` returned by the API.

## Rationale

1. **Publishing is immediate.** SSG requires "publish an article → trigger a rebuild → wait for the build → deploy". Under single-machine deployment, this chain is itself a downtime risk, and it gets slower as the number of articles grows. SSR makes publishing take effect the moment the database commits.
2. **Dynamic parts can't be made static.** Comments and counters appear on article pages. SSG can only downgrade them to client hydration, which is slower and worse.
3. **Caching covers the vast majority of read traffic.** A blog's read pattern is extremely skewed: a few articles account for most visits. `s-maxage` + `stale-while-revalidate` allow the CDN/Caddy to handle that portion, and the Node process handles only cache misses.
4. **`prerender` preserves the ability to make pages static.** Pages that genuinely need higher performance can opt in page by page, without switching the rendering mode globally.

## Consequences

* Deployment requires a long-running Node process (the systemd unit `sloray-web.service`).
* **Cache invalidation becomes a problem you must handle**. After an article is retracted or deleted, the cached HTML must not continue to be served. The strategy is to first rely on the short `s-maxage` as a fallback, and introduce explicit purge in M1 (surrogate key or invalidation by tag). See the failure modes section of `docs/architecture.md`.
* Restarting a web instance creates a window of a few seconds. If the web tier also needs zero downtime, start two instances following the pattern in `sloray@.service.in`.
