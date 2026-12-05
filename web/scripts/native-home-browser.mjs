import assert from 'node:assert/strict';
import { chromium } from 'playwright';
import { assertScreenshotParity } from './native-screenshot.mjs';

const [rust, astro] = process.argv.slice(2);
const browser = await chromium.launch();
try {
  for (const width of [390, 1280]) {
    const page = await browser.newPage({ viewport: { width, height: 900 }, reducedMotion: 'reduce' });
    try {
      async function render() {
        assert.equal((await page.goto(`${astro}/`))?.status(), 200);
        await page.locator('.home-masthead').waitFor();
        await page.locator('.post-card-inner').first().waitFor();
        await page.locator('widget-card [data-kind=messages][data-widget-loaded=true]').waitFor({ state: 'attached' });
        await page.locator('[data-page-loader]').waitFor({ state: 'hidden' });
        await page.evaluate(() => document.fonts.ready.then(() => undefined));
        return page.screenshot({ animations: 'disabled' });
      }
      const expected = await render();
      await page.route(url => url.origin === astro && (url.pathname === '/' || url.pathname === '/fragments/widgets'), async route => {
        const url = new URL(route.request().url());
        await route.fulfill({ response: await route.fetch({ url: `${rust}${url.pathname}${url.search}` }) });
      });
      const actual = await render();
      await assertScreenshotParity(page, { name: 'home', width, expected, actual });
      console.log(`PASS ${width}px native homepage screenshot after deferred widgets loaded`);
    } finally {
      await page.close();
    }
  }
} finally {
  await browser.close();
}
