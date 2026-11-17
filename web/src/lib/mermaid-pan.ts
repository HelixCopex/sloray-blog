/** Only the explicit handle captures input; the drawing itself scrolls with the page. */
export function bindMermaidPan(host: HTMLElement, viewport: HTMLElement) {
  const controller = new AbortController(), { signal } = controller;
  const handle = document.createElement('button');
  handle.type = 'button'; handle.className = 'mermaid-pan'; handle.hidden = true;
  handle.setAttribute('aria-label', '拖动图表');
  handle.setAttribute('aria-description', '按住并拖动以平移图表，也可使用滚轮、方向键和翻页键。');
  handle.title = '按住拖动图表，或使用滚轮、方向键';
  viewport.id ||= `mermaid-viewport-${crypto.randomUUID()}`;
  handle.setAttribute('aria-controls', viewport.id);
  handle.innerHTML = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-pan" /></svg><span>拖动图表</span>';
  viewport.parentElement!.append(handle);
  let drag: { id: number; x: number; y: number; left: number; top: number } | undefined;
  const stop = () => {
    const previous = drag; drag = undefined;
    delete handle.dataset.dragging;
    if (previous && handle.hasPointerCapture(previous.id)) handle.releasePointerCapture(previous.id);
  };
  const refresh = () => {
    const overflow = viewport.scrollHeight > viewport.clientHeight + 1 || viewport.scrollWidth > viewport.clientWidth + 1;
    handle.hidden = host.dataset.state !== 'ready' || !overflow;
    if (handle.hidden) stop();
  };
  handle.addEventListener('pointerdown', event => {
    if (event.button !== 0 || !event.isPrimary) return;
    event.preventDefault();
    drag = { id: event.pointerId, x: event.clientX, y: event.clientY, left: viewport.scrollLeft, top: viewport.scrollTop };
    handle.focus({ preventScroll: true });
    handle.setPointerCapture(event.pointerId);
    handle.dataset.dragging = 'true';
  }, { signal });
  handle.addEventListener('pointermove', event => {
    if (!drag || drag.id !== event.pointerId) return;
    viewport.scrollLeft = drag.left - (event.clientX - drag.x);
    viewport.scrollTop = drag.top - (event.clientY - drag.y);
  }, { signal });
  for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) handle.addEventListener(type, stop, { signal });
  window.addEventListener('blur', stop, { signal });
  handle.addEventListener('wheel', event => {
    const unit = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? viewport.clientHeight : 1;
    const { scrollLeft: left, scrollTop: top } = viewport;
    viewport.scrollLeft += event.deltaX * unit; viewport.scrollTop += event.deltaY * unit;
    if (viewport.scrollLeft !== left || viewport.scrollTop !== top) event.preventDefault();
  }, { passive: false, signal });
  handle.addEventListener('keydown', event => {
    const page = viewport.clientHeight * .8;
    const move: Record<string, [number, number]> = {
      ArrowUp: [0, -40], ArrowDown: [0, 40], ArrowLeft: [-40, 0], ArrowRight: [40, 0],
      PageUp: [0, -page], PageDown: [0, page], Home: [-viewport.scrollWidth, -viewport.scrollHeight], End: [viewport.scrollWidth, viewport.scrollHeight],
    };
    if (event.key === 'Escape') { stop(); handle.blur(); return; }
    if (!move[event.key]) return;
    event.preventDefault();
    viewport.scrollLeft += move[event.key][0]; viewport.scrollTop += move[event.key][1];
  }, { signal });
  const resize = new ResizeObserver(refresh); resize.observe(viewport);
  return { refresh, destroy: () => { stop(); controller.abort(); resize.disconnect(); handle.remove(); } };
}
