# ADR-0073: Embedded code does not depend on the Astro HTTP service

**Status:** Proposed, verified through a local isolation process. This ADR is a sub-item of the standalone-page migration in [ADR-0072](0072-axum-pages-and-direct-static-assets.md). The "retaining a private Node transpilation subprocess" part is superseded by [ADR-0076](0076-rust-renderer-to-remove-node.md) (removed after the migration completes).

The old reader fallback has been superseded by [ADR-0074](0074-axum-only-and-single-media-bucket.md); the sandbox and private subprocess boundary remains unchanged.

## Context

Standalone pages can display HTML, CSS, and TypeScript in isolated iframes ([ADR-0066](0066-composable-pages-and-friend-requests.md)). Existing pages and the edit preview use the same TS transpilation and sandbox document assembly. Removing the Astro HTTP service should not change iframe permissions, page publishing semantics, or the existing Markdown rendered artifact format.

## Proposed decision

- Package the existing embed rendering functions separately as `embed-worker.mjs` in the release artifact. Axum starts a private Node subprocess when needed and passes source code over a stdin/stdout protocol that limits frame size and call time. The subprocess does not inherit application credentials. It only performs transpilation and document assembly, does not execute the TypeScript that was written, and does not listen on the network. Keep at most one subprocess per API process and do not add a systemd web unit.
- Generate `srcdoc` with the same function used by the Astro preview. Generate a new nonce for each request. The browser still executes the content in an opaque-origin iframe that allows scripts only, preserving the original boundaries: CSP, no referrer, forms disabled, and same-origin not allowed. Axum escapes the entire `srcdoc` as one HTML attribute value. On transpilation failure, show a fixed message to guests and do not return diagnostic details.
- PostgreSQL does not store transpilation results and does not change the Markdown rendered artifact format or renderer fingerprint. Add no database migration. During the trial-run phase, if the release package lacks a compatible subprocess, the subprocess fails, or the request times out, fall back to Astro according to the existing page handoff protocol and do not display raw source code or a partially assembled page. When you enable native pages, look by default for a sibling entry to the shell in its release package. You can also use `SLORAY_EMBED_ENTRY` to specify a trusted entry.

## Tradeoffs and verification

Each request incurs one extra local IPC. Keeping the existing transpiler and preview behavior provides stronger verification than introducing a second language toolchain. Adjacent versions still use the original release artifact and the original Node renderer fallback. Before disabling the Astro HTTP service, use the same signed package to verify the available entry and the Node path in the deployment, and decide the final error page to use when the runtime is unavailable.

Local verification with a real public snapshot confirmed native pages, the nonce changing on each request, the same TypeScript running in the original sandbox, complete handoff when the subprocess was missing, and the `404` after an article retraction. Protocol tests cover input size, error classification, and the handshake. The edit preview entry point has not been migrated yet.

A subsequent whole-site candidate has also connected the edit preview to the same private protocol. Within one API instance, standalone pages, comment moderation, and the edit preview that use the same release entry share one on-demand subprocess instead of keeping a Node runtime resident for each route. The persistent Markdown worker still runs separately.
