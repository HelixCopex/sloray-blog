import assert from 'node:assert/strict';

// Exercise the pinned browser widget. Verdicts and writes are isolated UI fixtures.
export async function checkGuestVerification(browser, origin) {
  const context = await browser.newContext({ viewport: { width: 320, height: 680 }, reducedMotion: 'reduce', colorScheme: 'light' });
  try {
    const page = await context.newPage();
    await page.clock.install();
    const script = Promise.withResolvers();
    let scriptLoads = 0;
    await page.route('**/vendor/fcaptcha/*.js', route => {
      if (++scriptLoads === 1) return script.resolve(route);
      return route.continue();
    });
    const stalledScore = Promise.withResolvers();
    let scores = 0;
    await page.route('**/comment-captcha/api/score', route => {
      if (++scores === 1) return stalledScore.resolve(route);
      return route.fulfill({ json: { success: false, reason: 'additional_verification_required' } });
    });
    await page.route('**/comment-captcha/api/verify', route =>
      route.fulfill({ json: { success: true, token: 'checkbox-ui-fixture' } }));
    const writes = [];
    await page.route('**/api/v1/posts/browser-seed/comments', route => {
      writes.push(route.request().postDataJSON());
      return route.fulfill({ status: 204 });
    });

    await page.goto(origin + '/posts/browser-seed');
    await Promise.all([
      page.waitForRequest('**/vendor/fcaptcha/*.js'),
      page.getByRole('button', { name: '引用', exact: true }).first().click(),
    ]);
    const dialog = page.locator('[data-comment-dialog]');
    const post = dialog.locator('button[type=submit]');
    const body = dialog.locator('textarea');
    await dialog.locator('#guest-name').fill('测试读者');
    await dialog.locator('#guest-email').fill('widget@example.com');
    const website = dialog.getByLabel('个人网站（选填，公开）');
    await website.fill('https://guest.example/profile');
    await body.fill('保留本段草稿');
    const host = dialog.locator('[data-checkbox-host]');
    assert.equal(await host.evaluate(el => Boolean(el.shadowRoot)), false);
    const pendingScript = await script.promise;
    await post.click();
    await page.clock.fastForward(8100);
    await page.getByText(/无法加载自动验证/).waitFor();
    await pendingScript.abort();
    assert.equal(await body.inputValue(), '保留本段草稿');
    assert.equal(await dialog.getByRole('checkbox').count(), 0);

    await Promise.all([
      page.waitForRequest('**/comment-captcha/api/score'),
      post.click(),
    ]);
    const pendingScore = await stalledScore.promise;
    await page.clock.fastForward(31000);
    await page.getByText(/自动验证超时/).waitFor();
    assert.ok(await body.isEditable());
    await pendingScore.fulfill({ json: { success: true, token: 'late-ui-fixture' } });
    assert.equal(await dialog.getByRole('checkbox').count(), 0);
    const draftBounds = await dialog.boundingBox();
    const footer = dialog.locator('footer.comment-actions');
    const footerBounds = await footer.boundingBox();
    await post.click();
    const checkbox = dialog.getByRole('checkbox');
    await checkbox.waitFor();
    assert.ok(await host.evaluate(el => el.scrollWidth <= el.clientWidth));
    assert.ok(await host.evaluate(el => !document.querySelector('.fcaptcha-widget') &&
      el.shadowRoot.querySelector('.fcaptcha-widget style') &&
      getComputedStyle(el.shadowRoot.querySelector('.fcaptcha-widget')).borderRadius ===
      getComputedStyle(el).getPropertyValue('--shape-small').trim()));
    assert.equal(await host.locator('.fcaptcha-dark').count(), 0);
    const cdp = await context.newCDPSession(page);
    const { nodes } = await cdp.send('Accessibility.getFullAXTree');
    await cdp.detach();
    const control = nodes.find(n => n.role?.value === 'checkbox' && n.description?.value === '请完成复选框验证，然后再次提交评论。');
    assert.ok(control?.name?.value, 'checkbox needs a computed name and instructions in the accessibility tree');
    await page.emulateMedia({ colorScheme: 'dark' });
    await dialog.getByRole('button', { name: '重新加载验证' }).click();
    await host.locator('.fcaptcha-dark').waitFor();
    await page.waitForFunction(() =>
      document.querySelector('[data-checkbox-host]').shadowRoot.activeElement?.getAttribute('role') === 'checkbox');
    assert.equal(await body.inputValue(), '保留本段草稿');
    assert.equal(writes.length, 0);
    assert.deepEqual(await dialog.boundingBox(), draftBounds, 'verification moved or resized the dialog');
    assert.deepEqual(await footer.boundingBox(), footerBounds, 'verification moved the action row');
    await dialog.getByRole('button', { name: '返回编辑' }).click();
    assert.equal(await website.inputValue(), 'https://guest.example/profile');
    assert.equal(await body.evaluate(el => el === document.activeElement), true);
    await body.fill('保留本段草稿，已编辑');
    await post.click();
    await checkbox.waitFor();
    assert.equal(scores, 2, 'editing restarted the silent check');
    assert.equal(writes.length, 0, 'editing skipped the required checkbox');

    await checkbox.press('Space');
    await dialog.locator('[role=checkbox][aria-checked=true]').waitFor();
    await page.clock.fastForward(5 * 60_000);
    await dialog.locator('[role=checkbox][aria-checked=false]').waitFor();
    await post.click();
    assert.equal(writes.length, 0);
    await checkbox.press('Space');
    await dialog.locator('[role=checkbox][aria-checked=true]').waitFor();
    await post.click();
    await dialog.waitFor({ state: 'hidden' });
    assert.deepEqual(writes.map(w => [w.comment.captcha_token, w.comment.body_md]), [['checkbox-ui-fixture', '保留本段草稿，已编辑']]);
    assert.equal(writes[0].comment.personal_website_url, 'https://guest.example/profile');
    await page.getByRole('button', { name: '引用', exact: true }).first().click();
    await dialog.locator('form[data-identity=guest]').waitFor();
    assert.equal(await dialog.getByRole('checkbox').count(), 0);
    console.log('PASS 访客脚本和验证超时、迟到结果丢弃、原位键盘补验、返回编辑、过期重验和单次手动提交');
  } finally {
    await context.close();
  }
}
