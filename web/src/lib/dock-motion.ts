import { dockItemDuration, dockItemEnterFrames, dockItemExitFrames, dockItemExitTiming } from './motion-tokens';

const controls = 'nav a, .dock-context > *, .dock-tools > *, [data-dock-toggle]';
const scrollContainers = '.dock-items, .dock-kept-items, .dock-overflow-items';

interface ItemFrame {
  rect: DOMRect;
  layoutRect: DOMRect;
  opacity: number;
  copy: HTMLElement;
}
interface DockFrame {
  surfaces: Map<HTMLElement, { rect: DOMRect; opacity: number }>;
  items: Map<HTMLElement, ItemFrame>;
}

/** Keep the surface and the actual controls moving together, without scaling icons. */
export class DockMotion {
  private animations: Animation[] = [];
  private layer?: HTMLElement;

  constructor(private dock: HTMLElement) {}

  capture(): DockFrame {
    const panel = this.dock.querySelector<HTMLElement>('.dock-panel')!;
    const surfaces = new Map<HTMLElement, { rect: DOMRect; opacity: number }>();
    for (const surface of panel.querySelectorAll<HTMLElement>('.dock-surface')) {
      if (surface.checkVisibility()) surfaces.set(surface, { rect: surface.getBoundingClientRect(), opacity: Number(getComputedStyle(surface).opacity) });
    }
    const items = new Map<HTMLElement, ItemFrame>();
    const scrollports = new Map<HTMLElement, { left: number; top: number; right: number; bottom: number }>();
    for (const node of panel.querySelectorAll<HTMLElement>(controls)) {
      if (!node.checkVisibility()) continue;
      let scroller = node.closest<HTMLElement>(scrollContainers)!;
      if (getComputedStyle(scroller).overflow === 'visible') scroller = panel.querySelector<HTMLElement>('.dock-items')!;
      let scrollport = scrollports.get(scroller);
      if (!scrollport) {
        const scrollRect = scroller.getBoundingClientRect(), clipped = getComputedStyle(scroller).overflow !== 'visible';
        scrollport = { left: Math.max(0, clipped ? scrollRect.left : 0), top: Math.max(0, clipped ? scrollRect.top : 0), right: Math.min(innerWidth, clipped ? scrollRect.right : innerWidth), bottom: Math.min(innerHeight, clipped ? scrollRect.bottom : innerHeight) };
        scrollports.set(scroller, scrollport);
      }
      const { left, top, right, bottom } = scrollport, rect = node.getBoundingClientRect();
      if (rect.right <= left || rect.bottom <= top || rect.left >= right || rect.top >= bottom) continue;
      const style = getComputedStyle(node);
      // A plain wrapper avoids connecting another appearance-control in the exit layer.
      const copy = node.matches('appearance-control') ? document.createElement('div') : node.cloneNode(true) as HTMLElement;
      if (node.matches('appearance-control')) { copy.className = node.className; copy.innerHTML = node.innerHTML; }
      copy.style.color = style.color; copy.style.background = style.backgroundColor; copy.style.borderRadius = style.borderRadius;
      // Clipped/offscreen items must not escape the scrollport as exit copies.
      const clip = [Math.max(0, top - rect.top), Math.max(0, rect.right - right), Math.max(0, rect.bottom - bottom), Math.max(0, left - rect.left)];
      if (clip.some(value => value > 0)) copy.style.clipPath = `inset(${clip.map(value => `${value}px`).join(' ')})`;
      // Press feedback scales around the centre; FLIP measures only layout translation.
      const scale = Number.parseFloat(style.scale) || 1, width = rect.width / scale, height = rect.height / scale;
      const layoutRect = new DOMRect(rect.x + (rect.width - width) / 2, rect.y + (rect.height - height) / 2, width, height);
      items.set(node, { rect, layoutRect, opacity: Number(style.opacity), copy });
    }
    return { surfaces, items };
  }

  clear() {
    this.animations.forEach(animation => animation.cancel());
    this.animations = [];
    this.layer?.remove(); this.layer = undefined;
    for (const port of this.dock.querySelectorAll('.dock-items-moving')) port.classList.remove('dock-items-moving');
    delete this.dock.dataset.moving;
  }

  play(before: DockFrame, duration = dockItemDuration, enabled = true, curve = '--md-easing-standard'): Promise<boolean> {
    this.clear();
    if (!enabled || matchMedia('(prefers-reduced-motion: reduce)').matches) return Promise.resolve(true);
    const after = this.capture();
    // Measure before the translations expand scroll extents. On mobile the inner groups
    // own scrolling; their final bounds would otherwise slice controls travelling from the old layout.
    const fittingPorts = [...this.dock.querySelectorAll<HTMLElement>(scrollContainers)].filter(port =>
      port.clientWidth > 0 && getComputedStyle(port).overflow !== 'visible' &&
      port.scrollHeight <= port.clientHeight && port.scrollWidth <= port.clientWidth);
    const style = getComputedStyle(this.dock);
    const easing = style.getPropertyValue(curve).trim();
    // Read once, before animate/append writes; a long exit list must not force a layout per ghost.
    const origin = this.dock.getBoundingClientRect();
    for (const [surface, next] of after.surfaces) {
      const old = before.surfaces.get(surface); if (!old) continue;
      const from = old.rect, to = next.rect, dx = from.x - to.x, dy = from.y - to.y;
      const changed = Math.abs(dx) + Math.abs(dy) + Math.abs(from.width - to.width) + Math.abs(from.height - to.height) > .5 || old.opacity !== next.opacity;
      if (!changed) continue;
      // Animate the independent surface's bounds to preserve circular ends and the glass/shadow.
      // Standard easing starts at rest; emphasized-decelerate jumps ~44% in the first 60Hz frame.
      this.animations.push(surface.animate([
        { width: `${from.width}px`, height: `${from.height}px`, transform: `translate(${dx}px, ${dy}px)`, opacity: old.opacity },
        { width: `${to.width}px`, height: `${to.height}px`, transform: 'none', opacity: next.opacity },
      ], { duration, easing, fill: 'both', id: 'dock-shape' }));
    }
    for (const [node, next] of after.items) {
      const old = before.items.get(node);
      const x = old ? old.layoutRect.x - next.layoutRect.x : 0;
      const y = old ? old.layoutRect.y - next.layoutRect.y : 0;
      if (old && Math.abs(x) + Math.abs(y) < .5 && old.opacity === 1) continue;
      this.animations.push(node.animate(old ? [
        { opacity: old.opacity, transform: `translate(${x}px, ${y}px)` },
        { opacity: 1, transform: 'none' },
      ] : dockItemEnterFrames(), { duration, easing, fill: 'both', id: old ? 'dock-item-move' : 'dock-item-enter' }));
    }
    for (const [node, old] of before.items) {
      if (after.items.has(node)) continue;
      if (!this.layer) {
        this.layer = document.createElement('div'); this.layer.className = 'dock-motion-layer';
        this.layer.inert = true; this.layer.setAttribute('aria-hidden', 'true');
      }
      const copy = old.copy;
      // Exit copies paint only: no stale actions, duplicate IDs, links or focus targets.
      for (const element of [copy, ...copy.querySelectorAll<HTMLElement>('*')]) {
        element.removeAttribute('id'); element.removeAttribute('name'); element.removeAttribute('autofocus');
        for (const attr of [...element.attributes]) if (attr.name.startsWith('data-') && !['data-icon', 'data-state'].includes(attr.name)) element.removeAttribute(attr.name);
        if (element.matches('a, area')) element.removeAttribute('href');
        element.removeAttribute('tabindex');
      }
      copy.querySelectorAll('.touch-ripple').forEach(ripple => ripple.remove());
      copy.hidden = false; copy.inert = true; copy.classList.add('dock-ghost');
      Object.assign(copy.style, { left: `${old.rect.x - origin.x}px`, top: `${old.rect.y - origin.y}px`, width: `${old.rect.width}px`, height: `${old.rect.height}px` });
      this.layer.append(copy);
      this.animations.push(copy.animate(dockItemExitFrames(old.opacity), dockItemExitTiming(style, duration)));
    }
    if (this.layer) this.dock.append(this.layer);
    if (!this.animations.length) return Promise.resolve(true);
    for (const port of fittingPorts) port.classList.add('dock-items-moving');
    this.dock.dataset.moving = 'true';
    const animations = this.animations;
    return Promise.all(animations.map(animation => animation.finished)).then(() => {
      if (this.animations === animations) this.clear();
      return true;
    }, () => false);
  }
}
