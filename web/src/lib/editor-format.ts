type Insertion = { text: string; start: number; end: number };
type Template = (selection: string) => Insertion;

function wrap(before: string, after: string, placeholder: string): Template {
  return selection => {
    const text = selection || placeholder;
    return { text: before + text + after, start: before.length, end: before.length + text.length };
  };
}

function prefixLines(prefix: string | ((index: number) => string), selection: string, placeholder: string): Insertion {
  const text = (selection || placeholder).split('\n').map((line, index) => {
    return line ? (typeof prefix === 'string' ? prefix : prefix(index)) + line : line;
  }).join('\n');
  return { text, start: selection ? 0 : text.length - placeholder.length, end: text.length };
}

function backticks(selection: string, min: number) {
  let length = min;
  for (const run of selection.matchAll(/`+/g)) length = Math.max(length, run[0].length + 1);
  return '`'.repeat(length);
}

function endOfLine(value: string, offset: number) {
  const next = value.indexOf('\n', offset);
  return next < 0 ? value.length : next;
}

const inline: Record<string, Template> = {
  bold: wrap('**', '**', '粗体文字'),
  italic: wrap('*', '*', '斜体文字'),
  strike: wrap('~~', '~~', '删除线文字'),
  link: selection => {
    const label = selection || '链接文字', url = 'https://';
    const text = `[${label}](${url})`;
    return selection ? { text, start: label.length + 3, end: text.length - 1 } : { text, start: 1, end: label.length + 1 };
  },
  image: wrap('![', '](https://)', '图片描述'),
  code: selection => {
    const delimiter = backticks(selection, 1);
    const space = selection.startsWith('`') || selection.endsWith('`') ? ' ' : '';
    return wrap(delimiter + space, space + delimiter, '代码')(selection);
  },
};

const lines: Record<string, Template> = {
  heading: selection => prefixLines('## ', selection, '小节标题'),
  subheading: selection => prefixLines('### ', selection, '子标题'),
  list: selection => prefixLines('- ', selection, '列表项'),
  ordered: selection => prefixLines(index => `${index + 1}. `, selection, '列表项'),
  tasks: selection => prefixLines('- [ ] ', selection, '任务'),
  quote: selection => prefixLines('> ', selection, '引用文字'),
};

const blocks: Record<string, Template> = {
  fence: selection => {
    const fence = backticks(selection, 3);
    return wrap(fence + '\n', '\n' + fence, '代码')(selection);
  },
  table: () => ({ text: '| 列一 | 列二 |\n| --- | --- |\n| 内容 | 内容 |', start: 2, end: 4 }),
  rule: () => ({ text: '---', start: 3, end: 3 }),
  math: wrap('$$\n', '\n$$', 'x^2'),
};

export function formatBody(body: HTMLTextAreaElement, action: string) {
  let start = body.selectionStart, end = body.selectionEnd;
  const value = body.value;
  let insertion: Insertion;
  if (lines[action]) {
    const wholeLines = start !== end && value[end - 1] === '\n';
    start = start ? value.lastIndexOf('\n', start - 1) + 1 : 0;
    if (!wholeLines) end = endOfLine(value, end);
    insertion = lines[action](value.slice(start, end));
  } else if (blocks[action]) {
    if (start === end || action === 'table' || action === 'rule') start = end = endOfLine(value, end);
    const before = /(?:^|\n)\n$/.test(value.slice(0, start)) || start === 0 ? '' : value[start - 1] === '\n' ? '\n' : '\n\n';
    const after = value.slice(end).startsWith('\n\n') || end === value.length ? '' : value[end] === '\n' ? '\n' : '\n\n';
    insertion = blocks[action](value.slice(start, end));
    insertion = { text: before + insertion.text + after, start: before.length + insertion.start, end: before.length + insertion.end };
  } else if (inline[action]) {
    insertion = inline[action](value.slice(start, end));
  } else return;

  insertBodyText(body, start, end, insertion.text);
  body.setSelectionRange(start + insertion.start, start + insertion.end);
}

export function insertBodyText(body: HTMLTextAreaElement, start: number, end: number, text: string) {
  body.focus({ preventScroll: true });
  body.setSelectionRange(start, end);
  // Native insertText keeps toolbar changes in the textarea's Undo history.
  if (!document.execCommand('insertText', false, text)) {
    body.setRangeText(text, start, end, 'end');
    body.dispatchEvent(new Event('input', { bubbles: true }));
  }
}
