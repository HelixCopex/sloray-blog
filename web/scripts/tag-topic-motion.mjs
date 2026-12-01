import assert from 'node:assert/strict';

// Sample the actual running animation inside the first trusted activation event. This also lets
// a reversal happen at a known intermediate frame irrespective of CI scheduling.
async function reverseDuringActivation(topic, touch) {
  const summary = topic.locator('summary');
  await topic.evaluate(panel => {
    const from = panel.getBoundingClientRect().height;
    panel.addEventListener('click', () => {
      const running = panel.getAnimations().find(a => a.id === 'panel-expand');
      if (!running) return;
      const timing = running.effect.getTiming();
      for (const animation of panel.getAnimations({ subtree: true })) {
        animation.pause();
        animation.currentTime = animation.effect.getTiming().duration * .45;
      }
      const middle = panel.getBoundingClientRect().height;
      const expanded = parseFloat(running.effect.getKeyframes().at(-1).height);
      panel.motionSample = { from, middle, expanded, duration: timing.duration, easing: timing.easing };
    }, { once: true });
  });
  if (touch) await summary.tap();
  else await summary.press('Enter');
  const sample = await topic.evaluate(panel => {
    panel.querySelector('summary').click();
    const reverse = panel.getAnimations().find(a => a.id === 'panel-expand');
    return reverse && {
      ...panel.motionSample,
      reverseStart: parseFloat(reverse.effect.getKeyframes()[0].height),
      exit: reverse.effect.getTiming(),
      inert: panel.querySelector('animated-disclosure').inert,
    };
  });
  assert.ok(sample && sample.from < sample.middle && sample.middle < sample.expanded, JSON.stringify(sample));
  assert.ok(Math.abs(sample.middle - sample.reverseStart) <= 1, `reversal jumped to a static endpoint: ${JSON.stringify(sample)}`);
  assert.equal(sample.duration, 350);
  assert.equal(sample.easing, 'cubic-bezier(0.05, 0.7, 0.1, 1)');
  assert.equal(sample.exit.duration, 200);
  assert.equal(sample.exit.easing, 'cubic-bezier(0.2, 0, 0, 1)');
  assert.ok(sample.inert, 'collapsing links remained interactive');
  await topic.locator('summary[aria-expanded=false]').waitFor();
  await topic.evaluate(async panel => {
    await Promise.allSettled(panel.getAnimations().map(a => a.finished));
  });
  assert.equal(await topic.evaluate(panel => panel.open), false);
}

async function settle(topic, open) {
  await topic.locator(`:scope > summary[aria-expanded="${open}"]`).waitFor();
  await topic.evaluate(async panel => {
    await Promise.allSettled(panel.getAnimations().map(a => a.finished));
  });
  assert.equal(await topic.evaluate(panel => panel.open), open);
  assert.ok(!(await topic.locator('animated-disclosure').evaluate(content => content.inert)));
}

async function checkPointerFeedback(page, control, touch) {
  const paint = el => JSON.stringify([getComputedStyle(el).backgroundColor,
    getComputedStyle(el.querySelector('span') ?? el).textDecorationLine]);
  await control.scrollIntoViewIfNeeded();
  await page.mouse.move(1, 1);
  const idle = await control.evaluate(paint);
  if (touch) {
    const session = await page.context().newCDPSession(page);
    const box = await control.boundingBox();
    try {
      await session.send('Input.dispatchTouchEvent', {
        type: 'touchStart', touchPoints: [{ x: box.x + box.width / 2, y: box.y + box.height / 2 }],
      });
      await control.evaluate(async el => {
        await Promise.allSettled(el.getAnimations().map(a => a.finished));
      });
      assert.notEqual(await control.evaluate(paint), idle, 'control lacked touch-down feedback');
      await session.send('Input.dispatchTouchEvent', { type: 'touchCancel', touchPoints: [] });
    } finally { await session.detach(); }
  } else {
    await control.hover();
    await control.evaluate(async el => {
      await Promise.allSettled(el.getAnimations().map(a => a.finished));
    });
    assert.notEqual(await control.evaluate(paint), idle, 'control lacked hover feedback');
    await page.mouse.move(1, 1);
  }
  await control.evaluate(async el => {
    await Promise.allSettled(el.getAnimations().map(a => a.finished));
  });
  assert.equal(await control.evaluate(paint), idle, 'feedback stayed painted after pointer release');
}

export async function checkTopicMotion(page, topics, touch) {
  const first = topics.nth(0), topic = topics.nth(1), summary = topic.locator('summary');
  for (const control of [summary, first.locator('.topic-tags a').first(), page.locator('.network-directory')]) {
    await checkPointerFeedback(page, control, touch);
  }
  await reverseDuringActivation(topic, touch);

  // Operate another group without collapsing the first one. Keyboard focus can enter the group
  // and Escape returns it to the disclosure before the links stop accepting input.
  await summary.press('Space');
  await settle(topic, true);
  assert.ok(await first.evaluate(panel => panel.open));
  await summary.focus();
  await page.keyboard.press('Tab');
  const firstTag = topic.locator('.topic-tags a').first();
  assert.ok(await firstTag.evaluate(link => link === document.activeElement && link.matches(':focus-visible')));
  await page.keyboard.press('Escape');
  await settle(topic, false);
  assert.ok(await summary.evaluate(s => s === document.activeElement));

  // A system preference change mid-animation must immediately settle the current target.
  await topic.evaluate(panel => {
    panel.querySelector('summary').click();
    const running = panel.getAnimations().find(a => a.id === 'panel-expand');
    if (!running) throw new Error('opening panel did not start a disclosure animation');
    running.pause();
    running.currentTime = 75;
  });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await settle(topic, true);
  await summary.press('Space');
  assert.equal(await topic.evaluate(panel => panel.open), false);
  await summary.press('Space');
  assert.deepEqual(await topic.evaluate(panel => [panel.open, panel.getAnimations({ subtree: true }).length]), [true, 0]);
  await page.emulateMedia({ reducedMotion: 'no-preference' });
}

export async function checkRemountedTopics(page, widget, fixture) {
  const topics = widget.locator('details.tag-topic');
  const refresh = widget.locator('[data-widget-refresh]');
  const initial = fixture.refreshes;
  for (let i = 1; i <= 2; i++) {
    const previous = await topics.first().elementHandle();
    await refresh.press('Enter');
    await page.waitForFunction(old => !old.isConnected, previous);
    await previous.dispose();
    assert.equal(fixture.refreshes - initial, i);
    assert.ok(await topics.nth(1).evaluate(panel => panel.open), 'refresh discarded an expanded topic');
    await topics.nth(1).locator('summary').press('Enter');
    await settle(topics.nth(1), false);
    await topics.nth(1).locator('summary').press('Space');
    await settle(topics.nth(1), true);
    assert.ok(await topics.first().evaluate(panel => panel.open));
  }

  for (let i = 0; i < 2; i++) {
    await topics.nth(1).getByRole('link', { name: /书评/ }).click();
    await page.getByRole('heading', { name: '标签：书评' }).waitFor();
    await page.goBack();
    await widget.waitFor();
    const summary = topics.nth(1).locator('summary');
    await summary.waitFor();
    // Browsers may preserve native open state when restoring a document.
    const restored = await topics.nth(1).evaluate(panel => panel.open);
    await summary.press('Enter');
    await settle(topics.nth(1), !restored);
    if (restored) {
      await summary.press('Space');
      await settle(topics.nth(1), true);
    }
  }
}
