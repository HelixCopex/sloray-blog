interface PreviewBlock { element: HTMLElement; start: number; end: number }
interface Anchor { source: number; preview: number }

function measureSource(body: HTMLTextAreaElement, blocks: PreviewBlock[], mirror: HTMLElement) {
  const style = getComputedStyle(body);
  Object.assign(mirror.style, {
    width: `${body.clientWidth}px`, font: style.font, letterSpacing: style.letterSpacing,
    padding: style.padding, tabSize: style.tabSize, direction: style.direction,
  });
  const source = document.createTextNode(body.value);
  mirror.replaceChildren(source);
  const top = mirror.getBoundingClientRect().top + parseFloat(style.paddingTop);
  const range = document.createRange();
  return blocks.map(({start}) => {
    range.setStart(source, start);
    range.setEnd(source, start + 1);
    return Math.max(0, range.getBoundingClientRect().top - top);
  });
}

function locate(anchors: Anchor[], from: keyof Anchor, to: keyof Anchor, offset: number) {
  let low = 0, high = anchors.length - 1;
  while (high - low > 1) {
    const middle = (low + high) >> 1;
    if (anchors[middle][from] <= offset) low = middle;
    else high = middle;
  }
  const first = anchors[low], last = anchors[high];
  const fraction = Math.min(1, Math.max(0, (offset - first[from]) / (last[from] - first[from] || 1)));
  return first[to] + (last[to] - first[to]) * fraction;
}

/** Link rendered block boundaries to the actual wrapped rows of the native textarea. */
export function bindEditorScroll(body: HTMLTextAreaElement, preview: HTMLElement, columns: HTMLElement, signal: AbortSignal) {
  const mirror = document.createElement('div'); mirror.className = 'editor-source-measure';
  mirror.setAttribute('aria-hidden', 'true'); columns.append(mirror);
  let rendered = '', blocks: PreviewBlock[] = [], sourceRows: number[] | undefined;
  let active: HTMLElement | undefined, selectionFrame = 0, scrollFrame = 0;
  let anchors: Anchor[] | undefined;
  let pending: 'source' | 'preview';
  const synchronized = new WeakMap<HTMLElement, number>();
  const split = () => columns.dataset.view === 'split' && body.clientHeight > 0 && preview.clientHeight > 0;
  const matching = () => split() && rendered === body.value;
  const invalidate = () => { anchors = undefined; };
  const observer = new ResizeObserver(invalidate);
  const sourceObserver = new ResizeObserver(() => { sourceRows = undefined; invalidate(); });
  sourceObserver.observe(body);
  document.fonts.addEventListener('loadingdone', () => { sourceRows = undefined; invalidate(); }, { signal });

  function getAnchors() {
    if (anchors) return anchors;
    sourceRows ??= measureSource(body, blocks, mirror);
    const maxSource = body.scrollHeight - body.clientHeight, maxPreview = preview.scrollHeight - preview.clientHeight;
    const previewTop = preview.getBoundingClientRect().top + preview.clientTop + parseFloat(getComputedStyle(preview).paddingTop);
    const result: Anchor[] = [{ source: 0, preview: 0 }];
    for (const [index, block] of blocks.entries()) {
      const source = sourceRows[index], target = block.element.getBoundingClientRect().top - previewTop + preview.scrollTop;
      const previous = result.at(-1)!;
      if (source > previous.source && target > previous.preview && source < maxSource && target < maxPreview) {
        result.push({source, preview: target});
      }
    }
    result.push({ source: maxSource, preview: maxPreview });
    return anchors = result;
  }

  function setScroll(element: HTMLElement, top: number) {
    if (Math.abs(element.scrollTop - top) < 1) return;
    element.scrollTop = top;
    synchronized.set(element, element.scrollTop);
  }

  function follow(from: keyof Anchor) {
    if (!matching()) return;
    const to = from === 'source' ? 'preview' : 'source';
    const position = from === 'source' ? body.scrollTop : preview.scrollTop;
    setScroll(to === 'source' ? body : preview, locate(getAnchors(), from, to, position));
  }

  for (const [element, side] of [[body, 'source'], [preview, 'preview']] as const) {
    element.addEventListener('scroll', () => {
      const expected = synchronized.get(element);
      synchronized.delete(element);
      if (expected !== undefined && Math.abs(expected - element.scrollTop) < 1) return;
      pending = side;
      if (!scrollFrame) scrollFrame = requestAnimationFrame(() => { scrollFrame = 0; follow(pending); });
    }, { passive: true, signal });
  }

  function selectBlock() {
    if (selectionFrame) return;
    selectionFrame = requestAnimationFrame(() => {
      selectionFrame = 0;
      if (!matching() || document.activeElement !== body) return;
      const offset = body.selectionDirection === 'backward' ? body.selectionStart : body.selectionEnd;
      let low = 0, high = blocks.length;
      while (low < high) {
        const middle = (low + high) >> 1;
        if (blocks[middle].start <= offset) low = middle + 1;
        else high = middle;
      }
      const block = blocks[low - 1];
      const element = block && (offset <= block.end || /^\s*$/.test(rendered.slice(block.end, offset))) ? block.element : undefined;
      if (element !== active) {
        active?.removeAttribute('data-editor-active');
        active = element;
        active?.setAttribute('data-editor-active', '');
      }
      if (!active) return;
      const bounds = active.getBoundingClientRect(), viewport = preview.getBoundingClientRect();
      if (bounds.bottom <= viewport.top || bounds.top >= viewport.bottom) {
        setScroll(preview, preview.scrollTop + bounds.top - viewport.top - 12);
      }
    });
  }

  for (const event of ['selectionchange', 'focus', 'pointerup', 'keyup']) body.addEventListener(event, selectBlock, { signal });
  signal.addEventListener('abort', () => {
    observer.disconnect(); sourceObserver.disconnect();
    cancelAnimationFrame(selectionFrame); cancelAnimationFrame(scrollFrame);
    mirror.remove();
  }, { once: true });

  return {
    refresh() {
      rendered = body.value;
      active = undefined;
      sourceRows = undefined;
      observer.disconnect();
      observer.observe(preview);
      blocks = [...preview.querySelectorAll<HTMLElement>(':scope > [data-source-start]')].flatMap(element => {
        const start = Number(element.dataset.sourceStart), end = Number(element.dataset.sourceEnd);
        return start < end && end <= rendered.length ? [{ element, start, end }] : [];
      }).sort((a, b) => a.start - b.start);
      for (const { element } of blocks) observer.observe(element);
      invalidate();
      if (body.scrollTop > 0 || document.activeElement === body) follow('source');
      selectBlock();
    },
    viewChanged() {
      sourceRows = undefined;
      invalidate();
      selectBlock();
    },
  };
}
