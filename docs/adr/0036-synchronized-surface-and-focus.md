# ADR-0036: Surface and focus share a timeline; cross-fade on large-ratio changes

- **Status:** Accepted
- **Date:** 2026-11-16
- Supersedes the independent morph timeline and always-morph strategy in item 4 of ADR-0035. The remaining in-place focus and serial body handoff continue to apply.

The maintainer required the background morph and new content focus to start and end at the same time, and allowed direct fade-in/fade-out when the size change is too large. In the previous implementation, the surface started at after-swap while focus started on the next paint frame, inherently one frame apart. Loading islands also restarts the full 200ms morph, so the background may finish later than the text. When an extremely long page shrinks to a short page, the huge size change of the entire background interferes with reading.

1. after-swap only prepares the old surface paint layer, keeping the rectangle and color from before the swap and not advancing the animation. On the next paint frame, establish the focus and surface animations at the same time, explicitly assigning the same document timeline startTime, 200ms duration, and standard curve. The existing 100ms exit remains, and background entry is synchronized with new content focus.
2. Use a cross-fade when the bidirectional ratio of width or height is greater than 2. Exactly 2× can still morph. The cross-fade applies opacity only to empty background layers. The old layer keeps its old size, and the new layer keeps its new size, with no large interpolation or scaling. The body continues to focus according to the real layout, without text copies or browser screenshots.
3. When islands change size, the window scrolls, or zoom occurs, continue from the current painted state, but use only the remaining time on the original timeline. For example, if a change occurs at 180ms, use only 20ms; do not extend the original 200ms end time. When the change crosses the ratio threshold, it can switch to a cross-fade.
4. The persistent `#page-surface` hosts temporary empty paint layers. Consecutive navigation captures the rectangle, color, and opacity of each current layer, preserves the visible state of an incomplete cross-fade, and does not jump to either endpoint. On full handoff, reduced motion, and pagehide, clean up all temporary layers, animations, observers, and inline background overrides.
5. Browser regression checks both the actual startTime and end time, covering ratio boundaries, large size changes in both directions, dynamic loading that spends only the remaining time, interrupted cross-fades, reduced motion, and native/compat routes. Real per-frame sampling without pausing verifies that the background and content start on the same frame and are cleaned up on the same frame.

No new dependencies or routing mechanisms are added; continue to use the project's existing Material standard curve and short4 duration.
