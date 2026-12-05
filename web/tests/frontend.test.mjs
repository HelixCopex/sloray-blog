import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';
import ts from 'typescript';
import { defaultTheme, homeRows, themeCss, previewHtml, backgroundCss, widgetLabels } from '../src/lib/theme.mjs';
import { countdownEntries, defaultCountdownItems, parseCountdownDate } from '../src/lib/countdown.mjs';
import { mediaMarkdown } from '../src/lib/media-markdown.mjs';
import { timelineEntries } from '../src/lib/post-dates.mjs';
import './media-upload-batch.test.mjs';
const require = createRequire(import.meta.url);
const codeUrl = code => 'data:text/javascript;base64,' + Buffer.from(code).toString('base64');
// Compile using the project's existing TypeScript version; avoids experimental loaders.
async function compile(name, replacements = {}) {
  let source = await fs.readFile(new URL(`../src/lib/${name}.ts`, import.meta.url), 'utf8');
  for (const [from,to] of Object.entries(replacements)) source = source.replaceAll(from,to);
  return codeUrl(ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } }).outputText);
}
test('article license deeds preserve edition, historical marks and unspecified source permissions', async () => {
  const { getPostLicense, getSourceKind, licenseOptionLabel, confirmLegacyAttribution } = await import(await compile('post-license'));
  assert.equal(getSourceKind({}), 'original');
  assert.equal(getPostLicense({}).name, 'CC BY-NC-SA 4.0');
  for (const source_kind of ['reprint', 'translation']) {
    assert.equal(getPostLicense({ source_kind }), null);
    assert.equal(getPostLicense({ source_kind, license_code: 'unspecified' }), null);
  }
  assert.equal(getPostLicense({ license_code: 'by', license_version: 'unknown' }), null);
  assert.match(licenseOptionLabel('by-nc-nd', '1.0'), /^CC BY-ND-NC · 署名—禁止演绎—非商业性使用$/);
  const saved = new FormData();
  for (const [name, value] of Object.entries({ source_kind: 'reprint', source_author: '原作者', source_url: 'https://example.com', license_code: 'unspecified' })) saved.set(name, value);
  assert.equal(confirmLegacyAttribution(saved), false);
  assert.deepEqual(Object.fromEntries(saved), { source_kind: 'original', license_code: 'by-nc-sa', license_version: '4.0' });
  assert.equal(confirmLegacyAttribution(saved), true);
  for (const code of ['by', 'by-sa', 'by-nd', 'by-nc', 'by-nc-sa', 'by-nc-nd']) {
    for (const version of ['4.0', '3.0', '2.5', '2.0', '1.0']) {
      const deed = code === 'by-nc-nd' && version === '1.0' ? 'by-nd-nc' : code;
      const license = getPostLicense({ source_kind: 'translation', license_code: code, license_version: version });
      assert.equal(license.name, `CC ${deed.toUpperCase()} ${version}`);
      assert.equal(license.url, `https://creativecommons.org/licenses/${deed}/${version}/deed.zh-hans`);
      assert.deepEqual(license.marks, deed.split('-'));
    }
  }
});
test('timeline dates show month and day and mark only Shanghai year changes, including across pages', () => {
  const posts = [
    '2025-01-02T00:00:00Z', '2024-12-31T16:00:00Z', '2024-12-31T15:59:59Z', '2024-02-29T00:00:00Z', '2022-06-09T00:00:00Z',
  ].map(published_at => ({ published_at }));
  const entries = timelineEntries(posts);
  assert.deepEqual(entries.map(({ date }) => date.monthDay), ['01/02', '01/01', '12/31', '02/29', '06/09']);
  assert.deepEqual(entries.filter(entry => entry.startsYear).map(entry => entry.date.year), ['2024', '2022']);
  assert.equal(entries[1].date.full, '2025/01/01');
  for (let split = 1; split < entries.length; split++) {
    assert.deepEqual(timelineEntries(posts.slice(split), entries[split - 1].date.year), entries.slice(split));
  }
  assert.deepEqual(timelineEntries([]), []);
});
test('timeline cover masks share the same cubic across each gap and follow the visible text', async () => {
  const { timelineMasks } = await import(await compile('timeline-curve'));
  const card = (top, height, inkRight) => ({
    bounds: { left: 400, top, bottom: top + height, width: 400, height },
    inkRight, inkTop: top + 20, inkBottom: top + height - 30,
  });
  const run = [card(100, 120, 400), card(244, 210, 490), card(488, 170, 425)];
  assert.deepEqual(timelineMasks([run[0]]), []);
  const longText = timelineMasks(run);
  const curves = longText.map((mask, i) => {
    const path = decodeURIComponent(mask).match(/<path d="([^"]+)"/)[1];
    return [...path.matchAll(/C([\d. -]+)/g)].map(([, coords]) =>
      coords.split(' ').map((v, j) => {
        const origin = j % 2 ? run[i].bounds.top : run[i].bounds.left;
        return Math.round(100 * (origin + Number(v)));
      }));
  });
  assert.ok(curves.every(segments => segments.length >= 2));
  assert.deepEqual(curves[0].at(-1), curves[1][0]);
  assert.deepEqual(curves[1].at(-1), curves[2][0]);
  run[1].inkRight = 410;
  assert.ok(timelineMasks(run).every((mask, i) => mask !== longText[i]));
});
const apiUrl = await compile('api', {'import.meta.env.SLORAY_API_INTERNAL_URL':'undefined'});
const api = await import(apiUrl);
const settingsModel = await import(await compile('settings-model'));
test('settings form projection preserves public drafts without serializing submitted credentials', () => {
  const data = new FormData();
  for (const [key,value] of Object.entries({site_url:'https://new.example.com',db_url:'postgres://test:private@localhost/blog',s3_secret_access_key:'private-key',cloudflare_api_token:'private-cdn',github_client_id:'oauth-id',github_client_secret:'private-oauth',clear_cdn:'true'})) data.set(key,value);
  const input = settingsModel.settingsInput(data, 'runtime');
  assert.equal(input.db_url, 'postgres://test:private@localhost/blog'); assert.equal(input.clear_cdn, true);
  const draft = settingsModel.runtimeDraft({database_url_masked:'postgres://test:***@localhost/blog',s3_secret_configured:true},data);
  assert.equal(draft.site_url,'https://new.example.com'); assert.equal(draft.s3_secret_configured,true);
  assert.equal(input.github_client_secret,'private-oauth'); assert.equal(draft.github_client_id,'oauth-id');
  assert.ok(!JSON.stringify(draft).includes('private'));
  assert.equal(settingsModel.settingsPath('site'),'/admin/settings/site');
});
test('SSR writes use the selected upstream once and preserve the submitted CSRF proof', async () => {
  const original = globalThis.fetch, calls = [];
  globalThis.fetch = async (url, init) => { calls.push({url,init}); return new Response(JSON.stringify({error:{code:'unavailable',message:'not applied'}}), {status:503}); };
  try {
    await assert.rejects(api.serverWrite('http://selected.test','/admin/settings','PUT',{}, {cookie:'sloray_session=test','x-csrf-token':'submitted'}), error => error.status === 503);
    assert.equal(calls.length,1); assert.equal(calls[0].url,'http://selected.test/api/v1/admin/settings');
    assert.equal(calls[0].init.headers['x-csrf-token'],'submitted'); assert.equal(calls[0].init.redirect,'error');
  } finally { globalThis.fetch = original; }
});
const headingsUrl = await compile('markdown', {
  "'./markdown-mermaid'": JSON.stringify(await compile('markdown-mermaid')),
});
const thumbnailsUrl = await compile('image-thumbnails');
const photoMarkup = { "'./photo-markdown'": JSON.stringify(await compile('photo-markdown')) };
const galleryUrl = await compile('markdown-gallery', photoMarkup);
const imagesUrl = await compile('markdown-images', {
  ...photoMarkup,
  "'./image-thumbnails'": JSON.stringify(thumbnailsUrl),
  "'./markdown-photo-frames'": JSON.stringify(await compile('markdown-photo-frames', {
    ...photoMarkup, "'./image-thumbnails'": JSON.stringify(thumbnailsUrl), "'./api'": JSON.stringify(apiUrl),
  })),
});
const markdown = await import(await compile('render-markdown', {
  "'./page-anchors'": JSON.stringify(await compile('page-anchors')),
  "'./markdown-math'": JSON.stringify(await compile('markdown-math', {
    "'katex'": JSON.stringify(import.meta.resolve('katex')),
  })),
  "'remark-math'": JSON.stringify(import.meta.resolve('remark-math')),
  "'./markdown-alerts'": JSON.stringify(await compile('markdown-alerts')),
  "'./markdown'": JSON.stringify(headingsUrl),
  "'./markdown-images'": JSON.stringify(imagesUrl),
  "'./markdown-gallery'": JSON.stringify(galleryUrl),
  "'@astrojs/markdown-remark'": JSON.stringify(pathToFileURL(require.resolve('@astrojs/markdown-remark')).href),
  "'rehype-raw'": JSON.stringify(pathToFileURL(require.resolve('rehype-raw')).href),
  "'rehype-sanitize'": JSON.stringify(pathToFileURL(require.resolve('rehype-sanitize')).href),
}));
const upload = await import(await compile('media-upload', {"'./api'": JSON.stringify(apiUrl)}));

test('composed page Markdown keeps body anchors and scopes repeated headings and footnotes per block', async () => {
  const source = '# 一节\n\n[这里](#一节) 有脚注[^n]。\n\n[^n]: 说明。';
  const body = await markdown.renderArticle(source);
  const extra = await markdown.renderArticle(source, false, { blockAnchorPrefix: 'page:2:' });
  assert.equal(body.headings[0].slug, '一节');
  assert.equal(extra.headings[0].slug, 'page:2:一节');
  const ids = [...extra.code.matchAll(/ id="([^"]+)"/g)].map(match => match[1]);
  assert.ok(ids.every(id => id.startsWith('page:2:')));
  for (const [, fragment] of extra.code.matchAll(/ href="#([^"]+)"/g)) {
    assert.ok(ids.includes(decodeURIComponent(fragment)));
  }
});

test('gallery markers in code stay literal and album attributes use sanitized text', async () => {
  const md = [
    ':::gallery[京 <script>都]{place="京都"}',
    '![照片](/photo.webp "浅 <em>蓝"){width=640 height=480 place="鸭川" camera="Camera \\"X\\" <em>"}',
    '![活动照片](/river.webp){width=640 height=480}',
    '![危险](javascript:alert(1))',
    ':::',
    '',
    '```markdown',
    ':::gallery[示例]',
    '![示例](/literal.webp)',
    ':::',
    '```',
  ].join('\n');
  const result = await markdown.renderEditorPreview(md);
  assert.equal((result.code.match(/data-gallery=""/g) ?? []).length, 1);
  assert.doesNotMatch(result.code, /<figcaption>|浅 |<details/);
  assert.match(result.code, /<\/ul><span class="article-gallery-label" aria-hidden="true">京 (?:&lt;|&#x3C;)script>都<\/span>/);
  assert.doesNotMatch(result.code, /article-gallery-title|>Album\.</);
  assert.match(result.code, /<template data-photo-info=""><dl><dt>地点<\/dt><dd>鸭川<\/dd><dt>相机<\/dt><dd>Camera "X" (?:&lt;|&#x3C;)em><\/dd><\/dl><\/template>/);
  assert.match(result.code, /<template data-photo-info=""><dl><dt>地点<\/dt><dd>京都<\/dd><\/dl><\/template>/);
  assert.match(result.code, /危险（照片不可用）/);
  const galleryHtml = result.code.toLowerCase();
  // 只在标签起始处判断脚本元素：属性值里出现的“<script>”只是惰性文本，
  // 不能当作可执行标签，避免把合法的 aria-label 文本误判为漏洞。
  assert.ok(!galleryHtml.startsWith('<script') && !galleryHtml.includes('><script'),
    'sanitized gallery HTML must not open a script element');
  assert.ok(!galleryHtml.includes('src="javascript:'), 'sanitized gallery HTML must not contain a javascript: URL');
  assert.deepEqual(result.images.map(({ url }) => url), ['/photo.webp', '/river.webp']);
  const untitled = await markdown.renderEditorPreview(':::gallery\n![照片](/photo.webp)\n:::');
  assert.match(untitled.code, /<span class="article-gallery-label" aria-hidden="true">Album\.<\/span>/);
});
const diffUrl = await compile('revision-diff');
const { lineDiff } = await import(diffUrl);
const { revisionView } = await import(await compile('revision-view', {"'./revision-diff'": JSON.stringify(diffUrl)}));

test('revision diff hides unchanged lines, preserves line numbers and compares Chinese changes', () => {
  const diff = lineDiff('相同\n旧正文\n中间\n删除\n结尾\n', '相同\n新正文\n中间\n结尾\n');
  assert.equal(diff.added, 1); assert.equal(diff.removed, 2);
  assert.deepEqual(diff.rows.filter(row => row.kind !== 'skip').map(row => [row.kind,row.text,row.oldLine,row.newLine]), [
    ['remove','旧正文',2,undefined], ['add','新正文',undefined,2], ['remove','删除',4,undefined],
  ]);
  assert.equal(diff.rows.filter(row => row.kind === 'skip').length, 3);
  assert.deepEqual(lineDiff('相同', '相同').rows, []);
});
test('revision diff handles empty content, repeated lines and exact line endings', () => {
  assert.equal(lineDiff('', '\n').rows[0].text, '');
  assert.equal(lineDiff('中文', '').removed, 1);
  assert.equal(lineDiff('', '中文').rows[0].ending, '无行尾换行');
  assert.deepEqual(lineDiff('中文', '中文\n').rows.map(row => row.ending), ['无行尾换行',undefined]);
  assert.deepEqual(lineDiff('中文\r\n', '中文\n').rows.map(row => row.ending), ['CRLF',undefined]);
  const diff = lineDiff('重复\n重复\n结尾', '重复\n新增\n重复\n结尾');
  assert.equal(diff.added, 1); assert.equal(diff.removed, 0);
  assert.equal(diff.rows.find(row => row.kind === 'add').newLine, 2);
});
test('revision diffs retain literal malicious HTML and enforce computation and output limits', () => {
  const text = '</script><img src=x onerror=alert(1)>';
  assert.equal(lineDiff('',text).rows[0].text,text);
  assert.equal(lineDiff('a\nb\n','c\nd\n',4).tooLarge,true);
  assert.equal(lineDiff('', 'x\n'.repeat(2001)).tooLarge,true);
  assert.equal(lineDiff('共同\n'.repeat(10000)+'a', '共同\n'.repeat(10000)+'b').tooLarge,false);
});
test('revision view compares adjacent titles and distinguishes no baseline from unchanged snapshots', () => {
  const older = {title:'旧标题',body_md:'原文',created_at:'2026-10-11T00:00:00Z'};
  assert.equal(revisionView(older).message,'无更早版本可比较');
  assert.equal(revisionView({...older},older).message,'标题与正文无变化');
  const view = revisionView({...older,title:'新标题'},older);
  assert.equal(view.titleChanged,true); assert.deepEqual(view.body.rows,[]);
  assert.match(view.time,/8:00:00/);
});
test('revision diff edits reconstruct random texts with repeated and blank lines', () => {
  let seed = 19;
  const random = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed; };
  const text = () => Array.from({length:random()%15}, () => ['甲\n','乙\n','\n','<script>\n'][random()%4]).join('') + (random()%2 ? '末尾' : '');
  const split = value => value.match(/[^\n]*\n|[^\n]+$/g) ?? [];
  for (let run=0;run<100;run++) {
    const before=text(), after=text(), diff=lineDiff(before,after);
    const removals = new Set(diff.rows.filter(row => row.kind==='remove').map(row => row.oldLine));
    const additions = new Map(diff.rows.filter(row => row.kind==='add').map(row => [row.newLine,row.text+(row.ending==='无行尾换行'?'':row.ending==='CRLF'?'\r\n':'\n')]));
    const kept = split(before).filter((_line,i) => !removals.has(i+1));
    let cursor=0;
    const reconstructed = Array.from({length:split(after).length}, (_unused,i) => additions.get(i+1) ?? kept[cursor++]).join('');
    assert.equal(reconstructed,after);
  }
});

test('Markdown renders GFM, code and images while stripping executable HTML and URLs', async () => {
  const html = await markdown.renderMarkdown('# 标题\n\n**粗体**\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n```js\nconst x = 1\n```\n\n![示例](https://example.com/image.webp)\n\n<script>alert(1)</script>\n\n[坏链接](javascript:alert(1))\n\n<img src=x onerror=alert(1)>');
  assert.match(html, /<h2/); assert.doesNotMatch(html, /<h1|<script|onerror=|href="javascript:/);
  assert.match(html, /<strong>粗体<\/strong>/); assert.match(html, /<table>/); assert.match(html, /<pre/); assert.match(html, /alt="示例"/);
});
test('editor preview maps rendered blocks to normalized source offsets only after sanitization', async () => {
  const blocks = ['# 标题', '前文 😀', '```js\nconst n = 1;\n```', '$$\nx^2\n$$', '| A |\n| - |\n| B |', '<p data-source-start="9999">原始 HTML</p>'];
  const source = '\n' + blocks.join('\n\n');
  const { code } = await markdown.renderEditorPreview(source.replaceAll('\n', '\r\n'));
  assert.deepEqual([...code.matchAll(/data-source-start="(\d+)" data-source-end="(\d+)"/g)].map(([,start,end]) => source.slice(+start,+end)), blocks);
  assert.match(code, /<math /);
  assert.doesNotMatch(code, /sloray-formula|data-source-start="9999"/);
  assert.doesNotMatch(await markdown.renderMarkdown(source), /data-source-(?:start|end)/);
});
test('Markdown headings saturate at h6 and plain text remains escaped', async () => {
  const html = await markdown.renderMarkdown('###### 最深层\n\n&lt;script&gt;文字&lt;/script&gt;');
  assert.match(html, /<h6/); assert.doesNotMatch(html, /<h7|<script/);
});
test('comment code keeps escaped source, indentation and blank lines in numbered rows', async () => {
  const { commentMarkdown } = await import(await compile('comment-markdown', {
    "'mdast-util-from-markdown'": JSON.stringify(import.meta.resolve('mdast-util-from-markdown')),
    "'mdast-util-definitions'": JSON.stringify(import.meta.resolve('mdast-util-definitions')),
  }));
  const lines = ['  <tag> &', '', ...Array.from({ length: 8 }, (_, i) => `row ${i + 3}`)];
  const html = commentMarkdown(['`inline`', '', '~~~', ...lines, '~~~'].join('\r\n'));
  assert.match(html, /<p><code>inline<\/code><\/p>/);
  assert.match(html, /--line-number-width:2ch/);
  assert.deepEqual([...html.matchAll(/<span class="line">(.*?)<\/span>/g)].map(match => match[1]),
    ['  &lt;tag&gt; &amp;', ...lines.slice(1)]);
});
test('Mermaid fences retain their exact source for isolated diagrams and no-script reading', async () => {
  const source = 'flowchart LR\nA["甲 < 乙"] --> B\n';
  const html = await markdown.renderMarkdown('```mermaid\n' + source + '```\n\n```text\nmermaid\n```');
  assert.equal((html.match(/<mermaid-diagram>/g) ?? []).length, 1);
  assert.match(html, /<div class="mermaid-source"><pre[^>]*><code class="language-mermaid">/);
  assert.doesNotMatch(html, /<details|<summary/);
  assert.match(html, /<source-copy class="mermaid-figure" data-kind="mermaid">/);
  assert.match(html, /flowchart LR\nA\["甲 (?:&#x3C;|&lt;) 乙"\] (?:-->|--&#x3E;|--&gt;) B\n<\/code>/);
  assert.doesNotMatch(html, /<iframe|<svg/);
});
test('Mermaid placeholders use the current source and preserve fenced code metadata', async () => {
  const options = { measureDiagrams: true };
  const source = ['😀', '', '> ~~~~mermaid custom-option', '> flowchart LR', '> A --> B', '> ~~~~',
    '', '```text', '```mermaid', '```'].join('\n');
  const { diagramMeasurements: [diagram, ...others] } = await markdown.renderArticle(source, false, options);
  assert.equal(diagram.source, 'flowchart LR\nA --> B\n');
  assert.equal(diagram.start, source.indexOf('\n> flowchart'));
  assert.equal(diagram.start, diagram.end);
  assert.equal(others.length, 0);
  const attribute = ` placeholder=312x96:${diagram.fingerprint}`;
  const saved = source.slice(0, diagram.start) + attribute + source.slice(diagram.end);
  const checked = await markdown.renderArticle(saved, false, options);
  assert.deepEqual(checked.diagramMeasurements, []);
  assert.match(checked.code, /--diagram-placeholder-width:312px;--diagram-placeholder-aspect:312\/96/);
  for (const edited of [saved.replace('A --> B', 'A --> C'), saved.replace('312x96', '312x0')]) {
    const rendered = await markdown.renderArticle(edited, false, options);
    assert.doesNotMatch(rendered.code, /--diagram-placeholder-/);
    const [needed] = rendered.diagramMeasurements;
    assert.match(edited.slice(needed.start, needed.end), /^ placeholder=312x/);
  }
});
test('GitHub math produces native MathML for inline, backtick, display and fenced TeX', async () => {
  const article = await markdown.renderArticle([
    '# 平均值 $x_1$', '设 $`x_i`$ 为距离。', '$$\\frac{a}{b}$$',
    '$$\n\\sqrt{x_1}\n$$', '```math\n\\sum_{i=1}^n x_i\n```',
  ].join('\n\n'));
  assert.equal((article.code.match(/<math /g) ?? []).length, 5);
  assert.equal((article.code.match(/<source-copy data-kind="math"/g) ?? []).length, 3);
  assert.equal((article.code.match(/display="block"/g) ?? []).length, 3);
  assert.equal((article.code.match(/class="math-display" role="region"/g) ?? []).length, 3);
  assert.match(article.code, /<mfrac>/);
  assert.match(article.code, /<msqrt>/);
  assert.match(article.code, /<annotation encoding="application\/x-tex">x_i<\/annotation>/);
  assert.equal(article.headings[0].text, '平均值 x_1');
  assert.doesNotMatch(article.code, /<h2[^>]*>[^<]*<source-copy/);
  assert.doesNotMatch(article.code, /sloray-formula|<script|<link/);
});
test('math leaves code, escaped dollars and invalid TeX readable', async () => {
  const html = await markdown.renderMarkdown([
    '售价 \\$5，示例 `$x$`。', '```text\n$x_1$\n```', '$\\frac{1}$',
    '<sloray-formula data-index="0"><code>普通文字</code></sloray-formula>', '$x^2$',
  ].join('\n\n'));
  assert.equal((html.match(/<math /g) ?? []).length, 1);
  assert.match(html, /售价 \$5，示例 <code>\$x\$<\/code>/);
  assert.match(html, /<code class="language-math">\\frac\{1\}<\/code>/);
  assert.match(html, /<code>普通文字<\/code>/);
});
test('math keeps external links and images disabled and preserves author HTML sanitization', async () => {
  const html = await markdown.renderMarkdown([
    '$\\href{https://example.org}{x}$', '$\\includegraphics{https://example.org/plot.png}$',
    '<math style="border:99px"><mi>authored</mi></math>',
  ].join('\n\n'));
  assert.doesNotMatch(html, /<a\s|<img\s|<mglyph\s|(?:src|href)="https?:|border:99px/);
  assert.match(html, /authored/);
});
test('GFM preserves aligned tables, checked and nested tasks, autolinks and literal punctuation', async () => {
  const article = await markdown.renderMarkdown([
    '| Name | Count |', '| :--- | ---: |', '| A\\|B | 2 |', '',
    '- [x] Ship **today**', '  - [ ] Verify layout', '',
    '~~Removed~~ "verbatim" -- ... www.example.com dev@example.com',
  ].join('\n'));
  assert.match(article, /class="markdown-table"[^>]*tabindex="0"/);
  assert.match(article, /<th align="right">Count<\/th>/);
  assert.match(article, /<td align="left">A\|B<\/td>/);
  assert.match(article, /<input [^>]*checked disabled aria-label="Ship today"/);
  assert.match(article, /<input type="checkbox" disabled aria-label="Verify layout"/);
  assert.match(article, /<del>Removed<\/del> "verbatim" -- \.\.\./);
  assert.match(article, /href="http:\/\/www\.example\.com"/);
  assert.match(article, /href="mailto:dev@example\.com"/);
});
test('GitHub alerts preserve formatted bodies and use five labeled, static note types', async () => {
  const kinds = ['NOTE','TIP','IMPORTANT','WARNING','CAUTION'];
  const content = kinds.map((kind, index) => {
    const gap = index === 0 ? '  \r\n' : '\r\n>\r\n';
    return `> [!${kind}]${gap}> **记录**\r\n>\r\n> - 第一项\r\n> - 第二项`;
  }).join('\r\n\r\n');
  const { code, headings } = await markdown.renderArticle(content);
  assert.equal(headings.length, 0);
  for (const kind of kinds) assert.ok(code.includes(`class="markdown-alert markdown-alert-${kind.toLowerCase()}" role="note"`));
  for (const label of ['说明','提示','重要','警告','当心']) assert.ok(code.includes(`</svg>${label}</p>`));
  assert.equal((code.match(/<strong>记录<\/strong>/g) ?? []).length, 5);
  assert.equal((code.match(/<li>第二项<\/li>/g) ?? []).length, 5);
  assert.doesNotMatch(code, /\[!|<br>|role="alert"/);
});
test('only standalone Markdown markers in top-level quotes become alerts', async () => {
  const html = await markdown.renderMarkdown([
    '> [!TIP] shares a line', '', '> [!OTHER]\n> text', '', '> \\[!NOTE]\n> literal',
    '', '> &#91;!NOTE]\n> literal', '', '> `[!WARNING]`\n> literal',
    '', '- item\n  > [!CAUTION]\n  > nested', '', '> outer\n>\n> > [!TIP]\n> > nested',
    '', '```md\n> [!IMPORTANT]\n> example\n```', '', '<blockquote><p>[!NOTE]\nraw</p></blockquote>',
  ].join('\n'));
  assert.doesNotMatch(html, /class="markdown-alert/);
  assert.match(html, /<blockquote>/);
});
test('safe HTML and generated syntax colors survive sanitization while author styles are removed', async () => {
  const article = await markdown.renderMarkdown([
    '<details><summary style="display:none">展开</summary>', '',
    '按 <kbd>Esc</kbd>。', '', '</details>', '',
    '```js', 'const answer = 42;', '```',
  ].join('\n'));
  assert.match(article, /<details><summary>展开<\/summary>/);
  assert.match(article, /<kbd>Esc<\/kbd>/);
  assert.doesNotMatch(article, /display:none/);
  assert.match(article, /data-language="js"/);
  assert.match(article, /color:var\(--astro-code-token-keyword\)/);
});
test('Markdown disclosures preserve native open state, nested summaries and sanitized contents', async () => {
  const html = await markdown.renderMarkdown('<details open><summary>外层</summary><p>现场记录</p><details><summary>内层</summary><p>更多记录</p></details><script>alert(1)</script></details>');
  assert.match(html, /<details open><summary>外层<\/summary><markdown-disclosure><p>现场记录<\/p>/);
  assert.match(html, /<details><summary>内层<\/summary><markdown-disclosure><p>更多记录<\/p><\/markdown-disclosure><\/details>/);
  assert.equal((html.match(/<markdown-disclosure>/g) ?? []).length, 2);
  assert.doesNotMatch(html, /<script|alert\(1\)/);
});
test('footnotes resolve to sanitized IDs in both directions, including repeated non-ASCII labels', async () => {
  const { code, headings } = await markdown.renderArticle('先读[^注]，再读[^注]。\n\n[^注]: 出处。');
  const ids = new Set([...code.matchAll(/ id="([^"]+)"/g)].map(([, id]) => id));
  const links = [...code.matchAll(/ href="#([^"]+)"/g)].map(([, fragment]) => decodeURIComponent(fragment));
  assert.equal(links.length, 4);
  assert.equal(new Set(links).size, 3);
  for (const target of links) assert.ok(ids.has(target), target);
  assert.match(code, /aria-label="返回脚注 1 的第 2 处引用"/);
  assert.ok(ids.has(/aria-describedby="([^"]+)"/.exec(code)[1]));
  assert.equal(headings.at(-1).text, '脚注');
});
test('SSR table of contents matches normalized heading depths, unique IDs and escaped text', async () => {
  const article = await markdown.renderArticle('# 章节\n\n## 细节 `代码`\n\n# 章节\n\n## <坏标签>');
  assert.deepEqual(article.headings.slice(0,3).map(h => [h.depth,h.text]), [[2,'章节'],[3,'细节 代码'],[2,'章节']]);
  assert.notEqual(article.headings[0].slug, article.headings[2].slug);
  for (const heading of article.headings) assert.ok(article.code.includes(`id="${heading.slug}"`));
  assert.doesNotMatch(article.code, /<坏标签>/);
});
test('chapter numbers preserve missing ancestors, reset deeper levels, and leave h1 unnumbered', async () => {
  const { chapterNumbers } = await import(await compile('toc-numbering'));
  assert.deepEqual(chapterNumbers([1,3,4,2,3,4,4,4,2,4,3,6].map(depth => ({ depth }))),
    ['', '0.1', '0.1.1', '1', '1.1', '1.1.1', '1.1.2', '1.1.3', '2', '2.0.1', '2.1', '2.1.0.0.1']);
  assert.deepEqual(chapterNumbers([]), []);
});
test('chapter trees preserve document order and attach skipped levels to their nearest ancestor', async () => {
  const numbering = await compile('toc-numbering');
  const { chapterTree } = await import(await compile('toc-tree', { "'./toc-numbering'": JSON.stringify(numbering) }));
  const headings = [3,4,2,4,3,4,2].map((depth, index) => ({ depth, slug: String(index), text: `章节 ${index}` }));
  const tree = chapterTree(headings);
  const shape = nodes => nodes.map(node => [node.slug, node.number, shape(node.children)]);
  assert.deepEqual(shape(tree), [
    ['0', '0.1', [['1', '0.1.1', []]]],
    ['2', '1', [['3', '1.0.1', []], ['4', '1.1', [['5', '1.1.1', []]]]]],
    ['6', '2', []],
  ]);
});
test('media clipboard links escape labels, multiline text and unsafe destination punctuation', async () => {
  const link = mediaMarkdown(' 图[片]\\\n换行 ', 'https://example.com/a b(1)<x>.webp');
  assert.equal(link, '![图\\[片\\]\\\\ 换行](<https://example.com/a%20b(1)%3Cx%3E.webp>)');
  assert.match(await markdown.renderMarkdown(link), /alt="图\[片\]\\ 换行"/);
  assert.equal(mediaMarkdown(' ', 'https://example.com/a.webp'), '![图片](<https://example.com/a.webp>)');
});
test('image dimensions and placeholder colors preserve per-image source offsets', async () => {
  const source = '![横图](<https://example.com/wide.webp>){width=400 height=200}\n\n![竖图][portrait]{width=200 height=400 placeholder=#1A2b3c,#405060}\n\n[portrait]: https://example.com/tall.webp\n\n```md\n![代码](fake.webp)\n```\n\n![普通](https://example.com/other.webp)';
  const article = await markdown.renderArticle(source);
  assert.equal(article.images.length, 3);
  assert.match(article.code, /--image-aspect:400\/200/);
  assert.match(article.code, /--image-aspect:200\/400/);
  assert.match(article.code, /width="400" height="200"/);
  assert.equal(source.slice(article.images[1].start, article.images[1].end), '![竖图][portrait]{width=200 height=400 placeholder=#1A2b3c,#405060}');
  assert.equal(article.images[1].placeholder, '#1a2b3c,#405060');
  assert.match(article.code, /--image-placeholder-top:#1a2b3c;--image-placeholder-bottom:#405060/);
  assert.doesNotMatch(article.code, /\{width=200/);
  assert.equal(article.images[2].width, undefined);
  assert.doesNotMatch(article.code, />\{width=400 height=200\}/);
  assert.deepEqual((await markdown.renderArticle('没有图片')).images, []);
  assert.equal((await markdown.renderArticle('![空格](<https://example.com/a b.webp>)')).images[0].url, 'https://example.com/a%20b.webp');
});
test('image attributes reject invalid dimensions and executable destinations', async () => {
  const article = await markdown.renderArticle('![坏图](javascript:evil){width=400 height=200}\n\n![图](https://example.com/a.webp){width=999999999 height=2}');
  assert.equal(article.images.length, 1);
  assert.equal(article.images[0].width, undefined);
  assert.doesNotMatch(article.code, /--image-aspect:999999999|src="javascript:/);
  assert.equal(mediaMarkdown('图', '/a.webp', {width:400,height:200}), '![图](</a.webp>){width=400 height=200}');
  assert.equal(mediaMarkdown('图', '/a.webp', {width:Infinity,height:200}), '![图](</a.webp>)');
  const untrusted = await markdown.renderArticle('![图](/a.webp){width=400 height=200 placeholder=#555555,url(https://example.com/a.png)}');
  assert.equal(untrusted.images[0].placeholder, undefined);
  assert.doesNotMatch(untrusted.code, /--image-placeholder-/);
});
test('only oversized article images use the thumbnail and defer the original', async () => {
  const source = '![大图](/large.png){width=19200 height=10800 thumbnail=/preview.png}\n\n'
    + '![普通](/standard.png){width=3840 height=2160 thumbnail=/unused.png}\n\n'
    + '![旧图](/old.png){width=19200 height=10800 thumbnail=javascript%3Aalert%281%29}';
  const preview = await markdown.renderArticle(source);
  assert.match(preview.code, /<img [^>]*src="\/large.png"/);
  assert.doesNotMatch(preview.code, /data-full-image-src/);
  const article = await markdown.renderArticle(source, false, { deferLargeImages: true });
  assert.match(article.code, /<img [^>]*src="\/preview.png"[^>]*data-full-image-src="\/large.png"/);
  assert.match(article.code, /<noscript><img [^>]*src="\/large.png"/);
  assert.match(article.code, /<img [^>]*src="\/standard.png"/);
  assert.match(article.code, /<img [^>]*src="data:image\/svg\+xml,[^"]+"[^>]*data-full-image-src="\/old.png"[^>]*data-image-preview/);
  assert.doesNotMatch(article.code, /javascript|\/unused.png/);
});
test('upload diagnostics omit signatures, credentials and raw unknown failures', () => {
  const result = upload.describeUploadFailure(new Error('secret-token'), {stage:'原图',origin:'https://blog.example',contentType:'image/png',sizeBytes:10,uploadUrl:'https://objects.example/key?X-Amz-Credential=SECRET&X-Amz-Signature=PRIVATE',headers:{Authorization:'PRIVATE'}});
  assert.match(result.details, /https:\/\/objects.example/);
  assert.doesNotMatch(JSON.stringify(result), /SECRET|PRIVATE|secret-token|X-Amz-Signature=/);
});
test('page icon choices resolve to local symbols and the about preview uses its information icon', async () => {
  const { pageIcons } = await import(await compile('dock-context'));
  const sprite = await fs.readFile(new URL('../src/assets/material-icons.svg', import.meta.url), 'utf8');
  const symbols = [...sprite.matchAll(/<symbol id="mi-([^"]+)"/g)].map(match => match[1]);
  for (const [name] of pageIcons) assert.equal(symbols.filter(symbol => symbol === name).length, 1, name);
  const preview = previewHtml(defaultTheme, '');
  assert.match(preview, /aria-label="关于"[^>]*><span[^>]*><svg[^>]*><use href="#mi-info"/);
});

test('theme preview uses the chosen block order and escapes all HTML text', () => {
  const p = structuredClone(defaultTheme); p.layout.home_blocks = ['posts','hero','widgets']; p.layout.hero_title = '<img src=x onerror=alert(1)>';
  const html = previewHtml(p, 'body{}');
  assert.ok(html.indexOf('文章</h2>') < html.indexOf('class="hero"'));
  assert.match(html, /&lt;img/); assert.doesNotMatch(html, /<script|<img src=x/); assert.match(html, /Content-Security-Policy/);
});
test('default homepage widgets include tags, countdown and messages without pages or subscribe', () => {
  assert.deepEqual(Object.keys(widgetLabels), ['tags', 'countdown', 'messages', 'note']);
  const rows = homeRows(defaultTheme);
  const widgets = rows.find(row => row.kind === 'widgets')?.widgets ?? [];
  assert.deepEqual(widgets.map(w => w.kind), ['tags', 'countdown', 'messages']);
  const legacy = structuredClone(defaultTheme);
  legacy.layout.home_rows = [
    { kind: 'posts', title: '', widgets: [] },
    { kind: 'widgets', title: '', widgets: [{ kind: 'pages', title: '', text: '' }, { kind: 'subscribe', title: '', text: '' }, { kind: 'countdown', title: '', text: '' }] },
  ];
  assert.deepEqual(homeRows(legacy)[1].widgets.map(w => w.kind), ['countdown']);
});
test('countdown calendar defaults to New Year in Asia/Shanghai and computes event states', () => {
  const eve = new Date('2026-12-31T15:30:00Z'); // 2026-12-31 23:30 Shanghai
  assert.deepEqual(defaultCountdownItems(eve), [{ title: '2027 年新年', date: '2027-01-01' }]);
  const newYear = new Date('2026-12-31T16:30:00Z'); // 2027-01-01 00:30 Shanghai
  assert.deepEqual(defaultCountdownItems(newYear), [{ title: '2027 年新年', date: '2027-01-01' }]);
  assert.equal(countdownEntries([], newYear)[0].status, 'today');
  const entries = countdownEntries([
    { title: '发布日', date: '2027-01-10' },
    { title: '周年', date: '2027-01-01' },
    { title: '回望', date: '2026-12-25' },
    { title: '无效', date: '2027-02-30' },
  ], newYear);
  assert.deepEqual(entries.map(e => [e.title, e.status, e.days]), [
    ['发布日', 'upcoming', 9],
    ['周年', 'today', 0],
    ['回望', 'past', 7],
  ]);
  assert.equal(parseCountdownDate('2027-02-30'), null);
});
test('friendly links applicant disclosure uses animated-disclosure and Material Design You tokens', async () => {
  const astro = await fs.readFile(new URL('../src/components/FriendApplication.astro', import.meta.url), 'utf8');
  const css = await fs.readFile(new URL('../src/styles/standalone-page.css', import.meta.url), 'utf8');
  assert.match(astro, /<animated-disclosure class="friend-apply-panel">/);
  assert.match(css, /--md-duration-medium-2/);
  assert.match(css, /--md-easing-emphasized-decelerate/);
  assert.match(css, /--md-easing-emphasized/);
  assert.doesNotMatch(css, /\.18s/);
});
test('footer preview renders ordered, escaped links with a site-name fallback', () => {
  const p = structuredClone(defaultTheme);
  const footer = () => previewHtml(p, '').split('<footer class="site">')[1].split('</footer>')[0];
  assert.match(footer(), /静缐数据库/);
  p.footer_links = [
    { label: '关于 & 联系', url: '/about?a=1&b=2' },
    { label: '<站外>', url: 'https://example.com/contact' },
    { label: '无效', url: 'javascript:void(0)' },
  ];
  const links = footer();
  assert.match(links, /href="\/about\?a=1&amp;b=2"[^>]*>关于 &amp; 联系<\/a><a href="https:\/\/example.com\/contact"[^>]*>&lt;站外&gt;<\/a>/);
  assert.doesNotMatch(links, /静缐数据库|无效|javascript/);
  p.layout.footer = '版权所有';
  assert.ok(footer().indexOf('版权所有') < footer().indexOf('<a '));
});
test('default and custom theme fonts retain their cascade in the page and preview', async () => {
  const base = await fs.readFile(new URL('../src/styles/material.css', import.meta.url), 'utf8');
  assert.match(base, /--ui-sans: "Sloray Han", system-ui;/);
  assert.match(base, /--font-latin: "Plus Jakarta Sans";/);
  assert.match(base, /--font: var\(--font-latin\), var\(--ui-sans, system-ui\);/);
  assert.match(themeCss(defaultTheme), /--font:var\(--font-latin\),var\(--ui-sans,system-ui\);/);
  for (const font of ['serif', 'mono']) {
    const family = font === 'serif' ? 'var(--font-latin),ui-serif' : 'ui-monospace';
    const theme = { ...defaultTheme, font, css: ':root{--font:custom-family}' };
    const html = previewHtml(theme, base);
    for (const styles of [themeCss(theme), html]) {
      const selected = styles.indexOf('--font:' + family);
      assert.ok(selected >= 0 && selected < styles.indexOf('--font:custom-family'));
    }
  }
});
test('code and numeric display fonts are bundled and the page layout has no external font service', async () => {
  const layout = await fs.readFile(new URL('../src/layouts/BaseLayout.astro', import.meta.url), 'utf8');
  const mono = await fs.readFile(new URL('../src/styles/mono-font.css', import.meta.url), 'utf8');
  const num = await fs.readFile(new URL('../src/styles/num-font.css', import.meta.url), 'utf8');
  const font = await fs.stat(new URL('../src/assets/jetbrains-mono-latin.woff2', import.meta.url));
  const numFont = await fs.stat(new URL('../src/assets/google-sans-num.woff2', import.meta.url));
  assert.doesNotMatch(layout, /fonts\.googleapis\.com|fonts\.gstatic\.com/);
  assert.match(layout, /import ['"]\.\.\/styles\/mono-font\.css['"];/);
  assert.match(layout, /import ['"]\.\.\/styles\/num-font\.css['"];/);
  assert.match(mono, /font-family: "JetBrains Mono";/);
  assert.match(mono, /url\("\.\.\/assets\/jetbrains-mono-latin\.woff2"\)/);
  assert.match(num, /font-family: "Google Sans Flex";/);
  assert.match(num, /url\("\.\.\/assets\/google-sans-num\.woff2"\)/);
  assert.ok(font.size > 1000);
  assert.ok(numFont.size > 1000);
});
test('CSS cannot terminate style elements and theme dimensions stay bounded', () => {
  const p = structuredClone(defaultTheme); p.css = '</style><script>alert(1)</script>'; p.layout.width = Infinity; p.layout.columns = 100;
  const css = themeCss(p); assert.doesNotMatch(css, /</); assert.match(css, /--content-width:1600px/); assert.match(css, /--post-columns:3/);
});
test('background tokens reject active URLs, escape CSS strings and bound blur/overlay', () => {
  for (const image_url of ['javascript:evil()','//evil.test/a','data:image/svg+xml,x','/\\evil'])
    assert.match(backgroundCss({image_url}), /--background-image:none/);
  const p = structuredClone(defaultTheme);
  p.background = {image_url:'/image";color:red;/*</style>.webp',blur:100,overlay:200,panel_blur:-1};
  const css = themeCss(p);
  assert.match(css, /url\("\/image\\22 ;color:red/);
  assert.doesNotMatch(css, /<|url\("\/image"/);
  assert.match(css, /--background-blur:40px;--background-overlay:1;--panel-blur:0px/);
  p.background.image_url = 'https://cdn.example/background.webp';
  const html = previewHtml(p,'body{}');
  assert.match(html, /img-src data: https:\/\/cdn.example\/background.webp;/);
  assert.match(html, /default-src 'none'/);
  assert.doesNotMatch(html, /img-src[^;]*https:;/);
});
test('composed home rows determine heading structure and escape widget text', () => {
  const p = structuredClone(defaultTheme);
  p.layout.home_rows = [
    { kind: 'widgets', title: '探索', widgets: [
      { kind: 'note', title: '便笺', text: '<script>bad()</script>' },
      { kind: 'countdown', title: '日程', text: '', items: [{ title: '<img src=x>', date: '2027-01-01' }] },
      { kind: 'messages', title: '留言', text: '<b>欢迎</b>' },
    ] },
    { kind: 'posts', title: '文章', widgets: [] },
  ];
  const html = previewHtml(p, 'body{}');
  assert.equal((html.match(/<h1>/g) ?? []).length, 1);
  assert.ok(html.indexOf('探索') < html.indexOf('<h1>文章'));
  assert.match(html, /&lt;script&gt;/);
  assert.match(html, /&lt;img src=x&gt;/);
  assert.match(html, /&lt;b&gt;欢迎&lt;\/b&gt;/);
  assert.ok(!html.includes('<script>'), 'widget text must be escaped, not emitted as a script tag');
  assert.ok(!html.includes('<img src=x>'), 'widget text must be escaped, not emitted as a raw img element');
  assert.doesNotMatch(html, />首页</);
  assert.match(html, /<a class="post-card-inner"[^>]*>.*<time class="post-card-date"[^>]*>10\/09<\/time><\/a>/);
  assert.match(html, /<li class="timeline-year"><time datetime="2025">2025<\/time><\/li>/);
});
test('client API returns typed errors, sends CSRF with credentials and handles 204', async t => {
  const calls = []; const original = globalThis.fetch;
  t.after(() => { globalThis.fetch = original; });
  globalThis.fetch = async (url, init) => { calls.push({url,init}); return url.endsWith('/auth/session') ? Response.json({csrf_token:'token'}) : new Response(null,{status:204}); };
  assert.equal(await api.clientWrite('/admin/themes/id','DELETE',{version:1}), undefined);
  assert.equal(calls[1].init.headers.get('x-csrf-token'),'token'); assert.equal(calls[1].init.credentials,'same-origin');
  globalThis.fetch = async () => Response.json({error:{code:'conflict',message:'changed'}},{status:409});
  await assert.rejects(api.clientGet('/x'), e => e instanceof api.ApiRequestError && e.status === 409 && e.code === 'conflict');
  globalThis.fetch = async () => new Response('<h1>Bad gateway</h1>',{status:502});
  await assert.rejects(api.clientGet('/x'), e => e.status === 502 && !e.message.includes('<h1>'));
});
test('SSR retries unavailable upstreams, but preserves authorization and abort semantics', async t => {
  const original = globalThis.fetch, previous = process.env.SLORAY_API_INTERNAL_URLS;
  t.after(() => { globalThis.fetch = original; if (previous === undefined) delete process.env.SLORAY_API_INTERNAL_URLS; else process.env.SLORAY_API_INTERNAL_URLS = previous; });
  process.env.SLORAY_API_INTERNAL_URLS = 'http://a,http://b';
  const urls = []; globalThis.fetch = async url => { urls.push(url); return url.startsWith('http://a') ? new Response('',{status:503}) : Response.json({ok:true}); };
  assert.deepEqual(await api.serverGet('/site'),{ok:true}); assert.equal(urls.length,2);
  globalThis.fetch = async () => Response.json({error:{code:'forbidden',message:'forbidden'}},{status:403});
  await assert.rejects(api.serverGet('/admin/themes'), e => e.status===403);
  await assert.rejects(api.serverGet('/site',{method:'POST'}), /只支持读取/);
  const controller = new AbortController(); controller.abort();
  globalThis.fetch = async () => { throw controller.signal.reason; };
  await assert.rejects(api.serverGet('/site',{signal:controller.signal}), {name:'AbortError'});
});
