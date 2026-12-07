# ADR-0014: Content business boundary and reproducible SSR contract

**Status:** Accepted; the caching policy under which dynamic pages are always `no-store` and do not share caches is partially superseded by [ADR-0075](0075-content-epoch-page-cache.md)
**Date:** 2026-10-09

## Constraints

The M1/M2 article business is starting to be called by the public read API, admin writing, and future workers at the same time. Putting authorization, revision transactions, and version conflicts in the HTTP handler creates duplicate rules. The stable responsibilities and cross-consumer reuse conditions in AGENTS.md 2.2 are already met.

## Decision

Add `sloray-content`, which depends only on store. web orchestrates HTTP; content maintains the content business. store retains database schema responsibilities. DTOs use utoipa to generate OpenAPI, and the frontend generates types from the contract. Generated files are committed to the repository. CI checks for drift and backward compatibility.

TypeScript is pinned to 5.9.3. Astro 7's checking tool accepts TS 5/6, while the current openapi-typescript 7.13 peer constraint accepts only TS 5. Adopt the version both tools support to avoid overriding the upstream peer constraint. Re-validate both tools before you upgrade.

Markdown uses Astro's official remark rendering package and rehype-sanitize. Astro's default SSR bundling leaves newly added rendering dependencies as external imports. A release package that carries only dist therefore cannot start. For this reason, SSR explicitly sets noExternal. Verify that articles still render after you copy the package to a temporary release directory without node_modules.

## Caching consequences

Before CDN purge is fully adapted and verified, dynamic articles use `public, no-cache`. Every request must revalidate. JSON and HTML each compute an ETag. Changes to HTML templates or assets must also change the ETag. Do not treat the strong ETag of the body JSON as the strong ETag of the full HTML. After retraction and deletion, the read API checks visibility before handling conditional requests. Do not allow an old ETag to turn a retracted article into a 304.

This defers ADR-0003's shared cache TTL, avoiding a commitment to invalidation without purge. Static assets with content hashes remain immutable.
