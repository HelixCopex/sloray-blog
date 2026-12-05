// Fetches the admin theme workbench fragment and injects it into its shell.
// The fragment route owns the session gate; this loader only moves markup so the
// server island (`server:defer`) is no longer needed. The `<theme-workbench>`
// custom element is registered separately by `theme-workbench.ts`, which the
// outer page imports, so the injected element upgrades on connection.

const load = async (shell: HTMLElement) => {
  if (shell.dataset.themeWorkbenchLoaded) return;
  const url = shell.dataset.themeWorkbenchFragment;
  if (!url) return;
  shell.dataset.themeWorkbenchLoaded = 'true';
  try {
    const response = await fetch(url, { credentials: 'same-origin', headers: { accept: 'text/html' } });
    // The Astro fallback serializer prefixes a doctype; the Rust-native artifact
    // does not. Strip it so both paths inject the same fragment.
    const html = (await response.text()).replace(/^\s*<!doctype html>/i, '').trimStart();
    // A 403/503 fragment carries its own role="alert" body; inject it as-is so
    // the outer page keeps the same status copy as the Rust-native route.
    if (!shell.isConnected || shell.dataset.themeWorkbenchLoaded !== 'true') return;
    shell.innerHTML = html;
  } catch {
    // Network failure keeps the existing placeholder and allows a later retry.
    const status = shell.querySelector<HTMLElement>('[role="status"]');
    if (status) status.textContent = '暂时无法读取主题库。';
    delete shell.dataset.themeWorkbenchLoaded;
  }
};

const boot = () => {
  document.querySelectorAll<HTMLElement>('[data-theme-workbench-fragment]').forEach(shell => { void load(shell); });
};

document.addEventListener('astro:page-load', boot);
