# ADR-0045: Keep overlay scrollbars during page navigation

- **Status:** Accepted
- **Date:** 2026-11-18

Astro's ClientRouter copies the new document's root node attributes first, then swaps the page and measures the persistent Dock. Overlay scrollbar configuration must be written into the new document before the swap to keep native scrollbar spacing out of the Dock size animation. Controls and listeners mount for the new page after the swap.

Horizontally overflowing code blocks, data tables, and standalone formulas also use overlay scrollbars. The server marks scroll containers; measurement and binding occur only when content approaches the viewport, preserving deferred layout for distant sections. Horizontal and vertical scrollbars share show/hide and Fast Effects fade-out; the main content still scrolls through the native container. When JavaScript is disabled, forced colors mode is active, or the browser lacks capabilities required for overlay scrollbars, the browser continues to provide native scrollbars.
