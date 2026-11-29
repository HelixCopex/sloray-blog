import { clientGet, clientWrite } from './api';
import { notify } from './toast';
import type { components } from './schema';

interface Widget {
  configure(options: { serverUrl: string }): void;
  render(container: HTMLElement, options: { siteKey: string; responseField: boolean }): string;
  getResponse(id: string): string | null;
  reset(id: string): void;
  destroy(id: string): void;
}
declare global {
  interface Window {
    FCaptcha?: Widget;
  }
}
let loading: Promise<Widget> | undefined;
function captcha(): Promise<Widget> {
  if (window.FCaptcha) return Promise.resolve(window.FCaptcha);
  if (!loading)
    loading = new Promise<Widget>((resolve, reject) => {
      const script = document.createElement('script');
      script.src = '/vendor/fcaptcha/fcaptcha-1.53.0.min.js';
      script.onload = () =>
        window.FCaptcha ? resolve(window.FCaptcha) : reject(new Error('验证码加载失败'));
      script.onerror = () => {
        script.remove();
        reject(new Error('验证码加载失败，请重新打开评论框'));
      };
      document.head.append(script);
    }).catch((error) => {
      loading = undefined;
      throw error;
    });
  return loading;
}
interface Entry {
  id: string;
  thread: string;
  label: string;
}
export function commentComposer(form: HTMLFormElement, signal: AbortSignal) {
  const el = <T extends HTMLElement>(selector: string) => form.querySelector<T>(selector)!;
  const name = el<HTMLInputElement>('[name=guest_name]');
  const email = el<HTMLInputElement>('[name=guest_email]');
  const verified = el<HTMLSelectElement>('[name=verified_email]');
  const body = el<HTMLTextAreaElement>('textarea');
  const picker = el<HTMLSelectElement>('[data-quote-picker]');
  const selected = el<HTMLElement>('[data-selected-quotes]');
  const section = document.querySelector<HTMLElement>('.discussion');
  const entries: Entry[] = JSON.parse(
    section?.querySelector('[data-comment-entries]')?.textContent ?? '[]',
  );
  const quotes = new Map<string, Entry>();
  let thread = '';
  let widgetId: string | undefined;
  let generation = 0;
  let redirecting = false;
  const draftKey = 'comment-oauth:' + location.pathname + location.search;
  const snapshot = () =>
    JSON.stringify([name.value, email.value, body.value, thread, [...quotes.values()]]);
  function draw() {
    selected.replaceChildren();
    picker.replaceChildren(new Option('选择评论…', ''));
    for (const entry of quotes.values()) {
      const chip = document.createElement('button');
      chip.type = 'button';
      chip.className = 'quote-card';
      chip.dataset.removeQuote = entry.id;
      chip.textContent = entry.label + ' ×';
      chip.ariaLabel = '移除引用 ' + entry.label;
      selected.append(chip);
    }
    for (const e of entries) if (!quotes.has(e.id)) picker.add(new Option(e.label, e.id));
    el('[data-add-quote]').hidden = picker.options.length < 2;
  }
  function add(id: string) {
    const entry = entries.find((e) => e.id === id);
    if (entry) {
      if (!thread) thread = entry.thread;
      quotes.set(id, entry);
      draw();
    }
  }
  picker.addEventListener('change', () => add(picker.value), { signal });
  form.addEventListener(
    'click',
    (e) => {
      const button = (e.target as Element).closest<HTMLButtonElement>('button');
      if (button?.dataset.removeQuote) {
        quotes.delete(button.dataset.removeQuote);
        if (!quotes.size) thread = '';
        draw();
      }
      const face = button?.dataset.face;
      if (face) {
        const { selectionStart: start, selectionEnd: end } = body;
        if (body.value.length - end + start + face.length <= body.maxLength)
          body.setRangeText(face, start, end, 'end');
        body.focus();
      }
    },
    { signal },
  );
  function destroyWidget() {
    generation++;
    if (widgetId) window.FCaptcha?.destroy(widgetId);
    widgetId = undefined;
    el('[data-captcha]').replaceChildren();
  }
  async function activate() {
    const run = ++generation;
    try {
      const session = await clientGet<components['schemas']['CommentSession']>(
        '/comment-auth/session',
        { signal },
      );
      if (run !== generation || signal.aborted) return;
      const signed = Boolean(session.login && session.emails.length);
      verified.disabled = !signed;
      el('[data-captcha]').hidden = signed;
      el('[data-guest-fields]').hidden = signed;
      email.disabled = signed;
      name.disabled = signed;
      el('[data-reader-fields]').hidden = !signed;
      el('[data-github-login]').hidden = signed || !session.github_available;
      el('[data-reader-name]').textContent = session.login ?? '';
      const oldEmail = verified.value;
      verified.replaceChildren(
        ...session.emails.map((e) => new Option(e.email, e.email, false, e.primary)),
      );
      if (signed && !session.emails.some((e) => e.primary)) {
        const placeholder = new Option('选择已验证邮箱', '', true, true);
        placeholder.disabled = true;
        verified.prepend(placeholder);
      }
      if (session.emails.some((e) => e.email === oldEmail)) verified.value = oldEmail;
      if (signed) {
        destroyWidget();
        return;
      }
      if (!widgetId) {
        const api = await captcha();
        if (run !== generation || signal.aborted) return;
        api.configure({ serverUrl: '/api/v1/comment-captcha' });
        widgetId = api.render(el('[data-captcha]'), {
          siteKey: 'sloray-comments',
          responseField: false,
        });
      }
    } catch (error) {
      if (!signal.aborted) notify(String(error), 'error');
    }
  }
  el('[data-github-login]').addEventListener(
    'click',
    () => {
      try {
        sessionStorage.setItem(draftKey, snapshot());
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
      const [n, e, b, t, items] = JSON.parse(raw);
      name.value = n;
      email.value = e;
      body.value = b;
      thread = t;
      for (const entry of items) {
        const visible = entries.find((item) => item.id === entry.id);
        if (visible) quotes.set(visible.id, visible);
      }
      if (!quotes.size) thread = '';
      draw();
      return true;
    } catch {
      return false;
    }
  }
  function reset() {
    form.reset();
    quotes.clear();
    thread = '';
    draw();
    if (widgetId) window.FCaptcha?.reset(widgetId);
  }
  signal.addEventListener('abort', destroyWidget, { once: true });
  draw();
  return {
    add,
    activate,
    restore,
    reset,
    snapshot,
    destroyWidget,
    redirecting: () => redirecting,
    async submit(slug: string) {
      const token = widgetId ? window.FCaptcha?.getResponse(widgetId) : undefined;
      if (verified.disabled && !token) throw new Error('请先完成人机验证。');
      await clientWrite('/posts/' + encodeURIComponent(slug) + '/comments', 'POST', {
        body_md: body.value,
        guest_name: name.value,
        guest_email: verified.disabled ? email.value : null,
        verified_email: verified.disabled ? null : verified.value,
        captcha_token: token,
        thread_id: thread || section?.dataset.thread || null,
        quote_ids: [...quotes.keys()],
        website: el<HTMLInputElement>('[name=website]').value,
      });
    },
    retry() {
      if (widgetId) window.FCaptcha?.reset(widgetId);
    },
  };
}
