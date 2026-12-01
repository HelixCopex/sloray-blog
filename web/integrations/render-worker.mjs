import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { dirname, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const entry = resolve(root, 'src/lib/artifact-worker.ts');

/** The worker shares the SSR compiler and its bundled Shiki grammars. */
export function renderWorker() {
  return {
    name: 'sloray:render-worker',
    hooks: {
      'astro:build:setup'({ target, updateConfig }) {
        if (target !== 'server') return;
        updateConfig({ plugins: [{
          name: 'sloray:bundle-render-worker',
          applyToEnvironment(env) { return env.name === 'ssr'; },
          buildStart() { this.emitFile({ type: 'chunk', id: entry, fileName: 'render-worker.mjs' }); },
          async generateBundle() {
            const modules = new Set();
            const visit = id => {
              if (modules.has(id) || !id.startsWith(resolve(root, 'src') + '/')) return;
              modules.add(id);
              const info = this.getModuleInfo(id);
              for (const imported of info?.importedIds ?? []) visit(imported);
            };
            visit(entry);
            const hash = createHash('sha256');
            // Hash local compiler inputs plus exact dependency versions; unrelated templates do not change the protocol.
            for (const file of [...modules, resolve(root, 'pnpm-lock.yaml'), fileURLToPath(import.meta.url)].sort()) {
              hash.update(relative(root, file)).update('\0').update(await readFile(file)).update('\0');
            }
            this.emitFile({ type: 'asset', fileName: 'render-reader.format', source: '1\n' });
            this.emitFile({ type: 'asset', fileName: 'render-worker.version', source: hash.digest('hex') + '\n' });
          },
        }] });
      },
    },
  };
}
