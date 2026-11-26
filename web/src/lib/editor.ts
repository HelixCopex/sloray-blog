import { clientWrite, ApiRequestError, type Post, type Page, type WritePost, type WritePage } from './api';
import { notify } from './toast';
import { navigate } from 'astro:transitions/client';
import { guardEditorNavigation } from './editor-navigation';
import { editorMarkdown, writeEditorMarkdown } from './editor-thumbnails';

export function bindEditor() {
  const form = document.querySelector<HTMLFormElement>('#editor');
  if (!form || form.dataset.bound) return;
  form.dataset.bound = 'true';
  const kind = form.dataset.kind === 'pages' ? 'pages' : 'posts';
  const label = kind === 'pages' ? '页面' : '文章';
  const status = form.querySelector<HTMLSelectElement>('#status')!;
  const published = form.querySelector<HTMLInputElement>('#published');
  const save = form.querySelector<HTMLButtonElement>('button[type=submit]')!;
  const textarea = form.querySelector<HTMLTextAreaElement>('[name=body_md]')!;
  form.addEventListener('formdata', event => { event.formData.set('body_md', editorMarkdown(textarea).text); });
  const value = (data: FormData, name: string) => String(data.get(name) ?? '').trim();
  let baseline = JSON.stringify([...new FormData(form)]);
  const dirty = () => JSON.stringify([...new FormData(form)]) !== baseline;
  // The minute-only control must not round an unchanged server timestamp on save.
  let publishedValue = published?.value ?? '';
  let publishedAt = form.dataset.publishedAt || null;
  const syncDock = () => document.dispatchEvent(new Event('editor:sync'));
  function updateStatus() {
    if (published) {
      published.required = status.value === 'scheduled';
      published.closest<HTMLElement>('[data-publish-time]')!.hidden = status.value === 'draft';
      if (status.value === 'published' && published.value && new Date(`${published.value}:00+08:00`).getTime() > Date.now()) published.value = '';
    }
    save.textContent = status.value === 'draft' ? '保存草稿' : status.value === 'scheduled' ? '保存定时发布' : '保存修改';
    syncDock();
  }
  updateStatus(); status.addEventListener('change', updateStatus);
  guardEditorNavigation(dirty);
  const keyboard = (event: KeyboardEvent) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') { event.preventDefault(); if (!save.disabled) form.requestSubmit(); }
  };
  document.addEventListener('keydown', keyboard);
  document.addEventListener('astro:before-swap', () => {
    document.removeEventListener('keydown', keyboard);
  }, { once: true });
  form.querySelector('[data-generate-thumbnails]')?.addEventListener('click', async () => {
    if (form.dataset.busy) return;
    const markdown = editorMarkdown(textarea).text;
    const run = new AbortController();
    document.addEventListener('astro:before-swap', () => run.abort(), { signal: run.signal, once: true });
    form.dataset.busy = 'true'; syncDock();
    notify('正在为大图生成缩略图…', 'info', { id: 'editor-thumbnails' });
    try {
      const { prepareImageMetadata } = await import('./editor-images');
      const result = await prepareImageMetadata(markdown, { thumbnails: true, signal: run.signal });
      if (run.signal.aborted) return;
      if (editorMarkdown(textarea).text !== markdown) {
        notify('正文已修改，请重新生成缩略图。', 'warning', { id: 'editor-thumbnails' });
        return;
      }
      const updated = result.markdown !== markdown;
      if (updated) writeEditorMarkdown(textarea, result.markdown);
      const details = result.thumbnailsAdded ? `已生成 ${result.thumbnailsAdded} 张缩略图。`
        : result.thumbnailsFailed || result.unresolved ? '本次未生成缩略图。' : '没有需要生成缩略图的大图。';
      const failures = result.thumbnailsFailed ? `${result.thumbnailsFailed} 张大图生成失败。` : '';
      const unresolved = result.unresolved ? `${result.unresolved} 张图片无法读取尺寸。` : '';
      notify(`${details}${failures}${unresolved}${updated ? '修改已写入编辑器，请手动保存。' : ''}`,
        failures || unresolved ? 'warning' : 'info', { id: 'editor-thumbnails' });
    } catch (error) {
      if (!run.signal.aborted) notify(error instanceof Error ? error.message : '生成缩略图失败，请重试。', 'error', { id: 'editor-thumbnails' });
    } finally {
      run.abort(); delete form.dataset.busy; syncDock();
    }
  });
  form.addEventListener('submit', async event => {
    event.preventDefault();
    if (save.disabled || form.dataset.busy) return;
    const data = new FormData(form);
    const id = form.dataset.id;
    const common = { slug: value(data, 'slug'), title: value(data, 'title'), summary: value(data, 'summary'), body_md: String(data.get('body_md') ?? ''), editor_note: String(data.get('editor_note') ?? ''), status: value(data, 'status'), version: form.dataset.version ? Number(form.dataset.version) : null };
    let body: WritePost | WritePage;
    try {
      const date = value(data, 'published_at');
      body = kind === 'pages' ? { ...common, show_in_nav: data.get('show_in_nav') === 'on', nav_order: Number(value(data, 'nav_order')), dock_icon: value(data, 'dock_icon') || 'article' } : { ...common, published_at: date === publishedValue ? publishedAt : date ? new Date(`${date}:00+08:00`).toISOString() : null, cover_media_id: value(data, 'cover_media_id') || null, lang: form.dataset.lang || 'zh', tags: value(data, 'tags').split(/[,，]/).map(s => s.trim()).filter(Boolean) };
    } catch { notify('请输入有效的发布时间。', 'warning'); return; }
    const controls = [...form.querySelectorAll<HTMLInputElement | HTMLButtonElement | HTMLTextAreaElement | HTMLSelectElement>('input,button,textarea,select')].filter(control => !control.disabled);
    controls.forEach(control => { control.disabled = true; });
    form.dataset.busy = 'true'; syncDock();
    try {
      const { prepareImageMetadata } = await import('./editor-images');
      const prepared = await prepareImageMetadata(body.body_md);
      body.body_md = prepared.markdown;
      if (editorMarkdown(textarea).text !== body.body_md) writeEditorMarkdown(textarea, body.body_md);
      const result = await clientWrite<Post | Page>(id === 'new' ? `/admin/${kind}` : `/admin/${kind}/${id}`, id === 'new' ? 'POST' : 'PUT', body);
      const unchanged = kind === 'posts' && result.version === Number(form.dataset.version);
      form.dataset.id = result.id; form.dataset.version = String(result.version);
      if (published && 'published_at' in result) {
        publishedAt = result.published_at ?? null;
        publishedValue = published.value = result.published_at ? new Date(new Date(result.published_at).getTime() + 8 * 3600 * 1000).toISOString().slice(0, 16) : '';
      }
      controls.forEach(control => { control.disabled = false; });
      const savedFields = new FormData(form);
      const noteSaved = (result.editor_note ?? '') === body.editor_note;
      if (!noteSaved) savedFields.set('editor_note', result.editor_note ?? '');
      baseline = JSON.stringify([...savedFields]);
      form.dispatchEvent(new Event('editor:saved'));
      if (!noteSaved) notify('正文已保存，当前服务未确认保存备注。备注仍在此编辑区。', 'warning');
      else notify(unchanged ? `内容未变更，仍为版本 ${result.version}。` : `已保存（版本 ${result.version}）。`, 'success');
      if (prepared.unresolved) notify(`已保存正文；${prepared.unresolved} 张图片暂时无法读取尺寸。恢复图片连接后重新保存即可补全，或手动填写宽高。`, 'warning');
      const link = document.querySelector<HTMLAnchorElement>('[data-public-link]');
      if (link) { link.href = `${kind === 'pages' ? '/' : '/posts/'}${encodeURIComponent(result.slug)}`; link.hidden = result.status !== 'published'; }
      syncDock();
      if (id === 'new' && noteSaved) await navigate(`/admin/${kind}/${result.id}`, { history: 'replace' });
    } catch (error) {
      notify(error instanceof ApiRequestError && error.status === 409 ? `${label}版本已变化或地址已被占用。当前内容已保留，请更换地址或复制内容后重新加载。` : error instanceof Error ? error.message : '保存失败，请重试。', 'error');
    } finally { controls.forEach(control => { control.disabled = false; }); delete form.dataset.busy; syncDock(); }
  });
  document.querySelector<HTMLButtonElement>('[data-delete-content]')?.addEventListener('click', async event => {
    if (!confirm(`删除这篇${label}？`)) return;
    const button = event.currentTarget as HTMLButtonElement;
    button.disabled = true; form.dataset.busy = 'true'; syncDock();
    try {
      await clientWrite<void>(`/admin/${kind}/${form.dataset.id}`, 'DELETE', { version: Number(form.dataset.version) });
      baseline = JSON.stringify([...new FormData(form)]);
      await navigate(`/admin/${kind}`);
    } catch (error) { notify(error instanceof Error ? error.message : '删除失败', 'error'); button.disabled = false; delete form.dataset.busy; syncDock(); }
  });
}
