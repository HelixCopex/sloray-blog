// Standalone Node worker for PageBlock::Embed. It only *transpiles* author
// TypeScript to text via the shared `pageEmbedDocument`; it never executes the
// authored module and never fetches a URL. The browser executes the result
// inside the sandboxed, unique-origin iframe (see ADR-0066).
//
// Wire protocol (line-delimited JSON over stdin/stdout, one request at a time):
//   start:   {"ready":true,"protocol":1}
//   request: {"html":string,"css":string,"ts":string}
//   ok:      {"srcdoc":string}                    // fresh nonce per call
//   compile: {"error":"compile","message":string} // deterministic TS diagnostic
//   invalid: {"error":"invalid"}                  // bad frame / wrong types / >512 KB
//   other:   {"error":"render_failed"}
// The protocol version is an integer, not a content fingerprint: unlike the
// persisted Markdown artifacts, embed output is request-time only, so there is
// no cache or reader format that must be invalidated.
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { pageEmbedDocument } from './page-embed';

export const EMBED_PROTOCOL = 1;
// Strict semantic limit: html + css + ts must not exceed this many bytes.
export const MAX_INPUT_BYTES = 512_000;
// Transport guards. JSON escaping can inflate the encoded body, so the frame
// cap is deliberately larger than the semantic limit.
const MAX_FRAME_BYTES = 8 * 1024 * 1024;
const MAX_RESPONSE_BYTES = 8 * 1024 * 1024;

class InvalidRequest extends Error {}

function parseRequest(line: string): { html: string; css: string; ts: string } {
  let value: unknown;
  try {
    value = JSON.parse(line);
  } catch {
    throw new InvalidRequest();
  }
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new InvalidRequest();
  const { html, css, ts } = value as Record<string, unknown>;
  if (typeof html !== 'string' || typeof css !== 'string' || typeof ts !== 'string') {
    throw new InvalidRequest();
  }
  const bytes = Buffer.byteLength(html) + Buffer.byteLength(css) + Buffer.byteLength(ts);
  if (bytes > MAX_INPUT_BYTES) throw new InvalidRequest();
  return { html, css, ts };
}

async function run() {
  const write = async (line: string) => {
    if (!process.stdout.write(line + '\n')) await once(process.stdout, 'drain');
  };
  await write(JSON.stringify({ ready: true, protocol: EMBED_PROTOCOL }));
  const input = createInterface({ input: process.stdin, crlfDelay: Infinity, terminal: false });
  for await (const line of input) {
    let reply: string;
    try {
      if (Buffer.byteLength(line) >= MAX_FRAME_BYTES) throw new InvalidRequest();
      const { html, css, ts } = parseRequest(line);
      let srcdoc: string;
      try {
        // transpile-only: returns an HTML document string, executes nothing.
        srcdoc = await pageEmbedDocument({ html, css, ts });
      } catch (error) {
        reply = JSON.stringify({
          error: 'compile',
          message: error instanceof Error ? error.message : 'TypeScript 语法错误',
        });
        await write(reply);
        continue;
      }
      reply = Buffer.byteLength(srcdoc) <= MAX_RESPONSE_BYTES
        ? JSON.stringify({ srcdoc })
        : JSON.stringify({ error: 'render_failed' });
    } catch (error) {
      reply = JSON.stringify({ error: error instanceof InvalidRequest ? 'invalid' : 'render_failed' });
    }
    await write(reply);
  }
}

if (process.argv.includes('--worker')) run().catch(() => { process.exitCode = 1; });
