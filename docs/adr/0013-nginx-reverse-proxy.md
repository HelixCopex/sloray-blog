# ADR-0013: Deploy reverse proxy with Nginx

- **Status:** Accepted
* The `/admin/settings` routing portion is superseded by [ADR-0033](0033-shared-settings-frontend-and-dock-preference.md).
- **Date:** 2026-10-09
* Supplement: The same-origin path routing in ADR-0002. This ADR supersedes its Caddy deployment implementation.

## Constraints and decision

The target host uses Nginx. Installing Caddy as well would duplicate listening on 80/443. It would also require maintaining a second TLS configuration and would prevent reuse of the existing operations workflow. Therefore, keep only the Nginx configuration examples. The initialization script installs the distribution's Nginx and does not add the Caddy repository or service.

Keep same-origin routing on a single domain. Route `/api/`, probes, `/setup`, `/login`, `/logout`, and `/admin/settings` to Rust. Route content pages and admin writing pages to Astro. Nginx must overwrite the real IP and forwarded protocol headers. The application still listens only on loopback addresses.

## Consequences

The target host's TLS operations workflow handles certificate issuance, renewal, and domain configuration. Application releases do not automatically overwrite the Nginx site configuration or certificates.

Open-source Nginx uses passive failure detection, not Caddy's active `/readyz` check. Nginx can switch GET/HEAD requests to another API upstream on connection errors and 502/503/504 responses. Nginx does not enable `non_idempotent` to avoid replaying POST/PATCH requests that have already been sent. The release script restarts instances one at a time and checks readiness. This does not justify promising zero failures for all write requests.

For now, dynamic HTML is not cached at the Nginx layer to avoid body text lingering after a retraction and admin content leakage. If you introduce an external CDN cache, you must implement and verify its purge adapter at the same time. `/_astro/` files with content hashes still use immutable caching.

Reference: [Nginx upstream](https://nginx.org/en/docs/http/ngx_http_upstream_module.html), [proxy_next_upstream](https://nginx.org/en/docs/http/ngx_http_proxy_module.html#proxy_next_upstream).
