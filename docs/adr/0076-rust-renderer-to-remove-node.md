# ADR-0076: Replace the Node runtime with a Rust renderer

- **Status:** Accepted (implemented)
- **Date:** 2026-12-06
- This ADR supersedes the parts of [ADR-0072](0072-axum-pages-and-direct-static-assets.md) and [ADR-0073](0073-embed-compiler-without-astro-http.md) that "retain the private Node subprocess".

## Context

After [ADR-0072](0072-axum-pages-and-direct-static-assets.md) put Axum in charge of all dynamic pages, Astro retained only build-time responsibilities. At the time of this decision, the runtime still had two Node dependencies:

| Location | Responsibility | Trigger frequency |
|---|---|---|
| `web/dist/server/render-worker.mjs` | Markdown → rendered artifact v1 (posts, pages, comments) | Every save and publish |
| `web/dist/server/embed-worker.mjs` | TypeScript transpilation and editor preview | Every standalone page preview |

At that time, `crates/web/src/native_start.rs` listed these two files as **required at startup**; if either was missing, it refused to start. `deploy/cd/package-release.sh` therefore had to download Node 26.13.1 and pnpm 12.9.1 and ship them with the package.

This creates three concrete costs:

1. **Release package size and supply-chain surface**: readers need only a statically linked binary, yet the package ships a complete JS runtime. Node and pnpm each have independent CVE streams, yet both became runtime prerequisites.
2. **Runtime failure surface**: `src/render_process.rs:25` and `crates/web/src/native_pages/embed.rs:281` each spawned a subprocess. Subprocess crashes, timeouts, and version drift were failure modes unique to this project, requiring leases, retries, and generation checks as a backstop (ADR-0068 item 2).
3. **Deployment topology**: the `systemd` unit has to reserve paths and permissions for a JS runtime.

## Decision

Move Markdown rendering and TypeScript transpilation into Rust in three phases, **keeping rendered artifact format 1 unchanged**. Node remains during the migration as a legacy renderer you can roll back to.

### Phases

1. **Comments** (do first). `web/src/lib/comment-markdown.ts` is a closed allowlist renderer: only 16 node types can produce markup, with no image pipeline, no highlighting, no math, and no Mermaid. The output surface is the smallest, and `docs/verification.md` already records a corpus. Doing it first gets the full chain of Rust renderer + rendered artifact writes + shadow comparison working end to end at the lowest risk.
2. **Pages**. Keep the design block index and the `page:{i+1}:` anchor prefix, and reuse the cache block by block.
3. **Posts**. Highest risk: Shiki `css-variables` per-token markup, KaTeX MathML, the Chinese labels and SVG icons of GFM alerts, footnote DOM, the Mermaid placeholder fingerprint, album and media slots, and editor source positions all have to align byte for byte.

### Hard constraints

- **Rendered artifact format 1 remains unchanged**. Format 1 already stores the correct stable boundary (HTML string + typed media slots + section markers + headings). The difficulty is renderer alignment, not the JSON envelope. Adding format 2 would introduce two variables at once and make comparison meaningless.
- **Shadow comparison**. The Rust renderer first produces output as a candidate renderer version, and you compare it item by item against Node output. Allow the switch only when the semantic JSON diff is zero and the HTML diff consists solely of approved allowlist items (attribute order, MathML annotation whitespace). After the switch, keep Node and the previous generation of rendered artifacts for one version for rollback.
- **The renderer fingerprint continues to be versioned**. The current fingerprint is the SHA-256 of the renderer source and config (`web/integrations/server-artifacts.mjs:55-72`); after you replace the implementation, compute it by the same rule so the mapping between rendered artifacts and renderer versions stays unchanged.

### Implementation order and acceptance

Each step must meet all gates from the previous phase before you start the next phase. When you switch one kind, that kind's shadow diff must be zero, and the remaining kinds continue to run on Node.

## Costs

- About 1,500–2,500 new lines of Rust renderer (split at a 500-line cap), about 150–300 lines of runtime wiring, and about 500–1,000 lines of golden corpus tests.
- New dependencies: Markdown parsing, syntax highlighting, math formulas, and HTML sanitization. The `cargo deny` license and advisory checks are the entry gate, not something you handle after the fact.
- Two renderers coexist during the migration, and the rendered artifact table must hold output from both renderer versions at the same time.

## Out of scope

- **No server-side Mermaid pre-rendering**. [KI-0006](../known-issues.md) already confirmed that the release package has no browser, and that Dagre layout depends on real font metrics, so a `viewBox` computed in pure Node would be clearly wrong. Mermaid continues to render in the browser.
- **No headless browser**. That is a deployment topology change and would again burden the release package with a dependency heavier than Node.

## Current status

- **2026-12-06, feasibility study.** The report is at `.dev-cache/markdown-spike/report.md` and includes a capability-by-capability comparison, risk ranking, the tradeoffs between two migration strategies, and prototype output (`sample-rust.html`, `sample-comrak.html`). Conclusion: `pulldown-cmark` 0.13.6 covers the CommonMark/GFM event stream but does **not** do bare-URL autolinking; `comrak`'s GFM output is closer to the site's current state. `katex-rs` 0.4.0's MathML is byte-identical in 6 of 7 samples. `syntect` cannot reproduce Shiki's scope boundaries, so you need to build your own mapping.
- **2026-12-07, phase 1 (comments) landed.** `crates/content/src/comment_markdown.rs` renders comments with the closed allowlist, and `crate::render::artifact` uses it for comment artifacts. No Node process participates in comment rendering.
- **2026-12-07, preview and embeds are native.** `crates/web/src/native_pages/embed/` transpiles author TypeScript in-process with oxc (transpile-only, target ES2022) and assembles the same CSP-nonce, base64 data URL iframe `srcdoc`. The diagnostic text stays `TypeScript 语法错误（第 N 行，第 M 列）：…`. Preview media is hydrated with a direct Postgres query (`uploads::published_batch`, batches of 100) instead of the old loopback media HTTP lookup.
- **2026-12-07, startup contract.** Axum no longer spawns any Node child and does not read `NODE_BIN`. Startup requires `client/_astro`, `server/native-shell/`, `render-worker.version`, `render-reader.format`, and the vendored `/licenses/typescript.txt` and `/licenses/typescript-third-party.txt`; it does not require `render-worker.mjs` or `embed-worker.mjs`. A package missing either TypeScript licence file is refused at startup.
- **2026-12-07, limits unchanged.** 512 KB for embed and comment input, 2.1 MB for editor and page previews, 20 comment sources, and 32 page blocks.
- **2026-12-07, renderer artifacts complete.** The native renderer in `crates/content/src/rich_render/` and the format-1 compiler in `crates/content/src/render/` now produce posts, pages, and comments in-process. The differential gate `python3 scripts/test-render-parity.py` passed 20 jobs, 5 preview frames (embed, comment, and page), and 2 editor goldens; 1 malformed-raw-HTML case is a documented deviation, and 9 cases differ only in approved MathML attribute order. Across a 43-job corpus there were no visible text differences. Node remains a build-time oracle and front-end build tool; a signed node-free package ships no `.mjs` worker or `chunks/`.
- **2026-12-07, rollback transition.** A node-free release does not need Node. While the retained previous release is a v1.1.x package, the resident worker still drives that release's own `render-worker.mjs` to keep its artifacts covered for rollback, exactly as the old worker drove older releases. Once both retained releases are native, no Node process participates. Rolling back to a v1.1.x package still requires Node on the host.
