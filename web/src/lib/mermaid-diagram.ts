import { createMermaidEngine, type MermaidResult } from './mermaid-engine';
import { bindMermaidPan } from './mermaid-pan';
import { queueMermaidPreload } from './mermaid-preload';

class MermaidDiagram extends HTMLElement {
  private intersection?: IntersectionObserver;
  private preload?: IntersectionObserver;
  private cancelPreload?: () => void;
  private theme?: MutationObserver;
  private listeners?: AbortController;
  private engine?: ReturnType<typeof createMermaidEngine>;
  private viewport?: HTMLElement;
  private pan?: ReturnType<typeof bindMermaidPan>;
  private colors = '';
  private request = 0;
  private readyFrame = 0;

  connectedCallback() {
    const details = this.querySelector('details');
    this.listeners = new AbortController();
    if (details) {
      details.open = false;
      details.addEventListener('toggle', () => this.toggleAttribute('data-source-open', details.open), { signal: this.listeners.signal });
    }
    this.viewport = this.querySelector<HTMLElement>('.mermaid-viewport') ?? undefined;
    if (this.viewport) this.pan = bindMermaidPan(this, this.viewport);
    // Execute nearby engines ahead of scrolling, without rendering or measuring the drawing yet.
    this.preload = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting)) return;
      this.preload?.disconnect();
      this.cancelPreload = queueMermaidPreload(() => this.warm(), this.listeners!.signal);
    }, { rootMargin: '1000px' });
    this.preload.observe(this);
    this.intersection = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting)) return;
      this.intersection?.disconnect();
      this.preload?.disconnect(); this.cancelPreload?.();
      const dark = matchMedia('(prefers-color-scheme: dark)');
      dark.addEventListener('change', () => void this.draw(), { signal: this.listeners!.signal });
      this.theme = new MutationObserver(() => void this.draw());
      this.theme.observe(document.documentElement, { attributes: true, attributeFilter: ['data-appearance'] });
      void this.draw();
    }, { rootMargin: '200px' });
    this.intersection.observe(this);
  }

  disconnectedCallback() {
    this.intersection?.disconnect(); this.preload?.disconnect(); this.cancelPreload?.();
    this.theme?.disconnect(); this.listeners?.abort();
    this.engine = undefined;
    this.viewport?.removeAttribute('aria-busy');
    this.pan?.destroy(); this.pan = undefined;
    cancelAnimationFrame(this.readyFrame);
    this.colors = ''; this.request++;
    delete this.dataset.state; delete this.dataset.engine;
  }

  private async warm() {
    if (!this.viewport || !this.listeners || this.listeners.signal.aborted) throw new Error('Disconnected diagram');
    if (!this.engine) {
      this.dataset.engine = 'loading';
      this.engine = createMermaidEngine(this.viewport, this.listeners.signal, result => this.receive(result));
    }
    const engine = this.engine;
    try {
      const frame = await engine.ready;
      if (this.engine === engine) this.dataset.engine = 'ready';
      return frame;
    } catch (error) {
      if (this.engine === engine) { this.engine = undefined; delete this.dataset.engine; }
      throw error;
    }
  }

  private error() {
    const details = this.querySelector('details');
    this.engine?.destroy(); this.engine = undefined;
    delete this.dataset.engine;
    this.dataset.state = 'error'; this.pan?.refresh();
    this.viewport?.removeAttribute('aria-busy');
    if (details) {
      details.open = true;
      details.querySelector('summary')!.textContent = '图表未能显示 · 查看 Mermaid 源码';
    }
  }

  private receive(result: MermaidResult) {
    if (!this.isConnected || result.request !== this.request) return;
    if (result.type === 'mermaid-error') { this.error(); return; }
    const { width, height, request } = result;
    const frame = this.viewport?.querySelector('iframe');
    if (!frame || !this.viewport) return;
    if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) { this.error(); return; }
    frame.width = String(Math.ceil(width)); frame.height = String(Math.ceil(height));
    this.viewport.style.setProperty('--diagram-width', `${width}px`);
    this.viewport.style.setProperty('--diagram-aspect', `${width} / ${height}`);
    frame.style.aspectRatio = `${width} / ${height}`;
    this.viewport.removeAttribute('aria-busy');
    cancelAnimationFrame(this.readyFrame);
    this.readyFrame = requestAnimationFrame(() => {
      this.readyFrame = requestAnimationFrame(() => {
        if (this.isConnected && request === this.request) { this.dataset.state = 'ready'; this.pan?.refresh(); }
      });
    });
    this.querySelector('details summary')!.textContent = 'Mermaid 图表源码';
  }

  private async draw() {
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
      outline: token('--outline'), primary: token('--primary'), font: token('--font'),
    };
    const key = JSON.stringify(colors);
    if (key === this.colors) return;
    this.colors = key;
    const request = ++this.request;
    cancelAnimationFrame(this.readyFrame);
    this.dataset.state = 'loading'; this.pan?.refresh();
    this.viewport?.setAttribute('aria-busy', 'true');
    try {
      const frame = await this.warm();
      if (this.isConnected && request === this.request)
        frame.contentWindow?.postMessage({ type: 'draw-mermaid', source, colors, request }, '*');
    } catch { if (this.isConnected && request === this.request) this.error(); }
  }
}

if (!customElements.get('mermaid-diagram')) customElements.define('mermaid-diagram', MermaidDiagram);
