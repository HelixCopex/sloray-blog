# ADR-0038: Article body source-copy button replaces collapsible Mermaid source section

- **Status:** Accepted (comment box motion and Toast exit curve superseded by ADR-0039)
- **Date:** 2026-11-18
- Supersedes: The collapsible source section interaction in item 1 of ADR-0028; all other isolated rendering decisions remain in effect.

Readers need to copy the source of Mermaid diagrams, code blocks, and standalone formulas directly and avoid taking up extra space below each diagram.

Place a `code_xml` icon consistently at the top right of the content. It is muted by default; its button background appears on hover and keyboard focus. Keep the button visible on touch screens. Both successful and failed copies reuse the existing Toast.

Mermaid raw code is still sanitized by the server and output with the HTML. When scripting is enabled, hide the source. The button inside the diagram frame copies it directly and remains operable if rendering fails. When scripting is disabled, retain readable source and no longer use details.

Code block copying uses text without highlight tags. Standalone formulas read the source from KaTeX's TeX annotation. Inline formulas do not get an additional button. The public article body, standalone pages, and the dynamic writing preview share the component, which automatically binds and cleans up events when the preview is replaced.

The Toast and comment box use Material 3 emphasized-decelerate (350ms) to enter and emphasized-accelerate (200ms) to exit, reusing existing motion tokens and respecting reduced-motion. Success and normal toasts stay visible for 2500ms; warning and error toasts stay visible for 6000ms. Hover and keyboard focus still pause auto-dismiss. Reference: [Applying easing and duration](https://m3.material.io/styles/motion/easing-and-duration/applying-easing-and-duration).
