import { enhanceDisclosure } from './disclosure';

/** Native details remain readable without JS; new previews connect automatically. */
class AnimatedDisclosure extends HTMLElement {
  private cleanup?: () => void;
  connectedCallback() {
    this.cleanup?.();
    const details = this.parentElement;
    if (!(details instanceof HTMLDetailsElement) || !details.querySelector(':scope > summary')) return;
    this.cleanup = enhanceDisclosure(details, this, this.matches('markdown-disclosure') ? 'prose-expand' : 'panel-expand').destroy;
  }
  disconnectedCallback() { this.cleanup?.(); }
}

class MarkdownDisclosure extends AnimatedDisclosure {}
if (!customElements.get('markdown-disclosure')) customElements.define('markdown-disclosure', MarkdownDisclosure);
if (!customElements.get('animated-disclosure')) customElements.define('animated-disclosure', AnimatedDisclosure);
