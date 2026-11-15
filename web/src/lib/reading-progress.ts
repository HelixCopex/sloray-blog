class ReadingProgress extends HTMLElement {
  private cleanup?: () => void;
  connectedCallback() {
    const article = this.closest('article');
    const prose = article?.querySelector<HTMLElement>('.prose'); if (!article || !prose) return;
    const controller = new AbortController(), { signal } = controller;
    const progress = this.querySelector<HTMLProgressElement>('progress')!;
    // Resolve exact block heights before the first scroll, selection or keyboard jump.
    // Anchored entries and restored scroll positions need their full geometry immediately.
    const reveal = () => article.removeAttribute('data-defer-prose');
    const navigation = performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming | undefined;
    if (location.hash || navigation?.type === 'back_forward' || navigation?.type === 'reload') reveal();
    else {
      for (const event of ['wheel', 'pointerdown', 'keydown', 'scroll'])
        window.addEventListener(event, reveal, { once: true, capture: true, passive: true, signal });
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
