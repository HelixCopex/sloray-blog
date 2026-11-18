// Shared by the Astro layout and the self-contained setup/login pages.
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
/** @typedef {'control' | 'wheel' | 'linked' | 'direct'} ScrollKind */
/** @type {Map<Element, {frame: number, end: number, kind: ScrollKind, write: (top: number) => void}>} */
const moving = new Map();

/** @param {Element} scroller */
export function stopScroll(scroller) {
  const move = moving.get(scroller);
  if (!move) return;
  cancelAnimationFrame(move.frame);
  moving.delete(scroller);
}

/** @param {Element} scroller @param {number} top
 * @param {ScrollKind} kind @param {(top: number) => void} [onStep] */
export function scrollWithMotion(scroller, top, kind = 'control', onStep) {
  const end = Math.max(0, Math.min(top, scroller.scrollHeight - scroller.clientHeight));
  const start = scroller.scrollTop;
  const current = moving.get(scroller);
  if ((current?.kind === 'wheel' || current?.kind === 'control') && (kind === 'linked' || kind === 'direct')) return;
  if (current?.kind === kind && Math.abs(current.end - end) < 1) return;
  stopScroll(scroller);
  let painted = start;
  const write = next => {
    const before = scroller.scrollTop;
    scroller.scrollTo({ top: next, behavior: 'instant' });
    painted = scroller.scrollTop;
    if (painted !== before) onStep?.(painted);
  };
  if (reduced.matches || kind === 'direct' || Math.abs(end - start) < 1) {
    write(end);
    return;
  }
  const style = getComputedStyle(document.documentElement);
  const durationToken = kind === 'wheel' ? '--md-duration-short-2' : kind === 'linked' ? '--md-duration-short-3' : '--md-duration-medium-1';
  const easingToken = kind === 'wheel' ? '--md-easing-standard-decelerate' : '--md-easing-standard';
  const time = style.getPropertyValue(durationToken).trim();
  const duration = parseFloat(time) * (time.endsWith('ms') ? 1 : 1000);
  const effect = new KeyframeEffect(null, [], { duration, easing: style.getPropertyValue(easingToken).trim(), fill: 'both' });
  const clock = new Animation(effect, null);
  const started = performance.now();
  const move = { frame: requestAnimationFrame(tick), end, kind, write };
  moving.set(scroller, move);
  function tick(now) {
    if (!scroller.isConnected || Math.abs(painted - scroller.scrollTop) > 1) {
      stopScroll(scroller);
      return;
    }
    const elapsed = Math.min(duration, Math.max(0, now - started));
    clock.currentTime = elapsed;
    write(start + (end - start) * (effect.getComputedTiming().progress ?? 1));
    if (elapsed === duration) stopScroll(scroller);
    else move.frame = requestAnimationFrame(tick);
  }
}

function stopAll() { for (const element of moving.keys()) stopScroll(element); }
reduced.addEventListener('change', () => {
  if (!reduced.matches) return;
  for (const [element, move] of moving) {
    stopScroll(element);
    if (element.isConnected) move.write(move.end);
  }
});
for (const type of ['keydown', 'touchstart', 'pointerdown', 'focusin', 'pagehide', 'popstate', 'astro:before-preparation', 'astro:before-swap']) {
  // Capture user input before a handler starts a replacement motion.
  window.addEventListener(type, stopAll, { passive: true, capture: true });
}

document.addEventListener('wheel', event => {
  const mode = event.deltaMode;
  if (reduced.matches || event.defaultPrevented || !event.cancelable || event.ctrlKey || event.metaKey
    || event.shiftKey || event.altKey || !event.deltaY || event.deltaX) return;
  // Leave small/fractional pixel input and touch momentum to the platform.
  if (mode === WheelEvent.DOM_DELTA_PIXEL && (Math.abs(event.deltaY) < 40 || !Number.isInteger(event.deltaY))) {
    stopAll();
    return;
  }
  if (event.target instanceof Element && event.target.closest('select, input[type="number"], .mermaid-pan')) return;
  const root = document.scrollingElement;
  for (const node of event.composedPath()) {
    if (!(node instanceof HTMLElement)) continue;
    const max = node.scrollHeight - node.clientHeight;
    const style = max > 0 ? getComputedStyle(node) : undefined;
    if (style && (node === root ? !/hidden|clip/.test(style.overflowY) : /auto|scroll/.test(style.overflowY))
      && !(node === root && document.querySelector('dialog:modal, [data-immersive-lock]'))) {
      const current = moving.get(node);
      const base = current?.kind === 'wheel' && Math.sign(current.end - node.scrollTop) === Math.sign(event.deltaY)
        ? current.end : node.scrollTop;
      const scale = mode === WheelEvent.DOM_DELTA_PAGE ? node.clientHeight
        : mode === WheelEvent.DOM_DELTA_LINE ? parseFloat(style.lineHeight) || 16 : 1;
      const end = Math.min(max, Math.max(0, base + event.deltaY * scale));
      if (end !== base || current?.kind === 'wheel') {
        event.preventDefault();
        scrollWithMotion(node, end, 'wheel');
        return;
      }
      if (style.overscrollBehaviorY !== 'auto') return;
    }
    if (node.matches('dialog:modal')) return;
  }
}, { passive: false });

/** Let native fragment navigation handle disclosure, history and scroll margins, then animate its measured destination. */
export async function scrollFragment(target, commit) {
  if (reduced.matches) return commit();
  const scrollers = new Map();
  const root = document.scrollingElement;
  for (let node = target.parentElement; node && node !== root; node = node.parentElement) {
    if (node.scrollHeight > node.clientHeight && node.clientHeight) scrollers.set(node, node.scrollTop);
  }
  if (root) scrollers.set(root, root.scrollTop);
  for (const node of scrollers.keys()) stopScroll(node);
  await commit();
  if (!target.isConnected) return;
  const destinations = [...scrollers].map(([node, before]) => [node, before, node.scrollTop]);
  for (const [node, before, after] of destinations) {
    if (before === after) continue;
    node.scrollTo({ top: before, behavior: 'instant' });
    scrollWithMotion(node, after);
  }
}
