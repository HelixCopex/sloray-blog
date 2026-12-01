import { ApiRequestError, clientWrite } from './api';
import { accountPath, avatarImage, avatarInput, passwordInput, passwordMismatch, passwordUpdatedLogin, type AccountAvatar } from './account-form';
import { notify } from './toast';

function bindAvatar(form: HTMLFormElement) {
  const options = form.querySelector<HTMLFieldSetElement>('fieldset')!;
  const sync = () => {
    for (const field of options.querySelectorAll<HTMLInputElement>('.source-fields input')) {
      field.disabled = !field.closest('.avatar-option')?.querySelector(':checked');
      field.required = !field.disabled;
    }
  };
  sync();
  options.addEventListener('change', sync);
  const image = document.querySelector<HTMLImageElement>('[data-account-image]')!;
  image.addEventListener('error', () => { image.hidden = true; });
  if (image.complete && !image.naturalWidth) image.hidden = true;
  return async (data: FormData) => {
    options.disabled = true;
    try {
      const avatar = await clientWrite<AccountAvatar>(accountPath + '/avatar', 'PUT', avatarInput(data));
      if (!form.isConnected) return;
      const identifier = form.elements.namedItem(avatar.source);
      if (identifier instanceof HTMLInputElement) identifier.value = avatar.identifier;
      if (avatar.has_avatar) {
        image.src = avatarImage + '?v=' + Date.now();
        image.hidden = false;
      } else {
        image.hidden = true;
        image.removeAttribute('src');
      }
      notify('头像已保存。', 'success');
    } finally { options.disabled = false; }
  };
}

function bindPassword(form: HTMLFormElement) {
  const fields = form.querySelectorAll<HTMLInputElement>('input[type=password]');
  const next = form.querySelector<HTMLInputElement>('#new-password')!;
  const confirm = form.querySelector<HTMLInputElement>('#confirm-password')!;
  const toggle = form.querySelector<HTMLInputElement>('[data-show-passwords]')!;
  toggle.closest('label')!.hidden = false;
  toggle.addEventListener('change', () => {
    fields.forEach(field => { field.type = toggle.checked ? 'text' : 'password'; });
  });
  const match = () => confirm.setCustomValidity(confirm.value && confirm.value !== next.value ? passwordMismatch : '');
  next.addEventListener('input', match);
  confirm.addEventListener('input', match);
  return async (data: FormData) => {
    match();
    if (!form.reportValidity()) return;
    await clientWrite(accountPath + '/password', 'PUT', passwordInput(data));
    form.reset();
    window.location.replace(passwordUpdatedLogin);
  };
}

document.addEventListener('astro:page-load', () => {
  for (const form of document.querySelectorAll<HTMLFormElement>('#account-avatar, #account-password')) {
    if (form.dataset.bound) continue;
    const save = form.id === 'account-avatar' ? bindAvatar(form) : bindPassword(form);
    const button = form.querySelector<HTMLButtonElement>('button[type=submit]')!;
    form.dataset.bound = 'true';
    form.addEventListener('submit', async event => {
      event.preventDefault();
      if (button.disabled) return;
      const data = new FormData(form);
      button.disabled = true;
      button.setAttribute('aria-busy', 'true');
      try { await save(data); }
      catch (error) {
        if (form.isConnected) notify(error instanceof ApiRequestError ? error.message : '保存失败，请稍后重试。', 'error');
      } finally {
        button.disabled = false;
        button.removeAttribute('aria-busy');
      }
    });
  }
});
