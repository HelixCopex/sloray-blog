import { mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

/**
 * Build-only 404 shell artifact for the native Axum renderer.
 *
 * Renders the real `BaseLayout bare` + `NotFound` once at build time, replaces
 * the runtime-varying values with one-time ASCII slots, and moves the result
 * from the publicly served `dist/client` tree to `dist/server/native-shell/404.html`.
 *
 * Slots are case-sensitive and appear exactly once. The Rust renderer owns the
 * final values (page title, description, canonical/favicon URLs, RSS title,
 * theme CSS, custom CSS, body `data-post-style`) and the 404 status.
 */

const ROUTE = '/__sloray-native-shell/404';
const CLIENT_TREE = './__sloray-native-shell/';

export const SLOTS = Object.freeze({
  title: '__SLORAY_404_TITLE__',
  description: '__SLORAY_404_DESCRIPTION__',
  canonical: '__SLORAY_404_CANONICAL__',
  favicon: '__SLORAY_404_FAVICON__',
  rssTitle: '__SLORAY_404_RSS_TITLE__',
  baseCss: '__SLORAY_404_BASE_CSS__',
  customCss: '__SLORAY_404_CUSTOM_CSS__',
  postStyle: '__SLORAY_404_POST_STYLE__',
});

async function exists(url) {
  try {
    await stat(url);
    return true;
  } catch {
    return false;
  }
}

function replaceExactlyOnce(input, pattern, replacement, label) {
  const global = new RegExp(pattern.source, pattern.flags.includes('g') ? pattern.flags : `${pattern.flags}g`);
  const count = [...input.matchAll(global)].length;
  if (count !== 1) {
    throw new Error(`native-shell: expected exactly one ${label}, found ${count}`);
  }
  return input.replace(pattern, replacement);
}

/** Swap runtime values in the rendered shell for their slots. Fails loud. */
export function toSlots(html) {
  let out = html;

  // Whole document title (title slot means the complete <title> content).
  out = replaceExactlyOnce(out, /<title>[\s\S]*?<\/title>/, `<title>${SLOTS.title}</title>`, '<title> content');
  out = replaceExactlyOnce(
    out,
    /<meta name="description" content="[^"]*">/,
    `<meta name="description" content="${SLOTS.description}">`,
    'description meta',
  );
  out = replaceExactlyOnce(
    out,
    /<link rel="canonical" href="[^"]*">/,
    `<link rel="canonical" href="${SLOTS.canonical}">`,
    'canonical link',
  );
  out = replaceExactlyOnce(
    out,
    /<link rel="icon" href="[^"]*">/,
    `<link rel="icon" href="${SLOTS.favicon}">`,
    'favicon link',
  );
  out = replaceExactlyOnce(
    out,
    /(<link rel="alternate"[^>]*\stitle=")[^"]*(")/,
    `$1${SLOTS.rssTitle}$2`,
    'RSS alternate title',
  );
  out = replaceExactlyOnce(
    out,
    /data-post-style="[^"]*"/,
    `data-post-style="${SLOTS.postStyle}"`,
    'body data-post-style',
  );

  // BaseLayout emits exactly two inline <style> blocks: theme tokens then the
  // admin custom CSS (empty for the default theme).
  let base = 0;
  let custom = 0;
  out = out.replace(/<style>([\s\S]*?)<\/style>/g, (match, css) => {
    if (css.includes('--primary:') && css.includes('--content-width:')) {
      base += 1;
      return `<style>${SLOTS.baseCss}</style>`;
    }
    if (css.trim() === '') {
      custom += 1;
      return `<style>${SLOTS.customCss}</style>`;
    }
    return match;
  });
  if (base !== 1) throw new Error(`native-shell: expected one base theme <style>, found ${base}`);
  if (custom !== 1) throw new Error(`native-shell: expected one custom <style>, found ${custom}`);

  for (const [name, slot] of Object.entries(SLOTS)) {
    if (!out.includes(slot)) throw new Error(`native-shell: slot ${name} (${slot}) missing from artifact`);
  }
  return out;
}

export function nativeShell() {
  let injected = false;
  return {
    name: 'sloray:native-shell',
    hooks: {
      'astro:config:setup': ({ command, injectRoute }) => {
        // Build only: never expose the compiler route in dev or preview.
        if (command !== 'build') return;
        injectRoute({ pattern: ROUTE, entrypoint: './src/native-shell/404.astro', prerender: true });
        injected = true;
      },
      'astro:build:done': async ({ dir, logger }) => {
        if (!injected) return;
        const clientTree = new URL(CLIENT_TREE, dir);
        const candidates = [
          new URL(`${CLIENT_TREE}404/index.html`, dir), // build.format: directory
          new URL(`${CLIENT_TREE}404.html`, dir), // build.format: file
        ];
        let source;
        for (const candidate of candidates) {
          if (await exists(candidate)) {
            source = candidate;
            break;
          }
        }
        if (!source) {
          throw new Error('native-shell: prerendered 404 shell missing from client output');
        }
        const html = toSlots(await readFile(source, 'utf8'));
        // dist/client/... -> dist/server/native-shell/404.html
        const target = new URL('../server/native-shell/404.html', dir);
        await mkdir(new URL('.', target), { recursive: true });
        await writeFile(target, html, 'utf8');
        // Remove the compiler route from the served client tree entirely.
        await rm(clientTree, { recursive: true, force: true });
        if (await exists(clientTree)) {
          throw new Error('native-shell: compiler route still present under dist/client');
        }
        logger?.info?.(`native-shell: wrote ${fileURLToPath(target)}`);
      },
    },
  };
}
