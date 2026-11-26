export type ImageError = 'IMG_LOAD_FAILED' | 'IMG_DECODE_FAILED' | 'IMG_THUMBNAIL_MISSING' | 'IMG_THUMBNAIL_LOAD_FAILED';

const thumbnailMessages: Partial<Record<ImageError, string>> = {
  IMG_THUMBNAIL_MISSING: '缩略图未生成，可点开查看原图',
  IMG_THUMBNAIL_LOAD_FAILED: '缩略图加载失败，可点开查看原图',
};

export function createImageError(image: HTMLImageElement, code: ImageError) {
  const notice = document.createElement('span');
  notice.className = 'image-error';
  notice.setAttribute('role', 'img');
  const alt = image.alt.trim();
  const message = thumbnailMessages[code];
  notice.setAttribute('aria-label', `${message ?? '图片加载失败'}${alt ? `：${alt}` : ''}（${code}）`);
  const svgNamespace = 'http://www.w3.org/2000/svg';
  const icon = document.createElementNS(svgNamespace, 'svg');
  icon.setAttribute('class', 'icon');
  icon.setAttribute('viewBox', '0 0 24 24');
  icon.setAttribute('aria-hidden', 'true');
  const symbol = document.createElementNS(svgNamespace, 'use');
  symbol.setAttribute('href', '#mi-warning');
  icon.append(symbol);
  const label = document.createElement('span');
  label.setAttribute('aria-hidden', 'true');
  label.textContent = message ?? code;
  notice.append(icon, label);
  return notice;
}
