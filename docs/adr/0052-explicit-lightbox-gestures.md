# ADR-0052: Guests explicitly enable zoom and pan in the lightbox

- **Status:** Accepted
- **Date:** 2026-11-26
- Extends the lightbox interaction in [ADR-0048](0048-deferred-article-image-originals.md).

Zooming and panning within an image share some input with browser page zoom. When the lightbox opens, it first displays the image at a size that fits the window. Guests can use "Zoom and drag" next to the close button as the entry point. After it is enabled, capture plain wheel, pointer drag, and touchscreen pinch only in the image area. The browser continues to handle wheel events with modifier keys and browser zoom shortcuts. Keyboard, buttons, and taps provide corresponding ways to operate.

The action buttons use the existing Dock's slide-in fade-in and blur fade-out. If the lightbox is closed while the original image is loading, the lightbox immediately releases the page, and a read-only copy of the action buttons completes the fade-out. The zoom state resets when the lightbox closes or exits the action mode.
