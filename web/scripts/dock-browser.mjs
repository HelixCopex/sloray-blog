function check(value, message) { if (!value) throw new Error(message); }
const selector = 'site-dock nav a, .dock-context > *, .dock-tools > *, [data-dock-toggle]';

async function navigate(page, origin, path) {
  await page.evaluate(href => {
    const link = document.createElement('a'); link.href = href; document.body.append(link); link.click(); link.remove();
  }, path);
  await page.waitForURL(origin + path);
  await page.waitForFunction(() => !document.querySelector('#content[data-page-motion]'));
}
async function finish(page) {
  await page.evaluate(() => document.querySelector('site-dock').getAnimations({subtree:true}).filter(a => a.id.startsWith('dock-')).forEach(a => a.finish()));
  await page.waitForFunction(() => !document.querySelector('site-dock[data-moving], .dock-motion-layer'));
}
async function shape(page) {
  return page.locator('.dock-surface').evaluate(el => {
    const a = el.getAnimations().find(a => a.id === 'dock-shape');
    return a && {frames:a.effect.getKeyframes(),timing:a.effect.getTiming(),rect:el.getBoundingClientRect().toJSON()};
  });
}
async function singleColumn(page) {
  const boxes = await page.locator(selector).evaluateAll(nodes => nodes.filter(node => node.checkVisibility()).map(node => node.getBoundingClientRect().toJSON()));
  check(boxes.every(box => Math.abs(box.x - boxes[0].x) < 1 && box.width >= 48 && box.height >= 48), 'Dock is not one column with 48px targets');
  check(boxes.every((box, i) => !i || Math.abs(box.y - boxes[i-1].bottom - 8) < 1), 'Dock still has separate sections or uneven gaps');
}

export async function testDock(browser, origin) {
  const context = await browser.newContext({viewport:{width:1280,height:900},reducedMotion:'no-preference'});
  await context.addInitScript(() => {
    // Exercise persistence through the remove/append fallback as well as the real router.
    Element.prototype.moveBefore = undefined;
    window.__dockAnimations = [];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function(frames, options) {
      const animation = animate.call(this, frames, options);
      if (options?.id?.startsWith('dock-')) {
        animation.pause(); animation.currentTime = 0;
        window.__dockAnimations.push(animation);
      }
      return animation;
    };
  });
  const page = await context.newPage(), errors = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await page.goto(origin);
    await page.locator('site-dock[data-ready]').waitFor();
    await singleColumn(page);
    const homeHeight = (await page.locator('.dock-surface').boundingBox()).height;
    await page.evaluate(() => { window.__dockHome = document.querySelector('[data-dock-key=home]'); });
    await navigate(page, origin, '/posts/browser-seed');
    let motion = await shape(page);
    check(motion && Number.parseFloat(motion.frames[0].height) === homeHeight && Number.parseFloat(motion.frames.at(-1).height) > homeHeight, 'article did not grow the Dock');
    check(motion.timing.easing === 'cubic-bezier(0.05, 0.7, 0.1, 1)', 'Dock shape does not use MD3 easing');
    check(await page.evaluate(() => window.__dockHome === document.querySelector('[data-dock-key=home]') && !window.__dockHome.getAnimations().some(a => a.id === 'dock-item-enter')), 'retained home node reentered');
    await page.evaluate(() => document.querySelector('site-dock').getAnimations({subtree:true}).filter(a => a.id.startsWith('dock-')).forEach(a => { a.currentTime = 100; }));
    motion = await shape(page);
    check(motion.rect.height > homeHeight && motion.rect.height < Number.parseFloat(motion.frames.at(-1).height), 'Dock has no intermediate shape');
    check(await page.locator('[data-like]').evaluate(el => Number(getComputedStyle(el).opacity) > 0 && Number(getComputedStyle(el).opacity) < 1), 'new action did not fade in');
    await page.screenshot({path:'/tmp/sloray-dock-growing.png'});
    await finish(page); await singleColumn(page);
    await navigate(page, origin, '/posts/toc-guide');
    check(await page.evaluate(() => !document.querySelector('site-dock').getAnimations({subtree:true}).some(a => a.id.startsWith('dock-'))), 'unchanged action set reentered or reshaped');
    await page.evaluate(() => { window.__leavingLike = document.querySelector('[data-like]').getBoundingClientRect().toJSON(); });
    await navigate(page, origin, '/');
    check(await page.locator('.dock-ghost').count() === 2 && await page.locator('site-dock [data-like], site-dock [data-comment-open]').count() === 0, 'removed actions did not leave paint-only exit copies');
    check(await page.locator('.dock-motion-layer').evaluate(el => el.inert && el.getAttribute('aria-hidden') === 'true' && !el.querySelector('[id],[data-dock-key],a[href]')), 'exit copies expose duplicate actions or focus targets');
    check(await page.evaluate(() => {
      const ghost = document.querySelector('.dock-ghost'), box = ghost.getBoundingClientRect();
      return Math.abs(box.x - window.__leavingLike.x) < 1 && Math.abs(box.y - window.__leavingLike.y) < 1 && ghost.querySelector('use').getAttribute('href') === '#mi-favorite';
    }), 'exit copy lost its icon or jumped from the original action');
    await page.evaluate(() => document.querySelectorAll('.dock-ghost').forEach(el => el.getAnimations().forEach(a => { a.currentTime = 100; })));
    check(await page.locator('.dock-ghost').first().evaluate(el => Number(getComputedStyle(el).opacity) > 0 && Number(getComputedStyle(el).opacity) < 1), 'removed action did not fade out');
    await finish(page);

    await page.setViewportSize({width:390,height:844});
    await page.waitForFunction(() => !document.querySelector('[data-dock-toggle]').hidden);
    const collapsed = await page.locator('.dock-surface').boundingBox();
    await page.locator('[data-dock-toggle]').evaluate(el => el.click());
    const opening = await shape(page);
    check(opening.rect.width === collapsed.width && Math.abs(opening.rect.x - collapsed.x) < 1 && Math.abs(opening.rect.y - collapsed.y) < 1, 'opening jumps before its first frame');
    await page.evaluate(() => document.querySelector('site-dock').getAnimations({subtree:true}).filter(a => a.id.startsWith('dock-')).forEach(a => { a.currentTime = 100; }));
    await page.screenshot({path:'/tmp/sloray-dock-mobile-morphing.png'});
    await finish(page); await singleColumn(page);
    const expanded = await page.locator('.dock-surface').boundingBox();
    check(expanded.width === 66 && Math.abs(expanded.x + expanded.width - 378) < 1, 'mobile expansion is not a right-side rail');
    await page.screenshot({path:'/tmp/sloray-dock-mobile-rail.png'});
    await page.locator('[data-dock-toggle]').press('Escape');
    await page.evaluate(() => document.querySelector('site-dock').getAnimations({subtree:true}).filter(a => a.id.startsWith('dock-')).forEach(a => { a.currentTime = 80; }));
    const interrupted = await page.locator('.dock-surface').boundingBox();
    await page.locator('[data-dock-toggle]').evaluate(el => el.click());
    const restarted = await page.locator('.dock-surface').boundingBox();
    check(['x','y','width','height'].every(key => Math.abs(interrupted[key] - restarted[key]) < 1), 'rapid reversal jumps to an old endpoint');
    await finish(page);
    // Navigation interrupts an expanded rail and ends as the correct collapsed article Dock.
    await navigate(page, origin, '/posts/browser-seed');
    check(await page.locator('[data-dock-toggle]').getAttribute('aria-expanded') === 'false', 'navigation left the rail expanded');
    await finish(page);
    check((await page.locator('.dock-surface').boundingBox()).width === 290, 'article collapsed Dock has the wrong number of options');
    await page.setViewportSize({width:320,height:320});
    check(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'Dock overflows a 320px viewport');
    await page.evaluate(() => {
      const nav = document.querySelector('site-dock nav');
      for (let i = 0; i < 16; i++) { const a = nav.lastElementChild.cloneNode(true); a.dataset.dockKey = `long-${i}`; a.setAttribute('aria-label', `测试导航 ${i}`); a.hidden = true; nav.append(a); }
    });
    await page.locator('[data-dock-toggle]').evaluate(el => el.click()); await finish(page);
    check(await page.locator('.dock-items').evaluate(el => el.scrollHeight > el.clientHeight && getComputedStyle(el).overflowY === 'auto'), 'long rail does not scroll');
    const toggle = await page.locator('[data-dock-toggle]').boundingBox();
    check(toggle.y >= 0 && toggle.y + toggle.height <= 320, 'long rail hides its collapse button');
    await page.locator('site-dock nav a').last().focus();
    await page.keyboard.press('Escape');
    check(await page.locator('.dock-ghost').count() < 16, 'offscreen rail items escaped into the exit layer');
    await finish(page);
    check(await page.locator('[data-dock-toggle]').evaluate(el => document.activeElement === el), 'collapse did not restore focus');
    await page.locator('[data-dock-toggle]').evaluate(el => el.click());
    await page.emulateMedia({reducedMotion:'reduce'});
    await page.waitForFunction(() => !document.querySelector('site-dock[data-moving], .dock-motion-layer'));
    await page.mouse.click(150, 20);
    check(await page.locator('[data-dock-toggle]').getAttribute('aria-expanded') === 'false', 'outside click did not collapse the rail');
    await navigate(page, origin, '/');
    check(await page.evaluate(() => !document.querySelector('site-dock').getAnimations({subtree:true}).some(a => a.id.startsWith('dock-'))), 'reduced motion still animates Dock geometry');
    await page.setViewportSize({width:1280,height:900});
    await page.waitForFunction(() => document.querySelector('[data-dock-toggle]').hidden);
    await singleColumn(page);
    check(errors.length === 0, 'Dock browser errors: ' + errors.join('; '));
    console.log('PASS Dock 连续单列、手机右侧展开、按钮进出/栏体中间帧、快速反向/切页、320px 长栏滚动/焦点、减少动态效果与旧浏览器持久化');
  } finally { await context.close(); }
  const fallback = await browser.newContext({javaScriptEnabled:false,viewport:{width:320,height:568}});
  try {
    const page = await fallback.newPage(); await page.goto(origin);
    check(await page.locator('site-dock nav a').evaluateAll(nodes => nodes.every(node => node.checkVisibility())), 'no-JavaScript navigation hides links');
  } finally { await fallback.close(); }
}
