import assert from 'node:assert/strict';
import { chromium } from 'playwright';
import axe from 'axe-core';
import { checkGuestVerification } from './comment-verification-browser.mjs';
import { checkCommentTools } from './comment-tools-browser.mjs';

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
    // 精确比较解析后的主机名，避免 https://image.invalid.example 之类的子串误判。
    let host;
    try {
      host = new URL(r.url()).hostname;
    } catch {
      return;
    }
    if (host === 'image.invalid') external.push(r.url());
  });
  await page.goto(origin + '/posts/browser-seed');
  const comments = page.getByRole('region', { name: '读者讨论' }).getByRole('article');
  assert.equal(await comments.count(), 2);
  assert.deepEqual(await comments.evaluateAll(rows => rows.map(row => getComputedStyle(row).borderBlockStartWidth)), ['0px', '1px']);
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
  const homepage = 'https://visitor.example/notes';
  await context.route(homepage, route => route.fulfill({ contentType: 'text/plain', body: 'Website fixture' }));
  const avatar = comments.getByRole('link', { name: '访问测试读者的个人网站' });
  assert.equal(await avatar.locator('img').count(), 0);
  assert.equal(await avatar.innerText(), '测');
  assert.equal(await avatar.getAttribute('href'), homepage);
  assert.equal(await avatar.getAttribute('rel'), 'ugc nofollow noopener noreferrer');
  assert.equal(await comments.locator('span.comment-avatar').count(), 1);
  const [websiteTab] = await Promise.all([page.waitForEvent('popup'), avatar.click()]);
  await websiteTab.waitForURL(homepage);
  assert.equal(await websiteTab.evaluate(() => Boolean(window.opener)), false);
  await websiteTab.close();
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
  const submitGuest = dialog.getByRole('button', {name: '提交审核', exact: true});
  await submitGuest.click();
  await dialog.getByText('请填写昵称。', { exact: true }).waitFor();
  assert.equal(await dialog.locator('#guest-name:focus[aria-invalid="true"]').count(), 1);
  await dialog.locator('#guest-name').fill('读者');
  await dialog.locator('#guest-email').fill('guest@example.com');
  const website = dialog.getByLabel('个人网站（选填，公开）');
  await website.fill('https://reader:password@example.com');
  await submitGuest.click();
  assert.equal(await website.getAttribute('aria-invalid'), 'true');
  await website.fill('https://reader.example/about');
  await submitGuest.click();
  assert.equal(await dialog.locator('textarea:focus[aria-invalid="true"]').count(), 1);
  await dialog.locator('textarea').fill('自动验证回归');
  const evaluation = page.waitForResponse(r => r.url().endsWith('/comment-captcha/api/score'));
  await submitGuest.click();
  const scored = await evaluation;
  assert.equal(scored.status(), 200);
  assert.equal((await scored.json()).success, false, 'headless submission should be refused');
  await page.getByText(/自动验证未通过/).waitFor();
  assert.equal(await dialog.getByRole('checkbox').count(), 0);
  assert.equal(await dialog.locator('textarea').inputValue(), '自动验证回归');
  const quoteTrigger = dialog.locator('#comment-quote-trigger');
  const menu = dialog.getByRole('menu', { name: '引用本页评论' });
  await quoteTrigger.focus();
  await page.keyboard.press('ArrowDown');
  await menu.getByRole('menuitemcheckbox', { checked: true }).waitFor();
  await page.waitForFunction(() => document.activeElement.matches('.quote-option'));
  assert.equal(await menu.getByRole('menuitemcheckbox').count(), 2);
  const menuText = await menu.innerText();
  assert.ok(menuText.includes('替代文本') && !menuText.includes('!['), 'menu excerpts use rendered text');
  await page.keyboard.press('End');
  assert.equal(await menu.locator('button:last-child:focus').count(), 1);
  await page.keyboard.press('Escape');
  assert.equal(await menu.isVisible(), false);
  assert.equal(await quoteTrigger.evaluate(n => n === document.activeElement), true);
  await quoteTrigger.click();
  await menu.getByRole('menuitemcheckbox', { checked: false }).click();
  assert.equal(await menu.isVisible(), false);
  const chip = dialog.locator('[data-remove-quote]').last();
  await chip.click();
  assert.equal(await dialog.locator('[data-remove-quote]').count(), 1);
  await quoteTrigger.click();
  await menu.getByRole('menuitemcheckbox', { checked: false }).click();
  assert.equal(await dialog.locator('[data-remove-quote]').count(), 2);
  const text = dialog.locator('textarea');
  await text.fill('前后');
  await text.evaluate((n) => n.setSelectionRange(1, 1));
  await dialog.getByRole('button', { name: '颜文字', exact: true }).click();
  await dialog.getByRole('button', { name: '围观 |∀ﾟ)' }).click();
  assert.equal(await text.inputValue(), '前|∀ﾟ)后');
  await dialog.getByRole('button', { name: '关闭评论', exact: true }).click();
  await dialog.waitFor({ state: 'hidden' });
  await page.getByRole('button', { name: '评论', exact: true }).click();
  assert.equal(await website.inputValue(), 'https://reader.example/about');
  // Exercise the real draft save/reload while keeping the identity provider local.
  await page.route('**/api/v1/comment-auth/github?*', async route => {
    await context.addCookies([{
      name: 'sloray_reader',
      value: process.env.SLORAY_TEST_COMMENT_READER,
      url: origin,
      httpOnly: true,
      sameSite: 'Lax',
    }]);
    await route.fulfill({status: 303, headers: {location: origin + '/posts/browser-seed'}});
  });
  await dialog.getByRole('button', { name: '通过 GitHub 验证邮箱' }).click();
  await dialog.locator('form[data-identity=reader]').waitFor();
  await dialog.locator('#verified-email').selectOption('123456@qq.com');
  assert.equal(await website.inputValue(), '', 'OAuth 往返不再持久化个人网站');
  assert.equal(await text.inputValue(), '前|∀ﾟ)后');
  // 昵称、邮箱与网址按用户确认不再持久化；为继续验证旧服务拒绝带网址的评论，这里重新填写网址。
  await website.fill('https://reader.example/about');
  const commentEndpoint = '**/api/v1/posts/browser-seed/comments';
  const oldApi = route => route.fulfill({ status: 422, contentType: 'text/plain', body: 'Missing field body_md' });
  await page.route(commentEndpoint, oldApi);
  await submitGuest.click();
  await page.getByText(/当前服务未接受带个人网站的评论/).waitFor();
  assert.equal(await website.inputValue(), 'https://reader.example/about');
  assert.equal(await text.inputValue(), '前|∀ﾟ)后');
  await page.unroute(commentEndpoint, oldApi);
  await submitGuest.click();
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
  assert.equal(await website.isVisible(), false);
  assert.equal(await dialog.locator('[data-site-role]').textContent(), '站长');
  assert.ok(!(await dialog.innerText()).includes('admin@example.com'));
  await page.addScriptTag({ content: axe.source });
  for (const [width, height, colorScheme] of [[320, 568, 'light'], [1280, 800, 'dark']]) {
    await page.setViewportSize({ width, height });
    await page.emulateMedia({ colorScheme });
    await quoteTrigger.click();
    const bounds = await menu.boundingBox();
    const anchor = await quoteTrigger.boundingBox();
    assert.ok(bounds && anchor && (Math.abs(bounds.y - anchor.y - anchor.height) < 6 ||
      Math.abs(anchor.y - bounds.y - bounds.height) < 6), 'popover aligns with its trigger on click');
    assert.equal(await menu.locator('button:focus').count(), 1);
    assert.ok(bounds && bounds.x >= 0 && bounds.y >= 0 && bounds.x + bounds.width <= width && bounds.y + bounds.height <= height);
    const violations = await page.evaluate(async () => (await window.axe.run(document.querySelector('[data-comment-dialog]'), {
      runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa'] },
    })).violations.map(v => ({ id: v.id, targets: v.nodes.map(n => n.target) })));
    assert.deepEqual(violations, []);
    await page.keyboard.press('Escape');
  }
  await dialog.locator('textarea').fill('站长直接发布的评论');
  await dialog.getByRole('button',{name:'发布',exact:true}).click();
  await checkBadge(comments.filter({hasText:'站长直接发布的评论'}).getByRole('img',{name:'站长',exact:true}));
  assert.deepEqual(challengeRequests, []);
  await page.goto(origin + '/admin/comments?status=pending');
  assert.equal(await page.locator('action-dialogs').count(), 0);
  const queue = page.locator('[data-moderation]');
  const held = queue.locator('li[data-id]').filter({hasText:'前|∀ﾟ)后'});
  await held.getByText(/已转人工审核/).waitFor();
  await held.getByText('个人网站 https://reader.example/about', {exact:true}).waitFor();
  assert.equal(await held.getByRole('button', {name:'移回待审核'}).count(), 0);
  await held.getByRole('button', {name:'通过',exact:true}).click();
  await page.getByText('没有待审核的评论').waitFor();
  await page.getByRole('link', {name:'已通过',exact:true}).click();
  await held.getByRole('button', {name:'移回待审核'}).waitFor();
  await page.getByRole('link', {name:'自动审核规则'}).click();
  const policyForm = page.locator('[data-policy-form][data-bound=true]');
  await policyForm.waitFor();
  for (const width of [320, 1280]) {
    await page.setViewportSize({width, height:800});
    const overflow = await policyForm.evaluate(n => n.getBoundingClientRect().right > document.documentElement.clientWidth);
    assert.equal(overflow, false, 'policy fits narrow and wide viewports');
    await page.addScriptTag({content:axe.source});
    const violations = await page.evaluate(async () => (await window.axe.run(document.querySelector('main'), {
      runOnly: {type:'tag',values:['wcag2a','wcag2aa','wcag21aa']},
    })).violations.map(v => ({id:v.id, targets:v.nodes.map(n=>n.target)})));
    assert.deepEqual(violations, []);
  }
  await policyForm.getByRole('switch', {name:'自动放行'}).check();
  await policyForm.getByLabel('正文字数上限').fill('240');
  await policyForm.getByLabel('留审词', {exact:true}).fill('推广');
  await policyForm.getByRole('button', {name:'保存规则'}).click();
  await page.getByText('自动审核规则已保存。').waitFor();
  await page.reload();
  assert.equal(await policyForm.getByRole('switch').isChecked(),true);
  assert.equal(await policyForm.getByLabel('正文字数上限').inputValue(),'240');
  assert.equal(await policyForm.getByLabel('留审词', {exact:true}).inputValue(),'推广');
  await page.getByRole('link', {name:'返回评论审核'}).click();
  await held.getByRole('button', {name:'移回待审核'}).click();
  await page.getByRole('link', {name:'待审核', exact:true}).click();
  await held.getByText(/规则 v1/).waitFor();
  console.log('PASS 队列切换、人工覆盖、空状态、保存和重载规则、历史判定、320px 和桌面规则表单 axe');
  console.log('PASS quote menu keyboard selection and focus, removable quotes, inline errors, mobile/light and desktop/dark menu geometry and axe');
  console.log('PASS silent guest check, retained rejected draft, authenticated owner publish, visible blue owner badge, zero verification requests');
  await checkGuestVerification(browser, origin);
  await checkCommentTools(browser, origin);
  console.log(
    'PASS mobile SSR Markdown, no image requests, cross-thread quote cards, kaomoji caret, preserved draft, GitHub email selection, single-thread navigation',
  );
} finally {
  await browser.close();
}
