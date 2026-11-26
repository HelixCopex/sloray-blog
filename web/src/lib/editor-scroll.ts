import { bindEditorIndicator } from './editor-indicator';
import { scrollWithMotion, stopScroll } from './scroll-motion.js';

interface Interval { start: number; end: number }
interface PreviewBlock extends Interval { element: HTMLElement }
interface BlockPosition { block: PreviewBlock; source: Interval; preview: Interval }
type Driver = 'source' | 'preview' | 'caret';

function clamp(value: number, { start, end }: Interval) {
  return Math.min(end, Math.max(start, value));
}

function nearest<T>(items: T[], at: number, interval: (item: T) => Interval) {
  let low = 0, high = items.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (interval(items[middle]).start <= at) low = middle + 1;
    else high = middle;
  }
  const before = items[low - 1], after = items[low];
  if (!before) return after;
  if (!after) return before;
  return at - interval(before).end <= interval(after).start - at ? before : after;
}

function measureRows(body: HTMLTextAreaElement, mirror: HTMLElement) {
  const style = getComputedStyle(body);
  Object.assign(mirror.style, {
    width: `${body.clientWidth}px`, letterSpacing: style.letterSpacing, direction: style.direction,
  });
  const source = document.createTextNode(body.value + '\u200b');
  mirror.replaceChildren(source);
  const origin = mirror.getBoundingClientRect().top;
  const range = document.createRange();
  return (offset: number) => {
    range.setStart(source, offset);
    range.setEnd(source, offset + 1);
    const rect = range.getBoundingClientRect();
    return rect.top + rect.height / 2 - origin;
  };
}

/** Match the visible row or caret to the same rendered Markdown block. */
export function bindEditorScroll(body: HTMLTextAreaElement, preview: HTMLElement, columns: HTMLElement, signal: AbortSignal) {
  const mirror = document.createElement('div'); mirror.className = 'editor-source-measure';
  mirror.setAttribute('aria-hidden', 'true'); columns.append(mirror);
  let rendered = '', blocks: PreviewBlock[] = [];
  let row: ReturnType<typeof measureRows> | undefined;
  let positions: BlockPosition[] | undefined;
  let active: HTMLElement | undefined;
  let driver: Driver | undefined;
  let frame = 0;
  const synchronized = new WeakMap<HTMLElement, number>();
  const mark = bindEditorIndicator(preview, signal);
  const matching = () => columns.dataset.view === 'split' && !columns.hasAttribute('data-view-moving')
    && !columns.closest('[data-immersive-moving]')
    && body.clientHeight > 0 && preview.clientHeight > 0 && rendered === body.value;

  function getPositions() {
    if (positions) return positions;
    row ??= measureRows(body, mirror);
    const origin = preview.getBoundingClientRect().top - preview.scrollTop;
    const lineCenter = parseFloat(getComputedStyle(preview).lineHeight) / 2;
    return positions = blocks.map(block => {
      const rect = block.element.getBoundingClientRect();
      const inset = Math.min(lineCenter, rect.height / 2);
      return {
        block,
        source: { start: row!(block.start), end: row!(block.end - 1) },
        preview: { start: rect.top - origin + inset, end: rect.bottom - origin - inset },
      };
    });
  }

  function follow() {
    frame = 0;
    if (!driver || !matching() || !blocks.length) {
      if (!blocks.length) { active?.removeAttribute('data-editor-active'); mark(); }
      return;
    }
    const from = driver === 'preview' ? 'preview' : 'source';
    const to = from === 'source' ? 'preview' : 'source';
    const origin = from === 'source' ? body : preview;
    const target = to === 'source' ? body : preview;
    const viewport = { start: origin.scrollTop, end: origin.scrollTop + origin.clientHeight };
    const midpoint = (viewport.start + viewport.end) / 2;
    const candidates = getPositions();
    const selection = body.selectionDirection === 'backward' ? body.selectionStart : body.selectionEnd;
    const caret = driver === 'caret' && document.activeElement === body ? row!(selection) : undefined;
    const editing = caret !== undefined && caret >= viewport.start && caret <= viewport.end;
    const match = editing
      ? nearest(candidates, selection, item => item.block)
      : nearest(candidates, midpoint, item => item[from]);
    if (!match) return;

    if (match.block.element !== active) {
      active?.removeAttribute('data-editor-active');
      active = match.block.element;
      active.setAttribute('data-editor-active', '');
    }
    mark(active);
    // Project the same local pixel offset, clamped to the corresponding block.
    const anchor = clamp(editing ? caret : midpoint, match[from]);
    const reading = clamp(match[to].start + anchor - match[from].start, match[to]);
    const top = reading - (anchor - viewport.start);
    if (Math.abs(target.scrollTop - top) < 1) return;
    scrollWithMotion(target, top, editing ? 'linked' : 'direct', painted => synchronized.set(target, painted));
  }

  function schedule(next = driver) {
    driver = next;
    if (driver && !frame) frame = requestAnimationFrame(follow);
  }

  function invalidateSource() {
    row = undefined;
    positions = undefined;
    schedule();
  }

  const observer = new ResizeObserver(() => { positions = undefined; schedule(); });
  const sourceObserver = new ResizeObserver(invalidateSource);
  sourceObserver.observe(body);
  document.fonts.addEventListener('loadingdone', invalidateSource, { signal });

  for (const [element, side] of [[body, 'source'], [preview, 'preview']] as const) {
    element.addEventListener('scroll', () => {
      const expected = synchronized.get(element);
      synchronized.delete(element);
      if (expected !== undefined && Math.abs(expected - element.scrollTop) < 1) return;
      if (!matching()) return;
      // A native caret move can scroll the textarea before the queued alignment.
      if (side === 'source' && frame && driver === 'caret') return;
      schedule(side);
    }, { passive: true, signal });
  }
  for (const event of ['selectionchange', 'focus', 'pointerup', 'keyup']) {
    body.addEventListener(event, () => schedule('caret'), { signal });
  }
  signal.addEventListener('abort', () => {
    observer.disconnect(); sourceObserver.disconnect();
    cancelAnimationFrame(frame);
    stopScroll(body); stopScroll(preview);
    mirror.remove();
  }, { once: true });

  function alignSource() {
    if (document.activeElement === body) schedule('caret');
    else if (body.scrollTop > 0 || driver) schedule('source');
  }

  return {
    refresh(sourceOffset: (offset: number) => number) {
      rendered = body.value;
      active = undefined;
      observer.disconnect();
      observer.observe(preview);
      blocks = [...preview.querySelectorAll<HTMLElement>(':scope > [data-source-start]')].flatMap(element => {
        const start = sourceOffset(Number(element.dataset.sourceStart)), end = sourceOffset(Number(element.dataset.sourceEnd));
        return start < end && end <= rendered.length ? [{ element, start, end }] : [];
      }).sort((a, b) => a.start - b.start);
      for (const { element } of blocks) observer.observe(element);
      if (!blocks.length) mark();
      invalidateSource();
      alignSource();
    },
    viewChanged() {
      if (columns.dataset.view !== 'split') mark();
      invalidateSource();
      alignSource();
    },
  };
}
