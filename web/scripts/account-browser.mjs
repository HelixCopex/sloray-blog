import assert from 'node:assert/strict';

export async function testAccountSettings(page, origin, audit) {
  const original = 'a-test-only-password';
  const replacement = 'new-account-test-password';
  const openAccount = async (target, password) => {
    await target.goto(origin + '/admin/users');
    await target.waitForURL('**/login');
    await target.getByLabel('邮箱', { exact: true }).fill('admin@example.com');
    await target.getByLabel('密码', { exact: true }).fill(password);
    await target.getByRole('button', { name: '登录', exact: true }).click();
    await target.waitForURL('**/admin/posts');
    await target.getByRole('link', { name: '账号', exact: true }).click();
    await target.getByRole('heading', { name: '账号设置', exact: true }).waitFor();
  };
  await openAccount(page, original);
  const avatar = page.getByRole('form', { name: '个人头像' });
  const password = page.getByRole('form', { name: '修改密码' });
  await page.locator('#account-password[data-bound=true]').waitFor();
  assert.equal(await page.getByRole('button', { name: '创建账号' }).count(), 0);
  for (const [provider, url, label] of [
    ['GitHub', 'https://github.com/settings/profile', 'GitHub 用户名'],
    ['QQ', 'https://im.qq.com/', 'QQ 号'],
    ['Cravatar', 'https://cravatar.com/', 'Cravatar 邮箱'],
  ]) {
    const link = avatar.getByRole('link', { name: `打开 ${provider} 官网（新标签页）` });
    assert.equal(await link.getAttribute('href'), url);
    assert.equal(await link.getAttribute('target'), '_blank');
    await avatar.getByRole('radio', { name: provider, exact: true }).check();
    assert.ok(await avatar.getByLabel(label, { exact: true }).isVisible());
    assert.equal(await avatar.locator('.source-fields input:enabled').count(), 1);
  }
  for (const [width, colorScheme] of [[1280, 'light'], [320, 'dark']]) {
    await page.emulateMedia({ colorScheme });
    await page.setViewportSize({ width, height: 844 });
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    await audit();
    await page.evaluate(() => window.scrollTo({ top: 0, behavior: 'instant' }));
    await page.screenshot({ path: `/tmp/sloray-account-${colorScheme}-${width}.png`, fullPage: true });
  }
  await avatar.getByRole('radio', { name: 'GitHub', exact: true }).check();
  await avatar.getByLabel('GitHub 用户名').fill('invalid name');
  await avatar.getByRole('button', { name: '保存头像' }).click();
  await page.getByRole('alert').filter({ hasText: 'GitHub 用户名' }).waitFor();
  const saved = await page.request.get(origin + '/api/v1/admin/account/avatar');
  assert.equal((await saved.json()).source, 'auto');
  await password.getByLabel('新密码', { exact: true }).fill(replacement);
  await avatar.getByRole('radio', { name: '昵称首字' }).check();
  await avatar.getByRole('button', { name: '保存头像' }).click();
  await page.getByRole('status').filter({ hasText: '头像已保存' }).waitFor();
  assert.equal(await password.getByLabel('新密码', { exact: true }).inputValue(), replacement);
  await page.reload();
  assert.ok(await avatar.getByRole('radio', { name: '昵称首字' }).isChecked());

  await password.getByLabel('当前密码').fill(original);
  await password.getByLabel('新密码', { exact: true }).fill(replacement);
  const confirm = password.getByLabel('确认新密码');
  await confirm.fill('does-not-match');
  await password.getByRole('button', { name: '更新密码' }).click();
  assert.ok(await confirm.evaluate(input => input.validity.customError));
  await confirm.fill(replacement);
  await password.getByLabel('显示密码').check();
  assert.equal(await confirm.getAttribute('type'), 'text');
  await password.getByLabel('显示密码').uncheck();
  await password.getByRole('button', { name: '更新密码' }).click();
  await page.waitForURL('**/login?password=updated');
  await page.getByRole('status').filter({ hasText: '密码已更新' }).waitFor();

  const native = await page.context().browser().newContext({ javaScriptEnabled: false });
  try {
    const fallback = await native.newPage();
    await openAccount(fallback, replacement);
    await fallback.getByRole('radio', { name: /自动匹配/ }).check();
    await fallback.getByRole('button', { name: '保存头像' }).click();
    await fallback.waitForURL('**/admin/users?saved=avatar');
    assert.ok(await fallback.getByRole('radio', { name: /自动匹配/ }).isChecked());
    await fallback.getByLabel('当前密码').fill(replacement);
    await fallback.getByLabel('新密码', { exact: true }).fill(original);
    await fallback.getByLabel('确认新密码').fill(original);
    await fallback.getByRole('button', { name: '更新密码' }).click();
    await fallback.waitForURL('**/login?password=updated');
    assert.ok(await fallback.getByText('密码已更新，请使用新密码登录。').isVisible());
    assert.ok(!(await native.cookies()).some(cookie => cookie.name === 'sloray_session'));
  } finally { await native.close(); }
  console.log('PASS 账号头像选源、官网入口、独立保存、密码确认与重新登录、原生表单、桌面和手机 axe 检查');
}
