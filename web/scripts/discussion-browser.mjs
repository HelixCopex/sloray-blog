import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const origin = process.env.SLORAY_BROWSER_URL;
const browser = await chromium.launch({ headless: true });
try {
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    reducedMotion: 'reduce',
  });
  const page = await context.newPage();
  const external = [];
  page.on('request', (r) => {
    if (r.url().startsWith('https://image.invalid')) external.push(r.url());
  });
  await page.goto(origin + '/posts/browser-seed');
  const comments = page.locator('.discussion > ul > li');
  assert.equal(await comments.count(), 2);
  assert.equal(await comments.locator('.comment-avatar [role=img][aria-label*="邮箱所有者"]').count(), 1);
  assert.equal(await comments.locator('.comment-markdown strong').count(), 2);
  assert.equal(
    await comments
      .locator('.comment-markdown img, .comment-markdown svg, .comment-markdown script')
      .count(),
    0,
  );
  assert.equal(await comments.locator('a[href^="javascript:"]').count(), 0);
  assert.deepEqual(external, []);
  const root = (await comments.first().getAttribute('id')).slice(8);
  const quote = comments.first().getByRole('button', { name: '引用', exact: true });
  await quote.click();
  const dialog = page.locator('[data-comment-dialog]');
  await dialog
    .locator(
      '[data-captcha] [role=checkbox], [data-captcha] input[type=checkbox], [data-captcha] button',
    )
    .first()
    .waitFor({ timeout: 10000 });
  await dialog.locator('[data-quote-picker]').selectOption({ index: 1 });
  assert.equal(await dialog.locator('[data-remove-quote]').count(), 2);
  const text = dialog.locator('textarea');
  await text.fill('前后');
  await text.evaluate((n) => n.setSelectionRange(1, 1));
  await dialog.getByText('颜文字', { exact: true }).click();
  await dialog.getByRole('button', { name: '围观 |∀ﾟ)' }).click();
  assert.equal(await text.inputValue(), '前|∀ﾟ)后');
  await dialog.getByRole('button', { name: '关闭评论', exact: true }).click();
  await context.addCookies([
    {
      name: 'sloray_reader',
      value: process.env.SLORAY_TEST_COMMENT_READER,
      url: origin,
      httpOnly: true,
      sameSite: 'Lax',
    },
  ]);
  await page.getByRole('button', { name: '评论', exact: true }).click();
  await dialog.locator('#verified-email').selectOption('123456@qq.com');
  assert.equal(await text.inputValue(), '前|∀ﾟ)后');
  await dialog.getByRole('button', { name: '提交评论', exact: true }).click();
  await page.getByText('评论已提交，审核通过后显示。', { exact: true }).waitFor();
  await dialog.waitFor({ state: 'hidden' });
  await comments.first().getByRole('link', { name: '只看此串' }).click();
  await page.waitForURL((url) => url.searchParams.get('thread') === root);
  assert.equal(new URL(page.url()).searchParams.get('thread'), root);
  assert.equal(await comments.count(), 1);
  assert.deepEqual(external, []);
  console.log(
    'PASS mobile SSR Markdown, no image requests, cross-thread quote cards, kaomoji caret, preserved draft, GitHub email selection, single-thread navigation',
  );
} finally {
  await browser.close();
}
