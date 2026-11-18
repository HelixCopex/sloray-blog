import { notify } from './toast';
import { bindArticleScrollbar } from './overlay-scrollbar';

class SourceCopy extends HTMLElement {
  private controller?: AbortController;
  connectedCallback() {
    this.controller?.abort();
    this.controller = new AbortController();
    this.querySelector(':scope > .source-copy-button')?.remove();
    const kind = this.dataset.kind;
    const label = kind === 'mermaid' ? 'Mermaid 源代码' : kind === 'math' ? '公式 LaTeX' : '代码';
    const button = document.createElement('button');
    button.type = 'button'; button.className = 'source-copy-button icon-button text';
    button.title = `复制${label}`; button.setAttribute('aria-label', button.title);
    button.innerHTML = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><use href="#mi-code_xml" /></svg>';
    button.addEventListener('click', async () => {
      const source = kind === 'mermaid' ? this.closest('mermaid-diagram')?.querySelector('.mermaid-source code')
        : kind === 'math' ? this.querySelector('annotation[encoding="application/x-tex"]') : this.querySelector('pre > code');
      if (source?.textContent == null) { notify('未找到可复制的源代码。', 'error'); return; }
      try {
        await navigator.clipboard.writeText(source.textContent);
        notify(`${label}已复制。`, 'success');
      } catch { notify('复制失败，请检查浏览器的剪贴板权限。', 'error'); }
    }, { signal: this.controller.signal });
    this.append(button);
    const viewport = this.querySelector<HTMLElement>(':scope > [data-horizontal-scrollport]');
    if (viewport) bindArticleScrollbar(viewport, this.controller.signal);
  }
  disconnectedCallback() { this.controller?.abort(); }
}
if (!customElements.get('source-copy')) customElements.define('source-copy', SourceCopy);
