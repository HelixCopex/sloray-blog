# ADR-0044: Table of contents positions directly between blur and focus

- **Status:** Accepted
- **Date:** 2026-11-18
- This ADR supersedes the smooth scrolling for table of contents anchors in item 1 of ADR-0040.

At the end of the 80ms blur of the article table of contents, ClientRouter commits the anchor and the history entry. The page then positions directly using the heading's native scroll margin and transfers keyboard focus. The body focuses over 140ms from the new position. With reduced motion enabled, the page positions directly.

The old implementation scrolled the page back to the start after committing the anchor, then handed off to an interruptible scroll animation. Input during that window canceled the animation, leaving the address bar and the body position inconsistent. Direct positioning also avoids frame-by-frame painting during long-distance scrolling. The table of contents can be rebuilt during the blur. A pending jump looks up its target again by section ID in the current body. Anchor links within the body, normal wheel scrolling, and back-to-top continue to use the existing scroll behavior.
