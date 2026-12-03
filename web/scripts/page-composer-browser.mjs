import assert from 'node:assert/strict';

export async function testPageComposer(page, origin, audit) {
  await page.goto(origin + '/admin/pages/new');
  await page.locator('#editor[data-bound=true]').waitFor();
  await page.getByLabel('标题', { exact: true }).fill('我的书签');
  await page.locator('#slug').fill('composer-bookmarks');
  await page.locator('#body').fill('# 编辑中的介绍');
  await page.getByLabel('内容宽度').selectOption('wide');
  await page.getByLabel('页头样式').selectOption('tonal');
  const blocks = page.locator('[data-collection=blocks]');
  const add = kind => page.locator(`[data-add-block=${kind}]`).click();
  await add('links');
  const links = blocks.locator('[data-kind=links]');
  await links.getByLabel('分组名称').fill('设计博客');
  for (const [name, url] of [['甲站', 'https://a.example'], ['乙站', 'https://b.example']]) {
    await links.getByRole('button', { name: '添加站点' }).click();
    const item = links.locator('[data-row=friend]').last();
    await item.getByLabel('站点名称').fill(name);
    await item.getByLabel('站点网址', { exact: true }).fill(url);
  }
  await links.locator('[data-row=friend]').last().getByRole('button', { name: '上移站点' }).click();
  await links.getByRole('button', { name: '上移友链分组' }).click();
  await add('markdown');
  await blocks.getByLabel('Markdown 内容').fill('附加的 **Markdown 段落**');
  await add('action');
  await blocks.getByLabel('按钮文字').fill('关于本站');
  await blocks.getByLabel('跳转地址').fill('/about');
  await add('embed');
  await blocks.getByLabel('小组件名称').fill('时钟');
  await blocks.getByLabel('HTML', { exact: true }).fill('<output>准备中</output>');
  await blocks.getByLabel('CSS', { exact: true }).fill('output { color: teal }');
  await blocks.getByLabel('TypeScript', { exact: true }).fill("const time: string = '十点'; document.querySelector('output').textContent = time;");
  await add('applications');
  assert.equal(await page.locator('[data-add-block=applications]').isDisabled(), true);
  const [preview] = await Promise.all([
    page.context().waitForEvent('page'),
    page.getByRole('button', { name: '预览整页' }).click(),
  ]);
  await preview.getByRole('heading', { name: '我的书签' }).waitFor();
  assert.equal(await preview.locator('[data-width=wide][data-header=tonal]').count(), 1);
  assert.equal(await preview.locator('[data-editor-action]').count(), 0);
  assert.deepEqual(await preview.locator('.page-blocks a[href^="https://"]').evaluateAll(anchors =>
    anchors.map(anchor => new URL(anchor.href).hostname)), ['b.example', 'a.example']);
  await preview.getByText('Markdown 段落', { exact: true }).waitFor();
  await preview.getByRole('link', { name: '关于本站' }).waitFor();
  const frame = preview.frameLocator('iframe[title=时钟]');
  await frame.getByText('十点').waitFor();
  await preview.getByText('填写申请', { exact: true }).click();
  assert.equal(await preview.getByRole('button', { name: '提交申请' }).isDisabled(), true);
  await preview.close();
  assert.equal((await page.request.get(origin + '/composer-bookmarks')).status(), 404);
  await page.setViewportSize({ width: 360, height: 800 });
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), true);
  await audit();
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.keyboard.press('Control+s');
  await page.waitForURL(/\/admin\/pages\/[0-9a-f-]+$/);
  const editorUrl = page.url();
  await page.locator('#editor[data-bound=true]').waitFor();
  await page.locator('#title').fill('改名后的书签');
  await page.locator('#body').fill('第二版正文');
  const currentLinks = page.locator('[data-kind=links]');
  await currentLinks.getByLabel('分组名称').fill('第二版分组');
  await page.keyboard.press('Control+s');
  await page.locator('#editor[data-version="2"]:not([data-busy])').waitFor();
  await page.getByText('修订历史', { exact: true }).click();
  page.once('dialog', dialog => dialog.accept());
  await page.getByRole('button', { name: '载入版本 1' }).click();
  assert.equal(await page.locator('#title').inputValue(), '我的书签');
  assert.equal(await page.locator('#body').inputValue(), '# 编辑中的介绍');
  assert.equal(await currentLinks.getByLabel('分组名称').inputValue(), '设计博客');
  assert.equal(await currentLinks.getByLabel('站点名称').first().inputValue(), '乙站');
  assert.equal(await page.locator('#editor').getAttribute('data-version'), '2');
  await page.locator('#status').selectOption('published');
  await page.keyboard.press('Control+s');
  await page.locator('#editor[data-version="3"]:not([data-busy])').waitFor();
  await page.goto(origin + '/composer-bookmarks');
  await page.getByRole('heading', { name: '我的书签' }).waitFor();
  await page.getByRole('heading', { name: '设计博客' }).waitFor();
  await testFriendApplication(page, origin, audit);
  await page.goto(editorUrl);
  await page.locator('#editor[data-bound=true]').waitFor();
  page.once('dialog', dialog => dialog.accept());
  await page.getByRole('button', { name: '删除页面', exact: true }).click();
  await page.waitForURL('**/admin/pages');
  console.log('PASS 页面六类区块、友链及区块排序、移动布局、沙箱 TypeScript 实际执行、免保存预览、修订载入与再发布');
}

async function testFriendApplication(admin, origin, audit) {
  const siteName = '访客的设计手记';
  const siteUrl = 'https://design-journal.example/';
  const guest = await admin.context().browser().newContext({ viewport: { width: 360, height: 800 } });
  const oldViewport = admin.viewportSize();
  try {
    const visitor = await guest.newPage();
    const session = await (await guest.request.get(origin + '/api/v1/auth/session')).json();
    assert.ok(!session.user);
    await visitor.goto(origin + '/composer-bookmarks');
    const disclosure = visitor.locator('.friend-apply details');
    const summary = disclosure.locator(':scope > summary');
    await summary.evaluate(el => {
      const details = el.closest('details');
      details.addEventListener('click', () => {
        const running = details.getAnimations().find(a => a.id === 'panel-expand');
        if (running) details.__expandTiming = running.effect.getTiming();
      }, { once: true });
    });
    await summary.click();
    const timing = await disclosure.evaluate(el => el.__expandTiming);
    assert.ok(timing && timing.duration === 350 && timing.easing === 'cubic-bezier(0.05, 0.7, 0.1, 1)', `friend-apply expansion must use MD3 tokens: ${JSON.stringify(timing)}`);
    assert.equal(await summary.getAttribute('aria-expanded'), 'true');
    const application = visitor.locator('friend-application');
    await application.getByLabel('站点名称').fill(siteName);
    await application.getByLabel('站点网址').fill(siteUrl);
    await application.getByLabel('一句话介绍', {exact: false}).fill('记录字体与版式的日常观察。');
    await application.getByRole('button', { name: '提交申请' }).click();
    await application.getByRole('status').filter({ hasText: '申请已提交' }).waitFor();
    await visitor.reload();
    const directory = visitor.getByRole('region', { name: '设计博客' });
    await directory.waitFor();
    assert.equal(await directory.getByRole('link', { name: new RegExp(siteName) }).count(), 0);

    await admin.setViewportSize({ width: 360, height: 800 });
    await admin.goto(origin + '/admin/pages');
    await admin.getByRole('link', { name: '友链申请', exact: true }).click();
    const request = admin.locator('.requests > li').filter({ has: admin.getByRole('heading', { name: siteName }) });
    await request.getByLabel('收录到').selectOption({ label: '设计博客' });
    assert.equal(await admin.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), true);
    await audit();
    await request.getByRole('button', { name: '收录', exact: true }).click();
    await admin.getByRole('status').filter({ hasText: '已收录，友链已显示在所选分组' }).waitFor();
    await admin.getByRole('link', { name: '已收录', exact: true }).click();
    await admin.getByRole('heading', { name: siteName }).waitFor();

    await visitor.reload();
    const card = directory.getByRole('link', { name: new RegExp(siteName) });
    await card.waitFor();
    assert.equal(await card.getAttribute('href'), siteUrl);
    await card.getByText('记录字体与版式的日常观察。').waitFor();
    console.log('PASS 匿名访客表单申请、审核前隐藏、360px 手机审核与 axe、选组收录、访客刷新查看卡片');
  } finally {
    await guest.close();
    if (oldViewport) await admin.setViewportSize(oldViewport);
  }
}
