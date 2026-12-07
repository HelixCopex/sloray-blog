# ADR-0042: Editor adopts Material 3 spatial springs

- **Status:** Accepted
- **Date:** 2026-11-18
- This ADR supersedes the desktop capsule connector and the editor size transition easing system from ADR-0041.

The admin editor uses the Material 3 Standard scheme to reduce rebound when resizing the reading area. Full-screen immersive editing uses `md.sys.motion.spring.slow.spatial` for position, size, and corner radius. The split view, the format bar inside the editor, and the notes panel use `md.sys.motion.spring.default.spatial`. The editor sizes itself according to the actual layout, and body text reflows to the available width.

On the web, calculate the position curve from the official spring's damping and stiffness first, then pass it to the Web Animations API. When the user reverses the action before it completes, the web recalculates from the current size and projects velocity along the new target direction. Split-view text keeps the blur and focus transitions used when switching pages within the site. When the system enables reduced motion, the editor goes directly to the target layout.

The collapsed group in the desktop Dock uses the full capsule. The group's own scroll range includes top and bottom padding so the start and end corner radii are visible at the scroll boundaries.

[Material 3 Motion tokens and where they apply](https://m3.material.io/styles/motion/overview/how-it-works) ·
[Web implementation spec](https://m3.material.io/styles/motion/overview/specs) ·
[Standard spring parameters](https://android.googlesource.com/platform/frameworks/support/+/562af10d597c12bedfed92fa489ccaea56309999/compose/material3/material3/src/commonMain/kotlin/androidx/compose/material3/tokens/StandardMotionTokens.kt)
