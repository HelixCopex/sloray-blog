import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const [rust, astro] = process.argv.slice(2);
const browser = await chromium.launch();
try {
  for (const width of [390, 1280]) {
    const context = await browser.newContext({ viewport: { width, height: 844 }, reducedMotion: 'reduce' });
    try {
      const session = process.env.SLORAY_BROWSER_SESSION;
      assert.match(session, /^[a-f0-9]{64}$/);
      await context.addCookies([{ name: 'sloray_session', value: session, url: astro, httpOnly: true }]);
      const page = await context.newPage();
      const posts = `${astro}/admin/posts`;
      async function render() {
        assert.equal((await page.goto(posts))?.status(), 200);
        await page.getByRole('heading', { name: '文章管理', exact: true }).waitFor();
        await page.getByRole('link', { name: '新建文章', exact: true }).waitFor();
        await page.locator('.admin-account [data-bound=true]').waitFor();
        await page.locator('[data-page-loader]').waitFor({ state: 'hidden' });
        await page.evaluate(() => document.fonts.ready.then(() => undefined));
        return page.screenshot({ animations: 'disabled' });
      }
      const expected = await render();
      await page.route(url => url.origin === astro && ['/admin/posts', '/admin/themes', '/admin/themes/workbench', '/admin/media', '/api/v1/admin/media/library'].includes(url.pathname), async route => {
        const url = new URL(route.request().url());
        const upstream = await route.fetch({ url: `${rust}${url.pathname}${url.search}` });
        await route.fulfill({ response: upstream });
      });
      const actual = await render();
      assert.ok(actual.equals(expected), `admin post list differs at ${width}px`);
      const nav = page.getByRole('navigation', { name: '后台导航', exact: true });
      await page.evaluate(() => { window.__nativeAdminTabs = document.querySelector('.admin-bar'); });
      await nav.getByRole('link', { name: '主题', exact: true }).click();
      await page.getByRole('heading', { name: '主题', exact: true }).waitFor();
      await page.locator('theme-workbench[data-bound=true]').waitFor();
      assert.equal(await page.evaluate(() => window.__nativeAdminTabs === document.querySelector('.admin-bar')), true);
      const library = page.waitForResponse(response => new URL(response.url()).pathname === '/api/v1/admin/media/library');
      await nav.getByRole('link', { name: '媒体', exact: true }).click();
      await page.getByRole('heading', { name: '媒体管理', exact: true }).waitFor();
      await page.locator('[data-media-picker][data-bound=true]').waitFor();
      assert.equal((await library).status(), 200);
      assert.equal(await page.evaluate(() => window.__nativeAdminTabs === document.querySelector('.admin-bar')), true);
      await nav.getByRole('link', { name: '文章', exact: true }).click();
      await page.getByRole('heading', { name: '文章管理', exact: true }).waitFor();
      assert.equal(await page.evaluate(() => window.__nativeAdminTabs === document.querySelector('.admin-bar')), true);
      console.log(`PASS ${width}px native admin screenshot and persisted tab navigation`);
    } finally {
      await context.close();
    }
  }
} finally {
  await browser.close();
}
