import { blockKinds, type BlockKind, type PageBlock, type PageDesign } from './page-blocks';
import { writeEditorMarkdown } from './editor-thumbnails';
import { clientGet, type Page } from './api';
import { notify } from './toast';

type Field = HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement;
type Friend = Extract<PageBlock, { kind: 'links' }>['items'][number];

function field(node: ParentNode, name: string) {
  return node.querySelector<Field>(`[data-field="${name}"]`)!;
}

function rows(node: HTMLElement) {
  return [...node.querySelectorAll<HTMLElement>(':scope > [data-row]')];
}

function readBlock(node: HTMLElement): PageBlock {
  const kind = node.dataset.kind as BlockKind;
  const value = (name: string) => field(node, name).value;
  switch (kind) {
    case 'body':
    case 'applications': return { kind };
    case 'markdown': return { kind, text: value('text') };
    case 'action': return { kind, label: value('label').trim(), url: value('url').trim() };
    case 'embed': return { kind, title: value('title').trim(), html: value('html'), css: value('css'), ts: value('ts'), height: Number(value('height')) };
    case 'links': {
      const items = rows(node.querySelector<HTMLElement>('[data-collection="friends"]')!).map(friend => ({
        name: field(friend, 'name').value.trim(), url: field(friend, 'url').value.trim(),
        description: field(friend, 'description').value.trim(), avatar_url: field(friend, 'avatar_url').value.trim() || null,
      }));
      return { kind, title: value('title').trim(), items };
    }
  }
}

function fillFields(node: HTMLElement, values: PageBlock | Friend) {
  for (const control of node.querySelectorAll<Field>('[data-field]')) {
    const value: unknown = Reflect.get(values, control.dataset.field!);
    control.value = value == null ? '' : String(value);
  }
}

function clone(root: HTMLElement, selector: string) {
  const template = root.querySelector<HTMLTemplateElement>(selector)!;
  return template.content.firstElementChild!.cloneNode(true) as HTMLElement;
}

export function bindPageComposer(form: HTMLFormElement) {
  const root = form.querySelector<HTMLElement>('[data-page-composer]')!;
  const blocks = root.querySelector<HTMLElement>('[data-collection="blocks"]')!;
  const live = root.querySelector<HTMLElement>('[data-compose-status]')!;
  const bodyRow = blocks.querySelector<HTMLElement>('[data-kind="body"]')!;
  const width = form.querySelector<HTMLSelectElement>('[name="page_width"]')!;
  const header = form.querySelector<HTMLSelectElement>('[name="page_header"]')!;
  const design = (): PageDesign => ({
    width: width.value as PageDesign['width'], header: header.value as PageDesign['header'],
    blocks: rows(blocks).map(readBlock),
  });
  form.addEventListener('formdata', event => { event.formData.set('design', JSON.stringify(design())); });

  function createBlock(kind: BlockKind) {
    return clone(root, `[data-block-template="${kind}"]`);
  }

  function refresh() {
    for (const collection of root.querySelectorAll<HTMLElement>('[data-collection]')) {
      const children = rows(collection);
      children.forEach((row, index) => {
        row.querySelector<HTMLButtonElement>('[data-row-action="up"]')!.disabled = index === 0;
        row.querySelector<HTMLButtonElement>('[data-row-action="down"]')!.disabled = index === children.length - 1;
      });
      const addFriend = collection.parentElement?.querySelector<HTMLButtonElement>(':scope > [data-add-friend]');
      if (addFriend) addFriend.disabled = children.length >= 100;
    }
    for (const button of root.querySelectorAll<HTMLButtonElement>('[data-add-block]')) {
      button.disabled = blocks.childElementCount >= 32 || button.dataset.addBlock === 'applications'
        && Boolean(blocks.querySelector('[data-kind="applications"]'));
    }
  }

  root.addEventListener('click', event => {
    if (!(event.target instanceof Element)) return;
    const button = event.target.closest<HTMLButtonElement>('button');
    if (!button || button.disabled) return;
    let focus: HTMLElement | undefined;
    if (button.dataset.addBlock) {
      const kind = button.dataset.addBlock as BlockKind;
      const block = createBlock(kind);
      blocks.append(block);
      focus = block.querySelector<HTMLElement>('[data-field]') ?? block.querySelector<HTMLElement>('[data-row-action="up"]')!;
      live.textContent = `已添加${blockKinds[kind].title}。`;
    } else if (button.hasAttribute('data-add-friend')) {
      const friend = clone(root, '[data-friend-template]');
      button.parentElement!.querySelector('[data-collection="friends"]')!.append(friend);
      focus = field(friend, 'name');
      live.textContent = '已添加站点。';
    } else if (button.dataset.rowAction) {
      const row = button.closest<HTMLElement>('[data-row]')!;
      const parent = row.parentElement!;
      const previous = row.previousElementSibling as HTMLElement | null;
      const next = row.nextElementSibling as HTMLElement | null;
      const label = row.dataset.row === 'friend' ? (field(row, 'name').value || '站点') : blockKinds[row.dataset.kind as BlockKind].title;
      if (button.dataset.rowAction === 'remove') {
        if (!confirm(`移除「${label}」？`)) return;
        const neighbor = next ?? previous;
        row.remove();
        focus = neighbor?.querySelector<HTMLElement>('[data-field], [data-row-action]:not(:disabled)') ??
          parent.parentElement?.querySelector<HTMLElement>('[data-add-friend]') ?? undefined;
        live.textContent = `已移除${label}。`;
      } else {
        if (button.dataset.rowAction === 'up' && previous) parent.insertBefore(row, previous);
        if (button.dataset.rowAction === 'down' && next) parent.insertBefore(next, row);
        focus = button;
        live.textContent = `${label}已移至第 ${rows(parent).indexOf(row) + 1} 位。`;
      }
    } else return;
    refresh();
    if (focus instanceof HTMLButtonElement && focus.disabled) {
      focus = focus.closest('[data-row]')?.querySelector<HTMLElement>('[data-row-action]:not(:disabled)') ?? undefined;
    }
    focus?.focus();
  });

  function restore(page: Page) {
    for (const name of ['title', 'slug', 'summary', 'status', 'nav_order', 'editor_note'] as const) {
      const control = form.elements.namedItem(name) as Field;
      control.value = String(page[name] ?? '');
      control.dispatchEvent(new Event('input', { bubbles: true }));
    }
    (form.elements.namedItem('show_in_nav') as HTMLInputElement).checked = page.show_in_nav;
    (form.elements.namedItem('dock_icon') as RadioNodeList).value = page.dock_icon;
    form.querySelector('#status')!.dispatchEvent(new Event('change', { bubbles: true }));
    writeEditorMarkdown(form.querySelector<HTMLTextAreaElement>('#body')!, page.body_md);
    width.value = page.design.width; header.value = page.design.header;
    const reordered = page.design.blocks.map(block => {
      if (block.kind === 'body') return bodyRow;
      const node = createBlock(block.kind);
      fillFields(node, block);
      if (block.kind === 'links') {
        const friends = node.querySelector('[data-collection="friends"]')!;
        for (const item of block.items) {
          const friend = clone(root, '[data-friend-template]');
          fillFields(friend, item);
          friends.append(friend);
        }
      }
      return node;
    });
    blocks.replaceChildren(...reordered);
    refresh();
  }
  refresh();
  root.querySelector('[data-preview-page]')!.addEventListener('click', () => previewPage(form));
  bindPageHistory(form, restore);
}

function bindPageHistory(form: HTMLFormElement, restore: (page: Page) => void) {
  const history = form.querySelector<HTMLDetailsElement>('[data-page-history]');
  if (!history) return;
  const list = history.querySelector<HTMLOListElement>('ol')!;
  const state = history.querySelector<HTMLElement>('[role="status"]')!;
  let generation = 0;
  async function load() {
    const current = ++generation;
    list.replaceChildren();
    state.textContent = '正在读取修订…';
    try {
      const { items } = await clientGet<{ items: Page[] }>(`/admin/pages/${form.dataset.id}/revisions`);
      if (current !== generation || !history?.isConnected) return;
      state.textContent = items.length ? '载入后可预览，保存后生效。' : '暂无历史版本。';
      for (const page of items) {
        const row = document.createElement('li');
        const label = document.createElement('span');
        const time = new Date(page.updated_at).toLocaleString('zh-CN', { timeZone: 'Asia/Shanghai' });
        label.textContent = `版本 ${page.version} · ${time} · ${page.title}`;
        const button = document.createElement('button');
        button.type = 'button'; button.className = 'tonal'; button.textContent = '载入版本';
        button.setAttribute('aria-label', `载入版本 ${page.version}`);
        button.addEventListener('click', () => {
          if (form.dataset.busy) return;
          if (!confirm(`将版本 ${page.version} 载入编辑器？当前未保存的修改会被覆盖。`)) return;
          restore(page);
          notify(`已载入版本 ${page.version}，保存后生效。`, 'success');
        });
        row.append(label, button); list.append(row);
      }
    } catch {
      if (current === generation) state.textContent = '读取修订失败，重新展开可重试。';
    }
  }
  history.addEventListener('toggle', () => { if (history.open) void load(); });
  form.addEventListener('editor:saved', () => { if (history.open) void load(); });
}

function previewPage(form: HTMLFormElement) {
  const data = new FormData(form);
  const preview = document.createElement('form');
  preview.method = 'POST'; preview.action = '/admin/pages/preview'; preview.target = '_blank';
  preview.rel = 'noopener'; preview.enctype = 'multipart/form-data';
  for (const key of ['title', 'summary', 'slug', 'body_md', 'dock_icon', 'design', 'csrf_token']) {
    const input = document.createElement('input');
    input.type = 'hidden'; input.name = key;
    input.value = key === 'csrf_token' ? form.dataset.previewCsrf! : String(data.get(key) ?? '');
    preview.append(input);
  }
  document.body.append(preview); preview.submit(); preview.remove();
}
