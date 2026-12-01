import { clientWrite, ApiRequestError, type Post, type Page, type WritePost, type WritePage } from './api';
import { notify } from './toast';
import { navigate } from 'astro:transitions/client';
import { guardEditorNavigation } from './editor-navigation';
import { editorMarkdown, writeEditorMarkdown } from './editor-thumbnails';
import { confirmLegacyAttribution } from './post-license';

// Conditional controls can be reinserted in a different order when projecting a saved response.
const snapshot = (data: FormData) => JSON.stringify([...data].sort(([a], [b]) => a.localeCompare(b)));

export function bindEditor() {
  const form = document.querySelector<HTMLFormElement>('#editor');
  if (!form || form.dataset.bound) return;
  // On a client-side visit from the posts editor, the page composer must register its
  // formdata projection before we capture the initial dirty-state snapshot.
  if (form.dataset.kind === 'pages' && !form.hasAttribute('data-composer-bound')) return;
  form.dataset.bound = 'true';
  const kind = form.dataset.kind === 'pages' ? 'pages' : 'posts';
  const newEditor = form.dataset.id === 'new';
  const label = kind === 'pages' ? '页面' : '文章';
  const status = form.querySelector<HTMLSelectElement>('#status')!;
  const published = form.querySelector<HTMLInputElement>('#published');
  const save = form.querySelector<HTMLButtonElement>('button[type=submit]')!;
  const textarea = form.querySelector<HTMLTextAreaElement>('[name=body_md]')!;
  form.addEventListener('formdata', event => { event.formData.set('body_md', editorMarkdown(textarea).text); });
  const value = (data: FormData, name: string) => String(data.get(name) ?? '').trim();
  let baseline = snapshot(new FormData(form));
  const dirty = () => snapshot(new FormData(form)) !== baseline;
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
  form.addEventListener('submit', async event => {
    event.preventDefault();
    if (save.disabled || form.dataset.busy) return;
    const data = new FormData(form);
    const id = form.dataset.id;
    const common = { slug: value(data, 'slug'), title: value(data, 'title'), summary: value(data, 'summary'), body_md: String(data.get('body_md') ?? ''), editor_note: String(data.get('editor_note') ?? ''), status: value(data, 'status'), version: form.dataset.version ? Number(form.dataset.version) : null };
    let body: WritePost | WritePage;
    try {
      const date = value(data, 'published_at');
      body = kind === 'pages' ? { ...common, show_in_nav: data.get('show_in_nav') === 'on', nav_order: Number(value(data, 'nav_order')), dock_icon: value(data, 'dock_icon') || 'article', design: JSON.parse(String(data.get('design'))) } : {
        ...common,
        published_at: date === publishedValue ? publishedAt : date ? new Date(`${date}:00+08:00`).toISOString() : null,
        cover_media_id: value(data, 'cover_media_id') || null, lang: form.dataset.lang || 'zh',
        tags: value(data, 'tags').split(/[,，]/).map(s => s.trim()).filter(Boolean),
        source_kind: value(data, 'source_kind'), source_author: value(data, 'source_author'),
        source_title: value(data, 'source_title'), source_url: value(data, 'source_url'),
        license_code: value(data, 'license_code'), license_version: value(data, 'license_version') || null,
      };
    } catch { notify('请输入有效的发布时间。', 'warning'); return; }
    const controls = [...form.querySelectorAll<HTMLInputElement | HTMLButtonElement | HTMLTextAreaElement | HTMLSelectElement>('input,button,textarea,select')].filter(control => !control.disabled);
    controls.forEach(control => { control.disabled = true; });
    form.dataset.busy = 'true'; syncDock();
    try {
      const { prepareImageMetadata } = await import('./editor-images');
      const prepared = await prepareImageMetadata(body.body_md);
      body.body_md = prepared.markdown;
      const preview = form.querySelector<HTMLElement>('[data-markdown-preview]');
      let missingMermaidSize = false;
      if (preview && /[`~][ \t]*mermaid(?=[ \t\r\n]|$)/.test(body.body_md)) {
        const { prepareMermaidMetadata } = await import('./editor-mermaid');
        const diagrams = await prepareMermaidMetadata(body.body_md, preview);
        body.body_md = diagrams.markdown;
        missingMermaidSize = diagrams.unresolved;
      }
      if (editorMarkdown(textarea).text !== body.body_md) writeEditorMarkdown(textarea, body.body_md);
      let generating = false;
      const result = await clientWrite<Post | Page>(id === 'new' ? `/admin/${kind}` : `/admin/${kind}/${id}`, id === 'new' ? 'POST' : 'PUT', body, undefined, response => {
        generating = response.headers.get('x-sloray-render-state') === 'pending';
      });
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
      const licenseSaved = kind !== 'posts' || ('source_kind' in result && 'license_code' in result)
        || confirmLegacyAttribution(savedFields);
      const designSaved = kind !== 'pages' || 'design' in result;
      if (!designSaved) savedFields.delete('design');
      baseline = snapshot(savedFields);
      form.dispatchEvent(new Event('editor:saved'));
      if (!licenseSaved) notify('正文已保存，当前服务未确认来源与许可。设置已保留，请在服务更新后重新保存。', 'warning');
      if (!noteSaved) notify('正文已保存，当前服务未确认保存备注。备注仍在此编辑区。', 'warning');
      if (!designSaved) notify('当前服务未确认保存页面区块，编辑内容仍在，更新服务后可重新保存。', 'warning');
      if (noteSaved && licenseSaved && designSaved) notify(generating ? `已保存版本 ${result.version}，正文正在生成。` : unchanged ? `内容未变更，仍为版本 ${result.version}。` : `已保存（版本 ${result.version}）。`, 'success');
      if (prepared.unresolved) notify(`已保存正文；${prepared.unresolved} 张图片暂时无法读取尺寸。恢复图片连接后重新保存即可补全，或手动填写宽高。`, 'warning');
      if (missingMermaidSize) notify('已保存正文；部分 Mermaid 图表暂时无法写入占位尺寸。', 'warning');
      const link = document.querySelector<HTMLAnchorElement>('[data-public-link]');
      if (link) { link.href = `${kind === 'pages' ? '/' : '/posts/'}${encodeURIComponent(result.slug)}`; link.hidden = result.status !== 'published'; }
      syncDock();
      if (newEditor && noteSaved && licenseSaved && designSaved) await navigate(`/admin/${kind}/${result.id}`, { history: 'replace' });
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
      baseline = snapshot(new FormData(form));
      await navigate(`/admin/${kind}`);
    } catch (error) { notify(error instanceof Error ? error.message : '删除失败', 'error'); button.disabled = false; delete form.dataset.busy; syncDock(); }
  });
}
