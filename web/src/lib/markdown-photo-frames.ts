import { exceeds4k, gradientThumbnail, thumbnailSource } from './image-thumbnails';
import { mediaPlaceholder, photoFields, type PhotoAttributes } from './photo-markdown';
import type { Gallery, MarkdownNode as Node } from './markdown-gallery';
import type { ContentImage } from './markdown-images';
import type { components } from './schema';

type Media = components['schemas']['Media'];
type Variant = components['schemas']['Variant'];
const singleSize = '(min-width: 52rem) 704px, calc(100vw - 3rem)';
const twoColumns = '(min-width: 52rem) 380px, (min-width: 20rem) calc((100vw - 2rem) / 2), calc(100vw - 2rem)';
const threeColumns = '(min-width: 52rem) 252px, (min-width: 37rem) calc((100vw - 3rem) / 3), ' + twoColumns;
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
  return readMedia(ids);
}

export async function readMedia(ids: Set<string>) {
  const pending = [...ids], media = new Map<string, Media>();
  // Only the Axum editor child receives its local listener address. The
  // persisted renderer emits slots and never fetches media.
  const origin = process.env.SLORAY_PREVIEW_MEDIA_ORIGIN;
  if (!origin || !/^http:\/\/(?:127\.\d{1,3}\.\d{1,3}\.\d{1,3}|\[::1\]):\d{1,5}$/.test(origin)) return media;
  for (let i = 0; i < pending.length; i += 100) {
    try {
      const response = await fetch(`${origin}/api/v1/media?ids=${pending.slice(i, i + 100).join(',')}`, {
        headers: { accept: 'application/json' }, credentials: 'omit', redirect: 'error', signal: AbortSignal.timeout(3500),
      });
      if (!response.ok) break;
      for (const item of await response.json() as Media[]) media.set(item.id, item);
    } catch { break; } // A failed lookup leaves a readable placeholder in the preview.
  }
  return media;
}

export function sourceSet(variants: Variant[]) {
  return [...new Map(variants.map(variant => [variant.width, variant.url]))]
    .map(([width, url]) => `${url} ${width}w`).join(', ');
}

export function inlineMedia(node: Node, image: ContentImage, media: Media | undefined): Node {
  const variant = media?.variants.at(-1);
  const alt = String(node.properties?.alt ?? '');
  if (!media || !variant) return text(alt || '照片不可用');
  const width = media.width, height = media.height;
  const sized = Boolean(width && height);
  const styles = sized ? [`--image-aspect:${width}/${height}`, `--image-width:${width}px`] : [];
  if (image.placeholder) {
    const [top, bottom] = image.placeholder.split(',');
    styles.push(`--image-placeholder-top:${top}`, `--image-placeholder-bottom:${bottom}`);
  }
  const details = media.detail_variants;
  const attributes = { ...node.properties };
  delete attributes.src;
  const img = element('img', {
    src: variant.url, ...attributes, width, height, srcSet: sourceSet(media.variants),
    sizes: 'auto, (min-width: 52rem) 704px, calc(100vw - 3rem)', decoding: 'async', loading: 'lazy',
    ...(details?.length ? { dataFullImageSrc: details.at(-1)!.url, dataFullImageSrcset: sourceSet(details) } : {}),
  }, []);
  const frame = element('focus-image', { className: ['image-frame'], ...(!sized ? { 'data-unsized': '' } : {}),
    ...(styles.length ? { style: styles.join(';') } : {}) }, [img]);
  return alt.trim() ? element('span', { className: ['markdown-image'], ...(sized ? { style: `--image-width:${width}px` } : {}) },
    [frame, element('span', { className: ['markdown-image-caption'], ariaHidden: 'true' }, [text(alt.trim())])]) : frame;
}

function photoInfo(photo?: PhotoAttributes, inheritedPlace?: string): Node | undefined {
  const rows: Node[] = [];
  function row(label: string, value?: string | null) {
    if (value) rows.push(element('dt', {}, [text(label)]), element('dd', {}, [text(value)]));
  }
  row('地点', photo?.place || inheritedPlace);
  for (const [name, , label] of photoFields) row(label, photo?.[name]);
  if (rows.length) return {
    ...element('template', { dataPhotoInfo: '' }, []),
    content: { type: 'root', children: [element('dl', {}, rows)] },
  };
}

export function photoFigure(node: Node, image: ContentImage, media: Media | undefined,
  { gallery, eager, editor, defer }: { gallery?: { count: number; place?: string }; eager: boolean; editor: boolean; defer: boolean }) {
  const alt = String(node.properties?.alt ?? '');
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
    const count = gallery?.count ?? 1;
    const sizes = count > 2 ? threeColumns : count === 2 ? twoColumns : singleSize;
    const img = element('img', {
      src, alt, decoding: 'async', loading: eager ? 'eager' : 'lazy',
      ...(eager ? { fetchPriority: 'high' } : {}),
      ...(ratio ? { width, height } : {}),
      ...(responsive ? { srcSet: responsive, sizes: (eager ? '' : 'auto, ') + sizes } : {}),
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
    const info = photoInfo(image.photo, gallery?.place);
    if (info) children.push(info);
  } else {
    children.push(element('p', { className: ['gallery-photo-missing'] }, [text(alt ? `${alt}（照片不可用）` : '照片不可用')]));
  }
  const caption = node.properties?.title;
  if (!gallery && typeof caption === 'string' && caption) children.push(element('figcaption', {}, [text(caption)]));
  return element('figure', { className: ['gallery-photo', ...(gallery ? [] : ['gallery-photo-single'])] }, children);
}

export function photoGallery(block: Node, gallery: Gallery, items: Node[]) {
  const title = gallery.title.trim();
  const photos = element('ul', { className: ['article-gallery-grid'], role: 'list' }, items.map(item => element('li', {}, [item])));
  const label = element('span', { className: ['article-gallery-label'], ariaHidden: 'true' }, [text(title || 'Album.')]);
  const frame = element('div', { className: ['article-gallery-frame'] }, [photos, label]);
  return { ...block, tagName: 'section', properties: {
    className: ['article-gallery'], dataGallery: '', ariaLabel: title || '相册',
  }, children: [frame] };
}
