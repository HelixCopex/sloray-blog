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
  const readerBadge = comments.getByRole('img', {name: /邮箱所有者/});
  assert.equal(await readerBadge.count(), 1);
  async function checkBadge(badge) {
    await badge.waitFor();
    assert.equal(await badge.locator('svg use').getAttribute('href'), '#mi-check');
    const aligned = await badge.evaluate(node => {
      const name = node.previousElementSibling;
      const avatar = node.closest('.comment-identity').querySelector('.comment-avatar');
      const mark = node.getBoundingClientRect(), text = name.getBoundingClientRect();
      return name.tagName === 'STRONG' && avatar.getBoundingClientRect().right <= text.left &&
        text.right <= mark.left && Math.min(text.bottom,mark.bottom) > Math.max(text.top,mark.top);
    });
    assert.ok(aligned, 'check must sit beside the nickname, clear of the avatar');
  }
  await checkBadge(readerBadge);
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
  await dialog.locator('form[data-identity=guest]').waitFor();
  assert.equal(await dialog.getByRole('checkbox').count(), 0);
  await dialog.locator('#guest-name').fill('读者');
  await dialog.locator('#guest-email').fill('guest@example.com');
  await dialog.locator('textarea').fill('自动验证回归');
  const evaluation = page.waitForResponse(r => r.url().endsWith('/comment-captcha/api/score'));
  await dialog.getByRole('button', {name:'提交评论', exact:true}).click();
  const scored = await evaluation;
  assert.equal(scored.status(), 200);
  assert.equal((await scored.json()).success, false, 'headless submission should be refused');
  await page.getByText(/自动验证未通过/).waitFor();
  assert.equal(await dialog.locator('textarea').inputValue(), '自动验证回归');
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
  // A real local account must win even when the browser still has a reader session.
  await page.goto(origin + '/login');
  await page.locator('[name=email]').fill('admin@example.com');
  await page.locator('[name=password]').fill('a-test-only-password');
  await page.locator('button[type=submit]').click();
  await page.waitForURL('**/admin/posts');
  await page.goto(origin + '/posts/browser-seed');
  const challengeRequests = [];
  page.on('request', r => { if (r.url().includes('/comment-captcha/') || r.url().includes('/vendor/fcaptcha/')) challengeRequests.push(r.url()); });
  await page.getByRole('button', {name:'评论',exact:true}).click();
  await dialog.locator('form[data-identity=site]').waitFor();
  assert.equal(await dialog.locator('#guest-name').isVisible(), false);
  assert.equal(await dialog.locator('[data-site-email]').textContent(),'admin@example.com');
  await dialog.locator('textarea').fill('站长直接发布的评论');
  await dialog.getByRole('button',{name:'提交评论',exact:true}).click();
  await checkBadge(page.locator('.discussion li').filter({hasText:'站长直接发布的评论'}).getByRole('img',{name:'站长',exact:true}));
  assert.deepEqual(challengeRequests, []);
  console.log('PASS silent guest check, retained rejected draft, authenticated owner publish, visible blue owner badge, zero verification requests');
  console.log(
    'PASS mobile SSR Markdown, no image requests, cross-thread quote cards, kaomoji caret, preserved draft, GitHub email selection, single-thread navigation',
  );
} finally {
  await browser.close();
}
