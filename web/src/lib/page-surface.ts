/** Empty paint layers share the content clock; text always keeps its natural layout. */
export type SurfacePaint = { rect: DOMRect; opacity: number; background: string; color: string; radius: string };
let motion: SurfaceMotion | undefined;
const geometry = (rect: DOMRect) => ({left:`${rect.x}px`,top:`${rect.y}px`,width:`${rect.width}px`,height:`${rect.height}px`});
function capture(element: HTMLElement): SurfacePaint {
  const style = getComputedStyle(element);
  return {rect:element.getBoundingClientRect(),opacity:Number(style.opacity),background:style.background,color:style.backgroundColor,radius:style.borderRadius};
}
function largeChange(from: SurfacePaint[], to: SurfacePaint) {
  if (from.length !== 1 || from[0].opacity < .999) return true;
  return (['width','height'] as const).some(key => {
    const a = from[0].rect[key], b = to.rect[key];
    return a <= 0 || b <= 0 || Math.max(a / b, b / a) > 2;
  });
}

class SurfaceMotion {
  private layers: HTMLElement[] = [];
  private animations: Animation[] = [];
  private clock?: Animation;
  private startTime = 0;
  private duration = 0;
  private easing = '';
  private observer?: ResizeObserver;
  private target: SurfacePaint;
  private restore: () => void;

  constructor(private element: HTMLElement, private main: HTMLElement, from: SurfacePaint[]) {
    this.target = capture(element);
    const background = element.style.getPropertyValue('background');
    const priority = element.style.getPropertyPriority('background');
    this.restore = () => {
      if (background) element.style.setProperty('background', background, priority); else element.style.removeProperty('background');
    };
    // Freeze the old paint through the swap's first frame, without starting either animation.
    element.style.setProperty('background', 'none', 'important');
    element.dataset.surfaceMotion = 'preparing';
    from.forEach(paint => this.add(paint));
  }

  capture() { return this.layers.map(capture).filter(paint => paint.opacity > .005); }

  start(clock: Animation) {
    this.clock = clock;
    this.duration = Number(clock.effect!.getTiming().duration);
    this.easing = clock.effect!.getTiming().easing ?? 'linear';
    this.startTime = Number(document.timeline.currentTime);
    clock.startTime = this.startTime;
    this.transition(0);
    this.observer = new ResizeObserver(this.retarget);
    this.observer.observe(this.main);
    window.addEventListener('scroll', this.retarget, {passive:true});
    window.addEventListener('resize', this.retarget);
    clock.finished.then(() => { if (motion === this) clearSurface(); }, () => {});
  }

  private add(paint: SurfacePaint) {
    const layer = document.createElement('div');
    layer.className = 'page-surface-layer';
    Object.assign(layer.style, geometry(paint.rect), {opacity:String(paint.opacity),background:paint.background,borderRadius:paint.radius});
    this.element.append(layer);
    this.layers.push(layer);
    return layer;
  }

  private play(layer: HTMLElement, frames: Keyframe[], elapsed: number, id: string) {
    const animation = layer.animate(frames, {duration:this.duration-elapsed,easing:this.easing,fill:'both',id});
    // Retargeting spends only the remaining time, preserving the original shared deadline.
    animation.startTime = this.startTime + elapsed;
    this.animations.push(animation);
  }

  private transition(elapsed: number) {
    const from = this.capture();
    this.animations.forEach(animation => animation.cancel());
    this.animations = [];
    this.layers.forEach(layer => layer.remove());
    this.layers = [];
    this.target = {...this.target,rect:this.main.getBoundingClientRect()};
    if (largeChange(from, this.target)) {
      this.element.dataset.surfaceMotion = 'fade';
      from.forEach(paint => this.play(this.add(paint), [{opacity:paint.opacity},{opacity:0}], elapsed, 'surface-fade-out'));
      this.play(this.add({...this.target,opacity:0}), [{opacity:0},{opacity:1}], elapsed, 'surface-fade-in');
    } else {
      this.element.dataset.surfaceMotion = 'morph';
      this.play(this.add(from[0]), [geometry(from[0].rect),{...geometry(this.target.rect),backgroundColor:this.target.color,borderRadius:this.target.radius}], elapsed, 'surface-morph');
    }
    const animations = this.animations;
    Promise.all(animations.map(animation => animation.finished)).then(() => {
      if (motion === this && this.animations === animations) clearSurface();
    }, () => {});
  }

  private retarget = () => {
    if (motion !== this || !this.clock) return;
    const rect = this.main.getBoundingClientRect();
    if ((['x','y','width','height'] as const).every(key => Math.abs(rect[key]-this.target.rect[key]) < .5)) return;
    const elapsed = Math.max(0, Number(this.clock.currentTime ?? Number(document.timeline.currentTime)-this.startTime));
    if (elapsed >= this.duration) { clearSurface(); return; }
    this.transition(elapsed);
  };

  clear() {
    this.observer?.disconnect();
    window.removeEventListener('scroll', this.retarget);
    window.removeEventListener('resize', this.retarget);
    this.animations.forEach(animation => animation.cancel());
    this.layers.forEach(layer => layer.remove());
    this.restore();
    delete this.element.dataset.surfaceMotion;
  }
}

export function clearSurface() { const current = motion; motion = undefined; current?.clear(); }
export function captureSurface() {
  const surface = document.getElementById('page-surface');
  const paints = motion?.capture() ?? (surface ? [capture(surface)] : []);
  clearSurface();
  return paints;
}
export function prepareSurface(from: SurfacePaint[]) {
  const surface = document.getElementById('page-surface');
  if (surface?.parentElement && from.length) motion = new SurfaceMotion(surface, surface.parentElement, from);
}
export function startSurface(clock: Animation) { motion?.start(clock); }
