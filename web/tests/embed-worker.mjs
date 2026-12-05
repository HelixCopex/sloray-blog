// Focused protocol test for the standalone PageBlock::Embed transpile worker.
// Run against a production build: `node tests/embed-worker.mjs`.
// The worker only transpiles author TypeScript to text and wraps it in a
// sandboxed iframe document; these checks assert exactly that contract using
// benign inputs (no exploit payloads).
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const bundle = fileURLToPath(new URL('../dist/server/embed-worker.mjs', import.meta.url));
const child = spawn(process.execPath, [bundle, '--worker'], { stdio: ['pipe', 'pipe', 'inherit'] });
const frames = createInterface({ input: child.stdout })[Symbol.asyncIterator]();

async function reply() {
  const { value, done } = await frames.next();
  assert.equal(done, false, 'embed worker exited before responding');
  return JSON.parse(value);
}
async function ask(payload) {
  child.stdin.write((typeof payload === 'string' ? payload : JSON.stringify(payload)) + '\n');
  return reply();
}
function decodeDataUrl(url) {
  return Buffer.from(url.slice(url.indexOf(',') + 1), 'base64').toString('utf8');
}

assert.deepEqual(await reply(), { ready: true, protocol: 1 });
console.log('PASS handshake {ready:true,protocol:1}');

const ts = 'const value: number = 1;\nconsole.log(value);';
const ok = await ask({ html: '<output></output>', css: 'output{color:teal}', ts });
assert.ok(typeof ok.srcdoc === 'string', JSON.stringify(ok));
const doc = ok.srcdoc;
assert.match(doc, /^<!doctype html>/i);
assert.match(doc, /default-src 'none'/);
const csp = doc.match(/script-src 'nonce-([^']+)'/);
assert.ok(csp, 'CSP carries a script nonce');
const script = doc.match(/<script type="module" nonce="([^"]+)" src="data:text\/javascript;base64,([^"]+)"><\/script>/);
assert.ok(script, 'module script is an inlined base64 data URL');
assert.equal(script[1], csp[1], 'CSP nonce matches the script nonce');
const compiled = decodeDataUrl(script[2]);
assert.match(compiled, /const value = 1/);
assert.doesNotMatch(compiled, /: number/, 'TypeScript annotation was stripped');
assert.match(doc, /<output><\/output>/);
const cssUrl = doc.match(/href="(data:text\/css;base64,[^"]+)"/);
assert.ok(cssUrl, 'stylesheet is an inlined base64 data URL');
assert.match(decodeDataUrl(cssUrl[1]), /output\{color:teal\}/);
assert.equal((doc.match(/rel="license"/g) ?? []).length, 2, 'both compiler license links are present');
for (const href of doc.matchAll(/rel="license" href="([^"]*)"/g)) {
  assert.match(href[1], /^\//, 'license href is a same-site path');
  assert.doesNotMatch(href[1], /^https?:/, 'license href is not an external URL');
}
assert.doesNotMatch(doc, /https?:\/\//, 'no external URL is embedded or fetched');
console.log('PASS transpile-only srcdoc: CSP nonce, base64 script/css, licenses, stripped annotations, no external URLs');

// Empty TypeScript is valid: markup renders, no module script, nonce stays.
const plain = await ask({ html: '<p>hi</p>', css: '', ts: '' });
assert.ok(typeof plain.srcdoc === 'string', JSON.stringify(plain));
assert.match(plain.srcdoc, /<p>hi<\/p>/);
assert.doesNotMatch(plain.srcdoc, /<script type="module"/, 'no module script for empty TS');
assert.match(plain.srcdoc, /script-src 'nonce-/);
console.log('PASS empty TypeScript renders markup without a module script');

// Deterministic TypeScript diagnostic -> compile error; worker stays alive.
const bad = await ask({ html: '', css: '', ts: 'const value: = ;' });
assert.equal(bad.error, 'compile', JSON.stringify(bad));
assert.match(String(bad.message), /TypeScript 语法错误/);
console.log('PASS syntax error classified as compile with a diagnostic message');

// Strict limits and bad frames, then confirm the worker is still responsive.
assert.deepEqual(await ask({ html: 'a'.repeat(512001), css: '', ts: '' }), { error: 'invalid' });
assert.deepEqual(await ask({ html: 1, css: '', ts: '' }), { error: 'invalid' });
assert.deepEqual(await ask('not json'), { error: 'invalid' });
const after = await ask({ html: '<i>x</i>', css: '', ts: '' });
assert.ok(typeof after.srcdoc === 'string', 'worker still responds after rejected frames');
console.log('PASS rejects >512 KB sum, non-string fields and malformed frames, then stays alive');

child.stdin.end();
const [code] = await once(child, 'exit');
assert.equal(code, 0, 'worker exited cleanly');
console.log('PASS embed worker protocol');
