# ADR-0032: Anchored mobile dock entry, separate sidebar, and quick blur dissolve

**Status:** Accepted

- The retract phase in item 2 and the action exit duration in item 3 are superseded by [ADR-0039](0039-dock-search-and-comment-transform.md).
- See [ADR-0033](0033-shared-settings-frontend-and-dock-preference.md) for additions on page switching and breakpoint recovery.

**Date:** 2026-11-16

- This ADR supersedes the mobile whole-bar movement strategy in ADR-0031 items 1 and 4, and the exit behavior in items 2 and 3.

The maintainer requires common entries to stay in place when the menu expands, so users do not have to look for the same action between the dock and the sidebar. The expand button must first leave the dock, arrive at the right side, and then expand the previously hidden parts. The exit effect reuses the blur visual language of images in the body, but must complete faster.

1. The mobile dock always keeps Home, Search, and Like/Comment for the current post. The expand button has a fixed layout slot. When the button leaves, the dock surface reclaims only that slot's width; the other icons do not move. The right-side menu contains only the previously collapsed navigation, page actions, appearance, and back-to-top; it does not duplicate the common entries. Desktop still shows a vertical Dock through a continuous layout of the same nodes, with no columns, dividers, or separate sidebar surface.
2. Opening happens in two phases. First, the button and the small pill move to the right side of the screen over 220ms. When that completes, the menu expands upward over 350ms. On collapse, disable and hide the extra actions, retract the sidebar, and then return the button to the dock. Each bar records its own surface geometry and transitions it; icons do not scale.
3. The action exit uses standard Material easing over 160ms, dropping opacity to zero and blurring from zero to 24px. An upward slide no longer signals disappearance. Do not clip exit copies further when a scroll container does not clip them, so the blur edges survive. Copies clipped by a scroll container still respect their original visible bounds. Keep exit copies inert and aria-hidden, retain the icon reference, and remove their actions, duplicate identifiers, and navigable links.
4. Isolate asynchronous callbacks with a cancellable phase generation. On a reverse click, page change, breakpoint change, reduced motion, or an actual disconnect, the old phase must not expand the menu again. Under reduced motion, go straight to the final state. When the menu closes, make it unfocusable immediately and move focus out of it and back to the expand button. Long sidebars scroll internally, and the collapse button stays outside the scroll area. Without JavaScript, full navigation remains available.

This decision adds no dependencies and does not change authentication, data, or deployment boundaries. Browser verification must freeze both phases (button movement and menu expansion), compare the geometry of the dock icons item by item, and check the blur dissolve, reverse operations, navigation cancellation, long sidebar, focus, and reduced motion.
