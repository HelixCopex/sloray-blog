/** Move one background between headings, including interrupted jumps and wrapped labels. */
export function enhanceTocIndicator(nav: HTMLElement) {
  const marker = document.createElement('span');
  marker.className = 'toc-indicator';
  marker.setAttribute('aria-hidden', 'true');
  marker.hidden = true;
  nav.prepend(marker);
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let motion: Animation | undefined;
  let destination: { left: number; top: number; width: number; height: number } | undefined;
  const stop = () => { motion?.cancel(); motion = undefined; };
  const moveTo = (link: HTMLAnchorElement, animate = true) => {
    if (!link.checkVisibility()) {
      stop(); destination = undefined; marker.hidden = true; delete nav.dataset.tocIndicator;
      return;
    }
    const target = link.getBoundingClientRect();
    const viewport = nav.getBoundingClientRect();
    const geometry = {
      left: target.left - viewport.left + nav.scrollLeft - nav.clientLeft,
      top: target.top - viewport.top + nav.scrollTop - nav.clientTop,
      width: target.width, height: target.height,
    };
    // Scroll events keep arriving during the move. Preserve its timeline unless
    // the destination actually changes (heading, width, font size or disclosure).
    if (destination && Object.entries(geometry).every(([key, value]) => Math.abs(destination![key as keyof typeof geometry] - value) < .5)) return;
    const before = marker.hidden ? undefined : marker.getBoundingClientRect();
    stop();
    destination = geometry;
    for (const [key, value] of Object.entries(geometry)) marker.style.setProperty(key, `${value}px`);
    marker.hidden = false;
    nav.dataset.tocIndicator = 'true';
    if (!animate || reduced.matches || !before) return;
    // Animate the painted rectangle so a second jump continues from the current frame.
    motion = marker.animate([
      { translate: `${before.left - target.left}px ${before.top - target.top}px`, width: `${before.width}px`, height: `${before.height}px` },
      { translate: '0px 0px', width: `${target.width}px`, height: `${target.height}px` },
    ], { duration: 250, easing: getComputedStyle(nav).getPropertyValue('--md-easing-standard').trim(), id: 'toc-highlight' });
    motion.onfinish = stop;
  };
  reduced.addEventListener('change', stop);
  return {
    moveTo,
    destroy: () => { stop(); reduced.removeEventListener('change', stop); marker.remove(); delete nav.dataset.tocIndicator; },
  };
}
