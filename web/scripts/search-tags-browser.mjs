import assert from 'node:assert/strict';

async function checkPressFeedback(page, button) {
  const press = () => button.evaluate(node => {
    const { x, y } = node.getBoundingClientRect();
    node.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: x, clientY: y }));
    return node.querySelector('.touch-ripple')?.getAnimations().length ?? 0;
  });
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  assert.equal(await press(), 1);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await button.locator('.touch-ripple').waitFor({ state: 'detached' });
  assert.equal(await press(), 0);
}

async function checkRankingDisclosure(page, enhanced) {
  const details = page.locator('.ranking-help');
  const summary = details.locator('summary');
  const position = () => summary.evaluate(node => {
    const { x, y } = node.getBoundingClientRect();
    return [x + scrollX, y + scrollY];
  });
  await summary.scrollIntoViewIfNeeded();
  const before = await position();
  if (enhanced) {
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    assert.ok(await details.evaluate(node => {
      node.querySelector('summary').click();
      return node.getAnimations().some(animation => animation.id === 'panel-expand');
    }));
    // Switch the OS setting while the panel is opening.
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.waitForFunction(() => !document.querySelector('.ranking-help').getAnimations().length);
  } else {
    await summary.press('Enter');
  }
  assert.equal(await details.evaluate(node => node.open), true);
  assert.deepEqual(await position(), before);
  await summary.press(enhanced ? 'Escape' : 'Enter');
  assert.equal(await details.evaluate(node => node.open), false);
  assert.deepEqual(await position(), before);
}

export async function testTagSearch(browser, origin, axeSource) {
  const admin = await browser.newContext({ reducedMotion: 'reduce' });
  try {
    const page = await admin.newPage();
    await page.goto(origin + '/login');
    await page.locator('[name=email]').fill('admin@example.com');
    await page.locator('[name=password]').fill('a-test-only-password');
    await page.getByRole('button', { name: '登录', exact: true }).click();
    await page.waitForURL('**/admin/posts');
    await page.goto(origin + '/admin/tags');
    await page.getByRole('textbox', { name: '水听器的链接名', exact: true }).fill('hydrophone');
    const save = page.getByRole('button', { name: '保存水听器的链接名' });
    await checkPressFeedback(page, save);
    const [submitted] = await Promise.all([
      page.waitForResponse(response => new URL(response.url()).pathname === '/admin/tags'
        && response.request().method() === 'POST'),
      save.click(),
    ]);
    assert.match(submitted.request().headers()['content-type'] ?? '', /^application\/x-www-form-urlencoded\b/);
    assert.equal(submitted.status(), 303);
    await page.waitForURL(url => url.pathname === '/admin/tags' && url.searchParams.has('saved'));
    assert.equal(await page.getByRole('textbox', { name: '水听器的链接名', exact: true }).inputValue(), 'hydrophone');
  } finally {
    await admin.close();
  }

  for (const width of [320, 1280]) {
    const context = await browser.newContext({
      viewport: { width, height: 850 }, reducedMotion: 'reduce',
      colorScheme: width === 320 ? 'dark' : 'light', javaScriptEnabled: width !== 320,
    });
    try {
      const page = await context.newPage();
      await page.goto(origin + '/search');
      await page.getByRole('searchbox', { name: '关键词' }).fill('hydrophone');
      await page.getByRole('searchbox', { name: '关键词' }).press('Enter');
      await page.waitForURL('**/search?q=hydrophone');
      const tags = page.getByRole('region', { name: '关联标签' });
      const direct = tags.getByRole('link', { name: /^水听器/ });
      assert.equal(await direct.getAttribute('href'), '/tags/hydrophone');
      assert.match(await direct.innerText(), /直接匹配/);
      await tags.locator('summary').click();
      assert.match(await tags.getByRole('link', { name: /^声景/ }).innerText(), /与「水听器」共同出现/);
      assert.equal(await page.getByText('未公开样签', { exact: true }).count(), 0);
      const hit = page.locator('.search-results article').filter({ hasText: '河岸声学记录' });
      assert.match(await hit.innerText(), /标签命中/);
      assert.match(await hit.innerText(), /关联度\s*\d+\/100/);
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);
      await checkRankingDisclosure(page, width === 1280);
      if (width === 1280) {
        await page.addScriptTag({ content: axeSource });
        const violations = await page.evaluate(async () => (await window.axe.run(document, {
          runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa'] },
        })).violations.map(v => ({ id: v.id, nodes: v.nodes.map(n => n.target) })));
        assert.deepEqual(violations, []);
      }
      await direct.click();
      await page.waitForURL('**/tags/hydrophone');
      assert.equal(await page.locator('h1').innerText(), '标签：水听器');
      assert.ok(await page.getByRole('link', { name: '河岸声学记录' }).count());
    } finally {
      await context.close();
    }
  }
  console.log('PASS 标签链接改名、搜索与归档导航，按压中切换减少动态效果，排序说明键盘开合位移为零，320px 无 JS / 1280px 与 axe');
}
