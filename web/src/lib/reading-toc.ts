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
    const prose = this.closest('article')?.querySelector<HTMLElement>('.prose');
    if (!prose) return;
    const controller = new AbortController(), { signal } = controller;
    const details = this.querySelector<HTMLDetailsElement>('details')!;
    const list = this.querySelector<HTMLOListElement>('[data-toc-list]')!;
    const current = this.querySelector<HTMLElement>('[data-toc-current]')!;
    const mobile = matchMedia('(max-width: 999px)');
    const reduced = matchMedia('(prefers-reduced-motion: reduce)');
    const nav = list.parentElement!;
    const summary = details.querySelector('summary')!;
    let expansion: Animation | undefined;
    let fade: Animation | undefined;
    let expanded = details.open;
    const finishExpansion = () => {
      expansion?.cancel(); fade?.cancel();
      expansion = undefined; fade = undefined;
      details.open = expanded;
      details.classList.remove('disclosure-moving');
      nav.inert = !expanded;
    };
    const setOpen = (open: boolean, animate = true) => {
      const from = details.getBoundingClientRect().height;
      finishExpansion();
      expanded = open;
      summary.setAttribute('aria-expanded', String(open));
      details.dataset.expanded = String(open);
      nav.inert = !open;
      if (!animate || !mobile.matches || reduced.matches) { details.open = open; return; }
      details.open = true;
      const to = open ? details.getBoundingClientRect().height : summary.getBoundingClientRect().height;
      details.classList.add('disclosure-moving');
      const easing = getComputedStyle(details).getPropertyValue(open ? '--md-easing-emphasized-decelerate' : '--md-easing-emphasized-accelerate').trim();
      expansion = details.animate([{ height: `${from}px` }, { height: `${to}px` }], {
        duration: open ? 350 : 200, easing, id: 'toc-expand',
      });
      fade = nav.animate(open ? [{opacity:0, transform:'translateY(-8px)'}, {opacity:1, transform:'none'}] : [{opacity:1}, {opacity:0}], { duration: open ? 250 : 150, easing, fill: 'both' });
      expansion.onfinish = finishExpansion;
    };
    summary.addEventListener('click', event => {
      if (!mobile.matches) return;
      event.preventDefault(); setOpen(!expanded);
    }, { signal });
    reduced.addEventListener('change', finishExpansion, { signal });
    const findHeadings = () => [...prose.querySelectorAll<HTMLElement>('h2,h3,h4,h5,h6')];
    let headings = findHeadings(), links = [...list.querySelectorAll<HTMLAnchorElement>('a')], frame = 0, active = '', index = 0;
    const syncMenu = () => setOpen(!mobile.matches, false);
    const update = () => {
      if (!headings.length) return;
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
      if (active === id) return;
      active = id;
      links.forEach((link, i) => {
        if (i === index) link.setAttribute('aria-current', 'location');
        else link.removeAttribute('aria-current');
      });
      current.textContent = headingText(headings[index]);
      // 仅滚动目录自身，避免 scrollIntoView 意外拖动正文。
      const link = links[index], nav = list.parentElement!;
      if (!mobile.matches || details.open) {
        const top = link.offsetTop - nav.offsetTop;
        if (top < nav.scrollTop || top + link.offsetHeight > nav.scrollTop + nav.clientHeight)
          nav.scrollTop = Math.max(0, top - nav.clientHeight / 2);
      }
    };
    const queue = () => { if (!frame) frame = requestAnimationFrame(() => { frame = 0; update(); }); };
    const rebuild = (next: HTMLElement[]) => {
      headings = next;
      const used = new Set([...document.querySelectorAll<HTMLElement>('[id]')].map(el => el.id));
      const base = Math.min(...headings.map(heading => Number(heading.tagName.slice(1))));
      links = headings.map((heading, i) => {
        if (!heading.id) {
          let id = `reading-heading-${i}`;
          while (used.has(id)) id += '-';
          heading.id = id; used.add(id);
        }
        const li = document.createElement('li'), link = document.createElement('a');
        li.style.setProperty('--toc-depth', String(Number(heading.tagName.slice(1)) - base));
        link.href = `#${encodeURIComponent(heading.id)}`; link.dataset.headingId = heading.id;
        link.textContent = headingText(heading); li.append(link); return link;
      });
      list.replaceChildren(...links.map(link => link.parentElement!));
      this.hidden = headings.length === 0; active = ''; index = 0; update();
    };
    list.addEventListener('click', event => {
      const link = (event.target as Element).closest<HTMLAnchorElement>('a');
      const heading = link && document.getElementById(link.dataset.headingId!);
      if (!heading) return;
      if (mobile.matches) setOpen(false, false);
      // 原生锚点保留 URL 和历史；标题接收焦点，键盘阅读可直接继续。
      heading.tabIndex = -1; heading.focus({ preventScroll: true });
    }, { signal });
    details.addEventListener('keydown', event => {
      if (mobile.matches && event.key === 'Escape') { setOpen(false); summary.focus(); }
    }, { signal });
    details.addEventListener('toggle', queue, { signal });
    mobile.addEventListener('change', syncMenu, { signal });
    window.addEventListener('scroll', queue, { passive: true, signal });
    window.addEventListener('resize', () => { finishExpansion(); queue(); }, { signal });
    const resize = new ResizeObserver(queue); resize.observe(prose);
    const mutation = new MutationObserver(() => {
      const next = findHeadings();
      // Loading a diagram also changes the article DOM. Keep the reader's focused link in place.
      if (next.length === headings.length && next.every((heading, i) =>
        heading === headings[i] && heading.id === links[i].dataset.headingId && headingText(heading) === links[i].textContent
      )) return;
      rebuild(next);
    });
    mutation.observe(prose, { subtree: true, childList: true, characterData: true });
    syncMenu();
    // The observer schedules measurements after the first layout. SSR already supplies every link.
    if (headings.length !== links.length || headings.some((h, i) => !h.id || h.id !== links[i].dataset.headingId)) rebuild(headings);
    this.dataset.ready = 'true';
    this.cleanup = () => { finishExpansion(); controller.abort(); resize.disconnect(); mutation.disconnect(); cancelAnimationFrame(frame); };
  }
  disconnectedCallback() { this.cleanup?.(); }
}
if (!customElements.get('reading-toc')) customElements.define('reading-toc', ReadingToc);
