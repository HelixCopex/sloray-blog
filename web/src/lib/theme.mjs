/** Pure theme presentation helpers shared by SSR, preview and tests. */
import { commentWebsite } from './comment-website.ts';
import { countdownEntries } from './countdown.mjs';
import { timelineEntries } from './post-dates.mjs';
import tokens from './theme-tokens.json' with { type: 'json' };
import { socialMarks } from './social-marks.mjs';

export const defaultTheme = {
  schema_version: 1, name: 'Material', description: '默认 Material 3 主题',
  palette: 'blue', font: 'sans', css: '',
  layout: { width: 1120, navigation: 'side', posts: 'list', columns: 1,
    home_blocks: ['posts', 'widgets'], hero_title: '', hero_description: '', footer: '' },
};
const { palettes, neutrals, roles, fonts } = tokens;
const declarations = colors => roles.map((role, i) => `--${role}:${colors[i]}`).join(';');
/** Escape the HTML parser delimiter while preserving CSS meaning. */
export function cssForStyle(css) { return css.replaceAll('<', '\\3c '); }
export const defaultBackground = { image_url: '', blur: 0, overlay: 70, panel_blur: 24 };
export function safeImageUrl(value) {
  const url = String(value ?? '');
  if (!url || url.length > 2048 || /[\s\\]/u.test(url)) return '';
  if (url.startsWith('/') && !url.startsWith('//')) return url;
  try { if (url.startsWith('https://') && new URL(url).hostname) return url; } catch {}
  return '';
}
const bounded = (value, max, fallback) => Number.isFinite(Number(value)) ? Math.min(max, Math.max(0, Number(value))) : fallback;
export function backgroundCss(background) {
  const b = { ...defaultBackground, ...background }, url = safeImageUrl(b.image_url);
  // CSS 字符串转义独立于 HTML 转义；URL 中的引号不能形成额外声明。
  const quote = value => value.replace(/["\\\x00-\x1f\x7f]/g, char => `\\${char.codePointAt(0).toString(16)} `);
  return `--background-image:${url ? `url("${quote(url)}")` : 'none'};--background-blur:${bounded(b.blur,40,0)}px;--background-overlay:${bounded(b.overlay,100,70) / 100};--panel-blur:${bounded(b.panel_blur,40,24)}px`;
}
export function themeCss(theme) {
  const [primary,container,onContainer,dark,darkContainer,onDark] = palettes[theme.palette] ?? palettes.violet;
  const [lightNeutral,darkNeutral] = neutrals[theme.palette] ?? neutrals.violet;
  const width = Math.min(1600, Math.max(640, Number(theme.layout.width) || 1120));
  const columns = Math.min(3, Math.max(1, Number(theme.layout.columns) || 2));
  return cssForStyle(`:root{${declarations(lightNeutral)};--primary:${primary};--primary-container:${container};--on-primary-container:${onContainer};--font:${fonts[theme.font] ?? fonts.sans};--content-width:${width}px;--post-columns:${columns};${backgroundCss(theme.background)}}\n@media(prefers-color-scheme:dark){:root:not([data-appearance="light"]){${declarations(darkNeutral)};--primary:${dark};--primary-container:${darkContainer};--on-primary:${onDark};--on-primary-container:${container}}}\n:root[data-appearance="dark"]{${declarations(darkNeutral)};--primary:${dark};--primary-container:${darkContainer};--on-primary:${onDark};--on-primary-container:${container}}\n${theme.css}`);
}
export function escapeHtml(value) {
  return String(value).replace(/[&<>"']/g, char => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[char]));
}
export function footerUrl(value) {
  if (!value || value !== value.trim()) return;
  if (value.startsWith('/') && !value.startsWith('//') && !/[\s\\\p{Cc}]/u.test(value)
      && new TextEncoder().encode(value).length <= 2048) return value;
  return commentWebsite(value);
}
export function socialLinks(theme) {
  return (theme.social_links ?? []).flatMap(link => {
    const href = footerUrl(link.url);
    const label = socialLabel(link.platform);
    const mark = socialMarks[link.platform];
    return href && label && mark ? [{ platform: link.platform, label, href, mark }] : [];
  });
}
export function socialLabel(platform) {
  return { github: 'GitHub', x: 'X', mastodon: 'Mastodon', bluesky: 'Bluesky', bilibili: '哔哩哔哩', zhihu: '知乎',
    juejin: '掘金', douban: '豆瓣', youtube: 'YouTube', telegram: 'Telegram', instagram: 'Instagram',
    facebook: 'Facebook', tiktok: 'TikTok', rss: 'RSS' }[platform];
}
export function footerContent(theme, siteName) {
  const links = (theme.footer_links ?? []).flatMap(link => {
    const href = footerUrl(link.url);
    return href && link.label.trim() ? [{ label: link.label, href }] : [];
  });
  return { text: theme.layout.footer || (links.length ? '' : siteName), links };
}
/** A sandboxed, script-free sample uses the exact stylesheet and layout tokens. */
export function previewHtml(theme, styles, appearance = 'light', icons = '', origin = '') {
  const esc = escapeHtml, l = theme.layout, rows = homeRows(theme), hasHero = rows.some(row => row.kind === 'hero');
  const footer = footerContent(theme, '静缐数据库');
  const socialDefs = socialLinks(theme)
    .map(link => `<symbol id="mi-social-${esc(link.platform)}" viewBox="0 0 24 24">${link.mark}</symbol>`).join('');
  const socialItems = socialLinks(theme).map(link =>
    `<a class="footer-social" href="${esc(link.href)}" target="_blank" rel="noopener noreferrer me" aria-label="${esc(link.label)}" title="${esc(link.label)}"><svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><use href="#mi-social-${esc(link.platform)}"/></svg></a>`).join('');
  const footerBody = (footer.text ? `<span>${esc(footer.text)}</span>` : '')
    + footer.links.map(link => `<a href="${esc(link.href)}" target="_blank" rel="noreferrer">${esc(link.label)}</a>`).join('');
  const footerItems = socialItems
    ? `<div class="footer-bar"><svg class="icon-sprite" aria-hidden="true"><defs>${socialDefs}</defs></svg><div class="footer-social-links">${socialItems}</div><div class="footer-main">${footerBody}</div></div>`
    : footerBody;
  const imageSources = [];
  try {
    if (origin) imageSources.push(new URL('/still-ray.svg', origin).href);
    const image = safeImageUrl(theme.background?.image_url);
    if (image) imageSources.push(new URL(image, origin || 'https://preview.invalid').href);
  } catch {}
  const postsHeading = hasHero ? 'h2' : 'h1', cardHeading = hasHero ? 'h3' : 'h2';
  const samplePosts = [
    { published_at: '2026-10-09', title: '一次安静的阅读', summary: '记下重读一本书时，在页边留下的几行笔记。' },
    { published_at: '2026-10-05', title: '把想法写下来', summary: '从第一份草稿到定稿的写作记录。' },
    { published_at: '2025-12-28', title: '分享一段旅程', summary: '沿途的停靠点和步行路线。' },
  ];
  function previewRow(row) {
    if (row.kind === 'hero') return `<section class="hero"><h1>${esc(row.title || l.hero_title || '静缐数据库')}</h1>${l.hero_description ? `<p>${esc(l.hero_description)}</p>` : ''}</section>`;
    if (row.kind === 'posts') {
      const entries = timelineEntries(samplePosts).map(({ post, date, startsYear }) => {
        const marker = startsYear ? `<li class="timeline-year"><time datetime="${date.year}">${date.year}</time></li>` : '';
        const titleId = `preview-post-${post.published_at}`;
        return `${marker}<li><article class="post-card card-filled"><a class="post-card-inner" href="#" aria-labelledby="${titleId}"><div class="post-card-text"><${cardHeading} class="post-card-title" id="${titleId}">${post.title}</${cardHeading}><p class="post-card-summary">${post.summary}</p><p class="post-card-meta">作者</p></div><time class="post-card-date" datetime="${post.published_at}" title="${date.full}" aria-label="${date.full}">${date.monthDay}</time></a></article></li>`;
      });
      const postsTitle = row.title
        ? `<${postsHeading}>${esc(row.title)}</${postsHeading}>`
        : `<${postsHeading} class="visually-hidden">文章列表</${postsHeading}>`;
      return `<section id="posts">${postsTitle}<ol class="post-list post-timeline">${entries.join('')}</ol></section>`;
    }
    const heading = row.title ? 'h3' : 'h2';
    const widgets = row.widgets.map(widget => {
      let body = '';
      if (widget.kind === 'tags') {
        body = `<div class="tag-network"><div class="tag-topics">${[
          ['书评', '阅读', '随笔'], ['旅行', '摄影', '街头'],
        ].map((tags, i) => `<details class="tag-topic"${i === 0 ? ' open' : ''}><summary><span class="topic-name">${tags[0]}与${tags[1]}</span><svg class="icon" aria-hidden="true"><use href="#mi-expand"/></svg></summary>
        <ul class="topic-tags">${tags.map(tag => `<li><a href="#">${tag}</a></li>`).join('')}</ul></details>`).join('')}</div><a class="network-directory" href="#">全部 6 个标签</a></div>`;
      } else if (widget.kind === 'countdown') {
        const items = countdownEntries(widget.items).map(entry => {
          const badge = entry.status === 'today'
            ? '<span class="countdown-today">就是今天</span>'
            : `<span class="countdown-prefix">${esc(entry.label)}</span><span class="countdown-days">${entry.days}</span><span class="countdown-unit">天</span>`;
          return `<li class="countdown-item" data-state="${esc(entry.status)}"><div class="countdown-meta"><strong class="countdown-title">${esc(entry.title)}</strong><span class="countdown-date"><time datetime="${esc(entry.date)}">${esc(entry.formatted)}</time><span>${esc(entry.weekday)}</span></span></div><div class="countdown-badge" aria-label="${esc(entry.accessible)}">${badge}</div></li>`;
        }).join('');
        body = `<div class="countdown-widget"><ul class="countdown-list" role="list">${items}</ul></div>`;
      } else if (widget.kind === 'messages') {
        const intro = widget.text ? `<p class="guestbook-intro">${esc(widget.text)}</p>` : '';
        const samples = [
          { name: '远山', time: '2026/12/02', text: '很喜欢这里的排版和阅读节奏，路过留个脚印。' },
          { name: '林栖', time: '2026/11/28', text: '期待下一篇读书笔记。' },
        ].map(item => `<li class="guestbook-item"><div class="guestbook-item-head"><span class="guestbook-avatar" aria-hidden="true">${esc(Array.from(item.name)[0])}</span><strong class="guestbook-author">${esc(item.name)}</strong><time class="guestbook-time">${esc(item.time)}</time></div><p class="guestbook-body">${esc(item.text)}</p></li>`).join('');
        body = `<div class="guestbook">${intro}<div class="guestbook-compose-preview"><span class="button-link tonal"><svg class="icon" aria-hidden="true"><use href="#mi-edit"/></svg>写留言</span></div><ol class="guestbook-list" role="list">${samples}</ol></div>`;
      } else if (widget.text) {
        body = `<p class="widget-note">${esc(widget.text)}</p>`;
      }
      const icon = widgetIcons[widget.kind] ?? 'article';
      return `<article class="home-widget card-filled"><div class="widget-heading"><span class="widget-icon"><svg class="icon" aria-hidden="true"><use href="#mi-${esc(icon)}"/></svg></span><${heading}>${esc(widget.title || widgetLabels[widget.kind])}</${heading}></div><div class="widget-body" data-kind="${esc(widget.kind)}">${body}</div></article>`;
    });
    return `<section class="widget-region">${row.title ? `<h2>${esc(row.title)}</h2>` : ''}<div class="widget-grid">${widgets.join('')}</div></section>`;
  }
  const hasWallpaper = Boolean(safeImageUrl(theme.background?.image_url));
  const mastheadSlogan = l.hero_description?.trim() || '刻印无法保存的记忆。';
  const masthead = `<home-masthead class="home-masthead" role="region" aria-label="作者简介"${hasWallpaper ? ' data-has-wallpaper' : ''}>${hasWallpaper ? '<div class="home-masthead-wallpaper" aria-hidden="true"><div class="home-masthead-wallpaper-media"></div></div>' : ''}<div class="home-masthead-inner"><div class="home-masthead-profile"><span class="home-masthead-avatar" aria-hidden="true"><span class="home-masthead-monogram">静</span></span><div class="home-masthead-copy"><p class="home-masthead-name">静缐数据库</p><p class="home-masthead-slogan">${esc(mastheadSlogan)}</p></div></div></div></home-masthead>`;
  return `<!doctype html><html lang="zh-CN" data-appearance="${appearance === 'dark' ? 'dark' : 'light'}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data: ${esc(imageSources.join(' ').replaceAll("'", '%27'))}; font-src data:; form-action 'none'"><title>主题预览</title><style>${cssForStyle(styles)}</style><style>${themeCss({ ...theme, css: '' })}</style><style>${cssForStyle(theme.css ?? '')}</style></head><body data-navigation="side" data-background="${hasWallpaper ? 'image' : ''}" data-post-style="${l.posts === 'list' ? 'list' : 'cards'}">${icons}<div class="site-background" aria-hidden="true"></div><header class="site"><span class="site-title">静缐数据库</span><div class="site-dock" data-ready="true" data-expanded="false" data-disclosure="closed"><div class="dock-panel"><div class="dock-surface dock-base-surface" aria-hidden="true"></div><div class="dock-items"><nav aria-label="快捷导航"><a href="#" aria-label="主页" title="主页" aria-current="page"><span class="dock-symbol"><img src="/still-ray.svg" class="dock-favicon" alt="" width="28" height="28"></span></a><a href="#" aria-label="搜索" title="搜索"><span class="dock-symbol"><svg class="icon" aria-hidden="true"><use href="#mi-search"/></svg></span></a></nav><div class="dock-toggle-slot"><div class="dock-disclosure"><div class="dock-surface dock-rail-surface" aria-hidden="true"></div><div class="dock-overflow-items"><nav aria-label="站点导航"><a href="#" aria-label="关于" title="关于"><span class="dock-symbol"><svg class="icon" aria-hidden="true"><use href="#mi-info"/></svg></span></a></nav><div class="dock-tools"><button class="dock-tool text" aria-label="外观"><svg class="icon" aria-hidden="true"><use href="#mi-dark"/></svg></button><button class="dock-tool text" aria-label="返回顶部"><svg class="icon" aria-hidden="true"><use href="#mi-up"/></svg></button></div></div><button class="dock-tool text dock-toggle" aria-label="展开导航"><svg class="icon" aria-hidden="true"><use href="#mi-expand"/></svg></button></div></div></div></div></div></header>${masthead}<main><div id="page-surface" aria-hidden="true"></div><div id="page-content"><ol class="home-stream">${rows.map(row => `<li class="home-row">${previewRow(row)}</li>`).join('')}</ol></div></main><footer class="site"><div class="footer-content">${footerItems}</div></footer></body></html>`;
}

export const widgetLabels = { tags: '探索标签', countdown: '倒计时日历', messages: '留言', note: '便笺' };
export const widgetIcons = { tags: 'tag', countdown: 'calendar', messages: 'comment', note: 'edit' };
export function homeRows(theme) {
  if (theme.layout.home_rows?.length) {
    return theme.layout.home_rows.flatMap(row => {
      if (row.kind === 'hero' || row.kind === 'posts') return [{ ...row, widgets: [] }];
      if (row.kind !== 'widgets') return [];
      const widgets = (row.widgets ?? []).filter(widget => Object.hasOwn(widgetLabels, widget.kind));
      return widgets.length ? [{ ...row, widgets }] : [];
    });
  }
  return theme.layout.home_blocks.flatMap(kind => {
    if (kind === 'hero' || kind === 'posts') return [{ kind, title: '', widgets: [] }];
    if (kind !== 'widgets') return [];
    return [{
      kind,
      title: '',
      widgets: [
        { kind: 'tags', title: '', text: '' },
        { kind: 'countdown', title: '', text: '', items: [] },
        { kind: 'messages', title: '', text: '' },
      ],
    }];
  });
}
