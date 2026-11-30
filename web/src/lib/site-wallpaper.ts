import { motionDuration } from './motion-tokens';

class SiteWallpaper extends HTMLElement {
  async connectedCallback() {
    const src = this.dataset.src;
    if (!src || this.dataset.state) return;
    this.dataset.state = 'loading';
    const image = new Image();
    image.src = src;
    try {
      await image.decode();
    } catch {
      this.dataset.state = 'error';
      return;
    }
    this.dataset.state = 'ready';
    const reduced = matchMedia('(prefers-reduced-motion: reduce)');
    if (!this.isConnected || reduced.matches || !('registerProperty' in CSS)) return;
    const style = getComputedStyle(this);
    // Astro recreates pseudo-elements during a swap. Keep the animation on the
    // persistent host; only its image layer consumes this opacity.
    const fade = this.animate([{ '--wallpaper-reveal': '0' }, { '--wallpaper-reveal': '1' }], {
      id: 'wallpaper-reveal', fill: 'backwards',
      duration: motionDuration(style, '--md-duration-long-2'),
      easing: style.getPropertyValue('--md-easing-standard').trim(),
    });
    const stop = () => fade.cancel();
    reduced.addEventListener('change', stop, { once: true });
    const cleanup = () => reduced.removeEventListener('change', stop);
    fade.finished.then(cleanup, cleanup);
  }
}

if (!customElements.get('site-wallpaper')) customElements.define('site-wallpaper', SiteWallpaper);
