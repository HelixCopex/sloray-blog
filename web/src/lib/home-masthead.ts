/** Drives scroll-linked wallpaper blur fallback and resilient author avatar rendering. */
class HomeMasthead extends HTMLElement {
  private controller?: AbortController;

  connectedCallback() {
    this.controller?.abort();
    this.controller = new AbortController();
    const { signal } = this.controller;

    const img = this.querySelector<HTMLImageElement>('.home-masthead-avatar img');
    if (img) {
      const drop = () => img.remove();
      if (img.complete && img.naturalWidth === 0) drop();
      else img.addEventListener('error', drop, { once: true, signal });
    }

    if (!this.hasAttribute('data-has-wallpaper')) return;

    const reduced = matchMedia('(prefers-reduced-motion: reduce)');
    let frame = 0;
    const sync = () => {
      frame = 0;
      const height = this.getBoundingClientRect().height;
      const range = Math.max(180, Math.min(300, Math.round(height * .92)));
      const progress = reduced.matches ? 0 : Math.min(1, Math.max(0, window.scrollY / range));
      this.style.setProperty('--masthead-progress', progress.toFixed(4));
      this.style.setProperty('--masthead-range', `${range}px`);
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(sync);
    };

    sync();
    window.addEventListener('scroll', schedule, { passive: true, signal });
    window.addEventListener('resize', schedule, { passive: true, signal });
    reduced.addEventListener('change', schedule, { signal });
    signal.addEventListener('abort', () => { if (frame) cancelAnimationFrame(frame); }, { once: true });
  }

  disconnectedCallback() {
    this.controller?.abort();
  }
}

if (!customElements.get('home-masthead')) customElements.define('home-masthead', HomeMasthead);
