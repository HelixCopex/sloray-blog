# ADR-0020: Data theme packs, Material 3, and Astro native islands

**Status:** Accepted
- The preview background image assets part is superseded by [ADR-0022](0022-icon-dock-following-toc-and-background.md).
- The navigation and home composition part is superseded by [ADR-0021](0021-responsive-dock-and-home-composition.md).

**Date:** 2026-10-09

## Context and constraints

One person usually maintains the site. The maintainer must be able to adjust colors, typography, and page layout from the admin without changing source code or rebuilding. Admin functions must also recover when a theme is wrong, the database fails, or Astro is unavailable. Postgres is the only source of truth for runtime data. `serve` must not store templates, plugins, or uploaded files locally. Deployment configuration `config.json` cannot carry edit-time theme state. Body content, lists, and SEO still require server-side rendering. The maintainer chose JSON plus CSS theme packs and does not require execution of third-party code.

## Decision

1. A theme plugin is a versioned JSON data pack containing color schemes, system font families, widths, navigation position, article list shape, column count, home section order and text, and up to 64 KiB of custom CSS. `schema_version=1`. It rejects unknown fields, JavaScript, HTML templates, and arbitrary code entry points. The admin API validates uniformly, and frontend import/export uses the same contract.
2. Add two tables, `themes` and `theme_settings`. The theme library is editable. Enabling copies the full pack to become a published snapshot. Editing an enabled theme does not implicitly publish it. Library records and the singleton enabled record each use optimistic version control. Enabling also checks the library version that was previewed. Enable and delete operations use a transaction and the same lock order. An enabled theme cannot be deleted. Restoring defaults clears the snapshot and keeps the library. Publishing triggers an outbox purge.
3. Custom styles load only on the public site. Admin, login, and setup keep built-in Material 3 styles. Base styles go in a CSS cascade layer so user styles and theme variables can reliably override defaults. In CSS, escape `<` as a CSS escape so the HTML parser cannot close the style tag. Draft preview uses a sandboxed iframe without permissions, with scripts disabled and a separate CSP. Preview does not access external resources. Production CSS is maintained by a trusted admin and may reference external resources. It is not a secure execution environment for untrusted code plugins.
4. Use Material 3 semantic colors, font sizes, corner radii, 48px touch targets, focus, and responsive navigation. Material icons use local SVG symbols shared between Astro and Rust pages, with no remote icon font dependency. Include Google icon attribution and the Apache-2.0 license. Project code remains MIT.
5. Reuse static structure with Astro components; use native custom elements with independent lifecycles and Astro-bundled scripts for interactivity. The theme workbench and the optional home page table of contents use `server:defer`. Body content and article lists keep synchronous SSR. Do not introduce a new UI framework for simple forms. Astro's ClientRouter keeps page navigation. Edit pages retain full leave confirmation.

## Consequences

You can directly import, preview, enable, restore, and back up themes, with no new Rust/npm dependencies. Page sections come from a controlled component set; themes cannot create executable Astro templates. You can add new schema versions to extend capabilities, but you cannot silently interpret older themes as script plugins. You can recover broken public CSS via `/login` → `/admin/themes`.

Astro server islands use a key inside the build artifact. The same build artifact is consistent across all SSR instance deployments. Old pages still open across builds may need a refresh to read islands. When you need a consistent key across builds, you can set `ASTRO_KEY` in the build environment per Astro documentation, but do not commit the key to the repository. This change does not alter deployment topology or session storage.

Tests cover pack boundaries, authentication/CSRF, published snapshots, version conflicts, HTML/CSS isolation, import/export, island loading, 360/768/1440px layouts, and a WCAG AA audit. Database migrations and backup restore include the two new tables.

References: [Astro islands](https://docs.astro.build/en/concepts/islands/),
[server islands](https://docs.astro.build/en/guides/server-islands/),
[Material 3](https://m3.material.io/),
[Material Icons](https://github.com/google/material-design-icons).
