import assert from 'node:assert/strict';
import { testMarkdownNavigation } from './markdown-navigation.mjs';
import { testMermaidPan } from './mermaid-pan-browser.mjs';

async function checkDiagram(host) {
  await host.scrollIntoViewIfNeeded();
  await host.locator('details:not([open])').waitFor({ state: 'attached' });
  const frame = host.locator('iframe');
  assert.equal(await frame.getAttribute('sandbox'), 'allow-scripts');
  const svg = frame.contentFrame().locator('svg').first();
  await host.page().waitForFunction(node => node.dataset.state === 'ready', await host.elementHandle());
  await svg.waitFor();
  assert.equal(await host.getAttribute('data-state'), 'ready');
  return svg;
}

async function checkExpansion(page, surface, trigger, id) {
  const element = page.locator(surface);
  const articleGeometry = () => ({
    height: document.documentElement.scrollHeight,
    proseTop: document.querySelector('.reading-content').getBoundingClientRect().top + scrollY,
  });
  for (const open of [true, false]) {
    const layout = id === 'toc-expand' ? await page.evaluate(articleGeometry) : undefined;
    const before = await element.boundingBox();
    await page.locator(trigger).click();
    const middle = await element.evaluate((node, id) => {
      const animation = node.getAnimations().find(animation => animation.id === id);
      if (!animation) throw new Error(id + ' did not animate');
      animation.pause();
      animation.currentTime = animation.effect.getTiming().duration / 2;
      return {
        height:node.getBoundingClientRect().height,
        inert:node.querySelector(':scope > nav, :scope > markdown-disclosure').inert,
        timing:animation.effect.getTiming(),
      };
    }, id);
    assert.equal(middle.timing.duration, open ? 350 : 200);
    assert.equal(middle.timing.easing, open ? 'cubic-bezier(0.05, 0.7, 0.1, 1)' : 'cubic-bezier(0.3, 0, 0.8, 0.15)');
    if (layout) assert.deepEqual(await page.evaluate(articleGeometry), layout, 'TOC animation shifted the article or changed page length');
    await element.evaluate((node, id) => node.getAnimations().find(animation => animation.id === id).finish(), id);
    await page.waitForFunction(surface => !document.querySelector(surface).classList.contains('disclosure-moving'), surface);
    const after = await element.boundingBox();
    if (layout) assert.deepEqual(await page.evaluate(articleGeometry), layout, 'expanded TOC shifted the article or changed page length');
    assert.ok(middle.height > Math.min(before.height, after.height) && middle.height < Math.max(before.height, after.height), `${id} (${open ? 'opening' : 'closing'}) lacked an intermediate size: ${before.height} -> ${middle.height} -> ${after.height}`);
    assert.equal(middle.inert, !open, 'closing content stayed interactive');
    assert.equal(await element.evaluate(node => node.open), open);
    assert.equal(await page.locator(trigger).getAttribute('aria-expanded'), String(open));
    assert.equal(await element.locator(':scope > nav, :scope > markdown-disclosure').evaluate(node => node.inert), false, 'native details content became permanently unsearchable');
  }
  if (id === 'toc-expand') console.log('PASS 手机目录展开/收起的中间帧与终态：页面总高和正文起点保持不变');
}

export async function testRichMarkdown(page, origin, audit) {
  await testMarkdownNavigation(page.context().browser(), origin);
  await testMermaidPan(page.context().browser(), origin);
  // This is the article from docs/markdown-sample.md, served from a temporary database.
  const sampleUrl = origin + '/posts/markdown-sample';
  await page.goto(sampleUrl);
  const prose = page.locator('.reading-page .prose');
  assert.equal(await prose.locator('blockquote blockquote').count(), 1);
  assert.ok(await prose.locator('p math msub').count() > 0);
  const equations = prose.locator('math[display="block"]');
  assert.equal(await equations.count(), 2);
  for (const equation of await equations.all()) {
    assert.ok(await equation.locator('mfrac').count() > 0);
    assert.ok((await equation.locator('annotation[encoding="application/x-tex"]').textContent()).includes('\\sum'));
  }
  for (const kind of ['note', 'tip', 'important', 'warning', 'caution']) {
    assert.equal(await prose.locator('.markdown-alert-' + kind).count(), 1);
  }
  const originalViewport = page.viewportSize();
  await page.setViewportSize({width: 412, height: 823});
  await page.emulateMedia({reducedMotion:'no-preference'});
  // Let the responsive menu and deferred chapter measurements finish their
  // ResizeObserver/frame work before comparing the disclosure's geometry.
  await page.waitForFunction(() => !document.querySelector('reading-toc details').open);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await checkExpansion(page, 'reading-toc details', 'reading-toc summary', 'toc-expand');
  const notes = '.prose details:not(mermaid-diagram details)';
  await checkExpansion(page, notes, notes + ' > summary', 'prose-expand');
  // Reversing an in-flight expansion must leave native state and focus consistent.
  await page.locator(notes + ' > summary').focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Escape');
  await page.waitForFunction(selector => !document.querySelector(selector).classList.contains('disclosure-moving'), notes);
  assert.equal(await page.locator(notes).evaluate(node => node.open), false);
  assert.equal(await page.locator(notes + ' > summary').evaluate(node => node === document.activeElement), true);
  await page.locator('[data-dock-toggle]').click();
  await page.waitForFunction(() => document.querySelector('site-dock')?.dataset.disclosure === 'open' && !document.querySelector('site-dock[data-moving]'));
  assert.ok((await page.locator('.dock-rail-surface').boundingBox()).height > 66);
  await page.locator('[data-dock-toggle]').click();
  await page.waitForFunction(() => document.querySelector('site-dock')?.dataset.disclosure === 'closed' && !document.querySelector('site-dock[data-moving]'));
  await page.emulateMedia({reducedMotion:'reduce'});
  await page.locator('reading-toc summary').click();
  await page.locator(notes + ' > summary').click();
  assert.equal(await page.locator(notes).evaluate(node => node.getAnimations().length), 0);
  assert.equal(await page.locator(notes).evaluate(node => node.open), true);
  await page.locator(notes + ' > summary').click();
  assert.equal(await page.locator('reading-toc details').evaluate(node => node.getAnimations().length), 0);
  await page.locator('reading-toc summary').click();
  await page.emulateMedia({reducedMotion:'no-preference'});
  await page.setViewportSize(originalViewport);
  const diagrams = prose.locator('mermaid-diagram');
  assert.equal(await diagrams.count(), 2);
  const tocLink = await page.locator('reading-toc[data-ready=true] nav a').first().elementHandle();
  for (const diagram of await diagrams.all()) {
    await diagram.scrollIntoViewIfNeeded();
    const svg = await checkDiagram(diagram);
    const geometry = await diagram.locator('.mermaid-viewport').evaluate(node => ({
      height: node.clientHeight, drawing: node.querySelector('iframe').getBoundingClientRect().height,
      limit: parseFloat(getComputedStyle(node).maxBlockSize),
    }));
    assert.ok(Math.abs(geometry.height - Math.min(geometry.drawing, geometry.limit)) <= 1, 'Mermaid kept unused space below the drawing');
    assert.equal(await diagram.locator('iframe').evaluate(node => getComputedStyle(node).borderWidth), '0px');
    assert.ok(await svg.locator(':scope > title').textContent());
    assert.ok(await svg.locator(':scope > desc').textContent());
  }
  assert.ok(await tocLink.evaluate(link => link.isConnected), 'drawing a diagram replaced the TOC links');
  await tocLink.dispose();
  await audit();

  const viewport = page.viewportSize();
  await page.setViewportSize({ width: 320, height: 800 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await checkDiagram(diagrams.first());
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await audit();
  await page.setViewportSize(viewport);
  await page.emulateMedia({ colorScheme: 'light' });

  // A live preview replaces its HTML after each edit. New diagrams must also connect.
  const editor = await page.context().newPage();
  try {
    await editor.goto(origin + '/admin/posts/new');
    await editor.locator('#editor[data-bound=true]').waitFor();
    await editor.locator('#body').fill('观测距离 $d_1$。\n\n$$\n\\frac{1}{3}\n$$\n\n> [!WARNING]\n> 雨天暂停观测。\n\n<details><summary>补充记录</summary>\n\n现场笔记。\n\n</details>\n\n```mermaid\nflowchart LR\n  A --> B\n```');
    const preview = editor.locator('[data-markdown-preview]');
    await preview.locator('.markdown-alert-warning').waitFor();
    assert.equal(await preview.locator('p math msub').count(), 1);
    assert.equal(await preview.locator('math[display="block"] mfrac').count(), 1);
    await checkExpansion(editor, '[data-markdown-preview] details:not(mermaid-diagram details)', '[data-markdown-preview] details:not(mermaid-diagram details) > summary', 'prose-expand');
    await checkDiagram(preview.locator('mermaid-diagram'));
    await editor.locator('#body').fill('```mermaid\nunknownDiagram\n```');
    const source = preview.locator('mermaid-diagram[data-state="error"] details[open] code');
    await source.waitFor();
    assert.equal((await source.textContent()).trim(), 'unknownDiagram');
  } finally {
    await editor.close();
  }

  const fallback = await page.context().browser().newContext({ javaScriptEnabled: false });
  try {
    const reader = await fallback.newPage();
    await reader.goto(sampleUrl);
    assert.equal(await reader.locator('.prose mermaid-diagram details[open] pre code').count(), 2);
    assert.equal(await reader.locator('.prose .markdown-alert').count(), 5);
    assert.equal(await reader.locator('.prose math[display="block"]').count(), 2);
    await reader.getByText('展开现场速记', {exact:true}).click();
    assert.equal(await reader.locator('.prose details').last().evaluate(node => node.open), true);
  } finally {
    await fallback.close();
  }
  console.log('PASS 样稿 GitHub 提示、嵌套引用、两种 Mermaid 图、LaTeX 行内及独立公式、移动深色布局、实时编辑预览、图框高度适配、目录/正文/Dock 展开收起中间帧、键盘反向切换、减少动态效果及无 JS 阅读');
}
