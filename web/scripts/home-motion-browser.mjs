import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { chromium } from 'playwright';
import { previewHtml } from '../src/lib/theme.mjs';
import { homeFixture } from './home-motion-fixture.mjs';
import { testScrollHistory } from './scroll-history-browser.mjs';

const sky = '/wallpaper/sky.svg';
const meadow = '/wallpaper/meadow.svg';
const wallpaper = 'site-wallpaper[data-src]';

function observeFrames() {
  const samples = window.wallpaperSamples = new WeakMap();
  const sample = () => {
    const layer = document.querySelector('site-wallpaper[data-src]');
    if (layer) {
      if (!samples.has(layer)) samples.set(layer, { frames: [] });
      const history = samples.get(layer);
      history.fade ??= layer.getAnimations({ subtree: true }).find(animation => animation.id === 'wallpaper-reveal');
      const opacity = Number(getComputedStyle(layer, '::before').opacity);
      if (history.frames.at(-1) !== opacity) {
        history.frames.push(opacity);
        if (opacity === 1) history.opaqueAt = document.timeline.currentTime;
      }
    }
    requestAnimationFrame(sample);
  };
  requestAnimationFrame(sample);
  window.listDurations = new WeakMap();
  document.addEventListener('animationstart', event => {
    if (event.animationName === 'home-list-in') {
      window.listDurations.set(event.target, getComputedStyle(event.target).animationDuration);
    }
  });
  window.companionFocusLog = [];
  const animate = Element.prototype.animate;
  Element.prototype.animate = function(frames, options) {
    const animation = animate.call(this, frames, options);
    if (options?.id?.startsWith('companion-focus-')) {
      window.companionFocusLog.push({
        id: options.id,
        tag: this.tagName.toLowerCase(),
        frames: Array.isArray(frames) ? frames : [],
      });
    }
    return animation;
  };
}

async function verifyFade(page) {
  await page.waitForFunction(() => window.wallpaperSamples.get(document.querySelector('site-wallpaper'))?.frames.at(-1) === 1);
  const { frames, duration, elapsed } = await page.locator(wallpaper).evaluate(el => {
    const { frames, fade, opaqueAt } = window.wallpaperSamples.get(el);
    return { frames, duration: fade?.effect.getTiming().duration, elapsed: opaqueAt - fade?.startTime };
  });
  assert.equal(frames[0], 0);
  assert.ok(frames.some(value => value > 0 && value < 1), 'wallpaper skipped intermediate frames');
  assert.ok(frames.every((value, i) => !i || value > frames[i - 1]), 'wallpaper replayed or flashed');
  assert.equal(duration, 500);
  assert.ok(elapsed >= duration - 16, `wallpaper became fully opaque after ${elapsed}ms`);
  assert.deepEqual(await page.locator(wallpaper).evaluate(el => {
    return [getComputedStyle(el, '::before').filter, getComputedStyle(el, '::after').opacity];
  }), ['blur(6px)', '0.05']);
  return frames.length;
}

async function checkCards(page, mobile) {
  const cards = page.locator('.post-timeline .post-card');
  const first = cards.first().getByRole('link', { name: '带封面文章', exact: true });
  const second = cards.last().getByRole('link', { name: '无封面文章', exact: true });
  for (const card of await cards.all()) {
    await card.scrollIntoViewIfNeeded();
    assert.equal(await card.getByRole('link').count(), 1);
    assert.ok(await card.evaluate(el => {
      const link = el.querySelector('a');
      const box = el.getBoundingClientRect();
      const text = el.querySelector('.post-card-text').getBoundingClientRect();
      const pill = el.querySelector('.post-card-date').getBoundingClientRect();
      const cover = el.querySelector('.post-card-cover')?.getBoundingClientRect();
      const li = el.closest('li');
      const liRect = li.getBoundingClientRect();
      const rail = getComputedStyle(li, '::before');
      const hasRail = rail.content !== 'none' && rail.content !== '';
      const railEnd = parseFloat(rail.insetInlineEnd || rail.right);
      const railWidth = parseFloat(rail.borderInlineEndWidth || rail.borderRightWidth) || 0;
      const railX = liRect.right - railEnd - railWidth / 2;
      const pillCenterX = (pill.left + pill.right) / 2;
      const textOverlapsPill = Math.min(text.right, pill.right) - Math.max(text.left, pill.left) > 0.5
        && Math.min(text.bottom, pill.bottom) - Math.max(text.top, pill.top) > 0.5;
      const pillOverCover = !cover || (Math.min(cover.right, pill.right) - Math.max(cover.left, pill.left) > 1
        && Math.min(cover.bottom, pill.bottom) - Math.max(cover.top, pill.top) > 1);
      return document.elementFromPoint(box.right - 8, box.top + box.height / 2)?.closest('a') === link
        && document.elementFromPoint(pillCenterX, (pill.top + pill.bottom) / 2)?.closest('a') === link
        && pill.left >= box.left - 0.5 && pill.right <= box.right + 0.5
        && pill.top >= box.top - 0.5 && pill.bottom <= box.bottom + 0.5
        && !textOverlapsPill && pillOverCover
        && (!hasRail || Math.abs(railX - pillCenterX) <= 2.5);
    }), 'card link, behind-card timeline alignment, or floating date capsule geometry failed');
  }
  await first.focus();
  await page.keyboard.press('Tab');
  assert.ok(await second.evaluate(el => el === document.activeElement));
  await page.keyboard.press('Shift+Tab');
  assert.ok(await first.evaluate(el => el.matches(':focus-visible') && getComputedStyle(el.parentElement).outlineStyle === 'solid'));
  await page.locator('#posts > h2').click();
  const feedback = () => first.evaluate(el => ({
    paint: getComputedStyle(el).getPropertyValue('--card-feedback').trim(),
    date: getComputedStyle(el.closest('li').querySelector('time')).color,
    rail: getComputedStyle(el.closest('li')).getPropertyValue('--timeline-rail').trim(),
  }));
  const idle = await feedback();
  assert.equal(idle.paint, '');
  assert.equal(idle.rail, '');
  const firstPill = first.locator('.post-card-date');
  await first.scrollIntoViewIfNeeded();
  if (mobile) {
    const touch = await page.context().newCDPSession(page);
    for (const target of [first, firstPill]) {
      const box = await target.boundingBox();
      await touch.send('Input.dispatchTouchEvent', {
        type: 'touchStart',
        touchPoints: [{ x: box.x + Math.min(30, box.width / 2), y: box.y + Math.min(30, box.height / 2) }],
      });
      const pressed = await feedback();
      assert.notEqual(pressed.date, idle.date);
      assert.ok(pressed.rail);
      assert.ok(pressed.paint);
      await touch.send('Input.dispatchTouchEvent', { type: 'touchCancel', touchPoints: [] });
      assert.deepEqual(await feedback(), idle);
    }
    await touch.detach();
  } else {
    await firstPill.hover();
    const hover = await feedback();
    assert.notEqual(hover.date, idle.date);
    assert.ok(hover.rail);
    assert.ok(hover.paint);
    const [tab] = await Promise.all([
      page.context().waitForEvent('page'), firstPill.click({ modifiers: ['ControlOrMeta'] }),
    ]);
    await tab.getByRole('heading', { name: '带封面文章', exact: true }).waitFor();
    await tab.close();
  }
  await page.evaluate(() => { window.companionFocusLog.length = 0; });
  await second.press('Enter');
  await page.locator('.reading-page h1').waitFor();
  assert.equal(new URL(page.url()).pathname, '/posts/plain');
  await page.waitForFunction(() => !document.querySelector('[data-page-motion]'));
  const awayLog = await page.evaluate(() => window.companionFocusLog.slice());
  for (const tag of ['home-masthead', 'footer']) {
    const entry = awayLog.find(item => item.id === 'companion-focus-away' && item.tag === tag);
    assert.ok(entry && entry.frames.at(-1)?.filter?.includes('blur(') && entry.frames.at(-1)?.opacity === 0,
      `home departure did not blur-fade ${tag}: ${JSON.stringify(awayLog)}`);
  }
  assert.ok(awayLog.some(item => item.id === 'companion-focus-arrive' && item.tag === 'footer' && item.frames[0]?.filter?.includes('blur(')),
    `destination arrival did not blur-fade footer: ${JSON.stringify(awayLog)}`);
  await page.evaluate(() => { window.companionFocusLog.length = 0; });
  await page.goBack();
  await first.waitFor();
  await page.waitForFunction(() => !document.querySelector('[data-page-motion]'));
  const backLog = await page.evaluate(() => ({
    log: window.companionFocusLog.slice(),
    clean: [...document.querySelectorAll('body > home-masthead.home-masthead, body > footer.site')].every(el => {
      const style = getComputedStyle(el);
      return style.opacity === '1' && style.filter === 'none' && !el.dataset.pageMotion && !el.style.opacity;
    }),
  }));
  for (const tag of ['home-masthead', 'footer']) {
    const entry = backLog.log.find(item => item.id === 'companion-focus-back-arrive' && item.tag === tag);
    assert.ok(entry && entry.frames[0]?.filter?.includes('blur(') && entry.frames[0]?.opacity === 0,
      `home return did not blur-fade ${tag}: ${JSON.stringify(backLog.log)}`);
  }
  assert.equal(backLog.clean, true, 'masthead or footer remained hidden/blurred after returning home');
}

async function checkRefresh(page, fixture) {
  const widget = page.locator('widget-card', { has: page.locator('[data-kind="tags"]') });
  const button = widget.getByRole('button', { name: '刷新探索标签' });
  const list = widget.locator('a[href="/tags/design"]');
  await list.waitFor();
  const verifyLists = () => page.waitForFunction(() => {
    const loaded = '.home-stream [data-widget-loaded] > ';
    const lists = [...document.querySelectorAll(loaded + ':is(.tag-network, .countdown-widget)')];
    const guestbook = document.querySelector(loaded + '.guestbook');
    return lists.length === 2 && lists.every(el => window.listDurations.get(el) === '0.15s')
      && guestbook && getComputedStyle(guestbook).opacity === '1'
      && getComputedStyle(guestbook).animationName === 'none' && !window.listDurations.has(guestbook);
  });
  await verifyLists();
  await page.waitForFunction(() => !document.querySelector('[data-widget-placeholder]'));
  const heading = await widget.getByRole('heading').elementHandle();
  const gate = Promise.withResolvers();
  const before = fixture.refreshes;
  await fixture.control('fail-tags');
  fixture.refreshGate = gate.promise;
  try {
    await button.press('Enter');
    await page.waitForFunction(() => !!document.querySelector('widget-card[aria-busy="true"]'));
    await page.keyboard.press('Enter');
    await page.keyboard.press('Space');
    assert.ok(await button.evaluate(el => el === document.activeElement && el.ariaDisabled === 'true'));
    gate.resolve();
    await page.locator('.toast[data-kind="error"]').waitFor();
    assert.equal(fixture.refreshes - before, 1);
    assert.ok(await list.isVisible());
    assert.ok(await button.evaluate(el => el === document.activeElement && !el.ariaDisabled));
  } finally {
    gate.resolve();
    await fixture.control('restore-tags');
  }
  const previousList = await list.elementHandle();
  await page.keyboard.press('Enter');
  await page.locator('.toast[data-kind="success"]').waitFor();
  await page.waitForFunction(el => !el.isConnected, previousList);
  assert.equal(fixture.refreshes - before, 2);
  assert.ok(await heading.evaluate(el => el.isConnected));
  assert.ok(await button.evaluate(el => el === document.activeElement && !el.ariaDisabled));
  assert.ok(await list.evaluate(el => el.getBoundingClientRect().height >= 48));
  await verifyLists();
}

async function checkHome(browser, fixture, options) {
  const { origin, theme } = fixture;
  theme.background.image_url = sky;
  await fixture.saveTheme();
  const context = await browser.newContext(options);
  const page = await context.newPage();
  await page.addInitScript(observeFrames);
  const image = Promise.withResolvers(), deferred = Promise.withResolvers();
  fixture.wallpaperGate = image.promise;
  fixture.deferredGate = deferred.promise;
  try {
    await page.goto(origin, { waitUntil: 'domcontentloaded' });
    await page.locator(wallpaper + '[data-state="loading"]').waitFor();
    assert.equal(await page.locator(wallpaper).evaluate(el => getComputedStyle(el, '::before').opacity), '0');
    assert.equal(await page.locator('#page-content').evaluate(el => getComputedStyle(el).opacity), '1');
    await page.getByRole('link', { name: '带封面文章' }).click({ trial: true });
    for (const text of ['首页引言', '首屏便笺', '动效发布日', '留言引导语']) assert.ok(await page.getByText(text, { exact: true }).isVisible());
    const corner = () => page.screenshot({ clip: { x: 0, y: 0, width: 1, height: 1 } });
    const solid = await corner();
    deferred.resolve();
    await page.getByText('首屏测试留言', { exact: true }).waitFor();
    const tagLink = page.locator('widget-card a[href="/tags/design"]');
    await tagLink.waitFor();
    const original = await page.locator(wallpaper).elementHandle();
    image.resolve();
    await page.waitForFunction(() => window.wallpaperSamples.get(document.querySelector('site-wallpaper'))?.frames.some(v => v > 0 && v < 1));
    await tagLink.evaluate(el => el.click());
    await page.waitForURL('**/tags/design');
    assert.ok(await original.evaluate(el => el === document.querySelector('site-wallpaper')));
    assert.equal(await page.locator('a.post-card-inner').count(), 0);
    const cold = await verifyFade(page);
    assert.notDeepEqual(await corner(), solid);
    await page.goBack();
    await page.locator('.home-stream').waitFor();
    await page.goForward();
    await page.waitForURL('**/tags/design');
    await page.goBack();
    await tagLink.waitFor();
    assert.ok(await original.evaluate(el => el === document.querySelector('site-wallpaper')));
    assert.equal(await verifyFade(page), cold);

    const transfers = fixture.imageBodies.get(sky);
    await page.reload({ waitUntil: 'domcontentloaded' });
    const warm = await verifyFade(page);
    assert.equal(fixture.imageBodies.get(sky), transfers, 'reload downloaded the cached wallpaper again');
    const mastheadAtTop = await page.locator('home-masthead').evaluate(el => {
      const wrap = el.querySelector('.home-masthead-wallpaper');
      const media = el.querySelector('.home-masthead-wallpaper-media');
      const hostRect = el.getBoundingClientRect();
      const wrapRect = wrap.getBoundingClientRect();
      const wrapStyle = getComputedStyle(wrap);
      const mediaStyle = getComputedStyle(media);
      return {
        position: wrapStyle.position,
        masked: (wrapStyle.maskImage || wrapStyle.getPropertyValue('-webkit-mask-image') || '').includes('linear-gradient'),
        contained: wrapRect.top >= hostRect.top - 1 && wrapRect.bottom <= hostRect.bottom + 1
          && wrapRect.left >= hostRect.left - 1 && wrapRect.right <= hostRect.right + 1,
        opacity: Number(mediaStyle.opacity),
        transform: mediaStyle.transform,
      };
    });
    assert.equal(mastheadAtTop.position, 'absolute');
    assert.equal(mastheadAtTop.masked, true);
    assert.equal(mastheadAtTop.contained, true);
    assert.equal(mastheadAtTop.opacity, 1);
    await page.evaluate(() => window.scrollTo({ top: 120, behavior: 'instant' }));
    await page.waitForFunction(() => Number(document.querySelector('home-masthead')?.style.getPropertyValue('--masthead-progress')) > 0.2);
    const mastheadMid = await page.locator('.home-masthead-wallpaper-media').evaluate(el => getComputedStyle(el).transform);
    assert.notEqual(mastheadMid, mastheadAtTop.transform);
    await page.evaluate(() => window.scrollTo({ top: 300, behavior: 'instant' }));
    await page.waitForFunction(() => document.querySelector('home-masthead')?.getBoundingClientRect().bottom <= 24);
    await page.evaluate(() => window.scrollTo({ top: 0, behavior: 'instant' }));
    await page.waitForFunction(() => Number(document.querySelector('home-masthead')?.style.getPropertyValue('--masthead-progress')) === 0);
    await checkCards(page, options.hasTouch);
    await checkRefresh(page, fixture);

    theme.background.image_url = meadow;
    await fixture.saveTheme();
    await tagLink.click();
    await page.waitForURL('**/tags/design');
    await page.locator(wallpaper + `[data-src="${meadow}"]`).waitFor();
    await verifyFade(page);
    theme.background.image_url = '/wallpaper/missing.svg';
    await fixture.saveTheme();
    await page.goBack();
    await page.locator(wallpaper + '[data-state="error"]').waitFor();
    assert.equal(await page.locator(wallpaper).evaluate(el => getComputedStyle(el, '::before').opacity), '0');
    await page.evaluate(() => scrollTo(0, 0));
    // The image can fail while the returning page is still animating its surface.
    await page.waitForFunction(() => scrollY === 0
      && !document.querySelector('#page-content[data-page-motion], #page-surface[data-surface-motion]'));
    assert.deepEqual(await corner(), solid);
    console.log(`PASS ${options.viewport.width}px 首页，冷载 ${cold} 帧、热缓存 ${warm} 帧，换图、站内往返、整卡链接、局部刷新与焦点`);
  } finally {
    image.resolve(); deferred.resolve();
    await context.close();
  }
}

function recordWidgetRequests(page) {
  const requests = [];
  page.on('request', request => {
    if (new URL(request.url()).pathname === '/fragments/widgets') requests.push(request);
  });
  return requests;
}

async function checkStatic(browser, fixture, options) {
  fixture.theme.background.image_url = sky;
  await fixture.saveTheme();
  const context = await browser.newContext(options);
  try {
    const page = await context.newPage();
    const widgetRequests = recordWidgetRequests(page);
    if (options.reducedMotion) await page.addInitScript(observeFrames);
    await page.goto(fixture.origin);
    const staticPaint = el => {
      const style = getComputedStyle(el, '::before');
      return [style.opacity, style.transitionDuration, style.filter, style.backgroundImage.includes('/wallpaper/sky.svg')];
    };
    assert.deepEqual(await page.locator(wallpaper).evaluate(staticPaint), ['1', '0s', 'blur(6px)', true]);
    assert.ok(await page.getByText('动效发布日', { exact: true }).isVisible());
    if (options.javaScriptEnabled === false) {
      assert.equal(widgetRequests.length, 0, 'a scriptless page should not fetch deferred widgets');
      assert.ok(await page.locator('.guestbook-skeleton').isHidden());
      assert.ok(await page.getByRole('link', { name: '带封面文章' }).isVisible());
    } else {
      await page.waitForFunction(() => document.querySelector('site-wallpaper')?.dataset.state === 'ready' &&
        window.wallpaperSamples.has(document.querySelector('site-wallpaper')));
      assert.ok(await page.locator(wallpaper).evaluate(el => {
        const { frames, fade } = window.wallpaperSamples.get(el);
        return !fade && frames.every(value => value === 1);
      }));
      const list = page.locator('widget-card .tag-network');
      await list.waitFor();
      assert.equal(await list.evaluate(el => getComputedStyle(el).animationName), 'none');
      await page.emulateMedia({ reducedMotion: 'no-preference' });
    }
    const css = await readFile(new URL('../src/styles/dock.css', import.meta.url), 'utf8');
    const html = previewHtml(fixture.theme, css, 'light', '', fixture.origin);
    await page.evaluate(html => {
      const preview = document.createElement('iframe');
      preview.setAttribute('sandbox', '');
      preview.srcdoc = html;
      document.body.append(preview);
    }, html);
    assert.deepEqual(await page.frameLocator('iframe').locator('.site-background').evaluate(staticPaint), ['1', '0s', 'blur(6px)', true]);
  } finally { await context.close(); }
}

async function checkDeferredRequests(browser, fixture) {
  const page = await browser.newPage();
  const requests = recordWidgetRequests(page);
  async function checkRequests() {
    await page.waitForFunction(() => document.querySelector('widget-card[data-widget-deferred]') &&
      [...document.querySelectorAll('widget-card')].every(card => card.querySelector('[data-widget-loaded]:not([data-widget-error])')));
    const sources = await page.locator('widget-card[data-widget-deferred]').evaluateAll(cards =>
      cards.map(card => new URL(card.dataset.source, location.href).href));
    assert.ok(sources.length > 0);
    assert.ok(requests.every(request => request.method() === 'GET'));
    assert.deepEqual(requests.map(request => request.url()).sort(), sources.sort(), 'each deferred card should fetch its fragment once');
    assert.equal(await page.locator('link[rel="preload"][as="fetch"][href*="/_server-islands/"]').count(), 0);
  }
  const note = fixture.theme.layout.home_rows.find(row => row.kind === 'widgets').widgets.find(widget => widget.kind === 'note');
  const originalText = note.text;
  try {
    await page.goto(fixture.origin);
    await checkRequests();
    await page.locator('widget-card a[href="/tags/design"]').click();
    await page.getByRole('heading', { name: '标签：设计' }).waitFor();
    requests.length = 0;
    await page.goBack();
    await checkRequests();
    // Larger props still fit the coordinate-only fragment GET.
    note.text = '首页便笺'.repeat(200);
    await fixture.saveTheme();
    requests.length = 0;
    await page.reload();
    await checkRequests();
    console.log('PASS 首页首次访问、返回及刷新时，每个延迟小组件只发出一次片段 GET');
  } finally {
    note.text = originalText;
    await fixture.saveTheme();
    await page.close();
  }
}

async function checkDeferredComposer(browser, fixture) {
  const page = await browser.newPage();
  const gate = Promise.withResolvers();
  fixture.deferredGate = gate.promise;
  try {
    await page.goto(fixture.origin, { waitUntil: 'domcontentloaded' });
    const card = page.locator('widget-card:has([data-kind="messages"])');
    await card.locator('[data-widget-placeholder]').waitFor();
    await card.locator('.guestbook-compose > summary').click();
    const field = card.locator('textarea[name="body"]');
    await field.fill('延迟加载期间的留言草稿');
    await field.focus();
    const original = await field.elementHandle();
    gate.resolve();
    await card.getByText('首屏测试留言', { exact: true }).waitFor();
    assert.equal(await field.inputValue(), '延迟加载期间的留言草稿');
    assert.ok(await original.evaluate(el => el.isConnected && el === document.activeElement));
    assert.equal(await card.locator('[data-widget-placeholder]').count(), 0);
    assert.equal(await card.locator('.guestbook-skeleton').count(), 0);
    console.log('PASS 留言初始加载保留已打开的表单、草稿和输入焦点');
  } finally {
    gate.resolve();
    await page.close();
  }
}

async function checkDeferredDisconnect(browser, fixture) {
  const page = await browser.newPage();
  const gate = Promise.withResolvers();
  fixture.deferredGate = gate.promise;
  const messages = request => new URL(request.url()).pathname === '/fragments/widgets' &&
    new URL(request.url()).searchParams.get('widget') === '3';
  try {
    await Promise.all([
      page.waitForRequest(messages),
      page.goto(fixture.origin, { waitUntil: 'domcontentloaded' }),
    ]);
    await Promise.all([
      page.waitForEvent('requestfailed', messages),
      page.locator('widget-card a[href="/tags/design"]').click(),
    ]);
    await page.getByRole('heading', { name: '标签：设计' }).waitFor();
    console.log('PASS 离开首页时中止未完成的留言片段请求');
  } finally {
    gate.resolve();
    await page.close();
  }
}

const fixture = await homeFixture();
let browser;
try {
  browser = await chromium.launch();
  await checkDeferredRequests(browser, fixture);
  await checkDeferredComposer(browser, fixture);
  await checkDeferredDisconnect(browser, fixture);
  await testScrollHistory(browser, fixture.origin);
  for (const options of [
    { viewport: { width: 1440, height: 900 } },
    { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true },
  ]) await checkHome(browser, fixture, options);
  await checkStatic(browser, fixture, { reducedMotion: 'reduce' });
  await checkStatic(browser, fixture, { javaScriptEnabled: false });
  console.log('PASS 减少动态效果、无 JavaScript 与沙盒主题预览的静态回退');
} finally {
  try { await browser?.close(); } finally { await fixture.close(); }
}
