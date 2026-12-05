import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { chromium } from 'playwright';

const [rustOrigin, astroOrigin, client] = process.argv.slice(2);
const browser = await chromium.launch();
try {
  for (const viewport of [{ width: 390, height: 844 }, { width: 1280, height: 800 }]) {
    const context = await browser.newContext({ viewport, reducedMotion: 'reduce' });
    try {
      // The native listener supplies HTML only, as it would behind OpenResty.
      // Serve its verified build resources from the same client tree as Astro.
      await context.route(`${rustOrigin}/_astro/**`, async route => {
        const name = new URL(route.request().url()).pathname.slice('/_astro/'.length);
        assert.match(name, /^[a-zA-Z0-9_.-]+\.[a-zA-Z0-9]+$/);
        await route.fulfill({ path: resolve(client, '_astro', name) });
      });
      const screenshots = [];
      for (const origin of [rustOrigin, astroOrigin]) {
        const page = await context.newPage();
        const response = await page.goto(`${origin}/missing/native-404`);
        assert.equal(response?.status(), 404);
        await page.getByRole('heading', { name: '页面不存在' }).waitFor();
        await page.waitForFunction(() => getComputedStyle(document.querySelector('.not-found')).display === 'flex');
        await page.evaluate(() => document.fonts.ready.then(() => undefined));
        assert.equal(await page.getByRole('link', { name: '返回首页' }).getAttribute('href'), '/');
        screenshots.push(await page.screenshot({ animations: 'disabled' }));
        await page.close();
      }
      assert.ok(screenshots[0].equals(screenshots[1]), `404 screenshots differ at ${viewport.width}px`);
      console.log(`PASS ${viewport.width}px Rust and Astro 404 screenshots are pixel-identical`);
    } finally {
      await context.close();
    }
  }
} finally {
  await browser.close();
}
