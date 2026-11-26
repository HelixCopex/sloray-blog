import { clientGet, clientWrite, ApiRequestError } from './api';
import type { components } from './schema';
import type { DockContext } from './dock-context';
import { notify } from './toast';
import { DockMotion } from './dock-motion';
import { DockDisclosure } from './dock-disclosure';
import { scrollWithMotion } from './scroll-motion.js';

// Reconcile by action identity: hovering buttons and their ripples retain the same DOM nodes.
function reconcile(current: Element, incoming: Element) {
  const retained = new Map([...current.children].map(node => [node.getAttribute('data-dock-key'), node]));
  const wanted: Element[] = [];
  for (const next of incoming.children) {
    const previous = retained.get(next.getAttribute('data-dock-key'));
    if (!previous || previous.tagName !== next.tagName) { wanted.push(next.cloneNode(true) as HTMLElement); continue; }
    for (const attr of [...previous.attributes]) if (!next.hasAttribute(attr.name) && attr.name !== 'hidden') previous.removeAttribute(attr.name);
    for (const attr of [...next.attributes]) previous.setAttribute(attr.name, attr.value);
    const oldIcon = previous.querySelector('use'), newIcon = next.querySelector('use');
    if (oldIcon && newIcon) { oldIcon.setAttribute('href', newIcon.getAttribute('href')!); oldIcon.closest('svg')?.setAttribute('data-icon', newIcon.closest('svg')?.getAttribute('data-icon') ?? ''); }
    const oldImage = previous.querySelector('img'), newImage = next.querySelector('img');
    if (oldImage && newImage && oldImage.src !== newImage.src) { oldImage.src = newImage.src; oldImage.closest<HTMLElement>('focus-image')!.hidden = false; }
    wanted.push(previous);
  }
  for (const child of [...current.children]) if (!wanted.includes(child)) child.remove();
  wanted.forEach((node, index) => { if (current.children[index] !== node) current.insertBefore(node, current.children[index] ?? null); });
}

class SiteDock extends HTMLElement {
  private controller?: AbortController;
  private epoch = 0;
  private liked = false;
  private motion = new DockMotion(this);
  private disclosure = new DockDisclosure(this, this.motion, () => { this.sync(); this.syncEditor(false); });
  private swapping = false;
  private context(): DockContext { return JSON.parse(this.dataset.context ?? '{"kind":"other"}'); }
  connectedMoveCallback() {} // Native moveBefore preserves focus, custom-element state and animations.
  connectedCallback() {
    if (this.swapping) return;
    this.controller?.abort(); this.controller = new AbortController();
    const { signal } = this.controller;
    const mobile = matchMedia('(max-width: 999px)');
    const reduced = matchMedia('(prefers-reduced-motion: reduce)');
    const settle = () => this.disclosure.restore();
    reduced.addEventListener('change', settle, { signal });
    window.addEventListener('resize', settle, { signal });
    window.addEventListener('storage', event => this.disclosure.storageChanged(event.key), { signal });
    this.dataset.ready = 'true'; this.disclosure.restore();
    this.addEventListener('click', event => {
      const button = (event.target as Element).closest<HTMLElement>('[data-dock-toggle],[data-back-top],[data-like],[data-editor-action]');
      if (button?.hasAttribute('data-dock-toggle')) void this.disclosure.set(this.dataset.expanded !== 'true');
      if (button?.hasAttribute('data-back-top')) { document.querySelector<HTMLElement>('#content')?.focus({ preventScroll: true }); if (document.scrollingElement) scrollWithMotion(document.scrollingElement, 0); }
      if (button?.hasAttribute('data-like')) void this.like(button as HTMLButtonElement);
      if (button?.dataset.editorAction) this.editorAction(button.dataset.editorAction, button);
    }, { signal });
    mobile.addEventListener('change', settle, { signal });
    document.addEventListener('keydown', event => {
      if (event.key === 'Escape' && this.dataset.expanded === 'true' && !document.querySelector('dialog:modal')) {
        void this.disclosure.set(false);
        this.querySelector<HTMLElement>('[data-dock-toggle]')?.focus();
      }
    }, { signal });
    document.addEventListener('pointerdown', event => {
      if (document.querySelector('dialog:modal')) return;
      if (!this.contains(event.target as Node) && this.dataset.expanded === 'true' && !(event.target as Element).closest('a[href]')) void this.disclosure.set(false);
    }, { signal });
    document.addEventListener('editor:sync', () => this.syncEditor(), { signal });
    document.addEventListener('astro:before-swap', event => {
      if (event.signal.aborted) return;
      const incoming = event.newDocument.querySelector('site-dock'); if (!incoming) return;
      const before = this.motion.capture(); this.disclosure.cancel();
      this.restorePlacement();
      for (const section of this.querySelectorAll<HTMLElement>('[data-dock-section]')) reconcile(section, incoming.querySelector(`[data-dock-section="${section.dataset.dockSection}"]`)!);
      this.dataset.context = (incoming as HTMLElement).dataset.context;
      this.dataset.mobilePinned = (incoming as HTMLElement).dataset.mobilePinned;
      this.epoch++; this.liked = false; this.disclosure.restore();
      // Fallback browsers relocate persisted elements using remove/append. Restore timelines after the swap.
      const timelines = this.getAnimations({ subtree: true }).map(animation => ({ animation, time: animation.currentTime, state: animation.playState, target: (animation.effect as KeyframeEffect | null)?.target, name: animation instanceof CSSAnimation ? animation.animationName : animation instanceof CSSTransition ? animation.transitionProperty : undefined }));
      const swap = event.swap;
      event.swap = () => {
        this.swapping = true;
        try { swap(); } finally { this.swapping = false; }
        const current = this.getAnimations({ subtree: true });
        for (const snapshot of timelines) {
          if (snapshot.state === 'finished' || snapshot.time === null) continue;
          const animation = snapshot.name ? current.find(candidate => (candidate.effect as KeyframeEffect | null)?.target === snapshot.target && (candidate instanceof CSSAnimation ? candidate.animationName : candidate instanceof CSSTransition ? candidate.transitionProperty : undefined) === snapshot.name) ?? snapshot.animation : snapshot.animation;
          animation.currentTime = snapshot.time;
          if (snapshot.state === 'running') animation.play(); else if (snapshot.state === 'paused') animation.pause();
        }
        this.syncEditor(false);
        this.querySelector<HTMLElement>('.dock-items')!.scrollTop = 0;
        this.querySelector<HTMLElement>('.dock-kept-items')!.scrollLeft = 0;
        this.motion.play(before);
      };
    }, { signal });
    document.addEventListener('astro:page-load', () => { this.syncEditor(); void this.stats(true); }, { signal });
    this.syncEditor(false);
  }
  private sync() {
    const open = this.dataset.expanded === 'true', mobile = matchMedia('(max-width: 999px)').matches;
    const toggle = this.querySelector<HTMLElement>('[data-dock-toggle]')!;
    toggle.setAttribute('aria-expanded', String(open)); toggle.setAttribute('aria-label', open ? '收起导航' : '展开导航'); toggle.title = open ? '收起导航' : '展开导航';
    this.placeButtons();
    this.querySelectorAll<HTMLElement>('nav a, .dock-tools > *, .dock-context > :not([data-editor-preview])').forEach(node => { node.hidden = false; });
    this.syncEditor(false);
    this.syncGroups(mobile);
    this.restoreFocus();
  }

  private placements = new Map<HTMLElement, Comment>();
  private buttonsPlaced = false;
  private restorePlacement() {
    for (const [node, marker] of this.placements) marker.replaceWith(node);
    this.placements.clear();
    this.buttonsPlaced = false;
  }

  private placeButtons() {
    if (this.buttonsPlaced) return;
    const focused = this.contains(document.activeElement) ? document.activeElement as HTMLElement : undefined;
    this.restorePlacement();
    const primary = this.querySelector<HTMLElement>('[data-dock-section=primary-actions]')!;
    const anchor = this.querySelector<HTMLElement>('[data-dock-section=editor-essential]')!;
    if (primary.nextElementSibling !== anchor) anchor.before(primary);
    const pinned = new Set<string>(JSON.parse(this.dataset.mobilePinned ?? '[]'));
    for (const node of this.querySelectorAll<HTMLElement>('.dock-items [data-dock-key]:not([data-dock-toggle])')) {
      const keep = pinned.has(node.dataset.dockChoice ?? node.dataset.dockKey!);
      node.toggleAttribute('data-mobile-overflow', !keep);
      if (keep === !node.closest('.dock-overflow-items')) continue;
      const slot = this.querySelector<HTMLElement>(`[data-dock-${keep ? 'kept' : 'extra'}-${node instanceof HTMLAnchorElement ? 'links' : 'actions'}]`)!;
      const marker = document.createComment('');
      node.before(marker);
      this.placements.set(node, marker);
      slot.append(node);
    }
    for (const slot of this.querySelectorAll<HTMLElement>('[data-dock-kept-links],[data-dock-kept-actions],[data-dock-extra-links],[data-dock-extra-actions]')) {
      slot.hidden = !slot.childElementCount;
    }
    this.buttonsPlaced = true;
    if (focused?.checkVisibility()) focused.focus({ preventScroll: true });
  }
  private syncGroups(mobile = matchMedia('(max-width: 999px)').matches) {
    const kept = this.querySelector<HTMLElement>('.dock-kept-items')!;
    const extras = this.querySelector<HTMLElement>('.dock-overflow-items')!;
    const toggle = this.querySelector<HTMLElement>('[data-dock-toggle]')!;
    const hasButtons = (group: Element) => Boolean(group.querySelector('[data-dock-key]:not([hidden])'));
    kept.hidden = !hasButtons(kept);
    const overflow = hasButtons(extras);
    toggle.hidden = !mobile || !overflow;
    this.toggleAttribute('data-has-overflow', overflow);
    extras.hidden = !overflow || mobile && this.dataset.disclosure !== 'open';
    extras.inert = extras.hidden;
  }
  private restoreFocus() {
    if (this.contains(document.activeElement) && !(document.activeElement as HTMLElement).checkVisibility()) {
      const target = this.querySelector<HTMLElement>('[data-dock-toggle]:not([hidden])')
        ?? [...this.querySelectorAll<HTMLElement>('a[data-dock-key], button[data-dock-key]')].find(node => node.checkVisibility());
      target?.focus({ preventScroll: true });
    }
  }
  private async stats(view = false) {
    const context = this.context(), epoch = this.epoch;
    if (context.kind !== 'post' || !context.id) return;
    const section = document.querySelector<HTMLElement>('.discussion'); if (section) section.dataset.bound = 'true';
    try {
      if (view) await clientWrite(`/posts/${context.id}/view`, 'POST', {}).catch(() => undefined);
      if (epoch !== this.epoch) return;
      const stats = await clientGet<components['schemas']['Stats']>(`/posts/${context.id}/stats`);
      if (epoch !== this.epoch) return;
      this.liked = stats.liked;
      const button = this.querySelector<HTMLButtonElement>('[data-like]');
      if (button) {
        const label = stats.liked ? '取消点赞' : '点赞';
        button.disabled = false;
        button.setAttribute('aria-pressed', String(stats.liked));
        button.setAttribute('aria-label', label);
        button.title = label;
      }
      const counts = document.querySelector('.reading-header [data-stats]');
      const views = counts?.querySelector('[data-view-count]');
      const likes = counts?.querySelector('[data-like-count]');
      const viewCount = String(stats.view_count), likeCount = String(stats.like_count);
      if (views && views.textContent !== viewCount) views.textContent = viewCount;
      if (likes && likes.textContent !== likeCount) likes.textContent = likeCount;
    } catch { if (epoch === this.epoch) notify('文章统计暂时不可用。', 'warning', {id:'post-stats'}); }
  }
  private async like(button: HTMLButtonElement) {
    const context = this.context(), epoch = this.epoch; if (!context.id || button.disabled) return;
    button.disabled = true;
    try { await clientWrite(`/posts/${context.id}/like`, this.liked ? 'DELETE' : 'PUT', {}); if (epoch === this.epoch) await this.stats(); }
    catch (error) { if (epoch === this.epoch) notify(error instanceof ApiRequestError && error.status === 401 ? '请登录后点赞。' : String(error), error instanceof ApiRequestError && error.status === 401 ? 'warning' : 'error'); }
    finally { if (epoch === this.epoch) button.disabled = false; }
  }
  private editorAction(action: string, trigger: HTMLElement) {
    const form = document.querySelector<HTMLFormElement>('#editor'); if (!form || form.dataset.busy === 'true') return;
    if (action === 'save' || action === 'publish') {
      if (action === 'publish') { const status = form.querySelector<HTMLSelectElement>('#status')!; status.value = 'published'; status.dispatchEvent(new Event('change')); }
      form.requestSubmit(form.querySelector<HTMLButtonElement>('button[type=submit]')!);
    } else if (action === 'media') document.querySelector('#media-picker')?.dispatchEvent(new CustomEvent('media:open', { detail: trigger }));
    else if (action === 'delete') form.querySelector<HTMLButtonElement>('[data-delete-content]')?.click();
  }
  private syncEditor(animate = true) {
    const form = document.querySelector<HTMLFormElement>('#editor');
    this.querySelectorAll<HTMLButtonElement>('[data-editor-action]').forEach(button => { button.disabled = !form || form.dataset.busy === 'true'; });
    if (!form) return;
    const status = form.querySelector<HTMLSelectElement>('#status')?.value;
    const label = status === 'draft' ? '保存草稿' : status === 'scheduled' ? '保存定时发布' : '保存修改';
    const save = this.querySelector<HTMLElement>('[data-editor-action=save]'); save?.setAttribute('aria-label', label); if (save) save.title = label;
    const original = form.querySelector<HTMLAnchorElement>('[data-public-link]'), preview = this.querySelector<HTMLAnchorElement>('[data-editor-preview]');
    if (preview && original) {
      preview.href = original.href;
      const hidden = original.hidden;
      if (preview.hidden !== hidden) {
        const before = animate ? this.motion.capture() : undefined;
        preview.hidden = hidden;
        this.syncGroups();
        this.restoreFocus();
        if (before) this.motion.play(before);
      }
    }
  }
  disconnectedCallback() { if (!this.swapping) { this.disclosure.cancel(); this.controller?.abort(); this.epoch++; } }
}
if (!customElements.get('site-dock')) customElements.define('site-dock', SiteDock);
