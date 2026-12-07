# ADR-0026: Sequential slide motion for body content

- **Status:** Accepted
- Item 1 page transition curve and duration: Superseded by ADR-0034.
- Item 1 body translation and `main` paint range: Superseded by ADR-0035.
- **Date:** 2026-10-10
- Supersedes the snapshot motion and 100ms overlap handoff in item 1 of ADR-0024, and the body snapshot layout handling in item 1 of ADR-0025.

Maintainers saw old and new text overlap during page transitions on public pages and in the admin, and theme pages still appeared compressed in Zen. The previous implementation did not explicitly hold the animation's start and end states. The new snapshot appeared during the delay, and the old snapshot became visible again after it exited. Lazily loaded theme islands also changed height after the browser captured the new body content, so snapshot dimensions could not represent the final content. Earlier checks only inspected styles and animation curves and did not guarantee capture of a true intermediate frame. That was not enough to prove correct rendering.

1. Astro ClientRouter continues to manage requests, history, scrolling, document replacement, scripts, and persistent nodes. It uses the public lifecycle hooks so that, after the loader succeeds, the current `main` slides out and fades out over 200ms with MD3 emphasized-accelerate. Document replacement happens only after the exit completes. The new `main` slides in and fades in from a transparent state over 350ms with emphasized-decelerate. It uses the Web Animations API `both` fill mode: it stays transparent when the exit ends and stays transparent before the enter begins. Forward and back run in opposite directions and do not scale. A cancelled operation restores the currently visible content.
2. `before-swap` calls `ViewTransition.skipTransition` to skip the browser's snapshot painting, so the body content itself takes part in the animation. Each frame then paints only the current DOM, and dynamic islands, forms, previews, and images keep their real layout instead of depending on the snapshot's initial proportions. The compatibility path uses the ClientRouter swap fallback, which the same body animation controls; no separate router is written.
3. The Dock and admin tabs do not participate in the body motion and stay persistent. Read and navigation failures preserve the current content. If a subsequent navigation aborts the transition, cancel the old animation and restore the styles. With reduced motion, swap pages directly. Temporary transparency styles exist only during the animation and do not change the body content's intrinsic styles or read permissions.
4. Browser regression tests must actually pause the target animation and check time and `playState`, verifying visible content separately for the exit, the intermediate handoff, the enter, and the end. The regression suite must also cover theme and account switching, dynamic islands, and extremely long and short content. Screenshots should come from mid-transition; a final-page screenshot or the name `object-fit` cannot replace rendering verification.

No dependencies or database migrations are added. Other decisions on image focus, new Dock actions, Toast, and persistent admin tabs continue to apply.

Related public APIs:
[Astro navigation lifecycle](https://docs.astro.build/en/guides/view-transitions/#lifecycle-events),
[ViewTransition.skipTransition](https://developer.mozilla.org/en-US/docs/Web/API/ViewTransition/skipTransition).
