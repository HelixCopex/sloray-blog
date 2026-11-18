export function bindEditorTools(editor: HTMLElement, signal: AbortSignal) {
  const form = editor.closest('form')!;
  const fullscreen = editor.querySelector<HTMLButtonElement>('[data-immersive-toggle]')!;
  const notesToggle = editor.querySelector<HTMLButtonElement>('[data-notes-toggle]')!;
  const notes = editor.querySelector<HTMLElement>('#editor-notes')!;
  const note = notes.querySelector('textarea')!;
  const dot = notesToggle.querySelector<HTMLElement>('.editor-note-dot')!;
  const background: HTMLElement[] = [];

  function setImmersive(open: boolean) {
    if (open === editor.hasAttribute('data-immersive')) return;
    editor.toggleAttribute('data-immersive', open);
    fullscreen.setAttribute('aria-pressed', String(open));
    fullscreen.title = open ? '退出沉浸编辑（Esc）' : '展开沉浸编辑';
    if (!open) {
      for (const element of background.splice(0)) element.inert = false;
      return;
    }
    // Keep the one active Dock and local dialogs available while the form stays mounted.
    for (let node = editor; node.parentElement && node !== document.body; node = node.parentElement) {
      for (const element of node.parentElement.children) {
        if (!(element instanceof HTMLElement) || element === node || element.inert
          || element.matches('toast-stack,dialog,media-picker') || element.querySelector('site-dock,dialog')) continue;
        element.inert = true;
        background.push(element);
      }
    }
  }

  fullscreen.addEventListener('click', () => setImmersive(!editor.hasAttribute('data-immersive')), { signal });
  document.addEventListener('keydown', event => {
    if (event.key !== 'Escape' || event.defaultPrevented || document.querySelector('dialog:modal')
      || !editor.hasAttribute('data-immersive') || document.querySelector('site-dock[data-expanded="true"], #dock-search-form:popover-open')) return;
    event.preventDefault();
    setImmersive(false);
    fullscreen.focus({ preventScroll: true });
  }, { signal });
  form.addEventListener('invalid', event => {
    if (!(event.target instanceof Node) || !editor.contains(event.target)) setImmersive(false);
  }, { capture: true, signal });
  notesToggle.addEventListener('click', () => {
    notes.hidden = !notes.hidden;
    notesToggle.setAttribute('aria-expanded', String(!notes.hidden));
    if (!notes.hidden) note.focus();
  }, { signal });
  note.addEventListener('input', () => { dot.hidden = !note.value.trim(); }, { signal });
  signal.addEventListener('abort', () => setImmersive(false), { once: true });
}
