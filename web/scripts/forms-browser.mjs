import assert from 'node:assert/strict';

async function responsive(page, audit, name) {
  for (const colorScheme of ['light', 'dark']) {
    await page.emulateMedia({colorScheme});
    for (const width of [1280, 390, 320]) {
      await page.setViewportSize({width, height:width === 1280 ? 900 : 844});
      if (name === 'settings') {
        // Let the breakpoint listener restore the saved Dock state before keyboard input.
        await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
        await page.waitForFunction(() => !!document.querySelector('site-dock[data-ready]'));
        assert.equal(await page.locator('.settings-dock').count(), 0, 'settings retained an independent navigation');
        assert.equal(await page.locator('.admin-bar a[href="/admin/settings"]').getAttribute('aria-current'), 'page');
        if (width !== 1280) {
          const toggle = page.locator('[data-dock-toggle]');
          await toggle.focus(); await toggle.press('Enter');
          await page.waitForFunction(() => document.querySelector('site-dock').dataset.disclosure === 'open' && !document.querySelector('site-dock[data-moving]'));
          assert.ok(await page.locator('[data-appearance-toggle]').isVisible());
          await toggle.press('Enter');
          await page.waitForFunction(() => document.querySelector('site-dock').dataset.disclosure === 'closed' && !document.querySelector('site-dock[data-moving]'));
        }
      }
      await audit();
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), `${name} overflows ${width}px`);
      if (width !== 320) await page.screenshot({path:`/tmp/sloray-${name}-${colorScheme}-${width}.png`,fullPage:true});
    }
  }
  await page.setViewportSize({width:1280,height:720});
  await page.emulateMedia({colorScheme:'light'});
}

export async function testToastDesign(page, audit) {
  await page.locator('#email').focus();
  await page.evaluate(() => {
    for (const kind of ['info', 'success', 'warning', 'error']) window.dispatchEvent(new CustomEvent('sloray:toast', {
      detail:{kind,id:`design-${kind}`,message:`${({info:'信息通知',success:'已保存',warning:'请检查输入',error:'操作未完成'})[kind]}：测试 <strong>文字</strong> 按原样显示。`},
    }));
    // Pause all four existing timers while responsive audits inspect their styles.
    document.querySelectorAll('.toast').forEach(node => {
      node.dataset.testPaused = '';
      node.dispatchEvent(new PointerEvent('pointerenter'));
    });
  });
  assert.equal(await page.locator('.toast').count(), 4);
  assert.equal(await page.locator('.toast strong').count(), 0, 'toast content must remain plain text');
  assert.equal(await page.locator('.toast[data-kind=error]').getAttribute('role'), 'alert');
  assert.equal(await page.locator('.toast[data-kind=success]').getAttribute('role'), 'status');
  for (const colorScheme of ['light', 'dark']) {
    await page.emulateMedia({colorScheme});
    await page.setViewportSize({width:1280,height:844});
    await audit();
    await page.screenshot({path:`/tmp/sloray-toasts-${colorScheme}.png`});
    const colors = await page.locator('.toast').evaluateAll(nodes => nodes.map(node => getComputedStyle(node).backgroundColor));
    assert.equal(new Set(colors).size, 4, 'notification kinds must remain visually distinguishable');
    for (const width of [1280, 320]) {
      await page.setViewportSize({width,height:844});
      const bounds = await page.locator('.toast-close').evaluateAll(nodes => nodes.map(node => {
        const rect = node.getBoundingClientRect(); return {width:rect.width,height:rect.height,left:rect.left,right:rect.right};
      }));
      assert.ok(bounds.every(box => box.width >= 48 && box.height >= 48 && box.left >= 0 && box.right <= width));
      await audit();
    }
  }
  await page.locator('.toast[data-kind=error] .toast-close').focus();
  await page.keyboard.press('Enter');
  await page.locator('.toast[data-kind=error]').waitFor({state:'detached'});
  assert.ok(await page.locator('#email').evaluate(node => node === document.activeElement), 'closing a focused notification must restore focus');
  for (const close of await page.locator('.toast-close').all()) await close.click();
  await page.waitForFunction(() => !document.querySelector('.toast'));
  await page.setViewportSize({width:1280,height:720});
  await page.emulateMedia({colorScheme:'light'});
}

export async function testLoginDesign(page, origin, audit) {
  await page.goto(origin + '/login');
  await page.evaluate(() => localStorage.removeItem('sloray-appearance'));
  await page.reload();
  await responsive(page, audit, 'login');
  for (const appearance of ['dark', 'light']) {
    await page.evaluate(value => localStorage.setItem('sloray-appearance', value), appearance);
    await page.reload();
    assert.equal(await page.locator('html').getAttribute('data-appearance'), appearance, 'Rust login lost the saved appearance');
  }
  await page.evaluate(() => localStorage.removeItem('sloray-appearance'));
  await page.reload();
  await page.locator('#email').fill('admin@example.com');
  await page.locator('#password').fill('incorrect-test-password');
  await page.getByRole('button',{name:'登录',exact:true}).click();
  await page.locator('.toast[data-kind=error]').filter({hasText:'邮箱或密码不正确。'}).waitFor();
  assert.equal(await page.locator('#email').inputValue(), 'admin@example.com');
  assert.equal(await page.locator('#password').inputValue(), '');
  await testToastDesign(page, audit);
  const fallbackContext = await page.context().browser().newContext({javaScriptEnabled:false,viewport:{width:390,height:844}});
  try {
    const fallback = await fallbackContext.newPage();
    await fallback.goto(origin + '/login');
    await fallback.locator('#email').fill('admin@example.com');
    await fallback.locator('#password').fill('incorrect-test-password');
    await fallback.getByRole('button',{name:'登录',exact:true}).click();
    await fallback.locator('.notice.err').filter({hasText:'邮箱或密码不正确。'}).waitFor();
    assert.equal(await fallback.locator('#password').inputValue(), '');
  } finally { await fallbackContext.close(); }
  console.log('PASS 登录页浅深色/320/390/1280px axe、错误保留邮箱不回显密码、无 JS 反馈、Toast 四类表面/48px关闭/纯文本与键盘焦点恢复');
}

export async function testSettingsDesign(page, origin, audit) {
  await page.goto(origin + '/admin/posts');
  await page.locator('site-dock[data-ready]').waitFor();
  await page.evaluate(() => { window.__settingsProof = 'persistent'; window.__settingsDock = document.querySelector('site-dock'); window.__settingsTabs = document.querySelector('.admin-bar'); });
  await page.locator('.admin-bar a[href="/admin/settings"]').click();
  await page.waitForURL(origin + '/admin/settings');
  await page.locator('[data-settings-form=runtime][data-bound]').waitFor();
  assert.ok(await page.evaluate(() => window.__settingsProof === 'persistent' && window.__settingsDock === document.querySelector('site-dock') && window.__settingsTabs === document.querySelector('.admin-bar')), 'settings did not use the shared ClientRouter, Dock and admin chrome');
  await responsive(page, audit, 'settings');
  await page.setViewportSize({width:390,height:844});
  await page.locator('[data-dock-toggle]').click();
  await page.waitForFunction(() => document.querySelector('site-dock').dataset.disclosure === 'open' && !document.querySelector('site-dock[data-moving]'));
  await page.setViewportSize({width:320,height:844});
  assert.equal(await page.locator('[data-dock-toggle]').getAttribute('aria-expanded'), 'true');
  await page.reload();
  await page.locator('site-dock[data-ready][data-expanded=true]').waitFor();
  await page.locator('[data-dock-toggle]').click();
  await page.setViewportSize({width:1280,height:720});
  await page.evaluate(() => localStorage.setItem('sloray-appearance', 'dark'));
  await page.reload();
  assert.equal(await page.locator('html').getAttribute('data-appearance'), 'dark', 'settings lost the saved appearance');
  await page.evaluate(() => localStorage.removeItem('sloray-appearance'));
  await page.reload();
  for (const selector of ['#db_url', '#s3_secret_access_key', '#cdn_token', '#github_client_secret']) assert.equal(await page.locator(selector).inputValue(), '', 'saved credentials must never be echoed');
  await page.evaluate(() => { window.__settingsProof = 'saving'; window.__settingsDock = document.querySelector('site-dock'); window.__settingsTabs = document.querySelector('.admin-bar'); });
  const form = page.locator('[data-settings-form=runtime]');
  const previous = await form.evaluate(node => Object.fromEntries(new FormData(node)));
  await form.getByRole('button',{name:'保存',exact:true}).click();
  await page.locator('.toast[data-kind=success]').getByText('已保存。',{exact:true}).waitFor();
  assert.deepEqual(await page.locator('[data-settings-form=runtime]').evaluate(node => Object.fromEntries(new FormData(node))), previous, 'unchanged save altered displayed configuration');
  assert.ok(await page.evaluate(() => window.__settingsProof === 'saving' && window.__settingsDock === document.querySelector('site-dock') && window.__settingsTabs === document.querySelector('.admin-bar')), 'save replaced the page, persisted Dock or admin tabs');
  await audit();
  const fallbackContext = await page.context().browser().newContext({javaScriptEnabled:false,viewport:{width:390,height:844},storageState:await page.context().storageState()});
  try {
    const fallback = await fallbackContext.newPage(); await fallback.goto(origin + '/admin/settings');
    assert.ok(await fallback.locator('.admin-bar a[href="/admin/media"]').isVisible(), 'no-JavaScript navigation is unavailable');
    await fallback.locator('[data-settings-form=runtime]').getByRole('button',{name:'保存',exact:true}).click();
    await fallback.waitForURL('**/admin/settings?saved=runtime');
    assert.ok(await fallback.locator('.notice.ok').isVisible(), 'native settings submission lost its result');
  } finally { await fallbackContext.close(); }
  const callback = await form.locator('#github_callback_url').inputValue();
  assert.equal(callback, new URL('/api/v1/comment-auth/github/callback', await form.locator('#site_url').inputValue()).href);
  await form.getByRole('button', {name:'复制回调地址'}).click();
  assert.equal(await page.evaluate(() => navigator.clipboard.readText()), callback);
  await form.locator('#github_client_id').fill('browser-fixture');
  await form.locator('#github_client_secret').fill('browser-only-secret');
  const [saved] = await Promise.all([
    page.waitForResponse(response => new URL(response.url()).pathname === '/api/v1/admin/settings'
      && response.request().method() === 'PUT'),
    form.getByRole('button', {name:'保存',exact:true}).click(),
  ]);
  assert.equal(saved.status(), 200);
  await form.getByText('移除后台保存的 GitHub OAuth 凭据').waitFor();
  assert.equal(await form.locator('#github_client_secret').inputValue(), '');
  assert.equal(await form.locator('#github_client_id').inputValue(), 'browser-fixture');
  const auth = await page.context().request.get(origin + '/api/v1/comment-auth/github?return_to=/posts/browser-seed', {maxRedirects:0});
  assert.equal(auth.status(), 303);
  assert.equal(new URL(auth.headers().location).searchParams.get('redirect_uri'), callback);
  await form.locator('[name=clear_github_oauth]').check();
  await form.getByRole('button', {name:'保存',exact:true}).click();
  await form.locator('[name=clear_github_oauth]').waitFor({state:'detached'});
  console.log('PASS GitHub 回调地址复制、后台启用和移除、密钥不回显、授权跳转地址一致');
  console.log('PASS Astro 设置统一布局/Dock/Tab/切页绑定、浅深色与手机 axe、侧栏刷新记忆、运行配置 JSON/无 JS 原生保存及密钥留空');
}
