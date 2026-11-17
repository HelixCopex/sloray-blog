import { motionDuration } from './motion-tokens';

/** A one-line counter: forward chapters enter from below, previous ones from above. */
export function enhanceTocLabel(current: HTMLElement, enabled: () => boolean) {
  const label = current.querySelector<HTMLElement>('[data-current-label]')!;
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let animations: Animation[] = [];
  let ghost: HTMLElement | undefined;
  const stop = () => { animations.forEach(animation => animation.cancel()); animations = []; ghost?.remove(); ghost = undefined; };
  const set = (text: string, direction: number) => {
    if (label.textContent === text) return;
    if (reduced.matches || !enabled() || !current.checkVisibility()) {
      stop(); label.textContent = text; return;
    }
    const paint = getComputedStyle(label);
    const before = { transform: paint.transform, opacity: paint.opacity };
    const previous = label.textContent;
    stop(); label.textContent = text;
    const height = current.clientHeight, sign = direction < 0 ? -1 : 1;
    ghost = document.createElement('span'); ghost.className = 'toc-current-ghost';
    ghost.textContent = previous; ghost.setAttribute('aria-hidden', 'true'); current.append(ghost);
    const style = getComputedStyle(current);
    const timing = { duration: motionDuration(style, '--md-duration-medium-1'), easing: style.getPropertyValue('--md-easing-standard').trim(), fill: 'both' as const };
    animations = [
      ghost.animate([before, { transform: `translateY(${-sign * height}px)`, opacity: 0 }], { ...timing, id: 'toc-counter-away' }),
      label.animate([{ transform: `translateY(${sign * height}px)`, opacity: 0 }, { transform: 'none', opacity: 1 }], { ...timing, id: 'toc-counter-arrive' }),
    ];
    const running = animations;
    animations[1].onfinish = () => { if (animations === running) stop(); };
  };
  reduced.addEventListener('change', stop);
  return { set, destroy: () => { stop(); reduced.removeEventListener('change', stop); } };
}
