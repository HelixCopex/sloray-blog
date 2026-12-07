#!/usr/bin/env bash
# The package contract must stay valid for both the legacy Node layout and the
# node-free native layout. Use stub binaries: this checks finalize-release.sh,
# not the renderer itself.
set -euo pipefail
WORK="$(mktemp -d)"
trap 'rm -rf -- "$WORK"' EXIT
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"

make_stage() {
  local stage="$WORK/$1" binary="$WORK/$1-bin"
  mkdir -p "$stage/bin" "$stage/deploy" "$stage/web/dist/server/native-shell" "$stage/web/dist/client/_astro"
  printf '#!/bin/sh\nexit 0\n' > "$stage/bin/sloray"
  chmod +x "$stage/bin/sloray"
  printf '<html></html>\n' > "$stage/web/dist/server/native-shell/home.html"
  printf 'export {};\n' > "$stage/web/dist/server/render-worker.mjs"
  printf 'export {};\n' > "$stage/web/dist/server/embed-worker.mjs"
  mkdir -p "$stage/web/dist/server/chunks"
  printf 'chunk\n' > "$stage/web/dist/server/chunks/a.mjs"
  printf '%064d\n' 1 > "$stage/web/dist/server/render-worker.version"
  printf '1\n' > "$stage/web/dist/server/render-reader.format"
  printf 'v1.2.0\n' > "$stage/VERSION"
  printf '%040d\n' 2 > "$stage/COMMIT"
  printf '%s\n' "$stage"
}

# shellcheck source=deploy/scripts/finalize-release.sh
source "$SCRIPT_DIR/finalize-release.sh"
# shellcheck source=deploy/scripts/release-layout.sh
source "$SCRIPT_DIR/release-layout.sh"

legacy="$(make_stage legacy)"
printf '#!/bin/sh\nexit 1\n' > "$WORK/legacy-bin"
chmod +x "$WORK/legacy-bin"
finalize_release "$legacy" "$WORK/legacy-bin"
[[ -s "$legacy/web/dist/server/render-worker.mjs" ]]
[[ -s "$legacy/web/dist/server/chunks/a.mjs" ]]
[[ ! -e "$legacy/deploy/render-profile" ]]
[[ "$(release_layout "$legacy")" == native ]]
echo 'PASS legacy binary keeps the v1.1.x Node worker layout'

native="$(make_stage native)"
cat > "$WORK/native-bin" <<SH
#!/bin/sh
if [ "\$2" = --print-reader-format ]; then
  echo 1
else
  printf '%s\\n' "$(printf '%064d' 7)"
fi
SH
chmod +x "$WORK/native-bin"
finalize_release "$native" "$WORK/native-bin"
[[ "$(<"$native/web/dist/server/render-worker.version")" == "$(printf '%064d' 7)" ]]
[[ "$(<"$native/web/dist/server/render-reader.format")" == 1 ]]
[[ "$(<"$native/deploy/render-profile")" == rust-v1 ]]
[[ ! -e "$native/web/dist/server/chunks" && ! -e "$native/web/dist/server/render-worker.mjs" \
   && ! -e "$native/web/dist/server/embed-worker.mjs" ]]
[[ "$(release_layout "$native")" == native ]]
release_node_free "$native"
echo 'PASS native binary emits the node-free payload with a single version source'

printf 'rust-v1\n' > "$native/deploy/render-profile"
printf 'export {};\n' > "$native/web/dist/server/render-worker.mjs"
if release_layout "$native" >/dev/null; then
  echo 'FAIL node-free release with a Node worker was accepted'
  exit 1
fi
echo 'PASS node-free layout rejects leaked Node workers'
echo '结果：全部通过'
