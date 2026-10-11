/** Exact line comparison with bounded memory and output; unchanged lines stay hidden. */
export interface DiffRow {
  kind: 'add' | 'remove' | 'skip';
  text: string;
  oldLine?: number;
  newLine?: number;
  ending?: string;
}
export interface LineDiff { rows: DiffRow[]; added: number; removed: number; tooLarge: boolean }
const lines = (text: string) => text.match(/[^\n]*\n|[^\n]+$/g) ?? [];

export function lineDiff(before: string, after: string, maxCells = 2_000_000): LineDiff {
  const result: LineDiff = { rows: [], added: 0, removed: 0, tooLarge: false };
  if (before === after) return result;
  const old = lines(before), next = lines(after);
  let start = 0, end = 0;
  while (start < old.length && start < next.length && old[start] === next[start]) start++;
  while (end < old.length - start && end < next.length - start && old[old.length - end - 1] === next[next.length - end - 1]) end++;
  const a = old.slice(start, old.length - end), b = next.slice(start, next.length - end);
  if (a.length + b.length > 2000 || (a.length + 1) * (b.length + 1) > maxCells) return { ...result, tooLarge: true };
  const width = b.length + 1;
  const table = new Uint32Array((a.length + 1) * width);
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      table[i * width + j] = a[i] === b[j] ? 1 + table[(i + 1) * width + j + 1] : Math.max(table[(i + 1) * width + j], table[i * width + j + 1]);
    }
  }
  const skip = () => { if (result.rows.at(-1)?.kind !== 'skip') result.rows.push({kind:'skip',text:'… 未变化的行已省略'}); };
  if (start) skip();
  let i = 0, j = 0;
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) { skip(); i++; j++; continue; }
    const remove = i < a.length && (j === b.length || table[(i + 1) * width + j] >= table[i * width + j + 1]);
    const source = remove ? a[i] : b[j];
    result.rows.push({
      kind: remove ? 'remove' : 'add', text: source.replace(/\r?\n$/, ''),
      oldLine: remove ? start + i + 1 : undefined, newLine: remove ? undefined : start + j + 1,
      ending: source.endsWith('\r\n') ? 'CRLF' : source.endsWith('\n') ? undefined : '无行尾换行',
    });
    if (remove) { i++; result.removed++; } else { j++; result.added++; }
  }
  if (end) skip();
  return result;
}
