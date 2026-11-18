import { animateSpatial, defaultEffectsTiming, type SpatialAnimation } from './material-spring';

export function mediaDialogMotion(dialog: HTMLDialogElement) {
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
    if (requested || !dialog.open) return;
    dialog.close();
    if (restoreFocus && opener?.checkVisibility()) opener.focus({ preventScroll: true });
    opener = undefined;
  }

  function change(open: boolean, origin?: HTMLElement) {
    if (requested === open) return;
    requested = open;
    opener = origin ?? opener;
    const wasOpen = dialog.open;
    if (open && !wasOpen) dialog.showModal();
    if (reduced.matches) { settle(); return; }

    const style = getComputedStyle(dialog);
    const fromY = wasOpen ? parseFloat(style.translate.split(' ')[1]) || 0 : 16;
    const toY = open ? 0 : 16;
    const fromOpacity = wasOpen ? Number(style.opacity) : 0;
    const hiddenBlur = `blur(${style.getPropertyValue('--content-focus-blur').trim()})`;
    const fromFilter = wasOpen && style.filter !== 'none' ? style.filter : wasOpen ? 'blur(0px)' : hiddenBlur;
    const scrim = wasOpen ? Number(getComputedStyle(dialog, '::backdrop').opacity) : 0;
    const velocity = spatial?.velocity();
    clear();
    const phase = open ? 'enter' : 'exit';
    spatial = animateSpatial(dialog, [{ translate: `0 ${fromY}px` }, { translate: `0 ${toY}px` }],
      [toY - fromY], `media-dialog-${phase}`, 'default', velocity);
    effects = [
      dialog.animate([{ opacity: fromOpacity, filter: fromFilter }, { opacity: open ? 1 : 0, filter: open ? 'blur(0px)' : hiddenBlur }],
        { ...defaultEffectsTiming, id: `media-focus-${phase}` }),
      dialog.animate([{ opacity: scrim }, { opacity: open ? 1 : 0 }],
        { ...defaultEffectsTiming, pseudoElement: '::backdrop', id: `media-scrim-${phase}` }),
    ];
    const start = document.timeline.currentTime;
    for (const animation of [spatial.animation, ...effects]) animation.startTime = start;
    spatial.animation.onfinish = () => settle();
  }

  const close = () => change(false);
  dialog.querySelector('[data-close-media]')!.addEventListener('click', close, { signal });
  dialog.addEventListener('cancel', event => { event.preventDefault(); close(); }, { signal });
  dialog.addEventListener('close', () => { if (!dialog.open) { requested = false; clear(); } }, { signal });
  reduced.addEventListener('change', () => { if (reduced.matches) settle(); }, { signal });
  document.addEventListener('astro:before-swap', () => {
    requested = false;
    settle(false);
    controller.abort();
  }, { once: true, signal });
  return { open: (origin: HTMLElement) => change(true, origin), close };
}
