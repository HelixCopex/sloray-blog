/** Keep the two editor palettes anchored and inside the visible viewport, including above a mobile keyboard. */
export function bindCommentPickers(form: HTMLFormElement, signal: AbortSignal) {
  for (const trigger of form.querySelectorAll<HTMLButtonElement>('button[popovertarget]')) {
    const panel = trigger.popoverTargetElement as HTMLElement;
    const isMenu = panel.getAttribute('role') === 'menu';
    let facesReady: Promise<void> | undefined;
    const items = () => [...panel.querySelectorAll<HTMLButtonElement>('button')];
    const open = () => panel.matches(':popover-open');
    function place() {
      const rect = trigger.getBoundingClientRect();
      const viewport = window.visualViewport;
      const top = viewport?.offsetTop ?? 0;
      const left = viewport?.offsetLeft ?? 0;
      const bottom = top + (viewport?.height ?? window.innerHeight);
      const right = left + (viewport?.width ?? document.documentElement.clientWidth);
      const below = bottom - rect.bottom - 12;
      const above = rect.top - top - 12;
      const flip = below < (isMenu ? Math.min(panel.scrollHeight, 288) : 288) && above > below;
      panel.style.maxHeight = Math.max(48, Math.min(288, flip ? above : below)) + 'px';
      panel.style.maxWidth = Math.max(0, right - left - 16) + 'px';
      panel.style.left = Math.max(left + 8, Math.min(rect.left, right - panel.offsetWidth - 8)) + 'px';
      const y = flip ? rect.top - panel.offsetHeight - 4 : rect.bottom + 4;
      panel.style.top = Math.max(top + 8, Math.min(y, bottom - panel.offsetHeight - 8)) + 'px';
    }
    function reposition(event: Event) {
      if (open() && !panel.contains(event.target as Node)) place();
    }
    const resize = () => { if (open()) place(); };
    const observer = new ResizeObserver(resize);
    observer.observe(panel);
    signal.addEventListener('abort', () => observer.disconnect(), { once: true });
    document.addEventListener('scroll', reposition, { capture: true, signal });
    window.addEventListener('resize', resize, { signal });
    window.visualViewport?.addEventListener('resize', resize, { signal });
    window.visualViewport?.addEventListener('scroll', resize, { signal });
    let prefix = '', typedAt = 0;
    function show(last = false) {
      panel.showPopover();
      place();
      if (!isMenu) {
        panel.focus({ preventScroll: true });
        facesReady ??= import('./comment-faces').then(({ bindFaces }) => {
          if (!signal.aborted) bindFaces(form, panel, signal);
        }).catch(() => {
          facesReady = undefined;
          panel.querySelector<HTMLElement>('[data-face-status]')!.textContent = '颜文字加载失败，请重新打开。';
        });
        void facesReady.then(() => {
          if (signal.aborted || !open()) return;
          place();
          if (document.activeElement === panel) panel.querySelector<HTMLElement>('button[tabindex="0"]')?.focus();
        });
        return;
      }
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
        const stops = [...panel.querySelectorAll<HTMLElement>('input, select, button:not([tabindex="-1"])')];
        if (isMenu || event.target === (event.shiftKey ? stops[0] : stops.at(-1))) {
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
