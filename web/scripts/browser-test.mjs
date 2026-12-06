import { chromium } from 'playwright';
import fs from 'node:fs';
import { testThemes } from './theme-browser.mjs';
import { testPageComposer } from './page-composer-browser.mjs';
import { testExperience, testIdentity } from './experience-browser.mjs';
import { testMotion } from './motion-browser.mjs';
import { testDock } from './dock-browser.mjs';
import { testNavigationMotion } from './navigation-motion.mjs';
import { testPageLoader } from './page-loader-browser.mjs';
import { testSurface } from './surface-browser.mjs';
import { testAdminChrome } from './admin-experience.mjs';
import { testAccountSettings } from './account-browser.mjs';
import { testRichMarkdown } from './markdown-browser.mjs';
import { testChapterMotion } from './chapter-motion-browser.mjs';
import { testEditorPreview } from './editor-preview-browser.mjs';
import { testScrollAndDockRules } from './scroll-and-dock-browser.mjs';
import { testRevisions } from './revisions-browser.mjs';
import { testMediaBatch } from './media-browser.mjs';
import { testImageMotion } from './image-motion-browser.mjs';
import { testLoginDesign, testSettingsDesign } from './forms-browser.mjs';
import { testWidgetReservations } from './widget-reservation-browser.mjs';
import { testDockSearch } from './dock-search-browser.mjs';
import { testSearchScopes } from './search-scopes-browser.mjs';
import { testDialogMotion } from './dialog-motion-browser.mjs';
import { testMermaidPreload } from './mermaid-preload-browser.mjs';
import { testPostImageBackfill } from './post-image-backfill-browser.mjs';
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const axeSource = fs.readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8');
const origin = process.env.SLORAY_BROWSER_URL;
const browser = await chromium.launch({ headless: true });
const context = await browser.newContext();
await context.grantPermissions(['clipboard-read', 'clipboard-write']);
const page = await context.newPage();
const errors = [];
const mediaDiagnostics = [];
page.on('pageerror', e => errors.push(e.message));
page.on('console', message => {
  if (message.text().startsWith('[media-upload]')) mediaDiagnostics.push(message.text());
});
function check(value, message) { if (!value) throw new Error(message); }
async function audit() {
  // Measure the settled editor rather than its intentional focus fade during a view change.
  await page.waitForFunction(() => !document.querySelector('[data-page-motion], [data-view-moving], [data-chapter-motion], reading-toc .disclosure-moving, site-dock[data-moving]'));
  await page.evaluate(() => Promise.all([...document.querySelectorAll('.toast')].flatMap(node => node.getAnimations().map(animation => animation.finished.catch(() => {})))));
  // Keep a toast from starting its fade-out while axe samples colors. Fully
  // visible toasts are still audited; closing ones have already lost contrast
  // by design and are removed by the runtime on the next animation frame.
  await page.evaluate(() => {
    for (const node of document.querySelectorAll('.toast[data-closing]')) node.remove();
    for (const node of document.querySelectorAll('.toast:not([data-test-paused])')) {
      node.dataset.auditPaused = '';
      node.dispatchEvent(new PointerEvent('pointerenter'));
    }
  });
  // The TOC counter's outgoing label is a transient, aria-hidden clone that fades
  // out over ~200ms. Sample the settled counter instead of that mid-fade frame.
  await page.evaluate(() => Promise.all([...document.querySelectorAll('.toc-current-ghost')].flatMap(node => node.getAnimations().map(animation => animation.finished.catch(() => {})))));
  await page.evaluate(() => document.querySelectorAll('.toc-current-ghost').forEach(node => node.remove()));
  await page.evaluate(axeSource);
  const result = await page.evaluate(async () => window.axe.run(document, { runOnly: { type: 'tag', values: ['wcag2a','wcag2aa','wcag21aa'] } }));
  await page.evaluate(() => {
    for (const node of document.querySelectorAll('.toast[data-audit-paused]')) {
      delete node.dataset.auditPaused;
      node.dispatchEvent(new PointerEvent('pointerleave'));
    }
  });
  check(result.violations.length === 0, JSON.stringify(result.violations.map(v => ({ id:v.id, targets:v.nodes.map(n => ({target:n.target,summary:n.failureSummary})) }))));
  check(await page.locator('h1').count() === 1, 'single h1 required');
}
try {
  if (process.env.SLORAY_TEST_ACCOUNT === 'only') {
    await testAccountSettings(page, origin, audit);
  } else if (process.env.SLORAY_TEST_MEDIA === 'only') {
    await page.goto(origin + '/login');
    await page.locator('input[name=email]').fill('admin@example.com');
    await page.locator('input[name=password]').fill('a-test-only-password');
    await page.getByRole('button',{name:'登录',exact:true}).click();
    await page.waitForURL('**/admin/posts');
    await testMediaBatch(page, origin, audit);
    await testImageMotion(page, origin, audit);
    check(mediaDiagnostics.every(text => !/X-Amz-Signature=|X-Amz-Credential=|test-secret|sensitive-message/.test(text)), 'signed URL or raw error body leaked');
  } else if (process.env.SLORAY_TEST_SEARCH === 'only') {
    await testDockSearch(browser, origin, axeSource);
    await testSearchScopes(browser, origin, axeSource);
    await testChapterMotion(browser, origin);
  } else if (process.env.SLORAY_TEST_DIALOGS === 'only') {
    await testDockSearch(browser, origin, axeSource);
    await testDialogMotion(browser, origin, axeSource);
  } else if (process.env.SLORAY_TEST_PERFORMANCE === 'only') {
    await testWidgetReservations(browser, origin);
    await testMermaidPreload(browser, origin);
  } else if (process.env.SLORAY_TEST_MARKDOWN === 'only') {
    await page.goto(origin + '/login');
    await page.locator('input[name=email]').fill('admin@example.com');
    await page.locator('input[name=password]').fill('a-test-only-password');
    await page.getByRole('button',{name:'登录',exact:true}).click();
    await page.waitForURL('**/admin/posts');
    await testRichMarkdown(page, origin, audit);
    await testChapterMotion(browser, origin);
    await testEditorPreview(page, origin);
    await testScrollAndDockRules(page, origin);
    await testPostImageBackfill(page, origin);
  } else if (process.env.SLORAY_TEST_MOTION === 'only') {
    await testPageLoader(browser, origin);
    await testMotion(page, origin, audit);
    await testNavigationMotion(page, origin);
    await testSurface(browser, origin);
  } else if (process.env.SLORAY_TEST_DOCK === 'only') {
    await testDock(browser, origin);
  } else if (process.env.SLORAY_TEST_SETTINGS === 'only') {
    await page.goto(origin + '/login');
    await page.locator('input[name=email]').fill('admin@example.com');
    await page.locator('input[name=password]').fill('a-test-only-password');
    await page.getByRole('button',{name:'登录',exact:true}).click();
    await page.waitForURL('**/admin/posts');
    await testSettingsDesign(page, origin, audit);
    await testIdentity(page, context, origin, audit);
  } else if (process.env.SLORAY_TEST_THEMES === 'only') {
    await page.goto(origin + '/login');
    await page.locator('input[name=email]').fill('admin@example.com');
    await page.locator('input[name=password]').fill('a-test-only-password');
    await page.getByRole('button',{name:'登录',exact:true}).click();
    await page.waitForURL('**/admin/posts');
    await testThemes(page, context, origin, audit);
  } else if (process.env.SLORAY_TEST_REVISIONS === 'only') {
    await page.goto(origin + '/login');
    await page.locator('input[name=email]').fill('admin@example.com');
    await page.locator('input[name=password]').fill('a-test-only-password');
    await page.getByRole('button',{name:'登录',exact:true}).click();
    await page.waitForURL('**/admin/posts');
    await testRevisions(page,context,origin,audit);
  } else {
  await testWidgetReservations(browser, origin);
  await testMermaidPreload(browser, origin);
  await page.goto(origin);
  await page.getByRole('link', { name: '浏览器测试文章', exact: true }).waitFor();
  check(await page.getByRole('link', { name: '写作', exact: true }).count() === 0, 'guest sees writing entry');
  check(await page.getByRole('link', { name: '管理后台', exact: true }).count() === 0, 'guest sees admin entry');
  await audit();
  await page.emulateMedia({colorScheme:'dark'}); await audit();
  await page.emulateMedia({colorScheme:'light'});
  await testDockSearch(browser, origin, axeSource);
  await testSearchScopes(browser, origin, axeSource);
  await testDialogMotion(browser, origin, axeSource);
  await testExperience(page, origin, audit);
  await testDock(browser, origin);
  await testPageLoader(browser, origin);
  await testMotion(page, origin, audit);
  await testNavigationMotion(page, origin);
  await testSurface(browser, origin);
  await page.evaluate(() => { window.__navigationProof = 'persistent'; });
  await page.getByRole('link', { name:'浏览器测试文章', exact:true }).click();
  await page.locator('.discussion[data-bound=true]').waitFor();
  check(await page.evaluate(() => window.__navigationProof) === 'persistent', 'article navigation reloaded page');
  await audit();
  check(await page.locator('link[rel=canonical]').getAttribute('href') === 'http://localhost:4321/posts/browser-seed', 'runtime canonical');
  check(await page.locator('script[type="application/ld+json"]').count() === 1, 'JSON-LD missing');
  // Set the reader session before the dialog starts fetching its identity.
  await context.addCookies([{name:'sloray_reader',value:process.env.SLORAY_TEST_COMMENT_READER,url:origin,httpOnly:true,sameSite:'Lax'}]);
  await page.getByRole('button', {name:'评论',exact:true}).click();
  await page.locator('#verified-email').selectOption('reader@example.com');
  await page.locator('#comment-body').fill('浏览器提交的评论');
  await page.getByRole('button', {name:'提交审核',exact:true}).click();
  await page.getByText('评论已提交，审核通过后显示。', {exact:true}).waitFor();
  await page.locator('[data-comment-dialog]').waitFor({state:'hidden'});
  await page.goBack();
  await page.getByRole('link', { name:'浏览器测试文章', exact:true }).waitFor();
  await page.goForward();
  await page.locator('.discussion[data-bound=true]').waitFor();
  check(await page.evaluate(() => window.__navigationProof) === 'persistent', 'history navigation reloaded page');
  await page.getByRole('link', { name:'搜索',exact:true }).click();
  await page.locator('#dock-search-q').fill('浏览器');
  await page.locator('#dock-search-q').press('Enter');
  await page.getByRole('link', {name:'浏览器测试文章',exact:true}).waitFor();
  await audit();
  console.log('PASS 浏览器局部导航、前进后退、评论提交、中文搜索、SEO 与公开页 axe 检查');

  await testLoginDesign(page, origin, audit);
  await page.locator('input[name=email]').fill('admin@example.com');
  await page.locator('input[name=password]').fill('a-test-only-password');
  await page.getByRole('button', {name:'登录',exact:true}).click();
  await page.waitForURL('**/admin/posts');
  await testAdminChrome(page, origin, audit);
  await testRichMarkdown(page, origin, audit);
  const previewPage = await context.newPage();
  try {
    await testEditorPreview(previewPage, origin);
    await testScrollAndDockRules(previewPage, origin);
  } finally { await previewPage.close(); }
  await testRevisions(page, context, origin, audit);
  check(await page.getByRole('link', {name:'管理后台',exact:true}).count() === 1, 'logged-in admin entry missing');
  await testSettingsDesign(page, origin, audit);
  await testIdentity(page, context, origin, audit);
  await page.goto(origin + '/admin/posts');
  await page.getByRole('link', {name:'新建文章',exact:true}).click();
  await page.locator('#editor[data-bound=true]').waitFor();
  await page.locator('#title').fill('浏览器编辑文章');
  await page.locator('#slug').fill('browser-created');
  await page.locator('#body').fill('# 正文\n\n**浏览器端保存**\n\n| 列一 | 列二 |\n| --- | --- |\n| 内容 | 内容 |\n\n<script>alert(1)</script>\n\n[危险](javascript:alert(1))');
  await page.locator('[data-markdown-preview] strong').filter({hasText:'浏览器端保存'}).waitFor();
  check(await page.locator('[data-markdown-preview] h2').count() === 1, 'preview heading not normalized');
  check(await page.locator('[data-markdown-preview] table').count() === 1, 'Markdown table missing');
  check(await page.locator('[data-markdown-preview] script, [data-markdown-preview] a[href^="javascript:"]').count() === 0, 'unsafe preview markup');
  await page.getByRole('button', {name:'只预览',exact:true}).click();
  await page.locator('#body').waitFor({state:'hidden'});
  await page.getByRole('button', {name:'分栏',exact:true}).click();
  page.once('dialog', dialog => dialog.dismiss());
  await page.getByRole('navigation', {name:'后台导航'}).getByRole('link', {name:'文章',exact:true}).click();
  check(page.url().endsWith('/admin/posts/new'), 'unsaved navigation was not cancelled');
  const backPrompt = page.waitForEvent('dialog');
  await page.evaluate(() => history.back());
  const backDialog = await backPrompt;
  check(backDialog.type() === 'confirm', 'browser back bypassed unsaved check');
  await backDialog.dismiss();
  await page.waitForURL('**/admin/posts/new');
  await page.locator('#status').selectOption('scheduled');
  check(await page.locator('#published').evaluate(input => input.required), 'scheduled date is not required');
  await page.locator('#published').fill('2099-01-01T10:00');
  await page.locator('#status').selectOption('published');
  check(await page.locator('#published').inputValue() === '', 'immediate publication kept future schedule');
  await audit();
  await page.screenshot({path:'/tmp/sloray-admin-editor.png',fullPage:true});
  await page.setViewportSize({width:390,height:844}); await audit();
  check(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), 'editor overflows mobile width');
  await page.setViewportSize({width:1280,height:720});
  await page.getByRole('button', {name:'打开媒体选择器',exact:true}).click();
  await page.locator('[data-media-list][aria-busy]').waitFor({state:'detached'});
  await page.locator('#image-file:enabled').setInputFiles({name:'cover.png', mimeType:'image/png', buffer:fs.readFileSync(process.env.SLORAY_BROWSER_IMAGE)});
  const diagnosticStart = mediaDiagnostics.length;
  const uploadPattern = '**/test-public/media/**';
  await page.route(uploadPattern, route => route.fulfill({status:403, contentType:'application/xml',
    headers:{'Access-Control-Allow-Origin':'*'},
    body:'<Error><Code>AccessDenied</Code><RequestId>test-storage-request</RequestId><Message>sensitive-message X-Amz-Signature=test-secret</Message></Error>'}));
  await page.locator('[data-upload]').click();
  await page.locator('[data-upload-status]').filter({hasText:'1 张上传失败'}).waitFor();
  check(await page.locator('[data-media-error]').isVisible(), 'HTTP failure details are hidden');
  let details = await page.locator('[data-media-error-details]').textContent();
  check(details.includes('失败阶段：上传 正文') && details.includes('存储请求编号：test-storage-request'), 'HTTP diagnostic fields missing');
  await page.unroute(uploadPattern);
  await page.route(uploadPattern, route => route.abort('failed'));
  await page.locator('[data-retry-uploads]').click();
  await page.locator('[data-media-error-details]').filter({hasText:'成品上传连接失败'}).waitFor({state:'attached'});
  details = await page.locator('[data-media-error-details]').textContent();
  check(details.includes('HTTP 状态：0') && details.includes('本站 Origin：' + origin) && details.includes('CORS') && details.includes('if-none-match'), 'network/CORS diagnostic fields missing');
  await page.unroute(uploadPattern);
  await page.route('**/api/v1/admin/media/uploads', route => route.fulfill({status:403, contentType:'application/json',
    body:JSON.stringify({error:{code:'forbidden',message:'无权申请上传许可'}})}));
  await page.locator('[data-retry-uploads]').click();
  await page.locator('[data-media-error-details]').filter({hasText:'申请上传许可：无权申请上传许可'}).waitFor({state:'attached'});
  details = await page.locator('[data-media-error-details]').textContent();
  check(details.includes('HTTP 状态：403') && details.includes('API 错误代码：forbidden'), 'API failure stage/status missing');
  await page.unroute('**/api/v1/admin/media/uploads');
  check(mediaDiagnostics.length - diagnosticStart === 3, 'failure diagnostics were not logged');
  check(mediaDiagnostics.every(text => !/X-Amz-Signature=|X-Amz-Credential=|test-secret|sensitive-message/.test(text)), 'signed URL or raw error body leaked');
  console.log('PASS 上传 HTTP/S3 错误与请求编号、网络/CORS 失败、API 失败阶段及诊断脱敏');
  await page.locator('[data-retry-uploads]').click();
  await page.getByRole('button', {name:'设为封面',exact:true}).waitFor({state:'visible',timeout:70000});
  check(!await page.locator('[data-media-error]').isVisible(), 'retry retained stale failure details');
  const originalBody = await page.locator('#body').inputValue();
  await page.locator('button.media-image').first().click();
  await page.locator('[data-photo-alt]').fill('封面 [示例]');
  await page.getByRole('button', {name:'复制 Markdown',exact:true}).click();
  await page.getByText('已复制图片 Markdown。', {exact:true}).waitFor();
  const markdown = await page.evaluate(() => navigator.clipboard.readText());
  check(markdown.startsWith('![封面 \\[示例\\]](<') && markdown.endsWith('.webp>){width=400 height=200}'), 'clipboard is not escaped image Markdown with dimensions');
  check(await page.locator('#body').inputValue() === originalBody, 'copy action changed body');
  await audit();
  await page.getByRole('button', {name:'设为封面',exact:true}).click();
  await page.getByRole('dialog', {name:'媒体选择器'}).waitFor({state:'hidden'});
  check(await page.locator('#cover-media').inputValue(), 'cover was not selected');
  await page.locator('#body').fill(originalBody + '\n\n' + markdown);
  await page.locator('[data-markdown-preview] img').waitFor();
  await page.getByRole('button', {name:'发布文章',exact:true}).click();
  await page.waitForURL(/\/admin\/posts\/[0-9a-f-]+$/);
  // Start with unavailable storage and an empty document image cache so the save uses library metadata.
  const publicImagePattern = '**/test-public/**';
  await page.route(publicImagePattern, route => route.abort('failed'));
  await page.reload();
  await page.locator('#editor[data-bound=true]').waitFor();
  await page.locator('#summary').fill('再次保存');
  const externalDimensions = '{width=400 height=200}';
  const unsized = markdown.replace(/\{width=400 height=200\}$/, '');
  await page.locator('#body').fill(originalBody + '\n\n' + markdown + '\n\n' + unsized);
  await page.getByRole('button', {name:'发布文章',exact:true}).click();
  await page.getByText('已保存（版本 2）。', {exact:true}).waitFor();
  check((await page.locator('#body').inputValue()).endsWith(externalDimensions), 'save did not capture external image dimensions');
  const saved = await (await context.request.get(origin + '/api/v1/admin/posts/' + page.url().split('/').at(-1))).json();
  check(saved.body_md.endsWith(externalDimensions), 'image dimensions were not persisted with the article');
  const revisions = await (await context.request.get(origin + '/api/v1/admin/posts/' + saved.id + '/revisions')).json();
  check(revisions.items.some(revision => revision.body_md.endsWith(externalDimensions)), 'revision history lost image dimensions');
  await page.unroute(publicImagePattern);
  await page.getByRole('button', {name:'打开媒体选择器',exact:true}).click();
  const copyImage = page.getByRole('button', {name:'复制 Markdown',exact:true});
  await copyImage.waitFor();
  await page.evaluate(() => { Object.defineProperty(navigator, 'clipboard', {configurable:true, value:{writeText:async () => {throw new Error('denied');}}}); });
  await copyImage.click();
  await page.getByText('请复制下方选中的 Markdown。', {exact:true}).waitFor();
  check((await page.locator('[data-markdown-copy]').inputValue()).startsWith('![图片]('), 'manual-copy fallback missing');
  await page.getByRole('button', {name:'关闭',exact:true}).click();
  console.log('PASS Markdown 预览/分栏/清洗、未保存离开提示、移动布局、媒体复用与 Markdown 剪贴板及拒绝权限退路');
  await page.goto(origin + '/posts/browser-created');
  await page.locator('img.cover').waitFor();
  check(await page.locator('img.cover').evaluate(e => e.complete && e.naturalWidth>0), 'cover did not load');
  await page.locator('img.cover').click();
  check(await page.locator('.reading-cover button, .article-lightbox-dialog:modal').count() === 0, 'cover offered a lightbox');
  await page.locator('.discussion[data-bound=true]').waitFor();
  await page.getByRole('button', {name:'点赞',exact:true}).click();
  await page.getByRole('button', {name:'取消点赞',exact:true}).waitFor();
  await audit();
  await page.goto(origin + '/admin/comments');
  await page.getByRole('button', {name:'通过',exact:true}).click();
  await page.getByText('浏览器提交的评论', {exact:true}).waitFor({state:'hidden'});
  await page.goto(origin + '/posts/browser-seed');
  await page.getByRole('region', {name:'读者讨论'}).getByText('浏览器提交的评论', {exact:true}).waitFor();
  await page.goto(origin + '/admin/media');
  await audit();
  page.once('dialog', dialog => dialog.accept());
  await page.getByRole('button', {name:'删除图片',exact:true}).click();
  await page.locator('[data-media-list] li[data-id]').waitFor({state:'hidden'});
  await page.goto(origin + '/posts/browser-created');
  check(await page.locator('img.cover').count() === 0, 'deleted cover remains');
  await page.goto(origin + '/admin/pages');
  await page.getByRole('link', {name:'新建页面',exact:true}).click();
  await page.locator('#editor[data-bound=true]').waitFor();
  await page.locator('#title').fill('浏览器自定义页面');
  await page.locator('#slug').fill('browser-page');
  await page.locator('#body').fill('## 页面内容\n\n**通过后台创建**');
  await page.locator('[data-markdown-preview] strong').filter({hasText:'通过后台创建'}).waitFor();
  await page.locator('#nav-order').fill('-10');
  await page.getByRole('radio', {name:'创作',exact:true}).check();
  await audit();
  await page.getByRole('button', {name:'保存草稿',exact:true}).click();
  await page.waitForURL(/\/admin\/pages\/[0-9a-f-]+$/);
  await page.locator('#editor[data-bound=true]').waitFor();
  check((await context.request.get(origin + '/browser-page')).status() === 404, 'draft page is public');
  await page.locator('#status').selectOption('published');
  await page.getByRole('button', {name:'发布页面',exact:true}).click();
  await page.getByText('已保存（版本 2）。', {exact:true}).waitFor();
  const editorUrl = page.url();
  await page.goto(origin + '/browser-page');
  await page.getByText('通过后台创建', {exact:true}).waitFor();
  await audit();
  check(await page.locator('site-dock nav a').nth(2).getAttribute('href') === '/browser-page', 'page nav order ignored');
  check(await page.getByRole('link',{name:'浏览器自定义页面',exact:true}).locator('svg').getAttribute('data-icon') === 'palette', 'custom page Dock icon lost');
  check((await context.request.get(origin + '/sitemap.xml')).ok(), 'page sitemap failed');
  await page.goto(editorUrl);
  await page.locator('#editor[data-bound=true]').waitFor();
  await page.locator('#slug').fill('browser-page-renamed');
  await page.locator('#show-in-nav').uncheck();
  await page.getByRole('button', {name:'发布页面',exact:true}).click();
  await page.getByText('已保存（版本 3）。', {exact:true}).waitFor();
  check((await context.request.get(origin + '/browser-page')).status() === 404, 'old page slug remains public');
  check((await context.request.get(origin + '/browser-page-renamed')).status() === 200, 'new slug unavailable');
  await page.locator('#status').selectOption('draft');
  await page.getByRole('button', {name:'保存草稿',exact:true}).click();
  await page.getByText('已保存（版本 4）。', {exact:true}).waitFor();
  check((await context.request.get(origin + '/browser-page-renamed')).status() === 404, 'withdrawn page remains public');
  page.once('dialog', dialog => dialog.accept());
  await page.getByRole('button', {name:'删除页面',exact:true}).click();
  await page.waitForURL('**/admin/pages');
  check(await page.locator('.content-list').getByRole('link', {name:'浏览器自定义页面',exact:true}).count() === 0, 'deleted page remains in admin list');
  await testPageComposer(page, origin, audit);
  await testThemes(page, context, origin, audit);
  await testMediaBatch(page, origin, audit);
  await testPostImageBackfill(page, origin);
  await page.getByRole('button', {name:'退出登录',exact:true}).click();
  await page.waitForURL('**/login');
  await page.goto(origin);
  check(await page.getByRole('link', {name:'管理后台',exact:true}).count() === 0, 'admin entry remains after logout');
  console.log('PASS 后台创建页面、草稿/发布/改址/导航排序/撤回/删除、页面 axe 与退出后隐藏管理入口');
  console.log('PASS HTML 登录、后台连续保存、跨域直传与封面展示、点赞、审核、删除媒体及管理页 axe 检查');
  await testAccountSettings(page, origin, audit);
  }
  check(errors.length === 0, 'browser errors: ' + errors.join('; '));
} finally {
  await browser.close();
}
