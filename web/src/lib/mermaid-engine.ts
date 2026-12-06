import libraryUrl from '@mermaid-js/tiny/dist/mermaid.tiny.js?url&no-inline';
import licenseUrl from '@mermaid-js/tiny/LICENSE?url&no-inline';
import frameScript from './mermaid-frame.js?raw';
import { embeddedLatinFont } from './embedded-latin-font';

let library: Promise<Blob> | undefined;
function loadLibrary() {
  // Share downloaded bytes; execution remains isolated inside each opaque-origin frame.
  return library ??= fetch(libraryUrl, { mode: 'same-origin' }).then(async response => {
    if (!response.ok) throw new Error('Mermaid unavailable');
    const bytes = await response.blob();
    return bytes.slice(0, bytes.size, 'text/javascript');
  }).catch(error => { library = undefined; throw error; });
}

/**
 * Start the engine download before a diagram reaches the viewport.
 *
 * The bundle is ~730 kB compressed, so on a slow link the reader can stare at
 * the blurred placeholder for many seconds if the request only starts at the
 * intersection callback. Fetching during initial reading hides the transfer
 * behind time the reader spends on the text, and later diagrams reuse it.
 */
export function prefetchMermaidEngine() {
  if (document.querySelector('mermaid-diagram')) void loadLibrary().catch(() => {});
}

function frameDocument() {
  const nonce = Array.from(crypto.getRandomValues(new Uint8Array(16)), n => n.toString(16).padStart(2, '0')).join('');
  // Author text enters separately by postMessage; only application scripts receive a nonce.
  return `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'nonce-${nonce}'; style-src 'unsafe-inline'; font-src data:; img-src data:; base-uri 'none'; form-action 'none'">
    <title>Mermaid 图表</title><link rel="license" href="${licenseUrl}"><link rel="license" href="/licenses/mermaid-third-party.txt"><style>html,body,#drawing{margin:0;width:100%;height:100%;background:transparent}html,body{overflow:hidden}#drawing>svg{display:block;width:100%;height:100%;max-width:none!important}</style>
    </head><body><div id="drawing"></div><script nonce="${nonce}">${frameScript}</script></body></html>`;
}

export type MermaidResult = { type: string; request: number; width: number; height: number };

export function mermaidColors(host: Element) {
  const style = getComputedStyle(host);
  const token = (name: string) => style.getPropertyValue(name).trim();
  return {
    dark: document.documentElement.dataset.appearance === 'dark' ||
      (!document.documentElement.dataset.appearance && matchMedia('(prefers-color-scheme: dark)').matches),
    surface: token('--surface-container'), container: token('--primary-container'),
    text: token('--on-surface'), onContainer: token('--on-primary-container'),
    outline: token('--outline'), primary: token('--primary'), font: token('--font'),
  };
}

export function createMermaidEngine(viewport: HTMLElement, signal: AbortSignal, receive: (result: MermaidResult) => void) {
  const frame = document.createElement('iframe');
  frame.title = 'Mermaid 图表';
  frame.setAttribute('sandbox', 'allow-scripts');
  frame.referrerPolicy = 'no-referrer';
  frame.tabIndex = -1;
  const controller = new AbortController();
  let fail: (error: Error) => void;
  let timer: ReturnType<typeof setTimeout>;
  const destroy = () => {
    controller.abort(); clearTimeout(timer); frame.remove();
    signal.removeEventListener('abort', destroy);
    fail(new Error('Mermaid engine stopped'));
  };
  const ready = new Promise<HTMLIFrameElement>((resolve, reject) => {
    fail = reject;
    const error = (reason: unknown) => { reject(reason); destroy(); };
    // Release a stalled preload queue even if a blocked frame never acknowledges its script.
    timer = setTimeout(() => error(new Error('Mermaid engine timed out')), 20000);
    frame.addEventListener('load', async () => {
      try {
        const [bytes, fontCss] = await Promise.all([loadLibrary(), embeddedLatinFont()]);
        if (!controller.signal.aborted) frame.contentWindow?.postMessage({ type: 'preload-mermaid', library: bytes, fontCss }, '*');
      } catch (reason) { if (!controller.signal.aborted) error(reason); }
    }, { once: true, signal: controller.signal });
    window.addEventListener('message', event => {
      if (event.source !== frame.contentWindow) return;
      if (event.data?.type === 'mermaid-engine-ready') { clearTimeout(timer); resolve(frame); }
      else if (event.data?.type === 'mermaid-engine-error') error(new Error('Mermaid engine failed'));
      else if (event.data?.type === 'mermaid-ready' || event.data?.type === 'mermaid-error') receive(event.data);
    }, { signal: controller.signal });
  });
  signal.addEventListener('abort', destroy, { once: true });
  if (signal.aborted) destroy();
  else { frame.srcdoc = frameDocument(); viewport.append(frame); }
  return { ready, destroy };
}
