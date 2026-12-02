import { mediaMarkdown } from './media-markdown.mjs';
import { clientGet, clientWrite } from './api';
import type { components } from './schema';
import { notify } from './toast';
import { bindDialogMotion } from './dialog-motion';
import { bindMediaSelection } from './media-selection';
import { bindMediaUploads } from './media-upload-queue';
import { insertBodyText } from './editor-format';

type Media = components['schemas']['LibraryItem'];
type LibraryPage = components['schemas']['LibraryPage'];
type BucketCleanup = components['schemas']['BucketCleanup'];
interface Card { li: HTMLLIElement; visual: HTMLElement; thumbnail?: HTMLImageElement; actions: HTMLDivElement; detail: HTMLElement }

function action(text: string, kind: string) {
  const button = document.createElement('button');
  button.type = 'button'; button.textContent = text; button.dataset.action = kind;
  return button;
}

export function bindMediaPicker() {
  const root = document.querySelector<HTMLElement>('[data-media-picker]');
  if (!root || root.dataset.bound) return;
  root.dataset.bound = 'true';
  const controller = new AbortController(), { signal } = controller;
  document.addEventListener('astro:before-swap', () => controller.abort(), { once: true, signal });
  const dialog = root.closest('dialog');
  const popup = dialog && bindDialogMotion(dialog, root);
  const body = dialog && document.querySelector<HTMLTextAreaElement>('#body');
  const list = root.querySelector<HTMLUListElement>('[data-media-list]')!;
  const refresh = root.querySelector<HTMLButtonElement>('[data-refresh-media]')!;
  const more = root.querySelector<HTMLButtonElement>('[data-more-media]')!;
  const copyField = root.querySelector<HTMLTextAreaElement>('[data-markdown-copy]')!;
  const cleanBucket = root.querySelector<HTMLButtonElement>('[data-clean-media-bucket]');
  const manage = root.dataset.manage === 'true';
  const allowCover = root.dataset.allowCover === 'true';
  const cards = new Map<string, Card>(), deleted = new Set<string>();
  let arrivedDuringLoad: Media[] = [];
  let media = new Map<string, Media>();
  let cursor: string | undefined | null;
  let loaded = false;
  let loading = false;
  let range: [number, number] = [0, 0];
  let insert: { markdown: string; range: [number, number] } | undefined;

  function markSelected() {
    for (const [id, card] of cards) {
      if (card.visual.dataset.action !== 'select') continue;
      const index = selection?.order.indexOf(id) ?? -1;
      card.visual.setAttribute('aria-pressed', String(index >= 0));
      if (index >= 0) card.visual.dataset.order = String(index + 1);
      else delete card.visual.dataset.order;
    }
  }
  const selection = dialog ? bindMediaSelection(root, markSelected, id => cards.get(id)?.visual.focus()) : undefined;

  function cardFor(item: Media) {
    let card = cards.get(item.id);
    if (!card) {
      const li = document.createElement('li'), visual = document.createElement('div');
      const detail = document.createElement('p'), actions = document.createElement('div');
      card = { li, visual, detail, actions };
      li.dataset.id = item.id;
      detail.className = 'hint'; actions.className = 'media-item-actions';
      li.append(visual, detail, actions);
      cards.set(item.id, card);
    }
    const preview = item.variants[0];
    if (item.ready && preview) {
      if (!card.thumbnail) {
        const button = action('', manage ? 'copy' : 'select');
        button.className = 'media-image';
        const frame = document.createElement('focus-image');
        frame.className = 'image-frame';
        const image = document.createElement('img');
        image.alt = ''; image.loading = 'lazy'; image.decoding = 'async';
        frame.append(image); button.append(frame);
        card.visual.replaceWith(button);
        card.visual = button; card.thumbnail = image;
        if (!manage) card.actions.append(action('复制 Markdown', 'copy'));
        if (allowCover) card.actions.append(action('设为封面', 'cover'));
      }
      const description = `${item.width} × ${item.height}`;
      card.visual.setAttribute('aria-label', `${manage ? '复制 Markdown' : '选择照片'}（${description}）`);
      if (card.thumbnail.getAttribute('src') !== preview.url) card.thumbnail.src = preview.url;
      if (item.width && item.height) { card.thumbnail.width = item.width; card.thumbnail.height = item.height; }
      card.detail.textContent = description;
    } else {
      card.visual.className = 'media-image media-pending';
      card.visual.textContent = '处理中';
      card.detail.textContent = '旧媒体等待后台处理';
    }
    if (manage && !card.actions.querySelector('[data-action=delete]')) card.actions.append(action('删除图片', 'delete'));
    for (const button of card.actions.querySelectorAll('button')) {
      button.className = button.dataset.action === 'delete' ? 'text danger' : 'text';
    }
    return card;
  }

  function render() {
    const focused = list.contains(document.activeElement) ? document.activeElement as HTMLElement : undefined;
    for (const [id, card] of cards) {
      if (!media.has(id)) { card.li.remove(); cards.delete(id); }
    }
    list.querySelector('.media-empty')?.remove();
    let next = list.firstElementChild;
    for (const item of media.values()) {
      const { li } = cardFor(item);
      if (li !== next) list.insertBefore(li, next);
      next = li.nextElementSibling;
    }
    if (!media.size && loaded) {
      const empty = document.createElement('li');
      empty.className = 'media-empty hint'; empty.textContent = '媒体库还没有图片。'; list.append(empty);
    }
    markSelected();
    if (focused && document.activeElement !== focused) (focused.isConnected ? focused : refresh).focus({ preventScroll: true });
  }

  const setUploadEnabled = bindMediaUploads(root, signal, item => {
    if (deleted.has(item.id)) return;
    if (loading) arrivedDuringLoad.unshift(item);
    media = new Map([[item.id, item], ...[...media].filter(([id]) => id !== item.id)]);
    render();
  });
  async function load(append = false) {
    if (loading || append && !cursor) return;
    loading = true;
    arrivedDuringLoad = [];
    const focusMore = append && document.activeElement === more;
    refresh.disabled = more.disabled = true;
    list.setAttribute('aria-busy', 'true');
    try {
      const page = await clientGet<LibraryPage>('/admin/media/library' + (append ? `?before=${cursor}` : ''), { signal });
      if (!append) media = new Map(arrivedDuringLoad.filter(item => !deleted.has(item.id)).map(item => [item.id, item]));
      for (const item of page.items) if (!deleted.has(item.id)) media.set(item.id, item);
      cursor = page.next;
      loaded = true;
      more.hidden = !cursor;
      setUploadEnabled(page.upload_enabled);
      render();
      if (focusMore && more.hidden) list.lastElementChild?.querySelector('button')?.focus({ preventScroll: true });
    } catch (error) {
      if (!signal.aborted) notify(error instanceof Error ? error.message : '加载媒体失败。', 'error');
    } finally {
      loading = false;
      refresh.disabled = more.disabled = false;
      list.removeAttribute('aria-busy');
    }
  }

  function cover(item: Media) {
    const field = document.querySelector<HTMLInputElement>('#cover-media');
    if (!field) return;
    field.value = item.id; field.dispatchEvent(new Event('input', { bubbles: true }));
    const preview = document.querySelector<HTMLImageElement>('[data-cover-preview]')!;
    if (item.width && item.height) { preview.width = item.width; preview.height = item.height; }
    preview.src = item.variants[0].url;
    preview.closest<HTMLElement>('focus-image')!.hidden = false;
    document.querySelector<HTMLElement>('[data-cover-status]')!.textContent = '已选择封面。';
    document.querySelector<HTMLButtonElement>('[data-clear-cover]')!.hidden = false;
    notify('封面已选择，保存文章后生效。', 'success');
    popup?.close();
  }

  async function copy(item: Media) {
    const alt = selection?.alt(item.id) || root!.querySelector<HTMLInputElement>('#image-alt')?.value || '图片';
    copyField.value = mediaMarkdown(alt, item.variants.at(-1)!.url, { width: item.width, height: item.height });
    root!.querySelector<HTMLElement>('[data-copy-result]')!.hidden = false;
    try { await navigator.clipboard.writeText(copyField.value); notify('已复制图片 Markdown。', 'success'); }
    catch { copyField.focus(); copyField.select(); notify('请复制下方选中的 Markdown。', 'warning'); }
  }

  list.addEventListener('click', async event => {
    const button = (event.target as HTMLElement).closest<HTMLButtonElement>('button[data-action]');
    const id = button?.closest('li')?.dataset.id;
    const item = id && media.get(id);
    if (!item || !button) return;
    if (button.dataset.action === 'select') selection?.toggle(item);
    else if (button.dataset.action === 'copy') await copy(item);
    else if (button.dataset.action === 'cover') cover(item);
    else if (button.dataset.action === 'delete' && confirm('删除这张照片并移除使用它的文章封面？')) {
      button.disabled = true;
      try {
        await clientWrite(`/admin/media/${item.id}`, 'DELETE', {}, signal);
        deleted.add(item.id); media.delete(item.id);
        selection?.remove(item.id); render(); refresh.focus({ preventScroll: true });
        notify('图片已删除。', 'success');
      } catch (error) {
        if (!signal.aborted) notify(String(error), 'error');
        button.disabled = false;
      }
    }
  }, { signal });

  refresh.addEventListener('click', () => void load(), { signal });
  more.addEventListener('click', () => void load(true), { signal });
  cleanBucket?.addEventListener('click', async () => {
    cleanBucket.disabled = true;
    try {
      const preview = await clientGet<BucketCleanup>('/admin/media/cleanup', { signal });
      if (!preview.removed) {
        notify('存储桶没有需要清理的对象。', 'success');
        return;
      }
      if (!confirm(`发现 ${preview.removed} 个超过 24 小时且未被任何图片记录或上传许可引用的对象。确认从存储桶删除？`)) return;
      const result = await clientWrite<BucketCleanup>('/admin/media/cleanup', 'POST', {}, signal);
      notify(`已清理 ${result.removed} 个存储桶对象。`, 'success');
    } catch (error) {
      if (!signal.aborted) notify(error instanceof Error ? error.message : '清理存储桶失败。', 'error');
    } finally {
      cleanBucket.disabled = false;
    }
  }, { signal });
  if (!dialog || !popup) { void load(); return; }
  function open(origin: HTMLElement) {
    if (body) range = [body.selectionStart, body.selectionEnd];
    popup!.open(origin);
    if (!loaded) void load();
  }
  dialog.querySelector('[data-close-media]')!.addEventListener('click', popup.close, { signal });
  dialog.addEventListener('cancel', event => { event.preventDefault(); popup.close(); }, { signal });
  document.querySelectorAll<HTMLButtonElement>('[data-open-media]').forEach(button => button.addEventListener('click', () => open(button), { signal }));
  dialog.addEventListener('media:open', event => open((event as CustomEvent<HTMLElement>).detail), { signal });
  selection?.insert.addEventListener('click', () => {
    const markdown = selection.markdown();
    if (markdown && body && !body.disabled && !insert) { insert = { markdown, range }; popup.close(); }
  }, { signal });
  dialog.addEventListener('close', () => {
    if (!insert || !body || signal.aborted) return;
    const { markdown, range: [start, end] } = insert;
    insert = undefined;
    const before = body.value.slice(0, start), after = body.value.slice(end);
    const prefix = !before || before.endsWith('\n\n') ? '' : before.endsWith('\n') ? '\n' : '\n\n';
    const suffix = !after || after.startsWith('\n\n') ? '' : after.startsWith('\n') ? '\n' : '\n\n';
    const added = prefix + markdown + suffix;
    const panel = body.closest<HTMLElement>('[data-edit-panel]');
    if (panel?.hidden) {
      // Let the view switch reveal the textarea before recording the edit in
      // the browser's undo history.
      const observer = new MutationObserver(() => {
        if (!signal.aborted && !panel.hidden) insertBodyText(body, start, end, added);
        if (!panel.hidden) observer.disconnect();
      });
      observer.observe(panel, { attributes: true, attributeFilter: ['hidden'] });
      signal.addEventListener('abort', () => observer.disconnect(), { once: true });
      body.closest('[data-markdown-editor]')?.querySelector<HTMLButtonElement>('[data-view=split]')?.click();
    } else {
      insertBodyText(body, start, end, added);
    }
    selection?.clear();
  }, { signal });
}
