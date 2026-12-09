# Architecture and implementation

Rust (Axum + SeaORM) handles dynamic pages, APIs, authentication, and business logic. Astro generates the page shell and browser assets at build time.
The goal is native deployment on a single Debian VPS while retaining the ability to scale horizontally by adding Axum instances.
For hard requirements, see [AGENTS.md](../AGENTS.md). For historical decisions, see [ADR](adr/README.md).
For the end-to-end picture of ownership, request flow, and resource use, see the
[architecture overview](architecture-overview.md); this document remains the normative record of
the data model, contracts, and constraints.

## 1. Topology and authoritative data

```text
Browser ── HTTPS ── Nginx / OpenResty ── dynamic pages and API ── sloray serve × 2
                         └── public static assets ── current / previous     │
                                                              Postgres
                                                                  │
                                           sloray worker --once ── public media bucket / CDN
                                           sloray render-worker ── native Markdown renderer
```

The two Axum instances share Postgres sessions, rate limiting, and configuration, so no sticky sessions are required. Background tasks run from the same `sloray` binary. A systemd timer runs `worker --once` each time and reloads configuration. A long-running `render-worker` drives the native Markdown renderer in-process. The `sloray` binary owns Markdown rendering, format-1 artifact compilation, and the persisted render worker; Node remains only a build-time tool for front-end assets and legacy parity fixtures. For deployment boundaries, see [ADR-0074](adr/0074-axum-only-and-single-media-bucket.md).

Postgres stores posts, revisions, comments, users, sessions, upload intents, authoritative count records, and the outbox.
Browsers write processed WebP images to the public bucket. After validation, the API registers the authoritative manifest. The public bucket stores authoritative artifact bytes and requires separate backups.
Search vectors, aggregate counts, and caches are rebuildable. Object deletion and CDN purge go through the outbox.
Do not treat database commits and external writes as synchronous dual writes that cannot be rolled back.

`serve` does not store files, sessions, or queues on local disk. The only writable deployment directory is `shared/`, which holds `config.json` and the setup token. New images are processed in the uploader's browser memory. The release package includes the native page shell and browser assets and does not depend on the build machine's `node_modules` at runtime.

## 2. Responsibilities and dependencies

| crate | Responsibility | Internal dependency |
|---|---|---|
| config | Layered configuration, validation, atomic disk persistence | None |
| store | SeaORM entities, connection pool | config |
| auth | Passwords, database sessions, cookies, users, and shared rate limiting | store |
| setup | Token, deployment configuration merge validation, database probe, migration invocation, embedded systemd units | config, auth, migration |
| content | Posts, tags, revisions, comments, search, counts, and scheduled publishing | store |
| captcha | Comment challenges, scoring, and shared tickets | None |
| media | Upload permits, object validation, derivatives, comment avatars, cleanup, and CDN delivery | config, store |
| web | HTTP orchestration, DTO responses, setup HTML, logging, and service startup | All layers above |
| migration | PostgreSQL DDL | None |
| sloray root binary | CLI dispatch | All layers |

`routes → business crate → store → Postgres`. The store only describes tables. HTTP handlers parse requests, authenticate, call business functions, and construct responses. All public contracts use DTOs and do not expose entity Models. `check-crates.py` enforces crate dependency direction, version references, and the unsafe ban. Rust and Shell files must not exceed 500 lines each. The workspace manages dependencies centrally.

Rust edition 2024, MSRV **1.98.1** (the minimum version required by the pinned oxc transpiler). Building the web assets requires Node ≥ 22.23.4 and pnpm 12.9.1; the signed package does not need Node at runtime. Postgres ≥ 16. Lockfiles record the actual build versions. Rust network dependencies all use rustls. OpenSSL/native-tls is not used, and there are no git or `*` dependencies. The host Nginx TLS implementation is not subject to the Rust crate ban policy.

## 3. Data model and consistency

Historical migrations are not modified for the original 12 business tables. New expand migrations add `privacy_secrets`, `request_limits`, `search_settings`, and `media_uploads`. Another expand migration adds a separate `pages` table. The sixth expand migration adds the theme library and enabled snapshot. The seventh expand migration adds the site identity. The eighth expand migration adds a controlled dock_icon column to pages. This brings the total to 20 business tables, or 21 tables including `seaql_migrations`.
The ninth is a data retention migration that only prunes revisions after the fifth version of each post and does not change the table structure.
The tenth expand migration adds private editor notes to posts and pages, and adds a mobile Dock group to the theme library and enabled snapshot.
The eleventh expand migration adds rebuildable full-text search fields and a GIN index to pages.
The twelfth expand migration adds the browser artifact manifest and media library index. The thirteenth adds comment threads, quote relationships, and OAuth and captcha state. The fourteenth adds the site account role at comment publication time to comments. The fifteenth adds an email digest used only for Cravatar. The sixteenth adds site moderation rules and decision records at comment submission time. The seventeenth adds a personal website field to comments.
The eighteenth adds an optional link name to tags and records the original address and all past address changes. The nineteenth creates a prefix index for tag search and unifies the public post tag view and co-occurrence score calculation.
The twentieth adds provenance, original work attribution, license terms, and version to posts; see [ADR-0065](adr/0065-post-attribution-and-licenses.md). The twenty-first adds page design and page revisions. The twenty-second adds friend link requests. The twenty-third adds footer links to themes and enabled snapshots. The twenty-fourth records the single site owner and avatar settings.

The twenty-fifth adds persisted rendered artifacts and their rollback snapshots. The twenty-sixth adds guestbook messages. The twenty-seventh adds theme social links. The twenty-eighth adds the content epoch, its write triggers, and `LISTEN`/`NOTIFY`. The twenty-ninth adds guestbook avatar fields and the historical backfill. The migration set currently creates 41 tables, including `seaql_migrations`, and 11 derived read views.

| Data | Implementation |
|---|---|
| users / sessions / site_account | The site owner is bound to the only administrator account that can log in; historical accounts retain attribution. Passwords use Argon2id; sessions store only token hashes; changing the password revokes all sessions. See [ADR-0067](adr/0067-single-site-account.md) |
| posts / post_revisions | UUIDv7. Version-conditional updates. A submission with no changes keeps the version and update time. Saving and revision pruning occur in the same transaction. Each post keeps the five most recent versions (including the currently saved version). Post deletion is a soft delete |
| themes / theme_settings | Admin theme library and separate published snapshot, optimistic version, restore defaults, and outbox purge (ADR-0020) |
| site_identity | Site name/Favicon, separate content settings, optimistic version, and outbox purge (ADR-0021) |
| pages / page_revisions | Admins maintain the body, block layout, styles, and navigation. Uses optimistic version, the previous five historical snapshots, and soft deletion |
| friend_requests | Guests submit friend links through the public page; after verifying the version, an admin includes the request in the specified group and records the moderation result in the same transaction |
| tags / tag_links / post_tags | Tags retain the original identifier and display name. The link registry stores the unique ownership of each address. The tag network and search relevance are calculated from tag relationships in public posts |
| comments / comment_quotes | Each comment is moderated independently; stable threads and ordered quotes; email verification snapshots are stored per comment |
| comment_moderation_policy | Site auto-approval rules and optimistic version; only the site owner can edit |
| comment_oauth_flows / comment_readers | One-time OAuth state and short-lived reader sessions |
| comment_challenges / comment_tickets | Short-lived verification state shared by both instances; tickets and comments are consumed in the same transaction |
| post_view_daily / likes | A composite unique key is the authoritative deduplication mechanism. The corresponding aggregate counts and records update in the same transaction |
| post_stats | Derived aggregates; `rebuild-stats` can rebuild them from detail records |
| media / media_upload_manifests | Expiring upload permits, artifact tiers and SHA-256, idempotent registration |
| media_uploads | Legacy original image upload permits, used when upgrading dual-bucket deployments |
| outbox | Delivery status, attempt count, next execution time. Successfully processed records are retained for 30 days |
| search_settings / posts.search_* | Installed Chinese extension or application tokenization; changes to authoritative text invalidate old application tokenization |
| request_limits / privacy_secrets | Database fixed-window atomic rate limiting. Random-salt redaction; multiple APIs share quotas |

All times are stored as `timestamptz`. The database and servers use UTC; scheduled input in Admin and display in the UI use Beijing time. A public post must be published, not deleted, and have reached its publication time. Queries and ETag checks both revalidate visibility first. After a post is withdrawn, an old ETag cannot be used to obtain a 304.

Scheduled publishing processes at most 100 posts per batch, uses `FOR UPDATE SKIP LOCKED`, and increments the version only once. Media and outbox process at most 20 tasks at a time and likewise use row locks to avoid other workers. On failure, back off exponentially up to 900 seconds. External operations must be idempotent. If a database commit fails, the operation can be retried, but cross-storage exactly-once is not guaranteed.

## 4. Features and public contracts

Post lists, tags, revisions, comments, and search use keyset cursors. The default is 20 items and the maximum is 50; the cursor is bound to the filter scope. Site-wide search combines posts and pages, sorts by match tier and relevance score, then uses time, ID, and type to determine tie order. Search also returns accessible related tags. The cursor is bound to the query, search engine, and configuration; see [Search design](search.md). When sort keys are updated, snapshot consistency across multiple queries cannot be guaranteed. The legacy user list API returns only the site owner. The media selector shows 48 items per page and sorts by creation time and ID. The revision panel always shows the diff for each of the five most recent versions against the previous version. The earliest retained version has no earlier comparison baseline. Body reset applies only to the current editing area and provides one undo. After a successful save, the history refreshes; see ADR-0027.

The Admin provides login, post drafts/publishing/scheduled publishing, split-pane Markdown preview, revision viewing, site owner avatar and password settings, page management, comment moderation, artifact uploads, media library reuse, photo albums, cover selection, media deletion, and runtime settings. Guest navigation does not show a writing entry. Visiting `/login` directly and signing in displays the Admin, which provides management navigation for the site owner. Regular views read from Postgres. Administrators can publish to the root path and choose navigation visibility and order. System paths are reserved. Page composition, full-page preview, the widget execution environment, and friend-link moderation transactions are described in [ADR-0066](adr/0066-composable-pages-and-friend-requests.md). By default, `/about` changes from static content to an editable page during migration. Publishing, unpublishing, and changing the address do not require a rebuild. Administrators can continue to edit posts by historical authors and moderate comments on posts. A concurrent edit that submits an old version returns 409, and the frontend prompts you to keep the current content and reload.

Public posts use a flat comment list and individually accessible threads. New comments use a separate Markdown allowlist, images show only alt text, and old comments remain plain text. The boundaries of guest verification and GitHub email authentication are described in [ADR-0055](adr/0055-comment-threads-and-email-proof.md), [ADR-0056](adr/0056-native-comment-captcha.md), and [ADR-0057](adr/0057-invisible-comments-and-site-accounts.md). The post Markdown body is sanitized with `rehype-sanitize`. Internal headings start at h2, and a post page has only one h1. Posts, pages, and `/admin/preview`, which requires login/CSRF, use the same server-side rendering flow. Preview does not store the body. Views are deduplicated by UTC day, post, and redacted IP + bounded User-Agent to avoid long-lived guest cookies. This is not an exact unique visitor count: the same NAT and browser may be merged. Liking requires login. A user/post unique key makes repeated additions and removals idempotent.

`sloray openapi` and `/api/v1/openapi.json` generate the same contract, saved to `docs/api/openapi.json`. `openapi-typescript` generates `web/src/lib/schema.ts`, and the client wrapper is in `api.ts`. CI checks for generation drift, references, operationId uniqueness, and compatibility relative to the PR baseline. These checks include changes to path parameters, request/response references, and authentication requirements. The error envelope is fixed as `{"error":{"code":"...","message":"..."}}`. Parse rejections also follow it. Internal errors do not leak SQL, connection strings, or credentials to clients.

## 5. SSR, navigation, and caching

The browser uses same-origin `/api/v1/*`. Nginx forwards dynamic pages and the API to a loopback address. When a connection fails or returns 502/503/504, read-only requests can switch to another upstream; write requests that have already been sent are not replayed. Axum handles the settings page. Local development requires no additional Nginx.

ClientRouter manages partial navigation, history, and focus. Interactions bind to `astro:page-load` and use DOM flags to prevent duplicate listeners. Admin links disable prefetch, and standalone pages such as setup and login use full navigation. The post and page editors use partial navigation and a body focus animation when entering and leaving. The editor prompts you to confirm unsaved content before you follow a link, submit a search, or navigate forward or backward in history. Canceling keeps the body, preview, and current history position. Refresh and tab close continue to use the browser's unsaved-changes check. Admin settings share the session, persistent Dock/Tab, form enhancements, and Toast with other Admin pages. JSON and HTML forms share configuration save logic. Setup and rescue HTML remain separate; see [Settings integration](settings.md).

Public posts, pages, and comments read from the current public snapshot in Postgres; Axum loads the generated fragments and table of contents and resolves currently available variants for media placeholders. The Admin editor can read the latest saved source. Artifact switching and the public snapshot are described in [Persisted Markdown rendering](adr/0068-persisted-markdown.md).

Post JSON and HTML are different representations and have separately calculated ETags. The HTML ETag includes the final render result. As a result, changes to comments, author names, covers, templates, or static assets do not continue to serve old HTML. The article body page uses `public, no-cache` and `Vary: Cookie` and must revalidate.

For **anonymous requests**, public read views (home, posts, pages, tag listings and details, search) return `public, no-cache`, a strong `ETag` covering the final bytes, and `Vary: Cookie, Accept-Encoding`; an `If-None-Match` hit returns `304`. They are served directly from an in-process cache keyed by `content_epoch` (see [ADR-0075](adr/0075-content-epoch-page-cache.md)): any write that affects public HTML increments the epoch, and each instance immediately invalidates all entries through `LISTEN/NOTIFY`. Requests with session cookies do not enter the shared cache and return `private, no-store`, so administrator navigation and editing entry points are not sent to others. Admin, probes, errors, and degraded states use `no-store`. Nginx does not configure a dynamic proxy cache; if a shared cache is enabled, `no-cache` forces origin revalidation, so no purge is needed and stale pages are not served. Only real `_astro` static assets are cached long term.

Post publishing/editing/unpublishing/deletion and comment moderation write to the `cdn.purge` outbox. Dynamic pages currently still require the CDN to respect no-store/no-cache; do not set "Cache Everything" yourself. After you configure a Cloudflare zone/token, the worker purges by URL and, on failure, retains the task and backs off. Public WebP can use immutable when purging is enabled and no-cache when purging is not enabled. Media deletion immediately hides the media and removes the cover in the API, then asynchronously deletes the object and purges the CDN; failures can be retried.

Axum reads the site address from runtime configuration for canonical, RSS, sitemap, and JSON-LD. The 404 response uses a standalone error view and also dynamically reads the site address and site identity.

## 6. Security and configuration

Cookies are HttpOnly and SameSite=Lax, with Secure added when the site uses HTTPS. JSON write requests and HTML Admin forms both validate double-submit CSRF; setup relies on a one-time token. Login, comments, views, likes, password changes, and media writes are rate-limited separately. Fail closed when the database is unreachable. Axum trusts the client IP and protocol provided by the proxy only on loopback proxy connections. Nginx must overwrite client headers with the same names, preserve the actual Host, and clear client-forwarded Host/Port. The domain can be changed at runtime without rebuilding a frontend domain allowlist.

Password computation and artifact verification use blocking threads. The Admin browser accepts PNG, JPEG, and WebP input, limited to 10 MiB, 10000 px per side, and 32 million pixels. Before registration, the server verifies the bytes, dimensions, and checksum of the WebP in the public bucket. The legacy private bucket is configured only during the compatibility period. Artifact publication timing and upgrade steps are described in the [media guide](media.md).

Configuration order is defaults → JSON → environment variables. The configuration and connection pool switch only after validation and an atomic disk write succeed. JSON and token files are 0600, and shared directories are 0700. Secrets are not echoed or stored in the database. Another instance reads the configuration every 2 seconds; its own listening port is not overwritten by the shared configuration. When the database is not configured or temporarily unreachable, serve can start. Corrupt JSON is a startup error; keep a copy first, then fix the file. The token CLI can run independently of the corrupt configuration.

## 7. Deployment, rollback, and recovery

The [deployment guide](deployment.md) describes Debian initialization, Nginx TLS, version directories, and systemd. Builds use lockfiles. Before atomically switching current, validate the version and SHA-256 and refuse to overwrite an existing version. Build and activation have separate locks and reject path traversal, deletion of reserved directories, and overwriting uncommitted source. During activation, save the old units first, then stop the worker, run migrations, restart the API instances one by one, restart Web, and finally restore the timer. On failure, restore the old symlink and service units. The first run without configuration checks healthz; a configured run checks readyz.

Migrations use a transaction-level advisory lock; serve does not run migrations on every startup. Rolling back the binary does not roll back the schema. Proceed in the order expand → switch → next-version contract. Production must not use fresh or down for release rollback. A single-instance Web restart has a brief failure window. Nginx passive failover also does not guarantee zero write-request failures.

Logical backups include SHA-256. When a remote is configured, old backups are cleaned up only after a successful upload. `pg_restore --list` checks only the listing, and a recovery rehearsal compares all business tables. PITR additionally requires a physical base backup and complete, continuous WAL. An isolated rehearsal verifies retention before the recovery target and discards changes after the target. Operational boundaries and quarterly rehearsals are described in [backup.md](backup.md).

## 8. Milestones and verification

| Phase | Details | Status |
|---|---|---|
| M0 | Layering, configuration, logging, errors, probes, migrations, Astro, Nginx/systemd/CI | Implemented |
| M1 | Content read path, contracts, SSR, SEO, cache revalidation, and purge delivery | Implemented |
| M2 | Login, Admin authoring, revisions, optimistic locking, direct uploads, and derived images | Implemented |
| M3 | Comment moderation, thread quoting, guest verification, email authentication, and rate limiting | Implemented |
| M4 | Chinese FTS, triggers, GIN, SearchIndex seam, and rebuild | Implemented |
| M5 | View deduplication, idempotent likes, and aggregate rebuild | Implemented |
| M6 | Backup/PITR rehearsals, search load testing, browser a11y/SEO, and purge retry checks | Implemented and locally verified; see verification.md for the record. |

Tests are divided into Rust unit/HTTP tests, real PG integration, real Chromium interaction and axe, real Nginx path routing, and isolated release/rollback and backup recovery. CI uses PostgreSQL 18 and a matching client version, with a separate isolated PITR job. The versions, output, and external environment limits from actual local runs are described in [verification record](verification.md).

The project explicitly does not use microservices, message middleware, K8s, Redis, a separate search engine, or local file storage for the API. Verification that has not run on a real Debian VPS, production R2/Cloudflare, or remote GitHub Actions cannot be inferred from a local pass. Native extension compatibility depends on the host. Application tokenization is an available extension-free fallback.

The boundaries of theme packages, native interactive components, and server islands are described in [ADR-0020](adr/0020-data-themes-and-astro-islands.md) and the [theme guide](themes.md).

The responsive Dock, home linear sections, and refreshable component domains are described in [ADR-0021](adr/0021-responsive-dock-and-home-composition.md).
The icon-only Dock, SSR-following table of contents, and theme background parameters are described in [ADR-0022](adr/0022-icon-dock-following-toc-and-background.md).

See [ADR-0023](adr/0023-contextual-dock-and-action-dialogs.md) for the page-context Dock and dialog architecture.
SSR provides resource identity and visible actions.
The persistent Dock synchronizes new pages with stable action keys and preserves existing button nodes and animations.
Search expands a non-modal input in the Dock.
On desktop, it is a horizontal pill; on mobile, it sits above the main column.
Desktop icons align to the unscaled center of the Dock button.
In-article find shows the match count and highlights the article body.
Previous and next reuse the blur, positioning, and focus of table-of-contents jumps.
See [Search design](search.md) for site-wide search behavior.
Comments use a native dialog and share the move-up, focus, and overlay fade-in motion with the media picker; see [ADR-0046](adr/0046-shared-modal-motion.md).
Primary post actions and primary Admin editing actions are centralized in the Dock.
Async stats/likes are isolated by page generation.
Results for an old post cannot overwrite the state of a new post.
Rust continues to enforce business permissions, moderation, CSRF, and version locks.
See [ADR-0031](adr/0031-continuous-dock-and-mobile-side-rail.md) for continuous Dock arrangement and morphing when the action set grows or shrinks.
See [ADR-0032](adr/0032-anchored-mobile-dock-and-blur-dissolve.md) for the mobile fixed bottom bar, staged extra side rail, and fast blur exit.
The mobile expanded preference is restored across page transitions, refreshes, and breakpoint round trips.
See [ADR-0033](adr/0033-shared-settings-frontend-and-dock-preference.md) for the unified frontend model of the Settings page.
The background surface and buttons transition separately; the exiting copy participates only in painting.
Frequently used mobile icons remain in place, and extra options can still be collapsed directly while scrolling on the right side.

See [ADR-0024](adr/0024-material-motion-and-content-image-dimensions.md) for MD3 page transitions and image content attributes.
Image width and height are stored in body_md and retained with revisions.
Both share attributes parsed from the Markdown AST.
After sanitization, controls reserve space at the original aspect ratio.
Before saving, the browser reads missing dimensions of external images; SSR does not access arbitrary image URLs.
Image decoding changes only the paint state.
Page transition content uses in-place blur and opacity.

See [ADR-0025](adr/0025-persistent-admin-chrome-and-operation-toasts.md) for persistent Admin navigation and unified operation toasts.
Tabs are outside the article body motion.
The post progress track is transparent; pages do not render progress.
Pages share the native Toast.
Feedback after full navigation uses only one-shot browser messages.
Image saving reads media metadata first.
Failure to get the dimensions of a single remote image does not block saving, and a warning Toast reminds you to complete them.

Page transition paint uses the real article body per [ADR-0026](adr/0026-sequential-live-content-motion.md).
After loading succeeds, it fades out first; then ClientRouter replaces the article body and fades it in, using an MD3 curve and no scaling.
The timing per [ADR-0034](adr/0034-fast-standard-navigation-motion.md) keeps a 100 ms exit plus a 200 ms enter.
Per [ADR-0035](adr/0035-smooth-page-focus-motion.md), use in-place blur/focus, with no displacement on forward or back navigation.
The entrance uses an ease-in start and an 8px blur focus for a continuous handoff; the enter animation starts on the paint frame.
`main` keeps its natural layout.
`#page-content` focuses independently, and the persistent `#page-surface` hosts the blank background paint layer.
Per [ADR-0036](adr/0036-synchronized-surface-and-focus.md), the background and new content focus share a start time and a 200 ms end time.
When the bidirectional ratio of width or height exceeds 2, the background cross-fades between fixed old and new dimensions.
Other changes remain visible and morph.
Dynamic islands continue from the current paint state and use only the remaining time.
Continuous navigation preserves the current opacity of each layer and does not squash or scale text.
Durations read CSS tokens and support both seconds and milliseconds.
Canceling navigation clears pending frames and animations at the same time and restores the article body's original filters.
before-swap skips the browser snapshot, and dynamic islands are painted according to the actual layout.
Animations use both to hold the handoff endpoints.
Aborting navigation and reduced motion restore the visible styles.
An old navigation callback cannot cancel the new navigation's animation.
Per [ADR-0040](adr/0040-scroll-and-editor-controls.md), wheel stepping, article body anchors, back to top, and editor highlighting use shared Material 3 Motion Tokens.
Per [ADR-0044](adr/0044-instant-chapter-navigation.md), after you click the table of contents, the heading is positioned directly between blurring and focusing the article body.
