import { toHtml } from 'hast-util-to-html';
import { readArtifactBatch } from './api';
import { ArtifactCache } from './artifact-cache';
import type { ArtifactBlock, MediaSlot, RenderArtifact } from './artifact-types';
import { inlineMedia, photoFigure, readMedia } from './markdown-photo-frames';
import type { MarkdownNode } from './markdown-gallery';
import type { components } from './schema';

export const manifestRead = { headers: { 'X-Sloray-Render-Manifest': '1' } };
export function renderKey(dto: object) {
  return 'render_key' in dto && typeof dto.render_key === 'string' ? dto.render_key : undefined;
}
const cache = new ArtifactCache();
type Media = components['schemas']['Media'];
export function readArtifacts(keys: string[]) {
  return cache.read(keys, async fresh => {
    const result = await readArtifactBatch<{ items: Record<string, RenderArtifact> }>(fresh);
    for (const artifact of Object.values(result.items)) {
      if (artifact.format !== 1) throw new Error('不支持的渲染成品格式');
    }
    return result.items;
  });
}

function mediaHtml(slot: MediaSlot, media?: Media) {
  const properties = { alt: slot.alt, ...(slot.title ? { title: slot.title } : {}) };
  const node: MarkdownNode = { type: 'element', tagName: 'img', properties };
  const image = { start: 0, end: 0, url: 'media:' + slot.id, mediaId: slot.id, placeholder: slot.placeholder, photo: slot.photo };
  const rendered = slot.layout === 'inline' ? inlineMedia(node, image, media) :
    photoFigure(node, image, media, { gallery: slot.gallery, eager: Boolean(slot.eager), editor: false, defer: false });
  // The tree comes exclusively from our typed image builder. Attribute/text escaping is the same serializer as Markdown.
  return toHtml(rendered as Parameters<typeof toHtml>[0]);
}

export async function materialize(artifact: RenderArtifact, groupSections = false) {
  const ids = new Set<string>();
  for (const block of artifact.blocks) for (const part of block.parts) {
    if (typeof part !== 'string' && part.kind === 'media') ids.add(part.id);
  }
  const media = await readMedia(ids);
  return new Map(artifact.blocks.map(block => [block.index, materializeBlock(block, media, groupSections)]));
}

function materializeBlock(block: ArtifactBlock, media: Map<string, Media>, groupSections: boolean) {
  const groups = groupSections && block.parts.some(part => typeof part !== 'string' && part.kind === 'section');
  const start = '<div class="reading-section">';
  let code = groups ? start : '';
  for (const part of block.parts) {
    if (typeof part === 'string') code += part;
    else if (part.kind === 'section') { if (groups) code += '</div>' + start; }
    else code += mediaHtml(part, media.get(part.id));
  }
  if (groups) code += '</div>';
  return { code, headings: block.headings };
}

export async function currentBlocks(key: string, kind: RenderArtifact['kind'], groupSections = false) {
  const artifact = (await readArtifacts([key])).get(key);
  if (!artifact || artifact.kind !== kind) throw new Error('公开渲染成品暂时不可用');
  return materialize(artifact, groupSections);
}
