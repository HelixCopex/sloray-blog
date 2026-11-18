import assert from 'node:assert/strict';

export async function testScrollAndDockRules(page, origin) {
  await page.setViewportSize({ width: 1280, height: 768 });
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto(origin + '/posts/toc-guide');
  await page.locator('reading-toc[data-ready=true]').waitFor();

  const wheel = () => page.evaluate(async () => {
    window.scrollTo(0, 0);
    const values = [];
    const event = new WheelEvent('wheel', { deltaY: 360, bubbles: true, cancelable: true, composed: true });
    document.querySelector('main').dispatchEvent(event);
    for (let i = 0; i < 14; i++) {
      await new Promise(requestAnimationFrame);
      values.push(scrollY);
    }
    return { captured: event.defaultPrevented, values };
  });
  const normal = await wheel();
  assert.ok(normal.captured && normal.values.some(y => y > 0 && y < 360) && normal.values.at(-1) === 360, JSON.stringify(normal));
  await page.emulateMedia({ reducedMotion: 'reduce' });
  assert.equal((await wheel()).captured, false);
  await page.emulateMedia({ reducedMotion: 'no-preference' });

  const chapter = page.getByRole('navigation', { name: '章节', exact: true }).getByRole('link', { name: '第三章', exact: true });
  const samples = await chapter.evaluate(async link => {
    const values = [];
    link.click();
    for (let i = 0; i < 40; i++) {
      await new Promise(requestAnimationFrame);
      values.push(scrollY);
    }
    return { values, hash: location.hash, focus: document.activeElement.id };
  });
  const end = samples.values.at(-1);
  assert.ok(samples.values.some(y => y > 100 && y < end - 100), JSON.stringify(samples));
  assert.equal(samples.hash, await chapter.getAttribute('href'));
  assert.equal(samples.focus, decodeURIComponent(samples.hash.slice(1)));
  await page.goBack();
  await page.waitForFunction(() => location.hash === '' && scrollY === 0);

  await page.goto(origin + '/admin/themes');
  await page.locator('theme-workbench[data-bound=true]').waitFor();
  await page.locator('#theme-name').fill('Dock 分组验证');
  await page.locator('#theme-dock-page').selectOption('post-editor');
  await page.getByRole('checkbox', { name: '搜索', exact: true }).uncheck();
  await page.getByRole('checkbox', { name: '返回顶部', exact: true }).check();
  await page.getByRole('checkbox', { name: '主页', exact: true }).uncheck();
  await page.getByRole('checkbox', { name: '保存', exact: true }).uncheck();
  await page.getByRole('checkbox', { name: '发布', exact: true }).uncheck();
  await page.getByRole('checkbox', { name: '关于', exact: true }).check();
  await page.getByRole('checkbox', { name: '管理后台', exact: true }).check();
  await page.getByRole('checkbox', { name: '外观', exact: true }).check();
  await page.getByRole('checkbox', { name: '媒体选择器', exact: true }).check();
  await page.getByRole('button', { name: '保存主题', exact: true }).click();
  await page.getByText('主题已保存。点击启用可发布到全站。', { exact: true }).waitFor();
  await page.getByRole('button', { name: '启用主题', exact: true }).click();
  await page.getByText('主题已启用。公开页面刷新后生效。', { exact: true }).waitFor();

  await page.setViewportSize({ width: 320, height: 780 });
  await page.goto(origin + '/admin/posts/new');
  const dock = page.locator('site-dock[data-ready]');
  const search = dock.locator('[data-dock-key=search]');
  const up = dock.getByRole('button', { name: '返回顶部' });
  assert.equal(await search.isVisible(), false);
  assert.equal(await up.isVisible(), true);
  assert.equal(await dock.getByRole('button', { name: '保存草稿' }).isVisible(), false);
  assert.equal(await dock.getByRole('link', { name: '主页', exact: true }).isVisible(), false);
  assert.ok(await dock.locator('.dock-kept-items').evaluate(el => el.scrollWidth > el.clientWidth));
  assert.equal(await dock.locator('.dock-kept-items a[aria-label="关于"]').count(), 1);
  assert.equal(await dock.getByRole('button', { name: '发布文章' }).isVisible(), false);
  await dock.getByRole('button', { name: '展开导航' }).click();
  await search.waitFor({ state: 'visible' });
  assert.equal(await dock.getByRole('button', { name: '保存草稿' }).isVisible(), true);
  assert.equal(await dock.getByRole('button', { name: '发布文章' }).isVisible(), true);
  assert.equal(await dock.getByRole('link', { name: '主页', exact: true }).isVisible(), true);
  await dock.getByRole('button', { name: '收起导航' }).click();
  await search.waitFor({ state: 'hidden' });
  await page.setViewportSize({ width: 1280, height: 768 });
  assert.equal(await search.getAttribute('data-mobile-overflow'), '');
  assert.equal(await search.evaluate(el => getComputedStyle(el).boxShadow), 'none');
  const kept = await dock.locator('.dock-kept-items').boundingBox();
  const extra = await dock.locator('.dock-overflow-items').boundingBox();
  assert.ok(extra.y > kept.y + kept.height);
  assert.equal(await dock.locator('.dock-overflow-surface').evaluate(el => getComputedStyle(el, '::before').content), '""');
  assert.equal(await up.getAttribute('data-mobile-overflow'), null);
  await page.goto(origin);
  assert.equal(await dock.locator('[data-dock-key=search]').getAttribute('data-mobile-overflow'), null);
  await page.goto(origin + '/admin/themes');
  await page.getByRole('button', { name: '恢复默认', exact: true }).click();
  await page.getByText('已恢复默认主题，主题库仍保留。', { exact: true }).waitFor();
  console.log('PASS 普通滚轮和目录锚点的平滑中间帧、减少动态效果、锚点焦点与历史，以及主题按页面分组手机 Dock、桌面下方连线胶囊');
}
