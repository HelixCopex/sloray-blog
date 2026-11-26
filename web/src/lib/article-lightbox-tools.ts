import { dockItemDuration, dockItemEnterFrames, dockItemExitFrames, dockItemExitTiming } from './motion-tokens';

export function bindLightboxToolMotion(tools: HTMLElement, reduced: MediaQueryList) {
  let motion: Animation | undefined;
  let ghost: HTMLElement | undefined;
  const stop = () => { motion?.cancel(); motion = undefined; };
  const removeGhost = () => { ghost?.remove(); ghost = undefined; };

  function appear() {
    stop(); removeGhost(); tools.inert = false;
    if (reduced.matches) return;
    const easing = getComputedStyle(tools).getPropertyValue('--md-easing-standard').trim();
    motion = tools.animate(dockItemEnterFrames(), { duration: dockItemDuration, easing, fill: 'both', id: 'dock-item-enter' });
  }

  function disappear(detach: boolean) {
    tools.inert = true;
    const style = getComputedStyle(tools);
    const opacity = Number(style.opacity), filter = style.filter === 'none' ? 'blur(0px)' : style.filter;
    const transform = style.transform;
    const bounds = detach ? tools.getBoundingClientRect() : undefined;
    const timing = dockItemExitTiming(style);
    stop(); removeGhost();
    if (reduced.matches || !opacity) return;

    const frames = dockItemExitFrames(opacity, filter);
    if (!bounds) {
      motion = tools.animate(frames.map(frame => ({ ...frame, transform })), timing);
      return;
    }
    // An interrupted lightbox releases the page immediately. Only the inert controls finish fading.
    const copy = tools.cloneNode(true) as HTMLElement;
    ghost = copy;
    copy.dataset.lightboxToolsExit = '';
    copy.setAttribute('aria-hidden', 'true');
    copy.querySelector('[autofocus]')?.removeAttribute('autofocus');
    Object.assign(copy.style, { left: `${bounds.left}px`, top: `${bounds.top}px` });
    document.body.append(copy);
    copy.animate(frames, timing).finished.finally(() => {
      copy.remove();
      if (ghost === copy) ghost = undefined;
    }).catch(() => {});
  }

  return { appear, disappear, stop, destroy() { stop(); removeGhost(); } };
}
