import assert from 'node:assert/strict';
import axe from 'axe-core';

export async function checkCommentTools(browser, origin) {
  const context = await browser.newContext({ reducedMotion: 'reduce' });
  try {
    const page = await context.newPage();
    const verification = [];
    const catalogs = [];
    page.on('request', r => {
      if (/\/(?:comment-captcha|vendor\/fcaptcha)\//.test(r.url())) verification.push(r.url());
      if (/\/comment-faces\.[^/]+\.js$/.test(new URL(r.url()).pathname)) catalogs.push(r.url());
    });
    await page.goto(origin + '/');
    assert.equal(await page.locator('action-dialogs').count(), 0);
    await page.goto(origin + '/posts/image-focus');
    const portrait = page.getByRole('link', { name: '访问摄影读者的个人网站' });
    assert.equal(await portrait.getAttribute('href'), 'https://visitor.example/photos');
    const image = portrait.locator('img');
    assert.match(await image.getAttribute('src'), /^\/api\/v1\/comments\/[^/]+\/avatar$/);
    await image.scrollIntoViewIfNeeded();
    assert.equal(await image.evaluate(async el => { await el.decode(); return el.naturalWidth; }), 2);
    await page.goto(origin + '/posts/browser-seed');
    const readingHelp = page.locator('.discussion [data-comment-help-open]');
    const help = page.locator('dialog[data-comment-help]');
    await readingHelp.click();
    await help.getByRole('heading', { name: '评论帮助' }).waitFor();
    assert.equal(await help.locator('pre, code').count(), 0);
    await page.keyboard.press('Escape');
    assert.ok(await readingHelp.evaluate(e => e === document.activeElement));
    assert.deepEqual(verification, [], 'reading help started guest verification');

    await page.locator('[data-comment-open]').click();
    const dialog = page.locator('[data-comment-dialog]');
    await dialog.locator('form[data-identity=guest]').waitFor();
    const body = dialog.locator('textarea');
    const editorHelp = dialog.locator('[data-comment-help-open]');
    const trigger = dialog.locator('#comment-face-trigger');
    const palette = dialog.locator('#comment-faces');
    const search = palette.getByRole('searchbox');
    const category = palette.getByRole('combobox');
    const buttons = palette.locator('button[data-face]');
    assert.equal(await buttons.count(), 0);
    assert.deepEqual(catalogs, [], 'face catalog downloaded before opening');
    await body.fill('前选中后');
    await body.evaluate(el => el.setSelectionRange(1, 3));
    await page.addScriptTag({ content: axe.source });
    const checkAxe = async (selector) => {
      const findings = await page.evaluate(async sel => (await window.axe.run(sel, {
        runOnly: ['wcag2a', 'wcag2aa', 'wcag21aa'],
      })).violations.map(v => v.id), selector);
      assert.deepEqual(findings, [], selector);
    };

    for (const [width, height] of [[320, 568], [390, 750], [1280, 800]]) {
      await page.setViewportSize({ width, height });
      for (const colorScheme of ['light', 'dark']) {
        await page.emulateMedia({ colorScheme });
        await editorHelp.click();
        await help.waitFor();
        assert.equal(await page.locator('dialog:modal').count(), 2);
        await checkAxe('[data-comment-help]');
        await help.getByRole('button', { name: '关闭评论帮助' }).click();
        assert.ok(await editorHelp.evaluate(el => el === document.activeElement));
        assert.deepEqual(await body.evaluate(el => [el.selectionStart, el.selectionEnd]), [1, 3]);
        await trigger.click();
        await buttons.first().waitFor();
        assert.equal(catalogs.length, 1);
        assert.equal(await buttons.count(), 48);
        assert.equal(new Set(await buttons.evaluateAll(els => els.map(el => el.dataset.face))).size, 48);
        const box = await palette.boundingBox();
        assert.ok(box && box.x >= 7 && box.y >= 7 && box.x + box.width <= width - 7 &&
          box.y + box.height <= height - 7, JSON.stringify(box));
        assert.ok(await palette.evaluate(el => el.scrollWidth <= el.clientWidth), 'palette overflow');
        await checkAxe('#comment-faces');
        await page.keyboard.press('Escape');
        assert.ok(await trigger.evaluate(el => el === document.activeElement));
      }
    }
    await page.setViewportSize({ width: 390, height: 420 });
    await trigger.click();
    await category.selectOption('围观');
    assert.equal(await buttons.count(), 8);
    await search.fill('根本没有的颜文字');
    await palette.getByText('没有找到匹配的颜文字。').waitFor();
    await search.fill('|∀ﾟ)');
    assert.equal(await buttons.count(), 1);
    await category.selectOption('');
    await search.fill('疑惑');
    await search.press('ArrowDown');
    assert.ok(await buttons.first().evaluate(el => el === document.activeElement));
    await page.keyboard.press('ArrowRight');
    assert.ok(await buttons.nth(1).evaluate(el => el === document.activeElement));
    const cols = await palette.locator('.face-options').evaluate(el => getComputedStyle(el).gridTemplateColumns.split(' ').length);
    await page.keyboard.press('ArrowDown');
    assert.ok(await buttons.nth(1 + cols).evaluate(el => el === document.activeElement));
    await search.fill('偷看');
    await search.press('Enter');
    const face = await buttons.first().getAttribute('data-face');
    await page.keyboard.press('Enter');
    await palette.waitFor({ state: 'hidden' });
    assert.equal(await body.inputValue(), '前' + face + '后');
    assert.deepEqual(await body.evaluate(el => [el.selectionStart, el.selectionEnd, el === document.activeElement]),
      [1 + face.length, 1 + face.length, true]);

    await body.fill('字'.repeat(4000));
    await trigger.click();
    await buttons.first().click();
    await palette.getByText(/还可插入 0 个字符/).waitFor();
    assert.equal((await body.inputValue()).length, 4000);
    assert.ok(await palette.isVisible());
    await page.keyboard.press('Escape');
    const supplementary = '🌿'.repeat(4000);
    await body.fill(supplementary);
    await body.evaluate(el => el.setSelectionRange(0, 2));
    await trigger.click();
    await buttons.first().click();
    await palette.getByText(/还可插入 1 个字符/).waitFor();
    assert.deepEqual(await body.evaluate(el => [el.selectionStart, el.selectionEnd]), [0, 2]);
    await page.keyboard.press('Escape');
    await body.evaluate((el, length) => el.setSelectionRange(0, length * 2), Array.from(face).length);
    await trigger.click();
    await buttons.first().click();
    assert.equal(Array.from(await body.inputValue()).length, 4000);
    assert.ok((await body.inputValue()).startsWith(face));
    console.log('PASS 阅读与编辑帮助、焦点/草稿、48 项颜文字分类搜索、键盘选区插入、长度上限、320/390/1280px 明暗主题 axe');
  } finally { await context.close(); }
}
