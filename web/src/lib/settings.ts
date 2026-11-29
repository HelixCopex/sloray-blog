import { navigate } from 'astro:transitions/client';
import { ApiRequestError, clientWrite } from './api';
import { settingsConflictMessage, settingsInput, settingsPath, type SettingsSection } from './settings-model';
import { notify } from './toast';

document.addEventListener('astro:page-load', () => {
  document.querySelectorAll<HTMLFormElement>('[data-settings-form]').forEach(form => {
    if (form.dataset.bound) return;
    form.dataset.bound = 'true';
    const copy = form.querySelector<HTMLButtonElement>('[data-copy-callback]');
    const callback = form.querySelector<HTMLInputElement>('#github_callback_url');
    if (copy && callback) {
      copy.hidden = false;
      copy.addEventListener('click', async () => {
        try {
          await navigator.clipboard.writeText(callback.value);
          notify('回调地址已复制。', 'success');
        } catch {
          callback.focus();
          callback.select();
          notify('已选中回调地址，请手动复制。', 'info');
        }
      });
    }
    form.addEventListener('submit', async event => {
      event.preventDefault();
      if (form.dataset.busy) return;
      const section = form.dataset.settingsForm as SettingsSection;
      const input = settingsInput(new FormData(form), section);
      const buttons = [...document.querySelectorAll<HTMLButtonElement>('[data-settings-form] button')];
      form.dataset.busy = 'true'; buttons.forEach(button => { button.disabled = true; });
      try {
        await clientWrite(settingsPath(section), 'PUT', input);
        if (!form.isConnected) return;
        form.querySelectorAll<HTMLInputElement>('[data-secret]').forEach(field => { field.value = ''; });
        await navigate(`/admin/settings?saved=${section}`, { history: 'replace' });
      } catch (error) {
        if (form.isConnected) notify(error instanceof ApiRequestError && error.status === 409 ? settingsConflictMessage : error instanceof Error ? error.message : '保存失败，请稍后重试。', 'error');
      } finally { delete form.dataset.busy; buttons.forEach(button => { button.disabled = false; }); }
    });
  });
});
