# ADR-0029: Convert body math to MathML on the server

**Status:** Accepted
**Date:** 2026-11-15

The body text and writing preview need to display fractions, subscripts, and sum limits. Readers may disable JavaScript. Readers may also read on narrow screens using a keyboard, enlarged text, or a screen reader. Every formula should be part of the public page's initial HTML response. Preview and publishing share one set of rules.

1. Postgres's `body_md` stores the original TeX. `remark-math` recognizes math delimiters. After sanitizing the body, the Markdown pipeline extracts inline formulas, display formulas, and plain text in `math` fences. KaTeX generates native MathML on the server, including an `annotation` that stores the TeX. Browsers typeset with system math fonts, so the initial screen needs no math engine or font download.
2. Rendering disables KaTeX's `trust` option, limiting macro expansion and author-specified sizes. Expressions still being written during editing, and expressions beyond KaTeX's supported range, remain readable code. The page's HTML sanitization rules still apply to author input.
3. Inline formulas follow the text. Display formulas use theme surface and outline colors and, when too wide, scroll in a focusable region. After upgrading the math engine, regression-test inline and display typesetting, error fallback, table of contents anchors, and reading with JavaScript disabled. The publish directory includes license notices for the parser and rendering engine at `/licenses/markdown-math.txt`.

[GitHub mathematical expression syntax](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/writing-mathematical-expressions)
and [KaTeX rendering options](https://katex.org/docs/options).
