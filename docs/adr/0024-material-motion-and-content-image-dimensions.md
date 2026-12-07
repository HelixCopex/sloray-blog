# ADR-0024: Material motion and content image dimensions

- **Status:** Accepted
- The scope of the Dock action-set motion in item 2 is superseded by [ADR-0031](0031-continuous-dock-and-mobile-side-rail.md).
- **Date:** 2026-10-10
- Superseded by ADR-0025: image dimension read failure handling in item 3. The remaining decisions continue to apply.
- Superseded by ADR-0026: content snapshot animation and overlapping handoff in item 1.
- This ADR supersedes the scaling and no-opacity page transition motion in item 4 of ADR-0023. The remaining decisions continue to apply.

The maintainer requires removing scaling from page transitions. The previous content slides out and fades out, and the next content slides in and fades in, using Google Material Design 3 easing curves. New Dock actions also need to appear with easing. Before images fully load, they reserve space at the original aspect ratio; after decoding, they change from blurred to sharp. Width and height should be saved with the body as post content attributes.

1. Astro ClientRouter continues to handle navigation. Animate translation and opacity only on page-content, with direction for forward/back. Exit uses 200ms emphasized-accelerate `cubic-bezier(.3,0,.8,.15)`. Enter uses 350ms emphasized-decelerate `cubic-bezier(.05,.7,.1,1)` with a 100ms delay, so the handoff briefly overlaps. Remove the old content-hiding rule and body scaling.

2. The persistent Dock continues to preserve nodes and animations by stable action key. Only newly added actions move up 12px and fade in with 250ms emphasized-decelerate when first visible. When collapsed on mobile, hidden new actions appear after expansion. Existing buttons do not re-enter. Timeline restoration for older browsers continues to apply.

3. Markdown images use `![说明](<地址>){width=400 height=200}` to save width and height, and reference-style images are also supported. This content attribute is stored in Postgres, post/page revisions, and backups together with body_md. The attribute does not add a separate client-side authoritative cache or database field. Copies from the media library carry known dimensions. When the editor saves, use precise offsets from the shared Markdown AST; the browser reads the missing dimensions and then writes them back into the body. Code blocks and escaped text are not rewritten. If reading an external image fails, keep the form and prompt the user to fix the URL or complete the dimensions. Server rendering does not request arbitrary image URLs.

4. Sanitized Markdown images, responsive covers, media thumbnails, and Dock favicon use the native focus-image control. Valid width and height generate a fixed aspect-ratio, and the image displays fully with contain. The control waits for load and decode to complete before it focuses from a 24px Gaussian blur to zero with 500ms emphasized-decelerate. At the same time, the control fades out the color block with standard `cubic-bezier(.2,0,0,1)`. Changing the source immediately restores the placeholder. Stale decode results do not update the current image. Failures also preserve geometric dimensions.

5. Existing Markdown images that lack dimensions first display fully in a stable 16:9 container. Saving after editing fills in the original aspect ratio. Direct API writers can use the same content attribute. Dimensions are validated as positive integers and bounded pixel counts before generating styles. The sanitization pipeline does not accept arbitrary style in the body.

6. The reduced motion preference turns off page transitions, Dock entrance, and image blur/gradient. When JavaScript is disabled, images still display directly at the SSR width and height. Motion is an enhancement and does not block reading. A decoded favicon in the persistent Dock stays ready on reconnection, preventing page transitions from triggering repeated focus.

This introduces no dependencies and does not modify the database schema. Older renderers display the dimension attributes as plain text. Rollback does not lose body content or revisions. If the rich-text format needs to change later, migration can use this explicit content attribute.

The curves and timing tokens reference the official Google [Material Components Motion](https://github.com/material-components/material-components-android/blob/master/docs/theming/Motion.md).
