import fontUrl from '../assets/plus-jakarta-sans-latin.woff2?url&no-inline';
import face from '../styles/latin-font.css?raw';
import numFontUrl from '../assets/google-sans-num.woff2?url&no-inline';
import numFace from '../styles/num-font.css?raw';

let embedded: Promise<string> | undefined;

async function inlineFont(url: string, css: string, token: string) {
  const response = await fetch(url, { mode: 'same-origin', signal: AbortSignal.timeout(2500) });
  if (!response.ok) throw new Error('Font unavailable');
  const font = await response.blob();
  const dataUrl = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(font);
  });
  return css.replace(token, dataUrl);
}

// Sandboxed frames can reuse the parent's cached fonts without opening network access.
async function embedFace() {
  const [latin, numeric] = await Promise.all([
    inlineFont(fontUrl, face, '../assets/plus-jakarta-sans-latin.woff2'),
    inlineFont(numFontUrl, numFace, '../assets/google-sans-num.woff2').catch(() => ''),
  ]);
  return latin + numeric;
}

export function embeddedLatinFont() {
  return embedded ??= embedFace().catch(() => { embedded = undefined; return ''; });
}
