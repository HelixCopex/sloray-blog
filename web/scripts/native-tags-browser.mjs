import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const [rustOrigin, astroOrigin] = process.argv.slice(2);
const browser = await chromium.launch();
try {
  for (const viewport of [{ width: 390, height: 844 }, { width: 1280, height: 800 }]) {
    const page = await browser.newPage({ viewport, reducedMotion: 'reduce' });
    try {
      const loaded = async () => {
        await page.locator('site-dock[data-ready=true]').waitFor({ state: 'attached' });
        await page.getByRole('heading', { name: '全部标签', exact: true }).waitFor();
        await page.evaluate(() => document.fonts.ready.then(() => undefined));
      };
      await page.goto(`${astroOrigin}/tags`);
      await loaded();
      const expected = await page.screenshot({ animations: 'disabled' });

      // Keep the public origin and static files identical, as the proxy will.
      await page.route(url => url.origin === astroOrigin && url.pathname === '/tags', async route => {
        const url = new URL(route.request().url());
        const response = await route.fetch({ url: `${rustOrigin}${url.pathname}${url.search}` });
        await route.fulfill({ response });
      });
      await page.reload();
      await loaded();
      const actual = await page.screenshot({ animations: 'disabled' });
      assert.ok(actual.equals(expected), `tag directory screenshots differ at ${viewport.width}px`);

      await page.goto(`${astroOrigin}/`);
      await page.locator('site-dock[data-ready=true]').waitFor({ state: 'attached' });
      await page.evaluate(() => {
        window.__testNativeDock = document.querySelector('site-dock');
        const anchor = document.createElement('a');
        anchor.href = '/tags';
        anchor.textContent = '查看迁移标签目录';
        document.querySelector('main').prepend(anchor);
      });
      await page.getByRole('link', { name: '查看迁移标签目录' }).click();
      await page.waitForURL(`${astroOrigin}/tags`);
      await loaded();
      assert.equal(await page.evaluate(() => window.__testNativeDock === document.querySelector('site-dock')), true);
      await page.goBack();
      await page.waitForURL(`${astroOrigin}/`);
      console.log(`PASS ${viewport.width}px tag directory screenshots and cross-renderer navigation`);
    } finally {
      await page.close();
    }
  }
} finally {
  await browser.close();
}
