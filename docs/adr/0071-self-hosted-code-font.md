# ADR-0071: Self-hosted code font on this site

- **Status:** Accepted; supersedes item 3 of [ADR-0030](0030-diagram-frames-and-online-code-font.md).
- **Date:** 2026-12-03

## Context

Following the maintainer's choice at the time, ADR-0030 requested JetBrains Mono through the Google Fonts CSS API after page load. This sent guests' font requests to a third party. `fonts.googleapis.com` and `fonts.gstatic.com` are often unreachable or respond unreliably in mainland China. When the font request failed, the page could only fall back to system monospace fonts. The typography of code, section numbers, and timeline dates would not match the design. Access without JavaScript also triggered the same external request. Plus Jakarta Sans is already provided through an on-site `@font-face` and a woff2 subset produced by the build, so there is no reason for the code font to continue relying on an external service.

## Decision

- Place the Latin variable subset of JetBrains Mono (weights 100–800, about 40 KB) as a build asset at `web/src/assets/jetbrains-mono-latin.woff2`. Declare `@font-face` in `web/src/styles/mono-font.css` and import it directly in `BaseLayout.astro`, as with Plus Jakarta Sans.
- Remove the Google Fonts `preconnect`, `noscript` stylesheet, and runtime loading script. The browser requests the same-origin font resource only when the page actually uses monospace fonts, and no longer sends requests to any third-party font service.
- Continue to use `font-display: swap` and limit the Latin subset with `unicode-range`. Chinese and characters outside the subset still fall back to `Sloray Han` and system monospace fonts.
- Distribute the font file under the SIL Open Font License 1.1, with the license stored with the project at `web/public/licenses/jetbrains-mono.txt`.

## Consequences

- The production build adds one immutable cache asset of about 40 KB. Pages no longer depend on Google Fonts availability. Pages in mainland China, on intranets, and in environments without external network access (including reader pages with JavaScript disabled) can display the same code font.
- Updating the font requires downloading the subset again and replacing the woff2 distributed with the repository; during upgrades, verify the upstream version and the OFL text at the same time.
- Rolling back to the old binary restores external font requests. The database and content are unaffected.

[JetBrains Mono](https://github.com/JetBrains/JetBrainsMono),
[SIL Open Font License](https://openfontlicense.org), and
[Plus Jakarta Sans's on-site implementation](../../web/src/styles/latin-font.css).
