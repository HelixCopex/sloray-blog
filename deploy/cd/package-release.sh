#!/usr/bin/env bash
# Runs in the pinned release builder. /source is a disposable checkout.
set -euo pipefail
umask 022
commit="${1:?expected source commit}"
[[ "$commit" =~ ^[0-9a-f]{40}$ ]]
cd /source
[[ "$(git -c safe.directory=/source rev-parse HEAD)" == "$commit" ]]
[[ -z "$(git -c safe.directory=/source status --porcelain --untracked-files=no)" ]]

apt-get update -qq
apt-get install --yes --quiet --no-install-recommends python3

work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
node_archive=node-v26.13.1-linux-x64.tar.xz
curl -fsSL --retry 3 --connect-timeout 10 --max-time 180 \
  "https://nodejs.org/dist/v26.13.1/$node_archive" -o "$work/$node_archive"
(cd "$work" && printf '%s  %s\n' 5c063e46bab0fbc1c17cc445d7ff129cbdcd0471be6ed83b6ab864f8143bc864 "$node_archive" | sha256sum -c --strict)
tar -xJf "$work/$node_archive" -C "$work"
export PATH="$work/node-v26.13.1-linux-x64/bin:$PATH"
# shellcheck source=deploy/scripts/verified-toolchain.sh
source /verified-toolchain.sh
unpack_verified_pnpm amd64 "$work" "$work/pnpm"
export PATH="$work/pnpm:$PATH"
test "$(pnpm --version)" = 12.9.1
export SOURCE_DATE_EPOCH
SOURCE_DATE_EPOCH="$(git -c safe.directory=/source log -1 --format=%ct)"

version="$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml","rb"))["workspace"]["package"]["version"])')"
[[ "$version" =~ ^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$ ]]
export RUSTUP_TOOLCHAIN=1.98.1 CARGO_BUILD_JOBS=2 ASTRO_TELEMETRY_DISABLED=1
cargo build --release --locked --package sloray
# A native renderer answers --print-version without a database or config file.
# Only then can the Astro build skip the Node reference workers; an older
# binary still needs them, so decide before the frontend build starts.
native_renderer=0
if ./target/release/sloray render-worker --print-version >/dev/null 2>&1; then
  native_renderer=1
  export SLORAY_REFERENCE_ARTIFACTS=0
fi
(
  cd web
  pnpm install --frozen-lockfile
  NODE_ENV=production SLORAY_PUBLIC_SITE_URL=https://blog.sloray.com pnpm run build
)

stage="$work/stage/v$version"
install -d "$stage/bin" "$stage/web"
install -m 0755 target/release/sloray "$stage/bin/sloray"
cp -r web/dist "$stage/web/"
cp -r deploy docs README*.md CONTRIBUTING.md AGENTS.md LICENSE deny.toml "$stage/"
install -D -m 0644 web/public/still-ray.svg "$stage/web/public/still-ray.svg"
# shellcheck source=deploy/scripts/finalize-release.sh
source "$stage/deploy/scripts/finalize-release.sh"
finalize_release "$stage"
if (( native_renderer )); then
  [[ -s "$stage/deploy/render-profile" ]]
  [[ ! -e "$stage/web/dist/server/chunks" ]]
  if compgen -G "$stage/web/dist/server/*.mjs" >/dev/null; then
    printf '原生发布包仍含 Node 渲染产物\n' >&2
    exit 1
  fi
  [[ ! -e "$stage/deploy/systemd/sloray-web.service.in" ]]
else
  [[ ! -e "$stage/deploy/render-profile" ]]
fi
find "$stage" -type d -name __pycache__ -prune -exec rm -rf -- {} +
printf 'v%s\n' "$version" > "$stage/VERSION"
printf '%s\n' "$commit" > "$stage/COMMIT"
# shellcheck source=deploy/scripts/release-layout.sh
source "$stage/deploy/scripts/release-layout.sh"
[[ "$(release_layout "$stage")" == native ]]
# The manifest covers every file except itself.
# shellcheck disable=SC2094
(cd "$stage" && find . -type f ! -path ./SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
tar --sort=name --mtime="@$SOURCE_DATE_EPOCH" --numeric-owner --owner=0 --group=0 \
  -C "$work/stage" -cf - "v$version" | gzip -n > /out/sloray-linux-amd64.tar.gz

python3 "$stage/deploy/scripts/validate-release.py" --archive /out/sloray-linux-amd64.tar.gz
mkdir "$work/unpacked"
tar --no-same-owner --no-same-permissions -xzf /out/sloray-linux-amd64.tar.gz -C "$work/unpacked"
release="$work/unpacked/v$version"
(cd "$release" && sha256sum --strict --check --quiet SHA256SUMS)
python3 "$stage/deploy/scripts/validate-release.py" --directory "$release" --sealed
python3 /builder/smoke-package.py "$release" "$version"
printf 'PASS %s %s Debian 12 amd64\n' "$version" "$commit"
