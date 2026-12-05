import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// Emits the standalone PageBlock::Embed transpile worker as its own SSR chunk.
// It shares `src/lib/page-embed.ts` with the Astro preview, so CSP, nonces and
// sandbox markup stay identical. This integration is intentionally separate
// from `render-worker.mjs`: it must not change the persisted Markdown artifact
// fingerprint (`render-worker.version` / `render-reader.format`). The embed
// worker's protocol is a plain integer (see `src/lib/embed-worker.ts`), so it
// emits no fingerprint asset.
const root = dirname(dirname(fileURLToPath(import.meta.url)));
const entry = resolve(root, 'src/lib/embed-worker.ts');

export function embedWorker() {
  return {
    name: 'sloray:embed-worker',
    hooks: {
      'astro:build:setup'({ target, updateConfig }) {
        if (target !== 'server') return;
        updateConfig({ plugins: [{
          name: 'sloray:bundle-embed-worker',
          applyToEnvironment(env) { return env.name === 'ssr'; },
          buildStart() { this.emitFile({ type: 'chunk', id: entry, fileName: 'embed-worker.mjs' }); },
        }] });
      },
    },
  };
}
