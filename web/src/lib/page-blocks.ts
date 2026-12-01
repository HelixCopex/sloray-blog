import type { Page } from './api';

export type PageDesign = Page['design'];
export type PageBlock = PageDesign['blocks'][number];
export type BlockKind = PageBlock['kind'];

export const blockKinds = {
  body: { title: '正文', icon: 'article' },
  markdown: { title: 'Markdown 段落', icon: 'markdown' },
  links: { title: '友链分组', icon: 'groups' },
  action: { title: '行动按钮', icon: 'link' },
  embed: { title: '自定义小组件', icon: 'code_xml' },
  applications: { title: '友链申请表', icon: 'mail' },
} as const satisfies Record<BlockKind, { title: string; icon: string }>;

export const emptyBlocks = [
  { kind: 'markdown', text: '' },
  { kind: 'links', title: '', items: [] },
  { kind: 'action', label: '', url: '' },
  { kind: 'embed', title: '', height: 320, html: '', css: '', ts: '' },
  { kind: 'applications' },
] as const satisfies readonly PageBlock[];

export const defaultDesign: PageDesign = {
  width: 'reading', header: 'plain', blocks: [{ kind: 'body' }],
};
