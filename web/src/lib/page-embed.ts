// This module is server-only. Author code is compiled to text and runs only in the iframe.
import { randomBytes } from 'node:crypto';
// Vendored under web/public/licenses so the native compiler and this reference
// implementation emit byte-identical licence links without a build hash.
const compilerLicense = '/licenses/typescript.txt';
const compilerNotices = '/licenses/typescript-third-party.txt';

interface EmbedSource { html: string; css: string; ts: string }

// Keys are the actual source, so editing an already-published block takes effect
// immediately. Bound retained string data using two bytes per UTF-16 code unit.
const compilations = new Map<string, { output: string; failed: boolean; bytes: number }>();
const maxCacheBytes = 4 * 1024 * 1024;
let cachedBytes = 0;

async function compileScript(source: string) {
  const ts = await import('typescript');
  const cached = compilations.get(source);
  if (cached) {
    if (cached.failed) throw new Error(cached.output);
    return cached.output;
  }
  const result = ts.transpileModule(source, {
    fileName: 'page-block.ts', reportDiagnostics: true,
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext },
  });
  const error = result.diagnostics?.find(diagnostic => diagnostic.category === ts.DiagnosticCategory.Error);
  let output = result.outputText;
  if (error) {
    const position = error.file && error.start !== undefined && error.file.getLineAndCharacterOfPosition(error.start);
    const where = position ? `（第 ${position.line + 1} 行，第 ${position.character + 1} 列）` : '';
    output = `TypeScript 语法错误${where}：${ts.flattenDiagnosticMessageText(error.messageText, ' ')}`;
  }
  const bytes = 2 * (source.length + output.length);
  if (bytes <= maxCacheBytes) {
    for (const [key, entry] of compilations) {
      if (compilations.size < 64 && cachedBytes + bytes <= maxCacheBytes) break;
      compilations.delete(key);
      cachedBytes -= entry.bytes;
    }
    compilations.set(source, { output, failed: Boolean(error), bytes });
    cachedBytes += bytes;
  }
  if (error) throw new Error(output);
  return output;
}

export async function pageEmbedDocument({ html, css, ts }: EmbedSource): Promise<string> {
  const nonce = randomBytes(16).toString('base64');
  const script = ts.trim() ? await compileScript(ts) : '';
  const scriptTag = script && `<script type="module" nonce="${nonce}" src="data:text/javascript;base64,${Buffer.from(script).toString('base64')}"></script>`;
  // CSS and script data URLs retain literal closing tags in strings without ending their elements.
  const styles = ':root{color-scheme:light dark}body{font:1rem/1.5 system-ui,sans-serif;overflow-wrap:anywhere}img,video{max-width:100%;height:auto}\n' + css;
  const policy = `default-src 'none'; script-src 'nonce-${nonce}'; style-src 'unsafe-inline' data:; img-src data: https:; font-src data: https:; media-src data: https:; base-uri 'none'; form-action 'none'`;
  return `<!doctype html><html lang="zh-CN"><head>
    <meta charset="utf-8">
    <meta http-equiv="Content-Security-Policy" content="${policy}">
    <meta name="referrer" content="no-referrer">
    <meta name="viewport" content="width=device-width,initial-scale=1">
    <link rel="license" href="${compilerLicense}">
    <link rel="license" href="${compilerNotices}">
    <link rel="stylesheet" href="data:text/css;base64,${Buffer.from(styles).toString('base64')}">
    </head><body>${html}${scriptTag}</body></html>`;
}
