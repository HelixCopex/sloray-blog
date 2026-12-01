import type { PhotoAttributes } from './photo-markdown';
import type { TocHeading } from './toc-tree';

export interface MediaSlot {
  kind: 'media';
  id: string;
  layout: 'inline' | 'figure';
  alt: string;
  title?: string;
  placeholder?: string;
  photo?: PhotoAttributes;
  gallery?: { count: number; place?: string };
  eager?: boolean;
}
export type ArtifactPart = string | MediaSlot | { kind: 'section' };
export interface ArtifactBlock {
  index: number;
  input_hash: string;
  parts: ArtifactPart[];
  headings: TocHeading[];
}
export interface RenderArtifact {
  format: 1;
  renderer_version: string;
  kind: 'post' | 'page' | 'comment';
  blocks: ArtifactBlock[];
}
