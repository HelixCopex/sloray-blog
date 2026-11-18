import { contentFocusFrames, contentFocusTiming } from './motion-tokens';
import { editorDisclosure } from './editor-disclosure';
import { animateSpatial, type SpatialAnimation } from './material-spring';

export function bindEditorViews(editor: HTMLElement, body: HTMLTextAreaElement, columns: HTMLElement, signal: AbortSignal, align: () => void) {
  const workspace = editor.querySelector<HTMLElement>('.editor-workspace')!;
  const formats = editor.querySelector<HTMLElement>('.editor-formats')!;
  const toolbar = formats.querySelector<HTMLElement>('.writing-toolbar')!;
  const formatToggle = editor.querySelector<HTMLButtonElement>('[data-formats-toggle]')!;
  const edit = columns.querySelector<HTMLElement>('[data-edit-panel]')!;
  const preview = columns.querySelector<HTMLElement>('[data-preview-panel]')!;
  const content = [...editor.querySelectorAll<HTMLElement>('[data-editor-focus]')];
  const buttons = [...editor.querySelectorAll<HTMLButtonElement>('button[data-view]')];
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let requested = columns.dataset.view!;
  let revision = 0;
  let leaving = false;
  let formatsOpen = false;
  const formatDisclosure = editorDisclosure(formats, toolbar, formatToggle, signal);
  let focus: Animation[] = [];
  let panesMotion: SpatialAnimation | undefined;
  let toolbarMotion: SpatialAnimation | undefined;

  function applyView() {
    columns.dataset.view = requested;
    edit.hidden = requested === 'preview';
    preview.hidden = requested === 'edit';
    formatToggle.disabled = edit.hidden;
    applyFormats();
    if (requested !== 'preview') body.focus({ preventScroll: true });
  }

  function applyFormats() {
    formatDisclosure.set(formatsOpen && !edit.hidden);
  }

  formatToggle.addEventListener('click', () => {
    formatsOpen = !formatsOpen;
    formatDisclosure.set(formatsOpen && !edit.hidden, !columns.hasAttribute('data-view-moving'));
  }, { signal });

  function clear() {
    revision++;
    leaving = false;
    cancelAnimations();
    focus = [];
    panesMotion = toolbarMotion = undefined;
    delete columns.dataset.viewMoving;
  }

  function cancelAnimations() {
    for (const animation of focus) animation.cancel();
    panesMotion?.animation.cancel();
    toolbarMotion?.animation.cancel();
  }

  function settle() {
    clear();
    applyView();
    align();
  }

  function measure() {
    const style = getComputedStyle(columns);
    const stacked = style.gridTemplateColumns.split(' ').length === 1;
    const axis = stacked ? 'gridTemplateRows' : 'gridTemplateColumns';
    let tracks = style[axis];
    const trackSizes = tracks.split(' ').map(parseFloat);
    if (!stacked) {
      const [editWidth, previewWidth] = trackSizes;
      const share = editWidth / (editWidth + previewWidth) * 100;
      tracks = `${share}% ${100 - share}%`;
    }
    const bodyTrack = editor.hasAttribute('data-immersive') ? 'minmax(0,1fr)' : 'auto';
    const toolbarHeight = formats.getBoundingClientRect().height;
    return { axis, tracks, trackSizes, toolbarHeight, toolbar: `${toolbarHeight}px ${bodyTrack}` };
  }

  async function switchView() {
    formatDisclosure.finish();
    const current = ++revision;
    columns.dataset.viewMoving = '';
    leaving = true;
    const visible = () => content.filter(element => element.getClientRects().length > 0);
    const outgoing = visible().map(element => {
      const style = getComputedStyle(element);
      return { element, start: { opacity: style.opacity, filter: style.filter } };
    });
    for (const animation of focus) animation.cancel();
    const departure = contentFocusTiming(false);
    focus = outgoing.map(({ element, start }) => {
      const [, end] = contentFocusFrames(element, false);
      return element.animate([start, end], { ...departure, id: 'editor-away' });
    });
    try {
      await Promise.all(focus.map(animation => animation.finished));
      if (current !== revision) return;
      const before = measure();
      const paneVelocity = panesMotion?.velocity();
      const toolbarVelocity = toolbarMotion?.velocity();
      cancelAnimations();
      applyView();
      const after = measure();
      const arrival = contentFocusTiming(true);
      const start = document.timeline.currentTime;
      focus = visible().map(element =>
        element.animate(contentFocusFrames(element, true), { ...arrival, id: 'editor-arrive' }));
      panesMotion = animateSpatial(columns, [{ [after.axis]: before.tracks }, { [after.axis]: after.tracks }],
        after.trackSizes.map((size, index) => size - before.trackSizes[index]), 'editor-panes', 'default', paneVelocity);
      toolbarMotion = animateSpatial(workspace, [{ gridTemplateRows: before.toolbar }, { gridTemplateRows: after.toolbar }],
        [after.toolbarHeight - before.toolbarHeight], 'editor-toolbar', 'default', toolbarVelocity);
      const incoming = [...focus, panesMotion.animation, toolbarMotion.animation];
      for (const animation of incoming) animation.startTime = start;
      leaving = false;
      await Promise.all(incoming.map(animation => animation.finished));
      if (current === revision) { clear(); align(); }
    } catch (error) {
      if (current === revision) { settle(); throw error; }
    }
  }

  for (const button of buttons) button.addEventListener('click', () => {
    const mode = button.dataset.view!;
    if (mode === requested) {
      if (!leaving && mode !== 'preview') body.focus({ preventScroll: true });
      return;
    }
    requested = mode;
    for (const item of buttons) item.setAttribute('aria-pressed', String(item === button));
    if (reduced.matches) settle();
    else if (!leaving) void switchView();
  }, { signal });
  function settleIfMoving() {
    if (columns.hasAttribute('data-view-moving')) settle();
  }
  window.addEventListener('resize', settleIfMoving, { signal });
  editor.addEventListener('editor:surface-change', settleIfMoving, { signal });
  reduced.addEventListener('change', settleIfMoving, { signal });
  signal.addEventListener('abort', clear, { once: true });
}
