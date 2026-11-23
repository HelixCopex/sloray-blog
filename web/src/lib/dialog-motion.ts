import { animateSpatial, defaultEffectsTiming, type SpatialAnimation } from './material-spring';

/** Native modal motion shared by comments and the media picker. */
export function bindDialogMotion(dialog: HTMLDialogElement, content?: HTMLElement) {
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const controller = new AbortController();
  const { signal } = controller;
  let opener: HTMLElement | undefined;
  let requested = false;
  let spatial: SpatialAnimation | undefined;
  let effects: Animation[] = [];

  function clear() {
    spatial?.animation.cancel();
    spatial = undefined;
    for (const animation of effects) animation.cancel();
    effects = [];
  }

  function settle(restoreFocus = true) {
    clear();
    if (requested && dialog.open) {
      dialog.dataset.dialogPhase = 'open';
      return;
    }
    delete dialog.dataset.dialogPhase;
    if (dialog.open) dialog.close();
    if (content) content.inert = false;
    const trigger = opener;
    opener = undefined;
    if (restoreFocus && trigger?.checkVisibility()) trigger.focus({ preventScroll: true });
  }

  function change(open: boolean, origin?: HTMLElement) {
    const wasOpen = dialog.open;
    if (requested === open && wasOpen === open) return;
    if (!open && (!requested || !wasOpen)) return;
    requested = open;
    opener = origin ?? opener;
    dialog.dataset.dialogPhase = open ? 'opening' : 'closing';
    if (content) content.inert = !open;
    if (open && !wasOpen) dialog.showModal();
    if (reduced.matches) { settle(); return; }

    const style = getComputedStyle(dialog);
    const fromY = wasOpen ? parseFloat(style.translate.split(' ')[1]) || 0 : 16;
    const toY = open ? 0 : 16;
    const fromOpacity = wasOpen ? Number(style.opacity) : 0;
    const hiddenBlur = `blur(${style.getPropertyValue('--content-focus-blur').trim()})`;
    const fromFilter = wasOpen ? (style.filter === 'none' ? 'blur(0px)' : style.filter) : hiddenBlur;
    const scrim = wasOpen ? Number(getComputedStyle(dialog, '::backdrop').opacity) : 0;
    const velocity = spatial?.velocity();
    clear();
    const phase = open ? 'enter' : 'exit';
    const motion = animateSpatial(dialog, [{ translate: `0 ${fromY}px` }, { translate: `0 ${toY}px` }],
      [toY - fromY], `dialog-${phase}`, 'default', velocity);
    spatial = motion;
    effects = [
      dialog.animate([{ opacity: fromOpacity, filter: fromFilter }, { opacity: open ? 1 : 0, filter: open ? 'blur(0px)' : hiddenBlur }],
        { ...defaultEffectsTiming, id: `dialog-focus-${phase}` }),
      dialog.animate([{ opacity: scrim }, { opacity: open ? 1 : 0 }],
        { ...defaultEffectsTiming, pseudoElement: '::backdrop', id: `dialog-scrim-${phase}` }),
    ];
    const start = document.timeline.currentTime;
    for (const animation of [motion.animation, ...effects]) animation.startTime = start;
    motion.animation.onfinish = () => { if (spatial === motion) settle(); };
  }

  function destroy() {
    controller.abort();
    requested = false;
    settle(false);
  }

  dialog.addEventListener('close', () => {
    if (dialog.open) return;
    requested = false;
    settle(false);
  }, { signal });
  reduced.addEventListener('change', () => { if (reduced.matches) settle(); }, { signal });
  document.addEventListener('astro:before-swap', destroy, { once: true, signal });
  return { open: (origin?: HTMLElement) => change(true, origin), close: () => change(false), destroy };
}
