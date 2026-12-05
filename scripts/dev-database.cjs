// Identify the project cluster without printing or replacing any connection URI.
const { existsSync, readFileSync } = require('node:fs');
const { join } = require('node:path');
const { parseEnv } = require('node:util');

const [config, dbDir] = process.argv.slice(2);
try {
  const dotenv = existsSync('.env') ? parseEnv(readFileSync('.env', 'utf8')) : {};
  const override = process.env.SLORAY_DATABASE_URL ?? dotenv.SLORAY_DATABASE_URL;
  const saved = existsSync(config) ? JSON.parse(readFileSync(config, 'utf8')).database_url : null;
  const mode = process.env.SLORAY_DEV_DB_MODE ?? 'auto';
  if (mode !== 'auto' && mode !== 'external') throw new Error();
  let managed = false;
  if (mode === 'auto' && !override?.trim()) {
    if (!saved?.trim()) {
      managed = true;
    } else {
      const record = join(dbDir, 'port');
      const ports = [process.env.SLORAY_DEV_DB_PORT ?? '55432'];
      if (existsSync(record)) ports.push(readFileSync(record, 'utf8').trim());
      const url = new URL(saved);
      managed = ['postgres:', 'postgresql:'].includes(url.protocol) && url.hostname === '127.0.0.1'
        && url.username === 'sloray' && url.pathname === '/sloray'
        && ports.some(port => Number(port) === Number(url.port));
    }
  }
  console.log(managed ? 'managed' : 'external');
} catch {
  // Parsing errors can contain credentials. Do not print the original error.
  console.error('无法读取开发数据库配置。请检查 config.json、根目录 .env 和 SLORAY_DEV_DB_MODE（auto 或 external）。');
  process.exitCode = 1;
}
