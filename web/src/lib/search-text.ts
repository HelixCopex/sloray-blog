export const escapePattern = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** Return plain text pieces; callers render matches as elements, never HTML. */
export function highlightSearchTerms(text: string, terms: string[]) {
  const alternatives = terms.filter(Boolean).sort((a, b) => b.length - a.length).map(escapePattern);
  if (!alternatives.length) return [{ text, match: false }];
  const pieces: { text: string; match: boolean }[] = [];
  let offset = 0;
  for (const match of text.matchAll(new RegExp(alternatives.join('|'), 'giu'))) {
    if (offset < match.index) pieces.push({ text: text.slice(offset, match.index), match: false });
    pieces.push({ text: match[0], match: true });
    offset = match.index + match[0].length;
  }
  if (offset < text.length) pieces.push({ text: text.slice(offset), match: false });
  return pieces;
}
