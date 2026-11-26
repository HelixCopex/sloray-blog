import { clientGet, type Session } from './api';
import { exceeds4k, thumbnailSize, thumbnailTokenLimit } from './image-thumbnails';
import { needsImageThumbnail, validDimensions, type ContentImage, type ImageDimensions } from './markdown-images';
import { parsePhotoAttributes, photoAttributeKeys } from './photo-markdown';
import type { components } from './schema';

async function makeThumbnail(image: HTMLImageElement) {
  if (!validDimensions(image.naturalWidth, image.naturalHeight)) return;
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('2d');
  if (!context) return;
  try {
    for (const edge of [undefined, 448, 320, 224]) {
      const { width, height } = thumbnailSize(image.naturalWidth, image.naturalHeight, edge);
      canvas.width = width;
      canvas.height = height;
      // Resample the original before encoding, so fine edges stay smooth when a thumbnail is enlarged.
      const bitmap = typeof createImageBitmap === 'function'
        ? await createImageBitmap(image, { resizeWidth: width, resizeHeight: height, resizeQuality: 'high' }).catch(() => undefined)
        : undefined;
      try {
        // Setting the canvas size resets these options. They also cover browsers that ignore bitmap resizing.
        context.imageSmoothingEnabled = true;
        context.imageSmoothingQuality = 'high';
        context.drawImage(bitmap ?? image, 0, 0, width, height);
      } finally { bitmap?.close(); }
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

async function readRemoteImage(url: string, csrf: string, signal?: AbortSignal) {
  try {
    const timeout = AbortSignal.timeout(25_000);
    const bounded = signal ? AbortSignal.any([signal, timeout]) : timeout;
    const response = await fetch('/admin/image-source', {
      method: 'POST', credentials: 'same-origin', signal: bounded,
      headers: { 'x-image-url': url, 'x-csrf-token': csrf },
    });
    if (!response.ok) return;
    const objectUrl = URL.createObjectURL(await response.blob());
    try { return await loadImage(objectUrl, 5000, false, bounded); }
    finally { URL.revokeObjectURL(objectUrl); }
  } catch { signal?.throwIfAborted(); }
}

/** AST offsets from the shared renderer keep fenced code, escaped images and references intact. */
export async function prepareImageMetadata(markdown: string, { thumbnailsOnly = false, targets, signal }: { thumbnailsOnly?: boolean; targets?: ContentImage[]; signal?: AbortSignal } = {}) {
  if (!markdown.includes('!')) return { markdown, unresolved: 0, thumbnailsAdded: 0, thumbnailsFailed: 0 };
  const session = await clientGet<Session>('/auth/session', { signal });
  if (!targets) {
    const response = await fetch('/admin/preview', { method: 'POST', credentials: 'same-origin', headers: { 'content-type': 'application/json', 'x-csrf-token': session.csrf_token }, body: JSON.stringify({ body_md: markdown }), signal });
    const result = await response.json();
    if (!response.ok) throw new Error(result.error?.message ?? '读取正文图片失败，请重试。');
    targets = result.images as ContentImage[];
  }
  function absolute(url: string) {
    try { return new URL(url, location.href).href; } catch { return undefined; }
  }
  const images = (thumbnailsOnly ? targets.filter(needsImageThumbnail) : targets.filter(image => !image.placeholder)).map(image => {
    const sized = validDimensions(image.width, image.height);
    const url = absolute(image.url);
    return { image, url, sized };
  });
  const missingDimensions = new Set(images.flatMap(({ url, sized }) => !thumbnailsOnly && url && !sized ? [url] : []));
  const declaredLargeUrls = new Set(images.flatMap(({ url, sized }) => thumbnailsOnly && url && sized ? [url] : []));
  const known = new Map<string, ImageDimensions>();
  if (missingDimensions.size) {
    // Metadata remains usable even if storage is temporarily unavailable or blocks a new request.
    try {
      const media = await clientGet<components['schemas']['Media'][]>('/admin/media', { signal });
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
      return thumbnailsOnly && (declaredLargeUrls.has(url) || exceeds4k(image.naturalWidth, image.naturalHeight));
    }
    const preview = previews.get(url);
    let dimensions = dimensionsOf(preview) ?? known.get(url);
    let placeholder = !thumbnailsOnly && preview ? sampleGradient(preview) : undefined;
    let thumbnail = preview && needsThumbnail(preview) ? await makeThumbnail(preview) : undefined;
    const remaining = thumbnailsOnly ? 8000 : paletteDeadline - performance.now();
    if (!(thumbnailsOnly ? thumbnail : placeholder) && remaining > 0) {
      const readable = await loadImage(url, remaining, true, signal);
      dimensions ??= dimensionsOf(readable);
      if (readable) {
        if (!thumbnailsOnly) placeholder ??= sampleGradient(readable);
        if (needsThumbnail(readable)) thumbnail ??= await makeThumbnail(readable);
      }
    }
    if (!dimensions && (missingDimensions.has(url) || thumbnailsOnly && !declaredLargeUrls.has(url))) {
      dimensions = dimensionsOf(await loadImage(url, 8000, false, signal));
    }
    const large = declaredLargeUrls.has(url) || !!dimensions && exceeds4k(dimensions.width, dimensions.height);
    if (large && thumbnailsOnly && !thumbnail && /^https?:/.test(url) && new URL(url).origin !== location.origin) {
      const readable = await readRemoteImage(url, session.csrf_token, signal);
      if (readable) {
        dimensions ??= dimensionsOf(readable);
        thumbnail = await makeThumbnail(readable);
      }
    }
    return { dimensions, placeholder, thumbnail };
  }
  const details = new Map<string, ReturnType<typeof inspect>>();
  let cursor = 0, unresolved = 0, thumbnailsFailed = 0;
  const insertions: { offset: number; text: string; trailing: string; thumbnail: string; replace?: number }[] = [];
  await Promise.all(Array.from({ length: Math.min(4, images.length) }, async () => {
    while (cursor < images.length) {
      signal?.throwIfAborted();
      const { image, url, sized } = images[cursor++];
      if (!url) {
        if (!sized) unresolved++;
        if (sized && thumbnailsOnly) thumbnailsFailed++;
        continue;
      }
      let promise = details.get(url);
      if (!promise) { promise = inspect(url); details.set(url, promise); }
      const { dimensions, placeholder, thumbnail } = await promise;
      const size = sized ? { width: image.width!, height: image.height! } : dimensions;
      if (thumbnailsOnly && size && !exceeds4k(size.width, size.height)) continue;
      if (thumbnailsOnly && !thumbnail) {
        if (!size) unresolved++;
        else if (exceeds4k(size.width, size.height)) thumbnailsFailed++;
        continue;
      }
      const addThumbnail = thumbnail ? ` thumbnail=${thumbnail}` : '';
      const suffix = placeholder ? ` placeholder=${placeholder}` : '';
      if (image.gallery && image.attributeStart !== undefined && size) {
        if (!sized || suffix || addThumbnail) {
          const original = markdown.slice(image.attributeStart, image.end);
          const attributes = parsePhotoAttributes(original, photoAttributeKeys)?.attributes;
          if (!attributes) continue;
          if (!sized) { attributes.set('width', String(size.width)); attributes.set('height', String(size.height)); }
          if (placeholder) attributes.set('placeholder', placeholder);
          const amended = [...attributes].map(([key, value]) => `${key}=${/^[^\s{}"\\]+$/.test(value) ? value : JSON.stringify(value)}`);
          insertions.push({ offset: image.attributeStart, replace: original.length, text: '{' + amended.join(' '), trailing: '}', thumbnail: addThumbnail });
        }
      } else if (sized) {
        const thumbnailLength = image.thumbnail ? ` thumbnail=${image.thumbnail}`.length : 0;
        if (suffix || addThumbnail) insertions.push({ offset: image.end - 1 - thumbnailLength, text: suffix, trailing: '', thumbnail: addThumbnail });
      } else if (dimensions) {
        const { width, height } = dimensions;
        insertions.push({ offset: image.end, text: `{width=${width} height=${height}${suffix}`, trailing: '}', thumbnail: addThumbnail });
      } else {
        unresolved++;
        continue;
      }
    }
  }));
  const encoder = new TextEncoder();
  let thumbnailBudget = 512_000 - encoder.encode(markdown).length;
  let thumbnailsAdded = 0;
  for (const { offset, text, trailing, thumbnail, replace = 0 } of insertions.sort((a, b) => b.offset - a.offset)) {
    const length = encoder.encode(text + thumbnail + trailing).length - encoder.encode(markdown.slice(offset, offset + replace)).length;
    if (thumbnailsOnly) {
      if (length > thumbnailBudget) { thumbnailsFailed++; continue; }
      thumbnailsAdded++;
      thumbnailBudget -= length;
    }
    markdown = `${markdown.slice(0, offset)}${text}${thumbnail}${trailing}${markdown.slice(offset + replace)}`;
  }
  return { markdown, unresolved, thumbnailsAdded, thumbnailsFailed };
}
