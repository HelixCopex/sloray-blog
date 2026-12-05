import assert from 'node:assert/strict';
import { writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { chromium } from 'playwright';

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
      // Chromium occasionally rasterizes a few partially covered glyph pixels
      // differently between navigations. Compare decoded pixels, not PNG bytes.
      const difference = await page.evaluate(async ([a, b]) => {
        const load = async encoded => {
          const image = new Image();
          image.src = `data:image/png;base64,${encoded}`;
          await image.decode();
          const canvas = document.createElement('canvas');
          canvas.width = image.naturalWidth; canvas.height = image.naturalHeight;
          const context = canvas.getContext('2d');
          context.drawImage(image, 0, 0);
          return context.getImageData(0, 0, canvas.width, canvas.height);
        };
        const [x, y] = await Promise.all([load(a), load(b)]);
        if (x.width !== y.width || x.height !== y.height) return Infinity;
        let changed = 0;
        for (let i = 0; i < x.data.length; i += 4) {
          if ([0, 1, 2].some(o => Math.abs(x.data[i + o] - y.data[i + o]) > 8)) changed++;
        }
        return changed;
      }, [expected.toString('base64'), actual.toString('base64')]);
      if (difference > 12 && process.env.SLORAY_SCREENSHOT_DIR) {
        for (const [name, png] of [['astro', expected], ['axum', actual]]) {
          await writeFile(resolve(process.env.SLORAY_SCREENSHOT_DIR, `home-${width}-${name}.png`), png);
        }
      }
      assert.ok(difference <= 12, `homepage differs at ${width}px (${difference} pixels)`);
      console.log(`PASS ${width}px native homepage screenshot after deferred widgets loaded`);
    } finally {
      await page.close();
    }
  }
} finally {
  await browser.close();
}
