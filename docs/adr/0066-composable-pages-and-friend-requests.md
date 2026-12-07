# ADR-0066: Standalone page blocks, isolated widgets, and friend-link moderation

- **Status:** Accepted
- **Date:** 2026-12-01

## Context

Standalone pages previously held only a single Markdown body. The site owner needs to mix long text, table of contents cards, and interactive widgets on the about page and the friend-links page, and needs to change the order from the admin. The existing site has already published pages with heading anchors, and old clients will also keep submitting body content. Guests can apply for friend links. An administrator decides whether to publish each one and which group to list it in.

## Decision

1. Each page stores the width, the page header, and an ordered discriminated union of blocks in `pages.design` in Postgres. The body block references the existing `body_md`, and the remaining Markdown, action buttons, friend-link groups, application form, and HTML/CSS/TS widgets each have their own DTO. When an old write request omits the design fields, it inherits the existing design. When you add a block type, extend business validation, edit fields, public rendering, the search projection, the generated contract, and the tests covering that type at the same time.
2. Public pages and the admin full-page preview reuse Astro components. Regular Markdown continues through the existing sanitization pipeline. Code widgets run in a sandboxed iframe on an isolated origin. Node only transpiles TypeScript into JavaScript text, and the browser executes it inside that block. Admin theme packages continue to use the ADR-0020 contract.
3. A page version covers the body, the composition, and the navigation settings. On update, lock the page and check the version, and keep snapshots of the previous five versions in the database. Search text extracts the body, buttons, groups, friend-link descriptions, and widget titles in public block order. Private notes and widget source code do not enter the full-text index.
4. The default friend-links page is an editable regular page that uses an unused root path. Guest applications are stored separately and linked by page ID. When an administrator chooses a group, the selection includes the page version they saw. The moderation transaction locks the application and the page, validates the target, appends the public friend link, and records the moderation result. Removing the application block stops accepting applications. Administrators can continue to process existing pending review records.
5. Page visuals reuse the site's theme colors, focus styles, and local Material Symbols Rounded. Tinted page headers, group cards, and text actions distinguish reading levels. For the design rationale, see [Google Design's Material 3 Expressive research](https://design.google/library/expressive-material-design-google-research).

## Consequences

Renaming, retracting, and republishing a page still use the same record, and moderation and revision records stay with the page. When a page has concurrent edits, the reviewer must re-check the target group. A revision loads into the current edit area, and the site owner can preview it, adjust it, and save it as a new version.
