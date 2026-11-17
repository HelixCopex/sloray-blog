type Preload = { run: () => Promise<unknown>; cancel: () => void };
const pending: Preload[] = [];
let running = false;
let unschedule: (() => void) | undefined;

function schedule() {
  if (running || unschedule || !pending.length) return;
  const resume = () => { unschedule?.(); unschedule = undefined; schedule(); };
  // A nearby off-screen diagram must not compete with the first document load.
  if (document.readyState !== 'complete') {
    window.addEventListener('load', resume, { once: true });
    unschedule = () => window.removeEventListener('load', resume);
  } else if (document.hidden) {
    document.addEventListener('visibilitychange', resume, { once: true });
    unschedule = () => document.removeEventListener('visibilitychange', resume);
  } else {
    const start = () => {
      unschedule = undefined;
      const task = pending.shift();
      if (!task) return;
      task.cancel();
      running = true;
      // One engine per idle turn: a long article must not compile every iframe at once.
      void task.run().catch(() => {}).finally(() => { running = false; schedule(); });
    };
    if ('requestIdleCallback' in window) {
      const id = requestIdleCallback(start, { timeout: 1500 });
      unschedule = () => cancelIdleCallback(id);
    } else {
      const id = setTimeout(start, 100);
      unschedule = () => clearTimeout(id);
    }
  }
}

export function queueMermaidPreload(run: () => Promise<unknown>, signal: AbortSignal) {
  const cancel = () => {
    const index = pending.indexOf(task);
    if (index >= 0) pending.splice(index, 1);
    signal.removeEventListener('abort', cancel);
    if (!pending.length) { unschedule?.(); unschedule = undefined; }
  };
  const task = { run, cancel };
  if (!signal.aborted) {
    pending.push(task);
    signal.addEventListener('abort', cancel, { once: true });
    schedule();
  }
  return cancel;
}
