import { lookup } from 'node:dns';
import { get as httpGet, type IncomingMessage } from 'node:http';
import { get as httpsGet } from 'node:https';
import { BlockList, isIP, type LookupFunction } from 'node:net';

const maxBytes = 16 * 1024 * 1024;
const reserved = new BlockList();
for (const [network, bits] of [
  ['0.0.0.0', 8], ['10.0.0.0', 8], ['100.64.0.0', 10], ['127.0.0.0', 8],
  ['169.254.0.0', 16], ['172.16.0.0', 12], ['192.0.0.0', 24], ['192.0.2.0', 24],
  ['192.88.99.0', 24], ['192.168.0.0', 16], ['198.18.0.0', 15], ['198.51.100.0', 24],
  ['203.0.113.0', 24], ['224.0.0.0', 3],
] as const) reserved.addSubnet(network, bits, 'ipv4');
for (const [network, bits] of [
  ['2001::', 23], ['2001:db8::', 32], ['2002::', 16], ['3fff::', 20],
] as const) reserved.addSubnet(network, bits, 'ipv6');
const globalV6 = new BlockList();
globalV6.addSubnet('2000::', 3, 'ipv6');

function publicAddress(address: string) {
  const family = isIP(address);
  if (family === 4) return !reserved.check(address, 'ipv4');
  return family === 6 && globalV6.check(address, 'ipv6') && !reserved.check(address, 'ipv6');
}

// Node connects to the IPs returned here without resolving the hostname again.
const lookupPublic: LookupFunction = (hostname, options, callback) => {
  lookup(hostname, { ...options, all: true }, (error, addresses) => {
    if (error) return callback(error, '');
    const allowed = addresses.filter(({ address }) => publicAddress(address));
    const first = allowed[0];
    if (!first) return callback(new RemoteImageError(422, '图片地址未解析到公网 IP。'), '');
    callback(null, options.all ? allowed : first.address, first.family);
  });
};

export class RemoteImageError extends Error {
  constructor(readonly status: number, message: string) { super(message); }
}

function openImage(url: URL, signal: AbortSignal): Promise<IncomingMessage> {
  const host = url.hostname.replace(/^\[|\]$/g, '');
  if (url.href.length > 2048 || !['https:', 'http:'].includes(url.protocol) || url.port || url.username || url.password
    || (isIP(host) && !publicAddress(host))) throw new RemoteImageError(422, '需要使用公网 HTTP(S) 图片地址。');
  const get = url.protocol === 'https:' ? httpsGet : httpGet;
  return new Promise((resolve, reject) => {
    get(url, { signal, agent: false, lookup: lookupPublic, headers: { accept: 'image/*', 'accept-encoding': 'identity' } }, resolve).once('error', reject);
  });
}

function rasterType(bytes: Buffer) {
  if (bytes.subarray(0, 8).equals(Buffer.from('89504e470d0a1a0a', 'hex'))) return 'image/png';
  if (bytes.subarray(0, 3).equals(Buffer.from('ffd8ff', 'hex'))) return 'image/jpeg';
  if (bytes.toString('latin1', 0, 4) === 'RIFF' && bytes.toString('latin1', 8, 12) === 'WEBP') return 'image/webp';
  if (['GIF87a', 'GIF89a'].includes(bytes.toString('latin1', 0, 6))) return 'image/gif';
  if (bytes.toString('latin1', 4, 8) === 'ftyp' && ['avif', 'avis'].includes(bytes.toString('latin1', 8, 12))) return 'image/avif';
}

export async function fetchRemoteImage(source: URL, requestSignal: AbortSignal) {
  const signal = AbortSignal.any([requestSignal, AbortSignal.timeout(20_000)]);
  let url = source;
  for (let redirects = 0; redirects <= 4; redirects++) {
    const response = await openImage(url, signal);
    const status = response.statusCode ?? 0;
    try {
      if ([301, 302, 303, 307, 308].includes(status) && response.headers.location) {
        if (redirects === 4) break;
        url = new URL(response.headers.location, url);
        continue;
      }
      if (status !== 200) throw new RemoteImageError(502, '图片源站没有返回可读取的原图。');
      const tooLarge = () => new RemoteImageError(413, '原图超过 16 MiB，无法生成缩略图。');
      if (Number(response.headers['content-length']) > maxBytes) throw tooLarge();
      const chunks: Buffer[] = [];
      let length = 0;
      for await (const chunk of response as AsyncIterable<Buffer>) {
        length += chunk.length;
        if (length > maxBytes) throw tooLarge();
        chunks.push(chunk);
      }
      const bytes = Buffer.concat(chunks, length);
      const type = rasterType(bytes);
      if (!type) throw new RemoteImageError(415, '源站返回的内容不是支持的位图。');
      return { bytes, type };
    } finally { response.destroy(); }
  }
  throw new RemoteImageError(502, '图片源站重定向过多。');
}
