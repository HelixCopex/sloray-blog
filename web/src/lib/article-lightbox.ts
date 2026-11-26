import { createImageError } from './image-error';
import { contentFocusFrames, contentFocusTiming, motionDuration } from './motion-tokens';
import { bindLightboxGestures } from './article-lightbox-gestures';
import { bindLightboxToolMotion } from './article-lightbox-tools';

interface SourcePicture {
  image: HTMLImageElement;
  home: Comment;
  thumbnail: () => DOMRect;
  radius: string;
}
interface Entry { image: HTMLImageElement; trigger: HTMLElement }

function rememberSource(image: HTMLImageElement, parent: HTMLElement): SourcePicture {
  const initial = parent.getBoundingClientRect();
  const picture = image.getBoundingClientRect();
  const home = document.createComment('article image');
  image.before(home);
  return {
    image, home, radius: getComputedStyle(image).borderRadius,
    thumbnail() {
      const { x, y, width, height } = parent.getBoundingClientRect();
      const scaleX = width / initial.width, scaleY = height / initial.height;
      return new DOMRect(x + (picture.x - initial.x) * scaleX, y + (picture.y - initial.y) * scaleY,
        picture.width * scaleX, picture.height * scaleY);
    },
  };
}

function moveImage(image: HTMLImageElement, parent: HTMLElement, before: Node | null = null) {
  if ('moveBefore' in parent && typeof parent.moveBefore === 'function' && image.isConnected === parent.isConnected) {
    parent.moveBefore(image, before);
  } else {
    parent.insertBefore(image, before);
  }
}

function containedPicture(box: DOMRect, ratio: number) {
  const width = Math.min(box.width, box.height * ratio), height = width / ratio;
  return new DOMRect(box.x + (box.width - width) / 2, box.y + (box.height - height) / 2, width, height);
}

function clipPicture(box: DOMRect, stage: DOMRect, radius = '0px') {
  return `inset(${box.y - stage.y}px ${stage.right - box.right}px ${stage.bottom - box.bottom}px ${box.x - stage.x}px round ${radius})`;
}

function transformPicture(base: DOMRect, box: DOMRect) {
  return `translate(${box.x - base.x}px, ${box.y - base.y}px) scale(${box.width / base.width}, ${box.height / base.height})`;
}

function intersects(box: DOMRect, viewport: DOMRect) {
  return box.width > 0 && box.height > 0 && box.left < viewport.right && box.right > viewport.left
    && box.top < viewport.bottom && box.bottom > viewport.top;
}

interface MotionFrame { bounds: DOMRect; clip: string }

class ArticleLightbox extends HTMLElement {
  private unbind?: () => void;

  connectedCallback() {
    const article = this.closest('article')!;
    const dialog = this.querySelector('dialog')!;
    const stage = dialog.querySelector<HTMLElement>('.article-lightbox-stage')!;
    const tools = dialog.querySelector<HTMLElement>('[data-lightbox-tools]')!;
    const galleryNav = dialog.querySelector<HTMLElement>('[data-lightbox-gallery]')!;
    const previous = galleryNav.querySelector<HTMLButtonElement>('[data-lightbox-previous]')!;
    const next = galleryNav.querySelector<HTMLButtonElement>('[data-lightbox-next]')!;
    const position = galleryNav.querySelector<HTMLElement>('[data-lightbox-position]')!;
    const info = dialog.querySelector<HTMLElement>('[data-lightbox-info]')!;
    const infoToggle = tools.querySelector<HTMLButtonElement>('[data-lightbox-info-toggle]')!;
    const controller = new AbortController();
    const { signal } = controller;
    const reduced = matchMedia('(prefers-reduced-motion: reduce)');
    const gestures = bindLightboxGestures(stage, tools, signal);
    const toolMotion = bindLightboxToolMotion(tools, reduced);
    const triggers = new Map<HTMLElement, HTMLButtonElement>();
    const groups = new Map<Element, Entry[]>();
    let group: Entry[] | undefined, index = -1;
    let source: SourcePicture | undefined, opener: HTMLElement | undefined;
    let original: HTMLImageElement | undefined;
    let error: HTMLElement | undefined;
    let motion: Animation | undefined, mask: Animation | undefined, scrim: Animation | undefined;
    let turnMotion: Animation | undefined;
    let pendingIndex: number | undefined;
    let closing = false;
    let showInfo = false;
    let ratio = 1;

    function updateInfo() {
      info.hidden = !showInfo || infoToggle.hidden;
      infoToggle.setAttribute('aria-expanded', String(!info.hidden));
    }

    function clearMotion() {
      motion?.cancel();
      mask?.cancel();
      scrim?.cancel();
      motion = mask = scrim = undefined;
      delete stage.dataset.moving;
    }

    function clearTurnMotion() {
      turnMotion?.cancel();
      turnMotion = undefined;
    }

    async function showOriginal() {
      const current = source;
      const src = current?.image.dataset.fullImageSrc;
      if (!src || original || !dialog.open || closing) return;
      const candidates = current.image.dataset.fullImageSrcset;
      if (!candidates && current.image.complete && URL.canParse(src, location.href)
        && current.image.currentSrc === new URL(src, location.href).href) return;
      const full = original = new Image();
      full.alt = current.image.alt;
      full.decoding = 'async';
      full.referrerPolicy = current.image.referrerPolicy;
      stage.setAttribute('aria-busy', 'true');
      if (candidates) {
        full.sizes = `${Math.ceil(Math.min(stage.clientWidth, stage.clientHeight * ratio))}px`;
        full.srcset = candidates;
      }
      full.src = src;
      try {
        await full.decode();
        if (original === full && !closing) { current.image.replaceWith(full); gestures.resize(); }
      } catch {
        if (original === full && !closing) {
          error = createImageError(full, full.naturalWidth ? 'IMG_DECODE_FAILED' : 'IMG_LOAD_FAILED');
          stage.append(error);
        }
      } finally {
        if (original === full) stage.removeAttribute('aria-busy');
      }
    }

    function restoreThumbnail() {
      const full = original;
      if (!full) return;
      original = undefined;
      if (full.parentElement === stage && source) moveImage(source.image, stage, full);
      full.remove();
      full.removeAttribute('srcset');
      full.removeAttribute('src');
      error?.remove();
      error = undefined;
      stage.removeAttribute('aria-busy');
    }

    function returnSource() {
      if (!source) return;
      const { image, home } = source;
      if (home.parentElement) moveImage(image, home.parentElement, home);
      else image.remove();
      home.remove();
      source = undefined;
    }

    function settle(restoreFocus = true) {
      clearMotion();
      if (!closing) {
        if (!turnMotion) void showOriginal();
        return;
      }
      clearTurnMotion();
      pendingIndex = undefined;
      gestures.setActive(false);
      toolMotion.stop();
      restoreThumbnail();
      returnSource();
      if (dialog.open) dialog.close();
      group = undefined;
      index = -1;
      info.replaceChildren();
      closing = false;
      if (restoreFocus && opener?.checkVisibility()) opener.focus({ preventScroll: true });
      opener = undefined;
    }

    function trackMotion(transition: Animation, timing: KeyframeAnimationOptions, opacity: number) {
      motion = transition;
      scrim = dialog.animate([{ opacity }, { opacity: closing ? 0 : 1 }], {
        ...timing, pseudoElement: '::backdrop',
      });
      const start = document.timeline.currentTime;
      transition.startTime = scrim.startTime = start;
      if (mask) mask.startTime = start;
      transition.onfinish = () => { if (motion === transition) settle(); };
    }

    function animate(image: HTMLImageElement, from: MotionFrame, to: MotionFrame, opacity: number) {
      clearMotion();
      stage.dataset.moving = '';
      const base = image.getBoundingClientRect();
      const style = getComputedStyle(dialog);
      const timing: KeyframeAnimationOptions = {
        duration: motionDuration(style, '--md-duration-medium-1'),
        easing: style.getPropertyValue('--md-easing-emphasized').trim(),
        fill: 'both',
      };
      // Rasterize the picture at its final CSS size. Animate its position and the mask independently.
      const transition = image.animate([{ transform: transformPicture(base, from.bounds) }, { transform: transformPicture(base, to.bounds) }],
        { ...timing, id: 'article-lightbox' });
      mask = stage.animate([{ clipPath: from.clip }, { clipPath: to.clip }], { ...timing, id: 'article-lightbox-clip' });
      trackMotion(transition, timing, opacity);
    }

    function updateGalleryButtons() {
      const target = pendingIndex ?? index;
      previous.setAttribute('aria-disabled', String(target <= 0));
      next.setAttribute('aria-disabled', String(target >= (group?.length ?? 1) - 1));
    }

    function stageImage({ image, trigger }: Entry, parent: HTMLElement) {
      const picture = rememberSource(image, parent);
      source = picture;
      const proportions = Number(image.getAttribute('width')) / Number(image.getAttribute('height'));
      const natural = image.naturalWidth / image.naturalHeight;
      ratio = (image.dataset.fullImageSrc && Number.isFinite(proportions) && proportions > 0 ? proportions : natural)
        || (parent.offsetHeight ? parent.offsetWidth / parent.offsetHeight : 1) || 1;
      stage.style.setProperty('--lightbox-ratio', String(ratio));
      const label = image.alt.trim() || '图片';
      stage.setAttribute('aria-label', label);
      for (const property of ['--image-placeholder-top', '--image-placeholder-bottom', '--image-surface']) stage.style.removeProperty(property);
      if (image.hasAttribute('data-image-preview')) {
        const originalStyle = getComputedStyle(parent);
        for (const property of ['--image-placeholder-top', '--image-placeholder-bottom', '--image-surface']) {
          stage.style.setProperty(property, originalStyle.getPropertyValue(property));
        }
      }
      moveImage(image, stage);
      const figure = trigger.closest('figure.gallery-photo');
      const metadata = figure?.querySelector<HTMLTemplateElement>('template[data-photo-info]');
      info.replaceChildren();
      if (metadata) info.append(metadata.content.cloneNode(true));
      infoToggle.hidden = !metadata;
      updateInfo();
      galleryNav.hidden = !group || group.length < 2;
      position.textContent = galleryNav.hidden ? '' : `第 ${index + 1} 张，共 ${group!.length} 张`;
      updateGalleryButtons();
      return picture;
    }

    function show(image: HTMLImageElement, trigger: HTMLElement, album?: Entry[]) {
      const parent = image.parentElement;
      if (!parent || dialog.open || document.querySelector('dialog:modal')) return false;
      if ((!image.naturalWidth || !image.naturalHeight) && !trigger.hasAttribute('data-gallery-open')) return false;
      group = album;
      index = album?.findIndex(entry => entry.trigger === trigger) ?? -1;
      showInfo = false;
      opener = trigger;
      const picture = stageImage({ image, trigger }, parent);
      const thumbnail = picture.thumbnail();
      tools.inert = false;
      dialog.showModal();
      toolMotion.appear();
      const viewport = stage.getBoundingClientRect();
      const fullscreen = image.getBoundingClientRect();
      if (reduced.matches || !thumbnail.width || !thumbnail.height) void showOriginal();
      else animate(image, { bounds: containedPicture(thumbnail, ratio), clip: clipPicture(thumbnail, viewport, picture.radius) },
        { bounds: fullscreen, clip: clipPicture(fullscreen, viewport) }, 0);
      return true;
    }

    function commitTurn() {
      const target = pendingIndex;
      pendingIndex = undefined;
      if (target === undefined || target === index) return;
      const entry = group?.[target];
      const parent = entry?.image.parentElement;
      if (!entry || !parent) return;
      restoreThumbnail();
      returnSource();
      gestures.setActive(false);
      index = target;
      stageImage(entry, parent);
    }

    function finishTurn() {
      clearTurnMotion();
      commitTurn();
      void showOriginal();
    }

    function animateTurn(entering: boolean, after: () => void) {
      // Animate the stage so replacing the thumbnail with its already-decoded detail keeps the effect running.
      const animation = stage.animate(contentFocusFrames(stage, entering), {
        ...contentFocusTiming(entering), id: entering ? 'article-lightbox-arrive' : 'article-lightbox-away',
      });
      turnMotion = animation;
      animation.onfinish = () => {
        if (turnMotion !== animation) return;
        clearTurnMotion();
        after();
      };
    }

    function startTurn() {
      if (turnMotion || pendingIndex === undefined) return;
      clearMotion();
      if (reduced.matches || pendingIndex === index) { finishTurn(); return; }
      animateTurn(false, () => {
        commitTurn();
        animateTurn(true, startTurn);
        void showOriginal();
      });
    }

    function turn(offset: number, focusStage = false) {
      const target = (pendingIndex ?? index) + offset;
      if (!group?.[target] || !dialog.open || closing) return;
      pendingIndex = target;
      updateGalleryButtons();
      if (focusStage) stage.focus({ preventScroll: true });
      startTurn();
    }

    function fadeDismiss() {
      const { opacity, filter } = getComputedStyle(stage);
      const backdropOpacity = Number(getComputedStyle(dialog, '::backdrop').opacity);
      clearTurnMotion();
      clearMotion();
      const [, hidden] = contentFocusFrames(stage, false);
      const timing = { ...contentFocusTiming(false), duration: motionDuration(getComputedStyle(stage), '--md-duration-short-4') };
      const transition = stage.animate([{ opacity, filter }, hidden], { ...timing, id: 'article-lightbox-exit' });
      trackMotion(transition, timing, backdropOpacity);
    }

    function dismiss(immediate = false) {
      if (!dialog.open || !source) return;
      if (closing) { settle(); return; }
      const skipMotion = reduced.matches || (!group && (immediate || stage.hasAttribute('aria-busy')));
      closing = true;
      showInfo = false;
      updateInfo();
      toolMotion.disappear(skipMotion);
      if (skipMotion) { settle(); return; }
      const viewport = stage.getBoundingClientRect();
      const image = stage.querySelector('img');
      const thumbnail = source.home.parentElement?.checkVisibility({ contentVisibilityAuto: true }) ? source.thumbnail() : undefined;
      if (turnMotion || !image?.naturalWidth || !thumbnail || !intersects(thumbnail, viewport)) { fadeDismiss(); return; }
      const bounds = image.getBoundingClientRect();
      const clip = getComputedStyle(stage).clipPath;
      const opacity = Number(getComputedStyle(dialog, '::backdrop').opacity);
      gestures.setActive(false);
      animate(image, { bounds, clip: clip === 'none' ? clipPicture(bounds, viewport) : clip }, {
        bounds: containedPicture(thumbnail, ratio),
        clip: clipPicture(thumbnail, viewport, source.radius),
      }, opacity);
    }

    const canOpen = (frame: HTMLElement) => frame.dataset.state === 'ready' || frame.dataset.state === 'preview-error';
    for (const frame of article.querySelectorAll<HTMLElement>('.reading-header > focus-image, .prose focus-image')) {
      const image = frame.querySelector('img');
      if (!image) continue;
      const link = frame.closest('a[href]');
      if (link instanceof HTMLAnchorElement && link.hasAttribute('data-gallery-open')) {
        const gallery = link.closest('[data-gallery]');
        const album = gallery && (groups.get(gallery) ?? []);
        if (gallery && album) { album.push({ image, trigger: link }); groups.set(gallery, album); }
        link.setAttribute('aria-haspopup', 'dialog');
        link.addEventListener('click', event => {
          if (event.button !== 0 || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
          if (show(image, link, album || undefined)) event.preventDefault();
        }, { signal });
        continue;
      }
      const trigger = document.createElement('button');
      trigger.type = 'button';
      trigger.dataset.lightboxTrigger = '';
      trigger.className = link ? 'text' : 'article-image-trigger';
      if (link) trigger.textContent = '放大图片';
      trigger.setAttribute('aria-haspopup', 'dialog');
      trigger.setAttribute('aria-label', image.alt.trim() ? `放大图片：${image.alt}` : '放大图片');
      trigger.hidden = !canOpen(frame);
      trigger.addEventListener('click', () => show(image, trigger), { signal });
      if (link) link.after(trigger);
      else frame.append(trigger);
      triggers.set(frame, trigger);
    }
    const observer = new MutationObserver(records => {
      for (const { target } of records) {
        const frame = target as HTMLElement;
        const trigger = triggers.get(frame);
        if (trigger) trigger.hidden = !canOpen(frame);
      }
    });
    observer.observe(article, { attributes: true, subtree: true, attributeFilter: ['data-state'] });
    infoToggle.addEventListener('click', () => {
      showInfo = !showInfo;
      updateInfo();
    }, { signal });
    dialog.addEventListener('click', event => {
      if (!(event.target instanceof Element) || closing) return;
      if (event.target.closest('[data-lightbox-capture]')) {
        if (motion) settle();
        if (turnMotion) finishTurn();
        gestures.setActive(!gestures.active, true);
        stage.setAttribute('aria-label', gestures.active
          ? '图片。用加减键缩放，方向键平移，0 键复位。' : source?.image.alt || '图片');
      } else if (event.target.closest('[data-lightbox-close]')) dismiss();
      else if (!tools.contains(event.target) && !galleryNav.contains(event.target) && !info.contains(event.target) && !gestures.active) dismiss();
    }, { signal });
    previous.addEventListener('click', () => turn(-1), { signal });
    next.addEventListener('click', () => turn(1), { signal });
    dialog.addEventListener('keydown', event => {
      if (!group || gestures.active || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey || event.defaultPrevented) return;
      if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
        event.preventDefault();
        turn(event.key === 'ArrowLeft' ? -1 : 1, true);
      }
    }, { signal });
    dialog.addEventListener('cancel', event => { event.preventDefault(); dismiss(!!motion); }, { signal });
    dialog.addEventListener('dragstart', event => event.preventDefault(), { signal });
    reduced.addEventListener('change', () => {
      if (!reduced.matches) return;
      toolMotion.destroy();
      if (turnMotion) finishTurn();
      settle();
    }, { signal });
    window.addEventListener('resize', () => { settle(); gestures.resize(); }, { signal });
    this.unbind = () => {
      controller.abort();
      observer.disconnect();
      for (const trigger of triggers.values()) trigger.remove();
      closing = true;
      settle(false);
      toolMotion.destroy();
    };
  }

  disconnectedCallback() { this.unbind?.(); }
}

if (!customElements.get('article-lightbox')) customElements.define('article-lightbox', ArticleLightbox);
