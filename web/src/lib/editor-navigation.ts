/** Keep unsaved buffers safe without bypassing the shared router and page motion. */
export function guardEditorNavigation(dirty: () => boolean) {
  const controller = new AbortController();
  const { signal } = controller;
  const approve = () => !dirty() || confirm('有尚未保存的内容，确定离开编辑器？');
  const beforeUnload = (event: BeforeUnloadEvent) => { if (dirty()) event.preventDefault(); };
  window.addEventListener('beforeunload', beforeUnload, { signal });
  document.addEventListener('click', event => {
    const link = (event.target as Element).closest<HTMLAnchorElement>('a[href]');
    if (!link || event.defaultPrevented || event.button !== 0 || link.hasAttribute('data-search-open') || link.target === '_blank' || link.hasAttribute('download') || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    const target = new URL(link.href);
    if (target.pathname === location.pathname && target.search === location.search && target.origin === location.origin) return;
    if (!approve()) { event.preventDefault(); event.stopImmediatePropagation(); }
    else if (target.origin !== location.origin || link.hasAttribute('data-astro-reload')) window.removeEventListener('beforeunload', beforeUnload);
  }, { capture: true, signal });
  document.addEventListener('sloray:before-editor-navigation', event => { if (!approve()) event.preventDefault(); }, { signal });

  // Astro's preparation preventDefault falls back to a full reload. Cancel traversal
  // before the router sees it, then restore the history entry with the buffer intact.
  let index = history.state?.index ?? 0;
  let path = location.pathname + location.search;
  let restoring = false;
  document.addEventListener('astro:page-load', () => { index = history.state?.index ?? index; path = location.pathname + location.search; }, { signal });
  document.addEventListener('sloray:before-history', event => {
    if (event.defaultPrevented) return;
    if (restoring) { restoring = false; event.preventDefault(); return; }
    const next = (event as CustomEvent<PopStateEvent>).detail.state?.index;
    if (next === undefined || path === location.pathname + location.search) return;
    if (!approve()) { event.preventDefault(); restoring = true; history.go(index - next); }
    else index = next;
  }, { signal });
  document.addEventListener('astro:before-swap', () => controller.abort(), { once: true, signal });
}
