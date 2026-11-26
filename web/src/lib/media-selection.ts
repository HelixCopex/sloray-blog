import { galleryMarkdown, photoFields, photoMarkdown, type PhotoAttributes } from './photo-markdown';
import type { components } from './schema';

type Media = components['schemas']['LibraryItem'];

export function bindMediaSelection(root: HTMLElement, onChange: () => void, returnToPhoto: (id: string) => void) {
  const panel = root.querySelector<HTMLElement>('[data-media-selection]')!;
  const list = panel.querySelector<HTMLOListElement>('[data-selected-photos]')!;
  const template = panel.querySelector<HTMLTemplateElement>('[data-selection-row]')!;
  const gallery = panel.querySelector<HTMLElement>('[data-gallery-fields]')!;
  const heading = panel.querySelector<HTMLInputElement>('[data-gallery-title]')!;
  const place = panel.querySelector<HTMLInputElement>('[data-gallery-place]')!;
  const bar = root.querySelector<HTMLElement>('[data-selection-bar]')!;
  const review = bar.querySelector<HTMLButtonElement>('[data-review-selection]')!;
  const insert = bar.querySelector<HTMLButtonElement>('[data-insert-photos]')!;
  const status = panel.querySelector<HTMLElement>('[data-selection-status]')!;
  const order: string[] = [];
  const rows = new Map<string, HTMLLIElement>();
  let dragging: string | undefined;

  function update() {
    const focused = document.activeElement;
    bar.hidden = panel.hidden = order.length === 0;
    gallery.hidden = order.length < 2;
    insert.textContent = order.length > 1 ? '插入相册' : '插入图片';
    review.textContent = `编排已选的 ${order.length} 张`;
    let cursor = list.firstElementChild;
    order.forEach((id, index) => {
      const row = rows.get(id)!;
      row.querySelector<HTMLElement>('[data-single-photo-caption]')!.hidden = order.length > 1;
      for (const button of row.querySelectorAll<HTMLButtonElement>('[data-move-photo]')) {
        const next = index + Number(button.dataset.movePhoto);
        button.setAttribute('aria-disabled', String(next < 0 || next >= order.length));
      }
      if (cursor !== row) list.insertBefore(row, cursor);
      cursor = row.nextElementSibling;
    });
    if (focused instanceof HTMLElement && list.contains(focused) && document.activeElement !== focused) focused.focus({ preventScroll: true });
    onChange();
  }

  function move(id: string, target: number) {
    const index = order.indexOf(id);
    if (index < 0 || target < 0 || target >= order.length || index === target) return;
    order.splice(index, 1);
    order.splice(target, 0, id);
    update();
    status.textContent = `已移至第 ${target + 1} 张`;
  }

  function remove(id: string) {
    const row = rows.get(id);
    if (!row) return;
    const focused = row.contains(document.activeElement);
    const index = order.indexOf(id);
    order.splice(index, 1);
    rows.delete(id);
    row.remove();
    update();
    if (focused) {
      const next = rows.get(order[Math.min(index, order.length - 1)]);
      if (next) next.querySelector<HTMLButtonElement>('[data-remove-photo]')!.focus({ preventScroll: true });
      else returnToPhoto(id);
    }
  }

  function toggle(media: Media) {
    if (rows.has(media.id)) { remove(media.id); return; }
    const row = template.content.firstElementChild!.cloneNode(true) as HTMLLIElement;
    const image = row.querySelector<HTMLImageElement>('img')!;
    image.src = media.variants[0].url;
    row.querySelector<HTMLButtonElement>('[data-remove-photo]')!.onclick = () => remove(media.id);
    for (const button of row.querySelectorAll<HTMLButtonElement>('[data-move-photo]')) {
      button.onclick = () => move(media.id, order.indexOf(media.id) + Number(button.dataset.movePhoto));
    }
    const publish = row.querySelector<HTMLInputElement>('[data-publish-photo]')!;
    publish.onchange = () => { row.querySelector<HTMLFieldSetElement>('[data-photo-fields]')!.disabled = !publish.checked; };
    for (const [name] of photoFields) row.querySelector<HTMLInputElement>(`[data-photo-field="${name}"]`)!.value = media.photo_info?.[name] ?? '';
    const handle = row.querySelector<HTMLElement>('[data-drag-photo]')!;
    handle.ondragstart = event => {
      dragging = media.id;
      event.dataTransfer?.setData('text/plain', 'photo');
      if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move';
    };
    handle.ondragend = () => { dragging = undefined; };
    row.ondragover = event => {
      if (dragging) { event.preventDefault(); if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'; }
    };
    row.ondrop = event => {
      if (!dragging) return;
      event.preventDefault();
      move(dragging, order.indexOf(media.id));
      dragging = undefined;
    };
    row.onkeydown = event => {
      if (!event.altKey || !['ArrowUp', 'ArrowDown'].includes(event.key)) return;
      event.preventDefault();
      move(media.id, order.indexOf(media.id) + (event.key === 'ArrowUp' ? -1 : 1));
    };
    rows.set(media.id, row);
    order.push(media.id);
    update();
  }

  function value(id: string, selector: string) { return rows.get(id)?.querySelector<HTMLInputElement>(selector)?.value ?? ''; }
  function markdown() {
    const photos = order.map(id => {
      const photo: PhotoAttributes = { place: value(id, '[data-photo-place]') };
      if (rows.get(id)?.querySelector<HTMLInputElement>('[data-publish-photo]')?.checked) {
        for (const [name] of photoFields) photo[name] = value(id, `[data-photo-field="${name}"]`);
      }
      const caption = order.length === 1 ? value(id, '[data-photo-caption]') : '';
      return photoMarkdown(id, value(id, '[data-photo-alt]'), caption, photo);
    });
    return photos.length > 1 ? galleryMarkdown(photos, heading.value, place.value) : (photos[0] ?? '');
  }
  function clear() {
    order.length = 0; rows.clear(); list.replaceChildren(); heading.value = ''; place.value = '';
    update();
  }
  review.onclick = () => {
    panel.scrollIntoView({ block: 'start' });
    panel.querySelector<HTMLElement>('[data-selection-title]')!.focus({ preventScroll: true });
  };
  return { toggle, remove, markdown, clear, alt: (id: string) => value(id, '[data-photo-alt]'), order, insert };
}
