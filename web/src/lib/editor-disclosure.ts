import { disclosureTiming } from './motion-tokens';

/** Keep the panel mounted while its real height opens or closes. */
export function editorDisclosure(slot: HTMLElement, panel: HTMLElement, button: HTMLElement, signal: AbortSignal) {
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let open = !panel.hidden;
  let motion: Animation | undefined;
  function finish() {
    motion?.cancel();
    motion = undefined;
    delete slot.dataset.disclosing;
    panel.hidden = !open;
    panel.inert = false;
  }
  function set(next: boolean, animate = false) {
    const before = slot.getBoundingClientRect().height;
    open = next;
    finish();
    button.setAttribute('aria-expanded', String(open));
    if (!animate || reduced.matches) return;
    const after = slot.getBoundingClientRect().height;
    if (Math.abs(before - after) < 1) return;
    panel.hidden = false;
    panel.inert = !open;
    slot.dataset.disclosing = '';
    motion = slot.animate([{ height: before + 'px' }, { height: after + 'px' }], {
      ...disclosureTiming(slot, open), id: 'editor-disclosure', fill: 'both',
    });
    motion.onfinish = finish;
  }
  reduced.addEventListener('change', finish, { signal });
  window.addEventListener('resize', finish, { signal });
  signal.addEventListener('abort', finish, { once: true });
  return { set, finish };
}
