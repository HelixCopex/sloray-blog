import { glyphs } from './glyphs.mjs';

export const SOURCE = 'https://api.github.com/repos/HelixCopex/sloray-blog/actions/workflows/ci.yml/runs?branch=main&event=push&per_page=1';
export const OFFICIAL_SOURCE = 'https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml/badge.svg?branch=main&event=push';
export const CACHE_SECONDS = 120;

const tones = {
  green: ['#d3e8d2', '#213b26'],
  red: ['#ffdad6', '#410002'],
  blue: ['#d7e3ff', '#001b3f'],
  amber: ['#ffdea7', '#281800'],
  grey: ['#e1e2ec', '#44474e'],
};
export const states = {
  passing: ['passing', 'green'],
  failing: ['failing', 'red'],
  running: ['running', 'blue'],
  queued: ['queued', 'amber'],
  waiting: ['waiting', 'amber'],
  cancelled: ['cancelled', 'grey'],
  timed_out: ['timed out', 'red'],
  action_required: ['action required', 'amber'],
  neutral: ['neutral', 'grey'],
  skipped: ['skipped', 'grey'],
  stale: ['stale', 'grey'],
  no_runs: ['no runs', 'grey'],
  unknown: ['unknown', 'grey'],
  unavailable: ['unavailable', 'grey'],
};

const conclusions = {
  success: 'passing', failure: 'failing', cancelled: 'cancelled',
  timed_out: 'timed_out', action_required: 'action_required',
  neutral: 'neutral', skipped: 'skipped', stale: 'stale',
};

export function stateFromRun(run) {
  switch (run.status) {
    case 'in_progress': return 'running';
    case 'queued':
    case 'requested':
    case 'pending': return 'queued';
    case 'waiting': return 'waiting';
    case 'completed':
      return Object.hasOwn(conclusions, run.conclusion)
        ? conclusions[run.conclusion] : 'unknown';
    default: return 'unknown';
  }
}

export function stateFromPayload(payload) {
  if (!Array.isArray(payload?.workflow_runs)) throw new Error('Invalid workflow response');
  if (payload.workflow_runs.length === 0) return 'no_runs';
  const [run] = payload.workflow_runs;
  if (!run || typeof run !== 'object' || Array.isArray(run)) {
    throw new Error('Invalid workflow run');
  }
  // Verify the scope even if GitHub ever changes its query handling.
  if (run.head_branch !== 'main' || run.event !== 'push'
      || run.path !== '.github/workflows/ci.yml') {
    throw new Error('Unexpected workflow scope');
  }
  return stateFromRun(run);
}

export function stateFromOfficialBadge(svg) {
  if (!/<svg\b/.test(svg)) throw new Error('Invalid GitHub badge');
  const label = /<title>\s*CI - ([a-z_ -]+)\s*<\/title>/.exec(svg)?.[1].trim();
  if (!label) throw new Error('Invalid GitHub badge title');
  // Match the complete title. A future label must never become a passing result
  // because it merely contains the word "passing" or is not a known failure.
  const labels = {
    passing: 'passing', failing: 'failing', 'no status': 'unknown',
    pending: 'queued', queued: 'queued', waiting: 'waiting',
    'in progress': 'running', running: 'running', cancelled: 'cancelled',
    'timed out': 'timed_out', 'action required': 'action_required',
    neutral: 'neutral', skipped: 'skipped', stale: 'stale',
  };
  return Object.hasOwn(labels, label) ? labels[label] : 'unknown';
}

export function renderBadge(state) {
  if (!Object.hasOwn(states, state)) state = 'unknown';
  const [label, tone] = states[state];
  const [background, foreground] = tones[tone];
  const text = glyphs[label];
  const left = 55;
  const width = Math.ceil(left + text.width + 24);
  const title = `CI (main, push): ${label}`;
  // Independently drawn Material capsules; no upstream badge code is copied.
  // Google Sans glyph outlines make the SVG independent of installed fonts.
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="30" viewBox="0 0 ${width} 30" role="img" aria-labelledby="title desc" data-status="${state}">
<title id="title">${title}</title>
<desc id="desc">GitHub CI status for pushes of ci.yml on main in HelixCopex/sloray-blog. Updates use a two-minute cache; GitHub's status badge and image proxy can add a delay.</desc>
<rect x="40" width="${width - 40}" height="30" rx="15" fill="${background}"/>
<rect width="${left}" height="30" rx="15" fill="#bdc7da"/>
<g aria-hidden="true" data-font-family="Google Sans">
<path transform="translate(${(left - glyphs.CI.width) / 2} 22)" fill="#27313f" d="${glyphs.CI.path}"/>
<path transform="translate(${left + 12} 22)" fill="${foreground}" d="${text.path}"/>
</g>
</svg>\n`;
}

function asHead(response, request) {
  return request.method === 'HEAD'
    ? new Response(null, { status: response.status, headers: response.headers })
    : response;
}

async function upstreamText(fetchImpl, url, headers) {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 5000);
  try {
    const response = await fetchImpl(url, {
      // Workers before 2026-12-22 do not support redirect: 'error'. Manual
      // returns 3xx responses, which the !ok guard rejects without following.
      headers, redirect: 'manual', signal: controller.signal,
    });
    if (!response.ok) throw new Error('GitHub unavailable');
    const body = await response.text();
    if (body.length > 100_000) throw new Error('GitHub response too large');
    return body;
  } finally {
    clearTimeout(timeout);
  }
}

export async function handleRequest(request, env = {}, {
  fetchImpl = (input, init) => globalThis.fetch(input, init),
  cache = globalThis.caches?.default,
} = {}) {
  const url = new URL(request.url);
  if (url.pathname !== '/' && url.pathname !== '/ci.svg') {
    return asHead(new Response('Not found\n', { status: 404 }), request);
  }
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    return new Response('Method not allowed\n', { status: 405, headers: { Allow: 'GET, HEAD' } });
  }

  // Queries never change the repository, workflow, branch or event.
  const key = new Request(new URL('/ci.svg', url), { method: 'GET' });
  try {
    const cached = await cache?.match(key);
    if (cached) return asHead(cached, request);
  } catch { /* An unavailable cache must not prevent a fresh status request. */ }

  let state;
  let available = false;
  let source = 'actions-api';
  try {
    const headers = {
      Accept: 'application/vnd.github+json',
      'X-GitHub-Api-Version': '2022-11-28',
      'User-Agent': 'sloray-readme-ci-badge',
    };
    // Optional server-side secret. It never enters a URL, SVG or response header.
    if (env.GITHUB_TOKEN) headers.Authorization = `Bearer ${env.GITHUB_TOKEN}`;
    const body = await upstreamText(fetchImpl, SOURCE, headers);
    state = stateFromPayload(JSON.parse(body));
    available = true;
  } catch {
    try {
      // GitHub's own badge is a separate, equally scoped live source that does
      // not consume the anonymous REST API quota. Its artwork is never embedded.
      const svg = await upstreamText(fetchImpl, OFFICIAL_SOURCE, {
        Accept: 'image/svg+xml', 'User-Agent': 'sloray-readme-ci-badge',
      });
      state = stateFromOfficialBadge(svg);
      available = true;
      source = 'github-badge';
    } catch {
      // Neither an upstream failure nor a malformed badge implies passing.
      state = 'unavailable';
      source = 'unavailable';
      console.warn('CI badge sources unavailable');
    }
  }

  const response = new Response(renderBadge(state), {
    headers: {
      'Content-Type': 'image/svg+xml; charset=utf-8',
      'Cache-Control': available
        ? `public, max-age=${CACHE_SECONDS}, s-maxage=${CACHE_SECONDS}, must-revalidate`
        : 'no-store',
      'X-Content-Type-Options': 'nosniff',
      'X-CI-Source': source,
      'Content-Security-Policy': "default-src 'none'; style-src 'none'; sandbox",
    },
  });
  if (available) {
    try { await cache?.put(key, response.clone()); }
    catch { /* Cache writes are optional; the current response is still valid. */ }
  }
  return asHead(response, request);
}

export default { fetch: handleRequest };
