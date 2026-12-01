import { navigate } from 'astro:transitions/client';
import { motionDuration } from './motion-tokens';
import { bindInPageSearch } from './in-page-search';

/** Non-modal search keeps the article and its scroll position available. */
class DockSearch extends HTMLElement {
  private controller?: AbortController;
  private form!: HTMLFormElement;
  private input!: HTMLInputElement;
  private scope!: Record<'site' | 'page', HTMLInputElement>;
  private findControls!: HTMLElement;
  private findCount!: HTMLElement;
  private findStatus!: HTMLElement;
  private findButtons!: HTMLButtonElement[];
  private preferredScope: 'site' | 'page' = 'site';
  private pageQuery?: string;
  private finder?: ReturnType<typeof bindInPageSearch>;
  private origin?: HTMLElement;
  private animations: Animation[] = [];
  private revision = 0;
  private open = false;
  private reduced = matchMedia('(prefers-reduced-motion: reduce)');
  private mobile = matchMedia('(max-width: 999px)');
  connectedMoveCallback() {}
  connectedCallback() {
    this.controller?.abort(); this.controller = new AbortController(); const { signal } = this.controller;
    this.form = this.querySelector('form')!; this.input = this.form.querySelector('input')!;
    const scopeGroup = this.form.querySelector<HTMLElement>('[data-search-scope]')!;
    const clear = this.form.querySelector<HTMLButtonElement>('[data-search-clear]')!;
    this.scope = {
      site: scopeGroup.querySelector<HTMLInputElement>('input[value="site"]')!,
      page: scopeGroup.querySelector<HTMLInputElement>('input[value="page"]')!,
    };
    this.findControls = this.form.querySelector('[data-find-controls]')!;
    this.findCount = this.findControls.querySelector('[data-find-count]')!;
    this.findStatus = this.findControls.querySelector('[data-find-status]')!;
    this.findButtons = [...this.findControls.querySelectorAll('button')];
    if (!this.form.showPopover) this.form.removeAttribute('popover');
    document.addEventListener('click', event => {
      const trigger = (event.target as Element).closest<HTMLElement>('[data-search-open]');
      if (!trigger || event.button !== 0 || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
      event.preventDefault();
      if (this.open) void this.close(true); else this.show(trigger);
    }, { capture: true, signal });
    this.form.addEventListener('submit', async event => {
      event.preventDefault(); const query = this.input.value.trim(); if (!query || !this.open) return;
      if (this.finder) { this.finder.step(1); return; }
      if (!document.dispatchEvent(new CustomEvent('sloray:before-search-navigation', {cancelable:true}))) { void this.close(false, true); return; }
      if (!document.dispatchEvent(new CustomEvent('sloray:before-editor-navigation', {cancelable:true}))) { this.restoreOpen(); return; }
      await this.close(false); void navigate(`/search?q=${encodeURIComponent(query)}`);
    }, { signal });
    for (const control of [scopeGroup, clear]) {
      control.addEventListener('pointerdown', event => {
        // Keep the input and soft keyboard active while clicking an inline control.
        if (event.button === 0 && document.activeElement === this.input) event.preventDefault();
      }, { signal });
    }
    clear.addEventListener('click', () => {
      this.input.focus({ preventScroll: true });
      this.input.value = '';
      this.input.dispatchEvent(new Event('input', { bubbles: true }));
    }, { signal });
    scopeGroup.addEventListener('change', () => {
      this.preferredScope = this.scope.page.checked ? 'page' : 'site';
      this.syncScope();
    }, { signal });
    this.input.addEventListener('input', () => this.finder?.search(this.input.value), { signal });
    this.input.addEventListener('keydown', event => {
      if (!this.finder || event.isComposing) return;
      if (event.key === 'Enter' || event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault();
        this.finder.step(event.key === 'ArrowUp' || (event.key === 'Enter' && event.shiftKey) ? -1 : 1);
      }
    }, { signal });
    for (const button of this.findButtons) {
      button.addEventListener('click', () => this.finder?.step(Number(button.dataset.findStep)), { signal });
    }
    let pointerInsideForm = false;
    document.addEventListener('pointerdown', event => {
      pointerInsideForm = this.form.contains(event.target as Node);
      if (this.open && !pointerInsideForm && !this.origin?.contains(event.target as Node)) void this.close(false);
    }, { capture: true, signal });
    document.addEventListener('keydown', event => {
      pointerInsideForm = false;
      if (this.open && event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); void this.close(true); }
    }, { capture: true, signal });
    this.form.addEventListener('focusout', event => {
      if (event.relatedTarget && (this.form.contains(event.relatedTarget as Node) || event.relatedTarget === this.origin)) return;
      // Clicking non-focusable content inside the panel can leave no related focus target.
      if (!event.relatedTarget && pointerInsideForm) return;
      requestAnimationFrame(() => {
        if (this.open && !this.form.contains(document.activeElement) && document.activeElement !== this.origin) void this.close(false);
      });
    }, { signal });
    const reposition = () => { if (this.open) { this.cancel(); this.position(); this.form.dataset.searchPhase = 'open'; } };
    window.addEventListener('resize', reposition, { signal });
    window.visualViewport?.addEventListener('resize', reposition, { signal });
    window.visualViewport?.addEventListener('scroll', reposition, { signal });
    this.reduced.addEventListener('change', reposition, { signal });
    document.addEventListener('astro:before-swap', () => void this.close(false, true), { signal });
  }

  private syncScope() {
    const prose = document.querySelector<HTMLElement>('.reading-page [data-page-blocks], .reading-page .reading-content > .prose');
    this.scope.page.disabled = !prose;
    const scope = prose ? this.preferredScope : 'site';
    this.scope[scope].checked = true;
    this.form.dataset.scope = scope;
    const inPage = scope === 'page';
    this.input.placeholder = inPage ? '查找' : '全站搜索';
    this.input.setAttribute('aria-label', inPage ? '在当前内容中查找' : '搜索文章、页面或标签');
    this.findControls.hidden = !inPage;
    this.finder?.destroy();
    this.finder = undefined;
    if (!prose || !inPage) return;
    this.finder = bindInPageSearch(prose, (count, current) => {
      const hasQuery = Boolean(this.input.value.trim());
      const message = current >= 0 ? `第 ${current + 1} 处，共 ${count} 处`
        : hasQuery ? `共 ${count} 处匹配` : '输入关键词';
      this.findCount.textContent = current >= 0 ? `${current + 1}/${count}` : hasQuery ? String(count) : '';
      this.findCount.title = hasQuery ? message : '';
      if (this.findStatus.textContent !== message) this.findStatus.textContent = message;
      for (const button of this.findButtons) button.disabled = count === 0;
    });
    this.finder.search(this.input.value);
  }

  private restoreOpen() {
    // Native confirmation dialogs can hide a popover; rejecting navigation keeps this field ready.
    this.cancel(); this.open = true; this.form.hidden = false; this.form.inert = false;
    if (this.form.hasAttribute('popover') && !this.form.matches(':popover-open')) this.form.showPopover();
    this.position(); this.form.dataset.searchPhase = 'open';
    if (this.origin) { this.origin.dataset.searchOriginHidden = ''; this.origin.setAttribute('aria-expanded','true'); }
    this.input.focus({preventScroll:true});
  }

  private position() {
    const origin = this.origin!, rect = origin.getBoundingClientRect(), viewport = window.visualViewport;
    const left = viewport?.offsetLeft ?? 0, top = viewport?.offsetTop ?? 0;
    const width = viewport?.width ?? innerWidth, height = viewport?.height ?? innerHeight;
    const mobile = this.mobile.matches;
    // The Dock scales the trigger around its center while pressed.
    const anchorLeft = rect.left + (rect.width - origin.offsetWidth) / 2;
    const anchorTop = rect.top + (rect.height - origin.offsetHeight) / 2;
    const boxWidth = mobile ? Math.min(448, width - 24) : Math.min(384, left + width - anchorLeft - 12);
    const boxHeight = mobile ? 56 : origin.offsetHeight;
    const dockTop = this.closest('site-dock')!.querySelector('.dock-panel')!.getBoundingClientRect().top;
    Object.assign(this.form.style, {
      left: `${mobile ? left + (width - boxWidth) / 2 : anchorLeft}px`,
      top: `${mobile ? Math.max(top + 12, Math.min(dockTop - boxHeight - 12, top + height - boxHeight - 12)) : anchorTop}px`,
      width: `${boxWidth}px`, height: `${boxHeight}px`,
    });
    this.form.style.setProperty('--search-row-height', `${boxHeight}px`);
  }

  private show(origin: HTMLElement) {
    const previous = this.form.hidden ? undefined : { width:this.form.getBoundingClientRect().width, opacity:getComputedStyle(this.form).opacity, translate:getComputedStyle(this.form).translate };
    this.cancel(); this.origin?.removeAttribute('data-search-origin-hidden'); this.origin = origin;
    this.open = true; this.form.hidden = false; this.form.inert = false;
    if (this.form.hasAttribute('popover') && !this.form.matches(':popover-open')) this.form.showPopover();
    const query = new URL(location.href).searchParams.get('q') ?? '';
    if (!this.input.value && query !== this.pageQuery) this.input.value = query;
    this.pageQuery = query;
    this.syncScope();
    this.position(); this.form.dataset.searchPhase = 'opening';
    origin.dataset.searchOriginHidden = ''; origin.setAttribute('aria-expanded', 'true');
    this.input.focus({preventScroll:true});
    const style = getComputedStyle(this.form), mobile = this.mobile.matches;
    const duration = motionDuration(style, mobile ? '--md-duration-medium-1' : '--md-duration-medium-2');
    const easing = style.getPropertyValue(mobile ? '--md-easing-standard-decelerate' : '--md-easing-standard').trim();
    const targetWidth = this.form.style.width;
    const animation = this.form.animate(mobile ? [{opacity:previous?.opacity ?? 0,translate:previous?.translate ?? '0 8px'},{opacity:1,translate:'0 0'}] : [{width:`${previous?.width ?? origin.offsetWidth}px`},{width:targetWidth}], {duration,easing,fill:'both'});
    animation.id = 'dock-search-enter'; this.animations = [animation];
    if (!mobile) for (const element of this.form.querySelectorAll<HTMLElement>('#dock-search-q,[data-search-scope],[data-search-clear],[data-find-controls]:not([hidden])')) {
      const fade = element.animate([{opacity:0},{opacity:1}], {
        duration:motionDuration(style,'--md-duration-short-4'), delay:motionDuration(style,'--md-duration-short-2'), easing,fill:'both',
      });
      fade.id = 'dock-search-content'; this.animations.push(fade);
    }
    const revision = this.revision;
    if (this.reduced.matches) { this.cancel(); this.form.dataset.searchPhase = 'open'; return; }
    void Promise.all(this.animations.map(item => item.finished.catch(() => {}))).then(() => {
      if (revision === this.revision && this.open) { this.cancel(); this.form.dataset.searchPhase = 'open'; }
    });
  }

  private async close(restoreFocus: boolean, immediate = false) {
    if (this.form.hidden) return;
    this.finder?.destroy(); this.finder = undefined;
    const currentWidth = this.form.getBoundingClientRect().width;
    const currentOpacity = getComputedStyle(this.form).opacity, currentTranslate = getComputedStyle(this.form).translate;
    this.cancel(); this.open = false; this.form.inert = true;
    this.form.dataset.searchPhase = 'closing';
    const revision = this.revision;
    if (!immediate && !this.reduced.matches && this.origin?.isConnected) {
      const style = getComputedStyle(this.form), mobile = this.mobile.matches;
      const animation = this.form.animate(mobile ? [{opacity:currentOpacity,translate:currentTranslate},{opacity:0,translate:'0 8px'}]
        : [{width:`${currentWidth}px`},{width:`${this.origin.offsetWidth}px`}], {
        duration:motionDuration(style,mobile ? '--md-duration-short-3' : '--md-duration-short-4'),
        easing:style.getPropertyValue('--md-easing-standard').trim(),fill:'both',
      });
      animation.id = 'dock-search-exit'; this.animations = [animation];
      await animation.finished.catch(() => {});
    }
    if (revision !== this.revision) return;
    this.form.hidden = true;
    if (this.form.hasAttribute('popover') && this.form.matches(':popover-open')) this.form.hidePopover();
    this.cancel(); delete this.form.dataset.searchPhase;
    this.origin?.removeAttribute('data-search-origin-hidden'); this.origin?.setAttribute('aria-expanded','false');
    if (restoreFocus && this.origin?.isConnected) this.origin.focus({preventScroll:true});
  }

  private cancel() { this.revision++; this.animations.forEach(animation => animation.cancel()); this.animations = []; }
  disconnectedCallback() { this.controller?.abort(); void this.close(false, true); }
}
if (!customElements.get('dock-search')) customElements.define('dock-search', DockSearch);
