/** 公开文章、独立页面和写作预览使用同一服务端渲染与清洗流程。 */
import { createMarkdownProcessor, rehypeHeadingIds, rehypeShiki } from '@astrojs/markdown-remark';
import rehypeRaw from 'rehype-raw';
import rehypeSanitize from 'rehype-sanitize';
import remarkMath from 'remark-math';
import { articleComponents, countPreviewCharacters, markPreviewBlocks, markReadingSections, readingBreak } from './markdown';
import { githubAlerts } from './markdown-alerts';
import { imageDimensions, imageFrames, type ContentImage } from './markdown-images';
import { galleryBlocks } from './markdown-gallery';
import type { MermaidMeasurement } from './markdown-mermaid';
import { articleMath, insertFormulas } from './markdown-math';
import type { MediaSlot } from './artifact-types';
import { scopePageAnchors } from './page-anchors';

const processor = createMarkdownProcessor({
  gfm: true,
  smartypants: false,
  syntaxHighlight: false,
  remarkPlugins: [remarkMath, galleryBlocks, imageDimensions],
  remarkRehype: {
    // The sanitizer adds its own prefix to all author-provided IDs.
    clobberPrefix: '',
    footnoteLabel: '脚注',
    footnoteLabelTagName: 'h1',
    footnoteLabelProperties: {},
    footnoteBackLabel: (index: number, occurrence: number) =>
      `返回脚注 ${index + 1} 的第 ${occurrence} 处引用`,
  },
  rehypePlugins: [
    rehypeRaw,
    [rehypeSanitize, { strip: ['script', 'style', 'iframe', 'object', 'textarea', 'title', 'noembed', 'noframes', 'xmp', 'plaintext'] }],
    function () {
      const highlight = rehypeShiki.call(this, {
        theme: 'css-variables',
        transformers: [{
          code(node) {
            this.addClassToHast(node, 'numbered-code');
            node.properties.style = `--line-number-width:${String(this.lines.length).length}ch`;
          },
        }],
      }, ['mermaid', 'math']);
      if (!highlight) return;
      return async (tree: Parameters<typeof highlight>[0], file: Parameters<typeof highlight>[1]) => {
        const positions = file.data.astro?.frontmatter?.editorPreview ? tree.children.map(node => node.position) : undefined;
        await highlight(tree, file, () => {});
        // Shiki replaces the entire pre node. Keep its source position for the editor.
        if (positions) tree.children.forEach((node, index) => { node.position ??= positions[index]; });
      };
    },
    articleComponents,
    githubAlerts,
    countPreviewCharacters,
    imageFrames,
    articleMath,
    markPreviewBlocks,
    markReadingSections,
    rehypeHeadingIds,
    scopePageAnchors,
  ],
});
export async function renderMarkdown(markdown: string): Promise<string> {
  return (await renderArticle(markdown)).code;
}
export function renderEditorPreview(markdown: string) {
  // A native textarea exposes LF offsets even when the stored source uses CRLF.
  return renderArticle(markdown.replace(/\r\n?/g, '\n'), false, { editorPreview: true });
}
/** SSR 目录使用同一次清洗后的渲染结果，标题与锚点始终一致。 */
export async function renderArticle(markdown: string, groupSections = false, frontmatter: { editorPreview?: boolean; deferLargeImages?: boolean; measureDiagrams?: boolean; prioritizeLeadPhoto?: boolean; blockAnchorPrefix?: string; artifactSlots?: MediaSlot[] } = {}) {
  const result = await (await processor).render(markdown, { frontmatter });
  const rendered = insertFormulas(result.code, result.metadata.frontmatter.formulas as string[] | undefined);
  const marker = `<!--${readingBreak}-->`;
  const group = '<div class="reading-section">';
  const code = frontmatter.artifactSlots ? rendered : groupSections && rendered.includes(marker)
    ? group + rendered.replaceAll(marker, '</div>' + group) + '</div>'
    : rendered.replaceAll(marker, '');
  return {
    code,
    headings: result.metadata.headings,
    images: (result.metadata.frontmatter.contentImages ?? []) as ContentImage[],
    diagramMeasurements: result.metadata.frontmatter.diagramMeasurements as MermaidMeasurement[] | undefined,
    characterCount: result.metadata.frontmatter.characterCount as number | undefined,
  };
}
