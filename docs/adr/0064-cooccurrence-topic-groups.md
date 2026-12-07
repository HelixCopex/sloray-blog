# ADR-0064: Browse sibling tags grouped by co-occurrence topic

- **Status:** Accepted
- **Date:** 2026-12-01
- Supersedes the presentation decision for the central tag and connecting lines in [ADR-0063](0063-server-rendered-tag-network.md).

The previous homepage enlarged one tag as the center of a relationship graph and arranged other tags around it. Co-occurrence is a symmetric relationship. This primary-secondary hierarchy and the limited entry points for switching the center made some topics hard to discover. The maintainers wanted readers to browse directly by group.

The content layer assigns tags in the network to disjoint groups based on co-occurrence in public articles. The homepage forms each topic name from the most representative pair of tags in the group. Readers can expand multiple groups at the same time, and all groups use the same tag link styling. Isolated tags can also open their archive directly, and the paginated directory covers all public tags.

The interface retains the current theme's Material color roles, uses a shared rounded container to indicate membership, and gives archive links in the same group the same font weight and color. The tradeoffs in grouping and visual hierarchy reference [Google's Material 3 Expressive design research](https://design.google/library/expressive-material-design-google-research).

Topic names, collapse controls, and archive links are included in the HTML of the initial response. Native `details` supports touch, keyboard, and browsing without JavaScript. When scripts are enabled, the interface reuses the existing expand animation. With reduced motion, the interface switches immediately. Partial refresh preserves the reader's expansion choices for existing groups.
