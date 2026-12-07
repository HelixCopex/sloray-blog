# ADR-0040: Smooth scrolling, editor immersive mode, and mobile Dock grouping

- **Status:** Accepted
- Item 4's fixed count, required buttons, and desktop outline: superseded by ADR-0041.
- Item 1's native scrollbar dragging in areas where overlay scrollbars are enabled: superseded by ADR-0043.
- Item 1's table-of-contents anchor smooth scrolling: superseded by ADR-0044.
- **Date:** 2026-11-18

1. The normal scroll wheel responds with Material 3 short2 and standard-decelerate, accumulating the destination over continuous scrolling. Smooth anchor scrolling, back-to-top, and the preview highlight frame advance with medium1 and the standard curve; cursor-driven auto-alignment uses short3. Touch, scrollbar dragging, and fine-grained scrolling stay with the browser. For anchors, ClientRouter and the browser determine history, focus, and landing position; the animation only bridges the actual scroll position. Back navigation and page changes use the router's scroll restoration. With reduced motion, jump directly to the position.
2. A separate highlight layer surrounds the current preview block and updates separately for movement, size, and scrolling so the highlight frame does not change the preview's scrollable range.
3. Immersive mode keeps the same native edit form, preserving unsaved body content, undo history, and Dock actions. Notes are saved with that content's version check; public queries do not read notes. Changing only a post note does not write a body revision.
4. Mobile Dock grouping is configured by page type. Narrow screens keep two essential editing actions and a limited number of custom entry points; on desktop, the corresponding collapsed group is marked with a border. Grouping and theme JSON are stored in separate columns so the old program can still read the original JSON after a rollback. The enablement snapshot records the version corresponding to the grouping; after the old program switches themes and then upgrades again, it can identify outdated groups by version.

Durations and easing follow [Material Components Motion](https://github.com/material-components/material-components-android/blob/master/docs/theming/Motion.md#curves-easing--duration).
