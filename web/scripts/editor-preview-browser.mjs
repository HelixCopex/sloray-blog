import assert from 'node:assert/strict';

async function positionSource(body, text, height, caret = false) {
  await body.evaluate((field, { text, height, caret }) => {
    if (caret) field.focus({ preventScroll: true });
    else field.blur();
    const overlay = field.previousElementSibling;
    const walker = document.createTreeWalker(overlay, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const node = walker.currentNode, offset = node.data.indexOf(text);
      if (offset < 0) continue;
      const range = document.createRange();
      range.setStart(node, offset);
      range.setEnd(node, offset + 1);
      const rect = range.getBoundingClientRect();
      const row = rect.top + rect.height / 2 - overlay.getBoundingClientRect().top + overlay.scrollTop;
      field.scrollTop = row - height;
      if (caret) {
        const selection = field.value.indexOf(text);
        field.setSelectionRange(selection, selection);
      }
      return;
    }
    throw new Error(`Missing source line: ${text}`);
  }, { text, height, caret });
}

function expectPreviewPosition(page, text, height) {
  return page.waitForFunction(({ text, height }) => {
    const block = document.querySelector('[data-editor-active]');
    if (block?.textContent !== text) return false;
    const viewport = block.parentElement;
    const bounds = block.getBoundingClientRect();
    const lineCenter = Math.min(bounds.height / 2, parseFloat(getComputedStyle(viewport).lineHeight) / 2);
    return Math.abs(bounds.top + lineCenter - viewport.getBoundingClientRect().top - height) <= 2;
  }, { text, height });
}

async function testThumbnailProjection(page, body, preview) {
  const sections = Array.from({ length: 30 }, (_, index) => `## 缩略定位 ${index}\n\n可见正文 ${index}。`);
  const markdown = [
    '# 开头', '**粗体** [链接](/about?ignore=yes) `代码` 👋[^n]',
    '> [!TIP]\n> 提示正文',
    `![图片描述](/favicon.svg){width=5000 height=3000 thumbnail=webp:${'Aa0+'.repeat(2500)}}`,
    ...sections, '[^n]: 注释正文',
  ].join('\n\n');
  await body.fill(markdown);
  await preview.getByRole('heading', { name: '缩略定位 12', exact: true }).waitFor();
  const count = Array.from(('开头粗体链接代码👋提示正文注释正文' + sections.map((_, index) => `缩略定位${index}可见正文${index}。`).join(''))).length;
  assert.equal(await page.locator('[data-word-count]').textContent(), `${count} 字`);

  const text = '## 缩略定位 12';
  const center = await body.evaluate(node => node.clientHeight / 2);
  await positionSource(body, text, center);
  await expectPreviewPosition(page, text.slice(3), center);

  const anchor = await preview.getByRole('heading', { name: text.slice(3), exact: true }).elementHandle();
  const previewTop = await preview.evaluate(node => node.scrollTop);
  let requests = 0;
  const record = request => { if (request.method() === 'POST' && new URL(request.url()).pathname === '/admin/preview') requests++; };
  page.on('request', record);
  try {
    for (const [label, expanded] of [['展开 Base64', true], ['折叠 Base64', false]]) {
      await page.getByRole('button', { name: label, exact: true }).click();
      await page.waitForFunction(({ text, center, expanded }) => {
        const overlay = document.querySelector('.editor-source-highlight');
        if (overlay.textContent.includes('Aa0+'.repeat(50)) !== expanded) return false;
        const walker = document.createTreeWalker(overlay, NodeFilter.SHOW_TEXT);
        while (walker.nextNode()) {
          const node = walker.currentNode, index = node.data.indexOf(text);
          if (index < 0) continue;
          const range = document.createRange();
          range.setStart(node, index);
          range.setEnd(node, index + 1);
          const { y, height } = range.getBoundingClientRect();
          return Math.abs(y + height / 2 - overlay.getBoundingClientRect().top - center) <= 2;
        }
        return false;
      }, { text, center, expanded });
      assert.equal(await preview.evaluate(node => node.scrollTop), previewTop);
      assert.equal(await anchor.evaluate(node => node.hasAttribute('data-editor-active')), true);
      assert.equal(await page.locator('[data-word-count]').textContent(), `${count} 字`);
    }
    assert.equal(requests, 0);
  } finally {
    page.off('request', record);
    await anchor.dispose();
  }
  const next = '## 缩略定位 20';
  await positionSource(body, next, center);
  await expectPreviewPosition(page, next.slice(3), center);
  console.log('PASS Base64 展开折叠时两栏保持位置，随后继续跟随滚动，字数排除 Markdown 格式和图片属性');
}

export async function testEditorPreview(page, origin) {
  const source = '\n# 分栏联动\n\n**强调** 与 [链接](/about)。\n\n```html\n<b>代码</b>\n```\n\n' +
    '在较窄的正文栏中自动换行。'.repeat(110) + '\n'.repeat(150) +
    Array.from({length: 28}, (_, index) => `## 第 ${index + 1} 节\n\n观测记录 ${index + 1}。\n\n`).join('');
  await page.goto(origin + '/admin/posts/new');
  await page.setViewportSize({ width: 785, height: 849 });
  const body = page.getByRole('textbox', { name: '正文', exact: true });
  const sourceText = page.locator('.editor-source-highlight');
  const preview = page.locator('[data-markdown-preview]');
  const tools = page.getByRole('group', { name: 'Markdown 格式' });
  await page.locator('#editor[data-bound=true]').waitFor();
  assert.equal(await page.locator('footer.site').count(), 0);
  assert.equal(await page.getByText('返回文章列表', { exact: true }).count(), 0);
  assert.equal(await page.getByText('支持标题、列表', { exact: false }).count(), 0);
  assert.equal(await body.inputValue(), '');
  const formats = page.getByRole('button', { name: 'Markdown 格式', exact: true });
  assert.equal(await formats.locator('use').getAttribute('href'), '#mi-markdown');
  assert.equal(await tools.count(), 0);
  await formats.click();
  assert.equal(await tools.getByRole('button').count(), 16);
  assert.equal(await tools.locator('button > svg').count(), 16);

  await testThumbnailProjection(page, body, preview);
  await body.fill(source);
  await sourceText.locator('[data-syntax="heading"]').first().waitFor();
  assert.equal(await sourceText.textContent(), source + '\u200b');
  assert.equal(await sourceText.locator('[data-syntax="link"]').textContent(), '[链接](/about)');
  assert.equal(await sourceText.locator('[data-syntax="marker"]').first().textContent(), '**');
  assert.equal(await sourceText.locator('b').count(), 0);
  assert.ok((await sourceText.locator('[data-syntax="code"]').allTextContents()).includes('<b>代码</b>'));
  assert.equal(await body.evaluate(field => field.scrollHeight), await sourceText.evaluate(layer => layer.scrollHeight));
  const before = preview.getByText('观测记录 12。', { exact: true });
  await before.waitFor();
  const middle = await body.evaluate(node => node.clientHeight / 2);
  await positionSource(body, '观测记录 12。', middle - 50, true);
  await expectPreviewPosition(page, '观测记录 12。', middle - 50);
  await page.keyboard.insertText('新');
  await expectPreviewPosition(page, '新观测记录 12。', middle - 50);
  const count = page.locator('[data-word-count]');
  assert.match(await count.evaluate(node => getComputedStyle(node).fontFamily), /JetBrains Mono/);
  const visibleText = '分栏联动强调与链接。<b>代码</b>' + '在较窄的正文栏中自动换行。'.repeat(110)
    + Array.from({ length: 28 }, (_, index) => `第${index + 1}节观测记录${index + 1}。`).join('');
  assert.equal(await count.textContent(), `${visibleText.length + 1} 字`);

  // Align corresponding content after a wrapped paragraph and many source-only lines.
  await positionSource(body, '## 第 5 节', middle);
  await expectPreviewPosition(page, '第 5 节', middle);
  const indicator = page.locator('.editor-block-indicator');
  const motion = await indicator.evaluate(marker => {
    const animation = marker.getAnimations().find(candidate => candidate.id === 'editor-block-move');
    if (!animation) return null;
    animation.pause();
    const [from, to] = animation.effect.getKeyframes();
    animation.currentTime = 125;
    const middle = parseFloat(getComputedStyle(marker).top);
    animation.finish();
    return { from: parseFloat(from.top), to: parseFloat(to.top), middle, duration: animation.effect.getTiming().duration };
  });
  assert.ok(motion && motion.duration === 250 && motion.from > motion.middle && motion.middle > motion.to);
  const sourceTop = await body.evaluate(node => node.scrollTop);
  const reverse = preview.getByRole('heading', { name: '第 9 节', exact: true });
  await reverse.evaluate(node => {
    const pane = node.parentElement;
    pane.scrollTop += node.getBoundingClientRect().top - pane.getBoundingClientRect().top
      + parseFloat(getComputedStyle(pane).lineHeight) / 2 - pane.clientHeight / 2;
  });
  await page.waitForFunction(top => document.querySelector('#body').scrollTop > top
    && document.querySelector('[data-editor-active]')?.textContent === '第 9 节', sourceTop);

  const panes = page.locator('[data-editor-columns] > .editor-pane');
  const left = await panes.nth(0).boundingBox(), right = await panes.nth(1).boundingBox();
  assert.ok(Math.abs(left.x + left.width - right.x) <= 1);
  assert.equal(left.y, right.y);
  await panes.first().scrollIntoViewIfNeeded();
  await page.screenshot({path: '.dev-cache/editor-preview-785.png'});

  const cells = Array.from({ length: 16 }, (_, index) => `记录 ${index + 1}`);
  const tableRow = values => `| ${values.join(' | ')} |`;
  await body.fill(['> 河岸观测记录。'.repeat(20), '', tableRow(cells), tableRow(cells.map(() => '---')), tableRow(cells)].join('\n'));
  await preview.getByRole('table').waitFor();
  await preview.locator('.markdown-table').scrollIntoViewIfNeeded();
  await preview.getByRole('scrollbar', { name: '数据表，可水平滚动' }).waitFor();
  for (const width of [785, 1339]) {
    await page.setViewportSize({ width, height: 849 });
    await assertPaneViewport(page);
    const table = await preview.locator('.markdown-table').evaluate(el => ({
      inner: el.clientWidth, scroll: el.scrollWidth, right: el.getBoundingClientRect().right,
      previewRight: el.closest('[data-markdown-preview]').getBoundingClientRect().right,
    }));
    assert.ok(table.scroll > table.inner && table.right < table.previewRight, JSON.stringify(table));
  }
  await page.setViewportSize({ width: 785, height: 849 });

  await body.fill('第一项\n第二项');
  await body.selectText();
  await tools.getByRole('button', { name: '编号列表' }).click();
  assert.equal(await body.inputValue(), '1. 第一项\n2. 第二项');
  await preview.locator('ol li').last().waitFor();
  await body.press('ControlOrMeta+z');
  assert.equal(await body.inputValue(), '第一项\n第二项');
  await page.waitForFunction(() => document.querySelector('.editor-source-highlight').textContent === '第一项\n第二项');
  await tools.getByRole('button', { name: '表格' }).click();
  assert.match(await body.inputValue(), /^第一项\n第二项\n\n\| 列一/);
  await preview.getByRole('table').waitFor();
  await page.emulateMedia({ forcedColors: 'active' });
  assert.equal(await sourceText.isVisible(), false);
  assert.notEqual(await body.evaluate(field => getComputedStyle(field).color), 'rgba(0, 0, 0, 0)');
  await page.emulateMedia({ forcedColors: null });

  const views = page.getByRole('group', { name: '编辑器视图' });
  const workspace = page.locator('.editor-workspace');
  const switchView = button => button.evaluate(async node => {
    const editor = node.closest('[data-markdown-editor]');
    const columns = editor.querySelector('[data-editor-columns]');
    const tracks = () => {
      const style = getComputedStyle(columns);
      const values = style.gridTemplateColumns.split(' ');
      return (values.length === 2 ? values : style.gridTemplateRows.split(' ')).map(parseFloat);
    };
    const before = tracks();
    node.click();
    const animated = editor.getAnimations({ subtree: true }).filter(animation => animation.id === 'editor-away');
    if (!animated.length) return null;
    const departure = animated[0].effect.getTiming();
    const blur = animated[0].effect.getKeyframes().at(-1).filter;
    animated.forEach(animation => animation.finish());
    await Promise.all(animated.map(animation => animation.finished));
    const incoming = editor.getAnimations({ subtree: true }).filter(animation => ['editor-arrive','editor-panes','editor-toolbar'].includes(animation.id));
    const arrival = incoming.find(animation => animation.id === 'editor-arrive').effect.getTiming();
    const spatial = incoming.find(animation => animation.id === 'editor-panes').effect.getTiming();
    const oneTimeline = incoming.every(animation => animation.startTime === incoming[0].startTime);
    incoming.forEach(animation => { animation.currentTime = 80; });
    const middle = tracks();
    incoming.forEach(animation => animation.finish());
    await Promise.all(incoming.map(animation => animation.finished));
    return { before, middle, after: tracks(), blur, departure, arrival, spatial, oneTimeline };
  });
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  for (const width of [785, 320]) {
    await page.setViewportSize({ width, height: 849 });
    for (const [name, editing, previewing] of [['只预览', false, true], ['只编辑', true, false], ['分栏', true, true], ['只编辑', true, false], ['只预览', false, true], ['分栏', true, true]]) {
      const button = views.getByRole('button', { name });
      const motion = await switchView(button);
      assert.ok(motion, `${width}px ${name} should animate`);
      assert.equal(motion.blur, 'blur(8px)');
      assert.equal(motion.departure.duration, 100);
      assert.equal(motion.arrival.duration, 200);
      assert.match(motion.spatial.easing, /^linear\(/);
      assert.equal(motion.oneTimeline, true);
      assert.ok(motion.before.some((start, index) => {
        const end = motion.after[index], mid = motion.middle[index];
        return mid > Math.min(start, end) + 1 && mid < Math.max(start, end) - 1;
      }), `${width}px ${name}: ${JSON.stringify(motion)}`);
      assert.equal(await button.getAttribute('aria-pressed'), 'true');
      assert.equal(await body.isVisible(), editing);
      assert.equal(await tools.isVisible(), editing);
      assert.equal(await preview.isVisible(), previewing);
      if (!editing) {
        const controls = await page.locator('.editor-controls').boundingBox(), content = await workspace.boundingBox();
        assert.equal(content.y - controls.y - controls.height, 12, `${width}px preview gap`);
      }
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    }
  }
  // Retarget during arrival and let the real clock run through cleanup.
  await views.getByRole('button', { name: '只预览' }).click();
  await page.waitForFunction(() => document.querySelector('[data-editor-columns]').getAnimations().some(animation => animation.id === 'editor-panes'));
  await views.getByRole('button', { name: '只编辑' }).click();
  await page.waitForFunction(() => document.querySelector('[data-editor-columns][data-view="edit"]:not([data-view-moving])'));
  assert.equal(await body.isVisible(), true);
  assert.equal(await preview.isVisible(), false);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  assert.equal(await switchView(views.getByRole('button', { name: '只预览' })), null);
  assert.equal(await body.isVisible(), false);
  assert.equal(await preview.isVisible(), true);
  await page.emulateMedia({ reducedMotion: null });
  await testDesktopImmersive(page, origin);
  await testImmersiveEditor(page, origin);
  await page.setViewportSize({ width: 785, height: 605 });
  await page.goto(origin + '/admin/posts/new');
  await page.getByRole('button', { name: '沉浸编辑' }).click();
  await page.waitForFunction(() => !document.querySelector('[data-immersive-moving]'));
  await assertPaneViewport(page);
  await page.setViewportSize({ width: 320, height: 420 });
  await page.getByRole('button', { name: 'Markdown 格式', exact: true }).click();
  await page.getByRole('button', { name: '编辑备注' }).click();
  await page.waitForFunction(() => !document.querySelector('[data-disclosing]'));
  await assertPaneViewport(page);
  assert.ok(await page.locator('.editor-viewport').evaluate(editor => editor.scrollHeight > editor.clientHeight));
  await assertScrollbarIdleCycle(page, page.getByRole('scrollbar', { name: '编辑器滚动', exact: true }));
  console.log('PASS 785px 与 1339px 分栏宽表格局部滚动、预览贴合；320px 沉浸编辑区外层滚动条自动隐藏且宽度稳定');
}

async function testDesktopImmersive(page, origin) {
  await page.setViewportSize({ width: 1339, height: 849 });
  await page.goto(origin + '/admin/posts/new');
  const launch = page.getByRole('button', { name: '沉浸编辑' });
  const rail = page.locator('header.site');
  const source = page.locator('#body');
  const sourceTrack = page.getByRole('scrollbar', { name: '正文滚动', exact: true });
  const previewTrack = page.getByRole('scrollbar', { name: '正文预览滚动', exact: true });
  await page.locator('#editor[data-bound=true]').waitFor();
  const sourceWidth = await source.evaluate(el => el.clientWidth);
  await source.fill(Array.from({ length: 100 }, (_, index) => `第 ${index + 1} 行`).join('\n\n'));
  await assertScrollbarIdleCycle(page, sourceTrack);
  await assertScrollbarIdleCycle(page, previewTrack);
  await sourceTrack.waitFor();
  assert.equal(await source.evaluate(el => el.clientWidth), sourceWidth);
  await sourceTrack.press('End');
  await page.waitForFunction(() => document.querySelector('.editor-source [role=scrollbar]').getAttribute('aria-valuenow') === '100');
  const thumb = await sourceTrack.locator('.overlay-scrollbar-thumb').boundingBox();
  const track = await sourceTrack.boundingBox();
  await page.mouse.move(thumb.x + thumb.width / 2, thumb.y + thumb.height / 2);
  await page.mouse.down();
  await page.mouse.move(thumb.x + thumb.width / 2, track.y + 1, { steps: 4 });
  await page.mouse.up();
  await page.waitForFunction(() => document.querySelector('#body').scrollTop === 0);
  await page.emulateMedia({ forcedColors: 'active' });
  assert.equal(await sourceTrack.isVisible(), false);
  assert.equal(await source.evaluate(el => getComputedStyle(el).scrollbarWidth), 'auto');
  await page.emulateMedia({ forcedColors: null });

  const initial = await rail.boundingBox();
  const pageWidth = await page.evaluate(() => document.documentElement.clientWidth);
  await launch.click();
  const motion = await rail.evaluate(header => {
    const spring = header.getAnimations().find(animation => animation.id === 'editor-immersive-rail');
    spring.pause();
    spring.currentTime = 0;
    const start = header.getBoundingClientRect().y;
    spring.currentTime = 80;
    const middle = header.getBoundingClientRect().y;
    return { start, middle, easing: spring.effect.getTiming().easing };
  });
  assert.match(motion.easing, /^linear\(/);
  assert.ok(Math.abs(motion.start - initial.y) < 1 && motion.middle < initial.y && motion.middle > 16, JSON.stringify(motion));
  await page.waitForFunction(() => !document.querySelector('[data-immersive-moving]'));
  assert.equal((await rail.boundingBox()).y, 16);
  assert.equal(await page.evaluate(() => document.documentElement.clientWidth), pageWidth);
  const media = rail.getByRole('button', { name: '打开媒体选择器' });
  const picker = page.getByRole('dialog', { name: '媒体选择器' });
  await media.click();
  const sample = await picker.evaluate(dialog => {
    const animations = dialog.getAnimations({ subtree: true });
    const motion = animations.find(animation => animation.id === 'dialog-enter');
    const focus = animations.find(animation => animation.id === 'dialog-focus-enter');
    const scrim = animations.find(animation => animation.id === 'dialog-scrim-enter');
    focus.currentTime = 80;
    const style = getComputedStyle(dialog);
    return { modal: dialog.matches(':modal'), focus: style.filter, opacity: Number(style.opacity), scrim: scrim.effect.pseudoElement, spatial: motion.effect.getTiming().easing };
  });
  assert.ok(sample.modal && sample.opacity > 0 && sample.opacity < 1 && /^blur\(/.test(sample.focus), JSON.stringify(sample));
  assert.equal(sample.scrim, '::backdrop');
  assert.match(sample.spatial, /^linear\(/);
  await picker.evaluate(el => { el.style.maxHeight = '18rem'; });
  await assertScrollbarIdleCycle(page, picker.getByRole('scrollbar', { name: '媒体选择器滚动' }));
  await page.keyboard.press('Escape');
  const closing = await picker.evaluate(dialog => dialog.matches(':modal') && dialog.getAnimations().some(animation => animation.id === 'dialog-focus-exit'));
  assert.equal(closing, true);
  await picker.waitFor({ state: 'hidden' });
  assert.equal(await media.evaluate(button => button === document.activeElement), true);
  assert.equal(await launch.getAttribute('aria-pressed'), 'true');
  await launch.evaluate(button => button.click());
  assert.ok(await rail.evaluate(header => header.getAnimations().some(animation => animation.id === 'editor-immersive-rail')));
  await page.waitForFunction(() => !document.querySelector('[data-immersive-lock]'));
  assert.deepEqual(await rail.boundingBox(), initial);
  assert.equal(await page.evaluate(() => document.documentElement.clientWidth), pageWidth);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await media.click();
  assert.equal(await picker.evaluate(dialog => dialog.getAnimations().length), 0);
  await picker.getByRole('button', { name: '关闭', exact: true }).click();
  assert.equal(await picker.isVisible(), false);
  await page.emulateMedia({ reducedMotion: null });
  console.log('PASS 1339px 沉浸侧栏、媒体选择器弹出/失焦与焦点恢复；正文、预览和媒体滚动条自动隐藏、宽度稳定、拖动与强制颜色回退');
}

async function assertScrollbarIdleCycle(page, track) {
  await track.waitFor();
  const id = await track.getAttribute('aria-controls');
  const viewport = page.locator('#' + id);
  const width = () => viewport.evaluate(el => el.clientWidth);
  const waitForOpacity = value => page.waitForFunction(({ id, value }) => {
    const track = document.querySelector(`[role="scrollbar"][aria-controls="${id}"]`);
    return track && getComputedStyle(track).opacity === value;
  }, { id, value });
  await page.mouse.move(1, 1);
  await waitForOpacity('0');
  const originalWidth = await width();
  await viewport.evaluate(el => { el.scrollTop = el.scrollTop > 0 ? 0 : el.scrollHeight; });
  await waitForOpacity('1');
  assert.equal(await width(), originalWidth);
  await waitForOpacity('0');
  assert.equal(await width(), originalWidth);
}

async function testImmersiveEditor(page, origin) {
  await page.setViewportSize({ width: 320, height: 780 });
  await page.route('**/test-editor-palette.svg', route => route.fulfill({
    contentType: 'image/svg+xml',
    // Playwright supplies a permissive CORS header for intercepted requests unless one is set.
    headers: { 'access-control-allow-origin': 'https://unrelated.invalid' },
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><path fill="#206090" d="M0 0h32v16H0z"/><path fill="#102030" d="M0 16h32v16H0z"/></svg>',
  }));
  await page.route('**/test-editor-large.svg', route => route.fulfill({
    contentType: 'image/svg+xml',
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="5000" height="2813"><rect width="100%" height="100%" fill="#206090"/></svg>',
  }));
  for (const [kind, label] of [['posts', '文章'], ['pages', '页面']]) {
    await page.goto(`${origin}/admin/${kind}/new`);
    await page.locator('#editor[data-bound=true]').waitFor();
    const dock = page.locator('site-dock');
    const save = dock.getByRole('button', { name: '保存草稿', exact: true });
    const publish = dock.getByRole('button', { name: '发布' + label, exact: true });
    assert.ok(await save.isVisible() && await publish.isVisible());
    assert.equal(await dock.locator('.dock-overflow-items').getAttribute('hidden'), '');
    await page.locator('#title').fill('沉浸编辑测试');
    await page.locator('#slug').fill('immersive-' + kind);
    const launch = page.getByRole('button', { name: '沉浸编辑' });
    await launch.click();
    const surface = page.locator('.markdown-editor');
    await page.waitForFunction(() => document.querySelector('.markdown-editor').getAnimations().some(animation => animation.id === 'editor-immersive'));
    const expanding = await sampleImmersive(surface);
    assert.ok(expanding.from < expanding.midway && expanding.midway < expanding.to, `${kind}: ${JSON.stringify(expanding)}`);
    assert.match(expanding.easing, /^linear\(/);
    assert.equal(expanding.icon, '#mi-fullscreen_exit');
    await surface.locator('[data-editor-columns]').waitFor();
    await page.waitForFunction(() => !document.querySelector('[data-immersive-moving]'));
    assert.deepEqual(await surface.boundingBox(), { x: 0, y: 0, width: 320, height: 780 });
    await assertPaneViewport(page);
    const title = page.locator('#title');
    assert.ok(await title.evaluate(field => {
      const before = document.activeElement;
      field.focus({ preventScroll: true });
      return !!field.closest('[inert]') && before !== field && document.activeElement === before;
    }), `${label}沉浸编辑时后台标题应无法获得焦点`);
    await page.keyboard.press('Escape');
    const closing = await sampleImmersive(surface);
    assert.ok(closing.from > closing.midway && closing.midway > closing.to, JSON.stringify(closing));
    assert.equal(closing.icon, '#mi-fullscreen');
    await page.waitForFunction(() => !document.querySelector('[data-immersive-moving], [data-immersive-lock]'));
    assert.equal(await surface.getAttribute('data-immersive'), null);
    assert.ok(await title.evaluate(field => {
      field.focus({ preventScroll: true });
      return document.activeElement === field;
    }), `${label}退出沉浸编辑后应恢复标题焦点`);
    const reversal = await launch.evaluate(button => {
      const editor = button.closest('.markdown-editor');
      const getMotion = () => editor.getAnimations().find(animation => animation.id === 'editor-immersive');
      const width = () => editor.getBoundingClientRect().width;
      button.click();
      const opening = getMotion();
      opening.pause();
      opening.currentTime = 75;
      const before = width();
      button.click();
      const closing = getMotion();
      closing.pause();
      closing.currentTime = 0;
      const start = width();
      closing.currentTime = 12;
      const next = width();
      closing.finish();
      return { before, start, next };
    });
    assert.ok(Math.abs(reversal.before - reversal.start) < 1 && reversal.next > reversal.start, JSON.stringify(reversal));
    await page.waitForFunction(() => !document.querySelector('[data-immersive-moving]'));
    await launch.click();
    await page.waitForFunction(() => !document.querySelector('[data-immersive-moving]'));
    const attributes = kind === 'posts' ? '{width=64 height=64}' : '';
    const external = '![外链](https://palette-test.invalid/test-editor-palette.svg){width=32 height=32}';
    const large = kind === 'posts' ? '\n\n![超大图](/test-editor-large.svg){width=5000 height=2813}' : '';
    const manualThumbnail = '\n\n![手选](/test-editor-large.svg){width=5000 height=2813 thumbnail=/test-editor-palette.svg}';
    await page.getByRole('textbox', { name: '正文', exact: true }).fill('# 可公开正文\n\n![占位测试](/test-editor-palette.svg)' + attributes + '\n\n' + external + large);
    if (kind === 'posts') {
      const body = page.getByRole('textbox', { name: '正文', exact: true });
      await body.fill(await body.inputValue() + manualThumbnail);
      const generate = page.locator('.editor-source').getByRole('button', { name: '缩略图', exact: true });
      await generate.waitFor();
      assert.equal(await generate.count(), 1);
      assert.equal(await generate.getAttribute('title'), '为超大图生成缩略图');
      assert.equal(await page.locator('site-dock').getByRole('button', { name: '为大图生成缩略图', exact: true }).count(), 0);
      const writes = [];
      const recordWrite = request => {
        if (['POST', 'PUT'].includes(request.method()) && new URL(request.url()).pathname.startsWith('/api/v1/admin/posts')) writes.push(request);
      };
      page.on('request', recordWrite);
      await page.evaluate(() => {
        const resize = window.createImageBitmap;
        window.createImageBitmap = (source, options) => {
          if (options?.resizeWidth) document.querySelector('#editor').dataset.thumbnailSampling = options.resizeQuality;
          return resize.call(window, source, options);
        };
      });
      try {
        await generate.click();
        await page.getByText('缩略图已写入编辑器，请手动保存。', { exact: true }).waitFor();
      } finally { page.off('request', recordWrite); }
      assert.equal(writes.length, 0, 'thumbnail generation must not save the editor');
      assert.equal(await page.locator('#editor').getAttribute('data-thumbnail-sampling'), 'high');
      assert.match(await body.inputValue(), /thumbnail=webp:…\d+…}/);
      assert.match(await body.inputValue(), /thumbnail=\/test-editor-palette\.svg}/);
      await generate.waitFor({ state: 'hidden' });
      await page.getByRole('button', { name: '展开 Base64' }).click();
      assert.match(await body.inputValue(), /thumbnail=webp:[A-Za-z0-9+/]{96,}=*}/);
      await page.getByRole('button', { name: '折叠 Base64' }).click();
    }
    await page.getByRole('button', { name: '编辑备注' }).click();
    await page.waitForFunction(() => document.querySelector('.editor-notes-slot').getAnimations().some(animation => animation.id === 'editor-disclosure'));
    await page.getByLabel('编辑备注（仅后台可见）').fill('这段只有编辑者可见');
    await publish.click();
    await page.waitForURL(new RegExp('/admin/' + kind + '/(?!new$)'));
    await page.getByRole('button', { name: '编辑备注' }).click();
    assert.equal(await page.getByLabel('编辑备注（仅后台可见）').inputValue(), '这段只有编辑者可见');
    const publicResponse = await page.request.get(`${origin}/api/v1/${kind}/immersive-${kind}`);
    assert.ok(publicResponse.ok(), await publicResponse.text());
    const published = await publicResponse.json();
    assert.equal('editor_note' in published, false);
    const size = kind === 'posts' ? 64 : 32;
    assert.ok(published.body_md.includes(`{width=${size} height=${size} placeholder=#206090,#102030}`), published.body_md);
    assert.ok(published.body_md.includes(external), `external image without canvas access changed during save: ${published.body_md}`);
    if (kind === 'posts') {
      assert.match(published.body_md, /width=5000 height=2813 placeholder=#206090,#206090 thumbnail=webp:[A-Za-z0-9+/]+=*}/);
      assert.match(published.body_md, /thumbnail=\/test-editor-palette\.svg}/);
      assert.doesNotMatch(published.body_md, /thumbnail=webp:…/);
      await page.goto(origin + '/posts/immersive-posts');
      await page.getByRole('button', { name: '放大图片：超大图' }).waitFor();
      assert.equal(await page.getByRole('img', { name: '超大图', exact: true }).evaluate(img => img.naturalWidth), 640);
    }
  }
  await page.unroute('**/test-editor-palette.svg');
  await page.unroute('**/test-editor-large.svg');
  console.log('PASS 320px 文章与页面沉浸弹簧、反转动量、单一图标、Esc、手机 Dock 保存发布、私有备注、图片占位渐变与超大图缩略图');
}

function sampleImmersive(surface) {
  return surface.evaluate(editor => {
    const animation = editor.getAnimations().find(animation => animation.id === 'editor-immersive');
    const [from, to] = animation.effect.getKeyframes();
    const timing = animation.effect.getTiming();
    animation.pause();
    animation.currentTime = timing.duration / 3;
    const midway = editor.getBoundingClientRect().width;
    const icons = [...editor.querySelectorAll('[data-immersive-toggle] svg use')].map(use => use.getAttribute('href'));
    animation.finish();
    return { from: parseFloat(from.width), to: parseFloat(to.width), midway, easing: timing.easing, icon: icons.join(',') };
  });
}

async function assertPaneViewport(page) {
  const geometry = await page.locator('[data-editor-columns]').evaluate(columns => {
    const pane = selector => {
      const viewport = columns.querySelector(selector);
      const bounds = viewport.getBoundingClientRect();
      const pane = viewport.closest('.editor-pane');
      const parent = pane.getBoundingClientRect(), style = getComputedStyle(pane);
      return {
        height: bounds.height, bottom: bounds.bottom, paneBottom: parent.bottom,
        left: bounds.left, right: bounds.right, scroll: viewport.scrollWidth, client: viewport.clientWidth,
        paneLeft: parent.left + parseFloat(style.borderLeftWidth), paneRight: parent.right - parseFloat(style.borderRightWidth),
      };
    };
    return { edit: pane('textarea'), preview: pane('[data-markdown-preview]'), bottom: columns.getBoundingClientRect().bottom };
  });
  for (const pane of [geometry.edit, geometry.preview]) {
    assert.ok(pane.height > 0 && Math.abs(pane.bottom - pane.paneBottom) < 1 && pane.bottom < geometry.bottom, JSON.stringify(geometry));
    assert.ok(Math.abs(pane.left - pane.paneLeft) < 1 && Math.abs(pane.right - pane.paneRight) < 1, JSON.stringify(geometry));
    assert.ok(pane.scroll <= pane.client + 1, JSON.stringify(geometry));
  }
  assert.ok(Math.abs(geometry.edit.height - geometry.preview.height) < 2, JSON.stringify(geometry));
}
