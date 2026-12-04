import { defineMiddleware } from 'astro:middleware';
import { serverGet } from './lib/api';
import { defaultTheme } from './lib/theme.mjs';
import type { components } from './lib/schema';
import { createHash } from 'node:crypto';
// HTML 与 JSON 是不同表示，各自计算 ETag；模板或资源变更也必须使 HTML 失效。
export const onRequest = defineMiddleware(async (context, next) => {
  context.locals.theme = defaultTheme;
  if (!context.isPrerendered) {
    const [site, theme] = await Promise.all([
      serverGet<components['schemas']['Site']>('/site').catch(() => undefined),
      serverGet<components['schemas']['ThemeState']>('/theme').catch(() => undefined),
    ]);
    if (site) {
      context.locals.publicSiteUrl = site.public_site_url ?? undefined;
      context.locals.siteIdentity = site.identity;
      context.locals.siteAuthor = site.author ?? undefined;
    }
    if (theme) {
      context.locals.mobileDock = theme.package.mobile_dock;
      if (!context.url.pathname.startsWith('/admin/') || context.url.pathname === '/admin/pages/preview') context.locals.theme = theme.package;
    }
  }
  const response = await next();
  if (context.locals.csrfCookie) response.headers.append('set-cookie', context.locals.csrfCookie);
  // 动态导航包含登录后的管理入口；共享缓存必须按 Cookie 区分 HTML。
  if (!context.isPrerendered) response.headers.append('vary', 'Cookie');
  if (context.url.pathname.startsWith('/posts/') && response.status === 200) {
    const html = await response.text();
    const etag = `"${createHash('sha256').update(html).digest('hex')}"`;
    const headers = new Headers(response.headers);
    headers.set('etag', etag);
    headers.set('cache-control', 'public, no-cache');
    const matches = context.request.headers.get('if-none-match')?.split(',').some(v => v.trim().replace(/^W\//, '') === etag || v.trim() === '*');
    if (matches) { headers.delete('content-length'); return new Response(null, { status: 304, headers }); }
    return new Response(html, { status: 200, headers });
  }
  if (!response.headers.has('cache-control')) response.headers.set('cache-control', 'no-store');
  return response;
});
