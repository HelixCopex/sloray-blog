import { once } from 'node:events';
import { readFile } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { compileArtifact } from './artifact-compiler';

async function run() {
  const version = (await readFile(new URL(/* @vite-ignore */ './render-worker.version', import.meta.url), 'utf8')).trim();
  if (!/^[0-9a-f]{64}$/.test(version)) throw new Error('Invalid renderer fingerprint');
  const write = async (line: string) => {
    if (!process.stdout.write(line + '\n')) await once(process.stdout, 'drain');
  };
  await write(JSON.stringify({ ready: true, renderer_version: version }));
  const input = createInterface({ input: process.stdin, crlfDelay: Infinity, terminal: false });
  for await (const line of input) {
    try {
      if (Buffer.byteLength(line) >= 32 * 1024 * 1024) throw new Error('Oversized request');
      const output = JSON.stringify(await compileArtifact(JSON.parse(line), version));
      if (Buffer.byteLength(output) >= 32 * 1024 * 1024) throw new Error('Oversized response');
      await write(output);
    } catch {
      await write('{"error":"render_failed"}');
    }
  }
}
if (process.argv.includes('--worker')) run().catch(() => { process.exitCode = 1; });
