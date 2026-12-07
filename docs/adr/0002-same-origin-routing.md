# ADR-0002: Single domain + reverse proxy path routing

**Status:** Accepted

The deployment implementation is superseded by [ADR-0013](0013-nginx-reverse-proxy.md). The same-origin principle still holds.

## Context

After separating the frontend and backend, the browser must access both the Astro pages and the Rust API. There are two options:

1. Astro and the API each take a domain/port. The browser calls the API cross-origin.
2. Expose only one domain. The reverse proxy routes by path.

## Decision

Adopt option 2. Caddy dispatches by path (see `deploy/Caddyfile`):

| Path | Upstream |
|---|---|
| `/api/*` | `sloray serve` (8080/8081) |
| `/healthz`, `/readyz` | `sloray-api` (probe exposure was revised later; see the end of this document) |
| `/_astro/*` | Astro output (long cache) |
| everything else | `sloray-web` (4321) |

## Rationale

1. **No CORS.** Cross-origin requires maintaining a list of allowed origins. Cross-origin requires handling preflight requests. Cross-origin also requires correctly configuring `Access-Control-Allow-Credentials`. Same-origin means these problems do not arise at all.
2. **Session cookies become first-party cookies.** In a cross-origin setup, the API's cookies are third-party cookies. Browsers are steadily tightening third-party cookies (Safari ITP, Chrome phase-out). The login state depends on them. This is the fatal problem with option 1.
3. **Astro doesn't have to act as a session proxy.** It doesn't need to forward cookies. It doesn't need to authenticate again. Its responsibility is purer: fetch data and render.
4. **Probes do not have to be exposed to the public internet.** `/healthz` and `/readyz` are open only to `127.0.0.1`. (This item was revised later; see the end of this document.)

## Consequences

* The API side **does not** need CORS middleware configured.
* At deployment, both processes must listen on the loopback address (`127.0.0.1`). Neither process may listen on `0.0.0.0`.
* Browser-side `fetch` uses the same-origin relative path `/api/v1/...` (see `web/src/lib/api.ts`).
* Server-side SSR goes directly over the internal network (`SLORAY_API_INTERNAL_URL`), skipping the Caddy hop.

## Revision (2026-10): probes opened to the public internet

The original rationale 4 was "probes don't have to be exposed to the public internet." Later, per requirements, this was **changed to being open to the public internet**. This makes it easier for external probing systems to use them directly, without opening an SSH tunnel.

**Why this change is acceptable**: the `/readyz` response body has been redacted from the start. It returns only `status` and dependency names (`{"checks":[{"name":"postgres","ok":false}]}`), with no connection string, hostname, or SQL. This was not added later. The initial implementation already had a test guarding this invariant (`crates/api/tests/health.rs::readiness_does_not_leak_connection_details`).

**The "localhost only" restriction itself is unrelated to the core decision of ADR-0002**. What this ADR protects is "single domain, same-origin routing." The visibility of the probes is only one adjustable parameter in this routing table. So this ADR records the revision in place instead of opening a new ADR:

* The `@not_local` restriction in `deploy/Caddyfile` has been removed.
* If you need to retract the change later, delete the `handle @probes` block (requests then fall through to the Astro branch and return 404). No code on the API side needs to change.
