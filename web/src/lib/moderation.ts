import { ApiRequestError, clientWrite } from './api';
import type { components } from './schema';
import { notify } from './toast';

document.addEventListener('astro:page-load', () => {
  const list = document.querySelector<HTMLElement>('[data-moderation]');
  if (list && !list.dataset.bound) {
    list.dataset.bound = 'true';
    list.addEventListener('click', async event => {
      const button = (event.target as Element).closest<HTMLButtonElement>('button[data-status], button[data-delete]');
      const item = button?.closest<HTMLElement>('[data-id]');
      if (!button || !item || item.ariaBusy === 'true') return;
      const removing = button.hasAttribute('data-delete');
      const noun = list.dataset.noun || '评论';
      // Deletion is permanent, so it asks first; status changes stay one click.
      if (removing && !confirm(`永久删除这条${noun}？删除后无法恢复。`)) return;
      const controls = [...item.querySelectorAll<HTMLButtonElement>('button')];
      item.ariaBusy = 'true';
      controls.forEach(control => { control.disabled = true; });
      try {
        let generating = false;
        const endpoint = list.dataset.endpoint || '/admin/comments';
        const path = `${endpoint}/${item.dataset.id}`;
        if (removing) await clientWrite(path, 'DELETE', {});
        else {
          await clientWrite(path, 'PUT', {
            status: button.dataset.status, expected_status: list.dataset.queue,
          }, undefined, response => { generating = response.headers.get('x-sloray-render-state') === 'pending'; });
        }
        if (!list.isConnected) return;
        const neighbor = item.nextElementSibling ?? item.previousElementSibling;
        item.remove();
        const nextPage = document.querySelector<HTMLAnchorElement>('[data-review-next]');
        if (!list.childElementCount) {
          if (nextPage) { location.assign(nextPage.href); return; }
          document.querySelector<HTMLElement>('[data-review-empty]')!.hidden = false;
        }
        (neighbor?.querySelector('button') ?? document.querySelector<HTMLAnchorElement>('.review-tabs [aria-current]'))?.focus();
        notify(
          removing ? `${noun}已删除。`
            : generating ? `${noun}已通过审核，正在生成正文。`
            : `${noun}状态已更新。`,
          'success',
        );
      } catch (error) {
        if (!list.isConnected) return;
        if (error instanceof ApiRequestError && error.status === 409) {
          notify(removing
            ? `这条${noun}已不在垃圾列表，已刷新队列。`
            : `这条${noun}已被处理，已刷新队列。`, 'info', {persist:true});
          location.reload();
        } else {
          notify(String(error), 'error');
          item.ariaBusy = 'false';
          controls.forEach(control => { control.disabled = false; });
          button.focus();
        }
      }
    });
  }
  const form = document.querySelector<HTMLFormElement>('[data-policy-form]');
  if (!form || form.dataset.bound) return;
  form.dataset.bound = 'true';
  form.addEventListener('submit', async event => {
    event.preventDefault();
    const button = form.querySelector<HTMLButtonElement>('button[type=submit]')!;
    if (button.disabled) return;
    const data = new FormData(form);
    const policy: components['schemas']['ModerationPolicy'] = {
      enabled: data.has('enabled'), allow_readers: data.has('allow_readers'), allow_guests: data.has('allow_guests'),
      max_chars: Number(data.get('max_chars')), max_urls: Number(data.get('max_urls')), max_quotes: Number(data.get('max_quotes')),
      hold_terms: String(data.get('hold_terms')).split(/\r?\n/).map(term => term.trim()).filter(Boolean),
      version: Number(form.dataset.version),
    };
    button.disabled = true;
    try {
      const saved = await clientWrite<typeof policy>('/admin/comments/policy', 'PUT', policy);
      if (!form.isConnected) return;
      form.dataset.version = String(saved.version);
      notify('自动审核规则已保存。', 'success');
    } catch (error) {
      if (form.isConnected) notify(error instanceof ApiRequestError && error.status === 409 ?
        '规则已在其他页面修改。请刷新并确认最新规则后再保存。' : String(error), 'error');
    } finally { button.disabled = false; }
  });
});
