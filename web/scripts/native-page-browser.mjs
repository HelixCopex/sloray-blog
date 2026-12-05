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
  const page = await browser.newPage();
  try {
    await page.route(`${astro}/native-embed`, async route => {
      await route.fulfill({ response: await route.fetch({ url: `${rust}/native-embed` }) });
    });
    const response = await page.goto(`${astro}/native-embed`);
    assert.equal(response?.status(), 200);
    const frameElement = page.locator('iframe[title="隔离示例"]');
    assert.equal(await frameElement.getAttribute('sandbox'), 'allow-scripts');
    const output = page.frameLocator('iframe[title="隔离示例"]').locator('output');
    await output.waitFor();
    await page.frameLocator('iframe[title="隔离示例"]').getByText('1', { exact: true }).waitFor();
    console.log('PASS native TypeScript is transpiled and runs in the sandboxed iframe');
  } finally {
    await page.close();
  }
} finally {
  await browser.close();
}
