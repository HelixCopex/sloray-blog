import { stopScroll } from './scroll-motion.js';
import { fastEffectsTiming } from './material-spring';

const idleDelay = 700;

function addScrollbar(viewport: HTMLElement, host: HTMLElement, signal: AbortSignal, page = false) {
  const track = document.createElement('div');
  const thumb = document.createElement('div');
  track.className = 'overlay-scrollbar';
  thumb.className = 'overlay-scrollbar-thumb';
  track.tabIndex = 0;
  track.hidden = true;
  track.toggleAttribute('data-page-scrollbar', page);
  track.setAttribute('role', 'scrollbar');
  track.setAttribute('aria-controls', viewport.id);
  track.setAttribute('aria-label', viewport.dataset.scrollbarViewport ?? '页面滚动');
  track.setAttribute('aria-orientation', 'vertical');
  track.setAttribute('aria-valuemin', '0');
  track.setAttribute('aria-valuemax', '100');
  track.setAttribute('aria-valuenow', '0');
  track.append(thumb);
  host.append(track);

  let frame = 0, range = 0, thumbHeight = 0, travel = 0, grabOffset = 0;
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  const forced = matchMedia('(forced-colors: active)');
  function showBriefly() {
    clearTimeout(idleTimer);
    track.toggleAttribute('data-recent-activity', true);
    idleTimer = setTimeout(() => { delete track.dataset.recentActivity; }, idleDelay);
  }
  const update = () => {
    frame = 0;
    range = viewport.scrollHeight - viewport.clientHeight;
    const scrollable = page || /^(auto|scroll)$/.test(getComputedStyle(viewport).overflowY);
    track.toggleAttribute('hidden', forced.matches || !scrollable || range < 1 || !viewport.clientHeight);
    if (track.hidden) {
      delete track.dataset.hovered;
      return;
    }
    const length = track.clientHeight;
    thumbHeight = Math.min(length, Math.max(28, length * viewport.clientHeight / viewport.scrollHeight));
    travel = length - thumbHeight;
    const progress = Math.min(1, Math.max(0, viewport.scrollTop / range));
    thumb.style.height = `${thumbHeight}px`;
    thumb.style.translate = `0 ${progress * travel}px`;
    track.setAttribute('aria-valuenow', String(Math.round(progress * 100)));
  };
  const schedule = () => { if (!frame) frame = requestAnimationFrame(update); };
  const move = (top: number) => {
    stopScroll(viewport);
    viewport.scrollTo({ top, behavior: 'instant' });
    schedule();
  };
  function seek(clientY: number) {
    if (!travel) return;
    move((clientY - track.getBoundingClientRect().top - grabOffset) / travel * range);
  }

  track.addEventListener('pointerenter', event => {
    if (event.pointerType !== 'touch') track.dataset.hovered = '';
  }, { signal });
  track.addEventListener('pointerleave', () => {
    if (!track.hasAttribute('data-hovered')) return;
    delete track.dataset.hovered;
    showBriefly();
  }, { signal });
  track.addEventListener('blur', showBriefly, { signal });
  track.addEventListener('pointerdown', event => {
    if (!event.isPrimary || event.button !== 0) return;
    const bounds = thumb.getBoundingClientRect();
    grabOffset = event.clientY >= bounds.top && event.clientY <= bounds.bottom ? event.clientY - bounds.top : thumbHeight / 2;
    track.setPointerCapture(event.pointerId);
    track.dataset.dragging = '';
    track.focus({ preventScroll: true });
    seek(event.clientY);
    event.preventDefault();
  }, { signal });
  track.addEventListener('pointermove', event => {
    if (track.hasPointerCapture(event.pointerId)) seek(event.clientY);
  }, { signal });
  track.addEventListener('lostpointercapture', () => {
    delete track.dataset.dragging;
    showBriefly();
  }, { signal });
  if (!page) track.addEventListener('wheel', event => {
    if (event.ctrlKey || event.metaKey || event.shiftKey || !event.deltaY || event.deltaX) return;
    const mode = event.deltaMode;
    const unit = mode === WheelEvent.DOM_DELTA_PAGE ? viewport.clientHeight
      : mode === WheelEvent.DOM_DELTA_LINE ? parseFloat(getComputedStyle(viewport).lineHeight) || 16 : 1;
    event.preventDefault();
    move(viewport.scrollTop + event.deltaY * unit);
  }, { passive: false, signal });
  track.addEventListener('keydown', event => {
    const current = viewport.scrollTop, step = viewport.clientHeight * .9;
    const direction = event.shiftKey ? -1 : 1;
    const targets: Record<string, number> = {
      ArrowUp: current - 40, ArrowDown: current + 40, PageUp: current - step, PageDown: current + step,
      Home: 0, End: range, ' ': current + direction * step,
    };
    if (!Object.hasOwn(targets, event.key)) return;
    event.preventDefault();
    move(targets[event.key]);
  }, { signal });

  const content = page ? document.querySelector<HTMLElement>('#content') ?? viewport : viewport;
  const observer = new ResizeObserver(schedule);
  observer.observe(viewport);
  for (const element of content.children) observer.observe(element);
  const mutations = new MutationObserver(schedule);
  mutations.observe(content, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['open', 'hidden'] });
  (page ? window : viewport).addEventListener('scroll', () => {
    showBriefly();
    schedule();
  }, { passive: true, signal });
  viewport.addEventListener('input', schedule, { signal });
  content.addEventListener('load', schedule, { capture: true, signal });
  window.addEventListener('resize', schedule, { signal });
  document.fonts.addEventListener('loadingdone', schedule, { signal });
  forced.addEventListener('change', schedule, { signal });
  signal.addEventListener('abort', () => {
    cancelAnimationFrame(frame);
    clearTimeout(idleTimer);
    observer.disconnect();
    mutations.disconnect();
    track.remove();
  }, { once: true });
  update();
}

let lifecycle: AbortController | undefined;
function mountScrollbars() {
  const root = document.documentElement;
  lifecycle?.abort();
  if (!root.hasAttribute('data-site-scrollport') || !('PointerEvent' in window)
    || !('ResizeObserver' in window) || !CSS.supports('scrollbar-width', 'none')) return;
  root.dataset.overlayScrollbars = '';
  root.style.setProperty('--scrollbar-fade', `${fastEffectsTiming.duration}ms ${fastEffectsTiming.easing}`);
  lifecycle = new AbortController();
  const { signal } = lifecycle;
  addScrollbar(root, document.body, signal, true);
  for (const viewport of document.querySelectorAll<HTMLElement>('[data-scrollbar-viewport]')) {
    addScrollbar(viewport, viewport.parentElement!, signal);
  }
}

document.addEventListener('astro:after-swap', mountScrollbars);
document.addEventListener('astro:page-load', () => { if (!lifecycle || lifecycle.signal.aborted) mountScrollbars(); });
