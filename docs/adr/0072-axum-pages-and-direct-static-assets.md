# ADR-0072: Axum pages and OpenResty direct static serving

**Status:** Proposed, phased validation. The existing Astro SSR path remains supported until migration is complete.

The dual-mode deployment was superseded by [ADR-0074](0074-axum-only-and-single-media-bucket.md).
The portion that retains private Node rendering and transpilation subprocesses at runtime was superseded by [ADR-0076](0076-rust-renderer-to-remove-node.md) (removed after migration completes).

## Context

SV1 previously forwarded both pages and compiled `/_astro/` assets to Astro's long-running Node service. Static assets are already in the signed release package; Node does not need to read and proxy them. Dynamic pages still require complete first-screen HTML, real status codes, and runtime site settings. Exporting a purely static site cannot preserve these semantics.

Maintainers want to stop running a separate Astro HTTP service while preserving the current UI, editing flow, and Markdown generation capability. This is not migrating page business logic into OpenResty, nor does it require rewriting the existing Markdown renderer in this phase.

## Proposed decision

1. OpenResty directly serves public build assets delivered through the signed release process. Do not set the entire release directory as the site root. Content-hashed URLs remain long-cached; missing files return a real 404. Verify that assets referenced by old pages remain available during forward rollout and rollback.
2. Axum takes over dynamic HTTP representations; business rules remain in the corresponding crate. Migrate RSS and sitemap first, verify old and new output with the same public projection, then verify one complete public page. After that, cover the remaining public pages and admin, preserving URL, session, native form, CSRF, theme, navigation, and caching semantics.
3. Postgres remains the source of truth. Rust pages reuse the existing public snapshot and rendered Markdown artifacts; do not add a persistent static HTML data source. Astro can continue to provide frontend artifacts during build, and the existing Markdown worker can still execute the Node renderer in the release package.
4. Switch by route and keep the old signed package, system services, and proxy configuration as rollback points. Do not remove `sloray-web.service` until there is a complete upgrade without the Astro HTTP service, browser regression testing, and a rollback record. Keep versioning and the signed release process unchanged; the maintainer decides the version number.

## Acceptance

- Static asset bytes match the release package, cache rules differ for present and missing assets, and source code and non-public files cannot be read from static paths.
- RSS, sitemap, canonical, real 404, redirects, publish/retract, 304, and private responses for admin pages conform to existing contracts.
- Under the same data, compare pages, keyboard operation, back/forward, theme, and editor on desktop and mobile, including applicable paths with and without JavaScript.
- In an isolated environment, remove the dependency on port 4321, then verify API probes, pages, render worker, and rollback using the old release package.

If the above validation is complete, this decision will partially supersede the provisions in ADR-0001, ADR-0003, and ADR-0013 concerning a separate Astro web service, and will not change the public snapshot and render worker boundaries in ADR-0068.

## Transitional verification entry points

At build time, Astro generates page shells and client assets. The shells move from the static directory to `web/dist/server/native-shell` and are not exposed through static routes. At startup, Rust validates the placeholder set and fills placeholders in HTML, URL, CSS, or validated rendered artifact contexts.

During isolated validation, you can set `SLORAY_NATIVE_404_TEMPLATE` (pointing to `404.html`), `SLORAY_NATIVE_TAGS_TEMPLATE_DIR`, `SLORAY_NATIVE_TAG_DETAIL_TEMPLATE_DIR`, `SLORAY_NATIVE_SEARCH_TEMPLATE_DIR`, `SLORAY_NATIVE_ARTICLE_TEMPLATE_DIR`, and `SLORAY_NATIVE_STANDALONE_TEMPLATE_DIR` per route in the API environment (all directory values point to `native-shell`). If unset, the original application routes remain. The proxy template does not yet switch these HTML routes to Axum. When a persistent rendered artifact is missing or an embedded block cannot be handed to the trusted transpilation subprocess, the native candidate returns an explicit handoff state with no caching; it does not send the Markdown source draft directly to the page or reuse an expired rendered artifact. Embedded code continues to execute in an iframe; see [ADR-0073](0073-embed-compiler-without-astro-http.md). Verify proxy handoff and rollback before the formal switch.

You can also configure `SLORAY_NATIVE_HOME_TEMPLATE_DIR` (home page and `/fragments/widgets`) and `SLORAY_NATIVE_THEME_TEMPLATE_DIR` (only the `/admin/themes/workbench` fragment, without taking over the admin outer page) to the same directory. Tags and the countdown continue to be returned with the home page HTML. Note and guestbook load requests use the existing same-origin fragment addresses. The theme workbench independently validates the admin session on every fragment read; fragments do not enter the shared cache.

The admin post list and theme outer pages run as trials through `SLORAY_NATIVE_ADMIN_POSTS_TEMPLATE_DIR` and `SLORAY_NATIVE_ADMIN_THEMES_TEMPLATE_DIR`, respectively. The post list only takes over reads and does not change create, edit, or publish routes. The theme outer page and workbench fragment each authenticate separately; do not write theme library data into the outer page. The admin shell preserves built-in color schemes, Dock groups for enabled themes, and a tab bar retained across pages.

Media admin outer pages use `SLORAY_NATIVE_ADMIN_MEDIA_TEMPLATE_DIR`. It provides only an HTML shell checked through the session; the browser still uses the original same-origin media API to read the list, request upload permission, and submit deletions. The authorization boundary for uploads and deletions has not moved to page templates.

Site settings use `SLORAY_NATIVE_ADMIN_SETTINGS_TEMPLATE_DIR` and also take over the old `/admin/settings/site` address. Native forms continue to use same-origin CSRF validation; site identity continues to be checked by version; runtime configuration is still probed first and switched atomically. Templates receive only public fields, redacted database addresses, and secret configuration status; failed submissions do not repopulate secrets. When disabled, the emergency form on the API loopback port remains.

`SLORAY_NATIVE_POST_EDITOR_TEMPLATE_DIR` takes over post creation, the edit document for existing posts, and `/admin/preview` during editing. It reads drafts and recent revisions only after confirming the session. Initial and live preview both reuse the original Markdown rendering flow through a private subprocess in the release package, preserving the source positions, image information, and Mermaid measurement requests needed for split-pane synchronization. Live preview validates the session and CSRF before reading a size-limited request body; it does not persist the body or cache responses. When disabled, the old Astro path remains, and saving and publishing continue through the original JSON API.

`SLORAY_NATIVE_PAGE_EDITOR_TEMPLATE_DIR` takes over standalone page creation and editing of existing pages. It does not read drafts before admin authentication. It uses the same block templates, navigation icons, and editing scripts as the old editor; saving and revisions still go through the original JSON API. Embedded block source code appears in the editor only as escaped form text.

`SLORAY_NATIVE_PAGE_PREVIEW_TEMPLATE_DIR` takes over `/admin/pages/preview`. It keeps the browser's multipart form, admin session, and CSRF validation. Preview reads only the current submission, reuses the block structure of the public standalone page, does not save drafts or generate persistent rendered artifacts, and always returns `private, no-store` and `X-Robots-Tag: noindex`. Friend-link applications in preview cannot be submitted, and embedded code still executes only in the original iframe sandbox.

`SLORAY_NATIVE_IMAGE_SOURCE=1` takes over `/admin/image-source`. It keeps the same-origin read boundary from [ADR-0049](0049-cross-origin-article-thumbnails.md). Each hop connects only to validated public addresses, does not use environment proxies, does not forward credentials, and preserves at most four concurrent connections per process, a 20-second total timeout, at most four redirects, and a 16 MiB streaming limit. The returned format is determined by the bitmap signature; responses are not cached.

Whole-site rehearsal uses `SLORAY_NATIVE_WEB_DIR` to point to `web/dist/server/native-shell` in the same release package. After it is set, all migrated routes load at once, and per-route environment variables with the same name no longer participate in selection. Startup fails if the shell or the private preview compiler entry point is missing. Keep per-route environment variables to support route-by-route comparison. The candidate proxy `deploy/nginx/sloray-native.conf` does not connect to Astro HTTP; all dynamic requests go to the API. Apart from `_astro`, it directly serves only the site icon, the fixed CAPTCHA script, and license text.

During cutover, the host preinstalls `deploy/nginx/sloray-transition.conf`. The signed package provides the `native-v1` configuration. Only after the host explicitly enables it may CD switch the proxy when the API and public rendered artifacts are ready, and stop the long-running Astro service. The activation record includes the old proxy mode and Web unit state; failure or interruption can roll back through the same transaction. For procedures, see [Native web release cutover and rollback](../native-web-cutover.md). Production proxy and host configuration do not change automatically with source changes.

Whole-site native mode preserves single trailing-slash compatibility with the original Astro page URLs; pages still output canonical addresses without a trailing slash. Compatibility handling occurs before Axum route matching, preserves the method, request body, and query parameters, does not replay forms, and does not change `/api`, probes, or native login routes. A candidate version that has received traffic retains its hashed assets as `previous` even if acceptance fails; a failure before cutover still restores the earlier `previous`.
