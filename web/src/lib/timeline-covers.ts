import { timelineMasks, type CoverGeometry } from './timeline-curve';

interface Cover extends CoverGeometry { frame: HTMLElement }

function measure(card: HTMLElement): Cover | null {
  const frame = card.querySelector<HTMLElement>('.post-thumbnail');
  if (!frame || frame.dataset.state === 'error') return null;
  const bounds = frame.getBoundingClientRect();
  if (!bounds.width || !bounds.height) return null;
  const text = card.querySelector<HTMLElement>('.post-card-text')!;
  // Bottom covers use their own vertical fade, even when neighboring posts have images.
  if (bounds.top >= text.getBoundingClientRect().bottom) return null;
  let inkRight = bounds.left, inkTop = bounds.bottom, inkBottom = bounds.top;
  const range = document.createRange();
  for (const block of text.children) {
    const visible = block.getBoundingClientRect();
    range.selectNodeContents(block);
    for (const line of range.getClientRects()) {
      // Line-clamped summaries may expose rects below their last visible line.
      if (line.right <= bounds.left || line.top >= visible.bottom || line.bottom <= visible.top) continue;
      inkRight = Math.max(inkRight, line.right);
      inkTop = Math.min(inkTop, Math.max(visible.top, line.top));
      inkBottom = Math.max(inkBottom, Math.min(visible.bottom, line.bottom));
    }
  }
  return { frame, bounds, inkRight, inkTop, inkBottom };
}

function paint(cards: HTMLElement[]) {
  const masks = new Map<HTMLElement, string>();
  // Read all geometry before applying any masks.
  const covers = cards.map(measure);
  let run: Cover[] = [];
  for (const cover of [...covers, null]) {
    if (cover && (!run.length || cover.bounds.top >= run[run.length - 1].bounds.bottom)) {
      run.push(cover);
      continue;
    }
    timelineMasks(run).forEach((mask, i) => masks.set(run[i].frame, mask));
    run = cover ? [cover] : [];
  }
  for (const card of cards) {
    const frame = card.querySelector<HTMLElement>('.post-thumbnail');
    if (!frame) continue;
    const mask = masks.get(frame);
    frame.parentElement!.classList.toggle('joined-cover', !!mask);
    frame.style.setProperty('--timeline-mask', mask ?? '');
  }
}

class CoverTimeline extends HTMLElement {
  private cleanup?: () => void;
  connectedCallback() {
    if (!('ResizeObserver' in window) || !this.querySelector('li:has(.post-thumbnail) + li .post-thumbnail')) return;
    const cards = [...this.querySelectorAll<HTMLElement>('.post-card')];
    const events = new AbortController();
    let pending = 0;
    const schedule = () => {
      if (!pending) pending = requestAnimationFrame(() => { pending = 0; paint(cards); });
    };
    const resize = new ResizeObserver(schedule);
    resize.observe(this);
    for (const card of cards) {
      resize.observe(card);
      resize.observe(card.querySelector('.post-card-text')!);
    }
    this.addEventListener('error', schedule, { capture: true, signal: events.signal });
    document.fonts.addEventListener('loadingdone', schedule, { signal: events.signal });
    this.cleanup = () => { cancelAnimationFrame(pending); resize.disconnect(); events.abort(); };
  }
  disconnectedCallback() { this.cleanup?.(); }
}
if (!customElements.get('cover-timeline')) customElements.define('cover-timeline', CoverTimeline);
