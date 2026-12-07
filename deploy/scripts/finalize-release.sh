#!/usr/bin/env bash
# Turn a built web/dist tree into the release payload the installer accepts.
#
# Called by deploy/cd/package-release.sh (CI builder) and
# deploy/scripts/deploy-on-vps.sh (source build) so both produce one contract.
# The binary decides the flavour: a native renderer answers
# `render-worker --print-version`, and only then may the Node worker artifacts
# be deleted. An older binary keeps the v1.1.x layout and its Node runtime.
set -euo pipefail

finalize_release() {
  local stage="$1" binary="${2:-$1/bin/sloray}" dist="$1/web/dist" server="$1/web/dist/server" version format name
  [[ -d "$stage" && -d "$dist" && -d "$server" ]] || return 1
  [[ -x "$binary" ]] || return 1
  if version="$("$binary" render-worker --print-version 2>/dev/null)" \
     && [[ "$version" =~ ^[a-f0-9]{64}$ ]]; then
    # Node-free native package. The stamp comes from the binary that will run in
    # production; never recompute it here.
    printf '%s\n' "$version" > "$server/render-worker.version"
    if format="$("$binary" render-worker --print-reader-format 2>/dev/null)"; then
      [[ "$format" =~ ^[1-9][0-9]{0,3}$ ]] || {
        printf '[finalize] 错误: 读端格式无效：%s\n' "$format" >&2
        return 1
      }
      printf '%s\n' "$format" > "$server/render-reader.format"
    else
      printf '1\n' > "$server/render-reader.format"
    fi
    rm -rf -- "$server/chunks" "$server/entry.mjs"
    for name in "$server"/*.mjs; do
      [[ ! -e "$name" ]] || rm -f -- "$name"
    done
    printf 'rust-v1\n' > "$stage/deploy/render-profile"
    printf '[finalize] node-free native payload, renderer=%s\n' "$version"
  else
    # Legacy v1.1.x layout: the runtime still starts Node workers, so keep the
    # Vite-produced workers and their version stamp intact.
    for name in render-worker.mjs render-worker.version render-reader.format embed-worker.mjs; do
      [[ -s "$server/$name" ]] || {
        printf '[finalize] 错误: 旧布局缺少 %s，且二进制不支持原生渲染\n' "$name" >&2
        return 1
      }
    done
    rm -f -- "$stage/deploy/render-profile"
    printf '[finalize] legacy Node worker payload\n'
  fi
  # The package never carries frontend dependencies or source maps.
  find "$dist" -type d -name node_modules -prune -exec rm -rf -- {} +
  find "$dist" -type f -name '*.map' -delete
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  finalize_release "${1:?usage: finalize-release.sh <stage> [binary]}"
fi
