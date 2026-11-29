/** Keep the two editor palettes anchored and inside the visible viewport, including above a mobile keyboard. */
export function bindCommentPickers(form: HTMLFormElement, signal: AbortSignal) {
  for (const trigger of form.querySelectorAll<HTMLButtonElement>('button[popovertarget]')) {
    const panel = trigger.popoverTargetElement as HTMLElement;
    const isMenu = panel.getAttribute('role') === 'menu';
    const items = () => [...panel.querySelectorAll<HTMLButtonElement>('button')];
    const open = () => panel.matches(':popover-open');
    function place() {
      const rect = trigger.getBoundingClientRect();
      const viewport = window.visualViewport;
      const top = viewport?.offsetTop ?? 0;
      const bottom = top + (viewport?.height ?? window.innerHeight);
      const below = bottom - rect.bottom - 12;
      const above = rect.top - top - 12;
      const flip = below < Math.min(panel.scrollHeight, 288) && above > below;
      panel.style.maxHeight = Math.max(48, Math.min(288, flip ? above : below)) + 'px';
      panel.style.left = Math.max(8, Math.min(rect.left, document.documentElement.clientWidth - panel.offsetWidth - 8)) + 'px';
      panel.style.top = (flip ? rect.top - panel.offsetHeight - 4 : rect.bottom + 4) + 'px';
    }
    function reposition(event: Event) {
      if (open() && !panel.contains(event.target as Node)) place();
    }
    const resize = () => { if (open()) place(); };
    document.addEventListener('scroll', reposition, { capture: true, signal });
    window.addEventListener('resize', resize, { signal });
    window.visualViewport?.addEventListener('resize', resize, { signal });
    window.visualViewport?.addEventListener('scroll', resize, { signal });
    let prefix = '', typedAt = 0;
    function show(last = false) {
      panel.showPopover();
      place();
      const buttons = items();
      (last ? buttons.at(-1) : buttons[0])?.focus();
      prefix = '';
    }
    trigger.addEventListener('click', event => {
      event.preventDefault();
      if (open()) panel.hidePopover();
      else show();
    }, { signal });
    trigger.addEventListener('keydown', event => {
      if (!isMenu || !['ArrowDown', 'ArrowUp'].includes(event.key)) return;
      event.preventDefault();
      show(event.key === 'ArrowUp');
    }, { signal });
    form.addEventListener('keydown', event => {
      if (!open()) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        panel.hidePopover();
        trigger.focus();
        return;
      }
      if (!panel.contains(event.target as Node)) return;
      const buttons = items();
      const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
      if (event.key === 'Tab') {
        if (isMenu || index === (event.shiftKey ? 0 : buttons.length - 1)) {
          panel.hidePopover();
          trigger.focus();
        }
        return;
      }
      if (!isMenu) return;
      let next: HTMLButtonElement | undefined;
      switch (event.key) {
        case 'ArrowDown': next = buttons[(index + 1) % buttons.length]; break;
        case 'ArrowUp': next = buttons[(index + buttons.length - 1) % buttons.length]; break;
        case 'Home': next = buttons[0]; break;
        case 'End': next = buttons.at(-1); break;
        default:
          if (event.key.length !== 1 || event.key === ' ' || event.altKey || event.ctrlKey || event.metaKey) return;
          prefix = (performance.now() - typedAt < 700 ? prefix : '') + event.key.toLocaleLowerCase();
          typedAt = performance.now();
          next = [...buttons.slice(index + 1), ...buttons.slice(0, index + 1)]
            .find(button => button.textContent?.trim().toLocaleLowerCase().startsWith(prefix));
      }
      if (next) {
        event.preventDefault();
        next.focus();
      }
    }, { signal });
  }
}
