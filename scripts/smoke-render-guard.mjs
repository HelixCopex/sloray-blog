// Test-only tripwire on the standalone module loader. The on-disk release stays unchanged.
import { registerHooks } from 'node:module';
import { appendFileSync } from 'node:fs';

const observed = process.env.SLORAY_TEST_RENDER_EVENTS;
appendFileSync(observed, "guard installed\n");
registerHooks({ load(url, context, next) {
  const loaded = next(url, context);
  if (!url.includes('/dist/server/chunks/') || !url.endsWith('.mjs')) return loaded;
  const source = Buffer.from(loaded.source).toString();
  // Stop at function entry, including asynchronous functions with default object arguments.
  const updated = source.replace(/(function (renderArticle|commentMarkdown)\([^\n]*\) \{)/g,
    (_, declaration, name) => {
      appendFileSync(observed, 'armed ' + name + '\n');
      return declaration + 'throw new Error("unexpected public render: '+name+'");';
    });
  return updated === source ? loaded : {...loaded, source: updated};
}});
const fetchOriginal = globalThis.fetch;
globalThis.fetch = function(input, init) {
  if (String(input).endsWith('/render-artifacts/read')) {
    appendFileSync(observed, JSON.stringify(JSON.parse(init.body).keys) + '\n');
  }
  return fetchOriginal(input, init);
};
