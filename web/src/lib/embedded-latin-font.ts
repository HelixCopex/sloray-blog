import fontUrl from '../assets/plus-jakarta-sans-latin.woff2?url&no-inline';
import face from '../styles/latin-font.css?raw';

let embedded: Promise<string> | undefined;

// Sandboxed frames can reuse the parent's cached font without opening network access.
async function embedFace() {
  const response = await fetch(fontUrl, { mode: 'same-origin', signal: AbortSignal.timeout(2500) });
  if (!response.ok) throw new Error('Font unavailable');
  const font = await response.blob();
  const dataUrl = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(font);
  });
  return face.replace('../assets/plus-jakarta-sans-latin.woff2', dataUrl);
}

export function embeddedLatinFont() {
  return embedded ??= embedFace().catch(() => { embedded = undefined; return ''; });
}
