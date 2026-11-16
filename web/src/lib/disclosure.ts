/** Shared Material expansion for the reading menu and native Markdown details. */
export function enhanceDisclosure(details: HTMLDetailsElement, content: HTMLElement, id: string, enabled = () => true) {
  const summary = details.querySelector<HTMLElement>(':scope > summary')!;
  const controller = new AbortController(), { signal } = controller;
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let expansion: Animation | undefined;
  let fade: Animation | undefined;
  let expanded = details.open;
  const sync = () => {
    summary.setAttribute('aria-expanded', String(expanded));
    details.dataset.expanded = String(expanded);
    // Native closed details remain searchable; only the closing animation needs inert content.
    content.inert = !expanded && details.open;
  };
  const finish = () => {
    expansion?.cancel(); fade?.cancel();
    expansion = undefined; fade = undefined;
    details.open = expanded;
    details.classList.remove('disclosure-moving');
    sync();
  };
  const setOpen = (open: boolean, animate = true) => {
    const from = details.getBoundingClientRect().height;
    const paint = fade ? getComputedStyle(content) : undefined;
    const opacity = paint?.opacity ?? (open ? '0' : '1');
    const transform = paint?.transform ?? (open ? 'translateY(-8px)' : 'none');
    finish();
    expanded = open;
    details.open = open;
    sync();
    if (!animate || !enabled() || reduced.matches) return;
    // Measure the native closed box too: prose details have borders and open-only padding.
    const to = details.getBoundingClientRect().height;
    details.open = true;
    sync();
    details.classList.add('disclosure-moving');
    const easing = getComputedStyle(details).getPropertyValue(open ? '--md-easing-emphasized-decelerate' : '--md-easing-emphasized-accelerate').trim();
    expansion = details.animate([{ height: `${from}px` }, { height: `${to}px` }], {
      duration: open ? 350 : 200, easing, fill: 'both', id,
    });
    fade = content.animate([{ opacity, transform }, { opacity: open ? 1 : 0, transform: 'none' }], {
      duration: open ? 250 : 150, easing, fill: 'both',
    });
    expansion.onfinish = finish;
  };
  summary.addEventListener('click', event => {
    if (!enabled() || event.defaultPrevented || (event.target as Element).closest('a,button,input,select,textarea')) return;
    event.preventDefault(); setOpen(!expanded);
  }, { signal });
  details.addEventListener('keydown', event => {
    if (enabled() && expanded && event.key === 'Escape' && (event.target as Element).closest('details') === details) {
      event.stopPropagation(); setOpen(false); summary.focus();
    }
  }, { signal });
  details.addEventListener('toggle', () => {
    if (!expansion) { expanded = details.open; sync(); }
  }, { signal });
  reduced.addEventListener('change', finish, { signal });
  window.addEventListener('resize', finish, { signal });
  sync();
  return { setOpen, destroy: () => { finish(); controller.abort(); } };
}
