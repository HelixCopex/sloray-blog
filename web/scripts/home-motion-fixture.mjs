import { once } from 'node:events';
import { spawn } from 'node:child_process';
import { createServer, request } from 'node:http';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { defaultTheme } from '../src/lib/theme.mjs';

const coverPath = '/media/00000000-0000-4000-8000-000000000001/v2/display-320.webp';

// Axum serves every page, asset, API and fragment. The proxy only supplies test
// images and can delay fixture requests at a precise point in the browser flow.
export async function homeFixture(suite = 'home') {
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
  const fixture = { theme, imageBodies: new Map(), refreshes: 0,
    wallpaperGate: Promise.resolve(), deferredGate: Promise.resolve(), refreshGate: Promise.resolve() };
  let backend;
  const server = createServer(async (req, res) => {
    try {
      const { pathname, searchParams } = new URL(req.url, 'http://localhost');
      if (pathname === coverPath) {
        return res.writeHead(200, { 'Content-Type': 'image/webp' }).end(Buffer.from(backend.cover, 'base64'));
      }
      if (pathname.startsWith('/wallpaper/')) {
        await fixture.wallpaperGate;
        if (res.destroyed) return;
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
      if (res.destroyed) return;
      const upstream = request({ host: '127.0.0.1', port: backend.port, path: req.url,
        method: req.method, headers: req.headers }, incoming => {
        res.writeHead(incoming.statusCode, incoming.headers);
        incoming.pipe(res);
      });
      upstream.on('error', error => {
        if (!res.headersSent && !res.destroyed) res.writeHead(502).end(error.message);
        else res.destroy();
      });
      res.on('close', () => upstream.destroy());
      req.pipe(upstream);
    } catch (error) {
      if (!res.headersSent && !res.destroyed) res.writeHead(500).end(error.message);
      else res.destroy();
    }
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  fixture.origin = `http://127.0.0.1:${server.address().port}`;
  const child = spawn(process.env.PYTHON_BIN || 'python3', [
    fileURLToPath(new URL('../../scripts/native-browser-fixture.py', import.meta.url)), fixture.origin, suite,
  ], { stdio: ['pipe', 'pipe', 'inherit'] });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const exit = once(child, 'exit');
  // Prevent a spawn error from being reported as an unhandled rejection while a reader is pending.
  void exit.catch(() => {});
  child.stdin.on('error', () => {});
  function read() {
    return Promise.race([lines.next().then(({ value, done }) => {
      if (done) throw new Error('Axum fixture closed before responding');
      return JSON.parse(value);
    }), exit.then(([code, signal]) => { throw new Error(`Axum fixture exited: ${code ?? signal}`); })]);
  }
  fixture.control = async (op, data = {}) => {
    child.stdin.write(JSON.stringify({ op, ...data }) + '\n');
    return read();
  };
  fixture.saveTheme = () => fixture.control('theme', { package: theme });
  fixture.close = async () => {
    const closed = new Promise(resolve => server.close(resolve));
    server.closeAllConnections();
    child.stdin.end();
    const [[code]] = await Promise.all([exit, closed]);
    if (code !== 0) throw new Error(`Axum fixture cleanup failed: ${code}`);
  };
  try {
    backend = await read();
    await fixture.saveTheme();
    return fixture;
  } catch (error) {
    await fixture.close().catch(() => {});
    throw error;
  }
}
