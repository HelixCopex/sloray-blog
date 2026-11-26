import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import ts from 'typescript';

const source = await fs.readFile(new URL('../src/lib/media-upload-batch.ts', import.meta.url), 'utf8');
const code = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } }).outputText;
const { transferRenditions } = await import('data:text/javascript;base64,' + Buffer.from(code).toString('base64'));

test('individual rendition failure leaves both transfer lanes available', async () => {
  let active = 0, peak = 0;
  const sent = [];
  const failures = await transferRenditions([0, 1, 2, 3], new AbortController().signal, async number => {
    peak = Math.max(++active, peak);
    await Promise.resolve();
    active--;
    if (number === 1) throw new Error('transfer failed');
    sent.push(number);
  });
  assert.deepEqual(sent, [0, 2, 3]);
  assert.equal(peak, 2);
  assert.deepEqual(failures.map(({ index, error }) => [index, error.message]), [[1, 'transfer failed']]);
});

test('cancelling an upload prevents dispatch of queued renditions', async () => {
  const sent = [];
  const controller = new AbortController();
  await assert.rejects(transferRenditions([0, 1, 2, 3], controller.signal, async number => {
    sent.push(number);
    await Promise.resolve();
    controller.abort();
  }), { name: 'AbortError' });
  assert.deepEqual(sent, [0, 1]);
});
