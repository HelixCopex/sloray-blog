import assert from 'node:assert/strict';
import test from 'node:test';
import worker, { CACHE_SECONDS, OFFICIAL_SOURCE, SOURCE, handleRequest, renderBadge, stateFromOfficialBadge, stateFromPayload, stateFromRun, states } from './ci.mjs';

const run = (overrides = {}) => ({
  path: '.github/workflows/ci.yml', head_branch: 'main', event: 'push',
  status: 'completed', conclusion: 'success', ...overrides,
});
const payload = (overrides) => ({ workflow_runs: [run(overrides)] });
const request = (path = '/ci.svg', method = 'GET') => new Request(`https://badge.example${path}`, { method });
const json = (body) => new Response(JSON.stringify(body), { headers: { 'Content-Type': 'application/json' } });
const serve = (fetchImpl, req = request(), extra = {}) => handleRequest(req, {}, { fetchImpl, cache: undefined, ...extra });

test('maps every documented conclusion without treating non-success as passing', () => {
  for (const [conclusion, expected] of Object.entries({
    success: 'passing', failure: 'failing', cancelled: 'cancelled',
    timed_out: 'timed_out', action_required: 'action_required', neutral: 'neutral',
    skipped: 'skipped', stale: 'stale',
  })) {
    assert.equal(stateFromRun(run({ conclusion })), expected);
  }
  for (const conclusion of [null, undefined, 'new_future_result', '__proto__', 'constructor']) {
    assert.equal(stateFromRun(run({ conclusion })), 'unknown');
  }
});

test('shows the active run, regardless of a previous success conclusion', () => {
  for (const [status, expected] of Object.entries({
    in_progress: 'running', queued: 'queued', requested: 'queued',
    pending: 'queued', waiting: 'waiting', new_future_status: 'unknown',
  })) assert.equal(stateFromRun(run({ status })), expected);
});

test('requires the expected workflow, branch and event', () => {
  assert.equal(stateFromPayload(payload()), 'passing');
  for (const override of [{ head_branch: 'dev' }, { event: 'pull_request' }, { path: '.github/workflows/docs.yml' }]) {
    assert.throws(() => stateFromPayload(payload(override)), /scope/);
  }
  assert.equal(stateFromPayload({ workflow_runs: [] }), 'no_runs');
  for (const value of [{}, { workflow_runs: null }, null]) {
    assert.throws(() => stateFromPayload(value), /Invalid/);
  }
  for (const entry of [null, false, 0, '', [], {}]) {
    assert.throws(() => stateFromPayload({ workflow_runs: [entry] }), /Invalid|scope/);
  }
});

test('every state produces a self-contained, 30px, rounded SVG with outlined labels', () => {
  for (const state of Object.keys(states)) {
    const svg = renderBadge(state);
    assert.match(svg, new RegExp(`data-status="${state}"`));
    assert.match(svg, /height="30"/);
    assert.match(svg, /rx="15"/);
    assert.match(svg, /<title id="title">CI \(main, push\): /);
    assert.match(svg, /data-font-family="Google Sans"/);
    assert.equal((svg.match(/<path /g) ?? []).length, 2);
    assert.doesNotMatch(svg, /<script|<image|<text|<foreignObject|href=|url\(|@font-face/i);
    assert.doesNotMatch(svg, /undefined|NaN/);
  }
  const unknown = renderBadge('<script>');
  assert.match(unknown, /data-status="unknown"/);
  assert.doesNotMatch(unknown, /<script>/i);
});

test('official badge fallback uses the complete status title, never substring matching', () => {
  for (const [label, expected] of Object.entries({
    passing: 'passing', failing: 'failing', 'no status': 'unknown',
    'in progress': 'running', cancelled: 'cancelled',
    'not passing': 'unknown', 'future conclusion': 'unknown',
  })) {
    assert.equal(stateFromOfficialBadge(`<svg><title>CI - ${label}</title></svg>`), expected);
  }
  for (const body of ['<svg><title>Docs - passing</title></svg>', '<svg><text>passing</text></svg>', 'not SVG']) {
    assert.throws(() => stateFromOfficialBadge(body), /Invalid/);
  }
});

test('API failure uses the same main/push official source without sending a token', async () => {
  const calls = [];
  const response = await handleRequest(request('/ci.svg?branch=dev'), { GITHUB_TOKEN: 'unit-secret' }, {
    cache: undefined,
    fetchImpl: async (url, options) => {
      calls.push(url);
      if (url === SOURCE) return new Response('rate limited', { status: 403 });
      assert.equal(url, OFFICIAL_SOURCE);
      assert.equal(new URL(url).searchParams.get('branch'), 'main');
      assert.equal(new URL(url).searchParams.get('event'), 'push');
      assert.equal(options.headers.Authorization, undefined);
      return new Response('<svg><title>CI - failing</title></svg>');
    },
  });
  assert.deepEqual(calls, [SOURCE, OFFICIAL_SOURCE]);
  assert.equal(response.headers.get('X-CI-Source'), 'github-badge');
  assert.match(await response.text(), /data-status="failing"/);
});

test('queries only the latest main push run and does not forward request parameters', async () => {
  let calls = 0;
  const response = await serve(async (url, options) => {
    calls++;
    assert.equal(url, SOURCE);
    const parsed = new URL(url);
    assert.equal(parsed.searchParams.get('branch'), 'main');
    assert.equal(parsed.searchParams.get('event'), 'push');
    assert.equal(parsed.searchParams.get('per_page'), '1');
    assert.equal(options.redirect, 'manual');
    assert.ok(options.signal instanceof AbortSignal);
    assert.equal(options.headers.Authorization, undefined);
    return json(payload());
  }, request('/ci.svg?branch=dev&event=pull_request&url=https://untrusted.example'));
  assert.equal(calls, 1);
  assert.equal(response.status, 200);
  assert.match(response.headers.get('Content-Type'), /^image\/svg\+xml/);
  assert.equal(response.headers.get('X-Content-Type-Options'), 'nosniff');
  assert.match(response.headers.get('Cache-Control'), new RegExp(`max-age=${CACHE_SECONDS}`));
  assert.match(await response.text(), /data-status="passing"/);
});

test('never renders or caches passing when the upstream is unavailable or malformed', async () => {
  const failures = [
    async () => new Response(null, { status: 302, headers: { Location: 'https://untrusted.example' } }),
    async () => new Response('rate limited', { status: 403 }),
    async () => new Response('error', { status: 500 }),
    async () => { throw new DOMException('timed out', 'TimeoutError'); },
    async () => new Response('not JSON'),
    async () => json({ message: 'unexpected payload' }),
    async () => json(payload({ head_branch: 'dev' })),
    ...[null, false, 0, '', []].map(entry => async () => json({ workflow_runs: [entry] })),
    async () => new Response(' '.repeat(100_001)),
  ];
  for (const fetchImpl of failures) {
    let writes = 0;
    const response = await serve(fetchImpl, request(), {
      cache: { match: async () => undefined, put: async () => { writes++; } },
    });
    assert.equal(response.headers.get('Cache-Control'), 'no-store');
    const svg = await response.text();
    assert.match(svg, /data-status="unavailable"/);
    assert.doesNotMatch(svg, /data-status="passing"/);
    assert.equal(writes, 0);
  }
});

test('cache hits avoid extra GitHub requests and queries share the same key', async () => {
  const entries = new Map();
  const cache = {
    async match(key) { return entries.get(key.url)?.clone(); },
    async put(key, value) { entries.set(key.url, value); },
  };
  let calls = 0;
  const fetchImpl = async () => { calls++; return json(payload({ status: 'in_progress' })); };
  const first = await serve(fetchImpl, request('/ci.svg?first'), { cache });
  const second = await serve(fetchImpl, request('/?second'), { cache });
  assert.equal(calls, 1);
  assert.deepEqual([...entries.keys()], ['https://badge.example/ci.svg']);
  assert.equal(await first.text(), await second.text());
});

test('cache failures still serve a fresh result', async () => {
  const response = await serve(async () => json(payload({ conclusion: 'failure' })), request(), {
    cache: {
      match: async () => { throw new Error('cache unavailable'); },
      put: async () => { throw new Error('cache unavailable'); },
    },
  });
  assert.match(await response.text(), /data-status="failing"/);
});

test('HEAD has the same cache policy and no body, including on cache hits', async () => {
  const response = await serve(async () => json(payload()), request('/ci.svg', 'HEAD'));
  assert.equal(await response.text(), '');
  assert.match(response.headers.get('Content-Type'), /svg/);
  const cached = await serve(async () => { throw new Error('must not fetch'); }, request('/', 'HEAD'), {
    cache: { match: async () => new Response(renderBadge('passing')) },
  });
  assert.equal(await cached.text(), '');
});

test('unsupported routes and methods do not contact GitHub', async () => {
  const never = async () => { throw new Error('must not fetch'); };
  assert.equal((await serve(never, request('/favicon.ico'))).status, 404);
  assert.equal(await (await serve(never, request('/missing', 'HEAD'))).text(), '');
  const post = await serve(never, request('/ci.svg', 'POST'));
  assert.equal(post.status, 405);
  assert.equal(post.headers.get('Allow'), 'GET, HEAD');
});

test('an optional token stays in the upstream header and never reaches the SVG', async () => {
  const token = 'local-unit-test-token';
  const response = await handleRequest(request(), { GITHUB_TOKEN: token }, {
    cache: undefined,
    fetchImpl: async (url, options) => {
      assert.equal(url, SOURCE);
      assert.equal(options.headers.Authorization, `Bearer ${token}`);
      return json(payload());
    },
  });
  assert.ok(!(await response.text()).includes(token));
  assert.ok(!JSON.stringify([...response.headers]).includes(token));
});

test('the Worker entry accepts an execution context and binds the native fetch receiver', async (context) => {
  context.mock.method(globalThis, 'fetch', async function (url, options) {
    assert.equal(this, globalThis);
    assert.equal(url, SOURCE);
    assert.equal(options.redirect, 'manual');
    return json(payload());
  });
  const response = await worker.fetch(request(), {}, {
    waitUntil() {}, passThroughOnException() {},
  });
  assert.equal(response.status, 200);
  assert.match(await response.text(), /data-status="passing"/);
});
