# ADR-0063: Synchronously render the tag relationship network on the home page and provide a paginated directory

**Status:** Accepted; the presentation of central tags and connecting lines is superseded by [ADR-0064](0064-cooccurrence-topic-groups.md).
**Date:** 2026-12-01

- Partially supersedes the provision in item 4 of [ADR-0021](0021-responsive-dock-and-home-composition.md) for the tag widget's first load.

## Context

The theme allows tag cards to be placed anywhere on the home page. The old card displayed the first 12 tags only after the browser requested the server islands. Maintainers want readers to discover adjacent topics from article co-occurrence relationships and want tags to remain easy to browse and index as the number of tags grows.

## Decision

The home page directly renders the tag relationship network for public articles and an entry point to the tag directory. The content layer limits network size; the page selects at most 3 central tags and shows at most 4 relationships for each. Nodes use ordinary archive links, and native radio buttons support keyboard and no-script toggling. When the network contains no co-occurrence relationships, the card lists public tags. The locally refreshable card and other small widgets follow the conventions in ADR-0021.

The full directory is traversed through ordinary pagination links on `/tags`. Each page has its own canonical URL, the query sorts by each tag's stable original identifier, and custom archive links do not disrupt pagination. The home page HTML therefore has an upper bound, and network request time counts toward the above-the-fold response that includes the tag component.

## Design rationale

Central nodes use the theme accent container, and neighbors use a low-emphasis surface. Line width represents relationship strength, and adjacent tags show the number of shared articles so readers can understand the relationships directly. When the container narrows, nodes wrap naturally, and each control retains at least 48px of touch height. The design references [Google's research on Material 3 Expressive](https://design.google/library/expressive-material-design-google-research).
