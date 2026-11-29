// Compare the Rust comment verification profiles with the pinned upstream browser engine.
import { createRequire } from 'node:module';
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, readdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve, join } from 'node:path';
import { spawnSync } from 'node:child_process';

const root = resolve(process.argv[2]);
const upstream = createRequire(join(root, 'server-node/index.js'));
if (upstream('./package.json').version !== '1.53.0') throw new Error('Expected FCaptcha 1.53.0');
const core = upstream('./engine');
const { detectInputForensics } = upstream('./inputforensics');
const corpus = join(root, 'bench/corpus/captured');
const samples = [];
const fingerprint = createHash('sha256');
for (const file of readdirSync(corpus).filter((f) => f.endsWith('.json')).sort()) {
  const raw = readFileSync(join(corpus, file), 'utf8').replaceAll('\r\n', '\n');
  fingerprint.update(file + '\0' + raw + '\0');
  for (const row of JSON.parse(raw)) {
    const widget = row.capture?.endpoint !== '/api/score';
    const s = row.signals;
    const ua =
      Object.entries(row.headers || {}).find(([k]) => k.toLowerCase() === 'user-agent')?.[1] ?? '';
    core.setInteractionMode(s, widget);
    const detections = [
      ...core.detectVisionAI(s),
      ...core.detectHeadless(s, ua),
      ...core.detectStealthArtifacts(s),
      ...core.detectAutomation(s),
      ...core.detectCDP(s),
      ...core.detectBehavioral(s),
      ...detectInputForensics(s),
      ...core.detectTouchAuthenticity(s, ua),
      ...core.detectSensorEntropy(s, ua),
      ...core.detectTouchKinematics(s),
      ...core.detectCanvasStability(s),
    ];
    const score = core.applyCorroborationFloor(
      core.applyDispositiveFloor(
        core.calculateFinalScore(core.calculateCategoryScores(detections)),
        detections,
      ),
      detections,
    );
    const capture = widget ? 'checkbox' : row.capture.mode;
    samples.push({ id: row.id, label: row.label, capture, signals: s, ua, score });
  }
}
// The CI checkout pins FCaptcha a6f4ac33. Also verify local exports and partial checkouts.
if (fingerprint.digest('hex') !== '3b7cfcff794785ebf947b99648a296e6e098bc5f2604fcf8243afee958613475') {
  throw new Error('Expected the complete, unmodified captured corpus from FCaptcha a6f4ac33');
}
const tmp = mkdtempSync(join(tmpdir(), 'sloray-corpus-'));
try {
  const fixture = join(tmp, 'reference.json');
  writeFileSync(fixture, JSON.stringify(samples));
  const result = spawnSync(
    'cargo',
    [
      'test',
      '--locked',
      '-p',
      'sloray-captcha',
      'capture_reference',
      '--',
      '--ignored',
      '--nocapture',
    ],
    {
      env: { ...process.env, SLORAY_CAPTCHA_CORPUS: fixture },
      stdio: 'inherit',
    },
  );
  process.exitCode = result.status ?? 1;
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
