# ADR-0048: Load original images for oversized article body images after lightbox expansion

- **Status:** Accepted
- The entrance curve for item 3 is superseded by [ADR-0062](0062-lightbox-spring-motion.md).
- **Date:** 2026-11-23
- Extends the image content attributes of [ADR-0047](0047-content-image-placeholder-colors.md).

Even when an oversized image is displayed at a smaller CSS size, taking part in the lightbox entrance can trigger decoding or rasterization of the large image. The article body and the entrance phase need a low-resolution preview that can be displayed directly. Markdown allows third-party images, so do not assume that every image has a derived version in the media library.

1. Public articles use thumbnails for article body images whose known long edge exceeds 3840px. Existing width, height, and placeholder color attributes continue to apply. When no thumbnail is found, draw a clickable gradient at the original aspect ratio using the placeholder color. Without JavaScript, the browser loads the original image.
2. The optional `thumbnail` attribute lets authors specify a public thumbnail, or lets the article editor save one as a WebP with a long edge no greater than 640px. The inline attribute value is at most 32 KiB and counts toward the existing article body size limit. The browser generates the thumbnail when it can read pixels. Server-side rendering does not need to make network requests for third-party images. The article body and revisions continue to use the existing persistence structure.
3. When enlarging, play the entrance animation on the preview using `md.sys.motion.easing.emphasized`. Only after the animation ends, request the original image specified in the article body and replace the preview once decoding completes. When reduced motion is enabled, start the request immediately after opening. Closing early ends this replacement flow. On load failure, keep the preview and display the error code.
