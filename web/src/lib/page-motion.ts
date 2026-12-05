/** Animate the actual content: deferred islands must never be fitted into an earlier snapshot. */
import { captureSurface, clearSurface, prepareSurface, startSurface, type SurfacePaint } from './page-surface';
import { contentFocusFrames, contentFocusTiming } from './motion-tokens';

const COMPANION_SELECTOR = 'body > home-masthead.home-masthead, body > footer.site';

let active: { element: HTMLElement; animations: Animation[]; restore: () => void } | undefined;
let incoming: {
  element: HTMLElement;
  companions: HTMLElement[];
  restore: () => void;
  direction: string;
  surface: SurfacePaint[];
  frame?: number;
} | undefined;
const reduced = matchMedia('(prefers-reduced-motion: reduce)');

function pageCompanions(root: Document): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(COMPANION_SELECTOR)];
}
function clear() {
  if (active) {
    active.animations.forEach(animation => animation.cancel());
    active.restore();
    active = undefined;
  }
  if (incoming) {
    if (incoming.frame !== undefined) cancelAnimationFrame(incoming.frame);
    incoming.restore(); incoming = undefined;
    clearSurface();
  }
}
function concealElement(element: HTMLElement) {
  const opacity = element.style.getPropertyValue('opacity');
  const priority = element.style.getPropertyPriority('opacity');
  element.style.setProperty('opacity', '0');
  element.dataset.pageMotion = 'preparing';
  return () => {
    if (opacity) element.style.setProperty('opacity', opacity, priority); else element.style.removeProperty('opacity');
    delete element.dataset.pageMotion;
  };
}
function conceal(elements: HTMLElement[]) {
  const restorers = elements.map(concealElement);
  return () => { restorers.forEach(restore => restore()); };
}
function animateElement(element: HTMLElement, id: string, entering: boolean) {
  // A zero initial slope makes content emerge gradually instead of jumping into view.
  const animation = element.animate(contentFocusFrames(element, entering), {
    ...contentFocusTiming(entering), id,
  });
  element.dataset.pageMotion = entering ? 'arriving' : 'departing';
  return animation;
}
function animate(element: HTMLElement, companions: HTMLElement[], direction: string, entering: boolean, syncSurface = false) {
  const suffix = `${direction === 'back' ? 'back-' : ''}${entering ? 'arrive' : 'away'}`;
  const primary = animateElement(element, `page-${suffix}`, entering);
  if (syncSurface) startSurface(primary);
  const animations = [primary];
  for (const companion of companions) {
    if (!companion.isConnected) continue;
    const extra = animateElement(companion, `companion-focus-${suffix}`, entering);
    if (primary.startTime !== null) extra.startTime = primary.startTime;
    animations.push(extra);
  }
  return { primary, animations };
}

document.addEventListener('astro:before-preparation', event => {
  clear();
  const loader = event.loader;
  event.loader = async () => {
    await loader();
    if (event.defaultPrevented || event.signal.aborted || reduced.matches) return;
    const element = document.getElementById('page-content');
    if (!element) return;
    const companions = pageCompanions(document);
    const restore = conceal([element, ...companions]);
    const { primary, animations } = animate(element, companions, event.direction, false);
    const state = active = { element, animations, restore };
    const cancel = () => { if (active === state) clear(); };
    event.signal.addEventListener('abort', cancel, {once:true});
    try { await primary.finished; } catch { /* A newer navigation restores this page. */ }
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
  if (element && !reduced.matches) {
    const companions = pageCompanions(event.newDocument);
    incoming = { element, companions, restore: conceal([element, ...companions]), direction: event.direction, surface };
  }
});
document.addEventListener('astro:after-swap', () => {
  const state = incoming;
  if (!state) return;
  const { element, companions, restore, direction } = state;
  if (!element.isConnected || reduced.matches) { clear(); return; }
  prepareSurface(state.surface);
  // Start on a rendering frame after the synchronous swap work; keep its initial state hidden.
  state.frame = requestAnimationFrame(() => {
    if (incoming !== state) return;
    incoming = undefined;
    if (!element.isConnected || reduced.matches) { restore(); clearSurface(); return; }
    const { primary, animations } = animate(element, companions, direction, true, true);
    const current = active = { element, animations, restore };
    primary.finished.then(() => { if (active === current) clear(); }, () => { if (active === current) clear(); });
  });
});
reduced.addEventListener('change', () => { if (reduced.matches) { clear(); clearSurface(); } });
window.addEventListener('pagehide', () => { clear(); clearSurface(); });
