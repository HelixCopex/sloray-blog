export function measureEditorSource(body: HTMLTextAreaElement, mirror: HTMLElement) {
  const style = getComputedStyle(body);
  Object.assign(mirror.style, {
    width: `${body.clientWidth}px`, letterSpacing: style.letterSpacing, direction: style.direction,
  });
  const source = document.createTextNode(body.value + '\u200b');
  mirror.replaceChildren(source);
  const origin = mirror.getBoundingClientRect();
  const range = document.createRange();
  return (offset: number) => {
    range.setStart(source, offset);
    range.setEnd(source, offset + 1);
    const rect = range.getBoundingClientRect();
    return { x: rect.right - origin.left, y: (rect.top + rect.bottom) / 2 - origin.top };
  };
}

/** Keep the first visible source row in place when a view-only projection changes wrapping. */
export function preserveEditorSourcePosition(body: HTMLTextAreaElement, offset: (position: number) => number, update: () => void) {
  const top = body.scrollTop;
  if (!top || !body.clientWidth) { update(); return; }
  const mirror = document.createElement('div');
  mirror.className = 'editor-source-measure';
  mirror.setAttribute('aria-hidden', 'true');
  body.after(mirror);
  try {
    const before = measureEditorSource(body, mirror);
    let first = 0, last = body.value.length;
    while (first < last) {
      const middle = (first + last) >> 1;
      if (before(middle).y < top) first = middle + 1;
      else last = middle;
    }
    const gap = before(first).y - top;
    update();
    body.scrollTop = measureEditorSource(body, mirror)(offset(first)).y - gap;
  } finally { mirror.remove(); }
}
