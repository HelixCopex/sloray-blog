import { once } from 'node:events';
import { createServer } from 'node:http';
import { defaultTheme } from '../src/lib/theme.mjs';

// Serve the built Astro app, including its real server islands, on the fixture origin.
export async function homeFixture() {
  process.env.ASTRO_NODE_AUTOSTART = 'disabled';
  const { handler } = await import('../dist/server/entry.mjs');
  const theme = structuredClone(defaultTheme);
  theme.layout.home_rows = [
    { kind: 'posts', title: '文章' },
    { kind: 'hero', title: '首页引言' },
    { kind: 'pages' },
    { kind: 'widgets', title: '探索', widgets: [
      { kind: 'note', text: '首屏便笺' }, { kind: 'subscribe', text: '订阅说明' },
      { kind: 'tags' }, { kind: 'pages' },
    ] },
  ];
  theme.background = { image_url: '/wallpaper/sky.svg', blur: 6, overlay: 5, panel_blur: 5 };
  const posts = ['covered', 'plain'].map((slug, i) => ({
    id: slug, slug, title: i ? '无封面文章' : '带封面文章', summary: '文章摘要',
    published_at: i ? '2025-12-01' : '2026-11-01', body_md: '正文', tags: [],
    cover_thumbnail_url: i ? null : '/still-ray.svg',
  }));
  const fixture = { theme, imageBodies: new Map(), refreshes: 0, tagsUnavailable: false,
    wallpaperGate: Promise.resolve(), islandGate: Promise.resolve(), refreshGate: Promise.resolve() };
  const server = createServer(async (req, res) => {
    const { pathname } = new URL(req.url, 'http://localhost');
    if (pathname.startsWith('/wallpaper/')) {
      await fixture.wallpaperGate;
      if (pathname.endsWith('/missing.svg')) return res.writeHead(404).end();
      const headers = { 'Content-Type': 'image/svg+xml', 'Cache-Control': 'public, max-age=3600', ETag: '"v1"' };
      if (req.headers['if-none-match'] === headers.ETag) return res.writeHead(304, headers).end();
      fixture.imageBodies.set(pathname, (fixture.imageBodies.get(pathname) ?? 0) + 1);
      const fill = pathname.endsWith('/sky.svg') ? '#284e82' : '#306a48';
      return res.writeHead(200, headers).end(`<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="${fill}"/></svg>`);
    }
    if (pathname === '/_server-islands/PageDirectory' || pathname === '/api/v1/tags') await fixture.islandGate;
    if (pathname === '/fragments/widgets') {
      fixture.refreshes++;
      await fixture.refreshGate;
    }
    if (!pathname.startsWith('/api/v1/')) return handler(req, res);
    const json = (data, status = 200) => res.writeHead(status, { 'Content-Type': 'application/json' }).end(JSON.stringify(data));
    switch (pathname.slice('/api/v1'.length)) {
      case '/theme': return json({ package: theme, version: 1 });
      case '/site': return json({ identity: { site_name: '动效测试' } });
      case '/posts': return json({ items: posts });
      case '/pages': return json({ items: [{ slug: 'about', title: '关于' }] });
      case '/tags': return fixture.tagsUnavailable ? json({}, 503) : json([{ slug: 'design', name: '设计' }]);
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
