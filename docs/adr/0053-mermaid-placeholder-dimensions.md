# ADR-0053: Compute placeholder dimensions from the rendered Mermaid diagram

- **Status:** Accepted
- **Date:** 2026-11-26
- Extends the diagram placeholder in [ADR-0030](0030-diagram-frames-and-online-code-font.md)

Mermaid layout depends on diagram type, labels, and fonts. The server has no browser drawing environment when it renders the post body. The reading client must reserve a matching height before the diagram approaches the viewport.

When saving the post body, reuse the SVG already measured in the preview, or render the diagram in the same isolated Mermaid sandbox and read its `viewBox`. Write the width, height, and source fingerprint to the first line of the fence in `body_md` as `placeholder=<宽>x<高>:<源码指纹>`. Save this metadata with the post body and revisions. The renderer accepts only dimensions that match the current diagram source. Save again after the source changes to refresh the metadata. If measurement fails, you can still save the post body.

The server uses the width and height to output a responsive placeholder. When no valid dimensions exist, use a 4:3 placeholder. Whether drawing succeeds or fails, keep the placeholder geometry. For extra-tall diagrams, the drag button floats in the lower-left corner of the diagram frame. The post body height stays unchanged when the button appears.
