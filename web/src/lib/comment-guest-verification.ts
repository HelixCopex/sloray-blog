import { guestTicket, type SilentCheck, type Widget } from './comment-captcha';

const serverUrl = '/api/v1/comment-captcha';
const siteKey = 'sloray-comments';

/** One guest session belongs to one open comment form. */
export class GuestVerification {
  private silent?: SilentCheck;
  private checkbox?: string;
  private readonly host: HTMLElement;
  private readonly reload: HTMLButtonElement;
  private readonly edit: HTMLButtonElement;

  constructor(private readonly api: Widget, private readonly panel: HTMLElement) {
    this.host = panel.querySelector<HTMLElement>('[data-checkbox-host]')!;
    this.reload = panel.querySelector<HTMLButtonElement>('[data-checkbox-reload]')!;
    this.edit = panel.querySelector<HTMLButtonElement>('[data-checkbox-edit]')!;
    this.silent = api.invisible({ siteKey, serverUrl, autoScore: false });
    this.reload.addEventListener('click', this.reloadCheckbox);
    this.edit.addEventListener('click', this.returnToDraft);
  }

  private returnToDraft = () => {
    this.panel.hidden = true;
    this.panel.closest('form')?.querySelector('textarea')?.focus();
  };

  private renderCheckbox() {
    const root = this.host.shadowRoot ?? this.host.attachShadow({ mode: 'open' });
    const mount = document.createElement('div');
    const style = document.createElement('style');
    style.textContent = `
      .fcaptcha-widget { min-width: min(280px, 100%); max-width: 100%; border-radius: var(--shape-small); font-family: inherit; }
      .fcaptcha-checkbox { border-radius: var(--shape-extra-small); }
    `;
    root.replaceChildren(mount, style);
    const appearance = document.documentElement.dataset.appearance;
    const dark = appearance === 'dark' || (!appearance && matchMedia('(prefers-color-scheme: dark)').matches);
    // The pinned checkbox uses the SDK-wide URL for both challenge and verify.
    this.api.configure({ serverUrl });
    this.checkbox = this.api.render(mount, { siteKey, lang: 'zh-CN', theme: dark ? 'dark' : 'light', responseField: false });
    const help = this.panel.querySelector('[data-verification-help], #comment-verification-help')!;
    // The visible help belongs to the outer tree. ID references resolve only within one tree.
    mount.querySelector('[role="checkbox"]')?.setAttribute('aria-description', help.textContent ?? '');
    this.panel.hidden = false;
  }

  private reloadCheckbox = () => {
    if (this.checkbox === undefined) return;
    this.api.destroy(this.checkbox);
    this.renderCheckbox();
    this.focusCheckbox();
  };

  private focusCheckbox() {
    requestAnimationFrame(() => {
      if (!this.panel.hidden && this.checkbox !== undefined) {
        this.host.shadowRoot?.querySelector<HTMLElement>('[role="checkbox"]')?.focus();
      }
    });
  }

  async ticket(githubAvailable: boolean): Promise<string | undefined> {
    if (this.checkbox !== undefined) {
      const token = this.api.getResponse(this.checkbox);
      if (token) return token;
      this.panel.hidden = false;
    } else {
      const silent = this.silent;
      if (!silent) throw new Error('评论验证已关闭。');
      const token = await guestTicket(silent, githubAvailable);
      if (this.silent !== silent) throw new Error('评论验证已关闭。');
      if (token) return token;
      this.renderCheckbox();
      silent.destroy();
      this.silent = undefined;
    }
    this.focusCheckbox();
    return undefined;
  }

  /** A failed write may have consumed the single-use ticket. */
  discardSubmittedTicket() {
    if (this.checkbox !== undefined) this.reloadCheckbox();
  }

  destroy() {
    this.reload.removeEventListener('click', this.reloadCheckbox);
    this.edit.removeEventListener('click', this.returnToDraft);
    this.silent?.destroy();
    this.silent = undefined;
    if (this.checkbox !== undefined) this.api.destroy(this.checkbox);
    this.host.shadowRoot?.replaceChildren();
    this.checkbox = undefined;
    this.panel.hidden = true;
  }
}
