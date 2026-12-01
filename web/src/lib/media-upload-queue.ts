import { ApiRequestError, clientWrite } from './api';
import { encodePhoto, type EncodedPhoto, type Profile } from './media-encode';
import { transferRenditions } from './media-upload-batch';
import { describeUploadFailure, MediaUploadError, uploadRendition, type UploadContext } from './media-upload';
import type { components } from './schema';
import { notify } from './toast';

type Media = components['schemas']['LibraryItem'];
type UploadPermit = components['schemas']['UploadPermit'];
type Stage = 'waiting' | 'queued' | 'reading' | 'encoding' | 'permit' | 'uploading' | 'checking' | 'failed' | 'cancelled' | 'ready';
interface PartProgress { row: HTMLLIElement; label: HTMLElement; loaded: number; size: number; failed: boolean }
interface Entry {
  id: string;
  name: string;
  file?: File;
  row: HTMLLIElement;
  stage: Stage;
  label: string;
  profile?: Profile;
  encoded?: EncodedPhoto;
  preview?: string;
  controller?: AbortController;
  requested?: boolean;
  commitOnly?: boolean;
  parts: Map<string, PartProgress>;
  failure?: { message: string; details: string };
}

const uploadPath = '/admin/media/uploads';
const formatBytes = (bytes: number) => bytes < 1024 ? `${bytes} B` :
  bytes < 1024 ** 2 ? `${(bytes / 1024).toFixed(1)} KiB` : `${(bytes / 1024 ** 2).toFixed(2)} MiB`;

export function bindMediaUploads(root: HTMLElement, signal: AbortSignal, onMedia: (media: Media) => void) {
  const input = root.querySelector<HTMLInputElement>('#image-file')!;
  const profile = root.querySelector<HTMLSelectElement>('#media-profile')!;
  const start = root.querySelector<HTMLButtonElement>('[data-upload]')!;
  const retryFailed = root.querySelector<HTMLButtonElement>('[data-retry-uploads]')!;
  const selection = root.querySelector<HTMLElement>('[data-file-selection]')!;
  const status = root.querySelector<HTMLElement>('[data-upload-status]')!;
  const drop = root.querySelector<HTMLElement>('[data-media-drop]')!;
  const list = root.querySelector<HTMLUListElement>('[data-upload-list]')!;
  const template = root.querySelector<HTMLTemplateElement>('[data-upload-row]')!;
  const errors = root.querySelector<HTMLDetailsElement>('[data-media-error]')!;
  const errorDetails = root.querySelector<HTMLElement>('[data-media-error-details]')!;
  const unavailable = root.querySelector<HTMLElement>('[data-upload-unavailable]')!;
  const entries: Entry[] = [];
  let running = false;
  let enabled = false;

  function render(entry?: Entry) {
    if (entry) {
      entry.row.dataset.state = entry.stage;
      entry.row.querySelector('[data-entry-label]')!.textContent = entry.label;
      entry.row.querySelector<HTMLButtonElement>('[data-cancel-upload]')!.hidden = !!entry.commitOnly || ['checking', 'ready', 'cancelled'].includes(entry.stage);
      const retry = entry.row.querySelector<HTMLButtonElement>('[data-retry-upload]')!;
      retry.hidden = entry.stage !== 'failed';
      retry.textContent = entry.commitOnly ? '重试登记' : '重试';
      let loaded = 0, total = 0;
      for (const part of entry.parts.values()) {
        part.label.textContent = part.failed ? '上传失败' : `${formatBytes(part.loaded)} / ${formatBytes(part.size)}`;
        part.row.toggleAttribute('data-failed', part.failed);
        loaded += part.loaded; total += part.size;
      }
      const meter = entry.row.querySelector<HTMLProgressElement>('progress')!;
      if (total) { meter.max = total; meter.value = loaded; }
      meter.hidden = !total || ['cancelled', 'ready'].includes(entry.stage);
    }
    const waiting = entries.filter(item => item.stage === 'waiting');
    selection.textContent = waiting.length
      ? `已选择 ${waiting.length} 张，共 ${formatBytes(waiting.reduce((size, item) => size + (item.file?.size ?? 0), 0))}` : '尚无待上传文件';
    start.textContent = waiting.length ? `上传 ${waiting.length} 张图片` : '上传图片';
    start.disabled = !enabled || !waiting.length;
    const failed = entries.filter(item => item.stage === 'failed');
    retryFailed.hidden = !failed.length;
    retryFailed.disabled = !enabled;
    retryFailed.textContent = `重试失败的 ${failed.length} 张图片`;
    errors.hidden = !failed.length;
    errorDetails.textContent = failed.map(item => `图片：${item.name}\n${item.failure?.message}\n${item.failure?.details}`).join('\n\n');
    if (entries.length) {
      const ready = entries.filter(item => item.stage === 'ready').length;
      const cancelled = entries.filter(item => item.stage === 'cancelled').length;
      const active = entries.length - ready - cancelled - failed.length - waiting.length;
      const summary = [active && `${active} 张处理中`, ready && `${ready} 张已就绪`, failed.length && `${failed.length} 张上传失败`, cancelled && `${cancelled} 张已取消`]
        .filter(Boolean).join('，');
      if (status.textContent !== summary) status.textContent = summary;
    }
  }

  function state(entry: Entry, stage: Stage, label: string) {
    entry.stage = stage; entry.label = label;
    render(entry);
  }
  function fail(entry: Entry, failure: NonNullable<Entry['failure']>, label = failure.message) {
    entry.failure = failure;
    console.error('[media-upload]', failure.details);
    state(entry, 'failed', label);
  }

  function add(files: readonly File[]) {
    if (!enabled) return;
    for (const file of files) {
      const row = template.content.firstElementChild!.cloneNode(true) as HTMLLIElement;
      const entry: Entry = {
        id: crypto.randomUUID(), name: file.name, file, row, stage: 'waiting', label: '等待上传', parts: new Map(),
      };
      row.querySelector('[data-file-name]')!.textContent = entry.name;
      row.querySelector('progress')!.setAttribute('aria-label', `${entry.name} 成品上传进度`);
      row.querySelector<HTMLButtonElement>('[data-cancel-upload]')!.onclick = () => cancel(entry);
      row.querySelector<HTMLButtonElement>('[data-retry-upload]')!.onclick = () => enqueue([entry]);
      list.append(row); entries.push(entry); render(entry);
    }
  }

  function free(entry: Entry) {
    entry.encoded = undefined;
    entry.file = undefined;
  }
  function cancel(entry: Entry) {
    entry.controller?.abort();
    if (entry.requested) void clientWrite(`${uploadPath}/${entry.id}`, 'DELETE', {}, signal).catch(() => {});
    free(entry);
    state(entry, 'cancelled', '已取消');
  }

  function initParts(entry: Entry, encoded: EncodedPhoto) {
    const list = entry.row.querySelector('[data-entry-parts]')!;
    for (const part of encoded.parts) {
      const row = document.createElement('li'), name = document.createElement('span'), label = document.createElement('span');
      name.textContent = `${part.name.startsWith('detail-') ? '灯箱' : '正文'} ${part.width} × ${part.height}`;
      row.append(name, label); list.append(row);
      entry.parts.set(part.name, { row, label, loaded: 0, size: part.size_bytes, failed: false });
    }
  }

  async function process(entry: Entry) {
    const controller = entry.controller = new AbortController();
    const active = AbortSignal.any([controller.signal, signal]);
    const file = entry.file!;
    let context: UploadContext = { stage: '读取参数', origin: location.origin, contentType: file.type, sizeBytes: file.size, uploadId: entry.id };
    try {
      if (!entry.encoded) {
        if (!file.size || file.size > 10 * 1024 * 1024) throw new MediaUploadError('请选择 10 MiB 以内的非空图片。', 'validation');
        state(entry, 'reading', '读取拍摄参数');
        entry.encoded = await encodePhoto(file, entry.profile!, active, ({ done, total, preview }) => {
          context.stage = '生成 WebP';
          if (preview) {
            if (entry.preview) URL.revokeObjectURL(entry.preview);
            entry.preview = URL.createObjectURL(preview);
            const image = entry.row.querySelector<HTMLImageElement>('[data-local-preview]')!;
            image.src = entry.preview;
            image.hidden = false;
          }
          state(entry, 'encoding', `已生成 ${done}/${total} 档`);
        }).catch(error => {
          active.throwIfAborted();
          throw new MediaUploadError(error instanceof Error ? error.message : '无法生成成品。', 'validation');
        });
        initParts(entry, entry.encoded);
      }
      const encoded = entry.encoded;
      let media: Media | null | undefined;
      if (!entry.commitOnly) {
        context.stage = '申请上传许可';
        state(entry, 'permit', '申请上传许可');
        entry.requested = true;
        const permit = await clientWrite<UploadPermit>(uploadPath, 'POST', {
          id: entry.id, width: encoded.width, height: encoded.height, profile: entry.profile, photo_info: encoded.photoInfo,
          renditions: encoded.parts.map(({ blob: _, ...description }) => description),
        }, active);
        media = permit.media;
        if (!media) {
          const missing = new Set(permit.parts.map(part => part.name));
          for (const [name, part] of entry.parts) Object.assign(part, { loaded: missing.has(name) ? 0 : part.size, failed: false });
          context.stage = '上传成品';
          state(entry, 'uploading', '上传成品');
          const failures = await transferRenditions(permit.parts, active, async ticket => {
            const data = encoded.parts.find(part => part.name === ticket.name)!;
            const part = entry.parts.get(ticket.name)!;
            const reportContext = { ...context, stage: `上传 ${part.row.firstElementChild!.textContent}`,
              contentType: 'image/webp', sizeBytes: data.size_bytes, uploadUrl: ticket.upload_url, headers: ticket.headers };
            try {
              await uploadRendition(ticket.upload_url, data.blob, ticket.headers, active, bytes => {
                part.loaded = Math.min(part.size, bytes); render(entry);
              });
              part.loaded = part.size;
            } catch (error) {
              part.failed = true;
              throw describeUploadFailure(error, reportContext);
            } finally { render(entry); }
          });
          if (failures.length) {
            const reports = failures.map(({ error }) => error as NonNullable<Entry['failure']>);
            fail(entry, { message: reports[0].message, details: reports.map(report => report.details).join('\n\n') },
              `${failures.length} 档上传失败`);
            return;
          }
        }
      }
      if (!media) {
        entry.commitOnly = true;
        context.stage = '校验登记';
        state(entry, 'checking', '校验成品');
        try { media = await clientWrite<Media>(`${uploadPath}/${entry.id}`, 'POST', {}, active); }
        catch (error) {
          if (error instanceof ApiRequestError && [404, 422].includes(error.status)) entry.commitOnly = false;
          throw error;
        }
      }
      active.throwIfAborted();
      free(entry);
      state(entry, 'ready', '已就绪');
      onMedia(media);
    } catch (error) {
      if (active.aborted) return;
      fail(entry, describeUploadFailure(error, context));
    } finally {
      entry.controller = undefined;
    }
  }

  async function run() {
    if (running) return;
    running = true;
    let failed = 0;
    try {
      for (let entry; !signal.aborted && (entry = entries.find(item => item.stage === 'queued'));) {
        await process(entry);
        if (entry.stage === 'failed') failed++;
      }
      if (failed && !signal.aborted) notify(`${failed} 张上传失败，请查看队列。`, 'error', { id: 'media-upload' });
    } finally { running = false; }
  }
  function enqueue(selected: Entry[]) {
    if (!enabled) return;
    for (const entry of selected) {
      entry.profile ??= profile.value as Profile;
      entry.failure = undefined;
      state(entry, 'queued', '排队处理');
    }
    void run();
  }

  input.addEventListener('change', () => { add(Array.from(input.files ?? [])); input.value = ''; }, { signal });
  drop.addEventListener('dragover', event => {
    if (enabled && event.dataTransfer?.types.includes('Files')) { event.preventDefault(); drop.dataset.dragging = ''; }
  }, { signal });
  drop.addEventListener('dragleave', event => {
    if (!(event.relatedTarget instanceof Node && drop.contains(event.relatedTarget))) delete drop.dataset.dragging;
  }, { signal });
  drop.addEventListener('drop', event => {
    event.preventDefault(); delete drop.dataset.dragging;
    add(Array.from(event.dataTransfer?.files ?? []));
  }, { signal });
  start.addEventListener('click', () => enqueue(entries.filter(item => item.stage === 'waiting')), { signal });
  retryFailed.addEventListener('click', () => enqueue(entries.filter(item => item.stage === 'failed')), { signal });
  signal.addEventListener('abort', () => {
    for (const entry of entries) if (entry.preview) URL.revokeObjectURL(entry.preview);
  }, { once: true });
  return (available: boolean) => {
    enabled = available;
    input.disabled = profile.disabled = !available;
    unavailable.hidden = available;
    render();
  };
}
