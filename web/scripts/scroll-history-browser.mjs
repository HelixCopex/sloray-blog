import assert from 'node:assert/strict';

// Exercise the built ClientRouter with the isolated home fixture's real links.
export async function testScrollHistory(browser, origin) {
  const page = await browser.newPage({ viewport: { width: 1000, height: 520 } });
  const waitForPage = (path, title) => page.waitForFunction(([path, title]) =>
    location.pathname === path && document.querySelector('h1')?.textContent === title
      && !document.querySelector('#page-content[data-page-motion]'), [path, title]);
  const waitForPosition = y => page.waitForFunction(y => scrollY === y && history.state?.scrollY === y, y);
  const traverseOnScrollEnd = (y, delta) => page.evaluate(([y, delta]) => {
    // Traverse after this frame's native event and before a delayed save can run.
    window.addEventListener('scrollend', () => setTimeout(() => history.go(delta), 0), { once: true });
    window.scrollTo({ top: y, behavior: 'instant' });
  }, [y, delta]);

  try {
    await page.goto(origin);
    await page.locator('site-dock[data-ready]').waitFor();
    await page.evaluate(() => {
      window.scrollAudit = { ends: 0, writes: 0 };
      window.addEventListener('scrollend', () => window.scrollAudit.ends++);
      const replace = history.replaceState;
      history.replaceState = function (...args) {
        window.scrollAudit.writes++;
        return replace.apply(this, args);
      };
    });
    await page.mouse.move(500, 220);
    const deltas = [100, 100, -100, -100, 100, 100, -100, -100, 100];
    let y = 0;
    for (const delta of deltas) {
      y += delta;
      await page.mouse.wheel(0, delta);
      await page.waitForFunction(y => scrollY === y, y, { polling: 'raf' });
    }
    await waitForPosition(y);
    const { ends, writes } = await page.evaluate(() => window.scrollAudit);
    assert.ok(ends >= deltas.length && writes > 0 && writes <= deltas.length,
      `${deltas.length} wheel inputs produced ${ends} scrollend events and ${writes} history writes`);

    await page.locator('widget-card .tag-list a').click();
    await waitForPage('/tags/design', '标签：design');
    await waitForPosition(0);
    await page.goBack();
    await waitForPage('/', '首页引言');
    await traverseOnScrollEnd(240, 1);
    await waitForPage('/tags/design', '标签：design');
    await waitForPosition(0);
    await traverseOnScrollEnd(90, -1);
    await waitForPage('/', '首页引言');
    await waitForPosition(240);
    await page.goForward();
    await waitForPage('/tags/design', '标签：design');
    await waitForPosition(90);

    // Discard the scrolled forward entry and reuse its index for a fresh link.
    await traverseOnScrollEnd(120, -1);
    await waitForPage('/', '首页引言');
    await page.locator('a[href="/posts/plain"]').first().click();
    await waitForPage('/posts/plain', '无封面文章');
    await waitForPosition(0);
    await page.goBack();
    await waitForPage('/', '首页引言');
    const reloaded = page.waitForEvent('domcontentloaded');
    await page.evaluate(() => {
      window.addEventListener('scrollend', () => setTimeout(() => location.reload(), 0), { once: true });
      window.scrollTo({ top: 160, behavior: 'instant' });
    });
    await reloaded;
    await page.locator('site-dock[data-ready]').waitFor();
    await waitForPosition(160);
    console.log(`PASS ${ends} 次 scrollend 合并为 ${writes} 次历史写入，链接、前进后退和刷新均恢复预期位置`);
  } finally {
    await page.close();
  }
}
