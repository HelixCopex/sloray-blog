import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const [rustOrigin, astroOrigin] = process.argv.slice(2);
const url = `${astroOrigin}/posts/render-old`;
const browser = await chromium.launch();
try {
  for (const width of [390, 1280]) {
    const page = await browser.newPage({ viewport: { width, height: 844 }, reducedMotion: 'reduce', javaScriptEnabled: false });
    try {
      const screenshot = async () => {
        const response = await page.goto(url);
        assert.equal(response?.status(), 200);
        await page.getByRole('heading', { name: 'RenderOldTitle', exact: true }).waitFor();
        await page.locator('.prose').getByText('old-body', { exact: true }).waitFor();
        await page.getByRole('region', { name: '读者讨论', exact: true }).getByText('old-comment', { exact: true }).waitFor();
        await page.evaluate(() => document.fonts.ready.then(() => undefined));
        return page.screenshot({ animations: 'disabled' });
      };
      const expected = await screenshot();
      await page.route(url, async route => {
        const response = await route.fetch({ url: `${rustOrigin}/posts/render-old` });
        await route.fulfill({ response });
      });
      const actual = await screenshot();
      assert.ok(actual.equals(expected), `article screenshot differs at ${width}px`);
      console.log(`PASS ${width}px native article and discussion screenshots without JavaScript`);
    } finally {
      await page.close();
    }
  }
  const page = await browser.newPage({ viewport: { width: 1280, height: 844 }, reducedMotion: 'reduce' });
  try {
    await page.route(target => target.origin === astroOrigin &&
      (target.pathname === '/posts/render-old' || target.pathname.startsWith('/api/v1/')), async route => {
      const target = new URL(route.request().url());
      const response = await route.fetch({ url: `${rustOrigin}${target.pathname}${target.search}` });
      await route.fulfill({ response });
    });
    assert.equal((await page.goto(url))?.status(), 200);
    const toc = page.getByRole('navigation', { name: '章节', exact: true });
    await toc.getByRole('link', { name: 'OldHeading' }).waitFor();
    await toc.getByRole('link', { name: 'OldHeading' }).click();
    await page.waitForURL(target => target.hash.length > 1);
    await page.getByRole('region', { name: '读者讨论', exact: true }).getByRole('button', { name: '引用' }).click();
    const dialog = page.locator('dialog[data-comment-dialog][open]');
    await dialog.waitFor({ state: 'visible' });
    await dialog.locator('textarea[name=body_md]').focus();
    await page.keyboard.press('Escape');
    await dialog.waitFor({ state: 'detached' });
    console.log('PASS native article TOC navigation and keyboard dismissal of the quote composer');
  } finally {
    await page.close();
  }
} finally {
  await browser.close();
}
