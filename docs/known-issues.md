# Known issues

This document records unresolved issues, current handling decisions, and conditions for later review. Recording an issue does not mean the related checks have passed. You must still disclose the actual gate results when committing and releasing.

## KI-0001: Chrono is unmaintained

- **Status**: Known; retained for now. On 2026-11-18, the project maintainers decided not to replace it for now. The maintainer later explicitly approved exempting only `RUSTSEC-2026-0543` in `deny.toml`.
- **Advisory**: The advisory type of [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) is `unmaintained` (no longer maintained). The advisory date is 2026-09-14. The advisory does not list a fixed version, and the suggested replacement libraries are Jiff or time.
- **Current usage**: The project still uses Chrono 0.4.45 and SeaORM / sea-orm-migration 2.0.4. The project continues to retain the existing time types, serialization format, and dependency configuration.
- **Impact**: Before the exemption, the actual output of the local dependency check was `advisories FAILED, bans ok, licenses ok, sources ok`. This exemption accepts the current unmaintained risk. It does not mean Chrono has resumed maintenance, nor does it exempt other advisories, licenses, sources, or banned dependency checks.
- **Post-exemption verification**: On 2026-11-18, the full workspace / all-features / locked dependency gate was actually run, and the output was `advisories ok, bans ok, licenses ok, sources ok`. See [verification record](verification.md) for details.

As of 2026-11-18, the upstream SeaORM [Jiff support PR #3018](https://github.com/SeaQL/sea-orm/pull/3018) has been merged. However, the latest stable release is still [2.0.4](https://github.com/SeaQL/sea-orm/releases/tag/2.0.4), which does not yet include that support. For the issue where `sea-orm-migration` enables SeaORM default features and indirectly brings in Chrono, see [Issue #3271](https://github.com/SeaQL/sea-orm/issues/3271). At that time, the issue was still open and had no maintainer response. Changing only the application side to `with-time` cannot remove Chrono from the full dependency tree.

**Review and removal conditions**: Reassess when upstream releases the relevant fix or the maintainers decide to start the replacement. At that time, first verify whether the full workspace dependency tree still brings in Chrono. Then verify compatibility with PostgreSQL time mapping, RFC3339 JSON, and pagination cursors. After Chrono is removed from the full dependency tree, delete this exemption. Finally, rerun `cargo deny check` and the full commit gate, and update this item's status.

## KI-0002: CodeQL `rust/hard-coded-cryptographic-value` (test fixture false positive)

- **Status**: Known false positive; the query has been precisely excluded in `.github/codeql/codeql-config.yml`.
- **Symptom**: In `#[cfg(test)] mod tests` in `crates/auth/src/lib.rs`, weak password literals received by `hash_password`, `verify_password`, and `validate_password` (such as `admin`, `password`, and `correct horse battery staple`) are reported as "hard-coded password". CodeQL's Rust extractor does not evaluate `cfg` attributes and cannot distinguish test code from production code.
- **Assessment**: These are test inputs, not production credentials. Production code consistently uses argon2id for password hashing (`hash_password`), session tokens are generated from random UUIDs, and there are no actual hard-coded keys or passwords.
- **Impact**: The exclusion applies only to this query; the other default security queries run as usual. The tradeoff is that if a key is actually hard-coded in **production code** in the future, this query will no longer flag it, so commit review must manually watch for this.
- **Review and removal conditions**: Remove this exclusion and revert to default scanning when CodeQL's Rust extractor can recognize `#[cfg(test)]`, or when upstream provides a mechanism to filter by test path.

## KI-0003: CodeQL `rust/unsafe-deserialization` (bounded and validated parsing)

- **Status**: Known acceptable risk; the query has been precisely excluded in `.github/codeql/codeql-config.yml`.
- **Symptom**: `crates/captcha/src/lib.rs::decode_signals` uses `serde_json::from_str::<Value>` to parse the comment CAPTCHA's `signals`. The query treats all axum handler parameters as untrusted sources, treats argument 0 of `serde_json::from_*` as a sink, and only recognizes barriers of type "number/boolean/fieldless enum"; neither `deny_unknown_fields` nor a length limit can eliminate it.
- **Assessment**: Before parsing, enforce a 64 KiB limit (`MAX_SUBMISSION_BYTES`) and require the SHA-256 of `signals` to match `signals_hash` in the client proof; otherwise, reject immediately. After parsing, validate that all three top-level keys `behavioral`/`environmental`/`meta` are objects. The default recursion depth limit of `serde_json` is 128, and `Value` does not involve polymorphism or `typetag`, so DoS and code execution risks are bounded by these constraints.
- **Impact**: The exclusion applies only to this query. The tradeoff is that if deserialization of untrusted data is added elsewhere in the future, this query will no longer flag it, so commit review must manually watch for this.
- **Review and removal conditions**: Remove this exclusion after changing the parsing to read manually according to a fixed structure, or after CodeQL provides a usable data-flow barrier.

## KI-0004: CodeQL `js/clear-text-storage-of-sensitive-data` (comment draft session storage)

- **Status**: Known acceptable risk; code will not be changed for now. Keep the alert open and disclose it in the release notes.
- **Symptom**: To restore the comment body the user has entered after returning from the "Verify with GitHub" (通过 GitHub 验证) redirect, `web/src/lib/guestbook.ts` writes the body to `sessionStorage`, which is reported as "clear-text storage of sensitive data".
- **Decision**: The maintainers chose to keep this draft experience; otherwise, users would lose the body they have entered after redirecting for authorization. `sessionStorage` is session-scoped, same-origin, and cleared when the tab closes. It stores only the user's own comment body and no longer stores identifying fields such as nickname, email, or personal website (see commit 1865720). Cross-site scripts cannot read same-origin `sessionStorage`; the main risk is same-origin XSS, and the draft body is content the user is about to publish publicly.
- **Review and removal conditions**: Reassess and remove this persistence if a draft recovery solution that does not require writing to storage becomes available, or if the same-origin XSS surface expands.

## KI-0005: Lighthouse performance for mobile post-family pages (render-blocking CSS and script overhead)

- **Status**: The post page, album, lightbox, and image lightbox have met the target; interactive states such as comment verification are still 1–4 points short, which is script overhead rather than a styling issue in this round.
- **Symptom**: In the site-wide Lighthouse run (13.6.0, isolated database, cold cache, default throttling), the mobile post page's performance was once 87, below the 90 threshold.
- **Assessment**: This score was not introduced by v1.1.3. On the same machine, at the same time, and with the same fixture, the v1.1.1 baseline (separate worktree, `9473746`) also scored only 85; the score of 99 recorded in `docs/verification.md` came from a different environment on 2026-11-16. The root cause is 118 KiB of render-blocking CSS: Lighthouse uses `throttlingMethod: simulate` to recalculate each request at 1.6 Mbps, and 4 style requests with `VeryHigh` priority are serially amplified to about 2.4 seconds.
- **Resolution**: Three rounds of changes, each confirmed by an A/B comparison with the same fixture.
  1. All styles are inlined (`build.inlineStylesheets`), reducing render-blocking requests from 4 to 0. The HTML itself already has a strong `ETag` (ADR-0075), so repeat visits pay only one 304 and no longer retransmit CSS. A/B comparison: after switching back to external links, the post page dropped from 93 to 85.
  2. The Mermaid engine (about 3 MB uncompressed) is no longer prefetched unconditionally; instead, each diagram prewarms it with a 1000px observation margin.
  3. `home.css` (26.5 kB) and `tag-network.css` were moved from the shared layout into the home page, reducing post page CSS from 125 kB to 101 kB.
- **Result** (same machine, same fixture, before → after): post page 84 → 90, album 85 → 89,
  image lightbox 85 → 92, comment verification 84 → 86. Comment pages are still 1–4 points short; the dominant factors are `BaseLayout` interaction scripts (script execution about 665 ms) and the fixed-version FCaptcha client, unrelated to styling.
- **Impact**: Readers do not perceive any slowdown. The remaining score gap exists only under the simulated-throttling scoring method.
- **Review and removal conditions**: Rerun the site-wide audit after splitting the `interactions` entry point on demand (currently every page loads all modules, including image loading, wallpaper, animations, and scrollbar). Remove this item once all comment pages reach 90 points.

## KI-0006: Mermaid server-side prerendering is not feasible in the current deployment form

- **Status**: Evaluated and abandoned; the conclusion is recorded to avoid repeated attempts.
- **Symptom**: To eliminate the 730 kB transfer of the Mermaid engine, server-side prerendering of SVG with caching was evaluated.
- **Assessment**: The production release package has no browser engine, and the native renderer does not bundle one. Mermaid's Dagre layout depends on real SVG text metrics. In the earlier Node-based probe, running directly in jsdom reported `getBBox is not a function`; after adding `getBBox`/`getComputedTextLength` polyfills, it could produce diagrams, but pure Node has no font metrics, so calculated `viewBox` widths reached obviously incorrect values such as 37803, and the resulting diagrams were misaligned.
- **Impact**: Mermaid still renders in the browser. The diagram source is returned with the HTML first and can be read as a code block when scripts are unavailable.
- **Review and removal conditions**: Reassess server-side prerendering if you decide to introduce a headless browser on the server (this is a deployment topology change and requires an ADR first), or if upstream provides a layout engine that does not depend on DOM text metrics.

## KI-0007: Native renderer differences from the retired Node oracle

- **Status**: Known and accepted for the v1.1.4 cutover. The differential gate records the exact scope, and every case is compared on every build.
- **Symptom**: The native renderer in `crates/content/src/rich_render/` is not a byte-for-byte copy of the former Astro/micromark pipeline. Three differences remain:
  1. MathML attribute order differs (`display` and `xmlns`, `mtable` spacing attributes, and `mstyle` attributes). Values and element order are identical.
  2. Syntax-highlighting token boundaries differ for some JavaScript, Python, and shell samples. Visible text, line structure, and the set of `--astro-code-token-*` variables match, but a few spans may receive a different token class.
  3. Malformed raw HTML loses parse5 artifacts. Node emitted an empty `<p></p>` after a stray `</p>` and `[object Object]` for an authored raw `<h1>`; the native sanitizer emits clean markup instead.
- **Assessment**: A 43-job differential corpus had no visible text differences. Forty-two jobs match after normalizing MathML attribute order or approved token boundaries; one malformed-raw-HTML fixture is the only skipped job. The sanitizer allowlist, media slots, `eager` flags, gallery indexes, source offsets, headings, reading sections, and `character_count` are never normalized.
- **Impact**: Persisted artifact bytes can differ from the old renderer even when the rendered page looks identical. A few code samples may use a slightly different token color. Authored raw HTML is sanitized more conservatively. No reader needs to run Node, and the format-1 reader contract is unchanged.
- **Review and removal conditions**: Replace the heuristic tokenizer with a TextMate/Shiki-compatible engine, or extend the corpus until token boundaries match. Remove this item after the gate reports zero token differences, or after a later release no longer retains the Node oracle.

## KI-0008: Historical guestbook messages can keep only initials

- **Status**: Known limitation of the guestbook avatar repair. New and recoverable messages show an avatar.
- **Symptom**: Before the avatar migration, guestbook rows stored only a SHA-256 email digest. An avatar provider needs the address itself (Cravatar uses an MD5 of the normalized address). A plain guest row with no site account, no unexpired verified reader session, and no matching mailbox cannot be recovered from a digest.
- **Assessment**: The migration recovers an address only when a site-account email or an unexpired GitHub reader session still exists and its hash matches the stored SHA-256. It never guesses from a nickname or IP address. Site-account messages resolve through `site_account.avatar_webp`, and GitHub-identified messages queue a provider fetch. Hash-only rows keep the existing colored initial, which is also the fallback when a provider is unreachable.
- **Impact**: Some old guestbook entries remain initials. Layout, accessibility, and focus order are unchanged because the image overlays the existing 32 px initial only when `has_avatar` is true.
- **Review and removal conditions**: Reassess only if the project gains a privacy-preserving avatar lookup that does not require storing or recovering the address. Do not add address guesses to satisfy old rows.
