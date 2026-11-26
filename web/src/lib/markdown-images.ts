import { exceeds4k, gradientThumbnail, thumbnailSource } from './image-thumbnails';

/** Image attributes belong to body_md and travel with articles, pages and revisions. */
export interface ImageDimensions { width: number; height: number }
export interface ContentImage { url: string; start: number; end: number; width?: number; height?: number; placeholder?: string; thumbnail?: string }
interface Node {
  type: string; tagName?: string; value?: string; url?: string; identifier?: string;
  position?: { start: { offset?: number }; end: { offset?: number } };
  children?: Node[]; properties?: Record<string, unknown>; data?: { hProperties?: Record<string, unknown> };
}
interface File { data: { astro?: { frontmatter?: Record<string, unknown> } } }
export function validDimensions(width: unknown, height: unknown): width is number {
  return typeof width === 'number' && typeof height === 'number' && Number.isInteger(width) && Number.isInteger(height) && width > 0 && height > 0 && width <= 65535 && height <= 65535 && width * height <= 268435456;
}
export function needsImageThumbnail(image: ContentImage) {
  return !image.thumbnail && (!validDimensions(image.width, image.height) || exceeds4k(image.width!, image.height!));
}
export function imageDimensions() {
  return (tree: Node, file: File) => {
    const definitions = new Map<string, string>();
    const images: ContentImage[] = [];
    const source = String(file);
    function collect(node: Node) {
      if (node.type === 'definition' && node.identifier && node.url) definitions.set(node.identifier, node.url);
      node.children?.forEach(collect);
    }
    collect(tree);
    function visit(parent: Node) {
      parent.children?.forEach((node, index) => {
        const url = node.type === 'image' ? node.url : node.type === 'imageReference' ? definitions.get(node.identifier ?? '') : undefined;
        const start = node.position?.start.offset, end = node.position?.end.offset;
        if (url && start !== undefined && end !== undefined) {
          const image: ContentImage = { url, start, end };
          const next = parent.children![index + 1];
          const suffix = next?.type === 'text' && /^\{width=(\d+) height=(\d+)(?: placeholder=(#[\da-f]{6},#[\da-f]{6}))?(?: thumbnail=([^\s}]+))?\}/i.exec(source.slice(end));
          if (suffix && next.value?.startsWith(suffix[0]) && validDimensions(Number(suffix[1]), Number(suffix[2]))) {
            image.width = Number(suffix[1]); image.height = Number(suffix[2]); image.end += suffix[0].length;
            if (suffix[3]) image.placeholder = suffix[3].toLowerCase();
            if (suffix[4]) image.thumbnail = suffix[4];
            node.data = { ...node.data, hProperties: { ...node.data?.hProperties, width: image.width, height: image.height } };
            next.value = next.value!.slice(suffix[0].length);
          }
          images.push(image);
        }
        visit(node);
      });
    }
    visit(tree);
    file.data.astro ??= { frontmatter: {} };
    file.data.astro.frontmatter ??= {};
    file.data.astro.frontmatter.contentImages = images;
  };
}
/** Runs after sanitization. Styles are generated from validated dimensions and hex colors. */
export function imageFrames() {
  return (tree: Node, file: File) => {
    const allowed = new Map<number, string>();
    const images = file.data.astro?.frontmatter?.contentImages as ContentImage[] | undefined;
    const attributes = new Map(images?.map(image => [image.start, image]));
    const defer = file.data.astro?.frontmatter?.deferLargeImages;
    const editor = file.data.astro?.frontmatter?.editorPreview;
    function visit(parent: Node) {
      parent.children?.forEach((node, index) => {
        if (node.type === 'element' && node.tagName === 'img' && typeof node.properties?.src === 'string') {
          const offset = node.position?.start.offset;
          if (offset !== undefined) allowed.set(offset, node.properties.src);
          const width = Number(node.properties.width), height = Number(node.properties.height);
          const sized = validDimensions(width, height);
          const styles = sized ? [`--image-aspect:${width}/${height}`, `--image-width:${width}px`] : [];
          const metadata = offset === undefined ? undefined : attributes.get(offset);
          const placeholder = metadata?.placeholder;
          if (placeholder) {
            const [top, bottom] = placeholder.split(',');
            styles.push(`--image-placeholder-top:${top}`, `--image-placeholder-bottom:${bottom}`);
          }
          node.properties = { ...node.properties, decoding: 'async', loading: 'lazy', ...(sized ? { width, height } : {}) };
          if (editor && metadata) node.properties.dataEditorImageStart = metadata.start;
          const children: Node[] = [node];
          if (defer && sized && exceeds4k(width, height) && typeof node.properties.src === 'string' && node.properties.src) {
            const original = { ...node, properties: { ...node.properties } };
            const candidate = metadata?.thumbnail && thumbnailSource(metadata.thumbnail);
            const thumb = candidate === original.properties.src ? undefined : candidate;
            const fallback = gradientThumbnail(width, height);
            node.properties.dataFullImageSrc = node.properties.src;
            node.properties.src = thumb || fallback;
            delete node.properties.srcSet;
            delete node.properties.sizes;
            if (thumb) node.properties.dataFallbackPreview = fallback;
            else {
              node.properties.dataImagePreview = '';
              node.properties.dataThumbnailError = metadata?.thumbnail ? 'load' : 'missing';
            }
            children.push({ type: 'element', tagName: 'noscript', children: [original] });
          }
          const frame: Node = {
            type: 'element', tagName: 'focus-image', position: node.position,
            properties: { className: ['image-frame'], ...(sized ? {} : { 'data-unsized': '' }), ...(styles.length ? { style: styles.join(';') } : {}) },
            children,
          };
          const alt = typeof node.properties.alt === 'string' ? node.properties.alt.trim() : '';
          // Keep phrasing markup valid even when the Markdown image sits in a paragraph or link.
          parent.children![index] = metadata && alt ? {
            type: 'element', tagName: 'span', position: node.position,
            properties: { className: ['markdown-image'], ...(sized ? { style: `--image-width:${width}px` } : {}) },
            children: [frame, {
              type: 'element', tagName: 'span', properties: { className: ['markdown-image-caption'], ariaHidden: 'true' },
              children: [{ type: 'text', value: alt }],
            }],
          } : frame;
        } else visit(node);
      });
    }
    visit(tree);
    if (images) file.data.astro!.frontmatter!.contentImages = images.filter(image => allowed.has(image.start)).map(image => ({ ...image, url: allowed.get(image.start)! }));
  };
}
