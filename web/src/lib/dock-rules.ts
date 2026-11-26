const common = [['home', '主页'], ['search', '搜索'], ['appearance', '外观'], ['up', '返回顶部'], ['admin', '管理后台']] as const;
const editor = [...common, ['editor-media', '媒体选择器'], ['editor-preview', '查看已发布内容'], ['editor-delete', '删除'], ['editor-save', '保存'], ['editor-publish', '发布']] as const;

export const dockRules = {
  home: { label: '首页', options: common },
  post: { label: '文章正文', options: [...common, ['like', '点赞'], ['comment', '评论'], ['edit-resource', '编辑入口']] },
  page: { label: '独立页面', options: [...common, ['edit-resource', '编辑入口']] },
  search: { label: '搜索页', options: common },
  admin: { label: '后台列表与设置', options: common },
  'post-editor': { label: '文章编辑页', options: [...editor, ['editor-thumbnails', '为大图生成缩略图']] },
  'page-editor': { label: '独立页面编辑页', options: editor },
  other: { label: '其他页面', options: common },
} as const;

export type DockPage = keyof typeof dockRules;
export function defaultPinned(page: DockPage): string[] {
  const pinned = ['home', 'search'];
  if (page === 'post') pinned.push('like', 'comment');
  if (page.endsWith('-editor')) pinned.push('editor-save', 'editor-publish');
  return pinned;
}

export const pageDockKey = (slug: string) => 'page:' + slug;
