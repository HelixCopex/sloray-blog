import assert from 'node:assert/strict';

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
    await page.getByRole('button', { name: '保存水听器的链接名' }).click();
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
  console.log('PASS 管理员改名后由链接名搜索，命中原因、公开共现标签与归档导航，320px 无 JS / 1280px 与 axe');
}
