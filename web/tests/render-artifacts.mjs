// Run against a standalone production build with pnpm run test:render.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, cp, rm, readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';

const dir = await mkdtemp(join(tmpdir(), 'sloray-render-web-'));
let child;
try {
  await cp(new URL('../dist/', import.meta.url), join(dir, 'dist'), { recursive: true });
  const bundle = join(dir, 'dist/server');
  for (const file of ['client/render-worker.mjs', 'server/entry.mjs', 'client/__sloray-native-shell/home/index.html']) {
    await assert.rejects(readFile(join(dir, 'dist', file)), { code: 'ENOENT' });
  }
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
  assert.equal(comment2.manifest.kind, 'comment');
  assert.equal((await compile('comment', comment)).manifest.kind, 'comment');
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
  child.stdin.end();
  assert.equal((await once(child, 'exit'))[0], 0);
  console.log('PASS standalone worker handshake, all three document kinds, media slots and page-block reuse');

} finally {
  child?.kill();
  await rm(dir, { force: true, recursive: true });
}
