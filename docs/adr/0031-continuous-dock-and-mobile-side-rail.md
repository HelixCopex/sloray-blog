# ADR-0031: Continuous Dock, mobile side rail, and action-set morph

- **Status:** Accepted
- Item 3 retract curve is superseded by [ADR-0039](0039-dock-search-and-comment-transform.md).
- Mobile expansion strategy and exit behavior are superseded by [ADR-0032](0032-anchored-mobile-dock-and-blur-dissolve.md).
- Item 4 page-switch collapse strategy is superseded by [ADR-0033](0033-shared-settings-frontend-and-dock-preference.md).
- **Date:** 2026-11-16
- This ADR supersedes the mobile expansion layout in ADR-0021 and ADR-0022, and the motion scope in ADR-0024 item 2 that covered only the entrance of newly added actions.

Maintainers require a Dock with no column divisions, mobile expansion as a side rail, and synchronized handling of appearance, disappearance, and bar-body morph when a page switch changes the number of options. Existing contextual actions, permissions, persistent nodes, native dialogs, and navigation without JavaScript continue to apply.

1. Navigation, current-page actions, appearance, and top tools sit in one capsule, arranged continuously at equal spacing. Keep the semantic containers for navigation and action groups, and remove visual segmentation. Desktop remains a single column. When collapsed on mobile, keep Home, Search, post like/comment, and the expand entry; when expanded, move them to a single column on the right. All touch targets are at least 48px. Long lists scroll within the rail. Place the collapse entry outside the scroll area and respect safe areas.
2. Before changing the visible action set, record the current painted geometry. After the update, animate the background surface's width/height/position and the buttons' position/opacity separately. The background is independent of the final control layout and does not scale icons. After a page switch, keep the real nodes for the same action keys, fade in new buttons, and fade out removed buttons. Exit copies are for painting only. They use inert and aria-hidden, remove identifiers, actions, and navigable links, but keep SVG icon references.
3. Continue to use the existing Material 3 tokens: 350ms for expand/page-switch morph, and 200ms for collapse and exit. Consecutive actions continue from the current painted position. Clean up timelines and exit copies when an animation ends, a breakpoint changes, reduced motion is enabled, or an actual disconnect occurs. ClientRouter swaps start the morph after the real update. The removal/insertion path for older browsers still retains listeners and non-layout animation timelines.
4. Escape, outside clicks, and page switches collapse the mobile side rail. Hidden actions are not reachable by keyboard. When collapsing hides the current focus, return focus to the expand entry. With reduced motion, switch to the final layout immediately. Without JavaScript, keep the full scrollable navigation. The theme preview uses the same layout structure.

Do not introduce dependencies or change the database, permissions, or deployment boundaries. Verify in real Chromium with frozen intermediate frames, consecutive actions, long lists, narrow screens, focus, operation without JavaScript, and older-browser persistence regression.
