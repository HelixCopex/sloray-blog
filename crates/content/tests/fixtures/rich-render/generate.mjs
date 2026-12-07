// Regenerate <name>.expected.json from the Node oracle. Run from this directory:
//   node generate.mjs /path/to/web/dist/server/render-worker.mjs [fixture-name ...]
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { readFile, readdir, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const worker = process.argv[2] ?? join(here, '../../../../../web/dist/server/render-worker.mjs');
const child = spawn(process.execPath, [worker, '--worker'], { stdio: ['pipe', 'pipe', 'inherit'] });
const frames = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
async function reply() {
  const { value, done } = await frames.next();
  if (done) throw new Error('worker exited');
  return JSON.parse(value);
}
const ready = await reply();
if (!ready.ready) throw new Error('bad handshake');
const selected = process.argv.slice(3);
const jobs = selected.length ? selected.map((name) => `${name}.job.json`)
  : (await readdir(here)).filter((name) => name.endsWith('.job.json')).sort();
for (const file of jobs) {
  const job = JSON.parse(await readFile(join(here, file), 'utf8'));
  child.stdin.write(JSON.stringify(job) + '\n');
  const response = await reply();
  await writeFile(join(here, file.replace('.job.json', '.expected.json')), JSON.stringify(response) + '\n');
  console.log('wrote', file.replace('.job.json', '.expected.json'));
}
child.stdin.end();
