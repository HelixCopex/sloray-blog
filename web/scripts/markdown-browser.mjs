import assert from 'node:assert/strict';

async function checkDiagram(host) {
  await host.scrollIntoViewIfNeeded();
  await host.locator('details:not([open])').waitFor({ state: 'attached' });
  const frame = host.locator('iframe');
  assert.equal(await frame.getAttribute('sandbox'), 'allow-scripts');
  const svg = frame.contentFrame().locator('svg').first();
  await svg.waitFor();
  assert.equal(await host.getAttribute('data-state'), 'ready');
  return svg;
}

export async function testRichMarkdown(page, origin, audit) {
  // This is the article from docs/markdown-sample.md, served from a temporary database.
  const sampleUrl = origin + '/posts/markdown-sample';
  await page.goto(sampleUrl);
  const prose = page.locator('.reading-page .prose');
  assert.equal(await prose.locator('blockquote blockquote').count(), 1);
  assert.ok(await prose.locator('p math msub').count() > 0);
  const equations = prose.locator('math[display="block"]');
  assert.equal(await equations.count(), 2);
  for (const equation of await equations.all()) {
    assert.ok(await equation.locator('mfrac').count() > 0);
    assert.ok((await equation.locator('annotation[encoding="application/x-tex"]').textContent()).includes('\\sum'));
  }
  for (const kind of ['note', 'tip', 'important', 'warning', 'caution']) {
    assert.equal(await prose.locator('.markdown-alert-' + kind).count(), 1);
  }
  const diagrams = prose.locator('mermaid-diagram');
  assert.equal(await diagrams.count(), 2);
  const tocLink = await page.locator('reading-toc[data-ready=true] nav a').first().elementHandle();
  for (const diagram of await diagrams.all()) {
    const svg = await checkDiagram(diagram);
    assert.ok(await svg.locator(':scope > title').textContent());
    assert.ok(await svg.locator(':scope > desc').textContent());
  }
  assert.ok(await tocLink.evaluate(link => link.isConnected), 'drawing a diagram replaced the TOC links');
  await tocLink.dispose();
  await audit();

  const viewport = page.viewportSize();
  await page.setViewportSize({ width: 320, height: 800 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await checkDiagram(diagrams.first());
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await audit();
  await page.setViewportSize(viewport);
  await page.emulateMedia({ colorScheme: 'light' });

  // A live preview replaces its HTML after each edit. New diagrams must also connect.
  const editor = await page.context().newPage();
  try {
    await editor.goto(origin + '/admin/posts/new');
    await editor.locator('#editor[data-bound=true]').waitFor();
    await editor.locator('#body').fill('观测距离 $d_1$。\n\n$$\n\\frac{1}{3}\n$$\n\n> [!WARNING]\n> 雨天暂停观测。\n\n```mermaid\nflowchart LR\n  A --> B\n```');
    const preview = editor.locator('[data-markdown-preview]');
    await preview.locator('.markdown-alert-warning').waitFor();
    assert.equal(await preview.locator('p math msub').count(), 1);
    assert.equal(await preview.locator('math[display="block"] mfrac').count(), 1);
    await checkDiagram(preview.locator('mermaid-diagram'));
    await editor.locator('#body').fill('```mermaid\nunknownDiagram\n```');
    const source = preview.locator('mermaid-diagram[data-state="error"] details[open] code');
    await source.waitFor();
    assert.equal((await source.textContent()).trim(), 'unknownDiagram');
  } finally {
    await editor.close();
  }

  const fallback = await page.context().browser().newContext({ javaScriptEnabled: false });
  try {
    const reader = await fallback.newPage();
    await reader.goto(sampleUrl);
    assert.equal(await reader.locator('.prose mermaid-diagram details[open] pre code').count(), 2);
    assert.equal(await reader.locator('.prose .markdown-alert').count(), 5);
    assert.equal(await reader.locator('.prose math[display="block"]').count(), 2);
  } finally {
    await fallback.close();
  }
  console.log('PASS 样稿 GitHub 提示、嵌套引用、两种 Mermaid 图、LaTeX 行内及独立公式、移动深色布局、实时编辑预览及无 JS 阅读');
}
