// Run against a standalone production build with pnpm run test:render.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { once } from 'node:events';
import { mkdtemp, cp, rm, readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { pathToFileURL } from 'node:url';
import { ArtifactCache } from '../src/lib/artifact-cache.ts';
import { defaultTheme } from '../src/lib/theme.mjs';

const art = { kind: 'comment', format: 1, renderer_version: 'fixture', blocks: [] };
let calls = 0;
const load = async keys => { calls++; return Object.fromEntries(keys.map(key => [key, art])); };
const cache = new ArtifactCache(8192);
await cache.read(['one'], load);
await cache.read(['one'], load);
await cache.read(['one'], load);
assert.equal(calls, 2);
await Promise.all(Array.from({ length: 12 }, () => cache.read(['two', 'three'], load)));
assert.equal(calls, 3);
await cache.read(['two', 'three'], load);
assert.equal(calls, 3);
await assert.rejects(cache.read(['four'], async () => { throw Error('offline'); }));
assert.equal((await cache.read(['four'], load)).get('four'), art);
const large = { ...art, blocks: [{ parts: ['x'.repeat(9000)] }] };
const loadLarge = async () => { calls++; return { large }; };
for (let i = 0; i < 3; i++) await cache.read(['large'], loadLarge);
assert.equal(calls, 7);
const tiny = new ArtifactCache(4096);
const medium = { ...art, blocks: [{ parts: ['a'.repeat(1300)] }] };
const accessed = [];
const loadMedium = async keys => { accessed.push(...keys); return Object.fromEntries(keys.map(key => [key, medium])); };
for (const key of ['a', 'a', 'b', 'b', 'a', 'c', 'c', 'a', 'b']) await tiny.read([key], loadMedium);
assert.deepEqual(accessed, ['a', 'a', 'b', 'b', 'c', 'c', 'b']);
console.log('PASS bounded two-hit admission, concurrent batched misses, retry and oversized bypass');

const dir = await mkdtemp(join(tmpdir(), 'sloray-render-web-'));
let child, server;
try {
  await cp(new URL('../dist/', import.meta.url), join(dir, 'dist'), { recursive: true });
  const bundle = join(dir, 'dist/server');
  await assert.rejects(readFile(join(dir, 'dist/client/render-worker.mjs')), { code: 'ENOENT' });
  const version = (await readFile(join(bundle, 'render-worker.version'), 'utf8')).trim();
  assert.equal((await readFile(join(bundle, 'render-reader.format'), 'utf8')).trim(), '1');
  child = spawn(process.execPath, [join(bundle, 'render-worker.mjs'), '--worker'], { cwd: dir, stdio: ['pipe', 'pipe', 'inherit'] });
  const frames = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  async function reply() {
    const { value, done } = await frames.next();
    assert.equal(done, false, 'renderer exited before response');
    return JSON.parse(value);
  }
  assert.deepEqual(await reply(), { ready: true, renderer_version: version });
  async function compile(kind, source, previous) {
    child.stdin.write(JSON.stringify({ kind, source, previous }) + '\n');
    const response = await reply();
    assert.ok(response.manifest, JSON.stringify(response));
    return response;
  }
  const photo = '11111111-1111-4111-8111-111111111111';
  const keys = ['10000000-0000-4000-8000-000000000001', '20000000-0000-4000-8000-000000000002',
    '30000000-0000-4000-8000-000000000003', '40000000-0000-4000-8000-000000000004'];
  const body = `![照片](media:${photo} "图注")\n\n# 题记\n\n段落一\n\n段落二\n\n段落三\n\n## 正文\n\n文内 ![插图](media:${photo}) 继续阅读。`;
  const post = { slug: 'entry', title: '测试文章', id: keys[0], body_md: body, tags: [], author_name: '测试作者',
    published_at: '2026-10-10T00:00:00Z', updated_at: '2026-10-10T00:00:00Z', summary: '摘要' };
  const page = { id: keys[1], slug: 'about', title: '独立页', body_md: '# 页面正文', summary: '说明',
    design: { width: 'reading', header: 'plain', blocks: [{ kind: 'body' }, { kind: 'markdown', text: '# 第二段' }] } };
  const comment = { id: keys[2], thread_id: keys[2], author_name: '读者', body_format: 'markdown_v1',
    body_md: '**评论一**', created_at: post.published_at, quotes: [] };
  const legacy = { ...comment, id: keys[3], body_format: 'plain', body_md: '<b>纯文本</b>' };
  const comment2 = await compile('comment', legacy);
  const article = await compile('post', post);
  assert.deepEqual(article.media_ids, [photo]);
  assert.equal(article.manifest.blocks[0].parts.filter(p => p.kind === 'media').length, 2);
  assert.ok(article.manifest.blocks[0].parts.some(p => p.kind === 'section'));
  const compiledPage = (await compile('page', page)).manifest;
  const previous = structuredClone(compiledPage);
  previous.blocks[0].parts = ['cached unchanged'];
  const changed = structuredClone(page);
  changed.design.blocks[1].text = '# 修订标题';
  const updated = (await compile('page', changed, previous)).manifest;
  assert.deepEqual(updated.blocks[0].parts, ['cached unchanged']);
  assert.ok(updated.blocks[1].parts.join('').includes('修订标题'));
  assert.notEqual(compiledPage.blocks[1].input_hash, updated.blocks[1].input_hash);
  previous.renderer_version = 'old';
  assert.notDeepEqual((await compile('page', changed, previous)).manifest.blocks[0].parts, ['cached unchanged']);
  const manifests = { [keys[0]]: article.manifest, [keys[1]]: compiledPage,
    [keys[2]]: (await compile('comment', comment)).manifest, [keys[3]]: comment2.manifest };
  child.stdin.end();
  assert.equal((await once(child, 'exit'))[0], 0);
  console.log('PASS standalone worker handshake, all three document kinds, media slots and page-block reuse');

  process.env.ASTRO_NODE_AUTOSTART = 'disabled';
  const { handler } = await import(pathToFileURL(join(bundle, 'entry.mjs')));
  const fixture = { active: false, withdrawn: false, comments: true, photo: true, theme: structuredClone(defaultTheme), mediaRequests: 0, batches: [] };
  const copy = (obj, key, opt) => fixture.active && opt ? { ...obj, body_md: '', render_key: key } : obj;
  server = createServer(async (req, res) => {
    const url = new URL(req.url, 'http://localhost');
    if (!url.pathname.startsWith('/api/v1/')) return handler(req, res);
    const json = (data, status = 200) => res.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(data));
    const opt = req.headers['x-sloray-render-manifest'] === '1';
    switch (url.pathname.slice(7)) {
      case '/site': return json({ identity: { site_name: '测试' } });
      case '/theme': return json({ package: fixture.theme, version: 1 });
      case '/pages': return json({ items: [], next_cursor: null });
      case '/posts/entry': return fixture.withdrawn ? json({}, 404) : json(copy(post, keys[0], opt));
      case '/posts/entry/comments': return json({ items: fixture.comments ? [copy(comment, keys[2], opt), copy(legacy, keys[3], opt)] : [] });
      case '/pages/about': {
        const response = copy(page, keys[1], opt);
        if (response.render_key) response.design = { ...page.design, blocks: [{ kind: 'body' }, { kind: 'markdown', text: '' }] };
        return json(response);
      }
      case '/render-artifacts/read': {
        const chunks = [];
        for await (const item of req) chunks.push(item);
        const { keys: requested } = JSON.parse(Buffer.concat(chunks).toString());
        fixture.batches.push(requested);
        return json({ items: Object.fromEntries(requested.map(k => [k, manifests[k]])) });
      }
      case '/media': {
        assert.equal(url.searchParams.get('ids'), photo);
        fixture.mediaRequests++;
        return json(fixture.photo ? [{ id: photo, width: 300, height: 200, variants: [{ url: '/current-photo.webp', width: 300 }],
          detail_variants: [] }] : []);
      }
      default: return json({}, 404);
    }
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const origin = `http://127.0.0.1:${server.address().port}`;
  process.env.SLORAY_API_INTERNAL_URLS = origin;
  async function request(path, status, etag) {
    const res = await fetch(origin + path, { headers: etag ? { 'if-none-match': etag } : {} });
    const html = await res.text();
    assert.equal(res.status, status, html.slice(-200));
    return { html, etag: res.headers.get('etag') };
  }
  const baseline = await request('/posts/entry', 200);
  assert.match(baseline.html, /current-photo\.webp/);
  assert.match(baseline.html, /<strong>评论一<\/strong>/);
  const oldPage = await request('/about', 200);
  fixture.active = true;
  const cold = await request('/posts/entry', 200);
  if (cold.html !== baseline.html) {
    const at = [...baseline.html].findIndex((char, i) => char !== cold.html[i]);
    assert.fail(`source/artifact mismatch at ${at}: ${baseline.html.slice(at - 40, at + 110)} <> ${cold.html.slice(at - 40, at + 110)}`);
  }
  assert.deepEqual(fixture.batches, [[keys[0]], [keys[2], keys[3]]]);
  await request('/posts/entry', 304, cold.etag);
  const reads = fixture.batches.length;
  const photoChecks = fixture.mediaRequests;
  await request('/posts/entry', 304, cold.etag);
  assert.equal(fixture.batches.length, reads);
  assert.equal(fixture.mediaRequests, photoChecks + 1);
  assert.equal((await request('/about', 200)).html, oldPage.html);
  assert.match(oldPage.html, /id="page:2:第二段"/);
  fixture.theme.css = 'article { color: inherit }';
  const custom = await request('/posts/entry', 200, cold.etag);
  assert.ok(!custom.html.includes('<div class="reading-section">'));
  assert.ok(cold.html.includes('<div class="reading-section">'));
  fixture.photo = false; fixture.comments = false;
  const pruned = await request('/posts/entry', 200, cold.etag);
  assert.ok(!pruned.html.includes('current-photo.webp') && !pruned.html.includes('<strong>评论一</strong>'));
  fixture.withdrawn = true;
  await request('/posts/entry', 404, cold.etag);
  console.log('PASS real SSR source and artifact HTML parity, cold/hot 200 and 304, live media, approval and withdrawal');
} finally {
  child?.kill();
  if (server) { server.close(); server.closeAllConnections(); }
  await rm(dir, { force: true, recursive: true });
}
