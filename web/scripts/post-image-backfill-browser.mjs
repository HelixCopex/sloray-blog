import assert from 'node:assert/strict';

export async function testPostImageBackfill(page, origin) {
  const posts = origin + '/api/v1/admin/posts';
  const session = await page.request.get(origin + '/api/v1/auth/session').then(response => response.json());
  const existing = '![已有](/palette-existing.png){width=32 height=32 placeholder=#112233,#445566}';
  const large = '![超大图](/palette-large.svg){width=5000 height=2813 placeholder=#112233,#445566}';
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
  const oversized = await create('thumbnail-backfill-browser', large);
  await page.route('**/palette-source.svg', route => route.fulfill({
    contentType: 'image/svg+xml',
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><path fill="#206090" d="M0 0h32v16H0z"/><path fill="#102030" d="M0 16h32v16H0z"/></svg>',
  }));
  await page.route('**/palette-missing.png', route => route.abort());
  await page.route('**/palette-large.svg', route => route.fulfill({
    contentType: 'image/svg+xml',
    body: '<svg xmlns="http://www.w3.org/2000/svg" width="5000" height="2813"><rect width="100%" height="100%" fill="royalblue"/></svg>',
  }));
  let existingFetches = 0, writes = 0, cursors = [];
  await page.route('**/palette-existing.png', route => { existingFetches++; return route.abort(); });
  await page.route('**/api/v1/admin/posts?limit=50*', route => {
    const cursor = new URL(route.request().url()).searchParams.get('cursor');
    cursors.push(cursor);
    return route.fulfill({ json: cursor ? { items: [first, oversized] } : { items: [unchanged], next_cursor: 'test-next' } });
  });
  await page.route(`**/api/v1/admin/posts/${first.id}`, route => {
    if (route.request().method() === 'PUT') {
      assert.deepEqual(cursors, [null, 'test-next'], 'batch must collect the full list before updating');
      writes++;
    }
    return route.continue();
  });

  try {
    await page.goto(origin + '/admin/posts');
    const start = page.getByRole('button', { name: '批量补全渐变和缩略图' });
    const status = page.locator('post-image-backfill [role=status]');
    await start.click();
    await status.getByText('已检查 3 篇，更新 2 篇，补全 1 张渐变和 1 张缩略图。另有 1 张继续使用主题渐变。', { exact: true }).waitFor();
    const saved = await page.request.get(`${posts}/${first.id}`).then(response => response.json());
    const skipped = await page.request.get(`${posts}/${unchanged.id}`).then(response => response.json());
    assert.equal(saved.version, first.version + 1);
    assert.equal(saved.status, first.status);
    assert.equal(saved.editor_note, first.editor_note);
    assert.deepEqual(saved.tags, first.tags);
    assert.equal(saved.body_md, original.replace('/palette-source.svg)', '/palette-source.svg){width=32 height=32 placeholder=#206090,#102030}'));
    assert.equal(skipped.version, unchanged.version);
    assert.equal(skipped.body_md, existing);
    const thumbnailed = await page.request.get(`${posts}/${oversized.id}`).then(response => response.json());
    assert.equal(thumbnailed.version, oversized.version + 1);
    assert.ok(thumbnailed.body_md.startsWith(large.slice(0, -1) + ' thumbnail=webp:'));
    await start.click();
    await status.getByText('已检查 3 篇，更新 0 篇，补全 0 张渐变和 0 张缩略图。另有 1 张继续使用主题渐变。', { exact: true }).waitFor();
    assert.deepEqual([existingFetches, writes], [0, 1]);
    console.log('PASS 文章图片渐变和缩略图批量补全跨页、保留版本字段与已有占位色、失败回退及重复运行');
  } finally {
    await page.unroute('**/palette-source.svg');
    await page.unroute('**/palette-missing.png');
    await page.unroute('**/palette-existing.png');
    await page.unroute('**/palette-large.svg');
    await page.unroute('**/api/v1/admin/posts?limit=50*');
    await page.unroute(`**/api/v1/admin/posts/${first.id}`);
  }
}
