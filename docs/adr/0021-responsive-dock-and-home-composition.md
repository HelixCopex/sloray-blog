# ADR-0021: Responsive Dock, home composition, and site identity

- **Status:** Accepted
- The tag widget's initial rendering portion is superseded by [ADR-0063](0063-server-rendered-tag-network.md).
- The public settings page's Rust form binding is superseded by [ADR-0033](0033-shared-settings-frontend-and-dock-preference.md).
- The mobile expanded layout portion is superseded by [ADR-0031](0031-continuous-dock-and-mobile-side-rail.md).
- The standalone brand home entry and reading tools portion is superseded by [ADR-0023](0023-contextual-dock-and-action-dialogs.md).
- The Dock visible text and table of contents layout portion is superseded by [ADR-0022](0022-icon-dock-following-toc-and-background.md).
- **Date:** 2026-10-10
- Partially supersedes ADR-0020's navigation positions and home block restrictions. The data theme and native islands boundaries remain valid.

## Context and constraints

The maintainer requires an expandable bottom Dock on mobile, a desktop side rail, and the glass surfaces and soft glow shown in the screenshot.
The interaction references Material 3 and BewlyCat's floating containers, hover scaling, theme switching, and standalone action entries.
The blog needs to support long reading and writing sessions, so visual effects can't rely on hidden text, continuous animation, or external icon fonts.
The home page must be composed in vertical order and allow blocks to contain independently refreshable widgets.
The existing boundaries of JSON theme packages, Postgres as the authority, Rust recovery pages, and Astro SSR must be preserved.

## Decision

1. All Astro pages use the desktop side rail and the mobile bottom Dock. Remove the standalone home button; the site name links back to the home page.
   On desktop, show all links. On mobile, the collapsed state shows the first two navigation links, appearance, top, and expand actions. The expanded state shows all links.
   Preserve visible text, 48px targets, focus, collapse on Escape/outside click, scrolling, and safe areas.
   Show all links without JavaScript. The legacy theme `navigation` field continues to be read and written, but it doesn't change the responsive navigation rules.
2. Bundle the official Material Symbols Rounded SVGs into a local sprite and keep the Apache-2.0 license.
   Implement press, ripple, and hover scale/rotate/glow with CSS. Respect `prefers-reduced-motion`; switch colors instantly to avoid intermediate-frame contrast issues.
   Don't introduce Vue, an animation framework, or the BewlyCat source. BewlyCat is only a reference for interaction design.
3. `ThemeLayout` gains an optional `home_rows`; an empty array is still interpreted as `home_blocks`. The home page's outer layer is a linear list.
   The home page has exactly one post block, at most one introduction, and at most 12 rows. Each widget area holds 1–4 controlled widgets.
   Support notes, tags, public pages, and RSS. Widget content and titles are text only. The admin provides button-based ordering and widget forms.
   Configuration follows the theme library/enabled snapshot/version lock and saves without publishing. There is no arbitrary template or code entry point.
4. The post list and body use synchronous SSR. Widgets use `HomeWidget server:defer` on first use; a partial refresh requests Astro's `/fragments/widgets`, reads the current published snapshot, and re-renders one widget. The refresh doesn't replace the main page or the post list.
   On failure, keep existing content and allow retry. Cancel requests and observers when leaving the page.
5. The seventh `expand` migration adds a `site_identity` singleton. The site name and favicon are edit-time public content and aren't saved to `config.json`. The Rust settings page submits through a separate form with admin, CSRF, and version-conditional updates.
   A change triggers a CDN purge outbox in the same database transaction, including RSS.
   The favicon accepts a same-origin `/` path or an HTTPS address; leave it empty to use the built-in SVG. Existing public media URLs can be used.
6. Reading aids include font-size preference, automatic table of contents, progress, focus reading, and code copying. Writing adds common Markdown insertions and a word count.
   Local storage only saves the reader's appearance/font-size preferences; it doesn't hold post drafts or authoritative site configuration.

## Compatibility and rollback

The new table doesn't affect old binaries; if deployment fails, you can still roll back through the existing process, but you can't roll back the database schema.
Legacy theme packages don't need import conversion, and navigation behavior is unified under the new responsive rules. `home_rows` is an optional public contract extension. Before rolling back to an old binary that doesn't recognize the field, enable a legacy theme containing only `home_blocks` or restore the default.
When an old binary rejects unknown theme fields, Astro uses the built-in theme, and the new home composition can't continue to be edited on the old binary.
The Rust login/setup/settings pages remain self-contained and aren't affected by public custom CSS.

References: [Material 3](https://m3.material.io/), [BewlyCat Dock](https://github.com/keleus/BewlyCat/blob/main/src/components/Dock/Dock.vue),
[Material Symbols](https://github.com/google/material-design-icons), [Astro server islands](https://docs.astro.build/en/guides/server-islands/).
