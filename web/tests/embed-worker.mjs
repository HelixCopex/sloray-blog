// Focused protocol test for the standalone Node worker that serves PageBlock::Embed
// (transpile-only), comment preview (closed commentMarkdown), editor preview and
// standalone page preview (trusted markdown renderer). Run against a production
// build: `node tests/embed-worker.mjs`. These checks assert the wire contract
// using benign inputs (no exploit payloads).
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const bundle = fileURLToPath(new URL('../dist/server/embed-worker.mjs', import.meta.url));
const child = spawn(process.execPath, [bundle, '--worker'], { stdio: ['pipe', 'pipe', 'inherit'] });
const frames = createInterface({ input: child.stdout })[Symbol.asyncIterator]();

async function reply() {
  const { value, done } = await frames.next();
  assert.equal(done, false, 'embed worker exited before responding');
  return JSON.parse(value);
}
async function ask(payload) {
  child.stdin.write((typeof payload === 'string' ? payload : JSON.stringify(payload)) + '\n');
  return reply();
}
function decodeDataUrl(url) {
  return Buffer.from(url.slice(url.indexOf(',') + 1), 'base64').toString('utf8');
}

assert.deepEqual(await reply(), { ready: true, protocol: 1 });
console.log('PASS handshake {ready:true,protocol:1}');

const ts = 'const value: number = 1;\nconsole.log(value);';
const ok = await ask({ html: '<output></output>', css: 'output{color:teal}', ts });
assert.ok(typeof ok.srcdoc === 'string', JSON.stringify(ok));
const doc = ok.srcdoc;
assert.match(doc, /^<!doctype html>/i);
assert.match(doc, /default-src 'none'/);
const csp = doc.match(/script-src 'nonce-([^']+)'/);
assert.ok(csp, 'CSP carries a script nonce');
const script = doc.match(/<script type="module" nonce="([^"]+)" src="data:text\/javascript;base64,([^"]+)"><\/script>/);
assert.ok(script, 'module script is an inlined base64 data URL');
assert.equal(script[1], csp[1], 'CSP nonce matches the script nonce');
const compiled = decodeDataUrl(script[2]);
assert.match(compiled, /const value = 1/);
assert.doesNotMatch(compiled, /: number/, 'TypeScript annotation was stripped');
assert.match(doc, /<output><\/output>/);
const cssUrl = doc.match(/href="(data:text\/css;base64,[^"]+)"/);
assert.ok(cssUrl, 'stylesheet is an inlined base64 data URL');
assert.match(decodeDataUrl(cssUrl[1]), /output\{color:teal\}/);
assert.equal((doc.match(/rel="license"/g) ?? []).length, 2, 'both compiler license links are present');
for (const href of doc.matchAll(/rel="license" href="([^"]*)"/g)) {
  assert.match(href[1], /^\//, 'license href is a same-site path');
  assert.doesNotMatch(href[1], /^https?:/, 'license href is not an external URL');
}
assert.doesNotMatch(doc, /https?:\/\//, 'no external URL is embedded or fetched');
console.log('PASS transpile-only srcdoc: CSP nonce, base64 script/css, licenses, stripped annotations, no external URLs');

// Empty TypeScript is valid: markup renders, no module script, nonce stays.
const plain = await ask({ html: '<p>hi</p>', css: '', ts: '' });
assert.ok(typeof plain.srcdoc === 'string', JSON.stringify(plain));
assert.match(plain.srcdoc, /<p>hi<\/p>/);
assert.doesNotMatch(plain.srcdoc, /<script type="module"/, 'no module script for empty TS');
assert.match(plain.srcdoc, /script-src 'nonce-/);
console.log('PASS empty TypeScript renders markup without a module script');

// Deterministic TypeScript diagnostic -> compile error; worker stays alive.
const bad = await ask({ html: '', css: '', ts: 'const value: = ;' });
assert.equal(bad.error, 'compile', JSON.stringify(bad));
assert.match(String(bad.message), /TypeScript 语法错误/);
console.log('PASS syntax error classified as compile with a diagnostic message');

// Strict limits and bad frames, then confirm the worker is still responsive.
assert.deepEqual(await ask({ html: 'a'.repeat(512001), css: '', ts: '' }), { error: 'invalid' });
assert.deepEqual(await ask({ html: 1, css: '', ts: '' }), { error: 'invalid' });
assert.deepEqual(await ask('not json'), { error: 'invalid' });
const after = await ask({ html: '<i>x</i>', css: '', ts: '' });
assert.ok(typeof after.srcdoc === 'string', 'worker still responds after rejected frames');
console.log('PASS rejects >512 KB sum, non-string fields and malformed frames, then stays alive');

// --- comment_preview: closed commentMarkdown renderer over a small list -----
assert.deepEqual(await ask({ kind: 'comment_preview', sources: [] }), { comments: [] });
console.log('PASS comment_preview empty list -> {comments:[]}');

const formatted = await ask({ kind: 'comment_preview', sources: ['**bold** and *italic*', 'line one\nline two'] });
assert.ok(Array.isArray(formatted.comments) && formatted.comments.length === 2, JSON.stringify(formatted));
assert.equal(formatted.comments[0], '<p><strong>bold</strong> and <em>italic</em></p>');
assert.equal(formatted.comments[1], '<p>line one<br>line two</p>');
console.log('PASS comment_preview benign formatting (strong/em/br) preserves order and length');

const escaped = await ask({ kind: 'comment_preview', sources: ['<b>literal</b> & <script>alert(1)</script>'] });
assert.ok(Array.isArray(escaped.comments) && escaped.comments.length === 1, JSON.stringify(escaped));
const fragment = escaped.comments[0];
assert.doesNotMatch(fragment, /<b>|<\/b>|<script>|<img/i, 'raw HTML is not emitted');
assert.match(fragment, /&lt;b&gt;literal&lt;\/b&gt;/);
assert.match(fragment, /&amp;/);
assert.doesNotMatch(fragment, /^<!doctype html>/i, 'comment fragments are not full documents');
console.log('PASS comment_preview escapes ordinary markup without emitting raw tags');

// Invalid lists: non-array, missing, too many entries, non-string entry, oversize total.
assert.deepEqual(await ask({ kind: 'comment_preview', sources: 'nope' }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'comment_preview' }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'comment_preview', sources: Array.from({ length: 21 }, () => 'x') }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'comment_preview', sources: ['ok', 5] }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'comment_preview', sources: ['a'.repeat(512001)] }), { error: 'invalid' });
// Boundary: exactly 20 small entries is allowed, 21 is not.
const twenty = await ask({ kind: 'comment_preview', sources: Array.from({ length: 20 }, () => 'x') });
assert.ok(Array.isArray(twenty.comments) && twenty.comments.length === 20, 'twenty entries allowed');
// Both request kinds coexist and the worker stays responsive.
const embedAgain = await ask({ html: '<em>ok</em>', css: '', ts: '' });
assert.ok(typeof embedAgain.srcdoc === 'string', 'embed requests still work after comment_preview');
console.log('PASS comment_preview rejects invalid lists, allows 20 entries, and coexists with embed requests');

// --- editor_preview: trusted markdown renderer over a single document -------
const empty = await ask({ kind: 'editor_preview', markdown: '' });
assert.equal(empty.preview.html, '');
assert.deepEqual(empty.preview.images, []);
assert.equal(empty.preview.character_count, 0);
console.log('PASS editor_preview empty markdown -> empty preview');

const counts = await ask({ kind: 'editor_preview', markdown: 'hello world' });
assert.match(counts.preview.html, /<p[^>]*>hello world<\/p>/);
assert.equal(counts.preview.character_count, 10, 'non-whitespace character count');
console.log('PASS editor_preview renders HTML and counts characters');

const formattedPreview = await ask({ kind: 'editor_preview', markdown: '# Heading\n\n**bold** and *italic*' });
assert.match(formattedPreview.preview.html, /<strong>bold<\/strong>/);
assert.match(formattedPreview.preview.html, /<em>italic<\/em>/);
assert.match(formattedPreview.preview.html, /data-source-start="\d+"/, 'workspace source offsets preserved');
assert.match(formattedPreview.preview.html, /data-source-end="\d+"/);
assert.ok(typeof formattedPreview.preview.character_count === 'number' && formattedPreview.preview.character_count > 0);
console.log('PASS editor_preview keeps full HTML with workspace source offsets');

// Only image candidates that need a thumbnail are kept (like MarkdownEditor).
const imageMd = [
  '![plain](https://example.test/a.png)',
  '',
  '![sized](https://example.test/b.png){width=100 height=100}',
  '',
  '![large](https://example.test/c.png){width=8000 height=100}',
].join('\n');
const images = await ask({ kind: 'editor_preview', markdown: imageMd });
const urls = images.preview.images.map(image => image.url);
assert.equal(images.preview.images.length, 2, JSON.stringify(urls));
assert.ok(urls.includes('https://example.test/a.png'), 'missing dims -> candidate kept');
assert.ok(urls.includes('https://example.test/c.png'), 'oversized (>3840) -> candidate kept');
assert.ok(!urls.includes('https://example.test/b.png'), 'valid small dims -> candidate dropped');
for (const image of images.preview.images) {
  assert.equal(typeof image.url, 'string');
  assert.equal(typeof image.start, 'number');
  assert.equal(typeof image.end, 'number');
}
const allImages = await ask({ kind: 'editor_preview', markdown: imageMd, all_images: true });
assert.equal(allImages.preview.images.length, 3, 'all_images returns every image');
console.log('PASS editor_preview filters thumbnail candidates by default and honours all_images');

// Invalid editor requests: missing/non-string markdown, over the semantic limit.
assert.deepEqual(await ask({ kind: 'editor_preview' }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'editor_preview', markdown: 5 }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'editor_preview', markdown: 'a'.repeat(2_100_001) }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'editor_preview', markdown: 'x', source_positions: 'yes' }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'editor_preview', markdown: 'x', measure_diagrams: 1 }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'editor_preview', markdown: 'x', all_images: null }), { error: 'invalid' });
const embedFinal = await ask({ html: '<u>ok</u>', css: '', ts: '' });
assert.ok(typeof embedFinal.srcdoc === 'string', 'embed still works after editor_preview');
console.log('PASS editor_preview rejects invalid input and coexists with embed requests');

// Backward-compatible flags: default == explicit source_positions:true; math
// and mermaid content survives both renderer branches.
const rich = 'Inline $x^2$ and a diagram:\n\n```mermaid\ngraph TD\n  A-->B\n```';
const defaultPreview = await ask({ kind: 'editor_preview', markdown: rich });
const explicitPreview = await ask({ kind: 'editor_preview', markdown: rich,
  source_positions: true, measure_diagrams: false, all_images: false });
assert.equal(defaultPreview.preview.html, explicitPreview.preview.html, 'default flags match explicit source_positions:true');
assert.match(defaultPreview.preview.html, /data-source-start="\d+"/, 'default keeps workspace offsets');
assert.ok(defaultPreview.preview.html.includes('x'), 'math content survives source_positions renderer');
assert.ok(!('diagrams' in defaultPreview.preview), 'no diagrams when measure_diagrams omitted');
const measured = await ask({ kind: 'editor_preview', markdown: rich,
  source_positions: false, measure_diagrams: true });
assert.doesNotMatch(measured.preview.html, /data-source-start="/, 'source_positions:false drops offsets');
assert.ok(Array.isArray(measured.preview.diagrams), 'diagrams emitted when measure_diagrams:true');
assert.equal(measured.preview.character_count, 0, 'characterCount only in editorPreview mode');
const plainArticle = await ask({ kind: 'editor_preview', markdown: rich, source_positions: false });
assert.ok(!('diagrams' in plainArticle.preview), 'no diagrams when measure_diagrams:false');
console.log('PASS editor_preview flag parity (math/diagram/source offsets, default vs explicit)');

// --- page_preview: zero-based blocks with scoped heading prefixes ------------
assert.deepEqual(await ask({ kind: 'page_preview', blocks: [] }), { blocks: [] });
const pageBlocks = await ask({ kind: 'page_preview', blocks: [
  { index: 2, markdown: '## Topic\n\n[safe](https://example.test) <script>x</script>', anchor_prefix: 'page:3:' },
  { index: 0, markdown: '## Intro', anchor_prefix: 'page:1:' },
] });
assert.deepEqual(pageBlocks.blocks.map(block => block.index), [2, 0], 'original order and indexes preserved');
assert.equal(pageBlocks.blocks[0].headings[0].slug, 'page:3:topic');
assert.match(pageBlocks.blocks[0].code, /id="page:3:topic"/);
assert.equal(pageBlocks.blocks[1].headings[0].slug, 'page:1:intro');
assert.match(pageBlocks.blocks[1].code, /id="page:1:intro"/);
assert.ok(pageBlocks.blocks[0].code.includes('https://example.test'), 'links survive sanitization');
assert.doesNotMatch(pageBlocks.blocks[0].code, /<script/, 'scripts stripped');
const unprefixed = await ask({ kind: 'page_preview', blocks: [{ index: 1, markdown: '## Topic' }] });
assert.equal(unprefixed.blocks[0].headings[0].slug, 'topic', 'no prefix when omitted');
assert.match(unprefixed.blocks[0].code, /id="topic"/);
console.log('PASS page_preview blocks, scoped heading prefixes and sanitized links');

assert.deepEqual(await ask({ kind: 'page_preview', blocks: 'x' }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'page_preview', blocks: [{ index: 1, markdown: 'a' }, { index: 1, markdown: 'b' }] }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'page_preview', blocks: [{ index: 32, markdown: 'a' }] }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'page_preview', blocks: [{ index: -1, markdown: 'a' }] }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'page_preview', blocks: [{ index: 1.5, markdown: 'a' }] }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'page_preview', blocks: [{ index: 0, markdown: 5 }] }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'page_preview', blocks: [{ index: 5, markdown: 'a', anchor_prefix: 'page:1:' }] }), { error: 'invalid' });
assert.deepEqual(await ask({ kind: 'page_preview', blocks: [{ index: 0, markdown: 'a'.repeat(2_100_001) }] }), { error: 'invalid' });
const embedAfterPage = await ask({ html: '<b>ok</b>', css: '', ts: '' });
assert.ok(typeof embedAfterPage.srcdoc === 'string', 'embed still works after page_preview');
console.log('PASS page_preview validates indexes, prefixes and limits');

child.stdin.end();
const [code] = await once(child, 'exit');
assert.equal(code, 0, 'worker exited cleanly');
console.log('PASS embed worker protocol');
