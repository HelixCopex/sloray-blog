/** Morph only the persistent, empty surface; layout and text keep their natural dimensions. */
let motion: { element: HTMLElement; animation: Animation; stop: () => void; target: DOMRect } | undefined;

export function clearSurface() {
  if (!motion) return;
  const current = motion;
  motion = undefined;
  current.stop();
  current.animation.cancel();
  delete current.element.dataset.morphing;
}

export function captureSurface() {
  const rect = document.getElementById('page-surface')?.getBoundingClientRect();
  // Read the displayed geometry before cancelling an interrupted morph.
  clearSurface();
  return rect;
}

export function morphSurface(from: DOMRect | undefined) {
  const surface = document.getElementById('page-surface');
  const parent = surface?.parentElement;
  if (!from || !surface || !parent) return;
  const element = surface, main = parent;
  const style = getComputedStyle(document.documentElement);
  const token = style.getPropertyValue('--md-duration-short-4').trim();
  const duration = parseFloat(token) * (token.endsWith('ms') ? 1 : 1000);
  const easing = style.getPropertyValue('--md-easing-standard').trim();
  const frame = (rect: DOMRect) => ({left:`${rect.x}px`,top:`${rect.y}px`,width:`${rect.width}px`,height:`${rect.height}px`});
  const retarget = () => {
    const current = motion;
    if (!current || current.element !== element) return;
    const target = main.getBoundingClientRect();
    if ((['x','y','width','height'] as const).every(key => Math.abs(target[key]-current.target[key]) < .5)) return;
    // Islands can hydrate during entry. Retarget from the current painted size, without a snap.
    const displayed = element.getBoundingClientRect();
    current.animation.cancel();
    start(displayed, target);
  };
  const observer = new ResizeObserver(retarget);
  const stop = () => {
    observer.disconnect();
    window.removeEventListener('scroll', retarget);
    window.removeEventListener('resize', retarget);
  };
  function start(previous: DOMRect, target: DOMRect) {
    element.dataset.morphing = '';
    const animation = element.animate([frame(previous),frame(target)], {duration,easing,fill:'both',id:'surface-morph'});
    const current = motion = {element,animation,stop,target};
    animation.finished.then(() => { if (motion === current) clearSurface(); }, () => {});
  }
  start(from, main.getBoundingClientRect());
  observer.observe(main);
  window.addEventListener('scroll', retarget, {passive:true});
  window.addEventListener('resize', retarget);
}
