import { ApiRequestError, clientGet, clientWrite } from './api';
import { GuestCheckTimeout, loadCaptcha } from './comment-captcha';
import { GuestVerification } from './comment-guest-verification';
import { bindCommentPickers } from './comment-pickers';
import { commentQuotes } from './comment-quotes';
import { commentWebsite } from './comment-website';
import { notify } from './toast';
import type { components } from './schema';

export function commentComposer(form: HTMLFormElement, signal: AbortSignal) {
  const el = <T extends HTMLElement>(selector: string) => form.querySelector<T>(selector)!;
  const name = el<HTMLInputElement>('[name=guest_name]');
  const email = el<HTMLInputElement>('[name=guest_email]');
  const website = el<HTMLInputElement>('[name=personal_website_url]');
  const verified = el<HTMLSelectElement>('[name=verified_email]');
  const body = el<HTMLTextAreaElement>('textarea');
  const section = document.querySelector<HTMLElement>('.discussion');
  const quotes = commentQuotes(form, section, signal);
  bindCommentPickers(form, signal);
  const error = el<HTMLElement>('#comment-field-error');
  const submitLabel = el<HTMLElement>('[data-submit-label]');
  let check: GuestVerification | undefined;
  let identity: 'guest' | 'reader' | 'site' | undefined;
  let activating: Promise<void> | undefined;
  let generation = 0;
  let redirecting = false;
  const draftKey = 'comment-oauth:' + location.pathname + location.search;
  const snapshot = () =>
    JSON.stringify([name.value, email.value, body.value, quotes.thread(), quotes.ids(), website.value]);
  function clearError() {
    const previous = form.querySelector('[aria-invalid="true"]');
    previous?.removeAttribute('aria-invalid');
    previous?.removeAttribute('aria-describedby');
    error.hidden = true;
    error.textContent = '';
  }
  function validate() {
    clearError();
    const tooLong = Array.from(body.value.trim()).length > Number(body.dataset.maxChars);
    for (const field of [name, email, verified, website, body]) {
      if (field.disabled) continue;
      if (field === website ? (!website.value.trim() || commentWebsite(website.value)) :
          (field.validity.valid && field.value.trim() && (field !== body || !tooLong))) continue;
      field.setAttribute('aria-invalid', 'true');
      field.setAttribute('aria-describedby', error.id);
      field.closest('.comment-field')!.after(error);
      error.hidden = false;
      error.textContent = field === name ? '请填写昵称。' : field === email ? '请填写有效邮箱。' :
        field === verified ? '请选择已验证邮箱。' : field === website ?
        '请填写不含账号密码的完整 http:// 或 https:// 网址，最长 2048 字节。' :
        tooLong ? `评论最多可填写 ${body.dataset.maxChars} 字。` : '请填写评论内容。';
      field.focus();
      return false;
    }
    return true;
  }
  form.addEventListener('input', event => {
    if ((event.target as HTMLElement).getAttribute('aria-invalid') === 'true') clearError();
  }, { signal });
  function deactivate() {
    generation++;
    identity = undefined;
    delete form.dataset.identity;
    el('[data-site-fields]').hidden = true;
    el('[data-site-name]').textContent = '';
    clearError();
    for (const panel of form.querySelectorAll<HTMLElement>(':popover-open')) panel.hidePopover();
    check?.destroy();
    check = undefined;
  }
  function activate(show?: () => void) {
    const task = loadIdentity(show).finally(() => {
      if (activating === task) activating = undefined;
    });
    activating = task;
    return task;
  }
  async function loadIdentity(show?: () => void) {
    deactivate();
    const run = generation;
    try {
      const session = await clientGet<components['schemas']['CommentSession']>(
        '/comment-auth/session', { signal: AbortSignal.any([signal, AbortSignal.timeout(8000)]) },
      );
      if (run !== generation || signal.aborted) return;
      const account = session.site_account;
      const reader = !account && Boolean(session.login && session.emails.length);
      const guest = !account && !reader;
      verified.disabled = !reader;
      el('[data-guest-fields]').hidden = !guest;
      email.disabled = !guest;
      name.disabled = !guest;
      website.disabled = Boolean(account);
      el('[data-personal-website]').hidden = website.disabled;
      el('[data-reader-fields]').hidden = !reader;
      el('[data-site-fields]').hidden = !account;
      submitLabel.textContent = account ? '发布' : '提交审核';
      if (account) {
        el('[data-site-name]').textContent = account.display_name;
        el('[data-site-role]').textContent = account.role === 'admin' ? '站长' : '本站作者';
      }
      el('[data-github-login]').hidden = !guest || !session.github_available;
      el('[data-reader-name]').textContent = session.login ?? '';
      const oldEmail = verified.value;
      verified.replaceChildren(
        ...session.emails.map((e) => new Option(e.email, e.email, false, e.primary)),
      );
      if (reader && !session.emails.some((e) => e.primary)) {
        const placeholder = new Option('选择已验证邮箱', '', true, true);
        placeholder.disabled = true;
        verified.prepend(placeholder);
      }
      if (session.emails.some((e) => e.email === oldEmail)) verified.value = oldEmail;
      // Resolve identity before opening so the modal has its final size on the first frame.
      show?.();
      show = undefined;
      if (guest) {
        const api = await loadCaptcha();
        if (run !== generation || signal.aborted) return;
        check = new GuestVerification(api, el('[data-guest-verification]'));
      }
      identity = account ? 'site' : reader ? 'reader' : 'guest';
      form.dataset.identity = identity;
    } catch (error) {
      if (run !== generation || signal.aborted) return;
      show?.();
      notify(String(error), 'error');
    }
  }
  el('[data-github-login]').addEventListener(
    'click',
    () => {
      try {
        // OAuth 往返期间只保留一次性正文草稿；昵称、邮箱与个人网站不写入会话存储。
        sessionStorage.setItem(draftKey, JSON.stringify({ body: body.value }));
        redirecting = true;
        location.assign(
          '/api/v1/comment-auth/github?return_to=' +
            encodeURIComponent(location.pathname + location.search),
        );
      } catch {
        notify('无法保存授权返回时使用的草稿。', 'error');
      }
    },
    { signal },
  );
  el('[data-reader-logout]').addEventListener(
    'click',
    async () => {
      try {
        await clientWrite('/comment-auth/logout', 'POST', {});
        await activate();
      } catch (error) {
        notify(String(error), 'error');
      }
    },
    { signal },
  );
  function restore() {
    try {
      const raw = sessionStorage.getItem(draftKey);
      if (!raw) return false;
      sessionStorage.removeItem(draftKey);
      // 只恢复正文：兼容旧数组草稿（旧格式为 [昵称, 邮箱, 正文, 线程, 引用, 网站]）与
      // 新的 { body } 对象；昵称、邮箱、网站与引用不再持久化，也不回填。
      const draft = JSON.parse(raw) as unknown;
      const savedBody = Array.isArray(draft)
        ? draft[2]
        : typeof draft === 'object' && draft !== null ? (draft as { body?: unknown }).body : undefined;
      if (typeof savedBody === 'string' && savedBody) body.value = savedBody;
      return true;
    } catch {
      return false;
    }
  }
  function reset() {
    form.reset();
    quotes.restore('', []);
    clearError();
  }
  signal.addEventListener('abort', deactivate, { once: true });
  return {
    add: quotes.add,
    activate,
    restore,
    reset,
    snapshot,
    deactivate,
    redirecting: () => redirecting,
    async ready() {
      if (!identity) await (activating ?? activate());
      if (!identity || signal.aborted) throw new Error('无法确认发言身份，请重试。');
      return validate();
    },
    async submit(slug: string) {
      const run = generation;
      let token;
      if (check) {
        try {
          token = await check.ticket(!el('[data-github-login]').hidden);
          if (!token) return 'verification-required' as const;
        } catch (error) {
          if (error instanceof GuestCheckTimeout && run === generation) deactivate();
          throw error;
        }
      }
      if (signal.aborted || run !== generation) throw new Error('评论会话已关闭。');
      const comment = {
        as_site_account: identity === 'site',
        body_md: body.value,
        guest_name: identity === 'guest' ? name.value : undefined,
        guest_email: identity === 'guest' ? email.value : null,
        verified_email: identity === 'reader' ? verified.value : null,
        personal_website_url: identity === 'site' ? undefined : commentWebsite(website.value),
        captcha_token: token,
        thread_id: quotes.thread() || section?.dataset.thread || null,
        quote_ids: quotes.ids(),
        website: el<HTMLInputElement>('[name=website]').value,
      } satisfies components['schemas']['WriteComment'];
      // An older API rejects this envelope instead of publishing without the website.
      const payload = comment.personal_website_url ? { comment } : comment;
      let generating = false;
      const published = await clientWrite<components['schemas']['PublishedComment'] | undefined>(
        '/posts/' + encodeURIComponent(slug) + '/comments', 'POST', payload, signal,
        response => { generating = response.headers.get('x-sloray-render-state') === 'pending'; },
      ).catch(error => {
        if (run === generation) check?.discardSubmittedTicket();
        if (comment.personal_website_url && error instanceof ApiRequestError &&
            error.status === 422 && error.code === 'unknown_error') {
          throw new Error('当前服务未接受带个人网站的评论。草稿已保留，请稍后重试。');
        }
        throw error;
      });
      return generating ? 'generating' as const : published;
    },
  };
}
