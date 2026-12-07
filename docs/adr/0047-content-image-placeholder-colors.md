# ADR-0047: Content image placeholder colors saved with Markdown

- **Status:** Accepted
- **Date:** 2026-11-23
- Extends the image content attributes of [ADR-0024](0024-material-motion-and-content-image-dimensions.md).

Progressively decoded images can show large areas of bright color in regions that have not received data. This is especially noticeable in dark themes. When a reader opens a post, the placeholder layer must be able to paint before the image network request and decoding are complete.

1. Add the optional `placeholder=#206090,#102030` within the existing width and height attributes, recording the average colors of the upper and lower parts of the image. The color values are saved with Markdown in the post body, revisions, and backups, so the renderer can use them directly on the first screen and avoid an additional image request on the reader side.
2. The editor makes a best effort to sample colors when saving. Use the theme gradient when the browser cannot read cross-origin pixels, color sampling times out, or the post body lacks color values. The server does not request the image for color sampling. The renderer validates the two six-digit hexadecimal color values, then combines them with the theme surface color to generate an opaque gradient.
3. After the image fully decodes, the gradient exits in sync with the light band and image focus. With reduced motion, retain a static mask and show the image directly after decoding completes. When JavaScript is disabled, use native browser image display.
