import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const [api, astro, postId] = process.argv.slice(2);
const path = `/admin/posts/${postId}`;
const browser = await chromium.launch();
try {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, reducedMotion: 'reduce' });
  await context.addCookies([{ name: 'sloray_session', value: process.env.SLORAY_BROWSER_SESSION, url: astro, httpOnly: true }]);
  const page = await context.newPage();
  await page.route(astro + path, async route => {
    await route.fulfill({ response: await route.fetch({ url: api + path }) });
  });
  await page.route(`${astro}/api/v1/**`, async route => {
    const url = new URL(route.request().url());
    await route.fulfill({ response: await route.fetch({ url: `${api}${url.pathname}${url.search}` }) });
  });
  await page.route(`${astro}/admin/preview`, async route => {
    await route.fulfill({ response: await route.fetch({ url: `${api}/admin/preview` }) });
  });
  assert.equal((await page.goto(astro + path))?.status(), 200);
  await page.locator('revision-history[data-ready=true]').waitFor();
  const editor = page.locator('#editor');
  const body = editor.locator('#body');
  const preview = page.locator('[data-markdown-preview]');
  assert.equal(await body.inputValue(), '新版本');
  await preview.getByText('新版本', { exact: true }).waitFor({ state: 'attached' });
  const version = await editor.getAttribute('data-version');
  const revisions = page.locator('[data-revision-id]');
  assert.equal(await revisions.count(), 5);
  await revisions.last().locator('[data-revision-restore]').click();
  assert.notEqual(await body.inputValue(), '新版本');
  assert.equal(await editor.getAttribute('data-version'), version);
  await page.locator('[data-revision-undo]').click();
  assert.equal(await body.inputValue(), '新版本');
  await body.fill('**原生壳保存测试**');
  await preview.getByText('原生壳保存测试', { exact: true }).waitFor({ state: 'attached' });
  await page.getByRole('button', { name: '保存草稿', exact: true }).click();
  await page.waitForFunction(oldVersion => Number(document.querySelector('#editor').dataset.version) === Number(oldVersion) + 1, version);
  assert.equal(await body.inputValue(), '**原生壳保存测试**');
  console.log('PASS native editor preview, revision restore and undo, and authenticated save');
} finally {
  await browser.close();
}
