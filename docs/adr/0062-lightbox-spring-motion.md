# ADR-0062: Use a critically damped curve for the image lightbox

- **Status:** Accepted
- **Date:** 2026-12-01
- This ADR supersedes the entrance curve in item 3 of [ADR-0048](0048-deferred-article-image-originals.md).

When a small thumbnail expands to full screen, the previous 250ms emphasis curve completes 40% of the displacement within about 42ms, so the image and crop edges move too fast on large screens. The lightbox now uses the project's existing critically damped spring curve so the image accelerates gradually and decelerates smoothly as it approaches the target size. The image, crop edges, and backdrop mask share one progress value to prevent the edges from being exposed or overshooting their original position.

The default expansion uses 500ms, and retracting to a visible thumbnail uses 400ms. When navigating between images or when the current thumbnail is outside the viewport, use a 250ms fade-out in place. When reduced motion is enabled, switch directly. You can still close the single-image lightbox immediately while the original image loads.
