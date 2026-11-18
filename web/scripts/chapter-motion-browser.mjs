import assert from 'node:assert/strict';

export async function testChapterMotion(browser, origin) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 900 }, reducedMotion: 'no-preference' });
  await context.addInitScript(() => {
    window.__chapterAnimations = [];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (frames, options) {
      const animation = animate.call(this, frames, options);
      if (options?.id?.startsWith('chapter-')) {
        animation.pause();
        window.__chapterAnimations.push({ animation, element: this });
      }
      return animation;
    };
  });
  const page = await context.newPage();
  const phase = id => page.waitForFunction(id => window.__chapterAnimations.at(-1)?.animation.id === id, id);
  const finish = () => page.evaluate(() => window.__chapterAnimations.at(-1).animation.finish());
  const landed = href => page.waitForFunction(hash => {
    const heading = document.getElementById(decodeURIComponent(hash.slice(1)));
    if (!heading || location.hash !== hash) return false;
    const root = document.scrollingElement;
    const margin = parseFloat(getComputedStyle(heading).scrollMarginTop) || 0;
    const padding = parseFloat(getComputedStyle(root).scrollPaddingTop) || 0;
    const destination = scrollY + heading.getBoundingClientRect().top - margin - padding;
    return Math.abs(scrollY - Math.max(0, Math.min(root.scrollHeight - root.clientHeight, destination))) <= 1;
  }, href);
  const clean = () => page.waitForFunction(() => {
    const prose = document.querySelector('.reading-content > .prose');
    return prose && !prose.dataset.chapterMotion && !prose.getAnimations().length && getComputedStyle(prose).filter === 'brightness(0.97)' && getComputedStyle(prose).opacity === '1' && getComputedStyle(prose).willChange === 'auto';
  });
  try {
    await page.goto(origin + '/posts/toc-guide');
    await page.locator('reading-toc[data-ready=true]').waitFor();
    assert.equal(await page.getByRole('navigation', { name: '章节', exact: true }).count(), 1);
    assert.equal(await page.locator('reading-toc .toc-caption svg').getAttribute('data-icon'), 'segment');
    assert.equal(await page.locator('#mi-segment path').count(), 1);
    await page.locator('.prose').evaluate(node => { node.style.filter = 'brightness(0.97)'; });
    const target = page.locator('reading-toc a').nth(2);
    const href = await target.getAttribute('href');
    const before = await page.evaluate(() => ({ hash: location.hash, scroll: scrollY }));
    await target.click();
    await phase('chapter-away');
    assert.deepEqual(await page.evaluate(() => ({ hash: location.hash, scroll: scrollY })), before, 'chapter jumped before defocusing');
    const sample = async () => page.evaluate(() => {
      const { animation, element } = window.__chapterAnimations.at(-1);
      return [0, .25, .5, .75, 1].map(fraction => {
        animation.currentTime = Number(animation.effect.getTiming().duration) * fraction;
        const style = getComputedStyle(element), rect = element.getBoundingClientRect();
        return { blur: Number(style.filter.match(/blur\(([^p]+)px\)/)?.[1] ?? 0), opacity: Number(style.opacity), top: rect.top + scrollY, height: rect.height };
      });
    });
    const out = await sample();
    assert.ok(out.every((frame, i) => !i || frame.blur >= out[i - 1].blur && frame.opacity <= out[i - 1].opacity));
    assert.equal(out.at(-1).blur, 6);
    assert.ok(out.every(frame => frame.top === out[0].top && frame.height === out[0].height), 'defocus changed article geometry');
    assert.equal(await page.evaluate(() => window.__chapterAnimations.at(-1).animation.effect.getTiming().duration), 80);
    await finish(); await phase('chapter-arrive');
    await landed(href);
    assert.equal(await page.evaluate(() => document.activeElement.id), decodeURIComponent(href.slice(1)));
    const incoming = await sample();
    assert.ok(incoming.every((frame, i) => !i || frame.blur <= incoming[i - 1].blur && frame.opacity >= incoming[i - 1].opacity));
    assert.equal(incoming.at(-1).blur, 0);
    assert.ok(incoming.every(frame => frame.top === incoming[0].top && frame.height === incoming[0].height), 'focus changed article geometry');
    assert.equal(await page.evaluate(() => window.__chapterAnimations.at(-1).animation.effect.getTiming().duration), 140);
    await page.evaluate(() => { window.__chapterAnimations.at(-1).animation.currentTime = 70; });
    await page.screenshot({ path: '/tmp/sloray-chapter-focusing.png' });
    await finish(); await clean();
    await page.goBack(); await page.waitForFunction(scroll => location.hash === '' && scrollY === scroll, before.scroll);
    await page.goForward(); await landed(href);

    // Re-clicking the current hash returns to the heading without another history entry.
    const entries = await page.evaluate(() => history.length);
    await page.evaluate(() => scrollTo({ top: 0, behavior: 'instant' }));
    await target.click(); await phase('chapter-away');
    await finish(); await phase('chapter-arrive'); await landed(href);
    await finish(); await clean();
    assert.equal(await page.evaluate(() => history.length), entries);

    // A dynamic heading can rebuild the list while the original link is defocusing.
    const rebuilt = page.locator('reading-toc a').last();
    const linked = await rebuilt.getAttribute('href');
    await rebuilt.evaluate(link => {
      link.click();
      window.__chapterLink = link;
      const heading = document.createElement('h2');
      heading.textContent = '动态附录';
      document.querySelector('.reading-content > .prose').append(heading);
    });
    await page.waitForFunction(() => !window.__chapterLink.isConnected);
    await finish(); await phase('chapter-arrive'); await landed(linked);
    assert.equal(await page.evaluate(() => document.activeElement.id), decodeURIComponent(linked.slice(1)));
    await finish(); await clean();

    // A second click replaces a pending chapter without committing its old URL.
    await page.locator('reading-toc a').first().click(); await phase('chapter-away');
    await page.evaluate(() => { window.__oldChapter = window.__chapterAnimations.at(-1).animation; });
    await page.locator('reading-toc a').nth(1).click();
    assert.equal(await page.evaluate(() => window.__oldChapter.playState), 'idle');
    await finish(); await phase('chapter-arrive'); await finish(); await clean();
    const latest = await page.locator('reading-toc a').nth(1).getAttribute('href');
    assert.equal(await page.evaluate(() => location.hash), latest);

    // Preference changes commit the latest pending destination and restore paint.
    await page.locator('reading-toc a').first().click(); await phase('chapter-away');
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const first = await page.locator('reading-toc a').first().getAttribute('href');
    await page.waitForFunction(hash => location.hash === hash, first); await clean();
    const count = await page.evaluate(() => window.__chapterAnimations.length);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.locator('reading-toc summary').click();
    assert.equal(await page.locator('reading-toc summary svg').first().getAttribute('data-icon'), 'segment');
    await target.click();
    await landed(href); await clean();
    assert.equal(await page.evaluate(() => window.__chapterAnimations.length), count);
    assert.equal(await page.locator('reading-toc details').getAttribute('open'), null);
    await page.screenshot({ path: '/tmp/sloray-chapter-mobile.png' });

    // Leaving the article while departure is pending must never jump back later.
    await page.setViewportSize({ width: 1280, height: 900 });
    await page.emulateMedia({ reducedMotion: 'no-preference' });
    await page.locator('reading-toc a').first().click(); await phase('chapter-away');
    await page.getByRole('link', { name: '主页', exact: true }).click();
    await page.waitForURL(origin + '/');
    assert.equal(await page.evaluate(() => window.__chapterAnimations.at(-1).animation.playState), 'idle');
    console.log('PASS 目录 80ms 失焦/140ms 聚焦、直接定位、历史与焦点、重复点击、目录重建、连续跳转、减少动态效果和离页取消');
  } finally { await context.close(); }
}
