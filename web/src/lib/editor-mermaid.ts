import { clientGet, type Session } from './api';
import { createMermaidEngine, mermaidColors, type MermaidResult } from './mermaid-engine';
import type { MermaidMeasurement } from './markdown-mermaid';

interface Size { width: number; height: number }

async function measure(sources: Set<string>, preview: HTMLElement) {
  const sizes = new Map<string, Size>();
  for (const diagram of preview.querySelectorAll('mermaid-diagram[data-state="ready"]')) {
    const source = diagram.querySelector('.mermaid-source code')?.textContent;
    const frame = diagram.querySelector('iframe');
    if (source && frame && sources.delete(source)) {
      sizes.set(source, { width: Number(frame.width), height: Number(frame.height) });
    }
  }
  if (!sources.size) return sizes;

  const colors = mermaidColors(preview);
  const holder = document.createElement('div');
  holder.style.cssText = 'position:fixed;visibility:hidden;pointer-events:none';
  holder.inert = true;
  document.body.append(holder);
  const signal = AbortSignal.timeout(8000);
  let receive: ((result: MermaidResult) => void) | undefined;
  const engine = createMermaidEngine(holder, signal, result => receive?.(result));
  try {
    const frame = await engine.ready;
    let request = 0;
    for (const source of sources) {
      signal.throwIfAborted();
      const id = ++request;
      const size = await new Promise<Size | undefined>(resolve => {
        const abort = () => resolve(undefined);
        signal.addEventListener('abort', abort, { once: true });
        receive = result => {
          if (result.request !== id) return;
          signal.removeEventListener('abort', abort);
          resolve(result.type === 'mermaid-ready' ? result : undefined);
        };
        frame.contentWindow?.postMessage({ type: 'draw-mermaid', source, colors, request: id }, '*');
      });
      if (size) sizes.set(source, size);
    }
  } catch { /* The editor can save diagrams even when their geometry is unavailable. */ }
  finally { engine.destroy(); holder.remove(); }
  return sizes;
}

export async function prepareMermaidMetadata(markdown: string, preview: HTMLElement) {
  let diagrams: MermaidMeasurement[];
  try {
    const session = await clientGet<Session>('/auth/session');
    const response = await fetch('/admin/preview', {
      method: 'POST', credentials: 'same-origin',
      headers: { 'content-type': 'application/json', 'x-csrf-token': session.csrf_token },
      body: JSON.stringify({ body_md: markdown, measure_diagrams: true }),
    });
    if (!response.ok) return { markdown, unresolved: true };
    diagrams = (await response.json()).diagrams;
    if (!diagrams) return { markdown, unresolved: true };
  } catch { return { markdown, unresolved: true }; }
  if (!diagrams.length) return { markdown, unresolved: false };
  const sizes = await measure(new Set(diagrams.map(diagram => diagram.source)), preview);
  let budget = 512_000 - new TextEncoder().encode(markdown).length;
  let unresolved = false;
  for (const { source, start, end, fingerprint } of diagrams.sort((a, b) => b.start - a.start)) {
    const size = sizes.get(source);
    const width = Math.ceil(size?.width ?? 0), height = Math.ceil(size?.height ?? 0);
    if (!(width > 0 && width < 1_000_000 && height > 0 && height < 1_000_000)) { unresolved = true; continue; }
    const attribute = ` placeholder=${width}x${height}:${fingerprint}`;
    const bytes = attribute.length - (end - start);
    if (bytes > budget) { unresolved = true; continue; }
    budget -= bytes;
    markdown = markdown.slice(0, start) + attribute + markdown.slice(end);
  }
  return { markdown, unresolved };
}
