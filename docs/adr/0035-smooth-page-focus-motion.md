# ADR-0035: In-place blur focus and persistent body-surface morph

- **Status:** Accepted
- Item 4's independent morph timeline and always-morph policy: Superseded by ADR-0036.
- **Date:** 2026-11-16
- Supersedes the enter curve and translation in ADR-0034. The 100ms exit, 200ms enter, and serial handoff still apply.
- Supersedes the body translation and main paint range in item 1 of ADR-0026, replacing them with layered body content and a persistent surface.

The maintainer observed the body step in the previous page transition and asked for smooth blur focus, explicitly cancelling sliding so content switches in place.
The body surface must stay visible and morph directly from the old page size to the new page size; only the content takes part in defocus/focus.
`standard-decelerate` has no upper bound on its initial slope. In the first 10ms of a 200ms animation, opacity already reaches about 31%, and the first 60Hz frame is about 41%. Using this curve for both translation and fade-in would make text clearly visible too early.

1. Switch the enter animation to Material 3 standard `cubic-bezier(.2,0,0,1)`, whose initial slope is zero.
   Opacity is about 3% in the first 10ms and about 10% at the first 60Hz frame. Exit retains standard-accelerate.
2. `main` retains layout, reading landmarks, and jump focus. The inner `#page-content` transitions from the original filter to an added 8px blur and fades out on exit; on entry, it fades in while gradually restoring the original filter from the 8px blur.
   Use a single Web Animation to synchronize opacity and filter; do not create screenshot copies.
   Use a small-range blur on the whole body block instead of applying the larger 24px focus radius of image controls.
   Both forward and back only defocus/focus in place; do not set transform or move or scale the body.
3. Queue the enter animation to the paint frame after document replacement. While queued, keep the body transparent and prepare the compositing layer.
   A new navigation, reduced motion, and pagehide all clear the waiting frame, animation, and temporary styles. Restore the original filter when it ends.
4. An empty `#page-surface` carries the themed body background. Astro persists the same node, and it does not take part in opacity or filter animations.
   Read the rectangle of the currently displayed surface before replacement. After replacement and before the first-frame paint, start a 200ms standard size/position interpolation.
   Morph only the surface's actual width and height; do not scale content, and do not let the animated width and height participate in page layout. After it ends, restore natural fill with `main`.
   If dynamic islands change layout during the morph, or the window scrolls/zooms, reconnect to the target from the current painted size. Allow the morph to finish while the next navigation loads; if it has not ended at handoff, continue from the currently displayed rectangle. Reduced motion and pagehide clear the surface animation, observers, and temporary positioning.
5. Browser regression samples the whole timeline and verifies monotonic opacity and blur changes, constant position, a gentle start in the first segment, transparency at handoff, cancellation recovery, and real intermediate frames.
   The surface separately verifies the persistent node, full visibility throughout, monotonic morph of long/short and wide/narrow sizes, island load and continuous-navigation handoff, end settling, and reduced motion.
   Verify focus in both Chromium and Zen. Dynamic islands, persistent Dock/Tab, long body content, and compatible navigation remain covered.

No new dependencies, database migrations, or router. The enter animation still uses Material's utility standard curve, based on [Material Components Motion](https://github.com/material-components/material-components-android/blob/master/docs/theming/Motion.md#curves-easing--duration).
