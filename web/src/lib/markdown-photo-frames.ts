import { serverGet } from './api';
import { exceeds4k, gradientThumbnail, thumbnailSource } from './image-thumbnails';
import { mediaPlaceholder, photoFields, type PhotoAttributes } from './photo-markdown';
import type { Gallery, MarkdownNode as Node } from './markdown-gallery';
import type { ContentImage } from './markdown-images';
import type { components } from './schema';

type Media = components['schemas']['Media'];
type Variant = components['schemas']['Variant'];
const sizes = '(min-width: 66rem) 236px, (min-width: 42rem) min(45vw, 360px), calc(100vw - 3rem)';
const singleSize = '(min-width: 52rem) 704px, calc(100vw - 3rem)';
const text = (value: string): Node => ({ type: 'text', value });
const element = (tagName: string, properties: Record<string, unknown>, children: Node[]): Node => ({ type: 'element', tagName, properties, children });

export async function resolveMedia(tree: Node, attributes: Map<number, ContentImage>) {
  const ids = new Set<string>();
  function visit(node: Node) {
    if (node.tagName === 'img' && node.properties?.src === mediaPlaceholder) {
      const id = attributes.get(node.position?.start.offset ?? -1)?.mediaId;
      if (id) ids.add(id);
    }
    node.children?.forEach(visit);
  }
  if ([...attributes.values()].some(image => image.mediaId)) visit(tree);
  const pending = [...ids], media = new Map<string, Media>();
  // Normal articles make one request. Chunk long articles without an N+1
  // lookup or an unbounded number of simultaneous API requests.
  for (let i = 0; i < pending.length; i += 100) {
    try {
      for (const item of await serverGet<Media[]>(`/media?ids=${pending.slice(i, i + 100).join(',')}`)) media.set(item.id, item);
    } catch { break; } // An unavailable library cannot prevent the article from loading.
  }
  return media;
}

export function sourceSet(variants: Variant[]) {
  return [...new Map(variants.map(variant => [variant.width, variant.url]))]
    .map(([width, url]) => `${url} ${width}w`).join(', ');
}

function details(photo?: PhotoAttributes, inheritedPlace?: string) {
  const rows: Node[] = [];
  function row(label: string, value?: string | null) {
    if (value) rows.push(element('dt', {}, [text(label)]), element('dd', {}, [text(value)]));
  }
  row('地点', photo?.place || inheritedPlace);
  for (const [name, , label] of photoFields) row(label, photo?.[name]);
  return rows.length ? element('details', { className: ['gallery-photo-info'] }, [
    element('summary', {}, [text('拍摄信息')]),
    element('dl', { dataPhotoInfo: '' }, rows),
  ]) : undefined;
}

export function photoFigure(node: Node, image: ContentImage, media: Media | undefined,
  { inGallery, groupPlace, eager, editor, defer }: { inGallery: boolean; groupPlace?: string; eager: boolean; editor: boolean; defer: boolean }) {
  const alt = String(node.properties?.alt ?? '');
  const caption = typeof node.properties?.title === 'string' ? node.properties.title : '';
  const disclosure = details(image.photo, groupPlace);
  const children: Node[] = [];
  const display = media?.variants ?? [];
  const large = media?.detail_variants ?? [];
  const width = image.mediaId ? media?.width : image.width, height = image.mediaId ? media?.height : image.height;
  const external = !image.mediaId && typeof node.properties?.src === 'string' ? node.properties.src : undefined;
  const full = large.at(-1)?.url ?? display.at(-1)?.url ?? external;
  const thumb = image.thumbnail && thumbnailSource(image.thumbnail);
  if (full) {
    const useFallback = external && !thumb && width && height && defer && exceeds4k(width, height);
    const fallback = width && height ? gradientThumbnail(width, height) : undefined;
    const src = display.at(-1)?.url ?? (thumb || (useFallback ? fallback : external));
    const ratio = width && height;
    const style = ratio ? [`--image-aspect:${width}/${height}`] : [];
    if (image.placeholder) {
      const [top, bottom] = image.placeholder.split(',');
      style.push(`--image-placeholder-top:${top}`, `--image-placeholder-bottom:${bottom}`);
    }
    const responsive = sourceSet(display);
    const detailSet = sourceSet(large);
    const img = element('img', {
      src, alt, decoding: 'async', loading: eager ? 'eager' : 'lazy',
      ...(eager ? { fetchPriority: 'high' } : {}),
      ...(ratio ? { width, height } : {}),
      ...(responsive ? { srcSet: responsive, sizes: (eager ? '' : 'auto, ') + (inGallery ? sizes : singleSize) } : {}),
      ...(full !== external || thumb || useFallback ? { dataFullImageSrc: full } : {}),
      ...(detailSet ? { dataFullImageSrcset: detailSet } : {}),
      ...(useFallback ? { dataImagePreview: '', dataThumbnailError: image.thumbnail ? 'load' : 'missing' } : {}),
      ...(thumb && fallback ? { dataFallbackPreview: fallback } : {}),
      ...(editor && !image.mediaId ? { dataEditorImageStart: image.start } : {}),
    }, []);
    const picture = element('focus-image', { className: ['image-frame'], ...(style.length ? { style: style.join(';') } : {}) }, [img]);
    if (useFallback) picture.children!.push(element('noscript', {}, [
      element('img', { src: external, alt, width, height, decoding: 'async', loading: 'lazy' }, []),
    ]));
    children.push(element('a', { href: full, className: ['gallery-photo-link'], dataGalleryOpen: '', dataAstroPrefetch: 'false',
      ...(!alt ? { ariaLabel: '查看大图' } : {}),
    }, [picture]));
  } else {
    children.push(element('p', { className: ['gallery-photo-missing'] }, [text(alt ? `${alt}（照片不可用）` : '照片不可用')]));
  }
  if (caption) children.push(element('figcaption', {}, [text(caption)]));
  if (disclosure) children.push(disclosure);
  return element('figure', { className: ['gallery-photo', ...(inGallery ? [] : ['gallery-photo-single'])] }, children);
}

export function photoGallery(block: Node, gallery: Gallery, items: Node[]) {
  const title = gallery.title ? [element('p', { className: ['article-gallery-title'] }, [text(gallery.title)])] : [];
  return { ...block, tagName: 'section', properties: {
    className: ['article-gallery'], dataGallery: '', ariaLabel: gallery.title || '相册',
  }, children: [...title, element('ul', { className: ['article-gallery-grid'], role: 'list' }, items.map(item => element('li', {}, [item])))] };
}
