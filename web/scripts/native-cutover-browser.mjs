import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const [origin, id] = process.argv.slice(2);
const browser = await chromium.launch();
try {
  const context = await browser.newContext({ ignoreHTTPSErrors: true, reducedMotion: 'reduce' });
  const token = process.env.SLORAY_BROWSER_SESSION;
  assert.match(token, /^[a-f0-9]{64}$/);
  await context.addCookies([{ name: 'sloray_session', value: token, url: origin, httpOnly: true, secure: true }]);
  const page = await context.newPage();
  const resources = [];
  page.on('response', response => {
    const url = new URL(response.url());
    if (url.origin === origin && url.pathname.startsWith('/_astro/')) resources.push(response.status());
  });
  assert.equal((await page.goto(`${origin}/admin/posts/${id}`))?.status(), 200);
  await page.locator('#editor[data-bound=true]').waitFor();
  assert.ok(resources.length > 2 && resources.every(status => status === 200 || status === 304));
  const text = '同一发布包的实时预览';
  await page.locator('#body').fill(`**${text}**`);
  await page.locator('[data-markdown-preview] strong').getByText(text, { exact: true }).waitFor({ state: 'attached' });
  page.once('dialog', dialog => dialog.accept());
  const response = await page.goto(`${origin}/posts/signed-cutover`);
  assert.equal(response?.status(), 200);
  await page.getByText('跨模式存续', { exact: true }).waitFor();
  console.log('PASS Chromium loads signed-package static assets and uses Axum live preview through HTTPS');
} finally {
  await browser.close();
}
