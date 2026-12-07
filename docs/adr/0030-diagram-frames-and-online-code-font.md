# ADR-0030: Stable diagram placeholders and online code font

**Status:** Accepted. Item 3 is superseded by [ADR-0071](0071-self-hosted-code-font.md). Item 5's retraction curve is superseded by [ADR-0039](0039-dock-search-and-comment-transform.md).

**Date:** 2026-11-16

Mermaid knows the rendered diagram's dimensions only after the diagram approaches the viewport. Replacing the source directly with the rendered diagram shifts the following body content. Formulas and code also need to use their respective fonts specified by the maintainer. Network status for online fonts must not block first-screen reading.

1. Keep ADR-0028's same-origin engine and isolated sandbox. SSR outputs a fixed display area for diagrams; the browser adds the rendered diagram only within the area. Wide and tall diagrams scroll within the area. The area uses the theme's filled surface, 24px rounded corners, and no outer stroke. After rendering completes, reuse the image's blur and opacity transition. Under reduced motion, show immediately. Theme switching uses the same area.
2. Keep the native source details and reading without scripts. The source occupies additional body space only when the user expands the source. Show the source when a diagram cannot render.
3. By maintainer choice, code and the editor load JetBrains Mono online through the Google Fonts CSS API, using weights 400, 500, and 700. The font styles are requested after page load. `font-display: optional` prevents a late font swap from shifting text being read. Use the system monospace font when the font service is unreachable. The external service receives only the font request; article and draft text are not used as font API parameters.
4. Native MathML prefers the local Times New Roman, falling back to Times and serif fonts when it is missing. Ordinary variables use that font's italic, preventing `math-auto` from converting variables to another set of mathematical letter glyphs. Explicit special mathematical letters keep their original semantics.
5. The mobile table of contents and Dock use the existing Material 3 motion tokens to expand and collapse. Expansion takes 350ms and collapse takes 200ms. Text remains at its original size during the animation. Consecutive operations continue from the currently visible size. Clean up the animation when breakpoints change, reduced motion is set, or the component leaves.

Verification includes geometry before and after loading, light and dark themes, source fallback, intermediate animation frames, keyboard and reduced motion, and mobile Lighthouse on a production build.

[Material 3 motion](https://m3.material.io/styles/motion/easing-and-duration/tokens-specs),
[Google Fonts CSS API](https://developers.google.com/fonts/docs/css2), and
[Mermaid theme configuration](https://mermaid.js.org/config/theming.html).
