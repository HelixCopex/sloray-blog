import { enhanceDisclosure } from './disclosure';
import { enhanceTocIndicator } from './toc-indicator';
import { chapterMotionFor } from './chapter-motion';
import { navigateFragment } from './fragment-scroll';
import { scrollWithMotion, stopScroll } from './scroll-motion.js';
import { chapterTree, type TocBranch } from './toc-tree';
import { enhanceTocLabel } from './toc-label';

function headingText(heading: HTMLElement) {
  if (!heading.querySelector('math')) return heading.textContent;
  // Native MathML contains both presentation tokens and a TeX annotation. The SSR
  // heading label uses the TeX once, also after the reading menu rebuilds.
  const copy = heading.cloneNode(true) as HTMLElement;
  for (const math of copy.querySelectorAll('math')) {
    const tex = math.querySelector('annotation[encoding="application/x-tex"]');
    if (tex) math.replaceWith(tex.textContent ?? '');
  }
  return copy.textContent;
}

/** 增强 SSR 目录；滚动、字号/图片变化、群岛重载和局部导航均重新同步。 */
class ReadingToc extends HTMLElement {
  private cleanup?: () => void;
  connectedCallback() {
    this.cleanup?.();
    const prose = this.closest('article')?.querySelector<HTMLElement>('[data-page-blocks], .prose');
    if (!prose) return;
    const controller = new AbortController(), { signal } = controller;
    const details = this.querySelector<HTMLDetailsElement>('details')!;
    const list = this.querySelector<HTMLOListElement>('[data-toc-list]')!;
    const current = this.querySelector<HTMLElement>('[data-toc-current]')!;
    const mobile = matchMedia('(max-width: 999px)');
    const nav = list.parentElement!;
    const indicator = enhanceTocIndicator(nav);
    const chapterMotion = chapterMotionFor(prose);
    const labelMotion = enhanceTocLabel(current, () => mobile.matches);
    const disclosure = enhanceDisclosure(details, nav, 'toc-expand', () => mobile.matches);
    const { setOpen } = disclosure;
    const findHeadings = () => [...prose.querySelectorAll<HTMLElement>('h1,h2,h3,h4,h5,h6')];
    let headings = findHeadings(), links = [...list.querySelectorAll<HTMLAnchorElement>('a')], frame = 0, active = '', index = 0, geometryDirty = true;
    const syncMenu = () => setOpen(!mobile.matches, false);
    const update = () => {
      if (!headings.length) return;
      const previousIndex = index;
      // 锚点布局可能落在小数像素；容差防止跳转后仍高亮上一章。
      const threshold = Math.max(mobile.matches ? 112 : 64, parseFloat(getComputedStyle(headings[0]).scrollMarginTop) || 0) + 1;
      // Reading a heading's rectangle forces its entire containing section to
      // lay out. Normal scrolling only needs the current and adjacent headings.
      if (scrollY === 0) index = 0;
      else {
        while (index > 0 && headings[index].getBoundingClientRect().top > threshold) index--;
        while (index + 1 < headings.length && headings[index + 1].getBoundingClientRect().top <= threshold) index++;
      }
      const id = headings[index].id;
      const changed = active !== id;
      if (changed) {
        active = id;
        links.forEach((link, i) => {
          if (i === index) link.setAttribute('aria-current', 'location');
          else link.removeAttribute('aria-current');
        });
        labelMotion.set(headingText(headings[index]) ?? '', index - previousIndex);
      }
      // The marker lives in the list's coordinate space. Page scrolling alone
      // cannot move it; measure only after a chapter or menu layout changes.
      if (!changed && !geometryDirty) return;
      geometryDirty = false;
      indicator.moveTo(links[index], changed);
      // 仅滚动目录自身，避免 scrollIntoView 意外拖动正文。
      const link = links[index];
      if (!mobile.matches || details.open) {
        const top = link.getBoundingClientRect().top - nav.getBoundingClientRect().top + nav.scrollTop - nav.clientTop;
        if (top < nav.scrollTop || top + link.offsetHeight > nav.scrollTop + nav.clientHeight)
          scrollWithMotion(nav, top - nav.clientHeight / 2);
      }
    };
    const queue = () => { if (!frame) frame = requestAnimationFrame(() => { frame = 0; update(); }); };
    const queueLayout = () => { geometryDirty = true; queue(); };
    const rebuild = (next: HTMLElement[]) => {
      headings = next;
      const used = new Set([...document.querySelectorAll<HTMLElement>('[id]')].map(el => el.id));
      const base = Math.min(...headings.map(heading => Number(heading.tagName.slice(1))));
      headings.forEach((heading, i) => {
        if (!heading.id) {
          let id = `reading-heading-${i}`;
          while (used.has(id)) id += '-';
          heading.id = id; used.add(id);
        }
      });
      const branches = chapterTree(headings.map(heading => ({ depth: Number(heading.tagName.slice(1)), slug: heading.id, text: headingText(heading) ?? '' })));
      const render = (branch: TocBranch): HTMLLIElement => {
        const li = document.createElement('li'), link = document.createElement('a');
        li.style.setProperty('--toc-depth', String(branch.depth - base));
        link.href = `#${encodeURIComponent(branch.slug)}`; link.dataset.headingId = branch.slug;
        const number = document.createElement('span'), label = document.createElement('span');
        number.className = 'toc-number'; number.setAttribute('aria-hidden', 'true'); number.textContent = branch.number;
        label.className = 'toc-label'; label.textContent = branch.text;
        link.append(label, number); li.append(link);
        if (branch.children.length) {
          const children = document.createElement('ol'); children.className = 'toc-children';
          children.append(...branch.children.map(render)); li.append(children);
        }
        return li;
      };
      list.replaceChildren(...branches.map(render));
      links = [...list.querySelectorAll<HTMLAnchorElement>('a')];
      this.hidden = headings.length === 0; active = ''; index = 0; update();
    };
    list.addEventListener('click', event => {
      if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      const link = (event.target as Element).closest<HTMLAnchorElement>('a');
      const id = link?.dataset.headingId;
      if (!link || !id || !headings.some(heading => heading.id === id)) return;
      const destination = link.href;
      event.preventDefault();
      if (mobile.matches) setOpen(false);
      void chapterMotion.run(destination, async () => {
        // The menu can rebuild during defocus. Resolve the heading in the current article.
        const heading = headings.find(heading => heading.id === id && prose.contains(heading));
        if (!heading) return;
        const scroller = document.scrollingElement;
        if (scroller) stopScroll(scroller);
        await navigateFragment(destination, link);
        if (location.href !== destination || !heading.isConnected) return;
        // Repeat clicks on the current hash must also land at the heading.
        heading.scrollIntoView({ behavior: 'instant', block: 'start', inline: 'nearest' });
        heading.tabIndex = -1; heading.focus({ preventScroll: true });
      });
    }, { signal });
    details.addEventListener('toggle', queueLayout, { signal });
    mobile.addEventListener('change', syncMenu, { signal });
    window.addEventListener('scroll', queue, { passive: true, signal });
    window.addEventListener('resize', queueLayout, { signal });
    const resize = new ResizeObserver(queueLayout); resize.observe(prose); resize.observe(list);
    const mutation = new MutationObserver(() => {
      const next = findHeadings();
      // Loading a diagram also changes the article DOM. Keep the reader's focused link in place.
      if (next.length === headings.length && next.every((heading, i) =>
        heading === headings[i] && heading.id === links[i].dataset.headingId && headingText(heading) === links[i].querySelector('.toc-label')?.textContent
      )) return;
      rebuild(next);
    });
    mutation.observe(prose, { subtree: true, childList: true, characterData: true });
    syncMenu();
    // The observer schedules measurements after the first layout. SSR already supplies every link.
    if (headings.length !== links.length || headings.some((h, i) => !h.id || h.id !== links[i].dataset.headingId)) rebuild(headings);
    this.dataset.ready = 'true';
    this.cleanup = () => { stopScroll(nav); disclosure.destroy(); indicator.destroy(); chapterMotion.destroy(); labelMotion.destroy(); controller.abort(); resize.disconnect(); mutation.disconnect(); cancelAnimationFrame(frame); };
  }
  disconnectedCallback() { this.cleanup?.(); }
}
if (!customElements.get('reading-toc')) customElements.define('reading-toc', ReadingToc);
