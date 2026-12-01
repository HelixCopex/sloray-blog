import assert from 'node:assert/strict';

const selector = '[data-page-loader]';

async function navigate(page, path) {
  await page.evaluate(href => {
    const link = document.createElement('a');
    link.href = href;
    document.body.append(link);
    link.click();
    link.remove();
  }, path);
}

// Take ownership of a real browser request until the assertion releases it.
async function hold(page, url) {
  const { promise, resolve } = Promise.withResolvers();
  await page.route(url, resolve, { times: 1 });
  return { request: promise };
}

export async function testPageLoader(browser, origin) {
  const context = await browser.newContext({ reducedMotion: 'no-preference' });
  await context.addInitScript(selector => {
    let start = 0;
    window.__loaderShows = [];
    document.addEventListener('astro:before-preparation', () => {
      start = performance.now();
    }, {capture: true});
    new MutationObserver(records => {
      for (const {target} of records) {
        if (target.matches(selector) && !target.hidden) window.__loaderShows.push(performance.now() - start);
      }
    }).observe(document, {subtree: true, attributes: true, attributeFilter: ['hidden']});
  }, selector);
  try {
    const page = await context.newPage();
    const indicator = page.locator(selector);
    // This eager image blocks window.load but leaves HTML, styles and scripts usable.
    const initial = await hold(page, origin + '/loader-test-image.svg');
    await page.route(origin + '/', async route => {
      const response = await route.fetch();
      const html = (await response.text()).replace('</body>', '<img src="/loader-test-image.svg" width="1" height="1" alt=""></body>');
      await route.fulfill({response, body: html});
    }, {times: 1});
    await page.goto(origin, {waitUntil: 'domcontentloaded'});
    const image = await initial.request;
    await indicator.waitFor({state: 'visible', timeout: 8000});
    assert.ok(await page.evaluate(() => window.__loaderShows[0] >= 1999), 'initial loader appeared before two seconds');
    const shapes = await indicator.evaluate(el => {
      const morph = el.getAnimations({subtree:true}).find(a => a.effect.getKeyframes().some(f => f.clipPath));
      if (!morph) return [];
      const time = morph.currentTime;
      const shapes = [0, 1 / 14, 1 / 7].map(progress => {
        morph.currentTime = Number(morph.effect.getTiming().duration) * progress;
        return getComputedStyle(morph.effect.target).clipPath;
      });
      morph.currentTime = time;
      return shapes;
    });
    assert.equal(new Set(shapes).size, 3, 'slow initial load did not interpolate between distinct shapes');
    await image.fulfill({contentType: 'image/svg+xml', body: '<svg xmlns="http://www.w3.org/2000/svg"/>'});
    await page.waitForLoadState('load');
    await indicator.waitFor({state: 'hidden'});
    await page.emulateMedia({reducedMotion: 'reduce'});

    const slow = origin + '/posts/browser-seed?loader=slow';
    const first = await hold(page, slow);
    await navigate(page, slow);
    const pending = await first.request;
    await indicator.waitFor({state: 'visible', timeout: 8000});
    const times = await page.evaluate(() => window.__loaderShows);
    assert.equal(times.length, 2);
    assert.ok(times[1] >= 1999, 'navigation loader appeared before two seconds');
    assert.ok(await indicator.evaluate(el => el.getAnimations({subtree:true}).every(a => a.effect.getTiming().iterations !== Infinity)), 'reduced motion still loops');
    assert.ok(await indicator.evaluate(el => el.closest('[role=status]').textContent.trim()), 'loader was not announced');

    // The new navigation supersedes the held one. Its fast response never needs a loader.
    const fast = origin + '/toc-page?loader=fast';
    await navigate(page, fast);
    await page.waitForURL(fast);
    await indicator.waitFor({state: 'hidden'});
    await pending.abort();
    // Observe past the fast request's deadline to catch timers left behind after completion.
    await page.evaluate(() => new Promise(resolve => setTimeout(resolve, 2100)));
    assert.equal(await page.evaluate(() => window.__loaderShows.length), 2, 'fast or superseded navigation left a loader timer');

    // Allow a slow AJAX navigation to complete, too.
    const next = origin + '/posts/browser-seed?loader=complete';
    const last = await hold(page, next);
    await navigate(page, next);
    const response = await last.request;
    await indicator.waitFor({state: 'visible', timeout: 8000});
    await response.continue();
    await page.waitForURL(next);
    await indicator.waitFor({state: 'hidden'});
    console.log(`PASS 慢首屏及切页分别在 ${Math.round(times[0])}ms / ${Math.round(times[1])}ms 显示 Loader，快速切页、取消、完成及减少动态效果`);
  } finally { await context.close(); }
}
