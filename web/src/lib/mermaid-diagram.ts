import libraryUrl from '@mermaid-js/tiny/dist/mermaid.tiny.js?url&no-inline';
import licenseUrl from '@mermaid-js/tiny/LICENSE?url&no-inline';
import frameScript from './mermaid-frame.js?raw';
import { bindMermaidPan } from './mermaid-pan';

let library: Promise<Blob> | undefined;

function loadLibrary() {
  // Fetch from the page's origin. The sandbox has an opaque origin even in local development.
  return library ??= fetch(libraryUrl, { mode: 'same-origin' }).then(async response => {
    if (!response.ok) throw new Error('Mermaid unavailable');
    const bytes = await response.blob();
    return bytes.slice(0, bytes.size, 'text/javascript');
  }).catch(error => {
    library = undefined;
    throw error;
  });
}

function frameDocument() {
  const nonce = Array.from(crypto.getRandomValues(new Uint8Array(16)), n => n.toString(16).padStart(2, '0')).join('');
  // Only the two application scripts receive a nonce. Author text enters separately by postMessage.
  return `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'nonce-${nonce}'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'">
    <title>Mermaid 图表</title><link rel="license" href="${licenseUrl}"><link rel="license" href="/licenses/mermaid-third-party.txt"><style>html,body,#drawing{margin:0;width:100%;height:100%;background:transparent}html,body{overflow:hidden}#drawing>svg{display:block;width:100%;height:100%;max-width:none!important}</style>
    </head><body><div id="drawing"></div><script nonce="${nonce}">${frameScript}</script></body></html>`;
}

class MermaidDiagram extends HTMLElement {
  private intersection?: IntersectionObserver;
  private theme?: MutationObserver;
  private listeners?: AbortController;
  private rendering?: AbortController;
  private viewport?: HTMLElement;
  private pan?: ReturnType<typeof bindMermaidPan>;
  private colors = '';

  connectedCallback() {
    const details = this.querySelector('details');
    this.listeners = new AbortController();
    if (details) {
      details.open = false;
      details.addEventListener('toggle', () => this.toggleAttribute('data-source-open', details.open), { signal: this.listeners.signal });
    }
    this.viewport = this.querySelector<HTMLElement>('.mermaid-viewport') ?? undefined;
    if (this.viewport) this.pan = bindMermaidPan(this, this.viewport);
    this.intersection = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting)) return;
      this.intersection?.disconnect();
      const dark = matchMedia('(prefers-color-scheme: dark)');
      dark.addEventListener('change', () => this.draw(), { signal: this.listeners!.signal });
      this.theme = new MutationObserver(() => this.draw());
      this.theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-appearance'] });
      this.draw();
    }, { rootMargin: '200px' });
    this.intersection.observe(this);
  }

  disconnectedCallback() {
    this.intersection?.disconnect();
    this.theme?.disconnect();
    this.listeners?.abort();
    this.rendering?.abort();
    this.pan?.destroy(); this.pan = undefined;
    this.viewport?.querySelector('iframe')?.remove();
    this.colors = '';
    delete this.dataset.state;
  }

  private draw() {
    const details = this.querySelector('details');
    const source = details?.querySelector('pre > code')?.textContent;
    if (!details || source == null) return;
    const style = getComputedStyle(this);
    const token = (name: string) => style.getPropertyValue(name).trim();
    const colors = {
      dark: document.documentElement.dataset.appearance === 'dark' ||
        (!document.documentElement.dataset.appearance && matchMedia('(prefers-color-scheme: dark)').matches),
      surface: token('--surface-container'), container: token('--primary-container'),
      text: token('--on-surface'), onContainer: token('--on-primary-container'),
      outline: token('--outline'), primary: token('--primary'),
      font: token('--font'),
    };
    const key = JSON.stringify(colors);
    if (key === this.colors) return;
    this.colors = key;

    this.rendering?.abort();
    this.dataset.state = 'loading';
    this.pan?.refresh();
    const viewport = this.viewport;
    if (!viewport) return;
    viewport.setAttribute('aria-busy', 'true');
    viewport.querySelector('iframe')?.remove();
    const frame = document.createElement('iframe');
    frame.title = 'Mermaid 图表';
    frame.setAttribute('sandbox', 'allow-scripts');
    frame.referrerPolicy = 'no-referrer';
    frame.tabIndex = -1;
    const controller = new AbortController();
    this.rendering = controller;
    const error = () => {
      controller.abort();
      this.dataset.state = 'error';
      this.pan?.refresh();
      viewport.removeAttribute('aria-busy');
      frame.remove();
      details.open = true;
      details.querySelector('summary')!.textContent = '图表未能显示 · 查看 Mermaid 源码';
    };
    frame.addEventListener('load', async () => {
      try {
        const library = await loadLibrary();
        if (!controller.signal.aborted) frame.contentWindow?.postMessage({ type: 'draw-mermaid', source, colors, library }, '*');
      } catch {
        if (!controller.signal.aborted) error();
      }
    }, { once: true, signal: controller.signal });
    window.addEventListener('message', event => {
      if (event.source !== frame.contentWindow || !this.isConnected) return;
      if (event.data?.type === 'mermaid-error') return error();
      if (event.data?.type !== 'mermaid-ready') return;
      const { width, height } = event.data;
      if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return error();
      frame.width = String(Math.ceil(width));
      frame.height = String(Math.ceil(height));
      viewport.style.setProperty('--diagram-width', `${width}px`);
      viewport.style.setProperty('--diagram-aspect', `${width} / ${height}`);
      frame.style.aspectRatio = `${width} / ${height}`;
      viewport.removeAttribute('aria-busy');
      requestAnimationFrame(() => requestAnimationFrame(() => {
        if (this.isConnected && this.rendering === controller) {
          this.dataset.state = 'ready';
          this.pan?.refresh();
        }
      }));
      details.querySelector('summary')!.textContent = 'Mermaid 图表源码';
      controller.abort();
    }, { signal: controller.signal });
    frame.srcdoc = frameDocument();
    viewport.append(frame);
  }
}

if (!customElements.get('mermaid-diagram')) customElements.define('mermaid-diagram', MermaidDiagram);
