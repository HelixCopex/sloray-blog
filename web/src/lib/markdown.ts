import { mermaidPlaceholders, type MermaidMeasurement } from './markdown-mermaid';

interface Node {
  type: string;
  value?: string;
  tagName?: string;
  children?: Node[];
  properties?: Record<string, unknown>;
  position?: { start: { offset?: number }; end: { offset?: number } };
}

export function countPreviewCharacters() {
  return (tree: Node, file: { data: { astro?: { frontmatter?: Record<string, unknown> } } }) => {
    const frontmatter = file.data.astro?.frontmatter;
    if (!frontmatter?.editorPreview) return;
    let count = 0;
    function visit(node: Node) {
      const props = node.properties;
      if (props && (props.dataFootnoteRef !== undefined || props.dataFootnoteBackref !== undefined
        || props.id === 'user-content-footnote-label' || props.hidden === true
        || Array.isArray(props.className) && props.className.includes('markdown-alert-title'))) return;
      if (node.type === 'text') count += Array.from((node.value ?? '').replace(/\s/g, '')).length;
      node.children?.forEach(visit);
    }
    visit(tree);
    frontmatter.characterCount = count;
  };
}

/** The editor needs offsets from the sanitized tree, never from authored attributes. */
export function markPreviewBlocks() {
  return (tree: Node, file: { data: { astro?: { frontmatter?: Record<string, unknown> } } }) => {
    if (!file.data.astro?.frontmatter?.editorPreview) return;
    for (const node of tree.children ?? []) {
      const start = node.position?.start.offset, end = node.position?.end.offset;
      if (node.type !== 'element' || start === undefined || end === undefined || start >= end) continue;
      Object.assign(node.properties ??= {}, { dataSourceStart: start, dataSourceEnd: end });
    }
  };
}

// Author comments have already been removed by the sanitizer. Only top-level
// headings can introduce a boundary, never a heading inside a quote or list.
export const readingBreak = 'sloray-reading-section';
export function markReadingSections() {
  return (tree: Node) => {
    const children: Node[] = [];
    let blocks = 0;
    for (const node of tree.children ?? []) {
      if (blocks >= 4 && /^h[2-6]$/.test(node.tagName ?? '')) {
        children.push({ type: 'comment', value: readingBreak });
        blocks = 0;
      }
      children.push(node);
      if (node.type === 'element') blocks++;
    }
    tree.children = children;
  };
}

function inlineText(node: Node): string {
  if (node.type === 'text') return node.value ?? '';
  if (node.tagName === 'img') return String(node.properties?.alt ?? '');
  if (node.tagName === 'br') return ' ';
  return node.children?.map(inlineText).join('') ?? '';
}

function labelTask(item: Node) {
  const first = item.children?.find(child => child.type === 'element');
  const line = first?.tagName === 'p' ? first : item;
  const [input, ...siblings] = line.children ?? [];
  if (input?.tagName !== 'input' || !input.properties) return;
  const end = siblings.findIndex(child => ['ul', 'ol', 'blockquote', 'pre', 'p', 'table'].includes(child.tagName ?? ''));
  const text = (end < 0 ? siblings : siblings.slice(0, end)).map(inlineText).join('').trim();
  input.properties.ariaLabel = text.slice(0, 160) || '任务状态';
}

function wrapDisclosures(parent: Node) {
  for (const node of parent.children ?? []) {
    wrapDisclosures(node);
    if (node.tagName !== 'details') continue;
    const summary = node.children?.find(child => child.tagName === 'summary');
    if (!summary) continue;
    node.children = [summary, {
      type: 'element', tagName: 'markdown-disclosure',
      children: node.children!.filter(child => child !== summary),
    }];
  }
}

/** Decorate the sanitized HAST so reading and preview work without client JavaScript. */
export function articleComponents() {
  return (tree: Node, file: { data: { astro?: { frontmatter?: Record<string, unknown> } } }) => {
    const ids = new Set<string>();
    const fragmentLinks: Node[] = [];
    const frontmatter = file.data.astro?.frontmatter;
    const missing: MermaidMeasurement[] | undefined = frontmatter?.measureDiagrams ? [] : undefined;
    const placeholder = mermaidPlaceholders(String(file), missing);
    if (missing) frontmatter!.diagramMeasurements = missing;

    function visit(parent: Node) {
      parent.children?.forEach((node, index) => {
        if (node.type !== 'element') return;
        const props = node.properties ??= {};
        if (typeof props.id === 'string') ids.add(props.id);
        if (node.tagName === 'a' && typeof props.href === 'string' && props.href.startsWith('#')) {
          fragmentLinks.push(node);
        }

        if (/^h[1-6]$/.test(node.tagName ?? '')) {
          // Keep the post title as the page's only h1.
          node.tagName = `h${Math.min(Number(node.tagName!.slice(1)) + 1, 6)}`;
        } else if (node.tagName === 'pre') {
          delete props.tabindex; // Shiki emits the HTML spelling; HAST uses tabIndex.
          Object.assign(props, { role: 'region', tabIndex: 0, ariaLabel: '代码块，可水平滚动' });
          const code = node.children?.[0];
          const classes = code?.properties?.className;
          if (Array.isArray(classes) && classes.includes('language-mermaid')) {
            const size = placeholder(node.position?.start.offset, inlineText(code!));
            parent.children![index] = {
              type: 'element', tagName: 'mermaid-diagram', position: node.position,
              children: [{
                type: 'element', tagName: 'source-copy',
                properties: { className: ['mermaid-figure'], dataKind: 'mermaid' },
                children: [{
                  type: 'element', tagName: 'div',
                  properties: {
                    className: ['mermaid-viewport'], role: 'region', ariaLabel: 'Mermaid 图表',
                    ...(size ? {
                      style: `--diagram-placeholder-width:${size.width}px;--diagram-placeholder-aspect:${size.width}/${size.height}`,
                    } : {}),
                  },
                  children: [{ type: 'element', tagName: 'span', properties: { className: ['mermaid-placeholder'], ariaHidden: true } }],
                }],
              }, {
                type: 'element', tagName: 'div', properties: { className: ['mermaid-source'] }, children: [node],
              }],
            };
          } else {
            props.dataHorizontalScrollport = '';
            if (!Array.isArray(classes) || !classes.includes('language-math')) {
              parent.children![index] = {
                type: 'element', tagName: 'source-copy', position: node.position, properties: { dataKind: 'code' }, children: [node],
              };
            }
          }
        } else if (node.tagName === 'table') {
          parent.children![index] = {
            type: 'element',
            tagName: 'markdown-scroll', position: node.position,
            children: [{
              type: 'element', tagName: 'div',
              properties: { className: ['markdown-table'], role: 'region', tabIndex: 0, ariaLabel: '数据表，可水平滚动', dataHorizontalScrollport: '' },
              children: [node],
            }],
          };
        } else if (node.tagName === 'li' && Array.isArray(props.className) && props.className.includes('task-list-item')) {
          labelTask(node);
        }
        visit(node);
      });
    }
    visit(tree);
    // Animate author-provided disclosures after sanitization.
    wrapDisclosures(tree);

    // Sanitization namespaces IDs but leaves href alone. Reconnect local HTML
    // anchors and both directions of footnotes, including percent-encoded IDs.
    for (const link of fragmentLinks) {
      const fragment = (link.properties!.href as string).slice(1);
      let decoded = fragment;
      try { decoded = decodeURIComponent(fragment); } catch { /* A literal % is valid in an ID. */ }
      const target = [fragment, decoded].map(id => `user-content-${id}`).find(id => ids.has(id));
      if (target) link.properties!.href = `#${encodeURIComponent(target)}`;
    }
  };
}
