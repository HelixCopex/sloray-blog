import encode from '@jsquash/webp/encode.js';
import { readPhotoInfo, validatePhotoSize } from './media-photo-source';
import type { EncodeEvent, EncodedPart, Profile } from './media-encode';

function presets(width: number, height: number, profile: Profile) {
  function size(horizontal: number, edge: number) {
    const scale = Math.min(1, horizontal / width, edge / Math.max(width, height));
    return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
  }
  const displayLimit = size(width, 1920).width;
  const display = [320, 640, 960, 1280, 1920].filter(w => w <= displayLimit);
  if (!display.length) display.push(displayLimit);
  const photography = profile === 'photography';
  const parts = display.map(w => ({ name: `display-${w}`, ...size(w, 1920), quality: photography ? 84 : 80 }));
  let previous: ReturnType<typeof size> | undefined;
  for (const edge of photography ? [2560, 3840] : [2560]) {
    const detail = size(width, edge);
    if (previous?.width === detail.width && previous.height === detail.height) break;
    parts.push({ name: `detail-${edge}`, ...detail, quality: photography ? 91 : 86 });
    previous = detail;
  }
  return parts;
}

const report = (event: EncodeEvent) => self.postMessage(event);
self.onmessage = async ({ data: { file, profile } }: MessageEvent<{ file: File; profile: Profile }>) => {
  try {
    const photoInfo = await readPhotoInfo(file);
    const image = await createImageBitmap(file, { imageOrientation: 'from-image', colorSpaceConversion: 'default' });
    try {
      const { width, height } = image;
      validatePhotoSize(width, height);
      const sizes = presets(width, height, profile);
      report({ stage: 'encoding', done: 0, total: sizes.length });
      const parts: EncodedPart[] = [];
      const canvas = new OffscreenCanvas(1, 1);
      const context = canvas.getContext('2d', { colorSpace: 'srgb', willReadFrequently: true });
      if (!context) throw new Error('当前浏览器无法在后台处理图片。');
      for (const { name, width, height, quality } of sizes) {
        canvas.width = width;
        canvas.height = height;
        context.imageSmoothingQuality = 'high';
        context.drawImage(image, 0, 0, width, height);
        const pixels = context.getImageData(0, 0, width, height);
        canvas.width = canvas.height = 1;
        const bytes = await encode(pixels, { quality, method: 4, use_sharp_yuv: 1 });
        const sha256 = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)),
          byte => byte.toString(16).padStart(2, '0')).join('');
        const blob = new Blob([bytes], { type: 'image/webp' });
        if (blob.size > 10 * 1024 * 1024) throw new Error('一档成品超过 10 MiB，请选择标准画质或较小的成片。');
        parts.push({ name, width, height, blob, size_bytes: blob.size, sha256 });
        report({ stage: 'encoding', done: parts.length, total: sizes.length, preview: parts.length === 1 ? blob : undefined });
      }
      report({ stage: 'encoded', photo: { width, height, photoInfo, parts } });
    } finally { image.close(); }
  } catch (error) {
    report({ stage: 'error', message: error instanceof Error ? error.message : '无法读取或编码这张图片。' });
  }
};
