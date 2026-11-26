import { preserveEditorSourcePosition } from './editor-source-measure';

const fullToken = /(?<= thumbnail=)webp:[A-Za-z0-9+/]{96,}={0,2}(?=\}|$)/g;
const shortToken = /webp:…\d+…/g;

const editors = new WeakMap<HTMLTextAreaElement, ReturnType<typeof createProjection>>();

function project(source: string, pattern: RegExp, substitute: (token: string) => string) {
  let shift = 0;
  const edits: { start: number; end: number; offset: number; size: number }[] = [];
  const text = source.replace(pattern, (token: string, start: number) => {
    const replacement = substitute(token);
    if (replacement === token) return token;
    edits.push({ start, end: start + token.length, offset: shift, size: replacement.length });
    shift += replacement.length - token.length;
    return replacement;
  });
  return {
    text,
    offset(position: number) {
      for (const edit of edits) {
        if (position <= edit.start) return position + edit.offset;
        if (position < edit.end) return edit.start + edit.offset + Math.min(position - edit.start, edit.size);
      }
      return position + shift;
    },
    reverseOffset(position: number) {
      for (const edit of edits) {
        const start = edit.start + edit.offset;
        if (position <= start) return position - edit.offset;
        if (position < start + edit.size) return edit.start + Math.min(position - start, edit.end - edit.start);
      }
      return position - shift;
    },
  };
}

function createProjection() {
  const originals = new Map<string, string>();
  const abbreviations = new Map<string, string>();
  function abbreviate(token: string) {
    let alias = abbreviations.get(token);
    if (!alias) {
      alias = `webp:…${originals.size + 1}…`;
      originals.set(alias, token);
      abbreviations.set(token, alias);
    }
    return alias;
  }
  return {
    expanded: false,
    fold: (source: string) => project(source, fullToken, abbreviate),
    expand: (source: string) => project(source, shortToken, token => originals.get(token) ?? token),
    has: (alias: string) => originals.has(alias),
  };
}

export function editorMarkdown(body: HTMLTextAreaElement) {
  return editors.get(body)?.expand(body.value) ?? { text: body.value, reverseOffset: (position: number) => position };
}

export function writeEditorMarkdown(body: HTMLTextAreaElement, markdown: string) {
  const projection = editors.get(body);
  body.value = projection && !projection.expanded ? projection.fold(markdown).text : markdown;
  body.dispatchEvent(new Event('input', { bubbles: true }));
}

export function bindThumbnailSource(body: HTMLTextAreaElement, toggle: HTMLButtonElement, signal: AbortSignal) {
  const projection = createProjection();
  editors.set(body, projection);

  function display(result: ReturnType<typeof project>) {
    if (result.text === body.value) return;
    const { selectionStart, selectionEnd, selectionDirection, scrollTop } = body;
    body.value = result.text;
    body.setSelectionRange(result.offset(selectionStart), result.offset(selectionEnd), selectionDirection);
    body.scrollTop = scrollTop;
  }

  display(projection.fold(body.value));
  const sync = () => { toggle.hidden = !editorMarkdown(body).text.match(fullToken); };
  sync();
  toggle.addEventListener('click', () => {
    projection.expanded = !projection.expanded;
    const result = projection.expanded ? projection.expand(body.value) : projection.fold(body.value);
    preserveEditorSourcePosition(body, result.offset, () => display(result));
    toggle.textContent = projection.expanded ? '折叠 Base64' : '展开 Base64';
    toggle.setAttribute('aria-pressed', String(projection.expanded));
    body.dispatchEvent(new Event('editor:source-layout'));
  }, { signal });

  function selectAliases(inputType = '') {
    let { selectionStart: start, selectionEnd: end } = body;
    for (const { 0: token, index } of body.value.matchAll(shortToken)) {
      if (!projection.has(token)) continue;
      const limit = index + token.length;
      if (start < limit && end > index || start === end && (
        start === limit && inputType === 'deleteContentBackward' || end === index && inputType === 'deleteContentForward'
      )) {
        start = Math.min(start, index);
        end = Math.max(end, limit);
      }
    }
    if (start !== body.selectionStart || end !== body.selectionEnd) body.setSelectionRange(start, end);
  }

  body.addEventListener('beforeinput', event => {
    if (!projection.expanded && !event.inputType.startsWith('history')) selectAliases(event.inputType);
  }, { signal });
  for (const action of ['copy', 'cut'] as const) body.addEventListener(action, event => {
    if (projection.expanded || !event.clipboardData || body.selectionStart === body.selectionEnd) return;
    selectAliases();
    const start = body.selectionStart, end = body.selectionEnd;
    const selected = body.value.slice(start, end);
    const expanded = projection.expand(selected).text;
    if (selected === expanded) return;
    event.clipboardData.setData('text/plain', expanded);
    event.preventDefault();
    if (action === 'cut' && !document.execCommand('delete')) {
      body.setRangeText('', start, end, 'end');
      body.dispatchEvent(new Event('input', { bubbles: true }));
    }
  }, { signal });
  body.addEventListener('input', () => {
    if (!projection.expanded) display(projection.fold(body.value));
    sync();
  }, { signal });
}
