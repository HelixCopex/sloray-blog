import { testDockFeedback } from './dock-feedback-browser.mjs';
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
  for (let stage = 0; stage < 3; stage++) {
    await finishStage(page);
    await page.evaluate(() => new Promise(requestAnimationFrame));
  }
  await page.waitForFunction(() => !document.querySelector('site-dock[data-moving], .dock-motion-layer'));
}
async function finishStage(page) {
  await page.evaluate(() => document.querySelector('site-dock').getAnimations({subtree:true}).filter(a => a.id.startsWith('dock-')).forEach(a => a.finish()));
}
async function shape(page, selector = '.dock-base-surface') {
  return page.locator(selector).evaluate(el => {
    const a = el.getAnimations().find(a => a.id === 'dock-shape');
    return a && {frames:a.effect.getKeyframes(),timing:a.effect.getTiming(),rect:el.getBoundingClientRect().toJSON()};
  });
}
async function smoothShape(page) {
  const samples = await page.locator('.dock-base-surface').evaluate(el => {
    const animation = el.getAnimations().find(animation => animation.id === 'dock-shape');
    const previous = animation.currentTime, duration = Number(animation.effect.getTiming().duration);
    try {
      return [0, 1000 / 60, ...Array.from({length:20}, (_, index) => duration * (index + 1) / 20)]
        .sort((a,b) => a-b).map(time => {
          animation.currentTime = time;
          return {time,height:el.getBoundingClientRect().height};
        });
    } finally { animation.currentTime = previous; }
  });
  const start = samples[0].height, delta = samples.at(-1).height - start;
  const progress = samples.map(sample => (sample.height - start) / delta);
  check(progress[1] > 0 && progress[1] < .05, 'Dock edge jumps in its first frame: ' + JSON.stringify(samples));
  check(progress.every((value,index) => !index || value >= progress[index-1]), 'Dock shape reverses or overshoots: ' + JSON.stringify(samples));
  check(progress.every((value,index) => !index || value - progress[index-1] < .2), 'Dock edge has a large frame step: ' + JSON.stringify(samples));
  console.log(`PASS Dock ${delta > 0 ? 'grow' : 'shrink'} ${Math.abs(delta).toFixed(1)}px: first 60Hz frame ${(progress[1]*100).toFixed(2)}%, monotonic edges`);
}
async function primary(page) {
  return page.locator('[data-dock-section=primary] a, [data-dock-section=primary-actions] > *').evaluateAll(nodes => nodes.map(node => ({key:node.dataset.dockKey,rect:node.getBoundingClientRect().toJSON()})));
}
async function unchangedPrimary(page, before) {
  const after = await primary(page);
  check(before.length === after.length && before.every((item, i) => item.key === after[i].key && ['x','y','width','height'].every(key => Math.abs(item.rect[key] - after[i].rect[key]) < .1)), 'expansion moved an existing bottom icon');
}
async function singleColumn(page) {
  const boxes = await page.locator(selector).evaluateAll(nodes => nodes.filter(node => node.checkVisibility()).map(node => ({
    ...node.getBoundingClientRect().toJSON(), overflow: Boolean(node.closest('.dock-overflow-items')),
  })));
  check(boxes.every(box => Math.abs(box.x - boxes[0].x) < 1 && box.width >= 48 && box.height >= 48), 'Dock is not one column with 48px targets');
  check(boxes.every((box, i) => !i || Math.abs(box.y - boxes[i-1].bottom - (box.overflow === boxes[i-1].overflow ? 8 : 12)) < 1), 'Dock has uneven gaps within a group');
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
    const homeHeight = (await page.locator('.dock-base-surface').boundingBox()).height;
    await page.evaluate(() => { window.__dockHome = document.querySelector('[data-dock-key=home]'); });
    await navigate(page, origin, '/posts/browser-seed');
    let motion = await shape(page);
    check(motion && Number.parseFloat(motion.frames[0].height) === homeHeight && Number.parseFloat(motion.frames.at(-1).height) > homeHeight, 'article did not grow the Dock');
    check(motion.timing.easing === 'cubic-bezier(0.2, 0, 0, 1)', 'Dock shape does not use the shared standard easing');
    await smoothShape(page);
    check(await page.evaluate(() => window.__dockHome === document.querySelector('[data-dock-key=home]') && !window.__dockHome.getAnimations().some(a => a.id === 'dock-item-enter')), 'retained home node reentered');
    await page.evaluate(() => document.querySelector('site-dock').getAnimations({subtree:true}).filter(a => a.id.startsWith('dock-')).forEach(a => { a.currentTime = 100; }));
    motion = await shape(page);
    check(motion.rect.height > homeHeight && motion.rect.height < Number.parseFloat(motion.frames.at(-1).height), 'Dock has no intermediate shape');
    check(await page.locator('[data-like]').evaluate(el => Number(getComputedStyle(el).opacity) > 0 && Number(getComputedStyle(el).opacity) < 1), 'new action did not fade in');
    await page.screenshot({path:'/tmp/sloray-dock-growing.png'});
    await finish(page); await singleColumn(page);
    check(await page.locator('[data-like]').evaluate(el => el.getBoundingClientRect().y < document.querySelector('[data-dock-section=navigation] a').getBoundingClientRect().y), 'desktop overflow should follow all pinned actions');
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
    check(await page.locator('.dock-ghost').first().evaluate(el => {
      const a = el.getAnimations().find(a => a.id === 'dock-item-exit');
      return a.effect.getTiming().duration === 200 && Number.parseFloat(getComputedStyle(el).filter.slice(5)) > 0 && a.effect.getKeyframes().at(-1).filter === 'blur(24px)' && getComputedStyle(el).transform === 'none';
    }), 'removed action did not quickly dissolve through blur without sliding');
    await page.screenshot({path:'/tmp/sloray-dock-dissolving.png'});
    await finish(page);

    // A large action-count change amplifies the old first-frame jump; reverse it before settling.
    await page.evaluate(() => document.addEventListener('astro:before-swap', event => {
      const nav = event.newDocument.querySelector('[data-dock-section=navigation]');
      for (let index = 0; index < 9; index++) {
        const link = nav.lastElementChild.cloneNode(true);
        link.dataset.dockKey = `many-actions-${index}`;
        link.setAttribute('aria-label', `多按钮导航 ${index}`); nav.append(link);
      }
    }, {capture:true,once:true}));
    await navigate(page, origin, '/posts/browser-seed');
    motion = await shape(page);
    check(Number.parseFloat(motion.frames.at(-1).height) - Number.parseFloat(motion.frames[0].height) > 300,
      'large Dock fixture did not grow enough to expose first-frame jumps');
    await smoothShape(page);
    await page.evaluate(() => document.querySelector('site-dock').getAnimations({subtree:true})
      .filter(animation => animation.id.startsWith('dock-')).forEach(animation => { animation.currentTime = 100; }));
    const interruptedShape = await page.locator('.dock-base-surface').boundingBox();
    await navigate(page, origin, '/');
    const resumedShape = await page.locator('.dock-base-surface').boundingBox();
    check(['x','y','width','height'].every(key => Math.abs(interruptedShape[key] - resumedShape[key]) < 1),
      'navigation during Dock growth jumped to a previous endpoint');
    await smoothShape(page); await finish(page); await singleColumn(page);

    await page.setViewportSize({width:390,height:844});
    await page.waitForFunction(() => !document.querySelector('[data-dock-toggle]').hidden);
    await navigate(page, origin, '/posts/browser-seed'); await finish(page);
    await navigate(page, origin, '/');
    const clippedAt = await page.locator('[data-dock-key=home]').evaluate(home => {
      const dock = home.closest('site-dock');
      const animations = dock.getAnimations({subtree:true}).filter(a => a.id.startsWith('dock-'));
      if (!animations.some(a => a.id === 'dock-item-move')) throw new Error('expected the mobile Dock to shrink');
      return [0, 50, 100, 150].filter(time => {
        animations.forEach(animation => { animation.currentTime = time; });
        const {left, top, height} = home.getBoundingClientRect();
        return !home.contains(document.elementFromPoint(left + 4, top + height / 2));
      });
    });
    check(!clippedAt.length, 'retained mobile home icon clipped while Dock shrinks at ms: ' + clippedAt.join(', '));
    console.log('PASS 390px Dock 收缩，主页按钮左缘在 0/50/100/150ms 均可命中');
    await finish(page);
    const before = await primary(page), collapsed = await page.locator('.dock-base-surface').boundingBox();
    const oldToggle = await page.locator('[data-dock-toggle]').boundingBox();
    await page.locator('[data-dock-toggle]').evaluate(el => el.click());
    check(await page.locator('site-dock').getAttribute('data-disclosure') === 'moving' && !await page.locator('.dock-overflow-items').isVisible(), 'extra options appeared before the toggle travelled');
    const startToggle = await page.locator('[data-dock-toggle]').boundingBox();
    check(Math.abs(oldToggle.x - startToggle.x) < 1 && Math.abs(oldToggle.y - startToggle.y) < 1, 'toggle jumped at detachment');
    await unchangedPrimary(page, before);
    await page.evaluate(() => document.querySelector('site-dock').getAnimations({subtree:true}).filter(a => a.id.startsWith('dock-')).forEach(a => { a.currentTime = 100; }));
    const travelling = await page.locator('[data-dock-toggle]').boundingBox();
    check(travelling.x > oldToggle.x && travelling.x < 369, 'toggle has no travelling middle frame');
    await unchangedPrimary(page, before);
    await page.screenshot({path:'/tmp/sloray-dock-toggle-travelling.png'});
    await finishStage(page);
    await page.waitForFunction(() => document.querySelector('site-dock').dataset.disclosure === 'open');
    const opening = await shape(page, '.dock-rail-surface');
    check(opening && Number.parseFloat(opening.frames[0].height) === 66 && Number.parseFloat(opening.frames.at(-1).height) > 66, 'rail did not unfold after the toggle arrived');
    check(await page.locator('.dock-overflow-items [data-dock-key=home], .dock-overflow-items [data-dock-key=search], .dock-overflow-items [data-like], .dock-overflow-items [data-comment-open]').count() === 0, 'primary icons were duplicated into the rail');
    await page.evaluate(() => document.querySelector('site-dock').getAnimations({subtree:true}).filter(a => a.id.startsWith('dock-')).forEach(a => { a.currentTime = 100; }));
    const middle = await page.locator('.dock-rail-surface').boundingBox();
    check(middle.height > 66 && middle.height < Number.parseFloat(opening.frames.at(-1).height), 'rail expansion has no intermediate shape');
    await unchangedPrimary(page, before);
    await page.screenshot({path:'/tmp/sloray-dock-extra-rail-unfolding.png'});
    await finish(page);
    const expanded = await page.locator('.dock-rail-surface').boundingBox();
    check(expanded.width === 66 && Math.abs(expanded.x + expanded.width - 378) < 1, 'extra options are not in the right-side rail');
    const base = await page.locator('.dock-base-surface').boundingBox();
    check(base.x === collapsed.x && base.width === collapsed.width - 56, 'base capsule did not release only its toggle slot');
    await unchangedPrimary(page, before);
    await page.screenshot({path:'/tmp/sloray-dock-mobile-rail.png'});
    await page.locator('[data-dock-toggle]').press('Escape');
    check(await page.locator('site-dock').getAttribute('data-disclosure') === 'moving' && await page.locator('.dock-overflow-items').evaluate(el => el.hidden && el.inert), 'closing did not immediately disable extra options');
    await finish(page);
    await unchangedPrimary(page, before);
    // Reverse travel in flight, without revealing any extras or jumping to an endpoint.
    await page.locator('[data-dock-toggle]').evaluate(el => el.click());
    await page.evaluate(() => document.querySelector('site-dock').getAnimations({subtree:true}).filter(a => a.id.startsWith('dock-')).forEach(a => { a.currentTime = 80; }));
    const interrupted = await page.locator('[data-dock-toggle]').boundingBox();
    await page.locator('[data-dock-toggle]').evaluate(el => el.click());
    const restarted = await page.locator('[data-dock-toggle]').boundingBox();
    check(['x','y','width','height'].every(key => Math.abs(interrupted[key] - restarted[key]) < 1), 'rapid reversal jumps to an old endpoint');
    await finish(page);
    check(await page.locator('.dock-overflow-items').evaluate(el => el.hidden), 'cancelled travel later revealed extras');
    await page.locator('[data-dock-toggle]').evaluate(el => el.click());
    // Navigation cancels the old stage and restores the remembered expansion on the new page.
    await navigate(page, origin, '/posts/browser-seed');
    check(await page.locator('[data-dock-toggle]').getAttribute('aria-expanded') === 'true', 'navigation forgot the chosen expansion');
    await finish(page);
    check((await page.locator('.dock-base-surface').boundingBox()).width === 234, 'remembered article expansion changed the base options');
    const articlePrimary = await primary(page);
    await page.reload();
    await page.locator('site-dock[data-ready][data-expanded=true]').waitFor();
    await unchangedPrimary(page, articlePrimary);
    await page.setViewportSize({width:1280,height:900});
    await page.waitForFunction(() => document.querySelector('[data-dock-toggle]').hidden);
    await page.setViewportSize({width:390,height:844});
    await page.waitForFunction(() => document.querySelector('site-dock').dataset.expanded === 'true');
    check(await page.locator('[data-like], [data-comment-open]').evaluateAll(nodes => nodes.every(node => node.checkVisibility() && !node.closest('.dock-overflow-items'))), 'opening removed article actions from the bottom bar');
    await page.locator('[data-dock-toggle]').press('Escape'); await finish(page);
    await page.setViewportSize({width:320,height:320});
    check(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'Dock overflows a 320px viewport');
    await page.evaluate(() => {
      const nav = document.querySelector('[data-dock-section=navigation]');
      for (let i = 0; i < 16; i++) { const a = nav.lastElementChild.cloneNode(true); a.dataset.dockKey = `long-${i}`; a.setAttribute('aria-label', `测试导航 ${i}`); a.hidden = true; nav.append(a); }
    });
    await page.locator('[data-dock-toggle]').evaluate(el => el.click()); await finishStage(page);
    await page.waitForFunction(() => document.querySelector('site-dock').dataset.disclosure === 'open');
    check(await page.locator('.dock-overflow-items').evaluate(el => el.scrollHeight > el.clientHeight && getComputedStyle(el).overflowY === 'auto'), 'long rail lost scrolling during expansion');
    await finish(page);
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
    console.log('PASS Dock 模糊溶解/分阶段侧栏/图标原位、切页/刷新/跨断点展开记忆、长栏滚动/焦点及减少动态效果');
  } finally { await context.close(); }
  const fallback = await browser.newContext({javaScriptEnabled:false,viewport:{width:320,height:568}});
  try {
    const page = await fallback.newPage(); await page.goto(origin + '/search');
    check(await page.locator('site-dock nav a').evaluateAll(nodes => nodes.every(node => node.checkVisibility())), 'no-JavaScript navigation hides links');
    const clearance = await page.locator('footer.site').evaluate(footer =>
      document.querySelector('site-dock').getBoundingClientRect().top - footer.getBoundingClientRect().bottom);
    check(clearance > 0, 'footer overlaps the Dock with JavaScript disabled');
    console.log('PASS 无脚本手机 Dock 链接可用，页脚可见');
  } finally { await fallback.close(); }
  await testDockFeedback(browser, origin);
}
