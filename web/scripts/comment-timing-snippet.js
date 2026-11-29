// 在本地测试文章的浏览器开发者工具中运行，随后手动打开评论框并提交。
(() => {
  if (!['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) {
    throw new Error('请在本机测试站运行评论计时。');
  }
  const dialog = document.querySelector('[data-comment-dialog]');
  const form = dialog?.querySelector('form[data-comment]');
  if (!form) throw new Error('请先打开一篇启用了评论的测试文章。');

  const key = Symbol.for('sloray.commentTiming.stop');
  window[key]?.();
  const controller = new AbortController();
  const options = { capture: true, signal: controller.signal };
  let opened;
  let trial;

  document.addEventListener('click', event => {
    if (event.target.closest?.('[data-comment-open], [data-quote]')) opened = performance.now();
  }, options);
  form.addEventListener('submit', () => {
    trial = form.dataset.identity === 'guest' ? { start: performance.now(), locked: false } : null;
  }, options);

  const observer = new MutationObserver(() => {
    if (!trial) return;
    if (form.inert || form.querySelector('button[type=submit]').disabled) {
      trial.locked = true;
      return;
    }
    if (!trial.locked) return;
    const { start } = trial;
    const usable = performance.now();
    trial = null;
    requestAnimationFrame(() => {
      const root = form.querySelector('[data-checkbox-host]')?.shadowRoot;
      const checkbox = root?.querySelector('[role=checkbox]');
      const visible = Boolean(checkbox?.getBoundingClientRect().width);
      console.table({
        '打开到提交 (ms)': opened === undefined ? null : Math.round(start - opened),
        '提交到表单恢复操作 (ms)': Math.round(usable - start),
        '补验框可见且已聚焦时距提交 (ms)':
          visible && root.activeElement === checkbox ? Math.round(performance.now() - start) : null,
      });
    });
  });
  observer.observe(form, { subtree: true, attributes: true, attributeFilter: ['inert', 'disabled'] });
  window[key] = () => {
    controller.abort();
    observer.disconnect();
    delete window[key];
  };
  console.info('已开始记录访客评论计时。刷新页面即可结束。');
})();
