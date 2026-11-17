import assert from 'node:assert/strict';

async function sample(dialog, progress) {
  return dialog.evaluate((node, progress) => {
    const animations = node.getAnimations({subtree:true}).filter(animation => animation.id.startsWith('dialog-'));
    for (const animation of animations) { animation.pause(); animation.currentTime = (node.dataset.dialogPhase === 'opening' ? 400 : 200) * progress; }
    const rect = selector => {
      const {x,y,width,height} = node.querySelector(selector).getBoundingClientRect();
      return {x,y,width,height};
    };
    return {surface:rect('.dialog-morph-surface'), icon:rect('.dialog-morph-icon'),
      contentTransform:getComputedStyle(node.querySelector('.action-dialog-content')).transform,
      modal:node.matches(':modal'),
      timing:animations.filter(animation => animation.id !== 'dialog-content').map(animation => animation.effect.getTiming()),
    };
  }, progress);
}
async function finish(dialog) {
  await dialog.evaluate(node => node.getAnimations({subtree:true}).filter(animation => animation.id.startsWith('dialog-')).forEach(animation => animation.finish()));
}
function near(actual, expected) {
  for (const key of ['x','y','width','height']) assert.ok(Math.abs(actual[key]-expected[key]) <= 1.1, `${key}: ${actual[key]} != ${expected[key]}`);
}
const geometry = node => { const {x,y,width,height}=node.getBoundingClientRect(); return {x,y,width,height}; };

export async function testDialogMotion(browser, origin, axeSource) {
  const errors = [];
  for (const viewport of [{width:1280,height:900},{width:412,height:823}]) {
    const context = await browser.newContext({viewport,reducedMotion:'no-preference'});
    const page = await context.newPage(); page.on('pageerror', error => errors.push(error.message));
    try {
      await page.goto(origin + '/posts/browser-seed');
      await page.locator('.discussion[data-bound=true]').waitFor();
      if (viewport.width < 1000) {
        await page.locator('[data-dock-toggle]').click();
        await page.waitForFunction(() => document.querySelector('site-dock').dataset.disclosure === 'open' && !document.querySelector('site-dock[data-moving]'));
      }
      for (const kind of ['comment']) {
        const trigger = page.locator(`[data-${kind}-open]`), dialog = page.locator(`[data-${kind}-dialog]`);
        const source = await trigger.evaluate(geometry), sourceIcon = await trigger.locator('.icon').evaluate(geometry);
        await trigger.click();
        const target = await dialog.evaluate(geometry), targetIcon = await dialog.locator('.action-dialog-title > .icon').evaluate(geometry);
        const start = await sample(dialog, 0);
        near(start.surface, source); near(start.icon, sourceIcon);
        for (const timing of start.timing) {
          assert.equal(timing.duration, 400); assert.equal(timing.easing, 'cubic-bezier(0.05, 0.7, 0.1, 1)');
        }
        const middle = await sample(dialog, .5);
        assert.equal(middle.contentTransform, 'none');
        assert.ok(middle.surface.width > source.width && middle.surface.width < target.width);
        near((await sample(dialog, 1)).surface, target); near((await sample(dialog, 1)).icon, targetIcon);
        await finish(dialog);
        await page.waitForFunction(kind => document.querySelector(`[data-${kind}-dialog]`).dataset.dialogPhase === 'open', kind);
        await page.waitForFunction(kind => getComputedStyle(document.querySelector(`[data-${kind}-dialog]`),'::backdrop').backdropFilter === 'blur(8px)', kind);
        assert.equal(await trigger.getAttribute('data-dialog-origin-hidden'), '');
        assert.equal(await dialog.evaluate(node => node.contains(document.activeElement)), true);
        if (kind === 'comment') await page.locator('#comment-body').fill('取消后保留的评论草稿');
        await page.addScriptTag({content:axeSource});
        const audit=await page.evaluate(() => window.axe.run(document,{runOnly:{type:'tag',values:['wcag2a','wcag2aa','wcag21aa']}}));
        assert.deepEqual(audit.violations.map(item => ({id:item.id,targets:item.nodes.map(node => node.target)})), []);
        if (kind === 'comment') await page.screenshot({path:`.dev-cache/dialog-${viewport.width}-open.png`});
        await dialog.getByRole('button',{name:`关闭${kind === 'search' ? '搜索' : '评论'}`}).click();
        const back = await sample(dialog, 0);
        assert.equal(back.modal, true, 'closing dialog lost its focus trap before the return finished');
        near(back.surface, target); near(back.icon, targetIcon);
        for (const timing of back.timing) {
          assert.equal(timing.duration,200); assert.equal(timing.easing,'cubic-bezier(0.2, 0, 0, 1)');
        }
        const end=await sample(dialog,1); near(end.surface,source); near(end.icon,sourceIcon);
        await finish(dialog);
        await page.waitForFunction(kind => !document.querySelector(`[data-${kind}-dialog]`).open, kind);
        assert.equal(await trigger.getAttribute('data-dialog-origin-hidden'), null);
        assert.equal(await trigger.evaluate(node => node === document.activeElement), true);
        assert.equal(await page.locator('.dialog-morph-layer').count(), 0);
        await trigger.click(); await sample(dialog,.3);
        await page.keyboard.press('Escape'); await finish(dialog);
        await page.waitForFunction(kind => !document.querySelector(`[data-${kind}-dialog]`).open, kind);
        assert.equal(await page.locator('[data-dialog-origin-hidden]').count(), 0);
        if (kind === 'comment') assert.equal(await page.locator('#comment-body').inputValue(), '取消后保留的评论草稿');
      }
      await page.locator('[data-comment-open]').click();
      await sample(page.locator('[data-comment-dialog]'), .3);
      await page.setViewportSize({width:viewport.width,height:viewport.height+20});
      await page.waitForFunction(() => document.querySelector('[data-comment-dialog]').dataset.dialogPhase === 'open');
      assert.equal(await page.locator('.dialog-morph-layer').count(),0);
      assert.equal(await page.locator('[data-comment-dialog]').evaluate(node => node.matches(':modal') && node.contains(document.activeElement)),true);
      assert.equal(await page.locator('#comment-body').inputValue(),'取消后保留的评论草稿');
      await page.locator('#comment-body').fill('');
      await page.keyboard.press('Escape');
      await page.waitForFunction(() => !document.querySelector('[data-comment-dialog]').open);
      await page.setViewportSize(viewport);
      await page.emulateMedia({reducedMotion:'reduce'});
      for (const kind of ['comment']) {
        await page.locator(`[data-${kind}-open]`).click();
        assert.equal(await page.locator('.dialog-morph-layer').count(), 0);
        assert.equal(await page.locator(`[data-${kind}-dialog]`).evaluate(node => node.getAnimations({subtree:true}).length), 0);
        await page.keyboard.press('Escape');
        assert.equal(await page.locator(`[data-${kind}-dialog]`).evaluate(node => node.open), false);
      }
      console.log(`PASS ${viewport.width}px 评论 400ms/200ms MD3 曲线、图标与容器首/中/末帧、返回入口和焦点、背景模糊、草稿保留、Esc 中断、点击遮罩、resize、减少动态效果与 axe`);
    } finally { await context.close(); }
  }
  assert.deepEqual(errors, []);
}
