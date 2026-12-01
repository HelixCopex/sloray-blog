interface Node {
  type: string;
  properties?: Record<string, unknown>;
  children?: Node[];
}

/** Each additional Markdown block has its own headings, footnotes and local links.
 * Leave the original body's public fragment URLs intact. */
export function scopePageAnchors() {
  return (tree: Node, file: { data: { astro?: { headings?: { slug: string }[]; frontmatter?: Record<string, unknown> } } }) => {
    const prefix = file.data.astro?.frontmatter?.blockAnchorPrefix;
    if (typeof prefix !== 'string') return;
    const ids = new Set<string>();
    const references: Record<string, unknown>[] = [];
    function visit(node: Node) {
      const props = node.properties;
      if (props) {
        if (typeof props.id === 'string') {
          ids.add(props.id);
          props.id = prefix + props.id;
        }
        if (props.href || props.ariaDescribedBy || props.ariaLabelledBy) references.push(props);
      }
      node.children?.forEach(visit);
    }
    visit(tree);
    for (const heading of file.data.astro?.headings ?? []) heading.slug = prefix + heading.slug;
    for (const props of references) {
      if (typeof props.href === 'string' && props.href.startsWith('#')) {
        let id = props.href.slice(1);
        try { id = decodeURIComponent(id); } catch { /* Keep literal percent signs in IDs. */ }
        if (ids.has(id)) props.href = '#' + encodeURIComponent(prefix + id);
      }
      for (const key of ['ariaDescribedBy', 'ariaLabelledBy']) {
        const tokens = props[key];
        if (tokens) props[key] = (Array.isArray(tokens) ? tokens : String(tokens).split(/\s+/)).map(id =>
          ids.has(id) ? prefix + id : ids.has('user-content-' + id) ? prefix + 'user-content-' + id : id);
      }
    }
  };
}
