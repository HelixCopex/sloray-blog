import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const [api, astro, edit] = process.argv.slice(2);
const browser = await chromium.launch();
try {
  const context = await browser.newContext({ viewport: { width: 1280, height: 844 }, reducedMotion: 'reduce' });
  await context.addCookies([{ name: 'sloray_session', value: process.env.SLORAY_BROWSER_SESSION, url: astro, httpOnly: true }]);
  await context.route(url => url.origin === astro && (url.pathname.startsWith('/api/v1/') ||
    ['/admin/pages/new', edit, '/admin/preview', '/admin/pages/preview'].includes(url.pathname)), async route => {
    const url = new URL(route.request().url());
    await route.fulfill({ response: await route.fetch({ url: `${api}${url.pathname}${url.search}` }) });
  });
  const page = await context.newPage();
  assert.equal((await page.goto(astro + '/admin/pages/new'))?.status(), 200);
  await page.locator('#editor[data-bound=true]').waitFor();
  assert.equal(await page.locator('[data-collection=blocks] > [data-kind=body]').count(), 1);
  assert.equal((await page.goto(astro + edit))?.status(), 200);
  const editor = page.locator('#editor[data-bound=true]');
  const list = page.locator('[data-collection=blocks]');
  await editor.waitFor();
  assert.deepEqual(await list.locator(':scope > [data-kind]').evaluateAll(items => items.map(item => item.dataset.kind)),
    ['links', 'body', 'markdown', 'action', 'applications', 'embed']);
  assert.equal(await editor.locator('[name=dock_icon]:checked').inputValue(), 'school');
  await editor.locator('#title').fill('更新后的独立页面');
  await list.locator('[data-kind=links]').getByLabel('分组名称').fill('更新后的分组');
  await page.locator('[data-add-block=markdown]').click();
  await list.getByLabel('Markdown 内容').last().fill('新增区块');
  const [preview] = await Promise.all([
    context.waitForEvent('page'),
    page.getByRole('button', { name: '预览整页', exact: true }).click(),
  ]);
  await preview.getByRole('heading', { name: '更新后的独立页面', exact: true }).waitFor();
  await preview.getByText('新增区块', { exact: true }).waitFor();
  const iframe = preview.locator('iframe[title="样例组件"]');
  assert.equal(await iframe.getAttribute('sandbox'), 'allow-scripts');
  await preview.frameLocator('iframe[title="样例组件"]').getByText('示例', { exact: true }).waitFor();
  await preview.getByText('填写申请', { exact: true }).click();
  assert.ok(await preview.getByRole('button', { name: '提交申请', exact: true }).isDisabled());
  await preview.close();
  assert.equal(await editor.getAttribute('data-version'), '1');
  await page.keyboard.press('Control+s');
  await page.locator('#editor[data-version="2"]:not([data-busy])').waitFor();
  await page.reload();
  await editor.waitFor();
  assert.equal(await editor.locator('#title').inputValue(), '更新后的独立页面');
  assert.equal(await list.getByLabel('Markdown 内容').last().inputValue(), '新增区块');
  await editor.locator('[data-page-history] summary').click();
  await editor.getByRole('button', { name: '载入版本 1' }).waitFor();
  console.log('PASS native page composition, save/reload and revision loading');
} finally {
  await browser.close();
}
