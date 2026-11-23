interface ChapterMotion {
  animation: Animation;
  jump: () => Promise<void>;
  destination: string;
  origin: string;
  committed: boolean;
  frame?: number;
  signal?: AbortSignal;
  abort?: () => void;
}

const chapters = new WeakMap<HTMLElement, ReturnType<typeof createChapterMotion>>();

export function chapterMotionFor(prose: HTMLElement) {
  const existing = chapters.get(prose);
  if (existing) return existing;
  const motion = createChapterMotion(prose);
  chapters.set(prose, motion);
  return motion;
}

/** Briefly defocus the prose, jump at peak blur, then focus the destination. */
function createChapterMotion(prose: HTMLElement) {
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let active: ChapterMotion | undefined;
  const clear = () => {
    if (active?.frame !== undefined) cancelAnimationFrame(active.frame);
    if (active?.abort) active.signal?.removeEventListener('abort', active.abort);
    active?.animation.cancel(); active = undefined;
    delete prose.dataset.chapterMotion;
  };
  const run = async (destination: string, jump: () => Promise<void>, signal?: AbortSignal) => {
    if (signal?.aborted) return;
    // Capture an interrupted frame before cancelling; underlying theme styles
    // remain untouched and become the final filter/opacity again.
    const painted = getComputedStyle(prose);
    const from = { filter: painted.filter, opacity: painted.opacity };
    clear();
    if (reduced.matches) { await jump(); return; }
    const style = getComputedStyle(prose);
    const visible = { filter: style.filter, opacity: style.opacity };
    const blurred = { filter: `${style.filter === 'none' ? '' : `${style.filter} `}blur(6px)`, opacity: Number(style.opacity) * .4 };
    const easing = getComputedStyle(document.documentElement);
    prose.dataset.chapterMotion = 'departing';
    const state: ChapterMotion = {
      jump, destination, origin: location.href, committed: false, signal,
      animation: prose.animate([from, blurred], {
        duration: 80, easing: easing.getPropertyValue('--md-easing-standard-accelerate').trim(), fill: 'both', id: 'chapter-away',
      }),
    };
    active = state;
    if (signal) {
      state.abort = () => { if (active === state) clear(); };
      signal.addEventListener('abort', state.abort, { once: true });
    }
    try {
      await state.animation.finished;
      if (active !== state || !prose.isConnected) return;
      state.committed = true;
      await jump();
      if (active !== state) return;
      state.frame = requestAnimationFrame(() => {
        if (active !== state) return;
        const outgoing = state.animation;
        prose.dataset.chapterMotion = 'arriving';
        state.animation = prose.animate([blurred, visible], {
          duration: 140, easing: easing.getPropertyValue('--md-easing-standard').trim(), fill: 'both', id: 'chapter-arrive',
        });
        outgoing.cancel();
        state.animation.onfinish = () => { if (active === state) clear(); };
      });
    } catch { if (active === state) clear(); }
  };
  const preferenceChanged = () => {
    const pending = active && !active.committed ? active : undefined;
    clear();
    if (pending) void run(pending.destination, pending.jump, pending.signal);
  };
  const historyChanged = () => {
    // Native hash scrolling emits popstate too. Only a different history
    // destination cancels the chapter's own focus transition.
    if (active && location.href !== (active.committed ? active.destination : active.origin)) clear();
  };
  reduced.addEventListener('change', preferenceChanged);
  document.addEventListener('astro:before-preparation', clear);
  window.addEventListener('popstate', historyChanged);
  window.addEventListener('pagehide', clear);
  return { run, destroy: () => {
    clear();
    chapters.delete(prose);
    reduced.removeEventListener('change', preferenceChanged);
    document.removeEventListener('astro:before-preparation', clear);
    window.removeEventListener('popstate', historyChanged);
    window.removeEventListener('pagehide', clear);
  } };
}
