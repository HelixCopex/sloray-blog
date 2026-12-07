# Architecture decision records (ADRs)

Each record explains why the project made a decision under the constraints that applied at the time. If the decision changes, write a new ADR and mark the old one `Superseded by ADR-XXXX`. Do not rewrite the historical decision.

| Number | Decision | Status |
|---|---|---|
| [0001](0001-two-deployables.md) | Keep two deployable units without splitting into microservices | Accepted |
| [0002](0002-same-origin-routing.md) | Route requests by path on one domain instead of using cross-origin CORS | Accepted |
| [0003](0003-ssr-with-http-caching.md) | Use SSR and HTTP caching for articles instead of rebuilding on publication | Accepted |
| [0004](0004-clientrouter-over-pjax.md) | Use Astro ClientRouter for partial navigation instead of custom pjax | Accepted |
| [0005](0005-postgres-single-source-of-truth.md) | Use Postgres as the sole source of truth and make derived data rebuildable | Accepted |
| [0006](0006-raw-pg-ddl-migrations.md) | Use native Postgres DDL and run migrations separately from API startup | Accepted |
| [0007](0007-database-sessions.md) | Store sessions in the database instead of using JWTs | Accepted |
| [0008](0008-no-redis-yet.md) | Defer Redis and define when to reconsider | Accepted |
| [0009](0009-postgres-fts-over-meilisearch.md) | Use Postgres FTS and pg_jieba for Chinese search instead of Meilisearch | Accepted |
| [0010](0010-object-storage-presigned-upload.md) | Store media in object storage with presigned browser uploads | Accepted |
| [0011](0011-build-on-vps.md) | Build on the VPS and use CI only as a quality gate | Accepted |
| [0012](0012-setup-wizard-and-single-binary.md) | Provide a web setup wizard, one binary, and a built-in systemd unit | Accepted |
| [0013](0013-nginx-reverse-proxy.md) | Use Nginx for same-origin routing and passive failover | Accepted |
| [0014](0014-content-contract-and-ssr-build.md) | Define content-layer boundaries, API contracts, SSR dependency bundling, and cache revalidation | Accepted |
| [0015](0015-background-work-and-shared-limits.md) | Share rate limits through the database and run background jobs from the same binary | Comment display superseded by ADR-0055 |
| [0016](0016-search-extension-fallback.md) | Detect Chinese search extensions and fall back to application tokenization | Accepted |
| [0017](0017-media-pipeline.md) | Separate the media pipeline and make object operations recoverable | Accepted |
| [0018](0018-private-and-public-media-buckets.md) | Use separate buckets for originals and public derived images | Accepted |
| [0019](0019-linear-history-and-dev-releases.md) | Keep linear history on all branches, develop on `dev`, and fast-forward `main` after release approval | Accepted |
| [0020](0020-data-themes-and-astro-islands.md) | Use JSON and CSS theme packages, Material 3, and native Astro islands | Accepted |
| [0021](0021-responsive-dock-and-home-composition.md) | Use a responsive Dock, composable home page islands, and database-backed site identity | Accepted |
| [0022](0022-icon-dock-following-toc-and-background.md) | Use an icon-only Dock, responsive scroll-following table of contents, and configurable backgrounds | Accepted |
| [0023](0023-contextual-dock-and-action-dialogs.md) | Make the Dock contextual and persistent, and use dialogs for actions | Comment quotation interaction superseded by ADR-0055 |
| [0024](0024-material-motion-and-content-image-dimensions.md) | Use Material 3 slide and fade transitions, new Dock action motion, and sized article images that come into focus | Accepted |
| [0025](0025-persistent-admin-chrome-and-operation-toasts.md) | Persist admin tabs, keep snapshot proportions, let saves proceed when image measurement fails, and share toasts | Accepted |
| [0026](0026-sequential-live-content-motion.md) | Animate content exit and entry in sequence, skip snapshots, and verify intermediate frames | Accepted |
| [0027](0027-five-revision-retention-and-editor-restore.md) | Keep five revisions, show adjacent diffs, and restore body text in the editor | Accepted |
| [0028](0028-browser-mermaid-diagrams.md) | Render Mermaid on demand in browser sandboxes with a source fallback | Accepted |
| [0029](0029-server-rendered-mathml.md) | Render formulas as MathML on the server and support narrow screens | Accepted |
| [0030](0030-diagram-frames-and-online-code-font.md) | Reserve space for diagrams, animate expansion, and load an online code font | Item 3 superseded by ADR-0071 |
| [0031](0031-continuous-dock-and-mobile-side-rail.md) | Use a continuous Dock, a mobile side rail, and morphing when actions change | Accepted |
| [0032](0032-anchored-mobile-dock-and-blur-dissolve.md) | Anchor mobile bottom actions, use a separate side rail, and blur and fade items out quickly | Accepted |
| [0033](0033-shared-settings-frontend-and-dock-preference.md) | Share frontend settings bindings and remember the mobile rail's expanded state | Accepted |
| [0034](0034-fast-standard-navigation-motion.md) | Use standard easing, a 300 ms sequential handoff, and 24 px of movement for navigation | Accepted |
| [0035](0035-smooth-page-focus-motion.md) | Focus content in place with an 8 px blur and a gradual start, and resize a persistent surface | Accepted |
| [0036](0036-synchronized-surface-and-focus.md) | Synchronize surface and focus motion, retarget within the remaining time, and cross-fade large size changes | Accepted |
| [0037](0037-unchanged-post-saves.md) | Keep the current version when saving an unchanged post | Accepted |
| [0038](0038-article-source-copy.md) | Replace the Mermaid source disclosure with content source-copy buttons | Accepted |
| [0039](0039-dock-search-and-comment-transform.md) | Provide lightweight Dock search, a morphing comment dialog, and standard easing on close | Comment motion superseded by ADR-0046 |
| [0040](0040-scroll-and-editor-controls.md) | Use smooth scrolling, immersive editing, and mobile Dock groups | Accepted |
| [0041](0041-configurable-dock-and-immersive-motion.md) | Make every Dock button configurable and add desktop capsule groups and immersive editor transitions | Accepted |
| [0042](0042-editor-spatial-spring.md) | Use Material 3 spatial springs in the editor | Accepted |
| [0043](0043-immersive-rail-and-overlay-scrollbars.md) | Use an immersive editor rail, an animated media dialog, and overlay scrollbars | Accepted |
| [0044](0044-instant-chapter-navigation.md) | Jump directly to a heading between blur-out and focus-in | Accepted |
| [0045](0045-overlay-scrollbars-through-navigation.md) | Preserve overlay scrollbars during navigation | Accepted |
| [0046](0046-shared-modal-motion.md) | Share modal motion between the comment dialog and media picker | Accepted |
| [0047](0047-content-image-placeholder-colors.md) | Save article image placeholder colors with Markdown | Accepted |
| [0048](0048-deferred-article-image-originals.md) | Load oversized article image originals after the lightbox opens | Accepted. See ADR-0062 for opening motion. |
| [0049](0049-cross-origin-article-thumbnails.md) | Read cross-origin originals to generate thumbnails when saving article content | Accepted |
| [0050](0050-explicit-article-thumbnails.md) | Generate article image thumbnails on demand in the editor | Accepted |
| [0051](0051-inline-article-thumbnails.md) | Offer an individual thumbnail action after each eligible image's Markdown | Accepted |
| [0052](0052-explicit-lightbox-gestures.md) | Let visitors explicitly enable zoom and pan in the lightbox | Accepted |
| [0053](0053-mermaid-placeholder-dimensions.md) | Calculate placeholder dimensions from rendered Mermaid diagrams | Accepted |
| [0054](0054-browser-rendered-media-and-galleries.md) | Upload finished photographs directly and compose galleries in Markdown | Accepted |
| [0055](0055-comment-threads-and-email-proof.md) | Use quotation threads, restricted Markdown, and email ownership badges for comments | Accepted |
| [0056](0056-native-comment-captcha.md) | Validate FCaptcha comment checkbox challenges in Axum | Accepted |
| [0057](0057-invisible-comments-and-site-accounts.md) | Verify guests without a visible challenge and publish comments from site accounts directly | Accepted |
| [0058](0058-domestic-comment-avatars.md) | Use avatar fallbacks reachable in mainland China and place verification badges by nicknames | Accepted |
| [0059](0059-comment-moderation-policy.md) | Configure automatic comment approval and keep a record of the initial decision | Accepted |
| [0060](0060-guest-comment-step-up.md) | Require step-up verification for guest comments when needed | Accepted |
| [0061](0061-comment-personal-websites.md) | Link comments' avatars to personal websites and count these links in moderation | Accepted |
| [0062](0062-lightbox-spring-motion.md) | Use critically damped motion in the image lightbox | Accepted |
| [0063](0063-server-rendered-tag-network.md) | Render the tag network in the home page response and provide a paginated directory | Accepted |
| [0064](0064-cooccurrence-topic-groups.md) | Group co-occurring tags as peers by topic | Accepted |
| [0065](0065-post-attribution-and-licenses.md) | Store source, attribution, and Creative Commons license version per post | Accepted |
| [0066](0066-composable-pages-and-friend-requests.md) | Compose standalone pages from blocks, isolate widgets, and moderate friend-link requests | Accepted |
| [0067](0067-single-site-account.md) | Allow one site-owner account to sign in and retain historical attribution | Accepted |
| [0068](0068-persisted-markdown.md) | Render Markdown on save and read artifacts for the published version | Accepted |
| [0069](0069-ci-built-releases-for-sv1.md) | Deploy to SV1 automatically after CI passes on `main` | Supersedes ADR-0011's production build location |
| [0070](0070-ci-scoped-checks-and-main-release-gate.md) | Scope CI to changes and make full CI on `main` the release gate | Partially amends ADR-0019 and ADR-0069 |
| [0071](0071-self-hosted-code-font.md) | Self-host the code font and remove the runtime dependency on Google Fonts | Accepted. Supersedes item 3 of ADR-0030. |
| [0072](0072-axum-pages-and-direct-static-assets.md) | Serve dynamic pages from Axum and static assets directly from OpenResty | Dual-mode deployment superseded by ADR-0074 |
| [0073](0073-embed-compiler-without-astro-http.md) | Transpile embedded TypeScript in a private subprocess | Legacy read fallback superseded by ADR-0074; Node subprocess superseded by ADR-0076 |
| [0074](0074-axum-only-and-single-media-bucket.md) | Deploy only Axum Web and retire the private originals bucket | Accepted |
| [0075](0075-content-epoch-page-cache.md) | Cache public pages by content epoch and use conditional requests for repeat visits | Partially supersedes the dynamic-page caching policies in ADR-0014 and ADR-0003 |
| [0076](0076-rust-renderer-to-remove-node.md) | Replace the Node runtime with a Rust renderer | Accepted (implemented); supersedes the private Node subprocess provisions in ADR-0072 and ADR-0073 |

For implementation details, see the [deployment manual](../deployment.md), [search design](../search.md), and [media design](../media.md).
