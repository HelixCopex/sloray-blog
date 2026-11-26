import assert from 'node:assert/strict';

export async function testPostImageBackfill(page, origin) {
  const posts = origin + '/api/v1/admin/posts';
  const session = await page.request.get(origin + '/api/v1/auth/session').then(response => response.json());
  const existing = '![已有](/palette-existing.png){width=32 height=32 placeholder=#112233,#445566}';
  const largeUrl = 'https://images.example.test/palette-large.png';
  const unavailableUrl = 'https://images.example.test/palette-unavailable.png';
  const large = `![超大图](${largeUrl})`;
  const unavailable = `![不可读大图](${unavailableUrl}){width=4096 height=64 placeholder=#112233,#445566}`;
  const custom = `![手选大图](${largeUrl}){width=4096 height=64 thumbnail=/custom-preview.webp}`;
  const raster = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 4096;
    canvas.height = 64;
    const context = canvas.getContext('2d');
    context.fillStyle = '#336699';
    context.fillRect(0, 0, canvas.width, canvas.height);
    return canvas.toDataURL('image/png').split(',')[1];
  });
  const fallback = '![未知](/palette-missing.png){width=32 height=32}';
  const original = [existing, '![可读](/palette-source.svg)', fallback].join('\n\n');
  const headers = { 'x-csrf-token': session.csrf_token };
  async function create(slug, body_md) {
    const response = await page.request.post(posts, { headers, data: {
      slug, body_md, title: slug, editor_note: '私有备注', tags: ['palette'], status: 'draft',
    } });
    assert.equal(response.status(), 201, await response.text());
    return response.json();
  }
  const first = await create('palette-backfill-browser', original);
  const unchanged = await create('palette-backfill-skip', existing);
  const oversized = await create('thumbnail-backfill-browser', `${large}\n\n${unavailable}\n\n${custom}`);
  await page.route('**/palette-source.svg', route => route.fulfill({
    contentType: 'image/svg+xml',
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><path fill="#206090" d="M0 0h32v16H0z"/><path fill="#102030" d="M0 16h32v16H0z"/></svg>',
  }));
  await page.route('**/palette-missing.png', route => route.abort());
  await page.route('https://images.example.test/**', route => route.abort());
  await page.route(largeUrl, route => route.request().headers().origin ? route.abort()
    : route.fulfill({ contentType: 'image/png', body: Buffer.from(raster, 'base64') }));
  const relayed = [];
  await page.route('**/admin/image-source', route => {
    const source = route.request().headers()['x-image-url'];
    relayed.push(source);
    return source === largeUrl ? route.fulfill({ contentType: 'image/png', body: Buffer.from(raster, 'base64') }) : route.fulfill({ status: 502 });
  });
  let existingFetches = 0, writes = 0, cursors = [];
  await page.route('**/palette-existing.png', route => { existingFetches++; return route.abort(); });
  await page.route('**/api/v1/admin/posts?limit=50*', route => {
    const cursor = new URL(route.request().url()).searchParams.get('cursor');
    cursors.push(cursor);
    return route.fulfill({ json: cursor ? { items: [first, oversized] } : { items: [unchanged], next_cursor: 'test-next' } });
  });
  await page.route(`**/api/v1/admin/posts/${oversized.id}`, route => {
    if (route.request().method() === 'PUT') {
      assert.deepEqual(cursors, [null, 'test-next'], 'batch must collect the full list before updating');
      writes++;
    }
    return route.continue();
  });

  try {
    await page.goto(origin + '/admin/posts');
    const start = page.getByRole('button', { name: '批量补全缩略图' });
    const status = page.locator('post-image-backfill [role=status]');
    await start.click();
    await status.getByText('已检查 3 篇，更新 1 篇，补全 1 张缩略图。 1 张大图未能生成缩略图，可重新补全或手动指定缩略图。', { exact: true }).waitFor();
    const saved = await page.request.get(`${posts}/${first.id}`).then(response => response.json());
    const skipped = await page.request.get(`${posts}/${unchanged.id}`).then(response => response.json());
    assert.equal(saved.version, first.version);
    assert.equal(saved.status, first.status);
    assert.equal(saved.editor_note, first.editor_note);
    assert.deepEqual(saved.tags, first.tags);
    assert.equal(saved.body_md, original);
    assert.equal(skipped.version, unchanged.version);
    assert.equal(skipped.body_md, existing);
    const thumbnailed = await page.request.get(`${posts}/${oversized.id}`).then(response => response.json());
    assert.equal(thumbnailed.version, oversized.version + 1);
    assert.ok(thumbnailed.body_md.startsWith(large + '{width=4096 height=64 thumbnail=webp:'));
    assert.ok(thumbnailed.body_md.endsWith(`${unavailable}\n\n${custom}`));
    assert.deepEqual(relayed.sort(), [largeUrl, unavailableUrl]);
    await start.click();
    await status.getByText('已检查 3 篇，更新 0 篇，补全 0 张缩略图。 1 张大图未能生成缩略图，可重新补全或手动指定缩略图。', { exact: true }).waitFor();
    assert.deepEqual(relayed, [largeUrl, unavailableUrl, unavailableUrl]);
    assert.deepEqual([existingFetches, writes], [0, 1]);
    console.log('PASS 批量补全只处理缺少缩略图的大图，保留小图、已有属性和修订');
  } finally {
    await page.unroute('**/palette-source.svg');
    await page.unroute('**/palette-missing.png');
    await page.unroute('**/palette-existing.png');
    await page.unroute('https://images.example.test/**');
    await page.unroute(largeUrl);
    await page.unroute('**/admin/image-source');
    await page.unroute('**/api/v1/admin/posts?limit=50*');
    await page.unroute(`**/api/v1/admin/posts/${oversized.id}`);
  }
}
