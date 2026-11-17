import { motionDuration } from './motion-tokens';

type Frame = { left: string; top: string; width: string; height: string; borderRadius?: string; backgroundColor?: string; color?: string };
type State = {
  dialog: HTMLDialogElement; content: HTMLElement; origin?: HTMLElement; icon: SVGElement;
  layer?: HTMLElement; surface?: HTMLElement; ghost?: SVGElement; animations: Animation[];
  open: boolean; revision: number; finished?: Promise<void>;
};
const frame = (element: Element): Frame => {
  const rect = element.getBoundingClientRect(), style = getComputedStyle(element);
  return { left: `${rect.left}px`, top: `${rect.top}px`, width: `${rect.width}px`, height: `${rect.height}px`, borderRadius: style.borderRadius, backgroundColor: style.backgroundColor, color: style.color };
};
// Only visual proxies scale; the form stays in normal layout and never scales.
function transformed(rect: Frame, base: Frame, radius = rect.borderRadius): Keyframe {
  const x = parseFloat(rect.width) / parseFloat(base.width), y = parseFloat(rect.height) / parseFloat(base.height);
  const corner = (radius ?? '0').endsWith('%') ? parseFloat(radius!) / 100 * parseFloat(rect.width) : parseFloat(radius ?? '0');
  return {
    transform: `translate(${parseFloat(rect.left) - parseFloat(base.left)}px, ${parseFloat(rect.top) - parseFloat(base.top)}px) scale(${x}, ${y})`,
    borderRadius: `${corner / x}px / ${corner / y}px`, backgroundColor: rect.backgroundColor, color: rect.color,
  };
}
const visible = (element?: Element): element is HTMLElement => {
  const rect = element?.getBoundingClientRect();
  return !!element?.isConnected && !!rect && rect.width > 0 && rect.height > 0 && rect.bottom > 0 && rect.top < innerHeight;
};

/** One native modal and one geometry/icon timeline for the comment dialog. */
export class DialogMotion {
  private states = new Map<HTMLDialogElement, State>();
  private reduced = matchMedia('(prefers-reduced-motion: reduce)');
  constructor(host: HTMLElement, signal: AbortSignal) {
    const settle = () => this.states.forEach(state => { if (state.dialog.open) this.settle(state, state.open); });
    window.addEventListener('resize', settle, { signal });
    window.visualViewport?.addEventListener('resize', settle, { signal });
    this.reduced.addEventListener('change', settle, { signal });
    document.addEventListener('astro:before-swap', () => this.destroy(), { signal });
    host.addEventListener('close', event => {
      const state = this.states.get(event.target as HTMLDialogElement);
      if (state && !state.dialog.open) this.settle(state, false, false);
    }, { capture: true, signal });
  }

  open(dialog: HTMLDialogElement, origin?: HTMLElement) {
    for (const other of this.states.values()) if (other.dialog !== dialog && other.dialog.open) this.settle(other, false, false);
    let state = this.states.get(dialog);
    if (!state) {
      state = { dialog, content: dialog.querySelector<HTMLElement>('.action-dialog-content')!, icon: dialog.querySelector<SVGElement>('.action-dialog-title > .icon')!, animations: [], open: true, revision: 0 };
      this.states.set(dialog, state);
    }
    if (dialog.open && state.open) return;
    state.origin = origin ?? state.origin ?? document.querySelector<HTMLElement>('[data-comment-open]') ?? undefined;
    state.open = true;
    if (!dialog.open) { dialog.dataset.dialogPhase = 'opening'; dialog.showModal(); }
    void this.play(state, true);
  }

  close(dialog: HTMLDialogElement) {
    const state = this.states.get(dialog);
    if (!state || !dialog.open) { dialog.close(); return Promise.resolve(); }
    if (!state.open) return state.finished ?? Promise.resolve();
    state.open = false;
    return this.play(state, false);
  }

  private play(state: State, open: boolean) {
    const { dialog, content, origin, icon } = state;
    const revision = ++state.revision;
    const previousSurface = state.surface && frame(state.surface), previousIcon = state.ghost && frame(state.ghost);
    const previousRadius = state.surface && getComputedStyle(state.surface).borderRadius;
    const opacity = getComputedStyle(content).opacity;
    state.animations.forEach(animation => animation.cancel()); state.animations = [];
    if (this.reduced.matches || !visible(origin)) { this.settle(state, open); return Promise.resolve(); }
    const source = frame(origin), sourceIcon = frame(origin.querySelector('.icon') ?? origin);
    // Measure the final surface before making the real dialog transparent.
    delete dialog.dataset.morphing;
    const destination = frame(dialog), destinationIcon = frame(icon);
    dialog.dataset.dialogPhase = open ? 'opening' : 'closing';
    dialog.dataset.morphing = ''; origin.dataset.dialogOriginHidden = '';
    content.inert = !open;
    if (!state.layer) {
      state.layer = document.createElement('div'); state.layer.className = 'dialog-morph-layer';
      state.layer.setAttribute('aria-hidden', 'true'); state.layer.inert = true;
      state.surface = document.createElement('div'); state.surface.className = 'dialog-morph-surface';
      state.ghost = icon.cloneNode(true) as SVGElement; state.ghost.classList.add('dialog-morph-icon');
      state.layer.append(state.surface, state.ghost); dialog.append(state.layer);
    }
    const style = getComputedStyle(dialog);
    const duration = motionDuration(style, open ? '--md-duration-medium-4' : '--md-duration-short-4');
    const easing = style.getPropertyValue(open ? '--md-easing-emphasized-decelerate' : '--md-easing-standard').trim();
    const timing = { duration, easing, fill: 'both' as FillMode };
    Object.assign(state.surface!.style, {left:destination.left,top:destination.top,width:destination.width,height:destination.height,transformOrigin:'0 0'});
    Object.assign(state.ghost!.style, {left:destinationIcon.left,top:destinationIcon.top,width:destinationIcon.width,height:destinationIcon.height,transformOrigin:'0 0'});
    const first = transformed(previousSurface ?? (open ? source : destination), destination);
    if (previousRadius) first.borderRadius = previousRadius;
    const surface = state.surface!.animate([first, transformed(open ? destination : source, destination)], timing);
    surface.id = 'dialog-container';
    const symbol = state.ghost!.animate([transformed(previousIcon ?? (open ? sourceIcon : destinationIcon), destinationIcon), transformed(open ? destinationIcon : sourceIcon, destinationIcon)], timing);
    symbol.id = 'dialog-icon';
    const fade = content.animate([{ opacity: previousSurface ? opacity : open ? 0 : 1 }, { opacity: open ? 1 : 0 }], {
      duration: motionDuration(style, open ? '--md-duration-short-4' : '--md-duration-short-2'),
      delay: open ? motionDuration(style, '--md-duration-short-4') : 0,
      easing: style.getPropertyValue(open ? '--md-easing-emphasized-decelerate' : '--md-easing-standard').trim(), fill: 'both',
    });
    fade.id = 'dialog-content'; state.animations = [surface, symbol, fade];
    state.finished = Promise.all(state.animations.map(animation => animation.finished.catch(() => {}))).then(() => {
      if (state.revision === revision) this.settle(state, open);
    });
    return state.finished;
  }

  private settle(state: State, open: boolean, restoreFocus = true) {
    state.revision++; state.open = open;
    state.animations.forEach(animation => animation.cancel()); state.animations = [];
    state.layer?.remove(); state.layer = undefined; state.surface = undefined; state.ghost = undefined;
    state.content.inert = false;
    delete state.dialog.dataset.morphing;
    if (open && state.dialog.open) state.dialog.dataset.dialogPhase = 'open';
    else {
      delete state.origin?.dataset.dialogOriginHidden;
      delete state.dialog.dataset.dialogPhase;
      if (state.dialog.open) state.dialog.close();
      if (restoreFocus && visible(state.origin)) state.origin.focus({ preventScroll: true });
    }
  }

  destroy() { this.states.forEach(state => this.settle(state, false, false)); this.states.clear(); }
}
