const inlineSyntax = /\\[\\\x60*_[\]{}()#+.!~$|>-]|\x60[^\x60]+\x60|\$[^$\n]+\$|!?\[[^\[\]]*\](?:\([^()\s]*\)|\[[^\[\]]*\])|\[[ xX]\]|[*_~]+|\|/g;
const heading = /^ {0,3}(?:#{1,6}(?:\s|$)|(?:=+|-{2,})\s*$)/;
const fenceOpen = /^ {0,3}(\x60{3,}|~{3,}|\$\$(?=\s*$))/;
const fenceClose = /^ {0,3}(\x60{3,}|~{3,}|\$\$)\s*$/;
const prefix = /^ {0,3}(?:> ?)+|^ {0,3}(?:[-+*]|\d{1,9}[.)])(?=\s)|^ {0,3}\[(?:\^)?[^\[\]]+\]:/;

function highlight(source: string) {
  const fragment = document.createDocumentFragment();
  let plain = '';
  let fence: string | undefined;
  function append(text: string, kind?: string) {
    if (!kind) { plain += text; return; }
    if (plain) { fragment.append(plain); plain = ''; }
    const token = document.createElement('span');
    token.dataset.syntax = kind;
    token.textContent = text;
    fragment.append(token);
  }
  for (const line of source.split('\n')) {
    if (fence) {
      const closing = line.match(fenceClose)?.[1];
      append(line, 'code');
      if (closing?.startsWith(fence)) fence = undefined;
    } else if ((fence = line.match(fenceOpen)?.[1])) {
      append(line, 'code');
    } else if (heading.test(line)) {
      append(line, 'heading');
    } else {
      const marker = line.match(prefix)?.[0] ?? '';
      if (marker) append(marker, 'marker');
      const rest = line.slice(marker.length);
      let end = 0;
      for (const match of rest.matchAll(inlineSyntax)) {
        const token = match[0];
        append(rest.slice(end, match.index));
        if (token.startsWith('\\')) append(token);
        else if (/^[\x60$]/.test(token)) append(token, 'code');
        else if (/^!?\[/.test(token) && token.length > 3) append(token, 'link');
        else append(token, 'marker');
        end = match.index + token.length;
      }
      append(rest.slice(end));
    }
    append('\n');
  }
  // Keep the final empty textarea row measurable.
  fragment.append(source.endsWith('\n') ? plain.slice(0, -1) + '\u200b' : plain.slice(0, -1));
  return fragment;
}

export function bindEditorHighlight(body: HTMLTextAreaElement, signal: AbortSignal) {
  const source = body.closest<HTMLElement>('.editor-source')!;
  const layer = source.querySelector<HTMLElement>('.editor-source-highlight')!;
  let rendered: string | undefined;
  let frame = 0;
  let composing = false;
  function scroll() {
    layer.scrollTop = body.scrollTop;
    layer.scrollLeft = body.scrollLeft;
  }
  function update() {
    frame = 0;
    if (composing || body.clientWidth === 0) return;
    layer.style.inlineSize = body.clientWidth + 'px';
    layer.style.blockSize = body.clientHeight + 'px';
    if (rendered !== body.value) {
      rendered = body.value;
      layer.replaceChildren(highlight(rendered));
    }
    source.dataset.highlighted = '';
    scroll();
  }
  function schedule() {
    if (!frame) frame = requestAnimationFrame(update);
  }
  const size = new ResizeObserver(schedule);
  size.observe(body);
  body.addEventListener('input', schedule, { signal });
  body.addEventListener('editor:source-layout', schedule, { signal });
  body.addEventListener('scroll', scroll, { passive: true, signal });
  body.addEventListener('compositionstart', () => {
    composing = true;
    delete source.dataset.highlighted;
  }, { signal });
  body.addEventListener('compositionend', () => {
    composing = false;
    schedule();
  }, { signal });
  signal.addEventListener('abort', () => {
    size.disconnect();
    cancelAnimationFrame(frame);
  }, { once: true });
  schedule();
}
