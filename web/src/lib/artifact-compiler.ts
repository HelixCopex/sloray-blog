import { createHash } from 'node:crypto';
import { commentMarkdown } from './comment-markdown';
import { readingBreak } from './markdown';
import { renderArticle } from './render-markdown';
import type { ArtifactBlock, ArtifactPart, MediaSlot, RenderArtifact } from './artifact-types';
import type { PageDesign } from './page-blocks';

interface Job {
  kind: RenderArtifact['kind'];
  source: { body_md: string; cover_media_id?: string | null; design?: PageDesign; body_format?: string };
  previous?: RenderArtifact | null;
}
const marker = new RegExp(`<!--${readingBreak}-->|<sloray-media-slot data-index="(\\d+)">[^<]*</sloray-media-slot>`, 'g');

function splitSlots(code: string, slots: MediaSlot[]): ArtifactPart[] {
  const parts: ArtifactPart[] = [];
  let start = 0;
  for (const match of code.matchAll(marker)) {
    if (match.index > start) parts.push(code.slice(start, match.index));
    if (match[1] === undefined) parts.push({ kind: 'section' });
    else {
      const slot = slots[Number(match[1])];
      if (!slot) throw new Error('Unknown media slot');
      parts.push(slot);
    }
    start = match.index + match[0].length;
  }
  if (start < code.length) parts.push(code.slice(start));
  return parts;
}

export async function compileArtifact(job: Job, version: string) {
  const { kind, source } = job;
  if (typeof source.body_md !== 'string') throw new Error('Expected Markdown source');
  const previous = job.previous?.renderer_version === version && job.previous.kind === kind ? job.previous.blocks : [];
  const blocks: ArtifactBlock[] = [];
  async function append(index: number, text: string, prefix?: string) {
    const options = { deferLargeImages: kind === 'post', prioritizeLeadPhoto: kind === 'post' && !source.cover_media_id,
      blockAnchorPrefix: prefix };
    const hash = createHash('sha256').update(JSON.stringify([version, kind, text, options, source.body_format])).digest('hex');
    const cached = previous.find(block => block.input_hash === hash);
    if (cached) { blocks.push({ ...cached, index }); return; }
    if (kind === 'comment') {
      const html = source.body_format === 'markdown_v1' ? commentMarkdown(text) :
        text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
      blocks.push({ index, input_hash: hash, parts: [html], headings: [] });
    } else {
      const artifactSlots: MediaSlot[] = [];
      const { code, headings } = await renderArticle(text, false, { ...options, artifactSlots });
      blocks.push({ index, input_hash: hash, parts: splitSlots(code, artifactSlots), headings });
    }
  }
  if (kind === 'page') {
    for (const [index, block] of (source.design?.blocks ?? [{ kind: 'body' } as const]).entries()) {
      if (block.kind !== 'body' && block.kind !== 'markdown') continue;
      const text = block.kind === 'body' ? source.body_md : block.text;
      if (text.trim()) await append(index, text, block.kind === 'body' ? undefined : `page:${index + 1}:`);
    }
  } else if (kind === 'post' || kind === 'comment') await append(0, source.body_md);
  else throw new Error('Unsupported document');
  const manifest: RenderArtifact = { format: 1, renderer_version: version, kind, blocks };
  const ids = new Set<string>();
  for (const block of blocks) for (const part of block.parts) {
    if (typeof part !== 'string' && part.kind === 'media') ids.add(part.id);
  }
  return { manifest, media_ids: [...ids] };
}
