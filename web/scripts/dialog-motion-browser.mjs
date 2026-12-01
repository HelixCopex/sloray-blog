import assert from 'node:assert/strict';

async function sample(dialog, phase, progress) {
  return dialog.evaluate((node, { phase, progress }) => {
    const animations = node.getAnimations({ subtree: true }).filter(animation => animation.id.startsWith('dialog-') && animation.id.endsWith(`-${phase}`));
    const spatial = animations.find(animation => animation.id === `dialog-${phase}`);
    const time = spatial.effect.getTiming().duration * progress;
    for (const animation of animations) {
      animation.pause();
      animation.currentTime = time;
    }
    const style = getComputedStyle(node);
    const scrim = getComputedStyle(node, '::backdrop');
    const { y, width, height } = node.getBoundingClientRect();
    return {
      y, width, height, modal: node.matches(':modal'),
      opacity: Number(style.opacity), filter: style.filter, scrim: Number(scrim.opacity),
      timing: Object.fromEntries(animations.map(animation => [animation.id, {
        ...animation.effect.getTiming(), pseudoElement: animation.effect.pseudoElement,
      }])),
    };
  }, { phase, progress });
}

async function finish(dialog, phase) {
  await dialog.evaluate((node, phase) => {
    node.getAnimations({ subtree: true }).filter(animation => animation.id.startsWith('dialog-') && animation.id.endsWith(`-${phase}`)).forEach(animation => animation.finish());
  }, phase);
}

export async function testDialogMotion(browser, origin, axeSource) {
  const errors = [];
  for (const viewport of [{ width: 1280, height: 900 }, { width: 412, height: 823 }]) {
    const context = await browser.newContext({ viewport, reducedMotion: 'no-preference' });
    const page = await context.newPage();
    page.on('pageerror', error => errors.push(error.message));
    try {
      await page.goto(origin + '/posts/browser-seed');
      await page.locator('.discussion[data-bound=true]').waitFor();
      if (viewport.width < 1000) {
        await page.locator('[data-dock-toggle]').click();
        await page.waitForFunction(() => document.querySelector('site-dock').dataset.disclosure === 'open' && !document.querySelector('site-dock[data-moving]'));
      }
      const trigger = page.locator('[data-comment-open]');
      const dialog = page.locator('[data-comment-dialog]');
      const draft = page.locator('#comment-body');
      await trigger.click();
      await dialog.waitFor({state: 'visible'});
      const start = await sample(dialog, 'enter', 0);
      const middle = await sample(dialog, 'enter', .25);
      const end = await sample(dialog, 'enter', 1);
      assert.equal(start.y - end.y, 16);
      assert.ok(end.y < middle.y && middle.y < start.y);
      assert.equal(start.width, end.width);
      assert.equal(start.height, end.height);
      assert.deepEqual([start.opacity, start.filter, start.scrim], [0, 'blur(8px)', 0]);
      assert.ok(middle.opacity > 0 && middle.opacity < 1 && middle.scrim === middle.opacity);
      assert.deepEqual([end.opacity, end.filter, end.scrim], [1, 'blur(0px)', 1]);
      assert.match(start.timing['dialog-enter'].easing, /^linear\(/);
      assert.equal(start.timing['dialog-scrim-enter'].pseudoElement, '::backdrop');
      await finish(dialog, 'enter');
      await page.locator('[data-comment-dialog][data-dialog-phase=open]').waitFor();
      assert.equal(await dialog.evaluate(node => getComputedStyle(node, '::backdrop').backdropFilter), 'blur(8px)');
      assert.equal(await page.locator('#guest-name').evaluate(node => node === document.activeElement), true);
      await draft.fill('取消后保留的评论草稿');
      const helpTrigger = dialog.locator('[data-comment-help-open]');
      const help = page.locator('[data-comment-help]');
      await helpTrigger.click();
      const helpMiddle = await sample(help, 'enter', .25);
      assert.deepEqual(helpMiddle.timing, middle.timing);
      assert.deepEqual([helpMiddle.opacity, helpMiddle.filter, helpMiddle.scrim], [middle.opacity, middle.filter, middle.scrim]);
      await finish(help, 'enter');
      await help.locator('[data-close-help]').click();
      const helpExit = await sample(help, 'exit', .25);
      assert.ok(helpExit.modal && helpExit.opacity > 0 && helpExit.opacity < 1 && helpExit.scrim === helpExit.opacity);
      await finish(help, 'exit');
      await help.waitFor({ state: 'hidden' });
      assert.ok(await helpTrigger.evaluate(node => node === document.activeElement));
      assert.equal(await draft.inputValue(), '取消后保留的评论草稿');
      await page.addScriptTag({ content: axeSource });
      const audit = await page.evaluate(() => window.axe.run(document, { runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa'] } }));
      assert.deepEqual(audit.violations.map(item => ({ id: item.id, targets: item.nodes.map(node => node.target) })), []);
      await page.screenshot({ path: `.dev-cache/dialog-${viewport.width}-open.png` });
      await dialog.getByRole('button', { name: '关闭评论' }).click();
      const closing = await sample(dialog, 'exit', 0);
      assert.equal(closing.modal, true, 'closing dialog lost its focus trap');
      assert.equal(closing.y, end.y);
      const closed = await sample(dialog, 'exit', 1);
      assert.equal(closed.y, start.y);
      assert.deepEqual([closed.opacity, closed.filter, closed.scrim], [0, 'blur(8px)', 0]);
      await finish(dialog, 'exit');
      await dialog.waitFor({ state: 'hidden' });
      assert.equal(await trigger.evaluate(node => node === document.activeElement), true);

      page.once('dialog', confirmation => confirmation.dismiss());
      await page.locator('[data-dock-key=home]').click();
      await page.locator('[data-comment-dialog][data-dialog-phase=open]').waitFor();
      assert.equal(page.url(), origin + '/posts/browser-seed');
      assert.equal(await draft.inputValue(), '取消后保留的评论草稿');
      await page.keyboard.press('Escape');
      await dialog.waitFor({ state: 'hidden' });

      await trigger.click();
      await dialog.waitFor({state: 'visible'});
      const interrupted = await sample(dialog, 'enter', .25);
      await page.keyboard.press('Escape');
      const resumed = await sample(dialog, 'exit', 0);
      // Chromium rounds the recomposed transform differently on a tall, centered dialog.
      assert.ok(Math.abs(resumed.y - interrupted.y) < 0.0001, 'interrupted dialog moved on reversal');
      assert.deepEqual([resumed.opacity, resumed.filter, resumed.scrim],
        [interrupted.opacity, interrupted.filter, interrupted.scrim]);
      await finish(dialog, 'exit');
      await dialog.waitFor({ state: 'hidden' });

      await trigger.click();
      await dialog.waitFor({state: 'visible'});
      await page.setViewportSize({ ...viewport, height: viewport.height + 20 });
      await page.locator('[data-comment-dialog][data-dialog-phase=open]').waitFor();
      assert.equal(await draft.inputValue(), '取消后保留的评论草稿');
      await draft.fill('');
      await page.mouse.click(1, 1);
      await dialog.waitFor({ state: 'hidden' });
      await page.setViewportSize(viewport);
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await trigger.click();
      await dialog.waitFor({state: 'visible'});
      assert.equal(await dialog.evaluate(node => node.matches(':modal') && node.getAnimations().length === 0), true);
      await page.keyboard.press('Escape');
      assert.equal(await dialog.evaluate(node => node.open), false);
      console.log(`PASS ${viewport.width}px 评论框首/中/末帧、焦点约束和恢复、草稿保留、Esc 中断、点击遮罩、resize、减少动态效果与 axe`);

      if (viewport.width >= 1000) {
        await page.goto(origin + '/login');
        await page.locator('input[name=email]').fill('admin@example.com');
        await page.locator('input[name=password]').fill('a-test-only-password');
        await page.getByRole('button', { name: '登录', exact: true }).click();
        await page.waitForURL('**/admin/posts');
        await page.goto(origin + '/admin/posts/new');
        await page.locator('[data-media-picker][data-bound=true]').waitFor({ state: 'attached' });
        await page.emulateMedia({ reducedMotion: 'no-preference' });
        const mediaTrigger = page.locator('[data-editor-action=media]');
        const picker = page.locator('#media-picker');
        await mediaTrigger.click();
        const mediaStart = await sample(picker, 'enter', 0);
        const mediaMiddle = await sample(picker, 'enter', .25);
        const mediaEnd = await sample(picker, 'enter', 1);
        assert.deepEqual(mediaStart.timing, start.timing);
        assert.equal(mediaStart.y - mediaEnd.y, start.y - end.y);
        assert.deepEqual([mediaMiddle.opacity, mediaMiddle.filter, mediaMiddle.scrim], [middle.opacity, middle.filter, middle.scrim]);
        await finish(picker, 'enter');
        await page.locator('#media-picker[data-dialog-phase=open]').waitFor();
        await page.keyboard.press('Escape');
        assert.deepEqual((await sample(picker, 'exit', 0)).timing, closing.timing);
        await finish(picker, 'exit');
        await picker.waitFor({ state: 'hidden' });
        assert.equal(await mediaTrigger.evaluate(node => node === document.activeElement), true);
        console.log('PASS 图片选择器与评论框共用弹入/收回时间线，首帧位移、中间帧聚焦和遮罩淡变一致');
      }
    } finally { await context.close(); }
  }
  assert.deepEqual(errors, []);
}
