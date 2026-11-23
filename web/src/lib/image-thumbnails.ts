export const thumbnailEdge = 640;
export const thumbnailTokenLimit = 32_768;

export function exceeds4k(width: number, height: number) {
  return Math.max(width, height) > 3840;
}

export function thumbnailSize(width: number, height: number, edge = thumbnailEdge) {
  const scale = Math.min(1, edge / Math.max(width, height));
  return { width: Math.max(1, Math.round(width * scale)), height: Math.max(1, Math.round(height * scale)) };
}

function smallWebp(data: string) {
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(data)) return false;
  const binary = atob(data);
  if (binary.slice(0, 4) !== 'RIFF' || binary.slice(8, 12) !== 'WEBP') return false;
  const byte = (i: number) => binary.charCodeAt(i);
  let width: number, height: number;
  switch (binary.slice(12, 16)) {
    case 'VP8 ':
      if (binary.slice(23, 26) !== '\x9d\x01\x2a') return false;
      width = byte(26) + (byte(27) & 63) * 256;
      height = byte(28) + (byte(29) & 63) * 256;
      break;
    case 'VP8L':
      if (byte(20) !== 47) return false;
      width = 1 + byte(21) + (byte(22) & 63) * 256;
      height = 1 + (byte(22) >> 6) + byte(23) * 4 + (byte(24) & 15) * 1024;
      break;
    case 'VP8X':
      if (byte(20) & 2) return false; // Animated WebP is never an inline thumbnail.
      width = 1 + byte(24) + byte(25) * 256 + byte(26) * 65536;
      height = 1 + byte(27) + byte(28) * 256 + byte(29) * 65536;
      break;
    default: return false;
  }
  return width >= 1 && height >= 1 && Math.max(width, height) <= thumbnailEdge;
}

/** A small inline WebP, a root-relative URL, or a URL encoded with encodeURIComponent. */
export function thumbnailSource(token: string) {
  if (!token || token.length > thumbnailTokenLimit) return;
  try {
    if (token.startsWith('webp:')) {
      const data = token.slice(5);
      if (smallWebp(data)) return `data:image/webp;base64,${data}`;
      return;
    }
    const url = decodeURIComponent(token);
    if (url.length > 2048 || /[\u0000-\u0020\u007f\\]/u.test(url)) return;
    if (/^\/(?!\/)/.test(url)) return url;
    const absolute = new URL(url);
    if ((absolute.protocol === 'http:' || absolute.protocol === 'https:') && !absolute.username && !absolute.password) return absolute.href;
  } catch { /* Invalid URLs and malformed base64 are ignored. */ }
}

export function gradientThumbnail(width: number, height: number) {
  const size = thumbnailSize(width, height);
  return 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${size.width}" height="${size.height}"/>`);
}
