import type { APIRoute } from 'astro';
import { serverGet, type Session } from '../../lib/api';
import { fetchRemoteImage, RemoteImageError } from '../../lib/remote-image';

let active = 0;

export const POST: APIRoute = async ({ request }) => {
  const reject = (status: number, message: string) => Response.json({ error: { message } }, {
    status, headers: { 'cache-control': 'no-store' },
  });
  try {
    const session = await serverGet<Session>('/auth/session', { headers: { cookie: request.headers.get('cookie') ?? '' } });
    if (!session.user) return reject(401, '请先登录。');
    if (request.headers.get('x-csrf-token') !== session.csrf_token) return reject(403, '请刷新页面后重试。');
    const source = request.headers.get('x-image-url');
    const url = source && source.length <= 2048 ? URL.parse(source) : null;
    if (!url) return reject(422, '图片地址无效。');
    if (active >= 4) return reject(429, '图片读取繁忙，请稍后重试。');
    active++;
    try {
      const { bytes, type } = await fetchRemoteImage(url, request.signal);
      return new Response(bytes, { headers: {
        'content-type': type,
        'cache-control': 'no-store',
        'x-content-type-options': 'nosniff',
      } });
    } finally { active--; }
  } catch (error) {
    if (error instanceof RemoteImageError) return reject(error.status, error.message);
    return reject(502, '暂时无法从图片源站读取原图。');
  }
};
