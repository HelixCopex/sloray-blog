import { createImageError, type ImageError } from './image-error';

/** Keep the placeholder until the current image is fully decoded. */
class FocusImage extends HTMLElement {
  private controller?: AbortController;
  private observer?: MutationObserver;
  private generation = 0;
  private frame = 0;
  private source?: string;
  private notice?: HTMLElement;

  connectedMoveCallback() {}

  private get settled() { return this.dataset.state === 'ready' || this.dataset.state === 'preview-error'; }

  connectedCallback() {
    const img = this.querySelector('img');
    if (!img) return;
    this.controller = new AbortController();
    const { signal } = this.controller;
    img.addEventListener('load', () => void this.reveal(img), { signal });
    img.addEventListener('error', () => this.fail(img, 'IMG_LOAD_FAILED'), { signal });
    this.observer = new MutationObserver(() => this.sync(img));
    this.observer.observe(img, { attributes: true, attributeFilter: ['src', 'srcset', 'sizes', 'width', 'height'] });
    this.sync(img, true);
  }

  private sync(img: HTMLImageElement, reconnect = false) {
    const width = Number(img.getAttribute('width'));
    const height = Number(img.getAttribute('height'));
    if (width > 0 && height > 0) {
      this.style.setProperty('--image-aspect', `${width}/${height}`);
      this.style.setProperty('--image-width', `${width}px`);
    } else {
      this.style.removeProperty('--image-aspect');
      this.style.removeProperty('--image-width');
    }

    const source = JSON.stringify([img.getAttribute('src'), img.srcset, img.sizes]);
    const changed = source !== this.source;
    if (!changed && (!reconnect || this.settled && img.complete && img.naturalWidth)) return;
    // A pending replacement can leave the previous resource painted on the same img.
    const replacing = this.dataset.state === 'replacing' || changed && this.source !== undefined && img.naturalWidth > 0;
    this.source = source;
    const generation = ++this.generation;
    cancelAnimationFrame(this.frame);
    this.setLoading(replacing ? 'replacing' : 'loading');
    // Let the browser select the new request before inspecting cached results.
    queueMicrotask(() => {
      if (generation !== this.generation || !img.complete) return;
      if (img.naturalWidth) void this.reveal(img);
      else if (img.hasAttribute('src') || img.srcset) this.fail(img, 'IMG_LOAD_FAILED');
    });
  }

  private setLoading(state: 'replacing' | 'loading') {
    this.notice?.remove();
    this.notice = undefined;
    this.dataset.state = state;
  }

  private async reveal(img: HTMLImageElement) {
    const generation = ++this.generation;
    const source = img.currentSrc;
    cancelAnimationFrame(this.frame);
    if (!this.settled) this.setLoading('loading');
    const current = () => generation === this.generation && this.isConnected && img.complete && img.currentSrc === source;
    try {
      await img.decode();
    } catch {
      if (current()) this.fail(img, 'IMG_DECODE_FAILED');
      return;
    }
    if (!current() || this.settled) return;
    // Establish the blurred image style before changing the filter, even on a cache hit.
    this.frame = requestAnimationFrame(() => {
      this.frame = requestAnimationFrame(() => {
        if (!current()) return;
        if (img.dataset.thumbnailError) {
          this.dataset.state = 'preview-error';
          this.notice = createImageError(img, img.dataset.thumbnailError === 'missing' ? 'IMG_THUMBNAIL_MISSING' : 'IMG_THUMBNAIL_LOAD_FAILED');
          this.append(this.notice);
        } else this.dataset.state = 'ready';
      });
    });
  }

  private fail(img: HTMLImageElement, code: ImageError) {
    if (this.dataset.state === 'error' || (!img.hasAttribute('src') && !img.srcset)) return;
    if (img.dataset.fallbackPreview && !img.hasAttribute('data-image-preview')) {
      img.dataset.imagePreview = '';
      img.dataset.thumbnailError = 'load';
      img.src = img.dataset.fallbackPreview;
      return;
    }
    this.generation++;
    cancelAnimationFrame(this.frame);
    this.dataset.state = 'error';
    if (this.classList.contains('dock-favicon-frame')) return; // The Dock already has a home icon fallback.

    this.notice = createImageError(img, code);
    this.append(this.notice);
  }

  disconnectedCallback() {
    this.generation++;
    cancelAnimationFrame(this.frame);
    this.controller?.abort();
    this.observer?.disconnect();
  }
}
if (!customElements.get('focus-image')) customElements.define('focus-image', FocusImage);
