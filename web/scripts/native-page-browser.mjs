import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const [rust, astro] = process.argv.slice(2);
const pathname = '/native-page';
const browser = await chromium.launch();
try {
  for (const width of [390, 1280]) {
    const context = await browser.newContext({ viewport: { width, height: 900 }, reducedMotion: 'reduce', javaScriptEnabled: false });
    try {
      const page = await context.newPage();
      async function render() {
        assert.equal((await page.goto(astro + pathname))?.status(), 200);
        await page.getByRole('heading', { name: '独立页迁移', exact: true }).waitFor();
        const friend = page.getByRole('link', { name: /测试 & 友站/ });
        assert.equal(await friend.getAttribute('href'), 'https://example.net/');
        assert.equal(await page.locator('friend-application fieldset').evaluate(node => node.disabled), true);
        await page.evaluate(() => document.fonts.ready.then(() => undefined));
        return page.screenshot({ animations: 'disabled', fullPage: true });
      }
      const before = await render();
      await page.route(astro + pathname, async route => {
        await route.fulfill({ response: await route.fetch({ url: rust + pathname }) });
      });
      const after = await render();
      assert.ok(before.equals(after), `standalone page differs at ${width}px`);
      console.log(`PASS ${width}px native standalone page screenshot and no-JS form state`);
    } finally {
      await context.close();
    }
  }
} finally {
  await browser.close();
}
