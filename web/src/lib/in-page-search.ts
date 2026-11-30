import { chapterMotionFor } from './chapter-motion';
import { stopScroll } from './scroll-motion.js';
import { escapePattern } from './search-text';

const textBlock = 'p, h1, h2, h3, h4, h5, h6, li, dt, dd, th, td, pre, summary, div, section, figcaption';
const ignored = '[hidden], [aria-hidden="true"], script, style, template, annotation, annotation-xml, .mermaid-source, .source-copy-button';
const allMatches = 'dock-search-match';
const currentMatch = 'dock-search-current';

type Match = {
  range: Range;
  slices?: { node: Text; start: number; end: number }[];
  marks?: HTMLElement[];
};

function findMatches(roots: HTMLElement[], query: string, fallback: boolean) {
  const pattern = new RegExp(query.split(/\s+/u).map(escapePattern).join('\\s+'), 'giu');
  const matches: Match[] = [];
  for (const root of roots) {
    let block: Element | null = null;
    let text = '';
    let pieces: { node: Text; start: number; end: number }[] = [];
    const flush = () => {
      let first = 0;
      for (const match of text.matchAll(pattern)) {
        const end = match.index + match[0].length;
        while (pieces[first].end <= match.index) first++;
        let last = first;
        while (pieces[last].end < end) last++;
        const range = document.createRange();
        range.setStart(pieces[first].node, match.index - pieces[first].start);
        range.setEnd(pieces[last].node, end - pieces[last].start);
        const slices = fallback ? pieces.slice(first, last + 1).map(piece => ({
          node: piece.node,
          start: Math.max(0, match.index - piece.start),
          end: Math.min(end, piece.end) - piece.start,
        })) : undefined;
        matches.push({ range, slices });
      }
      text = '';
      pieces = [];
    };
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
      acceptNode(node) {
        if (node instanceof Text) return NodeFilter.FILTER_ACCEPT;
        const element = node as Element;
        if (element.matches(ignored)) return NodeFilter.FILTER_REJECT;
        return element.tagName === 'BR' ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_SKIP;
      },
    });
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (node instanceof Text && node.length) {
        const next = node.parentElement?.closest(textBlock) ?? root;
        if (block !== next) { flush(); block = next; }
        pieces.push({ node, start: text.length, end: text.length + node.length });
        text += node.data;
      } else if (node instanceof HTMLBRElement && text) {
        text += ' ';
      }
    }
    flush();
  }
  return matches;
}

function markMatches(matches: Match[]) {
  // Wrap later matches first so offsets in the same text node remain valid.
  for (let index = matches.length - 1; index >= 0; index--) {
    const match = matches[index];
    const marks = match.slices!.map(({ node, start, end }) => {
      if (end < node.length) node.splitText(end);
      const text = start ? node.splitText(start) : node;
      const mark = document.createElement('mark');
      mark.className = allMatches;
      text.replaceWith(mark);
      mark.append(text);
      return mark;
    });
    match.marks = marks;
    const first = marks[0].firstChild as Text;
    const last = marks[marks.length - 1].firstChild as Text;
    match.range.setStart(first, 0);
    match.range.setEnd(last, last.length);
  }
}

function unmarkMatches(matches: Match[]) {
  const parents = new Set<HTMLElement>();
  for (const match of matches) {
    for (const mark of match.marks ?? []) {
      if (mark.parentElement) parents.add(mark.parentElement);
      mark.replaceWith(...mark.childNodes);
    }
  }
  for (const parent of parents) parent.normalize();
}

function scrollToMatch(range: Range) {
  const target = range.startContainer.parentElement;
  if (!target?.isConnected) return;
  target.closest('cover-summary')?.querySelector<HTMLButtonElement>('button[aria-expanded="false"]:not([hidden])')?.click();
  for (let ancestor = target.closest('details'); ancestor; ancestor = ancestor.parentElement?.closest('details') ?? null) {
    ancestor.open = true;
  }
  const scroller = document.scrollingElement;
  if (scroller) stopScroll(scroller);
  // Lay out the destination chapter and bring the containing table/code cell into view.
  target.scrollIntoView({ behavior: 'instant', block: 'center', inline: 'nearest' });
  const box = range.getClientRects()[0];
  if (box) {
    const viewport = window.visualViewport;
    const center = (viewport?.offsetTop ?? 0) + (viewport?.height ?? innerHeight) / 2;
    window.scrollBy({ top: box.top + box.height / 2 - center, behavior: 'instant' });
  }
  const scrollport = target.closest<HTMLElement>('[data-horizontal-scrollport]');
  const line = range.getClientRects()[0];
  if (scrollport && line) {
    const left = scrollport.getBoundingClientRect().left + scrollport.clientLeft;
    if (line.left < left || line.right > left + scrollport.clientWidth) {
      stopScroll(scrollport);
      scrollport.scrollBy({ left: line.left + line.width / 2 - left - scrollport.clientWidth / 2, behavior: 'instant' });
    }
  }
}

export function bindInPageSearch(prose: HTMLElement, report: (count: number, current: number) => void) {
  const article = prose.closest('.reading-page')!;
  const roots = [...article.querySelectorAll<HTMLElement>('.reading-header h1, .reading-summary'), prose];
  const nativeHighlights = typeof Highlight !== 'undefined' && !!CSS.highlights;
  let matches: Match[] = [];
  let painted: Match | undefined;
  let current = -1;
  let query = '';
  let jumps = new AbortController();
  const observer = new MutationObserver(() => search(query));
  const observe = () => {
    for (const root of roots) observer.observe(root, { subtree: true, childList: true, characterData: true });
  };
  observe();

  function paint() {
    const selected = matches[current];
    if (nativeHighlights) {
      CSS.highlights.delete(currentMatch);
      if (selected) {
        const highlight = new Highlight(selected.range);
        highlight.priority = 1;
        CSS.highlights.set(currentMatch, highlight);
      }
    } else {
      painted?.marks?.forEach(mark => mark.classList.remove(currentMatch));
      selected?.marks?.forEach(mark => mark.classList.add(currentMatch));
      painted = selected;
    }
    report(matches.length, current);
  }

  function search(next: string) {
    jumps.abort();
    jumps = new AbortController();
    query = next.trim();
    if (!nativeHighlights) {
      observer.disconnect();
      unmarkMatches(matches);
    }
    current = -1;
    matches = query ? findMatches(roots, query, !nativeHighlights) : [];
    if (nativeHighlights) {
      CSS.highlights.delete(allMatches);
      if (matches.length) {
        const highlight = new Highlight();
        for (const { range } of matches) highlight.add(range);
        CSS.highlights.set(allMatches, highlight);
      }
    } else {
      markMatches(matches);
      observe();
    }
    paint();
  }

  function step(direction: number) {
    if (!matches.length) return;
    current = current < 0 ? (direction > 0 ? 0 : matches.length - 1)
      : (current + direction + matches.length) % matches.length;
    const match = matches[current];
    const destination = location.href;
    paint();
    void chapterMotionFor(prose).run(destination, async () => scrollToMatch(match.range), jumps.signal);
  }

  return { search, step, destroy: () => {
    jumps.abort();
    observer.disconnect();
    if (nativeHighlights) {
      CSS.highlights.delete(allMatches);
      CSS.highlights.delete(currentMatch);
    } else unmarkMatches(matches);
  } };
}
