import type { MediaSlot } from './artifact-types';
import { exceeds4k, gradientThumbnail, thumbnailSource } from './image-thumbnails';
import { mediaPlaceholder, mediaReference, parsePhotoAttributes, photoAttributeKeys, storedPhotoFields, type PhotoAttributes } from './photo-markdown';
import { type Gallery, type MarkdownFile as File, type MarkdownNode as Node } from './markdown-gallery';
import { inlineMedia, photoFigure, photoGallery, resolveMedia } from './markdown-photo-frames';

/** Image attributes belong to body_md and travel with articles, pages and revisions. */
export interface ImageDimensions { width: number; height: number }
export interface ContentImage {
  url: string; start: number; end: number; width?: number; height?: number; placeholder?: string; thumbnail?: string;
  gallery?: boolean; attributeStart?: number; mediaId?: string; photo?: PhotoAttributes;
}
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
    const galleryImages = file.data.astro?.frontmatter?.galleryImages as Set<number> | undefined;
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
          const media = node.type === 'image' ? mediaReference.exec(url) : undefined;
          if (media) {
            image.mediaId = media[1].toLowerCase();
            node.url = mediaPlaceholder;
          }
          if (galleryImages?.has(start)) image.gallery = true;
          if (image.gallery || image.mediaId) {
            const parsed = next?.type === 'text' && parsePhotoAttributes(source.slice(end, end + 36_000), photoAttributeKeys);
            if (parsed && next.value?.startsWith(source.slice(end, end + parsed.length))) {
              const { attributes } = parsed;
              const w = attributes.get('width'), h = attributes.get('height');
              if (w && h && /^\d+$/.test(w) && /^\d+$/.test(h) && validDimensions(Number(w), Number(h))) {
                image.width = Number(w); image.height = Number(h);
              }
              const palette = attributes.get('placeholder');
              if (palette && /^#[\da-f]{6},#[\da-f]{6}$/i.test(palette)) image.placeholder = palette.toLowerCase();
              image.thumbnail = attributes.get('thumbnail');
              image.photo = storedPhotoFields(attributes);
              image.attributeStart = end;
              image.end += parsed.length;
            }
          } else {
            const suffix = next?.type === 'text' && /^\{width=(\d+) height=(\d+)(?: placeholder=(#[\da-f]{6},#[\da-f]{6}))?(?: thumbnail=([^\s}]+))?\}/i.exec(source.slice(end));
            if (suffix && next.value?.startsWith(suffix[0]) && validDimensions(Number(suffix[1]), Number(suffix[2]))) {
              image.width = Number(suffix[1]); image.height = Number(suffix[2]); image.end += suffix[0].length;
              if (suffix[3]) image.placeholder = suffix[3].toLowerCase();
              if (suffix[4]) image.thumbnail = suffix[4];
            }
          }
          if (image.width && image.height) {
            node.data = { ...node.data, hProperties: { ...node.data?.hProperties, width: image.width, height: image.height } };
          }
          if (image.end > end) next.value = next.value!.slice(image.end - end);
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
  return async (tree: Node, file: File) => {
    const allowed = new Map<number, string>();
    const images = file.data.astro?.frontmatter?.contentImages as ContentImage[] | undefined;
    const attributes = new Map(images?.map(image => [image.start, image]));
    const galleries = file.data.astro?.frontmatter?.galleries as Map<number, Gallery> | undefined;
    const defer = file.data.astro?.frontmatter?.deferLargeImages;
    const editor = file.data.astro?.frontmatter?.editorPreview;
    const slots = file.data.astro?.frontmatter?.artifactSlots as MediaSlot[] | undefined;
    // Workers emit references after sanitization. Only the reading request resolves current media.
    const media = slots ? new Map() : await resolveMedia(tree, attributes);
    function capture(node: Node, image: ContentImage, layout: MediaSlot['layout'], gallery?: Gallery, eager = false): Node {
      const alt = String(node.properties?.alt ?? '');
      const slot: MediaSlot = { kind: 'media', id: image.mediaId!, layout, alt,
        title: typeof node.properties?.title === 'string' ? node.properties.title : undefined,
        photo: image.photo, placeholder: image.placeholder, eager,
        gallery: gallery && { count: gallery.photos.length, place: gallery.place } };
      const slotIndex = slots!.push(slot) - 1;
      return { type: 'element', tagName: 'sloray-media-slot', properties: { dataIndex: slotIndex },
        children: [{ type: 'text', value: alt }] };
    }
    const leading = file.data.astro?.frontmatter?.prioritizeLeadPhoto && tree.children?.find(node => node.type === 'element');
    function figure(node: Node, metadata: ContentImage, gallery?: Gallery, eager = false) {
      const src = node.properties?.src;
      if (typeof src === 'string' && !metadata.mediaId) allowed.set(metadata.start, src);
      if (slots && metadata.mediaId) return capture(node, metadata, 'figure', gallery, eager);
      return photoFigure(node, metadata, metadata.mediaId ? media.get(metadata.mediaId) : undefined, {
        gallery: gallery && { count: gallery.photos.length, place: gallery.place }, eager, editor: !!editor, defer: !!defer,
      });
    }
    function visit(parent: Node) {
      parent.children?.forEach((node, index) => {
        const gallery = node.position?.start.offset !== undefined ? galleries?.get(node.position.start.offset) : undefined;
        if (node.tagName === 'p' && gallery) {
          const nodes = new Map(node.children?.filter(child => child.tagName === 'img').map(child => [child.position?.start.offset, child]));
          parent.children![index] = photoGallery(node, gallery, gallery.photos.flatMap((offset, i) => {
            const child = nodes.get(offset), image = attributes.get(offset);
            return child && image ? [figure(child, image, gallery, leading === node && i === 0)] : [];
          }));
          return;
        }
        if (node.tagName === 'p' && node.children) {
          const content = node.children.filter(child => child.type !== 'text' || child.value?.trim());
          const first = content[0], offset = first?.position?.start.offset;
          const image = offset === undefined ? undefined : attributes.get(offset);
          if (content.length === 1 && first.tagName === 'img' && image?.mediaId) {
            parent.children![index] = { ...figure(first, image, undefined, leading === node), position: node.position };
            return;
          }
        }
        if (node.type === 'element' && node.tagName === 'img' && typeof node.properties?.src === 'string') {
          const offset = node.position?.start.offset;
          const metadata = offset === undefined ? undefined : attributes.get(offset);
          if (metadata?.mediaId && node.properties.src === mediaPlaceholder) {
            parent.children![index] = slots ? capture(node, metadata, 'inline') : inlineMedia(node, metadata, media.get(metadata.mediaId));
            return;
          }
          if (offset !== undefined) allowed.set(offset, node.properties.src);
          const width = Number(node.properties.width), height = Number(node.properties.height);
          const sized = validDimensions(width, height);
          const styles = sized ? [`--image-aspect:${width}/${height}`, `--image-width:${width}px`] : [];
          const placeholder = metadata?.placeholder;
          if (placeholder) {
            const [top, bottom] = placeholder.split(',');
            styles.push(`--image-placeholder-top:${top}`, `--image-placeholder-bottom:${bottom}`);
          }
          node.properties = { ...node.properties, decoding: 'async', loading: 'lazy', ...(sized ? { width, height } : {}) };
          if (editor && metadata) node.properties.dataEditorImageStart = metadata.start;
          const children: Node[] = [node];
          if (defer && !metadata?.mediaId && sized && exceeds4k(width, height) && typeof node.properties.src === 'string' && node.properties.src) {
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
    if (images) file.data.astro!.frontmatter!.contentImages = images.filter(image => !image.mediaId && allowed.has(image.start)).map(image => ({ ...image, url: allowed.get(image.start)! }));
  };
}
