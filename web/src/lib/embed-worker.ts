// Standalone Node worker for PageBlock::Embed, comment preview and editor preview.
// It only *transpiles* author TypeScript to text via the shared `pageEmbedDocument`,
// renders comment source through the closed `commentMarkdown` whitelist, and runs
// the existing trusted markdown renderer (`renderEditorPreview`). It never executes
// authored code and never fetches a URL. The browser executes the embed result inside
// the sandboxed, unique-origin iframe (ADR-0066).
//
// Wire protocol (line-delimited JSON over stdin/stdout, one request at a time):
//   start:   {"ready":true,"protocol":1}
//   embed:   {"html":string,"css":string,"ts":string}     (no discriminator)
//     ok:      {"srcdoc":string}                    // fresh nonce per call
//     compile: {"error":"compile","message":string} // deterministic TS diagnostic
//   comment: {"kind":"comment_preview","sources":string[]}
//     ok:      {"comments":string[]}                // one closed-rendered fragment each
//   editor:  {"kind":"editor_preview","markdown":string}
//     ok:      {"preview":{"html":string,"images":ContentImage[],"character_count":number}}
//   invalid: {"error":"invalid"}                    // bad frame / wrong types / over limit
//   other:   {"error":"render_failed"}
// The protocol version is an integer, not a content fingerprint: unlike the
// persisted Markdown artifacts, this output is request-time only, so there is
// no cache or reader format that must be invalidated.
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { commentMarkdown } from './comment-markdown';
import { needsImageThumbnail } from './markdown-images';
import { pageEmbedDocument } from './page-embed';
import { renderEditorPreview } from './render-markdown';

export const EMBED_PROTOCOL = 1;
// Strict semantic limit: html + css + ts (embed) or the sum of comment sources
// must not exceed this many bytes.
export const MAX_INPUT_BYTES = 512_000;
// At most this many comment sources per comment_preview request.
export const MAX_COMMENT_SOURCES = 20;
// Editor previews may exceed the stored body cap, but still need a bound; this
// mirrors the existing /admin/preview request read cap (2.1M, i.e. >= 2 MiB).
export const MAX_EDITOR_MARKDOWN_BYTES = 2_100_000;
// Transport guards. JSON escaping can inflate the encoded body, so the frame
// cap is deliberately larger than the semantic limit.
const MAX_FRAME_BYTES = 8 * 1024 * 1024;
const MAX_RESPONSE_BYTES = 8 * 1024 * 1024;

class InvalidRequest extends Error {}

type ParsedRequest =
  | { kind: 'embed'; html: string; css: string; ts: string }
  | { kind: 'comment_preview'; sources: string[] }
  | { kind: 'editor_preview'; markdown: string };

function parseRequest(line: string): ParsedRequest {
  let value: unknown;
  try {
    value = JSON.parse(line);
  } catch {
    throw new InvalidRequest();
  }
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new InvalidRequest();
  const record = value as Record<string, unknown>;
  if (record.kind === 'comment_preview') {
    const { sources } = record;
    if (!Array.isArray(sources) || sources.length > MAX_COMMENT_SOURCES) throw new InvalidRequest();
    let bytes = 0;
    for (const source of sources) {
      if (typeof source !== 'string') throw new InvalidRequest();
      bytes += Buffer.byteLength(source);
      if (bytes > MAX_INPUT_BYTES) throw new InvalidRequest();
    }
    return { kind: 'comment_preview', sources };
  }
  if (record.kind === 'editor_preview') {
    const { markdown } = record;
    if (typeof markdown !== 'string' || Buffer.byteLength(markdown) > MAX_EDITOR_MARKDOWN_BYTES) {
      throw new InvalidRequest();
    }
    return { kind: 'editor_preview', markdown };
  }
  // Existing embed request: {"html","css","ts"}. Any other value of `kind`
  // falls through to this same validation, preserving the previous contract.
  const { html, css, ts } = record;
  if (typeof html !== 'string' || typeof css !== 'string' || typeof ts !== 'string') {
    throw new InvalidRequest();
  }
  const bytes = Buffer.byteLength(html) + Buffer.byteLength(css) + Buffer.byteLength(ts);
  if (bytes > MAX_INPUT_BYTES) throw new InvalidRequest();
  return { kind: 'embed', html, css, ts };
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
      const request = parseRequest(line);
      if (request.kind === 'comment_preview') {
        // Closed whitelist renderer; pure text->HTML, executes nothing.
        const comments = request.sources.map(source => commentMarkdown(source));
        reply = JSON.stringify({ comments });
        if (Buffer.byteLength(reply) > MAX_RESPONSE_BYTES) reply = JSON.stringify({ error: 'render_failed' });
      } else if (request.kind === 'editor_preview') {
        let preview: { html: string; images: unknown[]; character_count: number };
        try {
          // Existing trusted renderer; same clean/sanitize pipeline as the editor.
          const result = await renderEditorPreview(request.markdown);
          preview = {
            html: result.code,
            images: result.images.filter(needsImageThumbnail),
            character_count: result.characterCount ?? 0,
          };
        } catch {
          reply = JSON.stringify({ error: 'render_failed' });
          await write(reply);
          continue;
        }
        reply = JSON.stringify({ preview });
        if (Buffer.byteLength(reply) > MAX_RESPONSE_BYTES) reply = JSON.stringify({ error: 'render_failed' });
      } else {
        let srcdoc: string;
        try {
          // transpile-only: returns an HTML document string, executes nothing.
          srcdoc = await pageEmbedDocument({ html: request.html, css: request.css, ts: request.ts });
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
      }
    } catch (error) {
      reply = JSON.stringify({ error: error instanceof InvalidRequest ? 'invalid' : 'render_failed' });
    }
    await write(reply);
  }
}

if (process.argv.includes('--worker')) run().catch(() => { process.exitCode = 1; });
