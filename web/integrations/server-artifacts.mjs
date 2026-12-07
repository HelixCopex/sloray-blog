import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { dirname, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'vite';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const render = resolve(root, 'src/lib/artifact-worker.ts');
const embed = resolve(root, 'src/lib/embed-worker.ts');
const unusedMdx = '\0sloray:unused-mdx-processor';

// Bundle two private, stdin/stdout-only Node programs without an Astro adapter.
export function serverArtifacts() {
  // Production packages built by a native renderer do not ship these workers.
  // Keep them by default so the build-time reference/parity tests still have
  // their oracle; the release builder sets SLORAY_REFERENCE_ARTIFACTS=0 once
  // `sloray render-worker --print-version` proves the native path is present.
  const reference = process.env.SLORAY_REFERENCE_ARTIFACTS !== '0';
  return {
    name: 'sloray:server-artifacts',
    hooks: {
      'astro:build:done': async ({ dir }) => {
        if (!reference) return;
        await build({
          root,
          configFile: false,
          publicDir: false,
          ssr: { noExternal: true },
          build: {
            ssr: true,
            target: 'node22',
            outDir: fileURLToPath(new URL('server/', dir)),
            emptyOutDir: false,
            rolldownOptions: {
              input: { 'render-worker': render, 'embed-worker': embed },
              output: { entryFileNames: '[name].mjs', chunkFileNames: 'chunks/[name]-[hash].mjs' },
            },
          },
          plugins: [stubUnusedMdx(), renderFingerprint()],
        });
      },
    },
  };
}

function stubUnusedMdx() {
  return {
    name: 'sloray:stub-unused-mdx-processor',
    enforce: 'pre',
    resolveId(source, importer) {
      if (source === '#mdx-processor' && importer?.replaceAll('\\', '/').includes('/@astrojs/markdown-remark/')) return unusedMdx;
    },
    load(id) {
      if (id === unusedMdx) return 'export function createUnifiedMdxProcessor() { throw new Error("MDX compilation is disabled."); }';
    },
  };
}

function renderFingerprint() {
  return {
    name: 'sloray:render-worker-fingerprint',
    async generateBundle() {
      const modules = new Set();
      const visit = id => {
        if (modules.has(id) || !id.startsWith(resolve(root, 'src') + '/')) return;
        modules.add(id);
        for (const imported of this.getModuleInfo(id)?.importedIds ?? []) visit(imported);
      };
      visit(render);
      const hash = createHash('sha256');
      // The renderer's source, bundle configuration and resolved dependencies
      // are versioned together. The user-facing page templates are independent.
      for (const file of [...modules, resolve(root, 'pnpm-lock.yaml'), fileURLToPath(import.meta.url)].sort()) {
        hash.update(relative(root, file)).update('\0').update(await readFile(file)).update('\0');
      }
      this.emitFile({ type: 'asset', fileName: 'render-reader.format', source: '1\n' });
      this.emitFile({ type: 'asset', fileName: 'render-worker.version', source: hash.digest('hex') + '\n' });
    },
  };
}
