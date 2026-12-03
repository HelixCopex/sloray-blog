import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { homeFixture } from './home-motion-fixture.mjs';
import { checkTopicMotion, checkRemountedTopics } from './tag-topic-motion.mjs';

const fixture = await homeFixture();
const browser = await chromium.launch();
const names = [
  '城市漫步', '街头摄影', '建筑', '光影', '街区', '胶片',
  '阅读', '散文', '书评', '译本', '独立书店', '写作',
  '咖啡', '手冲', '产地', '风味', '烘焙', '器具',
];
fixture.tags = Array.from({ length: 241 }, (_, i) => ({
  id: `00000000-0000-4000-8000-${String(i + 1).padStart(12, '0')}`,
  slug: `topic-${i + 1}`, name: names[i] || `标签${i + 1}`, post_count: 22 - i % 6,
}));
const nodes = fixture.tags.slice(0, 18);
const groups = [0, 6, 12].map(start => ({ tag_ids: nodes.slice(start, start + 6).map(tag => tag.id) }));
const edges = [0, 6, 12].flatMap(base => [1, 2, 3, 4, 5].map((offset, i) => ({
  source: nodes[base].id, target: nodes[base + offset].id,
  shared_posts: 12 - i * 2, affinity: .84 - i * .15,
})));
fixture.network = { nodes, edges, groups, total_tags: fixture.tags.length };
fixture.theme.layout.home_rows = [
  { kind: 'widgets', widgets: [{ kind: 'tags' }, { kind: 'countdown', items: [{ title: '新年', date: '2027-01-01' }] }] },
  { kind: 'posts', title: '文章' },
];
fixture.theme.background.image_url = '';
const shots = process.env.SLORAY_TAG_SCREENSHOTS;
if (shots) await mkdir(shots, { recursive: true });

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
    for (const [i, group] of groups.entries()) {
      const topic = topics.nth(i);
      const paths = await topic.locator('.topic-tags a').evaluateAll(items => items.map(a => a.pathname));
      assert.deepEqual(paths.sort(), group.tag_ids.map(id => '/tags/' + nodes.find(t => t.id === id).slug).sort());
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
    const previousReads = fixture.networkReads;
    await page.goto(fixture.origin);
    assert.equal(fixture.networkReads - previousReads, 1);
    const widgets = page.locator('.tag-network');
    await widgets.first().locator('details').nth(1).locator('summary').press('Space');
    assert.equal(await widgets.first().locator('details[open]').count(), 2);
    assert.equal(await widgets.last().locator('details[open]').count(), 1);
    fixture.theme.layout.home_rows[0].widgets.pop();

    // Long primary groups stay compact on landing while native disclosure keeps every tag reachable.
    fixture.network.groups = [nodes.slice(0, 9), nodes.slice(9)].map(tags => ({ tag_ids: tags.map(t => t.id) }));
    await page.reload();
    assert.equal(await page.locator('details.tag-topic[open]').count(), 0);
    await page.locator('details.tag-topic summary').first().press('Enter');
    assert.equal(await page.locator('.tag-topic[open] .topic-tags a').count(), 9);
    fixture.network.groups = [groups[0]];
    await page.reload();
    const others = page.locator('.tag-topic').filter({ has: page.locator('summary', { hasText: '其他标签' }) });
    await others.locator('summary').press('Enter');
    assert.equal(await others.locator('.topic-tags a').count(), 12);
    fixture.network.groups = groups;

    nodes[0].name = 'a'.repeat(160);
    nodes[1].name = '关'.repeat(53);
    await page.setViewportSize({ width: 320, height: 740 });
    await page.goto(fixture.origin);
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await checkTargets(page.locator('.tag-topic').first(), 320);
    fixture.network = { nodes: [nodes[0]], edges: [], groups: [], total_tags: 1 };
    await page.reload();
    assert.equal(await page.locator('.tag-network .topic-tags a').count(), 1);
    assert.equal(await page.locator('.tag-network .topic-tags a').getAttribute('href'), '/tags/topic-1');
    fixture.network = { nodes: [], edges: [], groups: [], total_tags: 0 };
    await page.reload();
    await page.getByText('还没有公开标签。').waitFor();
    fixture.tagsUnavailable = true;
    await page.reload();
    await page.getByRole('link', { name: '浏览标签目录' }).waitFor();
    console.log('PASS 小组件复用既有读取且展开独立，长标签、孤立、空与服务暂不可用');
  } finally { await context.close(); }
}

try {
  await checkInteractive(1440, false, 'light');
  await checkInteractive(390, true, 'dark');
  for (const width of [320, 390, 768, 1440]) await checkScriptless(width);
  await checkDirectoryAndStates();
} finally {
  await browser.close();
  fixture.close();
}
