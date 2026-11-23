import assert from 'node:assert/strict';

async function testDockDuringSwap(page, origin) {
  for (const width of [1440, 785]) {
    await page.setViewportSize({ width, height: 849 });
    await page.goto(origin + '/posts/toc-guide');
    await page.locator('site-dock[data-ready]').waitFor();
    await page.evaluate(() => {
      const samples = window.__scrollbarSwap = [];
      const sample = stage => {
        const root = document.documentElement;
        const { x, width } = document.querySelector('.dock-base-surface').getBoundingClientRect();
        samples.push({ stage, x, center: x + width / 2,
          enabled: root.hasAttribute('data-overlay-scrollbars'), gutter: getComputedStyle(root).scrollbarGutter });
      };
      document.addEventListener('astro:before-swap', event => {
        sample('before');
        const swap = event.swap;
        event.swap = () => { swap(); sample('inside'); };
      }, { capture: true, once: true });
      document.addEventListener('astro:after-swap', () => {
        sample('after');
        function paint() {
          sample('paint');
          if (samples.length < 27) requestAnimationFrame(paint);
        }
        requestAnimationFrame(paint);
      }, { once: true });
      document.querySelector('site-dock [data-dock-key=home]').click();
    });
    await page.waitForURL(origin + '/');
    await page.waitForFunction(() => window.__scrollbarSwap?.length === 27);
    const samples = await page.evaluate(() => window.__scrollbarSwap);
    const axis = width < 1000 ? 'center' : 'x';
    assert.ok(samples.every(sample => sample.enabled && sample.gutter === 'auto' && Math.abs(sample[axis] - samples[0][axis]) < 1), JSON.stringify(samples));
  }
  console.log('PASS 1440px 与 785px 切页前、交换中及动画阶段均保持覆盖式滚动条，Dock 无横向偏移');
}

export async function testScrollAndDockRules(page, origin) {
  const footer = page.locator('body > footer.site');
  await page.goto(origin + '/search');
  await page.locator('site-dock[data-ready]').waitFor();
  for (const width of [1280, 390]) {
    await page.setViewportSize({ width, height: 844 });
    const bounds = await footer.evaluate(element => ({
      bottom: element.getBoundingClientRect().bottom,
      margin: parseFloat(getComputedStyle(element).marginBlockEnd),
      dockTop: document.querySelector('site-dock').getBoundingClientRect().top,
      viewport: innerHeight,
    }));
    assert.ok(Math.abs(bounds.bottom + bounds.margin - bounds.viewport) <= 1, `short page footer at ${width}px: ${JSON.stringify(bounds)}`);
    if (width === 390) assert.ok(bounds.bottom <= bounds.dockTop, 'footer overlaps the mobile Dock');
  }

  await page.setViewportSize({ width: 1280, height: 768 });
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto(origin + '/posts/toc-guide');
  await page.locator('reading-toc[data-ready=true]').waitFor();
  assert.ok(await footer.evaluate(element => element.getBoundingClientRect().top >= innerHeight), 'long page footer is below the fold');
  const pageScrollbar = page.getByRole('scrollbar', { name: '页面滚动' });
  const opacity = () => pageScrollbar.evaluate(track => getComputedStyle(track).opacity);
  const idle = () => page.waitForFunction(() => getComputedStyle(document.querySelector('[data-page-scrollbar]')).opacity === '0');
  const pageWidth = await page.locator('main').evaluate(main => main.getBoundingClientRect().width);
  await page.mouse.move(400, 120);
  await idle();
  await pageScrollbar.hover();
  assert.equal(await opacity(), '1');
  await page.mouse.move(400, 120);
  const animation = await page.waitForFunction(() => {
    const scrollbar = document.querySelector('[data-page-scrollbar]');
    const fade = scrollbar.getAnimations().find(animation => animation.transitionProperty === 'opacity');
    if (!fade) return false;
    fade.pause();
    const duration = Number(fade.effect.getTiming().duration);
    fade.currentTime = duration / 3;
    return { duration, opacity: Number(getComputedStyle(scrollbar).opacity), easing: getComputedStyle(scrollbar).transitionTimingFunction };
  });
  const fade = await animation.jsonValue();
  assert.ok(fade.opacity > 0 && fade.opacity < 1, JSON.stringify(fade));
  assert.ok(Math.abs(fade.duration - 10000 / Math.sqrt(3800)) < 1, JSON.stringify(fade));
  assert.match(fade.easing, /^linear\(/);
  await pageScrollbar.hover();
  assert.equal(await opacity(), '1');
  await page.mouse.move(400, 120);
  await idle();
  await pageScrollbar.press('End');
  await page.waitForFunction(() => document.querySelector('[data-page-scrollbar]').getAttribute('aria-valuenow') === '100');
  assert.ok(await footer.evaluate(element => {
    const { top, bottom } = element.getBoundingClientRect();
    return top >= 0 && bottom <= innerHeight + 1;
  }), 'long page footer is reachable at the end');
  console.log('PASS 短页页脚贴近视口底部、避让手机 Dock，长文页脚随正文滚动到底部');
  await pageScrollbar.press('Home');
  await page.waitForFunction(() => window.scrollY === 0 && !document.querySelector('[data-page-scrollbar]').hasAttribute('data-recent-activity'));
  assert.equal(await opacity(), '1');
  await pageScrollbar.evaluate(track => track.blur());
  await idle();
  assert.equal(await page.locator('main').evaluate(main => main.getBoundingClientRect().width), pageWidth);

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
  assert.equal(await opacity(), '1');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  assert.equal((await wheel()).captured, false);
  await idle();
  assert.equal(await pageScrollbar.evaluate(track => getComputedStyle(track).transitionDuration), '0s');
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  console.log('PASS 页面滚动条空闲隐藏、悬停与滚动显示、键盘保持可见、Fast Effects 淡出和中断、减少动态效果及宽度稳定');

  const chapter = page.getByRole('navigation', { name: '章节', exact: true }).getByRole('link', { name: '第三章', exact: true });
  const samples = await chapter.evaluate(async link => {
    const values = [];
    const before = scrollY;
    let interrupted = false;
    link.click();
    for (let i = 0; i < 40; i++) {
      await new Promise(requestAnimationFrame);
      values.push(scrollY);
      if (!interrupted && location.hash === link.hash) {
        interrupted = true;
        document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0 }));
      }
    }
    const heading = document.getElementById(link.dataset.headingId);
    return { before, values, hash: location.hash, focus: document.activeElement.id, top: heading.getBoundingClientRect().top };
  });
  const end = samples.values.at(-1);
  assert.ok(end > samples.before + 1000 && samples.values.every(y => Math.abs(y - samples.before) <= 1 || Math.abs(y - end) <= 1), JSON.stringify(samples));
  assert.ok(samples.top >= -1 && samples.top <= 64, JSON.stringify(samples));
  assert.equal(samples.hash, await chapter.getAttribute('href'));
  assert.equal(samples.focus, decodeURIComponent(samples.hash.slice(1)));
  await page.goBack();
  await page.waitForFunction(() => location.hash === '' && scrollY === 0);

  await testDockDuringSwap(page, origin);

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
  const capsule = await dock.locator('.dock-overflow-surface').evaluate(el => {
    const scrollport = el.closest('.dock-items');
    scrollport.scrollTop = scrollport.scrollHeight;
    const bounds = el.getBoundingClientRect();
    const last = [...el.parentElement.querySelectorAll('[data-dock-key]')].filter(item => item.checkVisibility()).at(-1);
    return {
      connector: getComputedStyle(el, '::before').content, bottom: bounds.bottom, clip: scrollport.getBoundingClientRect().bottom,
      last: last.getBoundingClientRect().bottom,
      radius: parseFloat(getComputedStyle(el).borderBottomLeftRadius), width: bounds.width,
    };
  });
  assert.equal(capsule.connector, 'none');
  assert.ok(capsule.bottom <= capsule.clip + 1 && Math.abs(capsule.bottom - capsule.last - 4) < 1 && capsule.radius >= capsule.width / 2, JSON.stringify(capsule));
  assert.equal(await up.getAttribute('data-mobile-overflow'), null);
  await page.goto(origin);
  assert.equal(await dock.locator('[data-dock-key=search]').getAttribute('data-mobile-overflow'), null);
  await page.goto(origin + '/admin/themes');
  await page.getByRole('button', { name: '恢复默认', exact: true }).click();
  await page.getByText('已恢复默认主题，主题库仍保留。', { exact: true }).waitFor();
  console.log('PASS 滚轮仍有平滑中间帧、目录直接定位且鼠标按下后不丢失落点、公开页页脚与 Dock 分组');
}
