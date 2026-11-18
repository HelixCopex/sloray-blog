import assert from 'node:assert/strict';

export async function testEditorPreview(page, origin) {
  const source = '\n# 分栏联动\n\n' +
    '在较窄的正文栏中自动换行。'.repeat(110) + '\n'.repeat(150) +
    Array.from({length: 28}, (_, index) => `## 第 ${index + 1} 节\n\n观测记录 ${index + 1}。\n\n`).join('');
  await page.goto(origin + '/admin/posts/new');
  await page.setViewportSize({ width: 785, height: 849 });
  const body = page.getByRole('textbox', { name: '正文', exact: true });
  const preview = page.locator('[data-markdown-preview]');
  const tools = page.getByRole('group', { name: 'Markdown 格式' });
  await page.locator('#editor[data-bound=true]').waitFor();
  assert.equal(await page.getByText('返回文章列表', { exact: true }).count(), 0);
  assert.equal(await page.getByText('支持标题、列表', { exact: false }).count(), 0);
  assert.equal(await body.inputValue(), '');
  assert.equal(await tools.getByRole('button').count(), 16);
  assert.equal(await tools.locator('button > svg').count(), 16);

  await body.fill(source);
  const before = preview.getByText('观测记录 12。', { exact: true });
  await before.waitFor();
  await body.focus();
  await body.evaluate((node, offset) => node.setSelectionRange(offset, offset), source.indexOf('观测记录 12。') + 1);
  await page.waitForFunction(() => document.querySelector('[data-editor-active]')?.textContent === '观测记录 12。');
  await page.keyboard.insertText('新');
  await page.waitForFunction(() => document.querySelector('[data-editor-active]')?.textContent === '观新测记录 12。');
  const count = page.locator('[data-word-count]');
  assert.match(await count.evaluate(node => getComputedStyle(node).fontFamily), /JetBrains Mono/);
  assert.equal(await count.textContent(), `${source.replace(/\s/g, '').length + 1} 字`);

  // Start from a preview block whose source/preview heights differ substantially.
  const target = preview.getByRole('heading', { name: '第 5 节' });
  const targetTop = await target.evaluate(node => {
    const pane = node.parentElement;
    return Math.round(pane.scrollTop + node.getBoundingClientRect().top - pane.getBoundingClientRect().top - parseFloat(getComputedStyle(pane).paddingTop));
  });
  await body.evaluate(node => { node.blur(); });
  await preview.evaluate((node, y) => { node.scrollTop = y; }, targetTop);
  await page.waitForFunction(() => document.querySelector('#body').scrollTop > 500);
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  const sourceTop = await body.evaluate(node => node.scrollTop);
  const sourceRatio = await body.evaluate(node => node.scrollTop / (node.scrollHeight - node.clientHeight));
  const previewRatio = await preview.evaluate(node => node.scrollTop / (node.scrollHeight - node.clientHeight));
  assert.ok(Math.abs(sourceRatio - previewRatio) > .04, `expected distinct ratios for the same source block: ${sourceRatio}, ${previewRatio}`);
  await body.evaluate(node => { node.scrollTop = 0; });
  await page.waitForFunction(() => document.querySelector('[data-markdown-preview]').scrollTop === 0);
  await body.evaluate((node, y) => { node.scrollTop = y; }, sourceTop);
  await page.waitForFunction(y => Math.abs(document.querySelector('[data-markdown-preview]').scrollTop - y) <= 3, targetTop);

  const panes = page.locator('[data-editor-columns] > .editor-pane');
  const left = await panes.nth(0).boundingBox(), right = await panes.nth(1).boundingBox();
  assert.ok(Math.abs(left.x + left.width - right.x) <= 1);
  assert.equal(left.y, right.y);
  await panes.first().scrollIntoViewIfNeeded();
  await page.screenshot({path: '.dev-cache/editor-preview-785.png'});

  await body.fill('第一项\n第二项');
  await body.selectText();
  await tools.getByRole('button', { name: '编号列表' }).click();
  assert.equal(await body.inputValue(), '1. 第一项\n2. 第二项');
  await preview.locator('ol li').last().waitFor();
  await body.press('ControlOrMeta+z');
  assert.equal(await body.inputValue(), '第一项\n第二项');
  await tools.getByRole('button', { name: '表格' }).click();
  assert.match(await body.inputValue(), /^第一项\n第二项\n\n\| 列一/);
  await preview.getByRole('table').waitFor();

  const views = page.getByRole('group', { name: '编辑器视图' });
  const workspace = page.locator('.editor-workspace');
  const switchView = button => button.evaluate(async node => {
    node.click();
    const [animation] = node.closest('[data-markdown-editor]').querySelector('.editor-workspace').getAnimations();
    await animation?.finished;
    return Boolean(animation);
  });
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  for (const width of [785, 320]) {
    await page.setViewportSize({ width, height: 849 });
    for (const [name, editing, previewing] of [['只预览', false, true], ['只编辑', true, false], ['分栏', true, true]]) {
      const button = views.getByRole('button', { name });
      assert.ok(await switchView(button), `${width}px ${name} should animate`);
      assert.equal(await button.getAttribute('aria-pressed'), 'true');
      assert.equal(await body.isVisible(), editing);
      assert.equal(await tools.isVisible(), editing);
      assert.equal(await preview.isVisible(), previewing);
      if (!editing) {
        const controls = await views.boundingBox(), content = await workspace.boundingBox();
        assert.equal(content.y - controls.y - controls.height, 12, `${width}px preview gap`);
      }
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    }
  }
  await page.emulateMedia({ reducedMotion: 'reduce' });
  assert.equal(await switchView(views.getByRole('button', { name: '只预览' })), false);
  assert.equal(await body.isVisible(), false);
  assert.equal(await preview.isVisible(), true);
  await page.emulateMedia({ reducedMotion: null });
  console.log('PASS 文章编辑分栏无缝排列、双向按块滚动、键入后高亮、字数位置和字体、图标格式操作/撤销、785px 与 320px 三种视图动效和预览间距、减少动态效果');
}
