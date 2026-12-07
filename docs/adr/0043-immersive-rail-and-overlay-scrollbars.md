# ADR-0043: Immersive sidebar, media dialog, and overlay scrollbars

**Status:** Accepted
**Date:** 2026-11-18
- Supersedes ADR-0040's convention of using native scrollbar dragging in the overlay scrollbar area.

Desktop immersive editing retains the original Dock and the buttons configured by the theme. The entire fixed header sits above the editing area and uses Material 3 Standard's `default.spatial` to move to the editor's left anchor. Mobile continues to use the bottom Dock.

The media picker retains the native modal dialog, focus constraint, and Esc. Translation uses `default.spatial`; content opacity, focus, and scrim fade use `default.effects`. After the closing animation ends, remove the modal dialog and restore focus to the actual entry point.

The vertical scrollbars on site pages, in the editor, and in the media picker overlay the edge of the scroll container, so the available width for body content does not change with overflow and modal locking. The thumb stays in sync with the actual scroll position and accepts dragging, track clicks, and keyboard operation. Wheel scrolling, touch inertia, anchors, and history still use the browser's scroll container. Use the native scrollbar in forced colors mode, when JavaScript is disabled, or in browsers that do not support the required APIs.

---

[Material 3 Motion](https://m3.material.io/styles/motion/overview/how-it-works) ·
[WAI-ARIA scrollbar](https://www.w3.org/TR/wai-aria-1.2/#scrollbar)
