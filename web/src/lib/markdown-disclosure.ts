import { enhanceDisclosure } from './disclosure';

/** Native details remain readable without JS; new previews connect automatically. */
class MarkdownDisclosure extends HTMLElement {
  private cleanup?: () => void;
  connectedCallback() {
    this.cleanup?.();
    const details = this.parentElement;
    if (!(details instanceof HTMLDetailsElement) || !details.querySelector(':scope > summary')) return;
    this.cleanup = enhanceDisclosure(details, this, 'prose-expand').destroy;
  }
  disconnectedCallback() { this.cleanup?.(); }
}

if (!customElements.get('markdown-disclosure')) customElements.define('markdown-disclosure', MarkdownDisclosure);
