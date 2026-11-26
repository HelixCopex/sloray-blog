import { clientGet, type Revision, type RevisionPage } from './api';
import { notify } from './toast';
import { editorMarkdown, writeEditorMarkdown } from './editor-thumbnails';

function node<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, className?: string) {
  const element = document.createElement(tag);
  if (text !== undefined) element.textContent = text;
  if (className) element.className = className;
  return element;
}
function icon(name: string) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('class', 'icon'); svg.setAttribute('viewBox', '0 0 24 24'); svg.setAttribute('aria-hidden', 'true');
  const use = document.createElementNS(svg.namespaceURI, 'use'); use.setAttribute('href', `#mi-${name}`); svg.append(use);
  return svg;
}

function setExpanded(button: HTMLButtonElement, expanded: boolean) {
  const revision = button.closest('tbody')!;
  revision.dataset.expanded = String(expanded);
  button.setAttribute('aria-expanded', String(expanded));
  revision.querySelector('.revision-detail')!.toggleAttribute('inert', !expanded);
}

class RevisionHistory extends HTMLElement {
  private controller?: AbortController;
  private request?: AbortController;
  private generation = 0;
  private originals?: Record<string, string | null>;
  private undoText?: string;
  private form?: HTMLFormElement;
  private refreshing = false;

  connectedCallback() {
    this.form = document.querySelector<HTMLFormElement>('#editor') ?? undefined;
    if (!this.form || this.form.dataset.kind !== 'posts') return;
    this.controller = new AbortController(); const { signal } = this.controller;
    this.addEventListener('click', event => {
      const button = (event.target as Element).closest<HTMLButtonElement>('button');
      if (!button || button.disabled) return;
      if (button.hasAttribute('data-revision-toggle')) {
        setExpanded(button, button.getAttribute('aria-expanded') !== 'true');
        return;
      }
      if (this.form?.dataset.busy) return;
      if (button.hasAttribute('data-revision-retry')) { void this.refresh(); return; }
      const body = this.form!.querySelector<HTMLTextAreaElement>('[name=body_md]')!;
      if (button.hasAttribute('data-revision-undo')) {
        if (this.undoText === undefined) return;
        writeEditorMarkdown(body, this.undoText); this.undoText = undefined;
        this.sync();
        notify('已撤销正文重置。', 'info'); return;
      }
      const id = button.dataset.revisionRestore;
      if (!id) return;
      const originals = this.originals ??= JSON.parse(this.querySelector('[data-revision-seed]')?.textContent ?? '{}');
      if (!Object.hasOwn(originals, id)) return;
      this.undoText = editorMarkdown(body).text;
      writeEditorMarkdown(body, originals[id] ?? body.defaultValue); this.sync();
      notify('正文已重置到所选版本，保存后生效。', 'info');
    }, {signal});
    this.addEventListener('keydown', event => {
      if (event.key !== 'Escape') return;
      const source = (event.target as Element).closest('[data-revision-toggle], .revision-detail');
      const revision = source?.closest('tbody[data-expanded="true"]');
      const button = revision?.querySelector<HTMLButtonElement>('[data-revision-toggle]');
      if (!button) return;
      event.stopPropagation();
      button.focus();
      setExpanded(button, false);
    }, {signal});
    document.addEventListener('editor:sync', () => this.sync(), {signal});
    this.form.addEventListener('editor:saved', () => {
      this.undoText = undefined; this.sync(); void this.refresh();
    }, {signal});
    this.sync();
    this.dataset.ready = 'true';
  }

  disconnectedCallback() { this.controller?.abort(); this.request?.abort(); this.generation++; }

  private sync() {
    const busy = !!this.form?.dataset.busy;
    this.querySelectorAll<HTMLButtonElement>('[data-revision-restore],[data-revision-undo]').forEach(button => { button.disabled = busy || this.refreshing; });
    const undo = this.querySelector<HTMLButtonElement>('[data-revision-undo]')!;
    undo.hidden = this.undoText === undefined;
    this.querySelector<HTMLButtonElement>('[data-revision-retry]')!.disabled = busy || this.refreshing;
  }

  private async refresh() {
    const id = this.form?.dataset.id;
    if (!id || id === 'new') return;
    this.request?.abort(); const request = new AbortController(); this.request = request;
    const generation = ++this.generation; this.refreshing = true;
    this.setAttribute('aria-busy', 'true'); this.sync();
    try {
      const [page, { revisionView }] = await Promise.all([
        clientGet<RevisionPage>(`/admin/posts/${encodeURIComponent(id)}/revisions?limit=5`, {signal:AbortSignal.any([request.signal, AbortSignal.timeout(10000)])}),
        import('./revision-view'),
      ]);
      if (!this.isConnected || generation !== this.generation) return;
      const revisions = page.items.slice(0, 5);
      this.originals = Object.fromEntries(revisions.map(({ id, body_md }) => [id, body_md]));
      this.render(revisions, revisionView); this.error(false);
    } catch {
      if (!request.signal.aborted && generation === this.generation && this.isConnected) this.error(true);
    } finally {
      if (generation === this.generation) { this.refreshing = false; this.removeAttribute('aria-busy'); this.sync(); }
    }
  }

  private error(failed: boolean) {
    this.querySelector<HTMLElement>('[data-revision-error]')!.hidden = !failed;
    this.querySelector<HTMLElement>('[data-revision-retry]')!.hidden = !failed;
    this.querySelector<HTMLElement>('[data-revision-empty]')!.hidden = failed || !this.querySelector('[data-revision-table]')!.hasAttribute('hidden');
  }

  private render(revisions: Revision[], revisionView: typeof import('./revision-view').revisionView) {
    const frame = this.querySelector<HTMLElement>('[data-revision-table]')!;
    const table = frame.querySelector('table')!;
    const fragment = document.createDocumentFragment();
    revisions.forEach((revision, index) => {
      const view = revisionView(revision, revisions[index + 1]);
      const detailId = `revision-detail-${revision.id}`;
      const group = node('tbody'); group.dataset.revisionId = revision.id;
      const entry = node('tr', undefined, 'revision-entry');
      const meta = node('th'); meta.scope = 'row';
      const time = node('time', view.time); time.dateTime = revision.created_at; meta.append(time);
      if (index === 0) meta.append(node('span', '最新版本', 'revision-badge'));
      const toggle = node('button', undefined, 'text revision-toggle'); toggle.type = 'button'; toggle.dataset.revisionToggle = '';
      toggle.setAttribute('aria-controls', detailId);
      toggle.setAttribute('aria-label', `查看差异（${view.time}），${view.summary}`);
      if (view.counts) toggle.append(node('span', `+${view.counts.added}`, 'revision-added'), node('span', `−${view.counts.removed}`, 'revision-removed'));
      else toggle.textContent = view.summary;
      toggle.append(icon('expand'));
      const restore = node('button', undefined, 'text revision-restore'); restore.type = 'button'; restore.dataset.revisionRestore = revision.id;
      restore.setAttribute('aria-label', `重置正文到此版本（${view.time}）`); restore.append(icon('refresh'), '重置正文');
      const comparison = node('td'), action = node('td'); comparison.append(toggle); action.append(restore);
      entry.append(meta, comparison, action);
      const detail = node('tr', undefined, 'revision-detail'); detail.id = detailId;
      const cell = node('td'); cell.colSpan = 3;
      const panel = node('div', undefined, 'revision-detail-panel');
      const clip = node('div', undefined, 'revision-detail-clip');
      const content = node('div', undefined, 'revision-detail-content');
      if (view.message) content.append(node('p', view.message, 'hint'));
      if (view.titleChanged) {
        const section = node('section', undefined, 'revision-title-diff'); section.setAttribute('aria-label', '标题差异');
        section.append(node('h3', '标题'), node('p', `− 删除：${view.olderTitle}`, 'diff-remove'), node('p', `+ 新增：${revision.title}`, 'diff-add')); content.append(section);
      }
      if (view.body?.tooLarge) content.append(node('p', '正文较长或变化较大，暂不展示差异；仍可重置到此版本。', 'hint'));
      if (view.body?.rows.length) {
        const section = node('section'); section.setAttribute('aria-label', '正文差异');
        const title = node('h3', '正文 '); title.append(node('span', `新增 ${view.body.added} 行 · 删除 ${view.body.removed} 行`, 'hint')); section.append(title);
        const diff = node('div', undefined, 'revision-diff'); diff.setAttribute('role', 'list'); diff.setAttribute('aria-label', '正文变更行');
        for (const row of view.body.rows) {
          const line = node('div', undefined, `diff-row diff-${row.kind}`); line.setAttribute('role', 'listitem');
          if (row.kind === 'skip') line.textContent = row.text;
          else {
            const number = node('span', String(row.oldLine ?? row.newLine), 'diff-line'); number.setAttribute('aria-hidden', 'true');
            line.setAttribute('aria-label', row.kind === 'remove' ? `删除，原行号 ${row.oldLine}` : `新增，新行号 ${row.newLine}`);
            const text = node('span', row.text, 'diff-text');
            if (row.ending) text.append(node('small', ` [${row.ending}]`, 'diff-ending'));
            line.append(number, row.kind === 'remove' ? '−' : '+', text);
          }
          diff.append(line);
        }
        section.append(diff); content.append(section);
      }
      clip.append(content); panel.append(clip); cell.append(panel); detail.append(cell);
      group.append(entry, detail); setExpanded(toggle, index === 0); fragment.append(group);
    });
    table.replaceChildren(table.tHead!, fragment);
    frame.hidden = !revisions.length;
  }
}
if (!customElements.get('revision-history')) customElements.define('revision-history', RevisionHistory);
