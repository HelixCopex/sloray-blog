// Regenerate <name>.preview.json from the editor-preview oracle. Run:
//   node generate-preview.mjs /path/to/web/dist/server/chunks/render-markdown-*.mjs
import { readFile, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const chunk = process.argv[2];
if (!chunk) throw new Error('usage: node generate-preview.mjs <render-markdown chunk>');
const { n: renderEditorPreview } = await import(pathToFileURL(chunk).href);
for (const name of ['article-sample', 'post-0']) {
  const source = await readFile(join(here, `${name}.md`), 'utf8');
  const rendered = await renderEditorPreview(source);
  const body = {
    code: rendered.code,
    headings: rendered.headings,
    images: rendered.images,
    character_count: rendered.characterCount,
  };
  await writeFile(join(here, `${name}.preview.json`), JSON.stringify(body) + '\n');
  console.log('wrote', `${name}.preview.json`);
}
