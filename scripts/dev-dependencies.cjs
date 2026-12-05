// A scripts-only edit must not invalidate an otherwise current installation.
const { readFileSync } = require('node:fs');
const { isDeepStrictEqual } = require('node:util');
try {
  const read = (path) => JSON.parse(readFileSync(path, 'utf8'));
  const source = read('web/package.json');
  const installed = read('web/node_modules/.pnpm-workspace-state-v1.json')
    .validation?.manifestFiles?.['.']?.fields;
  const fields = ['name', 'dependencies', 'devDependencies', 'optionalDependencies',
    'peerDependencies', 'peerDependenciesMeta', 'dependenciesMeta', 'engines', 'pnpm'];
  process.exitCode = installed && fields.every((key) => isDeepStrictEqual(source[key], installed[key])) ? 0 : 1;
} catch {
  process.exitCode = 1; // Unknown pnpm layout: fall back to frozen install.
}
