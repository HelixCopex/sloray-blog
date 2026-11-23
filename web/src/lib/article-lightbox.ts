import { animateSpatial, defaultEffectsTiming, type SpatialAnimation } from './material-spring';

function containedBounds(image: HTMLImageElement) {
  const bounds = image.getBoundingClientRect();
  const scale = Math.min(bounds.width / image.naturalWidth, bounds.height / image.naturalHeight);
  const width = image.naturalWidth * scale, height = image.naturalHeight * scale;
  return new DOMRect(bounds.x + (bounds.width - width) / 2, bounds.y + (bounds.height - height) / 2, width, height);
}

function transformBetween(bounds: DOMRect, target: DOMRect) {
  const x = target.x - bounds.x + (target.width - bounds.width) / 2;
  const y = target.y - bounds.y + (target.height - bounds.height) / 2;
  return `translate(${x}px, ${y}px) scale(${target.width / bounds.width}, ${target.height / bounds.height})`;
}

class ArticleLightbox extends HTMLElement {
  private unbind?: () => void;

  connectedCallback() {
    const article = this.closest('article')!;
    const dialog = this.querySelector('dialog')!;
    const picture = dialog.querySelector('img')!;
    const close = dialog.querySelector('button')!;
    const controller = new AbortController();
    const { signal } = controller;
    const reduced = matchMedia('(prefers-reduced-motion: reduce)');
    const triggers = new Map<HTMLElement, HTMLButtonElement>();
    let source: HTMLImageElement | undefined, opener: HTMLButtonElement | undefined;
    let spring: SpatialAnimation | undefined, scrim: Animation | undefined;
    let closing = false;

    function clearMotion() {
      spring?.animation.cancel();
      scrim?.cancel();
      spring = scrim = undefined;
    }

    function settle(restoreFocus = true) {
      clearMotion();
      if (!closing) return;
      if (dialog.open) dialog.close();
      picture.removeAttribute('src');
      source = undefined;
      closing = false;
      if (restoreFocus && opener?.checkVisibility()) opener.focus({ preventScroll: true });
      opener = undefined;
    }

    function animate(bounds: DOMRect, from: DOMRect, to: DOMRect, opacity: number, velocity?: number[]) {
      const displacement = [to.x - from.x, to.y - from.y, to.width - from.width, to.height - from.height];
      clearMotion();
      const motion = animateSpatial(picture, [
        { transform: transformBetween(bounds, from) },
        { transform: transformBetween(bounds, to) },
      ], displacement, 'article-lightbox', 'slow', velocity);
      spring = motion;
      scrim = dialog.animate([{ opacity }, { opacity: closing ? 0 : 1 }], {
        ...defaultEffectsTiming, pseudoElement: '::backdrop',
      });
      scrim.startTime = motion.animation.startTime = document.timeline.currentTime;
      motion.animation.onfinish = () => { if (spring === motion) settle(); };
    }

    function show(image: HTMLImageElement, trigger: HTMLButtonElement) {
      if (dialog.open || !image.naturalWidth || document.querySelector('dialog:modal')) return;
      source = image;
      opener = trigger;
      picture.alt = image.alt;
      picture.width = image.naturalWidth;
      picture.height = image.naturalHeight;
      picture.referrerPolicy = image.referrerPolicy;
      picture.style.setProperty('--lightbox-ratio', String(image.naturalWidth / image.naturalHeight));
      picture.src = image.currentSrc || image.src;
      const from = containedBounds(image);
      dialog.showModal();
      const bounds = picture.getBoundingClientRect();
      if (!reduced.matches) animate(bounds, from, bounds, 0);
    }

    function dismiss() {
      if (closing || !dialog.open || !source) return;
      closing = true;
      const to = containedBounds(source);
      if (reduced.matches || !to.width || !to.height) { settle(); return; }
      const from = picture.getBoundingClientRect();
      const opacity = Number(getComputedStyle(dialog, '::backdrop').opacity);
      const velocity = spring?.velocity();
      clearMotion();
      animate(picture.getBoundingClientRect(), from, to, opacity, velocity);
    }

    for (const frame of article.querySelectorAll<HTMLElement>('.reading-header > focus-image, .prose focus-image')) {
      const image = frame.querySelector('img');
      if (!image) continue;
      const link = frame.closest('a[href]');
      const trigger = document.createElement('button');
      trigger.type = 'button';
      trigger.dataset.lightboxTrigger = '';
      trigger.className = link ? 'text' : 'article-image-trigger';
      if (link) trigger.textContent = '放大图片';
      trigger.setAttribute('aria-haspopup', 'dialog');
      trigger.setAttribute('aria-label', image.alt.trim() ? `放大图片：${image.alt}` : '放大图片');
      trigger.hidden = frame.dataset.state !== 'ready';
      trigger.addEventListener('click', () => show(image, trigger), { signal });
      if (link) link.after(trigger);
      else frame.append(trigger);
      triggers.set(frame, trigger);
    }
    const observer = new MutationObserver(records => {
      for (const { target } of records) {
        const frame = target as HTMLElement;
        const trigger = triggers.get(frame);
        if (trigger) trigger.hidden = frame.dataset.state !== 'ready';
      }
    });
    observer.observe(article, { attributes: true, subtree: true, attributeFilter: ['data-state'] });
    close.addEventListener('click', dismiss, { signal });
    dialog.addEventListener('click', event => { if (event.target === dialog) dismiss(); }, { signal });
    dialog.addEventListener('cancel', event => { event.preventDefault(); dismiss(); }, { signal });
    reduced.addEventListener('change', () => { if (reduced.matches) settle(); }, { signal });
    window.addEventListener('resize', () => settle(), { signal });
    this.unbind = () => {
      controller.abort();
      observer.disconnect();
      for (const trigger of triggers.values()) trigger.remove();
      closing = true;
      settle(false);
    };
  }

  disconnectedCallback() { this.unbind?.(); }
}

if (!customElements.get('article-lightbox')) customElements.define('article-lightbox', ArticleLightbox);
