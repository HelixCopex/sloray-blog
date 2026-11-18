import { stopScroll } from './scroll-motion.js';
import { fastEffectsTiming } from './material-spring';

const idleDelay = 700;

function addScrollbar(viewport: HTMLElement, host: HTMLElement, signal: AbortSignal, { page = false, horizontal = false } = {}) {
  const clientSize = horizontal ? 'clientWidth' : 'clientHeight';
  const scrollSize = horizontal ? 'scrollWidth' : 'scrollHeight';
  const scrollPosition = horizontal ? 'scrollLeft' : 'scrollTop';
  const coordinate = horizontal ? 'clientX' : 'clientY';
  const start = horizontal ? 'left' : 'top';
  const end = horizontal ? 'right' : 'bottom';
  const track = document.createElement('div');
  const thumb = document.createElement('div');
  track.className = 'overlay-scrollbar';
  thumb.className = 'overlay-scrollbar-thumb';
  track.tabIndex = 0;
  track.hidden = true;
  track.toggleAttribute('data-page-scrollbar', page);
  track.setAttribute('role', 'scrollbar');
  track.setAttribute('aria-controls', viewport.id);
  track.setAttribute('aria-label', viewport.dataset.scrollbarViewport ?? viewport.getAttribute('aria-label') ?? '页面滚动');
  track.setAttribute('aria-orientation', horizontal ? 'horizontal' : 'vertical');
  track.setAttribute('aria-valuemin', '0');
  track.setAttribute('aria-valuemax', '100');
  track.setAttribute('aria-valuenow', '0');
  track.append(thumb);
  host.append(track);

  let frame = 0, range = 0, thumbSize = 0, travel = 0, grabOffset = 0, rtl = false;
  const position = () => viewport[scrollPosition] + (rtl ? range : 0);
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  const forced = matchMedia('(forced-colors: active)');
  function showBriefly() {
    clearTimeout(idleTimer);
    track.toggleAttribute('data-recent-activity', true);
    idleTimer = setTimeout(() => { delete track.dataset.recentActivity; }, idleDelay);
  }
  const update = () => {
    frame = 0;
    range = viewport[scrollSize] - viewport[clientSize];
    const style = getComputedStyle(viewport);
    rtl = horizontal && style.direction === 'rtl';
    const scrollable = page || /^(auto|scroll)$/.test(horizontal ? style.overflowX : style.overflowY);
    track.toggleAttribute('hidden', forced.matches || !scrollable || range < 1 || !viewport[clientSize]);
    if (track.hidden) {
      delete track.dataset.hovered;
      return;
    }
    const length = track[clientSize];
    thumbSize = Math.min(length, Math.max(28, length * viewport[clientSize] / viewport[scrollSize]));
    travel = length - thumbSize;
    const progress = Math.min(1, Math.max(0, position() / range));
    thumb.style[horizontal ? 'width' : 'height'] = `${thumbSize}px`;
    const offset = `${progress * travel}px`;
    thumb.style.translate = horizontal ? offset : `0 ${offset}`;
    track.setAttribute('aria-valuenow', String(Math.round(progress * 100)));
  };
  const schedule = () => { if (!frame) frame = requestAnimationFrame(update); };
  const move = (destination: number) => {
    stopScroll(viewport);
    viewport.scrollTo({ [start]: destination - (rtl ? range : 0), behavior: 'instant' });
    schedule();
  };
  function seek(at: number) {
    if (!travel) return;
    move((at - track.getBoundingClientRect()[start] - grabOffset) / travel * range);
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
    const at = event[coordinate];
    grabOffset = at >= bounds[start] && at <= bounds[end] ? at - bounds[start] : thumbSize / 2;
    track.setPointerCapture(event.pointerId);
    track.dataset.dragging = '';
    track.focus({ preventScroll: true });
    seek(at);
    event.preventDefault();
  }, { signal });
  track.addEventListener('pointermove', event => {
    if (track.hasPointerCapture(event.pointerId)) seek(event[coordinate]);
  }, { signal });
  track.addEventListener('lostpointercapture', () => {
    delete track.dataset.dragging;
    showBriefly();
  }, { signal });
  if (!page) track.addEventListener('wheel', event => {
    if (event.ctrlKey || event.metaKey) return;
    const mode = event.deltaMode;
    const delta = horizontal ? event.deltaX || (event.shiftKey ? event.deltaY : 0)
      : (event.shiftKey || event.deltaX ? 0 : event.deltaY);
    if (!delta) return;
    const unit = mode === WheelEvent.DOM_DELTA_PAGE ? viewport[clientSize]
      : mode === WheelEvent.DOM_DELTA_LINE ? parseFloat(getComputedStyle(viewport).lineHeight) || 16 : 1;
    event.preventDefault();
    move(position() + delta * unit);
  }, { passive: false, signal });
  track.addEventListener('keydown', event => {
    const current = position(), step = viewport[clientSize] * .9;
    const direction = event.shiftKey ? -1 : 1;
    const targets: Record<string, number> = {
      [horizontal ? 'ArrowLeft' : 'ArrowUp']: current - 40,
      [horizontal ? 'ArrowRight' : 'ArrowDown']: current + 40,
      PageUp: current - step, PageDown: current + step,
      Home: rtl ? range : 0, End: rtl ? 0 : range, ' ': current + direction * step,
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
function configureRoot(root: HTMLElement) {
  if (!root.hasAttribute('data-site-scrollport') || !('PointerEvent' in window)
    || !('ResizeObserver' in window) || !CSS.supports('scrollbar-width', 'none')) return false;
  root.dataset.overlayScrollbars = '';
  root.style.setProperty('--scrollbar-fade', `${fastEffectsTiming.duration}ms ${fastEffectsTiming.easing}`);
  return true;
}

function mountScrollbars() {
  const root = document.documentElement;
  lifecycle?.abort();
  if (!configureRoot(root)) return;
  lifecycle = new AbortController();
  const { signal } = lifecycle;
  addScrollbar(root, document.body, signal, { page: true });
  for (const viewport of document.querySelectorAll<HTMLElement>('[data-scrollbar-viewport]')) {
    addScrollbar(viewport, viewport.parentElement!, signal);
  }
}

// Astro copies the incoming root attributes before the Dock takes its final layout measurements.
document.addEventListener('astro:before-swap', event => {
  if (!event.signal.aborted) configureRoot(event.newDocument.documentElement);
}, { capture: true });
document.addEventListener('astro:after-swap', mountScrollbars);
document.addEventListener('astro:page-load', () => { if (!lifecycle || lifecycle.signal.aborted) mountScrollbars(); });

// Keep deferred sections in their placeholder layout until the reader approaches their scrollports.
const upcoming = new Map<Element, () => void>();
const nearArticle = typeof IntersectionObserver === 'undefined' ? undefined : new IntersectionObserver(entries => {
  for (const entry of entries) {
    if (!entry.isIntersecting) continue;
    nearArticle?.unobserve(entry.target);
    const mount = upcoming.get(entry.target);
    upcoming.delete(entry.target);
    mount?.();
  }
}, { rootMargin: '200px' });
let articleId = 0;

export function bindArticleScrollbar(viewport: HTMLElement, signal: AbortSignal) {
  if (!document.documentElement.hasAttribute('data-overlay-scrollbars')) return;
  const mount = () => {
    viewport.id ||= `article-scrollport-${++articleId}`;
    addScrollbar(viewport, viewport.parentElement!, signal, { horizontal: true });
  };
  if (!nearArticle) { mount(); return; }
  upcoming.set(viewport, mount);
  nearArticle.observe(viewport);
  signal.addEventListener('abort', () => {
    nearArticle.unobserve(viewport);
    upcoming.delete(viewport);
  }, { once: true });
}

class MarkdownScroll extends HTMLElement {
  private controller?: AbortController;
  connectedCallback() {
    this.controller?.abort();
    this.controller = new AbortController();
    const viewport = this.querySelector<HTMLElement>(':scope > [data-horizontal-scrollport]');
    if (viewport) bindArticleScrollbar(viewport, this.controller.signal);
  }
  disconnectedCallback() { this.controller?.abort(); }
}
if (!customElements.get('markdown-scroll')) customElements.define('markdown-scroll', MarkdownScroll);
