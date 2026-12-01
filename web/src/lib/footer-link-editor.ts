import type { components } from './schema';
import { footerUrl } from './theme.mjs';

type Link = components['schemas']['FooterLink'];

export function footerLinkEditor(form: HTMLFormElement) {
  const host = form.querySelector<HTMLElement>('[data-footer-links]')!;
  const template = form.querySelector<HTMLTemplateElement>('[data-footer-link-template]')!;
  const add = form.querySelector<HTMLButtonElement>('[data-footer-add]')!;
  const rows = () => Array.from(host.querySelectorAll('fieldset'));
  const label = (row: HTMLFieldSetElement) => row.querySelector<HTMLInputElement>('[data-footer-label]')!;
  const url = (row: HTMLFieldSetElement) => row.querySelector<HTMLInputElement>('[data-footer-url]')!;
  const changed = () => form.dispatchEvent(new Event('input', { bubbles: true }));

  function append(link: Link) {
    const row = template.content.firstElementChild!.cloneNode(true) as HTMLFieldSetElement;
    label(row).value = link.label;
    url(row).value = link.url;
    host.append(row);
    return row;
  }
  function refresh() {
    const items = rows();
    items.forEach((row, index) => {
      row.querySelector('legend')!.textContent = `链接 ${index + 1}`;
      row.querySelector<HTMLButtonElement>('[data-footer-move="up"]')!.disabled = index === 0;
      row.querySelector<HTMLButtonElement>('[data-footer-move="down"]')!.disabled = index === items.length - 1;
    });
    add.disabled = items.length >= 16;
  }
  add.addEventListener('click', () => {
    const row = append({ label: '', url: '' });
    refresh();
    label(row).focus();
    changed();
  });
  host.addEventListener('input', event => {
    const input = event.target;
    if (!(input instanceof HTMLInputElement)) return;
    const value = input.value.trim();
    let error = '';
    if (input.value && !value) error = '请填写此字段。';
    if (input.hasAttribute('data-footer-url') && value && !footerUrl(value)) {
      error = '请输入 / 开头的本站路径，或完整的 HTTP(S) 地址。';
    }
    input.setCustomValidity(error);
  });
  host.addEventListener('click', event => {
    const button = (event.target as Element).closest('button');
    const row = button?.closest('fieldset');
    if (!row || !button) return;
    const previous = row.previousElementSibling as HTMLFieldSetElement | null;
    const next = row.nextElementSibling as HTMLFieldSetElement | null;
    if (button.hasAttribute('data-footer-remove')) {
      row.remove();
      refresh();
      const neighbour = next ?? previous;
      (neighbour ? label(neighbour) : add).focus();
    } else {
      if (button.dataset.footerMove === 'up' && previous) host.insertBefore(row, previous);
      if (button.dataset.footerMove === 'down' && next) host.insertBefore(next, row);
      refresh();
      (button.disabled ? label(row) : button).focus();
    }
    changed();
  });
  return {
    load(links: Link[]) {
      host.replaceChildren();
      links.forEach(append);
      refresh();
    },
    read: () => rows().map(row => ({ label: label(row).value.trim(), url: url(row).value.trim() })),
    refresh,
  };
}
