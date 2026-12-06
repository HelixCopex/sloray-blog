import type { components } from './schema';
import { footerUrl } from './theme.mjs';

type Link = components['schemas']['SocialLink'];

/** Must match `SOCIAL_PLATFORMS` in `crates/content/src/theme_dto.rs`. */
export const SOCIAL_PLATFORMS = [
  ['github', 'GitHub'],
  ['x', 'X'],
  ['mastodon', 'Mastodon'],
  ['bluesky', 'Bluesky'],
  ['bilibili', '哔哩哔哩'],
  ['zhihu', '知乎'],
  ['juejin', '掘金'],
  ['douban', '豆瓣'],
  ['youtube', 'YouTube'],
  ['telegram', 'Telegram'],
  ['instagram', 'Instagram'],
  ['facebook', 'Facebook'],
  ['tiktok', 'TikTok'],
  ['rss', 'RSS'],
] as const;

export function socialLabel(platform: string) {
  return SOCIAL_PLATFORMS.find(([id]) => id === platform)?.[1];
}

export function socialLinkEditor(form: HTMLFormElement) {
  const host = form.querySelector<HTMLElement>('[data-social-links]')!;
  const template = form.querySelector<HTMLTemplateElement>('[data-social-link-template]')!;
  const add = form.querySelector<HTMLButtonElement>('[data-social-add]')!;
  const rows = () => Array.from(host.querySelectorAll('fieldset'));
  const platform = (row: HTMLFieldSetElement) => row.querySelector<HTMLSelectElement>('[data-social-platform]')!;
  const url = (row: HTMLFieldSetElement) => row.querySelector<HTMLInputElement>('[data-social-url]')!;
  const changed = () => form.dispatchEvent(new Event('input', { bubbles: true }));

  function fillOptions(select: HTMLSelectElement, current?: string) {
    select.replaceChildren(...SOCIAL_PLATFORMS.map(([id, label]) => new Option(label, id)));
    if (current) select.value = current;
  }
  function refresh() {
    const items = rows();
    const used = new Set(items.map(row => platform(row).value));
    items.forEach((row, index) => {
      const select = platform(row);
      const current = select.value;
      // Disable platforms already used by another row, but never the row's own value.
      for (const option of select.options) {
        option.disabled = option.value !== current && used.has(option.value);
      }
      row.querySelector('legend')!.textContent = `图标 ${index + 1}`;
    });
    add.disabled = items.length >= SOCIAL_PLATFORMS.length;
  }
  function append(link: Link) {
    const row = template.content.firstElementChild!.cloneNode(true) as HTMLFieldSetElement;
    fillOptions(platform(row), link.platform);
    url(row).value = link.url;
    host.append(row);
    return row;
  }
  add.addEventListener('click', () => {
    const used = new Set(rows().map(row => platform(row).value));
    const free = SOCIAL_PLATFORMS.find(([id]) => !used.has(id));
    if (!free) return;
    const row = append({ platform: free[0], url: '' });
    refresh();
    url(row).focus();
    changed();
  });
  host.addEventListener('input', event => {
    const input = event.target;
    if (!(input instanceof HTMLInputElement) || !input.hasAttribute('data-social-url')) return;
    const value = input.value.trim();
    let error = '';
    if (input.value && !value) error = '请填写此字段。';
    else if (value && !footerUrl(value)) error = '请输入 / 开头的本站路径，或完整的 HTTP(S) 地址。';
    input.setCustomValidity(error);
  });
  host.addEventListener('change', event => {
    if (!(event.target instanceof HTMLSelectElement)) return;
    refresh();
    changed();
  });
  host.addEventListener('click', event => {
    const button = (event.target as Element).closest('button');
    const row = button?.closest('fieldset');
    if (!row || !button?.hasAttribute('data-social-remove')) return;
    const next = row.nextElementSibling as HTMLFieldSetElement | null;
    const previous = row.previousElementSibling as HTMLFieldSetElement | null;
    row.remove();
    refresh();
    ((next ?? previous)?.querySelector('select') ?? add).focus();
    changed();
  });
  return {
    load(links: Link[]) {
      host.replaceChildren();
      links.forEach(append);
      refresh();
    },
    read: () => rows().map(row => ({ platform: platform(row).value, url: url(row).value.trim() })),
    refresh,
  };
}
