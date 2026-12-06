import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const [primaryOrigin, replicaOrigin] = process.argv.slice(2);
const browser = await chromium.launch();
try {
  for (const viewport of [{ width: 390, height: 844 }, { width: 1280, height: 800 }]) {
    const context = await browser.newContext({ viewport, reducedMotion: 'reduce' });
    try {
      const screenshots = [];
      for (const origin of [primaryOrigin, replicaOrigin]) {
        const page = await context.newPage();
        const assetStatuses = [];
        page.on('response', item => { if (item.url().startsWith(`${origin}/_astro/`)) assetStatuses.push(item.status()); });
        const response = await page.goto(`${origin}/missing/native-404`);
        assert.equal(response?.status(), 404);
        await page.getByRole('heading', { name: '页面不存在' }).waitFor();
        await page.waitForFunction(() => getComputedStyle(document.querySelector('.not-found')).display === 'flex');
        await page.evaluate(() => document.fonts.ready.then(() => undefined));
        assert.ok(assetStatuses.length && assetStatuses.every(code => code === 200 || code === 304));
        assert.equal(await page.getByRole('link', { name: '返回首页' }).getAttribute('href'), '/');
        screenshots.push(await page.screenshot({ animations: 'disabled' }));
        await page.close();
      }
      assert.ok(screenshots[0].equals(screenshots[1]), `404 screenshots differ at ${viewport.width}px`);
      console.log(`PASS ${viewport.width}px 404 and same-origin assets agree on both Axum instances`);
    } finally {
      await context.close();
    }
  }
} finally {
  await browser.close();
}
