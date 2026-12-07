import { ApiRequestError, clientGet, clientWrite } from './api';
import { GuestCheckTimeout, loadCaptcha } from './comment-captcha';
import { GuestVerification } from './comment-guest-verification';
import { commentWebsite } from './comment-website';
import type { components } from './schema';
import { notify } from './toast';

const DRAFT_KEY = 'sloray-guestbook-oauth-draft';
const MAX_CHARS = 500;
const shortDate = new Intl.DateTimeFormat('zh-CN', {
  timeZone: 'Asia/Shanghai', year: 'numeric', month: '2-digit', day: '2-digit',
});
const fullDate = new Intl.DateTimeFormat('zh-CN', {
  timeZone: 'Asia/Shanghai', dateStyle: 'medium', timeStyle: 'short',
});

function createProofBadge(label: string, site: boolean) {
  const badge = document.createElement('span');
  badge.className = site ? 'email-proof site-proof' : 'email-proof';
  badge.setAttribute('role', 'img');
  badge.setAttribute('aria-label', label);
  badge.title = label;
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('class', 'icon');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  const use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
  use.setAttribute('href', '#mi-check');
  svg.append(use);
  badge.append(svg);
  return badge;
}

function renderMessageItem(item: components['schemas']['GuestbookMessage']) {
  const li = document.createElement('li');
  li.className = 'guestbook-item';
  const head = document.createElement('div');
  head.className = 'guestbook-item-head';

  const avatar = document.createElement('span');
  avatar.className = 'guestbook-avatar';
  avatar.setAttribute('aria-hidden', 'true');
  if (item.site_role) avatar.dataset.role = item.site_role;
  avatar.textContent = Array.from(item.author_name.trim())[0] ?? '客';
  if (item.has_avatar) {
    const img = document.createElement('img');
    img.width = 32;
    img.height = 32;
    img.loading = 'lazy';
    img.decoding = 'async';
    img.alt = '';
    img.src = `/api/v1/messages/${item.id}/avatar`;
    avatar.append(img);
  }

  const authorGroup = document.createElement('span');
  authorGroup.className = 'guestbook-author-group';
  const website = commentWebsite(item.personal_website_url);
  if (website) {
    const link = document.createElement('a');
    link.className = 'guestbook-author';
    link.href = website;
    link.target = '_blank';
    link.rel = 'noopener noreferrer ugc';
    link.textContent = item.author_name;
    authorGroup.append(link);
  } else {
    const strong = document.createElement('strong');
    strong.className = 'guestbook-author';
    strong.textContent = item.author_name;
    authorGroup.append(strong);
  }
  const roleLabel = item.site_role === 'admin' ? '站长' : item.site_role ? '作者' : undefined;
  if (roleLabel) authorGroup.append(createProofBadge(roleLabel, true));
  else if (item.email_verified) authorGroup.append(createProofBadge('GitHub 已验证邮箱', false));

  const time = document.createElement('time');
  time.className = 'guestbook-time';
  time.dateTime = item.created_at;
  const parsed = new Date(item.created_at);
  time.title = fullDate.format(parsed);
  time.textContent = shortDate.format(parsed);

  head.append(avatar, authorGroup, time);
  const body = document.createElement('p');
  body.className = 'guestbook-body';
  body.textContent = item.body;
  li.append(head, body);
  return li;
}

class GuestbookComposer extends HTMLElement {
  private controller?: AbortController;
  private check?: GuestVerification;

  connectedCallback() {
    this.controller = new AbortController();
    const { signal } = this.controller;
    const details = this.closest<HTMLDetailsElement>('details.guestbook-compose');
    const form = this.querySelector<HTMLFormElement>('[data-guestbook-form]')!;
    const fieldset = form.querySelector<HTMLFieldSetElement>('fieldset')!;
    const guestWrap = form.querySelector<HTMLElement>('[data-gb-guest]')!;
    const readerWrap = form.querySelector<HTMLElement>('[data-gb-reader]')!;
    const siteWrap = form.querySelector<HTMLElement>('[data-gb-site]')!;
    const websiteWrap = form.querySelector<HTMLElement>('[data-gb-website-wrap]')!;
    const nameInput = form.querySelector<HTMLInputElement>('[name="guest_name"]')!;
    const emailInput = form.querySelector<HTMLInputElement>('[name="guest_email"]')!;
    const websiteInput = form.querySelector<HTMLInputElement>('[name="personal_website_url"]')!;
    const verifiedSelect = form.querySelector<HTMLSelectElement>('[name="verified_email"]')!;
    const bodyInput = form.querySelector<HTMLTextAreaElement>('[name="body"]')!;
    const honeypot = form.querySelector<HTMLInputElement>('[name="website"]')!;
    const countLabel = form.querySelector<HTMLElement>('[data-gb-count]')!;
    const errorBox = form.querySelector<HTMLElement>('[data-gb-error]')!;
    const statusBox = form.querySelector<HTMLElement>('[data-gb-status]')!;
    const submitLabel = form.querySelector<HTMLElement>('[data-gb-submit-label]')!;
    const githubBtn = form.querySelector<HTMLButtonElement>('[data-gb-github]')!;
    const logoutBtn = form.querySelector<HTMLButtonElement>('[data-gb-reader-logout]')!;
    const verifyPanel = form.querySelector<HTMLElement>('[data-guest-verification]')!;

    let identity: 'guest' | 'reader' | 'site' | undefined;
    let githubAvailable = false;
    let loadingIdentity: Promise<void> | undefined;
    let submitting = false;

    const updateCount = () => {
      const len = Array.from(bodyInput.value).length;
      countLabel.textContent = `${len} / ${MAX_CHARS}`;
      countLabel.dataset.over = len > MAX_CHARS ? 'true' : '';
    };
    const showError = (message: string) => {
      errorBox.textContent = message;
      errorBox.hidden = !message;
    };
    const resetVerification = () => {
      this.check?.destroy();
      this.check = undefined;
    };

    const loadIdentity = async () => {
      resetVerification();
      fieldset.disabled = true;
      try {
        const session = await clientGet<components['schemas']['CommentSession']>(
          '/comment-auth/session',
          { signal: AbortSignal.any([signal, AbortSignal.timeout(8000)]) },
        );
        if (signal.aborted) return;
        githubAvailable = session.github_available;
        const account = session.site_account;
        const reader = !account && Boolean(session.login && session.emails.length);
        const guest = !account && !reader;
        identity = account ? 'site' : reader ? 'reader' : 'guest';
        guestWrap.hidden = !guest;
        readerWrap.hidden = !reader;
        siteWrap.hidden = !account;
        websiteWrap.hidden = Boolean(account);
        nameInput.disabled = !guest;
        emailInput.disabled = !guest;
        websiteInput.disabled = Boolean(account);
        verifiedSelect.disabled = !reader;
        githubBtn.hidden = !guest || !githubAvailable;
        if (account) {
          form.querySelector('[data-gb-site-name]')!.textContent = account.display_name;
          form.querySelector('[data-gb-site-role]')!.textContent = account.role === 'admin' ? '站长' : '作者';
          submitLabel.textContent = '直接发布';
        } else if (reader) {
          form.querySelector('[data-gb-reader-name]')!.textContent = session.login ?? '';
          verifiedSelect.replaceChildren(...session.emails.map(item => {
            const opt = document.createElement('option');
            opt.value = item.email;
            opt.textContent = item.primary ? `${item.email}（主邮箱）` : item.email;
            return opt;
          }));
          submitLabel.textContent = '发送留言';
        } else {
          submitLabel.textContent = '发送留言';
          void loadCaptcha().then(api => {
            if (!signal.aborted && identity === 'guest' && !this.check) {
              this.check = new GuestVerification(api, verifyPanel);
            }
          }).catch(() => {});
        }
        fieldset.disabled = false;
      } catch {
        if (!signal.aborted) {
          identity = 'guest';
          guestWrap.hidden = false;
          readerWrap.hidden = true;
          siteWrap.hidden = true;
          websiteWrap.hidden = false;
          nameInput.disabled = false;
          emailInput.disabled = false;
          websiteInput.disabled = false;
          verifiedSelect.disabled = true;
          fieldset.disabled = false;
          showError('暂时无法读取登录状态，可尝试以访客身份留言。');
        }
      }
    };

    const ensureIdentity = () => {
      if (identity) return Promise.resolve();
      loadingIdentity ??= loadIdentity().finally(() => { loadingIdentity = undefined; });
      return loadingIdentity;
    };

    if (details) {
      details.addEventListener('toggle', () => {
        if (details.open) void ensureIdentity();
        else resetVerification();
      }, { signal });
      details.querySelector('summary')?.addEventListener('click', () => {
        if (!details.open) void ensureIdentity();
      }, { signal });
    }

    try {
      const saved = sessionStorage.getItem(DRAFT_KEY);
      if (saved) {
        sessionStorage.removeItem(DRAFT_KEY);
        // 只恢复正文草稿；个人网站等标识性字段不再从会话存储恢复。
        const draft = JSON.parse(saved) as unknown;
        const savedBody = typeof draft === 'object' && draft !== null ? (draft as { body?: unknown }).body : undefined;
        if (typeof savedBody === 'string' && savedBody) bodyInput.value = savedBody;
        updateCount();
        if (details) details.open = true;
        void ensureIdentity();
      }
    } catch {}

    githubBtn.addEventListener('click', () => {
      try {
        // 保存正文草稿，供 GitHub 授权返回后恢复。个人网站可能携带账号口令
        // 或以明文暴露访客标识，按“敏感字段不持久化”要求不写入 sessionStorage。
        // 正文仍落 sessionStorage 是复核后接受的风险，见 docs/known-issues.md KI-0004。
        sessionStorage.setItem(DRAFT_KEY, JSON.stringify({
          body: bodyInput.value,
        }));
      } catch {}
      location.assign(`/api/v1/comment-auth/github?return_to=${encodeURIComponent(location.pathname + location.search)}`);
    }, { signal });

    logoutBtn.addEventListener('click', async () => {
      try {
        await clientWrite('/comment-auth/logout', 'POST', {}, signal);
        identity = undefined;
        await ensureIdentity();
      } catch (error) {
        if (!signal.aborted) notify(String(error), 'error');
      }
    }, { signal });

    bodyInput.addEventListener('input', () => {
      updateCount();
      if (!errorBox.hidden) showError('');
    }, { signal });
    form.addEventListener('input', () => {
      if (!errorBox.hidden) showError('');
    }, { signal });

    const validate = () => {
      showError('');
      if (identity === 'guest') {
        if (!nameInput.value.trim()) { showError('请填写昵称。'); nameInput.focus(); return false; }
        if (!emailInput.value.trim() || !emailInput.validity.valid) { showError('请填写有效邮箱。'); emailInput.focus(); return false; }
      }
      if (identity === 'reader' && !verifiedSelect.value) {
        showError('请选择已验证邮箱。'); verifiedSelect.focus(); return false;
      }
      if (!websiteInput.disabled && websiteInput.value.trim() && !commentWebsite(websiteInput.value)) {
        showError('请填写不含账号密码的完整 http:// 或 https:// 网址。'); websiteInput.focus(); return false;
      }
      const trimmed = bodyInput.value.trim();
      if (!trimmed) { showError('请填写留言内容。'); bodyInput.focus(); return false; }
      if (Array.from(trimmed).length > MAX_CHARS) {
        showError(`留言最多可填写 ${MAX_CHARS} 字。`); bodyInput.focus(); return false;
      }
      return true;
    };

    form.addEventListener('submit', async event => {
      event.preventDefault();
      if (submitting) return;
      await ensureIdentity();
      if (!validate()) return;
      submitting = true;
      fieldset.disabled = true;
      statusBox.textContent = identity === 'guest' ? '正在自动验证…' : '正在发送…';
      try {
        let captcha_token: string | null = null;
        if (identity === 'guest') {
          if (!this.check) this.check = new GuestVerification(await loadCaptcha(), verifyPanel);
          const ticket = await this.check.ticket(githubAvailable);
          if (!ticket) {
            statusBox.textContent = '';
            return;
          }
          captcha_token = ticket;
        }
        statusBox.textContent = '正在发送…';
        let statusCode = 0;
        await clientWrite('/messages', 'POST', {
          guest_name: identity === 'guest' ? nameInput.value.trim() : '',
          guest_email: identity === 'guest' ? emailInput.value.trim() : null,
          verified_email: identity === 'reader' ? verifiedSelect.value : null,
          personal_website_url: websiteInput.disabled ? null : (websiteInput.value.trim() || null),
          body: bodyInput.value.trim(),
          captcha_token,
          as_site_account: identity === 'site',
          website: honeypot.value,
        }, signal, response => { statusCode = response.status; });
        if (signal.aborted) return;
        bodyInput.value = '';
        updateCount();
        resetVerification();
        const published = statusCode === 201;
        const message = published ? '留言已发布。' : '留言已提交，审核通过后显示。';
        statusBox.textContent = message;
        notify(message, 'success');
        if (published) {
          this.dispatchEvent(new CustomEvent('sloray:widget-refresh', { bubbles: true, detail: { silent: true } }));
        }
      } catch (error) {
        if (signal.aborted) return;
        this.check?.discardSubmittedTicket();
        statusBox.textContent = '';
        if (error instanceof ApiRequestError && error.status === 401) {
          identity = undefined;
          await ensureIdentity();
          showError('登录已过期，草稿已保留。请重新确认身份后发送。');
        } else if (error instanceof GuestCheckTimeout) {
          showError(error.message);
        } else {
          showError(error instanceof Error ? error.message : '发送失败，请稍后重试。');
        }
      } finally {
        if (!signal.aborted) {
          submitting = false;
          fieldset.disabled = false;
        }
      }
    }, { signal });

    updateCount();
  }

  disconnectedCallback() {
    this.check?.destroy();
    this.check = undefined;
    this.controller?.abort();
  }
}

if (!customElements.get('guestbook-composer')) {
  customElements.define('guestbook-composer', GuestbookComposer);
}

/** Progressive pagination for guestbook widgets inside any refreshed card. */
document.addEventListener('click', async event => {
  const button = (event.target as Element | null)?.closest<HTMLButtonElement>('[data-guestbook-more]');
  if (!button || button.disabled) return;
  const cursor = button.dataset.cursor;
  const list = button.closest('.guestbook')?.querySelector<HTMLOListElement>('[data-guestbook-list]');
  if (!cursor || !list) return;
  button.disabled = true;
  const label = button.textContent;
  button.textContent = '正在加载…';
  try {
    const page = await clientGet<components['schemas']['GuestbookPage']>(
      `/messages?limit=6&cursor=${encodeURIComponent(cursor)}`,
    );
    if (!list.isConnected) return;
    list.append(...page.items.map(renderMessageItem));
    if (page.next_cursor) {
      button.dataset.cursor = page.next_cursor;
      button.textContent = label;
      button.disabled = false;
    } else {
      button.remove();
    }
  } catch (error) {
    if (button.isConnected) {
      button.textContent = label;
      button.disabled = false;
      notify(error instanceof Error ? error.message : '加载更多留言失败。', 'error');
    }
  }
});
