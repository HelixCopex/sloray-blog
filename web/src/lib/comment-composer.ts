import { clientGet, clientWrite } from './api';
import { guestTicket, loadCaptcha, type SilentCheck } from './comment-captcha';
import { notify } from './toast';
import type { components } from './schema';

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
  let check: SilentCheck | undefined;
  let identity: 'guest' | 'reader' | 'site' | undefined;
  let activating: Promise<void> | undefined;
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
  function deactivate() {
    generation++;
    identity = undefined;
    delete form.dataset.identity;
    el('[data-site-fields]').hidden = true;
    el('[data-site-name]').textContent = '';
    el('[data-site-email]').textContent = '';
    check?.destroy();
    check = undefined;
  }
  function activate(show?: () => void) {
    const task = loadIdentity(show);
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
      el('[data-reader-fields]').hidden = !reader;
      el('[data-site-fields]').hidden = !account;
      el('[data-moderation-note]').hidden = Boolean(account);
      if (account) {
        el('[data-site-name]').textContent = account.display_name + (account.role === 'admin' ? '（站长）' : '（本站作者）');
        el('[data-site-email]').textContent = account.email;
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
        check = api.invisible({ siteKey: 'sloray-comments', serverUrl: '/api/v1/comment-captcha', autoScore: false });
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
  }
  signal.addEventListener('abort', deactivate, { once: true });
  draw();
  return {
    add,
    activate,
    restore,
    reset,
    snapshot,
    deactivate,
    redirecting: () => redirecting,
    async submit(slug: string) {
      if (!identity) await activating;
      if (!identity) await activate();
      if (!identity || signal.aborted) throw new Error('无法确认发言身份，请重试。');
      if (!form.reportValidity()) return false;
      const token = check ? await guestTicket(check, !el('[data-github-login]').hidden) : undefined;
      if (signal.aborted) throw new Error('已离开评论页面。');
      return clientWrite<components['schemas']['PublishedComment'] | undefined>('/posts/' + encodeURIComponent(slug) + '/comments', 'POST', {
        as_site_account: identity === 'site',
        body_md: body.value,
        guest_name: identity === 'guest' ? name.value : undefined,
        guest_email: identity === 'guest' ? email.value : null,
        verified_email: identity === 'reader' ? verified.value : null,
        captcha_token: token,
        thread_id: thread || section?.dataset.thread || null,
        quote_ids: [...quotes.keys()],
        website: el<HTMLInputElement>('[name=website]').value,
      }, signal);
    },
  };
}
