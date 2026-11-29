// Keep provisioning usable before the application or its dependencies are installed.
const version = process.versions.node;
const [major, minor, patch] = version.split('.').map(Number);
if (version.includes('-') || major < 22 || (major === 22 && (minor < 23 || (minor === 23 && patch < 4)))) {
  console.error(`Astro 需要 Node ≥ 22.23.4，当前版本为 ${version}`);
  process.exitCode = 1;
}
