import assert from 'node:assert/strict';

export async function testTocPresentation(browser, origin) {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, reducedMotion: 'no-preference' });
  await context.addInitScript(() => {
    window.__tocSamples = [];
    window.__tocRectangleReads = 0;
    const rectangle = Element.prototype.getBoundingClientRect;
    Element.prototype.getBoundingClientRect = function () {
      if (this.matches('reading-toc nav, reading-toc a')) window.__tocRectangleReads++;
      return rectangle.call(this);
    };
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (frames, options) {
      const animation = animate.call(this, frames, options);
      if (['toc-counter-arrive', 'toc-counter-away', 'toc-chapter-flight', 'toc-expand'].includes(options?.id)) {
        animation.pause(); window.__tocSamples.push({ animation, element: this });
      }
      return animation;
    };
  });
  const page = await context.newPage();
  const counter = () => page.waitForFunction(() => window.__tocSamples.at(-1)?.animation.id === 'toc-counter-arrive');
  const scrollToHeading = async index => {
    const heading = page.locator('.prose h2,.prose h3,.prose h4').nth(index);
    const text = await heading.textContent();
    await heading.evaluate(node => scrollTo(0, node.getBoundingClientRect().top + scrollY - 112));
    await page.waitForFunction(text => document.querySelector('[data-current-label]').textContent === text, text);
  };
  const finish = id => page.evaluate(id => window.__tocSamples.findLast(sample => sample.animation.id === id).animation.finish(), id);
  const sampleDisclosure = fraction => page.locator('reading-toc details').evaluate((node, fraction) => {
    const animation = node.getAnimations().find(animation => animation.id === 'toc-expand');
    animation.currentTime = Number(animation.effect.getTiming().duration) * fraction;
    const label = node.querySelector('[data-current-label]');
    return { rect: label.getBoundingClientRect().toJSON(), visible: label.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true }) };
  }, fraction);
  const near = (a, b) => Math.abs(a.x - b.x) < 1 && Math.abs(a.y - b.y) < 1;
  try {
    await page.goto(origin + '/posts/toc-numbering');
    await page.locator('reading-toc[data-ready=true] a[aria-current]').waitFor({ state: 'attached' });
    const numbers = page.locator('.toc-number');
    assert.deepEqual(await numbers.allTextContents(), ['0.1', '0.1.1', '1', '1.1', '1.1.1', '1.1.2', '1.1.3', '2', '2.0.1']);
    // Keep deferred chapter measurements out of this test's motion geometry.
    await page.locator('article').evaluate(node => node.removeAttribute('data-defer-prose'));
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    const layout = await page.evaluate(() => ({ height: document.documentElement.scrollHeight, top: document.querySelector('.reading-content').getBoundingClientRect().top + scrollY }));
    await scrollToHeading(1); await counter();
    const rolling = await page.locator('[data-current-label]').evaluate(node => {
      const animation = node.getAnimations()[0], duration = Number(animation.effect.getTiming().duration);
      return [0, .5, 1].map(fraction => { animation.currentTime = duration * fraction; return new DOMMatrix(getComputedStyle(node).transform).m42; });
    });
    assert.ok(rolling[0] > rolling[1] && rolling[1] > rolling[2] && rolling[2] === 0, 'next chapter did not roll upward');
    await page.evaluate(() => { window.__previousCounter = window.__tocSamples.at(-1).animation; });
    await scrollToHeading(2);
    await page.waitForFunction(() => document.querySelector('[data-current-label]').textContent === '第一章');
    assert.equal(await page.evaluate(() => window.__previousCounter.playState), 'idle');
    await finish('toc-counter-arrive');
    await scrollToHeading(1); await counter();
    const reverse = await page.locator('[data-current-label]').evaluate(node => {
      const animation = node.getAnimations()[0]; animation.currentTime = 0;
      return new DOMMatrix(getComputedStyle(node).transform).m42;
    });
    assert.ok(reverse < 0, 'previous chapter did not enter from above');
    await finish('toc-counter-arrive');
    await page.waitForFunction(() => !document.querySelector('.toc-current-ghost'));

    const summary = page.locator('reading-toc summary');
    const collapsed = await page.locator('[data-current-label]').boundingBox();
    await summary.click();
    const stableLabel = async fraction => {
      const sample = await sampleDisclosure(fraction);
      assert.ok(sample.visible && near(sample.rect, collapsed), 'current chapter moved or disappeared while toggling the menu: ' + JSON.stringify({ fraction, sample, collapsed }));
    };
    for (const fraction of [0, .5, 1]) await stableLabel(fraction);
    await finish('toc-expand');
    assert.ok(near(await page.locator('[data-current-label]').boundingBox(), collapsed));
    assert.equal(await page.locator('.toc-flight,[data-toc-travelling]').count(), 0);
    assert.equal(await page.evaluate(() => window.__tocSamples.filter(sample => sample.animation.id === 'toc-chapter-flight').length), 0);
    // Keep the nav fade out of measurements of its inline text fragments.
    await page.locator('reading-toc nav').evaluate(node => node.getAnimations().forEach(animation => animation.finish()));
    const inlineNumbers = () => numbers.evaluateAll(nodes => nodes.every(node => {
      const label = node.previousElementSibling, range = document.createRange();
      range.selectNodeContents(label);
      const text = [...range.getClientRects()].at(-1), number = node.getBoundingClientRect();
      const row = node.closest('a'), rowStyle = getComputedStyle(row), style = getComputedStyle(node);
      const sameLine = Math.abs(number.bottom - text.bottom) < 6 && number.left >= text.right - 1 && number.left - text.right < 16;
      const nextLine = number.top >= text.bottom - 1 && number.top < text.bottom + parseFloat(rowStyle.lineHeight)
        && Math.abs(number.left - row.getBoundingClientRect().left - parseFloat(rowStyle.paddingLeft) - parseFloat(style.marginLeft)) < 1;
      return (sameLine || nextLine) && style.fontFamily.includes('JetBrains Mono')
        && (style.color !== getComputedStyle(label).color || Number(style.opacity) < 1);
    }));
    assert.ok(await inlineNumbers(), 'chapter numbers do not follow their title text with a muted style');
    assert.equal(await page.locator('[data-toc-list] > li').count(), 3);
    assert.equal(await page.locator('.toc-children .toc-children').count(), 1);
    const nested = page.locator('.toc-children > li').first();
    assert.ok(await nested.evaluate(node => getComputedStyle(node, '::after').borderEndStartRadius !== '0px'));
    const connected = () => page.locator('reading-toc a:has(+ .toc-children)').evaluateAll(nodes => nodes.every(node => {
      const stem = getComputedStyle(node, '::after'), circle = getComputedStyle(node, '::before'), parent = node.getBoundingClientRect();
      const child = node.nextElementSibling.firstElementChild, branch = getComputedStyle(child, '::after');
      return Math.abs(parent.left + parseFloat(stem.left) - child.getBoundingClientRect().left - parseFloat(branch.left)) < 1
        && Math.abs(parent.top + parseFloat(stem.top) + parseFloat(stem.height) - child.getBoundingClientRect().top) < 1
        && parseFloat(stem.top) === parseFloat(circle.top) + parseFloat(circle.height)
        && stem.borderLeftWidth === circle.borderLeftWidth && branch.boxSizing === 'border-box';
    }));
    const alignedNodes = () => page.locator('reading-toc nav a').evaluateAll(nodes => nodes.every(node => {
      const row = node.getBoundingClientRect(), style = getComputedStyle(node), circle = getComputedStyle(node, '::before');
      const x = row.left + parseFloat(circle.left), y = row.top + parseFloat(circle.top);
      const width = parseFloat(circle.width), height = parseFloat(circle.height), radius = parseFloat(style.borderTopLeftRadius);
      const range = document.createRange(); range.selectNodeContents(node.querySelector('.toc-label'));
      const gap = range.getClientRects()[0].left - x - width;
      const aligned = circle.content !== 'none' && width === height && circle.borderRadius === '50%'
        && ['Top', 'Right', 'Bottom', 'Left'].every(side => parseFloat(circle[`border${side}Width`]) === 2)
        && Math.abs(x + width / 2 - row.left - radius) < 1 && Math.abs(y + height / 2 - row.top - radius) < 1
        && gap >= 4 && gap <= 8;
      if (!node.parentElement.parentElement.matches('.toc-children')) return aligned;
      const item = node.parentElement.getBoundingClientRect(), branch = getComputedStyle(node.parentElement, '::after');
      return aligned && branch.borderBottomWidth === circle.borderLeftWidth
        && Math.abs(item.left + parseFloat(branch.left) + parseFloat(branch.width) - x) < 1
        && Math.abs(item.top + parseFloat(branch.height) - parseFloat(branch.borderBottomWidth) / 2 - y - height / 2) < 1;
    }));
    assert.ok(await connected(), 'parent stems do not meet their child branches');
    assert.ok(await alignedNodes(), 'mobile chapter circles do not align with capsule centers, branch endpoints or title spacing');
    assert.ok(await page.locator('.toc-children > li:last-child').evaluateAll(nodes => nodes.every(node => getComputedStyle(node, '::before').content === 'none')), 'last elbows have an overlapping protruding stem');
    const masks = await page.locator('.toc-current,reading-toc nav').evaluateAll(nodes => nodes.map(node => getComputedStyle(node).maskImage));
    assert.ok(masks.every(mask => mask.includes('linear-gradient') && mask.includes('rgba(0, 0, 0, 0)')), 'counter/list edges lack a gradient mask');
    await page.screenshot({ path: '/tmp/sloray-tree-chapters.png' });

    // The summary stays present and updates in its own slot while the menu is open.
    await scrollToHeading(2); await counter(); await finish('toc-counter-arrive');
    await page.waitForFunction(() => !document.querySelector('.toc-current-ghost'));
    assert.ok(near(await page.locator('[data-current-label]').boundingBox(), collapsed));
    await summary.click();
    await stableLabel(0); await stableLabel(.5);
    // Reversing a partial collapse must also leave the summary title in place.
    await summary.click();
    for (const fraction of [0, .5, 1]) await stableLabel(fraction);
    await finish('toc-expand');
    await summary.click(); await finish('toc-expand');
    await page.waitForFunction(() => !document.querySelector('reading-toc details').open);
    assert.deepEqual(await page.evaluate(() => ({ height: document.documentElement.scrollHeight, top: document.querySelector('.reading-content').getBoundingClientRect().top + scrollY })), layout);
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await scrollToHeading(2);
    await page.waitForFunction(() => document.querySelector('[data-current-label]').textContent === '第一章');
    await summary.click();
    assert.equal(await page.locator('.toc-flight,.toc-current-ghost').count(), 0);
    assert.equal(await page.locator('reading-toc details').evaluate(node => node.getAnimations().length), 0);
    await page.setViewportSize({ width: 320, height: 844 });
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    assert.ok(await numbers.evaluateAll(nodes => nodes.every(node => getComputedStyle(node).display === 'none')), 'narrow chapter list still reserves number columns');
    await page.screenshot({ path: '/tmp/sloray-tree-chapters-320.png' });
    await page.setViewportSize({ width: 1280, height: 900 });
    assert.ok(await numbers.evaluateAll(nodes => nodes.every(node => getComputedStyle(node).display !== 'none')), 'desktop sidebar hides chapter numbers');
    assert.equal((await page.locator('reading-toc').boundingBox()).width, 256);
    assert.ok(await numbers.evaluateAll(nodes => nodes.every(node => node.getBoundingClientRect().right <= node.closest('a').getBoundingClientRect().right)), 'desktop numbers overflow their chapter rows');
    assert.ok(await inlineNumbers(), 'desktop numbers do not follow the last line of their headings');
    assert.ok(await page.locator('.toc-label').last().evaluate(node => node.getBoundingClientRect().height > parseFloat(getComputedStyle(node).lineHeight)), 'long desktop heading did not exercise wrapping');
    assert.ok(await connected(), 'wrapped desktop parents have disconnected branches');
    assert.ok(await alignedNodes(), 'desktop chapter circles do not align with capsule centers, branch endpoints or title spacing');
    const sameChapterReads = await page.evaluate(async () => {
      await document.fonts.ready;
      const settled = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      await settled();
      window.__tocRectangleReads = 0;
      for (let i = 0; i < 5; i++) { dispatchEvent(new Event('scroll')); await settled(); }
      return window.__tocRectangleReads;
    });
    assert.equal(sameChapterReads, 0, 'same-chapter scroll events repeatedly measure the chapter menu');
    await page.screenshot({ path: '/tmp/sloray-tree-chapters-desktop.png' });
    await page.emulateMedia({ forcedColors: 'active' });
    assert.ok(await page.locator('.toc-current,reading-toc nav').evaluateAll(nodes => nodes.every(node => getComputedStyle(node).maskImage === 'none')));
    console.log('PASS 章节树连续圆角连线/等宽圆圈对齐胶囊圆心与线端/无突出末端、标题后弱化编号/手机窄屏隐藏/桌面换行、上下渐变遮罩、当前标题展开收起始终原位/正反滚动更新、正文零偏移及减少动态效果');
  } finally { await context.close(); }
}
