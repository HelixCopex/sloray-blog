import { clientGet, type Session } from './api';
import { exceeds4k, thumbnailSize, thumbnailTokenLimit } from './image-thumbnails';
import { validDimensions, type ContentImage, type ImageDimensions } from './markdown-images';
import type { components } from './schema';

async function makeThumbnail(image: HTMLImageElement) {
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('2d');
  if (!context) return;
  try {
    for (const edge of [undefined, 448]) {
      const { width, height } = thumbnailSize(image.naturalWidth, image.naturalHeight, edge);
      canvas.width = width;
      canvas.height = height;
      context.drawImage(image, 0, 0, width, height);
      const blob = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, 'image/webp', .7));
      if (!blob || blob.type !== 'image/webp') return;
      if (5 + Math.ceil(blob.size / 3) * 4 <= thumbnailTokenLimit) {
        return 'webp:' + btoa(String.fromCharCode(...new Uint8Array(await blob.arrayBuffer())));
      }
    }
  } catch { /* Canvas may be unreadable for third-party images. */ }
}

function sampleGradient(image: HTMLImageElement): string | undefined {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 16;
  const context = canvas.getContext('2d');
  if (!context) return;
  try {
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    const pixels = context.getImageData(0, 0, canvas.width, canvas.height).data;
    // Average each half separately for a gradient, weighting translucent pixels by alpha.
    const stops = [pixels.subarray(0, pixels.length / 2), pixels.subarray(pixels.length / 2)].map(half => {
      const channels = [0, 0, 0];
      let alpha = 0;
      for (let index = 0; index < half.length; index += 4) {
        const weight = half[index + 3];
        alpha += weight;
        channels.forEach((_, channel) => { channels[channel] += half[index + channel] * weight; });
      }
      return alpha ? '#' + channels.map(total => Math.round(total / alpha).toString(16).padStart(2, '0')).join('') : undefined;
    });
    if (stops[0] || stops[1]) return `${stops[0] ?? stops[1]},${stops[1] ?? stops[0]}`;
  } catch { /* Some external images may display without granting canvas access. */ }
}

function loadImage(url: string, timeoutMs: number, sample: boolean, signal?: AbortSignal): Promise<HTMLImageElement | undefined> {
  return new Promise(resolve => {
    signal?.throwIfAborted();
    const image = new Image();
    function cancel() { finish(); image.removeAttribute('src'); }
    const timer = setTimeout(cancel, timeoutMs);
    function finish(loaded?: HTMLImageElement) {
      clearTimeout(timer);
      signal?.removeEventListener('abort', cancel);
      image.onload = image.onerror = null;
      resolve(loaded);
    }
    signal?.addEventListener('abort', cancel, { once: true });
    image.onload = () => finish(image);
    image.onerror = () => finish();
    if (sample) image.crossOrigin = 'anonymous';
    image.src = url;
  });
}

function dimensionsOf(image?: HTMLImageElement): ImageDimensions | undefined {
  if (image && validDimensions(image.naturalWidth, image.naturalHeight)) return { width: image.naturalWidth, height: image.naturalHeight };
}

/** AST offsets from the shared renderer keep fenced code, escaped images and references intact. */
export async function prepareImageMetadata(markdown: string, { backfill = false, thumbnails = false, signal }: { backfill?: boolean; thumbnails?: boolean; signal?: AbortSignal } = {}) {
  if (!markdown.includes('!')) return { markdown, unresolved: 0, added: 0, thumbnailsAdded: 0, fallback: 0 };
  const session = await clientGet<Session>('/auth/session', { signal });
  const response = await fetch('/admin/preview', { method: 'POST', credentials: 'same-origin', headers: { 'content-type': 'application/json', 'x-csrf-token': session.csrf_token }, body: JSON.stringify({ body_md: markdown }), signal });
  const result = await response.json();
  if (!response.ok) throw new Error(result.error?.message ?? '读取正文图片失败，请重试。');
  function absolute(url: string) {
    try { return new URL(url, location.href).href; } catch { return undefined; }
  }
  const images = (result.images as ContentImage[]).map(image => {
    const sized = validDimensions(image.width, image.height);
    const needsThumbnail = thumbnails && !image.thumbnail && (!sized || exceeds4k(image.width!, image.height!));
    return { image, url: absolute(image.url), sized, needsThumbnail };
  }).filter(({ image, needsThumbnail }) => !image.placeholder || needsThumbnail);
  const missingDimensions = new Set(images.flatMap(({ url, sized }) => !backfill && url && !sized ? [url] : []));
  const thumbnailUrls = new Set(images.flatMap(({ url, needsThumbnail }) => url && needsThumbnail ? [url] : []));
  const declaredLargeUrls = new Set(images.flatMap(({ url, sized, needsThumbnail }) => url && sized && needsThumbnail ? [url] : []));
  const known = new Map<string, ImageDimensions>();
  if (missingDimensions.size) {
    // Metadata remains usable even if storage is temporarily unavailable or blocks a new request.
    try {
      const media = await clientGet<components['schemas']['Media'][]>('/admin/media');
      for (const item of media) {
        if (!validDimensions(item.width, item.height)) continue;
        for (const variant of item.variants) {
          const url = absolute(variant.url);
          if (url) known.set(url, { width: item.width!, height: item.height! });
        }
      }
    } catch { /* Authors without library access can still measure public images. */ }
  }
  const previews = new Map<string, HTMLImageElement>();
  for (const image of document.querySelectorAll<HTMLImageElement>('[data-markdown-preview] img, img.cover')) {
    if (image.complete && image.naturalWidth) previews.set(image.currentSrc || image.src, image);
  }
  // Palette extraction is optional. Bound the total wait for already sized images.
  const paletteDeadline = performance.now() + 2500;
  async function inspect(url: string) {
    function needsThumbnail(image: HTMLImageElement) {
      return thumbnailUrls.has(url) && (declaredLargeUrls.has(url) || exceeds4k(image.naturalWidth, image.naturalHeight));
    }
    const preview = previews.get(url);
    let dimensions = known.get(url) ?? dimensionsOf(preview);
    let placeholder = preview && sampleGradient(preview);
    let thumbnail = preview && needsThumbnail(preview) ? await makeThumbnail(preview) : undefined;
    const remaining = backfill ? 8000 : paletteDeadline - performance.now();
    if (!placeholder && remaining > 0) {
      const readable = await loadImage(url, remaining, true, signal);
      dimensions ??= dimensionsOf(readable);
      if (readable) {
        placeholder ??= sampleGradient(readable);
        if (needsThumbnail(readable)) thumbnail ??= await makeThumbnail(readable);
      }
    }
    if (!dimensions && missingDimensions.has(url)) dimensions = dimensionsOf(await loadImage(url, 8000, false));
    return { dimensions, placeholder, thumbnail };
  }
  const details = new Map<string, ReturnType<typeof inspect>>();
  let cursor = 0, unresolved = 0, added = 0;
  const insertions: { offset: number; text: string; trailing: string; thumbnail: string }[] = [];
  await Promise.all(Array.from({ length: Math.min(4, images.length) }, async () => {
    while (cursor < images.length) {
      signal?.throwIfAborted();
      const { image, url, sized, needsThumbnail } = images[cursor++];
      if (!url) {
        if (!sized) unresolved++;
        continue;
      }
      let promise = details.get(url);
      if (!promise) { promise = inspect(url); details.set(url, promise); }
      const { dimensions, placeholder, thumbnail } = await promise;
      const addPalette = !image.placeholder && placeholder;
      const addThumbnail = needsThumbnail && thumbnail ? ` thumbnail=${thumbnail}` : '';
      if (backfill && !addPalette && !addThumbnail) continue;
      const suffix = addPalette ? ` placeholder=${placeholder}` : '';
      if (sized) {
        const thumbnailLength = image.thumbnail ? ` thumbnail=${image.thumbnail}`.length : 0;
        if (suffix || addThumbnail) insertions.push({ offset: image.end - 1 - thumbnailLength, text: suffix, trailing: '', thumbnail: addThumbnail });
      } else if (dimensions) {
        const { width, height } = dimensions;
        insertions.push({ offset: image.end, text: `{width=${width} height=${height}${suffix}`, trailing: '}', thumbnail: addThumbnail });
      } else {
        unresolved++;
        continue;
      }
      if (addPalette) added++;
    }
  }));
  const encoder = new TextEncoder();
  let thumbnailBudget = 512_000 - encoder.encode(markdown).length - insertions.reduce((sum, item) => sum + item.text.length + item.trailing.length, 0);
  let thumbnailsAdded = 0;
  for (const { offset, text, trailing, thumbnail } of insertions.sort((a, b) => b.offset - a.offset)) {
    const optional = thumbnail.length <= thumbnailBudget ? thumbnail : '';
    if (optional) thumbnailsAdded++;
    thumbnailBudget -= optional.length;
    markdown = `${markdown.slice(0, offset)}${text}${optional}${trailing}${markdown.slice(offset)}`;
  }
  return { markdown, unresolved, added, thumbnailsAdded, fallback: images.filter(({ image }) => !image.placeholder).length - added };
}
