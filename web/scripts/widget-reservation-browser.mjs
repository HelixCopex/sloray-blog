import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';

/** Run against the default theme, and optionally again with composed widgets enabled. */
export async function testWidgetReservations(browser, origin) {
  const results = [];
  for (const width of [320, 412, 1280]) {
    const context = await browser.newContext({ viewport: { width, height: 900 } });
    const page = await context.newPage();
    let release;
    const gate = new Promise(resolve => { release = resolve; });
    await page.route('**/fragments/widgets?*', async route => {
      await gate;
      await route.continue();
    });
    const geometry = () => [...document.querySelectorAll('widget-card')].map(card => {
      const body = card.querySelector('.widget-body'), rect = card.getBoundingClientRect();
      return { kind: body.dataset.kind, top: rect.top, height: rect.height, bodyHeight: body.getBoundingClientRect().height };
    });
    try {
      await page.goto(origin, { waitUntil: 'domcontentloaded' });
      await page.locator('[data-widget-placeholder]').first().waitFor();
      const before = await page.evaluate(geometry);
      assert.ok(before.length > 0, 'homepage needs widgets for this regression');
      assert.equal(await page.locator('[data-widget-loaded]:not([data-kind="tags"], [data-kind="countdown"])').count(), 0, 'fragment response bypassed the test gate');
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
      const networks = page.locator('widget-card:has([data-kind="tags"])');
      assert.equal(await networks.locator('[data-widget-loaded] .tag-network').count(), await networks.count());
      const countdowns = page.locator('widget-card:has([data-kind="countdown"])');
      assert.equal(await countdowns.locator('[data-widget-loaded] .countdown-widget').count(), await countdowns.count());
      for (const item of before) {
        if (['tags', 'messages'].includes(item.kind)) assert.ok(item.bodyHeight >= 80, JSON.stringify(item));
      }
      // Known note copy and guestbook compose trigger are available without waiting for a request.
      const text = await page.locator('[data-widget-placeholder] .widget-note, [data-widget-placeholder] .guestbook-compose > summary').allTextContents();
      assert.ok(text.length > 0 && text.every(value => value.trim()), 'known widget content was replaced by an empty box');
      release();
      await page.waitForFunction(() => !document.querySelector('[data-widget-placeholder]') && [...document.querySelectorAll('widget-card')].every(card => card.querySelector('[data-widget-loaded]')));
      const after = await page.evaluate(geometry);
      assert.equal(after.length, before.length);
      after.forEach((item, i) => {
        assert.equal(item.kind, before[i].kind);
        if (item.kind === 'note') assert.ok(Math.abs(item.height - before[i].height) < 1, `known ${item.kind} resized at ${width}: ${JSON.stringify({ before: before[i], after: item })}`);
        if (['tags', 'countdown'].includes(item.kind)) assert.equal(item.bodyHeight, before[i].bodyHeight, `loading a neighboring widget resized server-rendered ${item.kind}`);
        if (item.kind === 'messages') assert.ok(item.bodyHeight >= before[i].bodyHeight - 1, 'guestbook collapsed below its reserved row');
      });
      if (after.every((item, i) => item.bodyHeight <= before[i].bodyHeight + 1)) {
        after.forEach((item, i) => assert.ok(Math.abs(item.top - before[i].top) < 1, `widget moved despite fitting its reservation at ${width}: ${JSON.stringify({ before: before[i], after: item })}`));
      }
      assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
      results.push({ width, before, after });
    } finally {
      release();
      await context.close();
    }
  }
  const fallback = await browser.newContext({ javaScriptEnabled: false, viewport: { width: 412, height: 900 } });
  try {
    const page = await fallback.newPage();
    await page.goto(origin);
    assert.ok(await page.locator('[data-widget-placeholder]').count(), 'no-script fallback disappeared');
    assert.equal(await page.locator('.guestbook-skeleton:visible').count(), 0, 'no-script fallback shows an endless skeleton');
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
    assert.ok(await page.locator('.countdown-list .countdown-item').count() >= 1, 'countdown widget missing without JavaScript');
  } finally { await fallback.close(); }
  const failed = await browser.newContext({ viewport: { width: 412, height: 900 } });
  try {
    const page = await failed.newPage();
    let failing = true;
    await page.route('**/fragments/widgets?*', route => failing
      ? route.fulfill({ status: 503, body: 'temporarily unavailable' }) : route.continue());
    await page.goto(origin);
    const placeholders = page.locator('[data-widget-placeholder]');
    assert.ok(await placeholders.count(), 'failed fragment requests removed their fallback');
    assert.equal(await page.locator('widget-card:has([data-widget-placeholder]) .widget-heading').count(), await placeholders.count());
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth), false);
    // Once the placeholder is replaced it stops matching the selector. Keep the original card.
    const failedCard = await page.locator('widget-card:has([data-widget-placeholder])').first().elementHandle();
    const retry = await failedCard.waitForSelector('[data-widget-refresh]:enabled:not([aria-disabled])');
    failing = false;
    await retry.click();
    await failedCard.waitForSelector('[data-widget-loaded]:not([data-widget-error])');
  } finally { await failed.close(); }
  console.log('PASS 首页按组件类型占位、标签/倒计时首屏渲染、留言片段占位与无 JS 回退、320/412/1280px 布局', JSON.stringify(results));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { chromium } = await import('playwright');
  const browser = await chromium.launch({ headless: true });
  try { await testWidgetReservations(browser, process.env.SLORAY_BROWSER_URL); }
  finally { await browser.close(); }
}
