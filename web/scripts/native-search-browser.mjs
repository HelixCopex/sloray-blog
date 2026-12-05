import assert from 'node:assert/strict';
import { chromium } from 'playwright';
import { assertScreenshotParity } from './native-screenshot.mjs';

const [rustOrigin, astroOrigin] = process.argv.slice(2);
const browser = await chromium.launch();
try {
  for (const width of [390, 1280]) {
    const page = await browser.newPage({ viewport: { width, height: 844 }, reducedMotion: 'reduce', javaScriptEnabled: width !== 390 });
    try {
      const searchUrl = `${astroOrigin}/search?q=${encodeURIComponent('Rust 潮汐')}`;
      const inspect = async () => {
        await page.getByRole('searchbox', { name: '关键词', exact: true }).waitFor();
        await page.locator('.search-results article').first().waitFor();
        await page.evaluate(() => document.fonts.ready.then(() => undefined));
        assert.equal(await page.locator('#search-q').inputValue(), 'Rust 潮汐');
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);
      };
      await page.goto(searchUrl);
      await inspect();
      const expected = await page.screenshot({ animations: 'disabled' });
      await page.route(url => url.origin === astroOrigin && url.pathname === '/search', async route => {
        const url = new URL(route.request().url());
        const response = await route.fetch({ url: `${rustOrigin}${url.pathname}${url.search}` });
        await route.fulfill({ response });
      });
      await page.reload();
      await inspect();
      const actual = await page.screenshot({ animations: 'disabled' });
      await assertScreenshotParity(page, { name: 'search', width, expected, actual });
      const disclosure = page.locator('.ranking-help');
      await disclosure.locator('summary').press('Enter');
      assert.ok(await disclosure.evaluate(node => node.open));
      if (width === 390) {
        await page.locator('#search-q').fill('signal');
        await page.locator('#search-q').press('Enter');
        await page.waitForURL(`${astroOrigin}/search?q=signal`);
        assert.equal(await page.locator('#search-q').inputValue(), 'signal');
      }
      console.log(`PASS ${width}px search screenshot and disclosure parity`);
    } finally {
      await page.close();
    }
  }
} finally {
  await browser.close();
}
