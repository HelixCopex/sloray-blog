import { editorDisclosure } from './editor-disclosure';
import { animateSpatial, type SpatialAnimation } from './material-spring';

export function bindEditorTools(editor: HTMLElement, signal: AbortSignal, align: () => void) {
  const form = editor.closest('form')!;
  const shell = editor.parentElement!;
  const fullscreen = editor.querySelector<HTMLButtonElement>('[data-immersive-toggle]')!;
  const fullscreenIcon = fullscreen.querySelector('svg')!;
  const fullscreenSymbol = fullscreenIcon.querySelector('use')!;
  const rail = document.querySelector<HTMLElement>('header.site');
  const desktop = matchMedia('(min-width: 1000px)');
  const notesToggle = editor.querySelector<HTMLButtonElement>('[data-notes-toggle]')!;
  const notes = editor.querySelector<HTMLElement>('#editor-notes')!;
  const note = notes.querySelector('textarea')!;
  const dot = notesToggle.querySelector<HTMLElement>('.editor-note-dot')!;
  const disclosure = editorDisclosure(notes.parentElement!, notes, notesToggle, signal);
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const background: HTMLElement[] = [];
  let motion: SpatialAnimation | undefined;
  let railMotion: SpatialAnimation | undefined;
  let immersive = false;

  function lock() {
    if (shell.hasAttribute('data-immersive-lock')) return;
    shell.style.blockSize = shell.getBoundingClientRect().height + 'px';
    shell.dataset.immersiveLock = '';
    // The Dock and its dialogs remain available while the same form stays mounted.
    for (let node = editor; node.parentElement && node !== document.body; node = node.parentElement) {
      for (const element of node.parentElement.children) {
        if (!(element instanceof HTMLElement) || element === node || element.inert
          || element.matches('toast-stack,dialog,media-picker') || element.querySelector('site-dock,dialog')) continue;
        element.inert = true;
        background.push(element);
      }
    }
  }

  function clearMotion() {
    motion?.animation.cancel();
    railMotion?.animation.cancel();
    motion = railMotion = undefined;
    delete editor.dataset.immersiveMoving;
  }

  function settle() {
    clearMotion();
    if (!immersive) {
      delete shell.dataset.immersiveLock;
      shell.style.removeProperty('block-size');
      for (const element of background.splice(0)) element.inert = false;
    }
    align();
  }

  function measure() {
    const { x, y, width, height } = editor.getBoundingClientRect();
    const style = getComputedStyle(editor);
    return {
      bounds: [x, y, width, height],
      frame: {
        left: x + 'px', top: y + 'px', width: width + 'px', height: height + 'px',
        padding: style.padding, borderRadius: style.borderRadius,
      },
    };
  }

  function setImmersive(open: boolean, animate = true) {
    const before = measure();
    const velocity = motion?.velocity();
    const sidebar = desktop.matches ? rail : null;
    const railStart = sidebar?.getBoundingClientRect();
    const railVelocity = railMotion?.velocity();
    clearMotion();
    editor.dispatchEvent(new Event('editor:surface-change'));
    immersive = open;
    if (open) lock();
    editor.toggleAttribute('data-immersive', open);
    const icon = open ? 'fullscreen_exit' : 'fullscreen';
    fullscreenIcon.dataset.icon = icon;
    fullscreenSymbol.setAttribute('href', '#mi-' + icon);
    fullscreen.setAttribute('aria-pressed', String(open));
    fullscreen.title = open ? '退出沉浸编辑（Esc）' : '展开沉浸编辑';
    if (!animate || reduced.matches) { settle(); return; }

    const after = measure();
    editor.dataset.immersiveMoving = '';
    const displacement = after.bounds.map((value, index) => value - before.bounds[index]);
    motion = animateSpatial(editor, [before.frame, after.frame], displacement, 'editor-immersive', 'slow', velocity);
    if (sidebar && railStart) {
      const { x, y } = sidebar.getBoundingClientRect();
      const dx = x - railStart.x, dy = y - railStart.y;
      if (dx || dy) {
        railMotion = animateSpatial(sidebar, [{ translate: `${-dx}px ${-dy}px` }, { translate: '0px 0px' }],
          [dx, dy], 'editor-immersive-rail', 'default', railVelocity);
        railMotion.animation.startTime = motion.animation.startTime = document.timeline.currentTime;
      }
    }
    motion.animation.onfinish = settle;
  }

  fullscreen.addEventListener('click', () => setImmersive(!immersive), { signal });
  document.addEventListener('keydown', event => {
    if (event.key !== 'Escape' || event.defaultPrevented || document.querySelector('dialog:modal')
      || !immersive || document.querySelector('site-dock[data-expanded="true"], #dock-search-form:popover-open')) return;
    event.preventDefault();
    setImmersive(false);
    fullscreen.focus({ preventScroll: true });
  }, { signal });
  form.addEventListener('invalid', event => {
    if ((immersive || motion) && (!(event.target instanceof Node) || !editor.contains(event.target))) setImmersive(false, false);
  }, { capture: true, signal });
  notesToggle.addEventListener('click', () => {
    const open = notesToggle.getAttribute('aria-expanded') === 'false';
    disclosure.set(open, true);
    if (open) note.focus({ preventScroll: true });
    else notesToggle.focus({ preventScroll: true });
  }, { signal });
  note.addEventListener('input', () => { dot.hidden = !note.value.trim(); }, { signal });
  reduced.addEventListener('change', () => { if (motion) settle(); }, { signal });
  window.addEventListener('resize', () => { if (motion) settle(); }, { signal });
  signal.addEventListener('abort', () => {
    immersive = false;
    editor.removeAttribute('data-immersive');
    settle();
  }, { once: true });
}
