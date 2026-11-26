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
