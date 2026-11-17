class ReadingProgress extends HTMLElement {
  private cleanup?: () => void;
  connectedCallback() {
    const article = this.closest('article');
    const prose = article?.querySelector<HTMLElement>('.prose'); if (!article || !prose) return;
    const controller = new AbortController(), { signal } = controller;
    const progress = this.querySelector<HTMLProgressElement>('progress')!;
    // Resolve exact block heights before the first content scroll, selection or keyboard jump.
    // Anchored entries and restored scroll positions need their full geometry immediately.
    const revealEvents = ['wheel', 'pointerdown', 'keydown', 'scroll'] as const;
    const reveal = (event?: Event) => {
      // The overlay has its own scrolling and keyboard controls. Opening it
      // must not replace estimated chapter heights with the complete layout.
      if (event?.target instanceof Element && event.target.closest('reading-toc')) return;
      article.removeAttribute('data-defer-prose');
      for (const type of revealEvents) window.removeEventListener(type, reveal, true);
    };
    const navigation = performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming | undefined;
    if (location.hash || navigation?.type === 'back_forward' || navigation?.type === 'reload') reveal();
    else {
      for (const event of revealEvents)
        window.addEventListener(event, reveal, { capture: true, passive: true, signal });
    }
    let frame = 0;
    const update = () => { progress.value = Math.max(0, Math.min(100, (-prose.getBoundingClientRect().top) / Math.max(1, prose.offsetHeight - innerHeight) * 100)); };
    const queue = () => { if (!frame) frame = requestAnimationFrame(() => { frame = 0; update(); }); };
    window.addEventListener('scroll', queue, { passive: true, signal }); window.addEventListener('resize', queue, { signal });
    const observer = new ResizeObserver(queue); observer.observe(prose);
    this.cleanup = () => { controller.abort(); observer.disconnect(); cancelAnimationFrame(frame); };
  }
  disconnectedCallback() { this.cleanup?.(); }
}
if (!customElements.get('reading-progress')) customElements.define('reading-progress', ReadingProgress);
