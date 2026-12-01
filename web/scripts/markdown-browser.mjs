import assert from 'node:assert/strict';
import { testMarkdownNavigation } from './markdown-navigation.mjs';
import { testMermaidPan } from './mermaid-pan-browser.mjs';

async function checkDiagram(host) {
  await host.scrollIntoViewIfNeeded();
  assert.equal(await host.locator('details').count(), 0);
  await host.getByRole('button', {name:'复制Mermaid 源代码', exact:true}).waitFor();
  const frame = host.locator('iframe');
  assert.equal(await frame.getAttribute('sandbox'), 'allow-scripts');
  const svg = frame.contentFrame().locator('svg').first();
  await host.page().waitForFunction(node => node.dataset.state === 'ready', await host.elementHandle());
  await svg.waitFor();
  assert.equal(await host.getAttribute('data-state'), 'ready');
  return svg;
}

async function checkMermaidPlaceholders(editor, origin) {
  const slug = 'mermaid-placeholder-check';
  const tall = Array.from({ length: 20 }, (_, index) => `  n${index}[第 ${index} 步] --> n${index + 1}`).join('\n');
  const markdown = ['~~~mermaid custom-option', 'flowchart LR', '  A --> B', '~~~', '', '短图后的正文。', '',
    '```mermaid', 'flowchart TD', tall, '```', '', '长图后的正文。'].join('\n');
  await editor.locator('#title').fill('Mermaid 占位验证');
  await editor.locator('#slug').fill(slug);
  await editor.locator('#status').selectOption('published');
  await editor.locator('#body').fill(markdown);
  await editor.keyboard.press('Control+s');
  await editor.waitForURL(/\/admin\/posts\/(?!new)[^/?]+$/);
  await editor.locator('#editor[data-bound=true]').waitFor();
  const saved = await editor.locator('#body').inputValue();
  assert.match(saved, /^~~~mermaid custom-option placeholder=\d+x\d+:[a-f\d]{16}/);
  assert.equal((saved.match(/ placeholder=\d+x\d+:[a-f\d]{16}/g) ?? []).length, 2);
  assert.equal(saved.replace(/ placeholder=\d+x\d+:[a-f\d]{16}/g, ''), markdown);
  await editor.reload();
  assert.equal(await editor.locator('#body').inputValue(), saved);
  assert.equal(await editor.locator('[data-markdown-preview] .mermaid-viewport[style*="--diagram-placeholder-width"]').count(), 2);

  for (const width of [1280, 390]) {
    const reader = await editor.context().browser().newPage({ viewport: { width, height: 820 }, reducedMotion: 'reduce' });
    const blocked = Promise.withResolvers();
    try {
      await reader.route(/\/mermaid\.tiny[^/]*\.js(?:\?|$)/, async route => {
        await blocked.promise;
        await route.continue();
      });
      await reader.goto(origin + '/posts/' + slug, { waitUntil: 'domcontentloaded' });
      const charts = reader.locator('.prose mermaid-diagram');
      await charts.first().locator('.mermaid-viewport[style*="--diagram-placeholder-width"]').waitFor();
      const geometry = () => charts.evaluateAll(nodes => nodes.map(node => {
        const viewport = node.querySelector('.mermaid-viewport').getBoundingClientRect();
        const figure = node.getBoundingClientRect();
        return [viewport.width, viewport.height, figure.height, node.nextElementSibling.getBoundingClientRect().top - figure.top];
      }));
      const before = await geometry();
      assert.ok(before[0][1] < before[1][1], 'short and tall charts use the same height');
      blocked.resolve();
      await checkDiagram(charts.first());
      await checkDiagram(charts.last());
      await charts.last().getByRole('button', { name: '拖动图表' }).waitFor();
      assert.deepEqual(await geometry(), before, 'drawing or showing the drag handle moved the following text');
      const short = charts.first().locator('iframe');
      assert.ok(Math.abs((await short.boundingBox()).height - before[0][1]) <= 1, 'the measured short chart did not fit its placeholder');
    } finally {
      blocked.resolve();
      await reader.close();
    }
  }
  console.log('PASS Mermaid 保存后持久化成图尺寸；宽屏与窄屏在成图、显示拖拽按钮前后正文位置不变');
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
    assert.equal(middle.timing.easing, open ? 'cubic-bezier(0.05, 0.7, 0.1, 1)' : 'cubic-bezier(0.2, 0, 0, 1)');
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

async function checkTableRows(table) {
  const rows = await table.locator('tbody > tr').evaluateAll(nodes => nodes.map(row => {
    const style = getComputedStyle(row);
    return { fill: style.backgroundColor, divider: style.borderBlockStartWidth };
  }));
  assert.equal(rows.length, 3);
  assert.equal(new Set(rows.map(row => row.fill)).size, 1, 'table body rows have different fills');
  assert.ok(rows.every(row => row.divider === '1px'), 'a table row is missing its divider');
}

export async function checkPreviewCodeLines(editor) {
  const highlighted = ['const value = "<&>";', '', '  console.log(value);', ''].join('\n');
  const plain = Array.from({ length: 12 }, (_, i) => `item ${i + 1}`).join('\n');
  await editor.locator('#body').fill(['```js', highlighted, '```', '', '```', plain, '```'].join('\n'));
  const blocks = editor.locator('[data-markdown-preview] source-copy[data-kind=code]');
  await blocks.nth(1).waitFor();
  for (const [index, source] of [highlighted, plain].entries()) {
    const block = blocks.nth(index);
    const code = block.locator('pre > code');
    assert.equal(await code.textContent(), source);
    const rows = await code.locator(':scope > .line').evaluateAll(lines => lines.map(line => ({
      text: line.textContent,
      marker: getComputedStyle(line, '::before').content,
      top: line.getBoundingClientRect().top,
    })));
    assert.deepEqual(rows.map(row => row.text), source.split('\n'));
    const spacing = rows[1].top - rows[0].top;
    assert.ok(spacing > 0 && rows.every(({ marker, top }, i) =>
      !['none', 'normal'].includes(marker) && Math.abs(top - rows[0].top - i * spacing) <= 1),
    'each source line, including a blank one, must occupy a single numbered row');
    await block.getByRole('button', { name: '复制代码', exact: true }).click();
    assert.equal(await editor.evaluate(() => navigator.clipboard.readText()), source);
  }
  const characters = (highlighted + plain).replace(/\s/g, '').length;
  assert.equal(await editor.locator('[data-word-count]').textContent(), `${characters} 字`);
  console.log('PASS 高亮与纯文本代码逐行显示，空行、缩进、剪贴板源码和预览字数正确');
}

async function checkHorizontalScrollbars(page, prose) {
  const prior = page.viewportSize();
  await page.setViewportSize({ width: 320, height: 823 });
  for (const selector of ['source-copy[data-kind=code] > pre', '.markdown-table', '.math-display']) {
    const viewport = prose.locator(selector).first();
    await viewport.evaluate(el => el.scrollIntoView({ block: 'center', behavior: 'instant' }));
    const track = viewport.locator('xpath=..').locator('[role=scrollbar][aria-orientation=horizontal]');
    await track.waitFor();
    const id = await viewport.getAttribute('id');
    assert.equal(await track.getAttribute('aria-controls'), id);
    const box = await viewport.boundingBox();
    const trackBox = await track.boundingBox();
    assert.ok(trackBox.x > box.x && trackBox.x + trackBox.width < box.x + box.width
      && trackBox.y + trackBox.height < box.y + box.height, JSON.stringify({ selector, box, trackBox }));
    assert.equal(await track.evaluate(el => getComputedStyle(el).opacity), '0');
    await track.press('End');
    await page.waitForFunction(id => {
      const el = document.getElementById(id);
      return el.scrollWidth > el.clientWidth && Math.abs(el.scrollLeft - (el.scrollWidth - el.clientWidth)) <= 1;
    }, id);
    assert.equal(await track.evaluate(el => getComputedStyle(el).opacity), '1');
    if (selector.includes('pre')) {
      const thumb = await track.locator('.overlay-scrollbar-thumb').boundingBox();
      const y = thumb.y + thumb.height / 2;
      await page.mouse.move(thumb.x + thumb.width / 2, y);
      await page.mouse.down();
      await page.mouse.move(trackBox.x + 1, y, { steps: 5 });
      await page.mouse.up();
      await page.waitForFunction(id => document.getElementById(id).scrollLeft === 0, id);
    }
    assert.equal(await viewport.evaluate(el => el.getBoundingClientRect().height), box.height);
    await page.emulateMedia({ forcedColors: 'active' });
    assert.equal(await track.isVisible(), false);
    assert.equal(await viewport.evaluate(el => getComputedStyle(el).scrollbarWidth), 'auto');
    await page.emulateMedia({ forcedColors: null });
  }
  await page.setViewportSize(prior);
  console.log('PASS 代码块、宽表格和独立公式使用悬浮横向胶囊，键盘、拖动、尺寸稳定及强制颜色回退');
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
  assert.equal(await prose.locator('source-copy[data-kind=math]').count(), await equations.count());
  assert.equal(await prose.locator('p source-copy[data-kind=math]').count(), 0);
  for (const kind of ['code', 'math', 'mermaid']) {
    const block = prose.locator(`source-copy[data-kind=${kind}]`).first();
    const source = kind === 'mermaid' ? block.locator('xpath=..').locator('.mermaid-source code')
      : kind === 'math' ? block.locator('annotation[encoding="application/x-tex"]') : block.locator('pre > code');
    const expected = await source.textContent();
    await block.locator('.source-copy-button').click();
    assert.equal(await page.evaluate(() => navigator.clipboard.readText()), expected);
    await page.locator('.toast[data-kind=success]').last().waitFor();
  }
  await page.emulateMedia({reducedMotion:'no-preference'});
  await page.evaluate(() => window.dispatchEvent(new CustomEvent('sloray:toast', {detail:{message:'动画验证',kind:'success'}})));
  const toast = page.locator('.toast').filter({hasText:'动画验证'});
  const enter = await toast.evaluate(node => ({...node.getAnimations()[0].effect.getTiming(), easing:getComputedStyle(node).animationTimingFunction}));
  assert.equal(enter.duration, 350);
  assert.equal(enter.easing, 'cubic-bezier(0.05, 0.7, 0.1, 1)');
  await toast.getByRole('button', {name:'关闭通知'}).click();
  const exit = await toast.evaluate(node => ({...node.getAnimations()[0].effect.getTiming(), easing:getComputedStyle(node).animationTimingFunction}));
  assert.equal(exit.duration, 200);
  assert.equal(exit.easing, 'cubic-bezier(0.2, 0, 0, 1)');
  await toast.waitFor({state:'detached'});
  for (const close of await page.locator('.toast .toast-close').all()) await close.click();
  await page.waitForFunction(() => !document.querySelector('.toast'));
  await page.mouse.move(0, 0);
  await page.evaluate(() => window.dispatchEvent(new CustomEvent('sloray:toast', {detail:{message:'自动关闭验证',kind:'success'}})));
  const autoClose = page.locator('.toast').filter({hasText:'自动关闭验证'});
  await autoClose.waitFor();
  const shownAt = Date.now();
  await autoClose.waitFor({state:'detached',timeout:4000});
  assert.ok(Date.now() - shownAt >= 2000, 'success toast disappeared before it could be read');
  await page.locator('[data-comment-open]').click();
  const dialog = page.locator('[data-comment-dialog]');
  await page.waitForFunction(() => document.querySelector('[data-comment-dialog]').dataset.dialogPhase === 'open');
  assert.equal(await dialog.evaluate(node => getComputedStyle(node, '::backdrop').backdropFilter), 'blur(8px)');
  await dialog.getByRole('button', {name:'关闭评论'}).click();
  await page.waitForFunction(() => !document.querySelector('[data-comment-dialog]').open);
  await page.screenshot({path:'.dev-cache/source-copy-desktop.png'});
  console.log('PASS 代码/独立公式/Mermaid 源码复制、行内公式无按钮、成功 Toast 2.5s 自动关闭、Toast 与评论框 MD3 进入/退出曲线');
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
      height: node.clientHeight, width: node.clientWidth,
      limit: parseFloat(getComputedStyle(node).maxBlockSize),
    }));
    assert.ok(Math.abs(geometry.height - Math.min(geometry.width * .75, geometry.limit)) <= 1, 'legacy diagram did not preserve its fallback size');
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
  await checkTableRows(prose.locator('.markdown-table'));
  await checkDiagram(diagrams.first());
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await audit();
  await page.setViewportSize(viewport);
  await page.emulateMedia({ colorScheme: 'light' });
  await checkTableRows(prose.locator('.markdown-table'));
  console.log('PASS 浅色与深色正文表格的数据行底色一致，细线分隔');
  await checkHorizontalScrollbars(page, prose);

  // A live preview replaces its HTML after each edit. New diagrams must also connect.
  const editor = await page.context().newPage();
  try {
    await editor.goto(origin + '/admin/posts/new');
    await editor.locator('#editor[data-bound=true]').waitFor();
    await checkPreviewCodeLines(editor);
    await editor.locator('#body').fill('观测距离 $d_1$。\n\n$$\n\\frac{1}{3}\n$$\n\n> [!WARNING]\n> 雨天暂停观测。\n\n<details><summary>补充记录</summary>\n\n现场笔记。\n\n</details>\n\n```mermaid\nflowchart LR\n  A --> B\n```');
    const preview = editor.locator('[data-markdown-preview]');
    await preview.locator('.markdown-alert-warning').waitFor();
    assert.equal(await preview.locator('p math msub').count(), 1);
    assert.equal(await preview.locator('math[display="block"] mfrac').count(), 1);
    await checkExpansion(editor, '[data-markdown-preview] details:not(mermaid-diagram details)', '[data-markdown-preview] details:not(mermaid-diagram details) > summary', 'prose-expand');
    await checkDiagram(preview.locator('mermaid-diagram'));
    await editor.locator('#body').fill('```mermaid\nunknownDiagram\n```');
    const source = preview.locator('mermaid-diagram[data-state="error"] .mermaid-source code');
    await source.waitFor({state:'attached'});
    assert.equal((await source.textContent()).trim(), 'unknownDiagram');
    await preview.getByRole('button', {name:'复制Mermaid 源代码', exact:true}).click();
    assert.equal((await editor.evaluate(() => navigator.clipboard.readText())).trim(), 'unknownDiagram');
    await checkMermaidPlaceholders(editor, origin);
  } finally {
    await editor.close();
  }

  const fallback = await page.context().browser().newContext({ javaScriptEnabled: false });
  try {
    const reader = await fallback.newPage();
    await reader.goto(sampleUrl);
    const marker = await reader.locator('.prose pre > code > .line').first().evaluate(line => getComputedStyle(line, '::before').content);
    assert.ok(!['none', 'normal'].includes(marker), 'article code lost its line numbers without JavaScript');
    assert.equal(await reader.locator('.prose mermaid-diagram .mermaid-source pre code').count(), 2);
    assert.equal(await reader.locator('.prose .markdown-alert').count(), 5);
    assert.equal(await reader.locator('.prose math[display="block"]').count(), 2);
    assert.equal(await reader.locator('.prose .markdown-table').evaluate(el => getComputedStyle(el).scrollbarWidth), 'auto');
    await reader.getByText('展开现场速记', {exact:true}).click();
    assert.equal(await reader.locator('.prose details').last().evaluate(node => node.open), true);
  } finally {
    await fallback.close();
  }
  console.log('PASS 样稿 GitHub 提示、嵌套引用、两种 Mermaid 图、LaTeX 行内及独立公式、移动深色布局、实时编辑预览、图框占位、目录/正文/Dock 展开收起中间帧、键盘反向切换、减少动态效果及无 JS 阅读');
}
