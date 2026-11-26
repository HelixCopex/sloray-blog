import { measureEditorSource } from './editor-source-measure';
import { editorMarkdown, writeEditorMarkdown } from './editor-thumbnails';
import { exceeds4k } from './image-thumbnails';
import { needsImageThumbnail, validDimensions, type ContentImage } from './markdown-images';
import { notify } from './toast';

interface Candidate { image: ContentImage; preview?: HTMLImageElement; button: HTMLButtonElement }
interface Anchor { candidate: Candidate; x: number; y: number; trailingText: boolean }

function recognized({ image, preview }: Candidate) {
  return validDimensions(image.width, image.height) || !!preview && exceeds4k(preview.naturalWidth, preview.naturalHeight);
}

export function bindThumbnailActions(body: HTMLTextAreaElement, preview: HTMLElement, layer: HTMLElement, signal: AbortSignal) {
  const form = body.form!;
  const source = layer.parentElement!;
  const mirror = document.createElement('div');
  mirror.className = 'editor-source-measure';
  mirror.setAttribute('aria-hidden', 'true');
  source.append(mirror);

  let candidates: Candidate[] = [];
  let anchors: Anchor[] | undefined;
  let measuredWidth = 0;
  let current: ReturnType<typeof editorMarkdown> | undefined;
  let animation = 0;

  async function generate(image: ContentImage) {
    if (form.dataset.busy || !current || current.text !== editorMarkdown(body).text) return;
    const markdown = current.text;
    const caret = current.reverseOffset(image.end);
    const scrollTop = body.scrollTop;
    form.dataset.busy = 'true';
    document.dispatchEvent(new Event('editor:sync'));
    notify('正在生成缩略图…', 'info', { id: 'editor-thumbnails' });
    try {
      const { prepareImageMetadata } = await import('./editor-images');
      const result = await prepareImageMetadata(markdown, { thumbnailsOnly: true, targets: [image], signal });
      if (signal.aborted) return;
      if (markdown !== editorMarkdown(body).text) {
        notify('正文已修改，请重新生成缩略图。', 'warning', { id: 'editor-thumbnails' });
      } else if (result.thumbnailsAdded) {
        writeEditorMarkdown(body, result.markdown);
        body.focus({ preventScroll: true });
        body.setSelectionRange(caret, caret);
        body.scrollTop = scrollTop;
        notify('缩略图已写入编辑器，请手动保存。', 'success', { id: 'editor-thumbnails' });
      } else {
        notify('未能生成缩略图，请检查原图后重试。', 'warning', { id: 'editor-thumbnails' });
      }
    } catch (error) {
      if (!signal.aborted) notify(error instanceof Error ? error.message : '生成缩略图失败，请重试。', 'error', { id: 'editor-thumbnails' });
    } finally {
      delete form.dataset.busy;
      if (!signal.aborted) document.dispatchEvent(new Event('editor:sync'));
    }
  }

  const rows = new Map<number, HTMLDivElement>();
  function place() {
    animation = 0;
    const markdown = current;
    if (!markdown || !body.clientWidth || !body.clientHeight || !candidates.length) return;
    const active = document.activeElement;
    source.toggleAttribute('data-image-actions', candidates.some(recognized));
    // Opening the gutter changes the source line wrapping.
    if (measuredWidth !== body.clientWidth) {
      measuredWidth = body.clientWidth;
      anchors = undefined;
    }
    if (!anchors) {
      const measure = measureEditorSource(body, mirror);
      const sourceText = body.value;
      anchors = candidates.map(candidate => {
        const end = markdown.reverseOffset(candidate.image.end);
        const lineEnd = sourceText.indexOf('\n', end);
        return { candidate, ...measure(end - 1), trailingText: !!sourceText.slice(end, lineEnd < 0 ? undefined : lineEnd).trim() };
      });
    }
    const placements = new Map<number, { left: number; buttons: HTMLButtonElement[] }>();
    for (const { candidate, x, y, trailingText } of anchors) {
      const { image, preview: picture, button } = candidate;
      const top = Math.round(y - body.scrollTop);
      if (top < 0 || top > body.clientHeight) continue;
      const sized = validDimensions(image.width, image.height);
      if (!sized && picture && !picture.complete) picture.loading = 'eager';
      if (!recognized(candidate)) continue;
      const left = trailingText ? measuredWidth : Math.min(x + 6, measuredWidth);
      const row = placements.get(top);
      if (row) { row.left = Math.max(row.left, left); row.buttons.push(button); }
      else placements.set(top, { left, buttons: [button] });
    }
    for (const [top, row] of rows) if (!placements.has(top)) { row.remove(); rows.delete(top); }
    for (const [top, { left, buttons }] of placements) {
      let row = rows.get(top);
      if (!row) {
        row = document.createElement('div');
        row.className = 'editor-thumbnail-row';
        rows.set(top, row);
        layer.append(row);
      }
      row.style.insetBlockStart = `${top}px`;
      row.style.insetInlineStart = `${left}px`;
      row.style.maxInlineSize = `${source.clientWidth - left - 4}px`;
      if (row.children.length !== buttons.length || buttons.some((button, index) => row.children[index] !== button)) row.replaceChildren(...buttons);
    }
    if (active instanceof HTMLButtonElement && layer.contains(active) && document.activeElement !== active) active.focus({ preventScroll: true });
  }

  function schedule() {
    if (!animation) animation = requestAnimationFrame(place);
  }
  function resize() { anchors = undefined; schedule(); }
  function sync() {
    for (const { button } of candidates) button.disabled = !!form.dataset.busy;
  }
  const size = new ResizeObserver(resize);
  size.observe(body);
  document.fonts.addEventListener('loadingdone', resize, { signal });
  body.addEventListener('scroll', schedule, { passive: true, signal });
  body.addEventListener('input', () => { current = undefined; layer.hidden = true; }, { signal });
  preview.addEventListener('load', schedule, { capture: true, signal });
  document.addEventListener('editor:sync', sync, { signal });
  signal.addEventListener('abort', () => { size.disconnect(); cancelAnimationFrame(animation); }, { once: true });

  return (markdown: ReturnType<typeof editorMarkdown>, images: ContentImage[]) => {
    current = markdown;
    const pictures = new Map([...preview.querySelectorAll<HTMLImageElement>('img[data-editor-image-start]')]
      .map(img => [Number(img.dataset.editorImageStart), img]));
    candidates = images.filter(needsImageThumbnail).map(image => {
      const picture = pictures.get(image.start);
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'tonal editor-thumbnail-action';
      button.textContent = '缩略图';
      button.title = picture?.alt ? `为${picture.alt}生成缩略图` : '生成缩略图';
      button.onclick = () => void generate(image);
      return { image, preview: picture, button };
    });
    if (!candidates.length) source.removeAttribute('data-image-actions');
    layer.hidden = candidates.length === 0;
    if (layer.hidden) { layer.replaceChildren(); rows.clear(); }
    sync(); resize();
  };
}
