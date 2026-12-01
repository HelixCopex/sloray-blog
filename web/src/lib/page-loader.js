// Inline in both page shells so the timer can run while deferred scripts are loading.
(() => {
  const delay = 2000;
  let cancelPending;

  function track(start, signal) {
    cancelPending?.();
    const indicator = document.querySelector('[data-page-loader]');
    const status = indicator.closest('.loader-status');
    const message = document.querySelector('[data-loader-message]');
    const timer = setTimeout(() => {
      indicator.hidden = false;
      status.dataset.loading = '';
      message.textContent = '正在加载页面';
    }, Math.max(0, Math.ceil(start + delay - performance.now())));

    function finish() {
      if (cancelPending !== finish) return;
      clearTimeout(timer);
      signal?.removeEventListener('abort', finish);
      delete status.dataset.loading;
      message.textContent = '';
      cancelPending = undefined;
      if (!indicator.hidden) {
        // Keep the shape and its surface painted until the opacity transition settles.
        const fade = status.getAnimations().find(animation => animation.transitionProperty === 'opacity');
        const hide = () => { if (!status.hasAttribute('data-loading')) indicator.hidden = true; };
        if (fade) fade.finished.then(hide, hide);
        else hide();
      }
    }
    cancelPending = finish;
    signal?.addEventListener('abort', finish, {once: true});
    return finish;
  }

  if (document.readyState !== 'complete') {
    window.addEventListener('load', track(0), {once: true});
  }
  window.addEventListener('pagehide', () => {
    cancelPending?.();
    document.querySelector('[data-page-loader]').hidden = true;
  });

  document.addEventListener('astro:before-preparation', event => {
    const prepare = event.loader;
    event.loader = async () => {
      if (event.signal.aborted) return;
      const finish = track(performance.now(), event.signal);
      try { await prepare(); }
      finally { finish(); }
    };
  });
})();
