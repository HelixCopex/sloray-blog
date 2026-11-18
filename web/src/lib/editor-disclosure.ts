import { animateSpatial, type SpatialAnimation } from './material-spring';

/** Keep the panel mounted while its real height opens or closes. */
export function editorDisclosure(slot: HTMLElement, panel: HTMLElement, button: HTMLElement, signal: AbortSignal) {
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let open = !panel.hidden;
  let motion: SpatialAnimation | undefined;
  function finish() {
    motion?.animation.cancel();
    motion = undefined;
    delete slot.dataset.disclosing;
    panel.hidden = !open;
    panel.inert = false;
  }
  function set(next: boolean, animate = false) {
    const before = slot.getBoundingClientRect().height;
    const velocity = motion?.velocity();
    open = next;
    finish();
    button.setAttribute('aria-expanded', String(open));
    if (!animate || reduced.matches) return;
    const after = slot.getBoundingClientRect().height;
    if (Math.abs(before - after) < 1) return;
    panel.hidden = false;
    panel.inert = !open;
    slot.dataset.disclosing = '';
    motion = animateSpatial(slot, [{ height: before + 'px' }, { height: after + 'px' }],
      [after - before], 'editor-disclosure', 'default', velocity);
    motion.animation.onfinish = finish;
  }
  reduced.addEventListener('change', finish, { signal });
  window.addEventListener('resize', finish, { signal });
  signal.addEventListener('abort', finish, { once: true });
  return { set, finish };
}
