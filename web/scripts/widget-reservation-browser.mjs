import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

/** Run against the default theme, and optionally again with a pages widget enabled. */
export async function testWidgetReservations(browser, origin) {
  const results = [];
  for (const width of [320, 412, 1280]) {
    const context = await browser.newContext({viewport:{width,height:900}});
    const page = await context.newPage();
    let release;
    const gate = new Promise(resolve => { release = resolve; });
    await page.route('**/_server-islands/HomeWidget*', async route => {
      await gate;
      await route.continue();
    });
    const geometry = () => [...document.querySelectorAll('widget-card')].map(card => {
      const body = card.querySelector('.widget-body'), rect = card.getBoundingClientRect();
      return {kind:body.dataset.kind,top:rect.top,height:rect.height,bodyHeight:body.getBoundingClientRect().height};
    });
    try {
      await page.goto(origin, {waitUntil:'domcontentloaded'});
      await page.locator('[data-widget-placeholder]').first().waitFor();
      const before = await page.evaluate(geometry);
      assert.ok(before.length > 0, 'homepage needs widgets for this regression');
      assert.equal(await page.locator('[data-widget-loaded]:not([data-kind="tags"])').count(), 0, 'island response bypassed the test gate');
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
      const networks = page.locator('widget-card:has([data-kind="tags"])');
      assert.equal(await networks.locator('[data-widget-loaded] .tag-network').count(), await networks.count());
      for (const item of before) {
        if (['tags','pages'].includes(item.kind)) assert.ok(item.bodyHeight >= 80, JSON.stringify(item));
      }
      // The known note/subscription copy should already be available, without waiting for a request.
      const text = await page.locator('[data-widget-placeholder] .widget-note, [data-widget-placeholder] .button-link').allTextContents();
      assert.ok(text.every(value => value.trim()), 'known widget content was replaced by an empty box');
      release();
      await page.waitForFunction(() => !document.querySelector('[data-widget-placeholder]') && [...document.querySelectorAll('widget-card')].every(card => card.querySelector('[data-widget-loaded]')));
      const after = await page.evaluate(geometry);
      assert.equal(after.length, before.length);
      after.forEach((item, i) => {
        assert.equal(item.kind, before[i].kind);
        if (['note','subscribe'].includes(item.kind)) assert.ok(Math.abs(item.height-before[i].height) < 1, `known ${item.kind} resized at ${width}: ${JSON.stringify({before:before[i],after:item})}`);
        if (item.kind === 'tags') assert.equal(item.bodyHeight, before[i].bodyHeight, 'rendering a sibling island resized server-rendered tag groups');
        if (item.kind === 'pages') assert.ok(item.bodyHeight >= before[i].bodyHeight, 'dynamic collection collapsed below its reserved row');
      });
      if (after.every((item, i) => item.bodyHeight <= before[i].bodyHeight + 1)) {
        after.forEach((item, i) => assert.ok(Math.abs(item.top-before[i].top) < 1, `widget moved despite fitting its reservation at ${width}: ${JSON.stringify({before:before[i],after:item})}`));
      }
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
      results.push({width,before,after});
    } finally {
      release();
      await context.close();
    }
  }
  const fallback = await browser.newContext({javaScriptEnabled:false,viewport:{width:412,height:900}});
  try {
    const page = await fallback.newPage();
    await page.goto(origin);
    assert.ok(await page.locator('[data-widget-placeholder]').count(), 'no-script fallback disappeared');
    assert.equal(await page.locator('.widget-placeholder-list:visible').count(), 0, 'no-script fallback shows an endless skeleton');
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
    for (const link of await page.locator('[data-widget-placeholder] .button-link').all()) assert.equal(await link.getAttribute('href'), '/rss.xml');
  } finally { await fallback.close(); }
  const failed = await browser.newContext({viewport:{width:412,height:900}});
  try {
    const page = await failed.newPage();
    await page.route('**/_server-islands/HomeWidget*', route => route.fulfill({status:503,body:'temporarily unavailable'}));
    await page.goto(origin);
    const placeholders = page.locator('[data-widget-placeholder]');
    assert.ok(await placeholders.count(), 'failed islands removed their fallback');
    assert.equal(await page.locator('widget-card:has([data-widget-placeholder]) .widget-heading').count(), await placeholders.count());
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
    // Once the placeholder is replaced it stops matching the selector. Keep the original card.
    const failedCard = await page.locator('widget-card:has([data-widget-placeholder])').first().elementHandle();
    const retry = await failedCard.waitForSelector('[data-widget-refresh]:enabled');
    await retry.click();
    await failedCard.waitForSelector('[data-widget-loaded]:not([data-widget-error])');
  } finally { await failed.close(); }
  console.log('PASS 首页按组件类型占位、便笺/订阅文字提前显示、延迟岛响应前后几何、320/412/1280px 布局与无 JS 回退', JSON.stringify(results));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { chromium } = await import('playwright');
  const browser = await chromium.launch({headless:true});
  try { await testWidgetReservations(browser, process.env.SLORAY_BROWSER_URL); }
  finally { await browser.close(); }
}
