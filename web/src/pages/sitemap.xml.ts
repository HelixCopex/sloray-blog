import type { APIRoute } from 'astro';
import { serverGet, type Tag } from '../lib/api';
import { allPublicPosts, xml } from '../lib/posts';
import { allPublicPages } from '../lib/pages';

export const GET: APIRoute = async ({ site, url, locals }) => {
  try {
    const base = new URL(locals.publicSiteUrl ?? site?.href ?? url.origin);
    const [posts, pages, tags] = await Promise.all([allPublicPosts(), allPublicPages(), serverGet<Tag[]>('/tags')]);
    const entry = (path: string, updatedAt?: string) =>
      `<url><loc>${xml(new URL(path, base).href)}</loc>${updatedAt ? `<lastmod>${xml(updatedAt)}</lastmod>` : ''}</url>`;
    const items = [
      entry('/'),
      ...posts.map(post => entry(`/posts/${encodeURIComponent(post.slug)}`, post.updated_at)),
      ...pages.map(page => entry(`/${encodeURIComponent(page.slug)}`, page.updated_at)),
      entry('/tags'),
      ...tags.map(tag => entry(`/tags/${encodeURIComponent(tag.slug)}`)),
    ];
    return new Response(`<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${items.join('')}</urlset>`, { headers: { 'content-type': 'application/xml; charset=utf-8', 'cache-control': 'no-cache' } });
  } catch { return new Response('服务暂时不可用', { status: 503, headers: { 'cache-control': 'no-store' } }); }
};
