import { motionDuration } from './motion-tokens';

function measurePicture(image: HTMLImageElement): Keyframe {
  const { x, y, width, height } = image.getBoundingClientRect();
  return {
    left: `${x}px`, top: `${y}px`, width: `${width}px`, height: `${height}px`,
    right: 'auto', bottom: 'auto', margin: '0px', borderRadius: getComputedStyle(image).borderRadius,
  };
}

class ArticleLightbox extends HTMLElement {
  private unbind?: () => void;

  connectedCallback() {
    const article = this.closest('article')!;
    const dialog = this.querySelector('dialog')!;
    const picture = dialog.querySelector('img')!;
    const controller = new AbortController();
    const { signal } = controller;
    const reduced = matchMedia('(prefers-reduced-motion: reduce)');
    const triggers = new Map<HTMLElement, HTMLButtonElement>();
    let source: HTMLImageElement | undefined, opener: HTMLButtonElement | undefined;
    let motion: Animation | undefined, scrim: Animation | undefined;
    let closing = false;

    function clearMotion() {
      motion?.cancel();
      scrim?.cancel();
      motion = scrim = undefined;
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

    function animate(from: Keyframe, to: Keyframe, opacity: number) {
      clearMotion();
      const style = getComputedStyle(dialog);
      const timing: KeyframeAnimationOptions = {
        duration: motionDuration(style, '--md-duration-medium-1'),
        easing: style.getPropertyValue('--md-easing-standard').trim(),
        fill: 'both',
      };
      const transition = picture.animate([from, to], { ...timing, id: 'article-lightbox' });
      motion = transition;
      scrim = dialog.animate([{ opacity }, { opacity: closing ? 0 : 1 }], {
        ...timing, pseudoElement: '::backdrop',
      });
      scrim.startTime = transition.startTime = document.timeline.currentTime;
      transition.onfinish = () => { if (motion === transition) settle(); };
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
      const from = measurePicture(image);
      dialog.showModal();
      if (!reduced.matches) animate(from, measurePicture(picture), 0);
    }

    function dismiss() {
      if (closing || !dialog.open || !source) return;
      closing = true;
      if (reduced.matches || !source.checkVisibility()) { settle(); return; }
      const from = measurePicture(picture);
      const to = measurePicture(source);
      const opacity = Number(getComputedStyle(dialog, '::backdrop').opacity);
      animate(from, to, opacity);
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
    dialog.addEventListener('click', dismiss, { signal });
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
