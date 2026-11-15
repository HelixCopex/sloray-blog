const alerts = {
  note: { label: '说明', icon: 'info' },
  tip: { label: '提示', icon: 'lightbulb' },
  important: { label: '重要', icon: 'priority_high' },
  warning: { label: '警告', icon: 'warning' },
  caution: { label: '当心', icon: 'report' },
};

interface Node {
  type: string;
  tagName?: string;
  value?: string;
  properties?: Record<string, unknown>;
  children?: Node[];
  position?: { start: { offset?: number } };
}

/** Decorate top-level Markdown alerts after the contents have been sanitized. */
export function githubAlerts() {
  return (tree: Node, file: { toString(): string }) => {
    // Check the actual marker line so escaped brackets and authored HTML stay literal.
    const markerLine = />[ \t]*\[!(note|tip|important|warning|caution)\][ \t]*(?=\r|\n|$)/iy;
    const source = file.toString();
    for (const quote of tree.children ?? []) {
      const offset = quote.position?.start.offset;
      if (quote.tagName !== 'blockquote' || !quote.children || offset === undefined) continue;
      markerLine.lastIndex = offset;
      const match = markerLine.exec(source);
      if (!match) continue;

      const first = quote.children.find(child => child.type === 'element');
      const marker = first?.children?.[0];
      if (first?.tagName !== 'p' || !first.children || marker?.type !== 'text' || !marker.value) continue;
      marker.value = marker.value.replace(/^\[!\w+\][ \t]*(?:\r\n?|\n)?/, '');
      if (!marker.value) {
        first.children.shift();
        // Two trailing spaces produce a hard break at the end of the marker line.
        if (first.children[0]?.tagName === 'br') first.children.shift();
      }
      if (!first.children.length) quote.children.splice(quote.children.indexOf(first), 1);

      const kind = match[1].toLowerCase() as keyof typeof alerts;
      const { label, icon } = alerts[kind];
      quote.tagName = 'div';
      quote.properties = { className: ['markdown-alert', `markdown-alert-${kind}`], role: 'note' };
      quote.children.unshift({
        type: 'element', tagName: 'p', properties: { className: ['markdown-alert-title'] },
        children: [
          {
            type: 'element', tagName: 'svg',
            properties: { className: ['icon'], viewBox: '0 0 24 24', ariaHidden: 'true', focusable: 'false' },
            children: [{ type: 'element', tagName: 'use', properties: { href: `#mi-${icon}` }, children: [] }],
          },
          { type: 'text', value: label },
        ],
      });
    }
  };
}
