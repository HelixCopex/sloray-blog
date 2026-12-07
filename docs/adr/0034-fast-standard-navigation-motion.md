# ADR-0034: Fast standard-curve page transitions

**Status:** Accepted

**Date:** 2026-11-16

Entry curve and translation: Superseded by ADR-0035.

This ADR supersedes the page transition curve and duration in item 1 of ADR-0026. The serial body handoff and the remaining constraints continue to apply.

The maintainer asked to refine the curves per the Material specification and to make page transitions faster. Each navigation previously ran a 200ms exit and a 350ms entry serially, for 550ms total. The 48px translation and the long deceleration tail of the emphasized curve made frequent page transitions feel sluggish. This change adjusts only the navigation rhythm; it does not replace Astro ClientRouter and does not restore the screenshot transition that once caused body overlap.

1. Navigation is a frequent, tool-like operation, so use Material 3 standard-accelerate `cubic-bezier(.3,0,1,1)` for exit and standard-decelerate `cubic-bezier(0,0,0,1)` for entry. Following the official duration tokens, use short2 (100ms) and short4 (200ms) respectively, for 300ms total. Both timing and curves are read from shared CSS tokens so JavaScript and styles do not each maintain their own set of durations.
2. Shorten the translation to 24px to match the shorter duration. Forward and back continue to move in opposite directions, with no scaling. The old body is replaced only after it exits, and the new body stays transparent until it enters. Cancellation, request failure, the persistent Dock, and reduced motion keep their existing conventions.
3. The emphasized curves for image focus, dialogs, and the Dock continue to apply. Browser regression freezes intermediate frames at half the real duration and verifies both partial transparency and a single body, to avoid mistaking the end frame for an intermediate transition frame after the duration is shortened.

No new runtime dependencies or database migrations. The scope of the curves and the duration tokens follow Google's official [Material Components Motion](https://github.com/material-components/material-components-android/blob/master/docs/theming/Motion.md#curves-easing--duration).
