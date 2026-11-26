import type { PhotoInfo } from './media-encode';

export const photoFields = [
  ['camera', 'camera', '相机'], ['lens', 'lens', '镜头'], ['focal_length', 'focal-length', '焦距'],
  ['aperture', 'aperture', '光圈'], ['shutter', 'shutter', '快门'], ['iso', 'iso', 'ISO'],
] as const;
export type PhotoAttributes = PhotoInfo & { place?: string };

export const mediaReference = /^media:([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$/i;
// Use a harmless temporary URL until the HAST has passed sanitization.
export const mediaPlaceholder = '/.well-known/sloray-media-reference';

export function parsePhotoAttributes(source: string, allowed: ReadonlySet<string>) {
  if (!source.startsWith('{')) return;
  const token = /\s*([a-z][a-z-]*)=("(?:[^"\\\r\n]|\\[^\r\n])*"|[^\s{}"]+)/gy;
  const attributes = new Map<string, string>();
  let end = 1;
  while (end < source.length) {
    if (source[end] === '}') return attributes.size ? { length: end + 1, attributes } : undefined;
    token.lastIndex = end;
    const match = token.exec(source);
    if (!match || !allowed.has(match[1]) || attributes.has(match[1])) return;
    let value: string = match[2];
    if (value[0] === '"') {
      try { value = JSON.parse(value); } catch { return; }
    }
    attributes.set(match[1], value);
    end = token.lastIndex;
  }
}

export const photoAttributeKeys = new Set(['width', 'height', 'placeholder', 'thumbnail', 'place', ...photoFields.map(([, key]) => key)]);

export function storedPhotoFields(attributes: Map<string, string>): PhotoAttributes {
  const short = (key: string) => attributes.get(key)?.trim().replace(/[\u0000-\u001f\u007f-\u009f]/g, '').slice(0, 120) || undefined;
  const photo: PhotoAttributes = { place: short('place') };
  for (const [field, key] of photoFields) photo[field] = short(key);
  return photo;
}

const line = (value: string) => value.replace(/[\r\n]/g, ' ').trim();
const brackets = (value: string) => line(value).replace(/[\\[\]]/g, '\\$&');
const title = (value: string) => line(value).replace(/[\\"]/g, '\\$&');
const attribute = (key: string, value?: string | null) => value?.trim() ? `${key}=${JSON.stringify(line(value))}` : '';

export function photoMarkdown(id: string, alt: string, caption: string, photo: PhotoAttributes) {
  const attrs = [attribute('place', photo.place), ...photoFields.map(([name, key]) => attribute(key, photo[name]))].filter(Boolean);
  return `![${brackets(alt)}](media:${id}${caption.trim() ? ` "${title(caption)}"` : ''})${attrs.length ? `{${attrs.join(' ')}}` : ''}`;
}

export function galleryMarkdown(photos: string[], heading = '', place = '') {
  return [`:::gallery${heading.trim() ? `[${brackets(heading)}]` : ''}${place.trim() ? `{${attribute('place', place)}}` : ''}`, ...photos, ':::'].join('\n');
}
