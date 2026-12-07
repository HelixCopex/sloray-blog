# ADR-0041: Per-Dock button configuration, desktop capsule grouping, and immersive editing transitions

- **Status:** Accepted
- **Date:** 2026-11-18
- Supersedes the fixed count, mandatory buttons, and desktop outline in item 4 of ADR-0040.
- Desktop capsule connectors and the easing system for editor size transitions: Superseded by ADR-0042.

1. Custom Dock rules for page types list the buttons shown directly. Save, Publish, Home, and standalone page links can each be selected individually. Editor pages without custom rules show Save and Publish by default. Configured rules are interpreted as a list; on mobile, fixed items can scroll horizontally when they are too wide. The expand button provides access to collapsed items and is supplied by the UI when collapsed items exist. On desktop, the same rules place collapsed items in a connected capsule below the main group.
2. The editor area on the original form transitions into and out of immersive mode using its actual position and size. An in-place placeholder preserves the document scroll position. The split layout uses container-constrained scroll areas, and narrow screens divide the vertical space equally. The format bar and notes transition using their actual heights. Motion follows the site's Material 3 Token and the system reduce-motion setting.
