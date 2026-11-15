/** 公开文章、独立页面和写作预览使用同一服务端渲染与清洗流程。 */
import { createMarkdownProcessor, rehypeShiki } from '@astrojs/markdown-remark';
import rehypeRaw from 'rehype-raw';
import rehypeSanitize from 'rehype-sanitize';
import remarkMath from 'remark-math';
import { articleComponents, markReadingSections, readingBreak } from './markdown';
import { githubAlerts } from './markdown-alerts';
import { imageDimensions, imageFrames, type ContentImage } from './markdown-images';
import { articleMath, insertFormulas } from './markdown-math';

const processor = createMarkdownProcessor({
  gfm: true,
  smartypants: false,
  syntaxHighlight: false,
  remarkPlugins: [remarkMath, imageDimensions],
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
    function () { return rehypeShiki.call(this, { theme: 'css-variables' }, ['mermaid', 'math']); },
    articleComponents,
    githubAlerts,
    imageFrames,
    articleMath,
    markReadingSections,
  ],
});
export async function renderMarkdown(markdown: string): Promise<string> {
  return (await renderArticle(markdown)).code;
}
/** SSR 目录使用同一次清洗后的渲染结果，标题与锚点始终一致。 */
export async function renderArticle(markdown: string, groupSections = false) {
  const result = await (await processor).render(markdown);
  const rendered = insertFormulas(result.code, result.metadata.frontmatter.formulas as string[] | undefined);
  const marker = `<!--${readingBreak}-->`;
  const group = '<div class="reading-section">';
  const code = groupSections && rendered.includes(marker)
    ? group + rendered.replaceAll(marker, '</div>' + group) + '</div>'
    : rendered.replaceAll(marker, '');
  return {
    code,
    headings: result.metadata.headings,
    images: (result.metadata.frontmatter.contentImages ?? []) as ContentImage[],
  };
}
