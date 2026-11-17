import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const axeSource = readFileSync(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8');
async function audit(page) {
  await page.evaluate(axeSource);
  const result = await page.evaluate(() => window.axe.run(document, {runOnly:{type:'tag',values:['wcag2a','wcag2aa','wcag21aa']}}));
  assert.deepEqual(result.violations.map(item => ({id:item.id,targets:item.nodes.map(node => node.target)})), []);
}

async function drawing(page, origin) {
  await page.goto(origin + '/posts/mermaid-pan');
  const host = page.locator('mermaid-diagram');
  await host.locator('.mermaid-figure').scrollIntoViewIfNeeded();
  await page.waitForFunction(() => document.querySelector('mermaid-diagram')?.dataset.state === 'ready');
  const handle = host.getByRole('button', {name:'拖动图表',exact:true});
  await handle.waitFor();
  return { host, handle, viewport:host.locator('.mermaid-viewport') };
}

const scroll = page => page.evaluate(() => ({page:scrollY, diagram:document.querySelector('.mermaid-viewport').scrollTop}));
async function center(locator) {
  const rect = await locator.boundingBox();
  return {x:rect.x + rect.width / 2,y:rect.y + rect.height / 2};
}
async function swipe(cdp, page, point, distance, cancel = false) {
  const finger = y => [{x:point.x,y,id:1,radiusX:1,radiusY:1,force:1}];
  await cdp.send('Input.dispatchTouchEvent', {type:'touchStart',touchPoints:finger(point.y)});
  for (let step = 1; step <= 8; step++) {
    await cdp.send('Input.dispatchTouchEvent', {type:'touchMove',touchPoints:finger(point.y - distance * step / 8)});
    await page.evaluate(() => new Promise(requestAnimationFrame));
  }
  await cdp.send('Input.dispatchTouchEvent', {type:cancel ? 'touchCancel' : 'touchEnd',touchPoints:[]});
}

export async function testMermaidPan(browser, origin) {
  const desktop = await browser.newContext({viewport:{width:1280,height:900},reducedMotion:'reduce'});
  const phone = await browser.newContext({viewport:{width:412,height:823},isMobile:true,hasTouch:true,reducedMotion:'reduce'});
  const errors = [];
  for (const context of [desktop,phone]) context.on('page', page => page.on('pageerror', error => errors.push(error.message)));
  try {
    const page = await desktop.newPage();
    const {host,handle,viewport} = await drawing(page, origin);
    assert.equal(await host.locator('iframe').getAttribute('tabindex'), '-1');
    assert.equal(await host.locator('iframe').evaluate(node => getComputedStyle(node).pointerEvents), 'none');
    const point = await center(viewport);
    let before = await scroll(page);
    await page.mouse.move(point.x, point.y);
    await page.mouse.wheel(0, 160);
    await page.waitForFunction(y => scrollY > y + 80, before.page);
    assert.equal((await scroll(page)).diagram, before.diagram, 'wheel over the drawing scrolled inside it');
    await host.locator('.mermaid-figure').scrollIntoViewIfNeeded();
    let grip = await center(handle);
    before = await scroll(page);
    await page.mouse.move(grip.x, grip.y); await page.mouse.down();
    await page.mouse.move(grip.x + 40, grip.y - 140, {steps:8}); await page.mouse.up();
    let after = await scroll(page);
    assert.ok(after.diagram >= before.diagram + 120, 'handle did not pan the diagram');
    assert.equal(after.page, before.page, 'dragging the handle moved the page');
    assert.equal(await handle.getAttribute('data-dragging'), null, 'pointer capture was not released');
    await handle.focus(); await page.keyboard.press('Home');
    assert.equal((await scroll(page)).diagram, 0);
    await page.keyboard.press('ArrowDown');
    assert.equal((await scroll(page)).diagram, 40);
    grip = await center(handle); await page.mouse.move(grip.x, grip.y);
    before = await scroll(page); await page.mouse.wheel(0, 80);
    await page.waitForFunction(top => document.querySelector('.mermaid-viewport').scrollTop > top, before.diagram);
    assert.equal((await scroll(page)).page, before.page, 'wheel over the handle moved the page');
    // Disconnect with pointer capture active, then reconnect through client-side history.
    await page.mouse.down();
    await page.evaluate(() => document.querySelector('site-dock a[href="/"]').click());
    await page.waitForURL(origin + '/'); await page.mouse.up(); await page.goBack();
    await handle.waitFor();
    assert.equal(await host.locator('.mermaid-pan').count(), 1, 'history duplicated the handle');

    const reader = await phone.newPage();
    const mobile = await drawing(reader, origin);
    const cdp = await phone.newCDPSession(reader);
    before = await scroll(reader);
    await swipe(cdp, reader, await center(mobile.viewport), 140);
    await reader.waitForFunction(y => scrollY > y + 60, before.page);
    assert.equal((await scroll(reader)).diagram, before.diagram, 'touch over the drawing panned inside it');
    await mobile.host.locator('.mermaid-figure').scrollIntoViewIfNeeded();
    // Reset any momentum before measuring the explicit handle gesture.
    await reader.evaluate(() => window.scrollTo(0, scrollY));
    before = await scroll(reader);
    await swipe(cdp, reader, await center(mobile.handle), 140);
    after = await scroll(reader);
    assert.ok(after.diagram >= before.diagram + 100, 'touch handle did not pan the diagram');
    assert.ok(Math.abs(after.page - before.page) <= 1, 'touch handle moved the page');
    assert.equal(await mobile.handle.getAttribute('data-dragging'), null);
    await swipe(cdp, reader, await center(mobile.handle), 30, true);
    assert.equal(await mobile.handle.getAttribute('data-dragging'), null, 'touch cancel kept pointer capture');
    await reader.emulateMedia({colorScheme:'dark'});
    await reader.waitForFunction(() => document.querySelector('mermaid-diagram')?.dataset.state === 'ready' && !document.querySelector('.mermaid-pan').hidden);
    assert.equal(await mobile.host.locator('.mermaid-pan').count(), 1, 'theme redraw duplicated the handle');
    await audit(page); await audit(reader);
    assert.deepEqual(errors, [], 'diagram interaction raised browser errors');
    console.log('PASS Mermaid 桌面滚轮/手机真实触摸穿透页面、左下角鼠标/触摸拖拽、滚轮/方向键平移、取消捕获、历史重连、主题重绘与 axe');
  } finally {
    await desktop.close(); await phone.close();
  }
}
