import { ApiRequestError } from './api';
import { commentComposer } from './comment-composer';
import type { DockContext } from './dock-context';
import { notify } from './toast';
import { bindDialogMotion } from './dialog-motion';
class ActionDialogs extends HTMLElement {
  private controller?: AbortController;
  private disposeMotion?: () => void;
  connectedCallback() {
    this.controller = new AbortController(); const { signal } = this.controller;
    const comment = this.querySelector<HTMLDialogElement>('[data-comment-dialog]')!;
    const motion = bindDialogMotion(comment, comment.querySelector<HTMLElement>('.action-dialog-content')!);
    this.disposeMotion = motion.destroy;
    const openComment = (origin = document.querySelector<HTMLElement>('[data-comment-open]') ?? undefined) => motion.open(origin);
    const form = comment.querySelector<HTMLFormElement>('form')!;
    const text = form.elements.namedItem('body_md') as HTMLTextAreaElement;
    const composer = commentComposer(form, signal);
    const nickname = form.elements.namedItem('guest_name') as HTMLInputElement;
    let baseline = composer.snapshot(), submitting = false;
    const closeComment = () => { if (!submitting) motion.close(); };
    const dirty = () => composer.snapshot() !== baseline;
    const dockContext = (): DockContext => JSON.parse(document.querySelector<HTMLElement>('site-dock')?.dataset.context ?? '{"kind":"other"}');
    const approve = () => !submitting && (!dirty() || confirm('有尚未提交的评论，确定放弃并离开？'));
    document.addEventListener('click', event => {
      const button = (event.target as Element).closest<HTMLElement>('[data-comment-open], [data-quote]'); if (!button) return;
      if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey || event.button !== 0) return;
      event.preventDefault();
      if (dockContext().kind === 'post') {
        if (button.dataset.quote) composer.add(button.dataset.quote);
        openComment(button);
        void composer.activate();
        (button.dataset.quote || nickname.value || nickname.disabled ? text : nickname).focus();
      }
    }, { capture: true, signal });
    if (dockContext().kind === 'post' && composer.restore()) {
      if (location.hash === '#comment-auth-incomplete') notify('未取得已验证邮箱，可重试或以访客身份提交。','error');
      openComment();
      void composer.activate();
    }
    comment.addEventListener('close', composer.destroyWidget, {signal});
    this.addEventListener('click', event => {
      const close = (event.target as Element).closest('[data-close-dialog]');
      if (close) closeComment();
      if (event.target === comment) {
        const rect = comment.getBoundingClientRect();
        if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) closeComment();
      }
    }, { signal });
    this.addEventListener('keydown', event => { if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); closeComment(); } }, { signal });
    comment.addEventListener('cancel', event => { event.preventDefault(); closeComment(); }, { signal });
    // Astro treats preventDefault on preparation as a full navigation, not cancellation.
    // Intercept history before the router, then restore the entry without replacing the page.
    let historyIndex = history.state?.index ?? 0, restoring = false;
    let pagePath = location.pathname + location.search;
    document.addEventListener('astro:page-load', () => { historyIndex = history.state?.index ?? historyIndex; pagePath = location.pathname + location.search; }, { signal });
    document.addEventListener('sloray:before-history', event => {
      const pop = (event as CustomEvent<PopStateEvent>).detail;
      if (restoring) { restoring = false; event.preventDefault(); return; }
      const next = pop.state?.index;
      if (next === undefined || pagePath === location.pathname + location.search) return;
      if (!approve()) {
        event.preventDefault(); restoring = true; history.go(historyIndex - next);
        openComment();
      } else { historyIndex = next; baseline = composer.snapshot(); }
    }, { signal });
    document.addEventListener('click', event => {
      const link = (event.target as Element).closest<HTMLAnchorElement>('a[href]');
      if (!link || link.hasAttribute('data-search-open') || link.target === '_blank' || link.hasAttribute('download') || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
      if (new URL(link.href).pathname === location.pathname && new URL(link.href).search === location.search) return;
      if (!approve()) { event.preventDefault(); event.stopImmediatePropagation(); openComment(); }
      else baseline = composer.snapshot();
    }, { capture: true, signal });
    window.addEventListener('beforeunload', event => { if (!composer.redirecting() && (dirty() || submitting)) { openComment(); event.preventDefault(); } }, { signal });
    document.addEventListener('sloray:before-search-navigation', event => {
      if (!approve()) { event.preventDefault(); openComment(); return; }
      baseline = composer.snapshot();
    }, { signal });
    form.addEventListener('submit', async event => {
      event.preventDefault(); const context = dockContext(); if (submitting || context.kind !== 'post' || !context.slug) return;
      const submit = form.querySelector<HTMLButtonElement>('button[type=submit]')!;
      submitting = true;
      submit.disabled = true;
      form.inert = true;
      try {
        await composer.submit(context.slug);
        composer.reset();
        baseline = composer.snapshot();
        notify('评论已提交，审核通过后显示。', 'success');
        motion.close();
      } catch (error) {
        if (error instanceof ApiRequestError && error.status === 401) {
          await composer.activate();
          notify('读者会话已过期，草稿已保留。请重新验证邮箱，或填写访客信息。', 'error');
        } else {
          composer.retry();
          notify(String(error), 'error');
        }
      } finally {
        submitting = false;
        form.inert = false;
        submit.disabled = false;
      }
    }, { signal });
  }
  disconnectedCallback() { this.controller?.abort(); this.disposeMotion?.(); }
}
if (!customElements.get('action-dialogs')) customElements.define('action-dialogs', ActionDialogs);
