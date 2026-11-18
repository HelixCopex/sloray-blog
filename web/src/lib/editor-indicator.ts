import { motionDuration } from './motion-tokens';

export function bindEditorIndicator(preview: HTMLElement, signal: AbortSignal) {
  const overlay = document.createElement('div');
  overlay.className = 'editor-block-layer';
  overlay.setAttribute('aria-hidden', 'true');
  const marker = document.createElement('span');
  marker.className = 'editor-block-indicator';
  marker.hidden = true;
  overlay.append(marker);
  preview.after(overlay);
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let animation: Animation | undefined;
  let destination: ReturnType<typeof geometry> | undefined;

  const syncOffset = () => {
    marker.style.translate = `${-preview.scrollLeft}px ${-preview.scrollTop}px`;
  };
  function geometry(rect: DOMRect, origin: DOMRect) {
    return {
      top: rect.top - origin.top + preview.scrollTop,
      left: rect.left - origin.left + preview.scrollLeft,
      width: rect.width,
      height: rect.height,
    };
  }
  const css = (rect: ReturnType<typeof geometry>) => ({
    top: rect.top + 'px', left: rect.left + 'px', width: rect.width + 'px', height: rect.height + 'px',
  });
  function clear() { animation?.cancel(); animation = undefined; }

  preview.addEventListener('scroll', syncOffset, { passive: true, signal });
  reduced.addEventListener('change', clear, { signal });
  signal.addEventListener('abort', () => { clear(); overlay.remove(); }, { once: true });

  return (block?: HTMLElement) => {
    if (!block) {
      clear();
      marker.hidden = true;
      destination = undefined;
      return;
    }
    syncOffset();
    const origin = overlay.getBoundingClientRect();
    const next = geometry(block.getBoundingClientRect(), origin);
    if (destination && Math.abs(next.top - destination.top) < .5 && Math.abs(next.left - destination.left) < .5
      && Math.abs(next.width - destination.width) < .5 && Math.abs(next.height - destination.height) < .5) return;
    const before = marker.hidden ? undefined : geometry(marker.getBoundingClientRect(), origin);
    clear();
    destination = next;
    Object.assign(marker.style, css(next));
    marker.hidden = false;
    if (!before || reduced.matches) return;
    const style = getComputedStyle(marker);
    animation = marker.animate([css(before), css(next)], {
      id: 'editor-block-move',
      duration: motionDuration(style, '--md-duration-medium-1'),
      easing: style.getPropertyValue('--md-easing-standard').trim(),
    });
    animation.onfinish = clear;
  };
}
