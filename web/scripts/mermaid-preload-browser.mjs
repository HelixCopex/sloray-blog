import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

/** Exercise the real custom element with deterministic distances from the viewport. */
export async function testMermaidPreload(browser, origin) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, reducedMotion: 'reduce' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await page.goto(origin + '/posts/markdown-sample');
    await page.evaluate(async () => {
      await customElements.whenDefined('mermaid-diagram');
      const prose = document.querySelector('.reading-content > .prose');
      const template = prose.querySelector('mermaid-diagram').cloneNode(true);
      template.removeAttribute('data-state'); template.removeAttribute('data-engine');
      template.querySelectorAll('iframe, .mermaid-pan').forEach(node => node.remove());
      template.querySelector('.mermaid-viewport').removeAttribute('style');
      const spacer = document.createElement('div'); spacer.style.height = '2400px';
      const gap = document.createElement('div'); gap.style.height = '3000px';
      const after = document.createElement('div'); after.style.height = '1800px';
      const near = template.cloneNode(true), far = template.cloneNode(true);
      near.id = 'preload-near'; far.id = 'preload-far';
      near.querySelector('code').textContent = 'flowchart LR\n  A[Prepared] --> B[Visible]';
      far.querySelector('code').textContent = 'flowchart LR\n  A[Far] --> B[Later]';
      document.querySelector('article').removeAttribute('data-defer-prose');
      prose.replaceChildren(spacer, near, gap, far, after);
      window.scrollTo(0, 0);
    });
    const near = page.locator('#preload-near'), far = page.locator('#preload-far');
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    assert.equal(await near.locator('iframe').count(), 0, 'distant diagram eagerly created an engine');
    assert.equal(await far.locator('iframe').count(), 0, 'far diagram eagerly created an engine');
    const before = await near.locator('.mermaid-viewport').boundingBox();
    await near.evaluate(node => window.scrollTo(0, node.getBoundingClientRect().top + scrollY - innerHeight - 600));
    await page.waitForFunction(() => document.querySelector('#preload-near').dataset.engine === 'ready');
    assert.equal(await near.getAttribute('data-state'), null, 'preloading rendered an off-screen diagram');
    assert.equal(await far.locator('iframe').count(), 0, 'preloading compiled distant diagrams too');
    const frame = near.locator('iframe');
    const instance = await frame.elementHandle();
    const content = frame.contentFrame();
    assert.equal(await frame.getAttribute('sandbox'), 'allow-scripts');
    assert.equal(await content.locator('svg').count(), 0, 'engine preload drew content before the render range');
    const engine = await content.locator('body').evaluate(() => {
      globalThis.preloadIdentity = 'same-engine';
      return { loaded: typeof globalThis.mermaid?.render === 'function', scripts: document.querySelectorAll('script[src^="blob:"]').length };
    });
    assert.deepEqual(engine, { loaded: true, scripts: 1 }, 'preload only downloaded bytes without executing the engine');
    const after = await near.locator('.mermaid-viewport').boundingBox();
    assert.equal(after.height, before.height, 'engine preload changed the reserved drawing height');
    assert.equal(after.width, before.width, 'engine preload changed the reserved drawing width');
    await near.scrollIntoViewIfNeeded();
    await page.waitForFunction(() => document.querySelector('#preload-near').dataset.state === 'ready');
    await content.locator('svg').first().waitFor();
    await page.evaluate(() => { document.documentElement.dataset.appearance = 'dark'; });
    await content.locator('body').evaluate(() => new Promise(resolve => {
      const ready = () => document.documentElement.style.colorScheme === 'dark';
      if (ready()) { resolve(); return; }
      const observer = new MutationObserver(() => { if (ready()) { observer.disconnect(); resolve(); } });
      observer.observe(document.documentElement, { attributes: true });
    }));
    await page.waitForFunction(() => document.querySelector('#preload-near').dataset.state === 'ready');
    assert.equal(await instance.evaluate(node => node === document.querySelector('#preload-near iframe')), true, 'theme change replaced the warm iframe');
    assert.equal(await content.locator('body').evaluate(() => globalThis.preloadIdentity), 'same-engine');
    assert.equal(await content.locator('script[src^="blob:"]').count(), 1, 'theme change executed another engine script');

    // A queued off-screen preload must be removable before the idle callback runs.
    await page.evaluate(() => {
      window.requestIdleCallback = () => 1;
      window.cancelIdleCallback = () => {};
    });
    await far.evaluate(node => window.scrollTo(0, node.getBoundingClientRect().top + scrollY - innerHeight - 600));
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    assert.equal(await far.locator('iframe').count(), 0);
    await far.evaluate(node => node.remove());
    await near.evaluate(node => node.remove());
    assert.equal(await instance.evaluate(node => node.isConnected), false, 'disconnect retained the warmed iframe');
    assert.deepEqual(errors, [], 'preload lifecycle raised browser errors');
    console.log('PASS Mermaid 屏外空闲执行引擎、远处不抢加载、预热不绘图/不改变占位、进入视口复用、主题复用与取消清理');
  } finally { await context.close(); }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { chromium } = await import('playwright');
  const browser = await chromium.launch({ headless: true });
  try { await testMermaidPreload(browser, process.env.SLORAY_BROWSER_URL); }
  finally { await browser.close(); }
}
