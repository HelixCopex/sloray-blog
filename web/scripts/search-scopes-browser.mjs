import assert from 'node:assert/strict';
import { testTagSearch } from './search-tags-browser.mjs';

async function assertInlineFindControls(form, original) {
  assert.deepEqual(await form.boundingBox(), original, 'switching scope resized or moved the search panel');
  const aligned = await form.evaluate(node => {
    const outer = node.getBoundingClientRect();
    const input = node.querySelector('#dock-search-q').getBoundingClientRect();
    return input.width >= 40 && [...node.querySelectorAll('[data-find-step]')].every(button => {
      const box = button.getBoundingClientRect();
      return box.width >= 32 && box.left >= outer.left && box.right <= outer.right
        && Math.abs(box.top + box.height / 2 - input.top - input.height / 2) < 1;
    });
  });
  assert.equal(aligned, true, 'find controls are outside the input row');
}

export async function testSearchScopes(browser, origin, axeSource) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, reducedMotion: 'no-preference' });
  await context.addInitScript(() => {
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (frames, options) {
      const animation = animate.call(this, frames, options);
      if (options?.id?.startsWith('chapter-')) animation.pause();
      return animation;
    };
  });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  const trigger = page.locator('[data-search-open]');
  const form = page.locator('#dock-search-form');
  const input = form.locator('#dock-search-q');
  const scope = form.getByRole('radiogroup', { name: '搜索范围' });
  const site = scope.getByRole('radio', { name: '全站' });
  const inPage = scope.getByRole('radio', { name: '文内' });
  const clear = form.getByRole('button', { name: '清除关键词' });
  const status = form.getByRole('status');
  const details = page.locator('.prose details');
  const prose = page.locator('.reading-content > .prose');
  const phase = (name) => page.waitForFunction(name => document.querySelector('.reading-content > .prose')
    ?.getAnimations().some(animation => animation.id === name), name);
  const finish = (name) => prose.evaluate((node, name) => node.getAnimations().find(animation => animation.id === name).finish(), name);
  const settleJump = async () => {
    await phase('chapter-away'); await finish('chapter-away');
    await phase('chapter-arrive');
    assert.equal(await prose.evaluate(node => node.getAnimations().find(animation => animation.id === 'chapter-arrive').effect.getTiming().duration), 140);
    await finish('chapter-arrive');
    await page.waitForFunction(() => !document.querySelector('[data-chapter-motion]'));
  };
  try {
    await page.goto(origin + '/posts/search-acoustics');
    await trigger.click();
    await page.locator('#dock-search-form[data-search-phase=open]').waitFor();
    const desktopBox = await form.boundingBox();
    assert.equal(await site.isChecked(), true);
    await input.press('Tab');
    assert.equal(await site.evaluate(node => node === document.activeElement), true);
    await site.press('ArrowRight');
    assert.equal(await inPage.isChecked(), true);
    await assertInlineFindControls(form, desktopBox);
    assert.equal(await inPage.evaluate(node => node === document.activeElement), true);
    const scopeElement = await scope.elementHandle();
    await page.waitForFunction(node => parseFloat(getComputedStyle(node, '::after').translate) === node.firstElementChild.getBoundingClientRect().width, scopeElement);
    await inPage.press('ArrowLeft');
    assert.equal(await site.isChecked(), true);
    await page.waitForFunction(node => getComputedStyle(node, '::after').translate === 'none', scopeElement);
    await scopeElement.dispose();
    await input.focus();
    const scopeBox = await scope.boundingBox();
    await page.mouse.move(scopeBox.x + scopeBox.width - 1, scopeBox.y + scopeBox.height / 2);
    await page.mouse.down();
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    assert.equal(await form.getAttribute('data-search-phase'), 'open', 'pressing the search switch closed the panel before click');
    await page.mouse.up();
    assert.equal(await inPage.isChecked(), true);
    assert.equal(await input.evaluate(node => node === document.activeElement), true);
    await input.fill('回声');
    assert.equal(await status.textContent(), '共 3 处匹配');
    const count = form.locator('[data-find-count]');
    assert.equal(await count.textContent(), '3');
    await count.click();
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    assert.equal(await form.getAttribute('data-search-phase'), 'open', 'clicking inside the search panel closed it');
    assert.equal(await page.evaluate(() => CSS.highlights.get('dock-search-match').size), 3);
    assert.equal(await details.evaluate(node => node.open), false);
    const before = await page.evaluate(() => ({ scroll: scrollY, entries: history.length, hash: location.hash }));
    await input.press('Enter');
    await phase('chapter-away');
    assert.equal(await page.evaluate(() => scrollY), before.scroll);
    assert.equal(await prose.evaluate(node => node.getAnimations().find(animation => animation.id === 'chapter-away').effect.getTiming().duration), 80);
    await settleJump();
    assert.equal(await status.textContent(), '第 1 处，共 3 处');
    assert.equal(await count.textContent(), '1/3');
    assert.equal(await page.evaluate(() => [...CSS.highlights.get('dock-search-current')][0].toString()), '回声');
    assert.equal(await input.evaluate(node => document.activeElement === node), true);

    await form.getByRole('button', { name: '下一处匹配' }).click();
    await settleJump();
    assert.equal(await status.textContent(), '第 2 处，共 3 处');
    assert.ok(await page.evaluate(() => scrollY > 500));
    await input.press('Shift+Enter');
    await settleJump();
    assert.equal(await status.textContent(), '第 1 处，共 3 处');
    await form.getByRole('button', { name: '上一处匹配' }).click();
    await settleJump();
    assert.equal(await status.textContent(), '第 3 处，共 3 处');
    assert.equal(await details.evaluate(node => node.open), true);
    assert.deepEqual(await page.evaluate(() => ({ entries: history.length, hash: location.hash })), { entries: before.entries, hash: before.hash });

    await input.press('Enter');
    await phase('chapter-away');
    const beforeCancel = await page.evaluate(() => scrollY);
    await input.fill('不存在的内容');
    assert.equal(await status.textContent(), '共 0 处匹配');
    await page.waitForFunction(() => !document.querySelector('[data-chapter-motion]'));
    assert.equal(await page.evaluate(() => scrollY), beforeCancel);
    assert.equal(await form.getByRole('button', { name: '下一处匹配' }).isDisabled(), true);
    await page.keyboard.press('Escape');
    await form.waitFor({ state: 'hidden' });
    assert.equal(await page.evaluate(() => CSS.highlights.has('dock-search-match')), false);
    console.log('PASS 鼠标按住开关边缘时保持展开，切换后焦点仍在输入框；文内查找、高亮与目录转场');

    await page.setViewportSize({ width: 320, height: 740 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.goto(origin + '/search-tide-handbook');
    await trigger.click();
    const mobileBox = await form.boundingBox();
    assert.equal(await clear.isVisible(), false);
    await inPage.check();
    await assertInlineFindControls(form, mobileBox);
    assert.equal(await scope.evaluate(node => getComputedStyle(node, '::after').transitionDuration), '0s');
    const siteBox = await site.boundingBox();
    const inPageBox = await inPage.boundingBox();
    assert.ok(siteBox.width >= 48 && inPageBox.width >= 48 && siteBox.x < inPageBox.x);
    await input.fill('tokio::spawn');
    assert.equal(await status.textContent(), '共 1 处匹配');
    assert.equal(await clear.isVisible(), true, 'nonempty search input lacks a clear icon');
    assert.equal(await clear.locator('svg[data-icon="close"]').count(), 1);
    assert.equal(await clear.textContent(), '');
    await input.press('Enter');
    assert.equal(await status.textContent(), '第 1 处，共 1 处');
    const inputBox = await input.boundingBox();
    const clearBox = await clear.boundingBox();
    assert.ok(inputBox.width >= 80 && clearBox.width >= 32, JSON.stringify({ inputBox, clearBox }));
    assert.ok(Math.abs(inputBox.y + inputBox.height / 2 - clearBox.y - clearBox.height / 2) < 1);
    assert.equal(await prose.evaluate(node => node.getAnimations().length), 0);
    await input.fill('spectral_tail');
    await input.press('Enter');
    assert.equal(await status.textContent(), '第 1 处，共 1 处');
    assert.ok(await prose.locator('pre').evaluate(node => {
      const match = [...CSS.highlights.get('dock-search-current')][0].getBoundingClientRect();
      return node.scrollLeft > 0 && match.right <= node.getBoundingClientRect().right + 1;
    }));
    const box = await form.boundingBox();
    const dock = await page.locator('.dock-panel').boundingBox();
    assert.ok(box.y + box.height <= dock.y - 10 && box.width <= 296);
    await page.addScriptTag({ content: axeSource });
    const audit = await page.evaluate(() => window.axe.run(document, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa'] } }));
    assert.deepEqual(audit.violations.map(item => ({ id: item.id, targets: item.nodes.map(node => node.target) })), []);
    await clear.click();
    assert.equal(await input.inputValue(), '');
    assert.equal(await status.textContent(), '输入关键词');
    assert.equal(await input.evaluate(node => node === document.activeElement), true);
    assert.equal(await clear.isVisible(), false);
    assert.equal(await page.evaluate(() => CSS.highlights.has('dock-search-match')), false);
    await assertInlineFindControls(form, mobileBox);
    await site.check();
    assert.deepEqual(await form.boundingBox(), mobileBox);
    await input.fill('Rust 潮汐');
    await input.press('Enter');
    await page.waitForURL('**/search?q=*');
    const results = page.locator('.search-results article');
    await results.first().waitFor();
    assert.equal(await results.first().getByRole('link').getAttribute('href'), '/posts/search-acoustics');
    assert.equal(await results.first().locator('mark').filter({ hasText: '潮汐' }).count(), 1);
    assert.equal(await results.filter({ hasText: '页面' }).filter({ hasText: '部分匹配' }).getByRole('link', { name: '潮汐观测手册' }).getAttribute('href'), '/search-tide-handbook');
    assert.equal(await page.evaluate(() => CSS.highlights.has('dock-search-current')), false);
    await trigger.click();
    assert.equal(await inPage.isDisabled(), true);
    assert.equal(await site.isChecked(), true);
    const disabledBox = await inPage.boundingBox();
    await page.mouse.click(disabledBox.x + disabledBox.width / 2, disabledBox.y + disabledBox.height / 2);
    assert.equal(await form.getAttribute('data-search-phase'), 'open');
    assert.equal(await site.isChecked(), true);
    assert.equal(await form.getByRole('button', { name: '收起搜索' }).count(), 0);
    await clear.press('Space');
    assert.equal(await input.inputValue(), '');
    await page.locator('h1').click();
    await form.waitFor({ state: 'hidden' });
    await trigger.click();
    assert.equal(await input.inputValue(), '', 'the cleared URL query came back when reopening the search');
    await site.press('Tab');
    await form.waitFor({ state: 'hidden' });
    console.log('PASS 320px 单行文内查找的输入宽度、清除图标、键盘清除与点击外部关闭，全站检索与 axe');
    assert.deepEqual(errors, []);
  } finally { await context.close(); }

  const fallback = await browser.newContext({ viewport: { width: 320, height: 740 }, reducedMotion: 'reduce', hasTouch: true, isMobile: true });
  try {
    await fallback.addInitScript(() => { Object.defineProperty(CSS, 'highlights', { value: undefined }); });
    const reader = await fallback.newPage();
    await reader.goto(origin + '/posts/search-acoustics');
    const find = reader.locator('#dock-search-form');
    const field = find.locator('#dock-search-q');
    const body = reader.locator('.prose');
    const original = await body.textContent();
    await reader.locator('[data-search-open]').tap();
    const touchScope = find.getByRole('radiogroup', { name: '搜索范围' });
    for (const [name, right] of [['文内', true], ['全站', false], ['文内', true]]) {
      const box = await touchScope.boundingBox();
      await reader.touchscreen.tap(box.x + (right ? box.width - 1 : 1), box.y + box.height / 2);
      assert.equal(await touchScope.getByRole('radio', { name }).isChecked(), true);
      assert.equal(await find.getAttribute('data-search-phase'), 'open');
    }
    await field.fill('回声');
    assert.equal(await find.getByRole('status').textContent(), '共 3 处匹配');
    assert.equal(await body.locator('mark.dock-search-match').count(), 4);
    await field.press('Enter');
    await field.press('ArrowDown');
    assert.equal(await body.locator('mark.dock-search-current').textContent(), '回声');
    assert.ok(await reader.evaluate(() => {
      const { top, bottom } = document.querySelector('mark.dock-search-current').getBoundingClientRect();
      return scrollY > 500 && top >= 0 && bottom <= innerHeight;
    }));
    await find.getByRole('button', { name: '清除关键词' }).tap();
    assert.equal(await field.inputValue(), '');
    assert.equal(await body.locator('mark.dock-search-match').count(), 0);
    assert.equal(await find.getAttribute('data-search-phase'), 'open');
    await field.press('Escape');
    await find.waitFor({ state: 'hidden' });
    assert.equal(await body.locator('mark.dock-search-match').count(), 0);
    assert.equal(await body.textContent(), original);
    console.log('PASS 模拟触屏点按开关两侧并保持展开、320px 长正文跳转、HTML 高亮回退和原文恢复');
  } finally { await fallback.close(); }
  await testTagSearch(browser, origin, axeSource);
}
