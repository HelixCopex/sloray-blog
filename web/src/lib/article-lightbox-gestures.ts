interface Point { x: number; y: number }
const step = 1.25;
const middle = (a: Point, b: Point): Point => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);
const bounded = (value: number, limit: number) => Math.max(-limit, Math.min(limit, value));

export function bindLightboxGestures(stage: HTMLElement, tools: HTMLElement, signal: AbortSignal) {
  const toggle = tools.querySelector<HTMLButtonElement>('[data-lightbox-capture]')!;
  const controls = tools.querySelector<HTMLElement>('[data-lightbox-zoom-controls]')!;
  const zoomIn = controls.querySelector<HTMLButtonElement>('[data-lightbox-zoom-in]')!;
  const zoomOut = controls.querySelector<HTMLButtonElement>('[data-lightbox-zoom-out]')!;
  const pointers = new Map<number, Point>();
  let enabled = false;
  let scale = 1, x = 0, y = 0;
  let tap: Point | undefined;

  function render() {
    const image = stage.querySelector('img');
    if (!image || !enabled) return;
    const width = image.offsetWidth, height = image.offsetHeight;
    x = bounded(x, Math.max(0, (width * scale - stage.clientWidth) / 2));
    y = bounded(y, Math.max(0, (height * scale - stage.clientHeight) / 2));
    stage.style.setProperty('--lightbox-image-transform', `translate(${x + width * (1 - scale) / 2}px, ${y + height * (1 - scale) / 2}px) scale(${scale})`);
    zoomIn.setAttribute('aria-disabled', String(scale >= 8));
    zoomOut.setAttribute('aria-disabled', String(scale <= 1));
  }

  function zoom(factor: number, from?: Point, to = from) {
    const next = Math.max(1, Math.min(8, scale * factor));
    const change = next / scale;
    if (from && to) {
      const bounds = stage.getBoundingClientRect();
      const center = { x: bounds.left + bounds.width / 2, y: bounds.top + bounds.height / 2 };
      x = (x - from.x + center.x) * change + to.x - center.x;
      y = (y - from.y + center.y) * change + to.y - center.y;
    } else { x *= change; y *= change; }
    scale = next;
    render();
  }

  function pan(dx: number, dy: number) { x += dx; y += dy; render(); }

  function setActive(active: boolean, focus = false) {
    enabled = active;
    toggle.setAttribute('aria-pressed', String(active));
    controls.hidden = !active;
    stage.toggleAttribute('data-capturing', active);
    if (active) {
      render();
      if (focus) stage.focus({ preventScroll: true });
    } else {
      for (const id of pointers.keys()) if (stage.hasPointerCapture(id)) stage.releasePointerCapture(id);
      pointers.clear(); tap = undefined;
      x = y = 0; scale = 1;
      delete stage.dataset.dragging;
      stage.style.removeProperty('--lightbox-image-transform');
    }
  }

  stage.addEventListener('wheel', event => {
    // Modified wheel events include browser zoom and desktop trackpad pinches.
    if (!enabled || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || !event.deltaY || !event.cancelable) return;
    event.preventDefault();
    const unit = event.deltaMode === WheelEvent.DOM_DELTA_PIXEL ? 1 : event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : stage.clientHeight;
    zoom(Math.exp(bounded(-event.deltaY * unit / 350, 1)), { x: event.clientX, y: event.clientY });
  }, { passive: false, signal });

  stage.addEventListener('pointerdown', event => {
    if (!enabled || event.button !== 0 || event.ctrlKey || event.metaKey || pointers.size >= 2) return;
    const point = { x: event.clientX, y: event.clientY };
    tap = pointers.size ? undefined : point;
    pointers.set(event.pointerId, point);
    stage.setPointerCapture(event.pointerId);
    stage.dataset.dragging = '';
  }, { signal });

  stage.addEventListener('pointermove', event => {
    const from = pointers.get(event.pointerId);
    if (!from) return;
    const to = { x: event.clientX, y: event.clientY };
    if (tap && distance(tap, to) > 5) tap = undefined;
    pointers.set(event.pointerId, to);
    const other = [...pointers].find(([id]) => id !== event.pointerId)?.[1];
    if (other) zoom(Math.max(1, distance(other, to)) / Math.max(1, distance(other, from)), middle(other, from), middle(other, to));
    else pan(to.x - from.x, to.y - from.y);
  }, { signal });

  function release(event: PointerEvent) {
    if (!pointers.delete(event.pointerId)) return;
    if (!pointers.size) delete stage.dataset.dragging;
    if (event.type === 'pointerup' && tap && scale > 1) {
      const bounds = stage.getBoundingClientRect();
      pan(bounds.left + bounds.width / 2 - event.clientX, bounds.top + bounds.height / 2 - event.clientY);
    }
    tap = undefined;
  }
  for (const event of ['pointerup', 'pointercancel', 'lostpointercapture'] as const) stage.addEventListener(event, release, { signal });

  stage.addEventListener('keydown', event => {
    if (!enabled || event.ctrlKey || event.metaKey || event.altKey) return;
    switch (event.key) {
      case '+': case '=': zoom(step); break;
      case '-': zoom(1 / step); break;
      case '0': zoom(1 / scale); break;
      case 'ArrowLeft': pan(48, 0); break;
      case 'ArrowRight': pan(-48, 0); break;
      case 'ArrowUp': pan(0, 48); break;
      case 'ArrowDown': pan(0, -48); break;
      default: return;
    }
    event.preventDefault();
  }, { signal });
  zoomIn.addEventListener('click', () => { if (enabled) zoom(step); }, { signal });
  zoomOut.addEventListener('click', () => { if (enabled) zoom(1 / step); }, { signal });

  return { get active() { return enabled; }, setActive, resize: render };
}
