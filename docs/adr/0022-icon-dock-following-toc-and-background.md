# ADR-0022: Icon-only dock, following table of contents, and theme background

- **Status:** Accepted
- The mobile expanded layout portion is superseded by [ADR-0031](0031-continuous-dock-and-mobile-side-rail.md).
- The brand entry and minimum touch target portion is superseded by [ADR-0023](0023-contextual-dock-and-action-dialogs.md).
- **Date:** 2026-10-10
- Partially supersedes ADR-0021's dock visible text and reading table of contents layout, and ADR-0020's preview image asset restrictions.

## Context and constraints

The maintainer further specified a circular icon-only dock, high contrast, a Starlight-style following table of contents, and an ultra-wide-screen limit. The maintainer also required removing the default gradients and providing background and blur settings modeled on BewlyCat. Content and themes remain authoritative in Postgres; you must not introduce a persistent browser cache or local file storage for wallpapers. The table of contents must match the cleaned body headings. When JavaScript is unavailable, the table of contents must remain readable and navigable.

## Decision

1. The dock uses circular icon targets with no visible text, retaining aria-label, title, focus, and a 48px minimum size. The active item uses foreground/surface inversion and a local glow. Desktop uses a vertical pill; mobile uses a horizontal pill at the bottom that can expand. The site brand remains a link back to the home page; do not add a separate home button. The Rust settings page also adopts icon navigation. The dock respects reduced-motion and forced-colors preferences and uses no continuous decorative animation.
2. Posts and standalone pages share an SSR table of contents. The same Astro Markdown render produces heading text, depth, and unique anchors. On desktop, the right-hand list is sticky and scrolls internally; body text is at most 760px, and the whole article area is at most 1120px. On mobile, use a sticky details menu. Selecting a section collapses the menu automatically. Escape collapses the menu and returns focus to it. requestAnimationFrame keeps the current heading in sync, ResizeObserver handles image and font-size changes, and MutationObserver handles body heading updates. Clear all listeners on partial page navigation.
3. Default to a solid-color background, remove the full-page and intro gradients, and keep the controlled glass surfaces and local glow. ThemePackage adds an optional background: image_url, blur (0–40px), overlay (0–100%), panel_blur (0–40px). When an old package does not provide it, use a solid color, zero background blur, a 70% overlay, and 24px panel blur. Images accept only same-origin absolute paths or HTTPS addresses; you can use existing public derived images from the media library. The browser loads images; the server does not fetch, cache, or copy them. Theme library save, enable snapshot, version, and purge flows remain consistent. If the background is missing, the solid-color surface remains. Body text uses a 95% surface overlay to preserve readability; focus reading hides the background.
4. Theme preview continues to use a sandbox without permissions or scripts and a separate CSP; for image resources, allow only the configured background URL in addition. Other external CSS, fonts, and connections remain disabled. HTML and CSS strings are escaped separately, so a URL cannot be used to close the style. Leaving the configuration empty restores the solid color; no source change or database migration is needed.

## Compatibility and rollback

The background is an optional field on the existing JSON theme; it adds no tables or dependencies and does not change the deployment topology. Before rolling back to an older program that does not recognize background, restore the default first, or enable an old theme without the field. Custom CSS remains the responsibility of trusted administrators. The admin area, login, and setup do not apply the public theme or background.

References: [Starlight](https://starlight.astro.build/),
[BewlyCat background](https://github.com/keleus/BewlyCat/blob/main/src/components/AppBackground.vue),
[BewlyCat Dock](https://github.com/keleus/BewlyCat/blob/main/src/components/Dock/Dock.vue).
