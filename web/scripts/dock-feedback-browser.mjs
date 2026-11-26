function check(value, message) { if (!value) throw new Error(message); }

async function settle(control) {
  await control.evaluate(el => Promise.all(el.getAnimations({subtree:true})
    .filter(animation => animation instanceof CSSTransition)
    .map(animation => animation.finished.catch(() => {}))));
}
async function scale(control) {
  return control.evaluate(el => Number.parseFloat(getComputedStyle(el).scale) || 1);
}
async function center(page, control) {
  const box = await control.boundingBox();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await settle(control);
}
async function transition(control, property, pseudo) {
  return control.evaluate((el, {property,pseudo}) => {
    const style = getComputedStyle(el, pseudo);
    const properties = style.transitionProperty.split(',').map(value => value.trim());
    const index = properties.indexOf(property);
    const durations = style.transitionDuration.split(',').map(value => value.trim());
    const easings = style.transitionTimingFunction.match(/cubic-bezier\([^)]*\)|steps\([^)]*\)|[^,]+/g).map(value => value.trim());
    return {duration:durations[index % durations.length],easing:easings[index % easings.length]};
  }, {property,pseudo});
}
async function hover(page, control) {
  await center(page, control);
  const state = await control.evaluate(el => {
    const style = getComputedStyle(el), layer = getComputedStyle(el,'::before');
    return {opacity:Number(layer.opacity),rotation:getComputedStyle(el.querySelector('.icon')).rotate,
      position:style.position,overflow:style.overflow,layerPosition:layer.position,
      width:Number.parseFloat(layer.width),height:Number.parseFloat(layer.height),
      controlWidth:el.clientWidth,controlHeight:el.clientHeight,
      insets:[layer.top,layer.right,layer.bottom,layer.left]};
  });
  check(Math.abs(state.opacity - .08) < .001, 'Dock hover state differs across links and buttons: ' + JSON.stringify(state));
  check(state.rotation === 'none' || Number.parseFloat(state.rotation) === 0, 'Dock hover still has a special icon rotation');
  check(state.position !== 'static' && state.layerPosition === 'absolute'
    && ['hidden','clip'].includes(state.overflow) && state.insets.every(value => Number.parseFloat(value) === 0)
    && Math.abs(state.width - state.controlWidth) < .1 && Math.abs(state.height - state.controlHeight) < .1,
    'Dock hover layer escapes its control: ' + JSON.stringify(state));
  const timing = await transition(control, 'opacity', '::before');
  check(timing.duration === '0.2s' && timing.easing === 'cubic-bezier(0.2, 0, 0, 1)', 'Dock hover does not use the shared timing: ' + JSON.stringify(timing));
}

export async function testDockFeedback(browser, origin) {
  const context = await browser.newContext({viewport:{width:1280,height:900},reducedMotion:'no-preference'});
  const page = await context.newPage(), errors = [];
  page.on('pageerror', error => errors.push(error.message));
  try {
    await page.goto(origin + '/login');
    await page.locator('input[name=email]').fill('admin@example.com');
    await page.locator('input[name=password]').fill('a-test-only-password');
    await page.getByRole('button',{name:'登录',exact:true}).click();
    await page.waitForURL('**/admin/posts');
    await page.goto(origin + '/posts/browser-seed');
    await page.locator('site-dock[data-ready]').waitFor();
    await page.waitForFunction(() => !document.querySelector('[data-like]').disabled);
    await page.locator('[data-dock-key=edit-resource]').waitFor();
    const header = page.locator('.reading-header');
    const stats = header.getByRole('status');
    const likes = stats.locator('[data-like-count]');
    const initialLikes = await likes.textContent();
    check(/^\d+$/.test(initialLikes) && Number(await stats.locator('[data-view-count]').textContent()) > 0,
      'article header did not render both counters');
    check(await stats.locator('svg[data-icon=preview], svg[data-icon=favorite]').count() === 2,
      'article counters are missing their icons');
    check(!(await header.innerText()).includes('测试站长') && await page.locator('.discussion [data-stats]').count() === 0,
      'article author or discussion counters are still displayed');
    const home = page.locator('[data-dock-key=home]');
    const back = page.locator('[data-back-top]');
    const like = page.locator('[data-like]');
    const controls = [];
    for (const control of await page.locator('site-dock nav a, site-dock .dock-tool').all()) {
      if (await control.isVisible()) controls.push(control);
    }
    const normal = await back.boundingBox();
    for (const control of controls) {
      await hover(page, control);
      await page.mouse.down();
      await settle(control);
      check(Math.abs(await scale(control) - .9) < .001, 'held Dock control did not shrink');
      check(await control.locator('.touch-ripple').count() === 0, 'Dock press still emits an expanding ripple');
      // Releasing outside exercises cancellation without activating navigation, likes or dialogs.
      await page.mouse.move(900, 20); await page.mouse.up(); await settle(control);
      check(await scale(control) === 1, 'release outside left a Dock control pressed');
    }
    // Selected actions keep their fill while the same state layer appears in either palette.
    const initiallyLiked = await like.getAttribute('aria-pressed') === 'true';
    if (!initiallyLiked) {
      await like.click();
      await page.waitForFunction(() => document.querySelector('[data-like]').getAttribute('aria-pressed') === 'true'
        && !document.querySelector('[data-like]').disabled);
      check(await likes.textContent() === String(Number(initialLikes) + 1), 'liking did not update the article header');
    }
    for (const colorScheme of ['light','dark']) {
      await page.emulateMedia({colorScheme}); await page.mouse.move(900, 20); await settle(like);
      const selected = await like.evaluate(el => ({background:getComputedStyle(el).backgroundColor,
        color:getComputedStyle(el).color,radius:getComputedStyle(el).borderRadius}));
      for (const control of controls) await hover(page, control);
      await hover(page, like);
      const hovered = await like.evaluate(el => ({background:getComputedStyle(el).backgroundColor,
        color:getComputedStyle(el).color,radius:getComputedStyle(el).borderRadius}));
      check(JSON.stringify(selected) === JSON.stringify(hovered), `selected like lost its fill on ${colorScheme} hover`);
    }
    if (!initiallyLiked) {
      await like.click();
      await page.waitForFunction(() => document.querySelector('[data-like]').getAttribute('aria-pressed') === 'false'
        && !document.querySelector('[data-like]').disabled);
      check(await likes.textContent() === initialLikes, 'unliking did not restore the article header count');
      console.log('PASS 文章页首图标计数、作者隐藏、评论区无计数、点赞和取消点赞同步');
    }
    await center(page, back); await page.mouse.down(); await settle(back);
    const held = await back.boundingBox();
    check(Math.abs(held.width / normal.width - .9) < .001 && Math.abs(held.height / normal.height - .9) < .001,
      'press scaled only the icon instead of the complete button');
    await page.screenshot({path:'/tmp/sloray-dock-pressed.png'});
    // Holding remains pressed after all animations finish; release returns to the original size.
    await page.evaluate(() => new Promise(requestAnimationFrame));
    check(Math.abs(await scale(back) - .9) < .001, 'held button rebounded before release');
    await page.mouse.up(); await settle(back);
    check(await scale(back) === 1, 'mouse release did not restore the button');
    await page.mouse.move(900, 20);
    await back.focus(); await page.keyboard.down('Space'); await settle(back);
    check(Math.abs(await scale(back) - .9) < .001, 'keyboard press does not match pointer press');
    await page.keyboard.up('Space'); await settle(back);
    check(await scale(back) === 1, 'keyboard release left the button pressed');
    await back.evaluate(el => { el.blur(); el.disabled = true; });
    await center(page, back); await page.mouse.down(); await settle(back);
    check(await scale(back) === 1 && await back.evaluate(el => Number(getComputedStyle(el,'::before').opacity)) === 0,
      'disabled Dock button has hover or press feedback');
    await page.mouse.up(); await back.evaluate(el => { el.disabled = false; });

    // Theme tokens must reach the actual effects, including distinct press and release timings.
    await page.locator('site-dock').evaluate(el => {
      for (const [name,value] of Object.entries({'--dock-hover-duration':'123ms','--dock-hover-easing':'linear',
        '--dock-press-scale':'.82','--dock-press-duration':'73ms','--dock-release-duration':'137ms'})) el.style.setProperty(name,value);
    });
    for (const control of [home,back]) {
      await center(page, control);
      check((await transition(control,'opacity','::before')).duration === '0.123s'
        && (await transition(control,'opacity','::before')).easing === 'linear', 'Dock hover ignores theme tokens');
      await page.mouse.down(); await settle(control);
      check(Math.abs(await scale(control) - .82) < .001 && (await transition(control,'scale')).duration === '0.073s',
        'Dock press ignores scale or duration tokens');
      await page.mouse.move(900, 20); await page.mouse.up(); await settle(control);
      check(await scale(control) === 1 && (await transition(control,'scale')).duration === '0.137s', 'Dock release ignores duration token');
    }
    await page.locator('site-dock').evaluate(el => el.removeAttribute('style'));
    await page.emulateMedia({reducedMotion:'reduce'});
    await center(page, back); await page.mouse.down();
    check(await scale(back) === 1 && await back.evaluate(el => getComputedStyle(el).transitionDuration) === '0s',
      'reduced motion still scales or animates Dock presses');
    await page.mouse.move(900, 20); await page.mouse.up();
    check(errors.length === 0, 'Dock feedback browser errors: ' + errors.join('; '));
    console.log('PASS Dock 管理员编辑入口/全部控件状态层边界、深浅色选中 hover、鼠标/键盘按压与释放、禁用/减少动态效果和 Token');
  } finally { await context.close(); }
}
