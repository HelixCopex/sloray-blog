import { mediaReference, parsePhotoAttributes, photoAttributeKeys } from './photo-markdown';

export interface MarkdownNode {
  type: string;
  tagName?: string;
  value?: string;
  url?: string;
  identifier?: string;
  position?: { start: { offset?: number }; end: { offset?: number } };
  children?: MarkdownNode[];
  content?: MarkdownNode;
  properties?: Record<string, unknown>;
  data?: { hProperties?: Record<string, unknown> };
}
export interface MarkdownFile { data: { astro?: { frontmatter?: Record<string, unknown> } } }
export interface Gallery {
  title: string;
  place?: string;
  photos: number[];
}

function opener(line: string) {
  const match = /^ {0,3}:::gallery(?:\[((?:[^\]\\]|\\[\\[\]])*)\])?(.*)$/.exec(line.trimEnd());
  if (!match) return;
  const attributes = match[2] && parsePhotoAttributes(match[2], new Set(['place']));
  if (match[2] && (!attributes || attributes.length !== match[2].length)) return;
  return { title: (match[1] ?? '').replace(/\\([\\[\]])/g, '$1').slice(0, 200), place: attributes ? attributes.attributes.get('place')?.slice(0, 120) : undefined };
}

/** Group root paragraphs by source position. Markdown still parses every image;
 * invalid blocks, code fences and quoted examples retain ordinary Markdown. */
export function galleryBlocks() {
  return (tree: MarkdownNode, file: MarkdownFile) => {
    const source = String(file), blocks = tree.children ?? [];
    const groups = new Map<number, Gallery>();
    const galleryImages = new Set<number>();
    const result: MarkdownNode[] = [];
    for (let i = 0; i < blocks.length; i++) {
      const first = blocks[i];
      const start = first.position?.start.offset;
      if (first.type !== 'paragraph' || start === undefined || !source.startsWith(':::gallery', start)) {
        const image = first.children?.[0];
        if (first.type === 'paragraph' && image?.type === 'image' && image.position?.start.offset === start
          && mediaReference.test(image.url ?? '') && image.position?.end.offset !== undefined) {
          const suffix = source.slice(image.position.end.offset, first.position?.end.offset);
          if (suffix && parsePhotoAttributes(suffix, photoAttributeKeys)?.length === suffix.length) {
            first.children = [image, { type: 'text', value: suffix }];
          }
        }
        result.push(first);
        continue;
      }
      const firstLine = source.indexOf('\n', start);
      const heading = firstLine >= 0 ? opener(source.slice(start, firstLine)) : undefined;
      if (!heading) { result.push(first); continue; }
      const items: MarkdownNode[] = [], photos: number[] = [];
      let last = i, closed = false, invalid = false;
      for (; last < blocks.length && blocks[last].type === 'paragraph'; last++) {
        const paragraph = blocks[last];
        const position = paragraph.position?.start.offset, end = paragraph.position?.end.offset;
        if (position === undefined || end === undefined) break;
        const images = new Map(paragraph.children?.filter(node => node.type === 'image' || node.type === 'imageReference')
          .map(node => [node.position?.start.offset, node]));
        let offset: number = last === i ? firstLine + 1 : position;
        while (offset < end) {
          const newline = source.indexOf('\n', offset);
          const to: number = newline >= 0 ? Math.min(newline, end) : end;
          const line = source.slice(offset, to).trimEnd();
          if (/^ {0,3}:::$/.test(line) && to === end) { closed = true; break; }
          const margin = line.length - line.trimStart().length;
          const image = images.get(offset + margin);
          const imageEnd = image?.position?.end.offset;
          if (!image || imageEnd === undefined || imageEnd > to) { invalid = true; break; }
          const suffix = source.slice(imageEnd, to).trimEnd();
          if (suffix && parsePhotoAttributes(suffix, photoAttributeKeys)?.length !== suffix.length) { invalid = true; break; }
          items.push(image);
          if (suffix) items.push({ type: 'text', value: suffix });
          photos.push(offset + margin);
          offset = to + 1;
        }
        if (invalid || closed) break;
      }
      if (!closed || !photos.length || invalid) { result.push(first); continue; }
      for (const offset of photos) galleryImages.add(offset);
      groups.set(start, { ...heading, photos });
      result.push({ ...first, children: items, position: { start: first.position!.start, end: blocks[last].position!.end } });
      i = last;
    }
    tree.children = result;
    file.data.astro ??= { frontmatter: {} };
    file.data.astro.frontmatter ??= {};
    Object.assign(file.data.astro.frontmatter, { galleries: groups, galleryImages });
  };
}
