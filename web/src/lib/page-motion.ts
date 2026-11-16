/** Animate the actual content: deferred islands must never be fitted into an earlier snapshot. */
import { captureSurface, clearSurface, prepareSurface, startSurface, type SurfacePaint } from './page-surface';

let active: { element: HTMLElement; animation: Animation; restore: () => void } | undefined;
let incoming: { element: HTMLElement; restore: () => void; direction: string; surface: SurfacePaint[]; frame?: number } | undefined;
const reduced = matchMedia('(prefers-reduced-motion: reduce)');

function clear() {
  if (active) { active.animation.cancel(); active.restore(); active = undefined; }
  if (incoming) {
    if (incoming.frame !== undefined) cancelAnimationFrame(incoming.frame);
    incoming.restore(); incoming = undefined;
    clearSurface();
  }
}
function conceal(element: HTMLElement) {
  const opacity = element.style.getPropertyValue('opacity');
  const priority = element.style.getPropertyPriority('opacity');
  element.style.setProperty('opacity', '0');
  element.dataset.pageMotion = 'preparing';
  return () => {
    if (opacity) element.style.setProperty('opacity', opacity, priority); else element.style.removeProperty('opacity');
    delete element.dataset.pageMotion;
  };
}
function animate(element: HTMLElement, direction: string, entering: boolean) {
  const filter = getComputedStyle(element).filter;
  const blurred = `${filter === 'none' ? '' : `${filter} `}blur(8px)`;
  const visible = {opacity:1,filter};
  const hidden = {opacity:0,filter:blurred};
  const frames = entering ? [hidden,visible] : [visible,hidden];
  const style = getComputedStyle(document.documentElement);
  // A zero initial slope makes content emerge gradually instead of jumping into view.
  const easing = style.getPropertyValue(entering ? '--md-easing-standard' : '--md-easing-standard-accelerate').trim();
  // CSS minification may express 100ms as .1s; Web Animations always expects milliseconds.
  const token = style.getPropertyValue(entering ? '--md-duration-short-4' : '--md-duration-short-2').trim();
  const duration = parseFloat(token) * (token.endsWith('ms') ? 1 : 1000);
  const animation = element.animate(frames, {duration,easing,fill:'both',id:`page-${direction === 'back' ? 'back-' : ''}${entering ? 'arrive' : 'away'}`});
  element.dataset.pageMotion = entering ? 'arriving' : 'departing';
  return animation;
}

document.addEventListener('astro:before-preparation', event => {
  clear();
  const loader = event.loader;
  event.loader = async () => {
    await loader();
    if (event.defaultPrevented || event.signal.aborted || reduced.matches) return;
    const element = document.getElementById('page-content');
    if (!element) return;
    const restore = conceal(element);
    const animation = animate(element, event.direction, false);
    const state = active = {element,animation,restore};
    const cancel = () => { if (active === state) clear(); };
    event.signal.addEventListener('abort', cancel, {once:true});
    try { await animation.finished; } catch { /* A newer navigation restores this page. */ }
  };
});
document.addEventListener('astro:before-swap', event => {
  // Skipping only the screenshot layer retains Astro's swap, focus and history behavior.
  // skipTransition rejects snapshot readiness; the actual update promise remains observable.
  event.viewTransition.ready.catch(() => {});
  event.viewTransition.skipTransition();
  // A previously scheduled native callback must not cancel a newer navigation's motion.
  if (event.signal.aborted) return;
  const surface = captureSurface();
  clear();
  const element = event.newDocument.getElementById('page-content');
  if (element && !reduced.matches) incoming = {element,restore:conceal(element),direction:event.direction,surface};
});
document.addEventListener('astro:after-swap', () => {
  const state = incoming;
  if (!state) return;
  const {element,restore,direction} = state;
  if (!element.isConnected || reduced.matches) { clear(); return; }
  prepareSurface(state.surface);
  // Start on a rendering frame after the synchronous swap work; keep its initial state hidden.
  state.frame = requestAnimationFrame(() => {
    if (incoming !== state) return;
    incoming = undefined;
    if (!element.isConnected || reduced.matches) { restore(); return; }
    const animation = animate(element, direction, true);
    startSurface(animation);
    const current = active = {element,animation,restore};
    animation.finished.then(() => { if (active === current) clear(); }, () => { if (active === current) clear(); });
  });
});
reduced.addEventListener('change', () => { if (reduced.matches) { clear(); clearSurface(); } });
window.addEventListener('pagehide', () => { clear(); clearSurface(); });
