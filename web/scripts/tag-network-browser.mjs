import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { chromium } from 'playwright';
import { homeFixture } from './home-motion-fixture.mjs';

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
const edges = [0, 6, 12].flatMap(base => [1, 2, 3, 4, 5].map((offset, i) => ({
  source: nodes[base].id, target: nodes[base + offset].id,
  shared_posts: 12 - i * 2, affinity: .84 - i * .15,
})));
fixture.network = { nodes, edges, total_tags: fixture.tags.length };
fixture.theme.layout.home_rows = [
  { kind: 'widgets', widgets: [{ kind: 'tags' }, { kind: 'subscribe', text: '在阅读器里接收新文章。' }] },
  { kind: 'posts', title: '文章' },
];
fixture.theme.background.image_url = '';
const shots = process.env.SLORAY_TAG_SCREENSHOTS;
if (shots) await mkdir(shots, { recursive: true });

try {
  for (const [scheme, width] of [['light', 1440], ['dark', 390]]) {
    const context = await browser.newContext({ colorScheme: scheme, viewport: { width, height: 900 } });
    try {
      const page = await context.newPage();
      await page.goto(fixture.origin);
      await page.addScriptTag({ path: createRequire(import.meta.url).resolve('axe-core/axe.min.js') });
      const violations = await page.evaluate(async () => (await window.axe.run('.tag-network', {
        runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21aa'] },
      })).violations.map(item => item.id));
      assert.deepEqual(violations, []);
      console.log(`PASS ${scheme} / ${width}px 密集标签网络 axe WCAG A/AA 规则零发现`);
    } finally { await context.close(); }
  }
  for (const width of [320, 390, 768, 1440]) {
    const context = await browser.newContext({ javaScriptEnabled: false, viewport: { width, height: 900 } });
    try {
      const page = await context.newPage();
      await page.goto(fixture.origin);
      const widget = page.locator('widget-card:has(.tag-network)');
      const plot = widget.locator('.network-plot:visible');
      assert.equal(await widget.getByRole('radio').count(), 3);
      assert.equal(await plot.locator('a').count(), 5);
      assert.equal(await plot.locator('.network-center strong').textContent(), '城市漫步');
      assert.deepEqual(await plot.locator('.network-branches small').allTextContents(),
        ['共同出现 12 篇', '共同出现 10 篇', '共同出现 8 篇', '共同出现 6 篇']);
      const strokes = await plot.locator('li').evaluateAll(items =>
        items.map(item => parseFloat(getComputedStyle(item, '::after').borderTopWidth)));
      assert.ok(strokes[0] > strokes.at(-1));
      if (shots && [390, 1440].includes(width)) {
        await widget.screenshot({ path: join(shots, `tag-network-${width}.png`) });
      }
      const first = widget.getByRole('radio', { name: '城市漫步' });
      await first.focus();
      await page.keyboard.press('ArrowRight');
      assert.ok(await widget.getByRole('radio', { name: '阅读' }).isChecked());
      assert.equal(await plot.locator('.network-center strong').textContent(), '阅读');
      const labels = await plot.locator('a').evaluateAll(links => links.map(link => {
        const rect = link.getBoundingClientRect();
        return { top: rect.top, bottom: rect.bottom, left: rect.left, right: rect.right, height: rect.height };
      }));
      for (const label of labels) assert.ok(label.height >= 48 && label.left >= 0 && label.right <= width);
      for (const [i, a] of labels.entries()) {
        for (const b of labels.slice(i + 1)) {
          assert.ok(a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top);
        }
      }
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
      await plot.getByRole('link', { name: /书评/ }).click();
      await page.getByRole('heading', { name: '标签：书评' }).waitFor();
      console.log(`PASS ${width}px，无脚本切换中心标签，4 条真实关系、48px 目标、无重叠并可导航`);
    } finally { await context.close(); }
  }

  // The public crawler can discover all tags by following only anchors from the initial HTML.
  const context = await browser.newContext({ javaScriptEnabled: false });
  try {
    const page = await context.newPage();
    await page.goto(fixture.origin);
    assert.ok((await page.locator('.tag-network a').count()) <= 16);
    await page.getByRole('link', { name: '全部 241 个标签' }).click();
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
    console.log('PASS 从首页原生链接遍历 6 页目录，241 个规范标签全部可发现且互不重复');

    // A theme can place the same widget in multiple slots. Share the read, keep the controls separate.
    fixture.theme.layout.home_rows[0].widgets = [{ kind: 'tags' }, { kind: 'tags' }];
    const previousReads = fixture.networkReads;
    await page.goto(fixture.origin);
    assert.equal(fixture.networkReads - previousReads, 1);
    const pickers = page.locator('.network-picker');
    await pickers.first().getByRole('radio', { name: '城市漫步' }).focus();
    await page.keyboard.press('ArrowRight');
    assert.ok(await pickers.last().getByRole('radio', { name: '城市漫步' }).isChecked());
    fixture.theme.layout.home_rows[0].widgets.pop();

    // Exercise a label at the 160-byte limit, then isolated and empty collections.
    nodes[0].name = 'a'.repeat(160);
    nodes[1].name = '关'.repeat(53);
    await page.setViewportSize({ width: 320, height: 740 });
    await page.goto(fixture.origin);
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    fixture.network = { nodes: [nodes[0]], edges: [], total_tags: 1 };
    await page.reload();
    assert.equal(await page.locator('.tag-network .tag-list a').textContent(), nodes[0].name);
    assert.equal(await page.locator('.network-plot').count(), 0);
    fixture.network = { nodes: [], edges: [], total_tags: 0 };
    await page.reload();
    await page.getByText('还没有公开标签。').waitFor();
    fixture.tagsUnavailable = true;
    await page.reload();
    await page.getByRole('link', { name: '浏览标签目录' }).waitFor();
    console.log('PASS 长标签、孤立标签、空目录和网络服务暂不可用');
  } finally { await context.close(); }
} finally {
  await browser.close();
  fixture.close();
}
