import assert from 'node:assert/strict';

export async function testEditorNavigation(page, origin, post) {
  await page.goto(origin + '/admin/posts');
  await page.locator('site-dock[data-ready=true]').waitFor();
  await page.evaluate(() => {
    window.__editorDock = document.querySelector('site-dock');
    window.__editorTabs = document.querySelector('.admin-bar');
    window.__editorMotion = [];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function(frames, options) {
      if (options?.id?.startsWith('page-')) window.__editorMotion.push({id:options.id,frames});
      return animate.call(this, frames, options);
    };
  });
  async function moved(action, path, reduced = false) {
    const count = await page.evaluate(() => { window.__editorOldContent = document.getElementById('page-content'); return window.__editorMotion.length; });
    await action();
    await page.waitForURL(origin + path);
    await page.waitForFunction(() => document.getElementById('page-content') !== window.__editorOldContent && !document.querySelector('#page-content[data-page-motion]'));
    assert.ok(await page.evaluate(() => window.__editorDock === document.querySelector('site-dock') && window.__editorTabs === document.querySelector('.admin-bar')), 'editor navigation reloaded persistent chrome');
    const samples = await page.evaluate(count => window.__editorMotion.slice(count), count);
    if (reduced) assert.equal(samples.length, 0);
    else {
      assert.equal(samples.length, 2, 'editor did not depart and arrive exactly once');
      assert.match(samples[0].id, /away$/); assert.match(samples[1].id, /arrive$/);
      assert.match(samples[0].frames.at(-1).filter, /blur\(8px\)/);
      assert.match(samples[1].frames[0].filter, /blur\(8px\)/);
    }
  }
  await moved(() => page.getByRole('link',{name:'新建文章',exact:true}).click(), '/admin/posts/new');
  await page.locator('#editor[data-bound=true]').waitFor();
  await page.locator('#body').fill('**未保存导航缓冲**');
  await page.locator('[data-markdown-preview] strong').filter({hasText:'未保存导航缓冲'}).waitFor();
  const index = await page.evaluate(() => history.state.index);
  async function retained() {
    await page.waitForFunction(index => location.pathname === '/admin/posts/new' && history.state.index === index, index);
    assert.equal(await page.locator('#body').inputValue(), '**未保存导航缓冲**');
    assert.ok(await page.locator('[data-markdown-preview] strong').isVisible());
  }
  page.once('dialog', dialog => dialog.dismiss());
  await page.getByRole('navigation', {name:'后台导航'}).getByRole('link', {name:'文章',exact:true}).click(); await retained();
  const prompt = page.waitForEvent('dialog');
  await page.evaluate(() => history.back());
  const dialog = await prompt; assert.equal(dialog.type(), 'confirm'); await dialog.dismiss(); await retained();
  const refreshPrompt = page.waitForEvent('dialog');
  const reloading = page.evaluate(() => location.reload());
  const refresh = await refreshPrompt; assert.equal(refresh.type(), 'beforeunload'); await refresh.dismiss(); await reloading; await retained();
  // Same-document search uses the same editor guard.
  await page.getByRole('link',{name:'搜索',exact:true}).click();
  await page.locator('#dock-search-q').fill('未保存');
  page.once('dialog', dialog => dialog.dismiss());
  await page.getByRole('button',{name:'执行搜索',exact:true}).click(); await retained();
  assert.ok(await page.locator('#dock-search-form').evaluate(node => node.matches(':popover-open') && node.contains(document.activeElement)), 'cancelled search navigation lost its popover or focus');
  await page.locator('#dock-search-q').press('Escape');
  await page.locator('#dock-search-form').waitFor({ state: 'hidden' });
  page.once('dialog', dialog => dialog.accept());
  await moved(() => page.getByRole('navigation', {name:'后台导航'}).getByRole('link', {name:'文章',exact:true}).click(), '/admin/posts');
  await moved(() => page.getByRole('link',{name:post.title,exact:true}).click(), `/admin/posts/${post.id}`);
  await moved(() => page.goBack(), '/admin/posts');
  await moved(() => page.goForward(), `/admin/posts/${post.id}`);
  await page.emulateMedia({reducedMotion:'reduce'});
  await moved(() => page.getByRole('navigation', {name:'后台导航'}).getByRole('link', {name:'文章',exact:true}).click(), '/admin/posts', true);
  await moved(() => page.getByRole('link',{name:post.title,exact:true}).click(), `/admin/posts/${post.id}`, true);
  await page.emulateMedia({reducedMotion:'no-preference'});
  console.log('PASS 编辑器新建/编辑入口与退出聚焦动画、持久 Dock/Tab、未保存链接/搜索/历史取消、前进后退与减少动态效果');
}
