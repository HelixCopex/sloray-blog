// Compare the Rust comment verification profiles with the pinned upstream browser engine.
import { createRequire } from 'node:module';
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
for (const file of readdirSync(corpus).filter((f) => f.endsWith('.json'))) {
  for (const row of JSON.parse(readFileSync(join(corpus, file), 'utf8'))) {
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
    samples.push({ id: row.id, label: row.label, widget, signals: s, ua, score });
  }
}
if (!samples.length) throw new Error('No captures');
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
