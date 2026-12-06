import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { homeFixture } from './home-motion-fixture.mjs';
import { checkTopicMotion, checkRemountedTopics } from './tag-topic-motion.mjs';

const fixture = await homeFixture('tags');
const groupSlugs = [1, 7, 13].map(start => Array.from({ length: 6 }, (_, i) => `topic-${start + i}`));
let browser;
const shots = process.env.SLORAY_TAG_SCREENSHOTS;

async function checkTargets(topic, width) {
  const rects = await topic.locator('summary, .topic-tags a').evaluateAll(items => items.map(el => {
    const { x, y, right, bottom, height, width } = el.getBoundingClientRect();
    return { x, y, right, bottom, height, width };
  }));
  for (const r of rects) {
    assert.ok(r.height >= 48 && r.width >= 48 && r.x >= 0 && r.right <= width, JSON.stringify(r));
  }
  for (const [i, a] of rects.entries()) {
    for (const b of rects.slice(i + 1)) {
      assert.ok(a.right <= b.x || b.right <= a.x || a.bottom <= b.y || b.bottom <= a.y,
        `overlapping controls: ${JSON.stringify([a, b])}`);
    }
  }
  // Comparable topic members have the same allotted width, including the last row.
  assert.ok(Math.max(...rects.slice(1).map(r => r.width)) - Math.min(...rects.slice(1).map(r => r.width)) <= 1);
}

async function checkPaletteSwitch(link, pseudo = null) {
  const frames = await link.evaluate((element, pseudo) => {
    const root = document.documentElement, previous = root.getAttribute('data-appearance');
    const paint = () => [getComputedStyle(element).color, getComputedStyle(element, pseudo).backgroundColor];
    try {
      return ['light', 'dark', 'light'].map(appearance => {
        root.dataset.appearance = appearance;
        const immediate = paint();
        // Sample both ends of the same transition without relying on frame scheduling.
        for (const animation of element.getAnimations({ subtree: true })) animation.finish();
        return { appearance, immediate, settled: paint() };
      });
    } finally {
      if (previous === null) root.removeAttribute('data-appearance');
      else root.dataset.appearance = previous;
    }
  }, pseudo);
  for (const frame of frames) assert.deepEqual(frame.immediate, frame.settled, `tag changed palette late in ${frame.appearance} mode`);
  assert.notDeepEqual(frames[0].immediate, frames[1].immediate);
}

async function checkInteractive(width, touch, scheme) {
  const context = await browser.newContext({
    colorScheme: scheme, isMobile: touch, hasTouch: touch,
    viewport: { width, height: touch ? 844 : 900 },
  });
  try {
    const page = await context.newPage();
    await page.goto(fixture.origin);
    await page.waitForFunction(() => !!customElements.get('animated-disclosure'));
    const widget = page.locator('widget-card:has(.tag-network)');
    const topics = widget.locator('details.tag-topic');
    assert.equal(await topics.count(), 3);
    assert.equal(await widget.locator('details[open]').count(), 1);
    await checkTargets(topics.first(), width);
    await checkPaletteSwitch(topics.first().locator('.topic-tags a').first());
    if (shots) {
      await page.screenshot({ path: join(shots, `home-${width}-${scheme}.png`) });
      await widget.screenshot({ path: join(shots, `tag-topics-${width}-${scheme}.png`) });
    }

    await checkTopicMotion(page, topics, touch);
    if (shots) await widget.screenshot({ path: join(shots, `tag-topics-${width}-expanded.png`) });
    await page.addScriptTag({ path: createRequire(import.meta.url).resolve('axe-core/axe.min.js') });
    const violations = await page.evaluate(async () => (await window.axe.run('.tag-network', {
      runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa'] },
    })).violations.map(item => item.id));
    assert.deepEqual(violations, []);
    await checkRemountedTopics(page, widget, fixture);
    console.log(`PASS ${width}px ${touch ? '触摸' : '桌面'}，逐组展开、中间帧/快速反向、键盘、减少动态效果、重复刷新与站内往返，axe A/AA 零发现`);
  } finally { await context.close(); }
}

async function checkScriptless(width) {
  const context = await browser.newContext({ javaScriptEnabled: false, viewport: { width, height: 900 } });
  try {
    const page = await context.newPage();
    await page.goto(fixture.origin);
    const widget = page.locator('.tag-network'), topics = widget.locator('details.tag-topic');
    assert.equal(await topics.count(), 3);
    assert.equal(await widget.locator('details[open]').count(), 1);
    for (const [i, group] of groupSlugs.entries()) {
      const topic = topics.nth(i);
      const paths = await topic.locator('.topic-tags a').evaluateAll(items => items.map(a => a.pathname));
      assert.deepEqual(paths.sort(), group.map(slug => '/tags/' + slug).sort());
      if (i) {
        await topic.locator('summary').press('Enter');
        assert.ok(await topic.evaluate(el => el.open), 'native keyboard activation did not expand');
      }
      await checkTargets(topic, width);
    }
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await topics.nth(1).getByRole('link', { name: /书评/ }).click();
    await page.getByRole('heading', { name: '标签：书评' }).waitFor();
    console.log(`PASS ${width}px，无脚本原生展开三个主题，18 个归档可访问，目标 ≥48px、无重叠、无横向溢出`);
  } finally { await context.close(); }
}

async function checkDirectoryAndStates() {
  const context = await browser.newContext({ javaScriptEnabled: false });
  try {
    const page = await context.newPage();
    await page.goto(fixture.origin);
    assert.equal(await page.locator('.topic-tags a').count(), 18);
    await page.locator('.network-directory').click();
    await checkPaletteSwitch(page.locator('.tag-directory-list a').first(), '::before');
    const indexed = new Set(), pageSizes = [];
    do {
      const links = await page.locator('.tag-directory-list a').evaluateAll(items => items.map(link => link.pathname));
      pageSizes.push(links.length);
      for (const href of links) {
        assert.ok(!indexed.has(href));
        indexed.add(href);
      }
      const canonical = new URL(await page.locator('link[rel="canonical"]').getAttribute('href'));
      assert.equal(canonical.pathname + canonical.search, new URL(page.url()).pathname + new URL(page.url()).search);
      const next = page.locator('a[rel="next"]');
      if (!(await next.count())) break;
      await next.click();
    } while (pageSizes.length <= 6);
    assert.deepEqual(pageSizes, [48, 48, 48, 48, 48, 1]);
    assert.equal(indexed.size, 241);
    console.log('PASS 从首页原生链接遍历 6 页目录，241 个规范地址互不重复');

    fixture.theme.layout.home_rows[0].widgets = [{ kind: 'tags' }, { kind: 'tags' }];
    await fixture.saveTheme();
    await fixture.control('count-tag-reads');
    await page.goto(fixture.origin);
    assert.equal(await fixture.control('finish-count'), 1);
    const widgets = page.locator('.tag-network');
    await widgets.first().locator('details').nth(1).locator('summary').press('Space');
    assert.equal(await widgets.first().locator('details[open]').count(), 2);
    assert.equal(await widgets.last().locator('details[open]').count(), 1);
    fixture.theme.layout.home_rows[0].widgets.pop();
    await fixture.saveTheme();

    // Long primary groups stay compact on landing while native disclosure keeps every tag reachable.
    await fixture.control('graph', { scenario: 'long-groups' });
    await page.reload();
    assert.equal(await page.locator('details.tag-topic[open]').count(), 0);
    await page.locator('details.tag-topic summary').first().press('Enter');
    assert.equal(await page.locator('.tag-topic[open] .topic-tags a').count(), 9);
    await fixture.control('graph', { scenario: 'ungrouped' });
    await page.reload();
    const others = page.locator('.tag-topic').filter({ has: page.locator('summary', { hasText: '其他标签' }) });
    await others.locator('summary').press('Enter');
    assert.equal(await others.locator('.topic-tags a').count(), 12);
    await page.setViewportSize({ width: 320, height: 740 });
    await page.goto(fixture.origin);
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await checkTargets(page.locator('.tag-topic').first(), 320);
    await fixture.control('graph', { scenario: 'single' });
    await page.reload();
    assert.equal(await page.locator('.tag-network .topic-tags a').count(), 1);
    assert.equal(await page.locator('.tag-network .topic-tags a').getAttribute('href'), '/tags/topic-1');
    await fixture.control('graph', { scenario: 'empty' });
    await page.reload();
    await page.getByText('还没有公开标签。').waitFor();
    // Two distinct contracts, both required (ADR-0075):
    //  1. Warm cache: a failing read keeps serving the last complete page — here
    //     the empty state rendered just above — so a transient database error
    //     never shows the reader a broken widget.
    await fixture.control('fail-tags');
    await page.reload();
    await page.getByText('还没有公开标签。').waitFor();
    assert.equal(await page.getByRole('link', { name: '浏览标签目录' }).count(), 0);
    //  2. Cache dropped (a content write moved the epoch): the same failure must
    //     render the placeholder, and it must not be cached.
    await fixture.control('invalidate-pages');
    await page.reload();
    await page.getByRole('link', { name: '浏览标签目录' }).waitFor();
    await fixture.control('restore-tags');
    console.log('PASS 小组件复用既有读取且展开独立，长标签、孤立、空与服务暂不可用');
  } finally { await context.close(); }
}

try {
  fixture.theme.layout.home_rows = [
    { kind: 'widgets', widgets: [{ kind: 'tags' }, { kind: 'countdown', items: [{ title: '新年', date: '2027-01-01' }] }] },
    { kind: 'posts', title: '文章' },
  ];
  fixture.theme.background.image_url = '';
  await fixture.saveTheme();
  const graph = await fixture.control('graph', { scenario: 'topics' });
  assert.equal(graph.total_tags, 241);
  const slug = new Map(graph.nodes.map(node => [node.id, node.slug]));
  assert.deepEqual(graph.groups.map(group => group.tag_ids.map(id => slug.get(id)).sort()),
    groupSlugs.map(group => group.toSorted()));
  if (shots) await mkdir(shots, { recursive: true });
  browser = await chromium.launch();
  await checkInteractive(1440, false, 'light');
  await checkInteractive(390, true, 'dark');
  for (const width of [320, 390, 768, 1440]) await checkScriptless(width);
  await checkDirectoryAndStates();
} finally {
  try { await browser?.close(); } finally { await fixture.close(); }
}
