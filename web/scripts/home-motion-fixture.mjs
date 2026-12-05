import { once } from 'node:events';
import { createServer } from 'node:http';
import { defaultTheme } from '../src/lib/theme.mjs';

// Serve the built Astro app, including its widget fragments, on the fixture origin.
export async function homeFixture() {
  process.env.ASTRO_NODE_AUTOSTART = 'disabled';
  const { handler } = await import('../dist/server/entry.mjs');
  const theme = structuredClone(defaultTheme);
  theme.layout.home_rows = [
    { kind: 'posts', title: '文章' },
    { kind: 'hero', title: '首页引言' },
    { kind: 'widgets', title: '探索', widgets: [
      { kind: 'note', text: '首屏便笺' },
      { kind: 'countdown', items: [{ title: '动效发布日', date: '2027-01-01' }] },
      { kind: 'tags' },
      { kind: 'messages', text: '留言引导语' },
    ] },
  ];
  theme.background = { image_url: '/wallpaper/sky.svg', blur: 6, overlay: 5, panel_blur: 5 };
  const posts = ['covered', 'plain'].map((slug, i) => ({
    id: slug, slug, title: i ? '无封面文章' : '带封面文章', summary: '文章摘要',
    published_at: i ? '2025-12-01' : '2026-11-01', body_md: '正文', tags: [],
    cover_thumbnail_url: i ? null : '/still-ray.svg',
  }));
  const design = { id: '00000000-0000-4000-8000-000000000001', slug: 'design', name: '设计', post_count: 1 };
  const fixture = { theme, imageBodies: new Map(), refreshes: 0, tagsUnavailable: false, networkReads: 0,
    tags: [design], network: { nodes: [design], edges: [], groups: [], total_tags: 1 },
    wallpaperGate: Promise.resolve(), deferredGate: Promise.resolve(), refreshGate: Promise.resolve() };
  const server = createServer(async (req, res) => {
    const { pathname, searchParams } = new URL(req.url, 'http://localhost');
    if (pathname.startsWith('/wallpaper/')) {
      await fixture.wallpaperGate;
      if (pathname.endsWith('/missing.svg')) return res.writeHead(404).end();
      const headers = { 'Content-Type': 'image/svg+xml', 'Cache-Control': 'public, max-age=3600', ETag: '"v1"' };
      if (req.headers['if-none-match'] === headers.ETag) return res.writeHead(304, headers).end();
      fixture.imageBodies.set(pathname, (fixture.imageBodies.get(pathname) ?? 0) + 1);
      const fill = pathname.endsWith('/sky.svg') ? '#284e82' : '#306a48';
      return res.writeHead(200, headers).end(`<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="${fill}"/></svg>`);
    }
    if (pathname === '/fragments/widgets') {
      fixture.refreshes++;
      const row = theme.layout.home_rows[Number(searchParams.get('row'))];
      const widget = row?.widgets?.[Number(searchParams.get('widget'))];
      if (widget?.kind === 'note' || widget?.kind === 'messages') await fixture.deferredGate;
      await fixture.refreshGate;
    }
    if (!pathname.startsWith('/api/v1/')) return handler(req, res);
    const json = (data, status = 200) => res.writeHead(status, { 'Content-Type': 'application/json' }).end(JSON.stringify(data));
    if (pathname.startsWith('/api/v1/tags/by-slug/')) {
      const tag = fixture.tags.find(t => t.slug === decodeURIComponent(pathname.split('/').at(-1)));
      return tag ? json(tag) : json({}, 404);
    }
    switch (pathname.slice('/api/v1'.length)) {
      case '/theme': return json({ package: theme, version: 1 });
      case '/site': return json({ identity: { site_name: '动效测试' } });
      case '/posts': return json({ items: posts });
      case '/pages': return json({ items: [{ slug: 'about', title: '关于' }] });
      case '/messages': return json({ items: [{ id: '00000000-0000-4000-8000-000000000002', site_role: null, author_name: '测试访客', email_verified: false, personal_website_url: null, body: '首屏测试留言', status: 'approved', created_at: '2026-12-01T00:00:00Z' }], next_cursor: null });
      case '/tags': return json(fixture.tags);
      case '/tags/network':
        fixture.networkReads++;
        return fixture.tagsUnavailable ? json({}, 503) : json(fixture.network);
      case '/tag-directory': {
        const start = fixture.tags.findIndex(tag => tag.id === searchParams.get('cursor')) + 1;
        const items = fixture.tags.slice(start, start + Number(searchParams.get('limit') || 20));
        return json({ items, next_cursor: start + items.length < fixture.tags.length ? items.at(-1).id : null });
      }
      case '/posts/covered': return json(posts[0]);
      case '/posts/plain': return json(posts[1]);
      default: return json({ items: [] });
    }
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  fixture.origin = `http://127.0.0.1:${server.address().port}`;
  process.env.SLORAY_API_INTERNAL_URLS = fixture.origin;
  fixture.close = () => { server.close(); server.closeAllConnections(); };
  return fixture;
}
