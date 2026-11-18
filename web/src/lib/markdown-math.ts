import katex from 'katex';

interface Node {
  type: string;
  tagName?: string;
  value?: string;
  children?: Node[];
  properties?: Record<string, unknown>;
  position?: { start: { offset?: number }; end: { offset?: number } };
}

interface MathFile {
  data: { astro?: { frontmatter?: { formulas?: string[] } } };
  toString(): string;
}

/** KaTeX sees only plain text from already sanitized Markdown. */
export function articleMath() {
  return (tree: Node, file: MathFile) => {
    const source = file.toString();
    const formulas: string[] = [];
    function visit(parent: Node) {
      parent.children?.forEach((node, index) => {
        const block = node.tagName === 'pre';
        const code = block ? node.children?.[0] : node;
        const classes = code?.properties?.className;
        if (code?.tagName !== 'code' || !Array.isArray(classes) || !classes.includes('language-math')) {
          if (node.children) visit(node);
          return;
        }
        const [text] = code.children ?? [];
        if (code.children?.length !== 1 || text?.type !== 'text' || !text.value) return;

        const start = node.position?.start.offset;
        const end = node.position?.end.offset;
        let tex = text.value;
        if (block && tex.endsWith('\n')) tex = tex.slice(0, -1);
        // GitHub also accepts a pair of backticks just inside the dollar signs.
        if (!block && start !== undefined && end !== undefined &&
          source.startsWith('$`', start) && source.startsWith('`$', end - 2)) tex = tex.slice(1, -1);

        const display = block || (start !== undefined && source.startsWith('$$', start));
        try {
          const math = katex.renderToString(tex, {
            output: 'mathml', displayMode: display, trust: false, strict: 'ignore', maxSize: 20, maxExpand: 1000,
          });
          const tag = block ? 'div' : 'span';
          const result = display
            ? `<${tag} class="math-display" role="region" aria-label="数学公式，可水平滚动" tabindex="0" data-horizontal-scrollport>${math}</${tag}>`
            : math;
          // Keep plain TeX for Astro's heading labels and anchor generation. Only our own
          // placeholders can survive here: author HTML was sanitized earlier in the pipeline.
          parent.children![index] = {
            type: 'element', tagName: 'sloray-formula', position: node.position, properties: { dataIndex: formulas.length },
            children: [{ type: 'element', tagName: 'code', properties: {}, children: [{ type: 'text', value: tex }] }],
          };
          formulas.push(display ? `<source-copy data-kind="math">${result}</source-copy>` : result);
        } catch (error) {
          if (!(error instanceof katex.ParseError || error instanceof RangeError)) throw error;
          // Invalid or incomplete input (for example, in live preview) remains copyable code.
          if (block) parent.children![index] = {
            type: 'element', tagName: 'source-copy', position: node.position, properties: { dataKind: 'code' }, children: [node],
          };
        }
      });
    }
    visit(tree);
    if (formulas.length) ((file.data.astro ??= {}).frontmatter ??= {}).formulas = formulas;
  };
}

export function insertFormulas(html: string, formulas?: string[]) {
  if (!formulas?.length) return html;
  return html.replace(/<sloray-formula data-index="(\d+)"( data-source-start="\d+" data-source-end="\d+")?><code>[^<]*<\/code><\/sloray-formula>/g,
    (placeholder, index: string, range?: string) => {
      const formula = formulas[Number(index)];
      return formula && range ? formula.replace(/^<[\w-]+/, tag => tag + range) : formula ?? placeholder;
    });
}
