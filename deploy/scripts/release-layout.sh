#!/usr/bin/env bash
# Release layouts this installer understands.
#
#   baseline  the pinned, signed v1.0.0 package that still carries an Astro HTTP
#             entry and therefore needs the legacy web unit. It is the only
#             historical package the Axum-only installer can hand traffic back to.
#   native    the current package. Two native flavours share this name:
#               * legacy-native: v1.1.x, still ships render-worker.mjs /
#                 embed-worker.mjs and needs a Node runtime on the host;
#               * node-free: deploy/render-profile says rust-v1, all rendering and
#                 preview run inside bin/sloray, and no .mjs/chunks are shipped.
#             Keeping one name keeps install/activation callers unchanged while
#             the marker and the absence of .mjs identify the node-free flavour.
BASELINE_COMMIT=975eb44296eb236b91741cc74f5cfc9d2f41cf10
BASELINE_DIGEST=f346999e5b4386b4ad8a7e6ba4d6006bbc7169ca66e5e0a812494bad368d98f3

release_layout() {
  local release="$1" dist="$1/web/dist" name stamp
  [[ -s "$release/VERSION" && -x "$release/bin/sloray" && -s "$dist/server/native-shell/home.html" \
    && -d "$dist/client/_astro" ]] || return 1
  if [[ -e "$release/deploy/web-profile" || -e "$dist/server/entry.mjs" || -e "$release/deploy/systemd/sloray-web.service.in" ]]; then
    [[ "$(<"$release/VERSION")" == v1.0.0 && -s "$release/COMMIT" \
       && "$(<"$release/COMMIT")" == "$BASELINE_COMMIT" \
       && -s "$release/deploy/web-profile" && "$(<"$release/deploy/web-profile")" == native-v1 \
       && -s "$dist/server/entry.mjs" && -s "$release/deploy/systemd/sloray-web.service.in" ]] || return 1
    for name in render-worker.mjs render-worker.version render-reader.format embed-worker.mjs; do
      [[ -s "$dist/server/$name" ]] || return 1
    done
    printf 'baseline\n'
  elif [[ -e "$release/deploy/render-profile" ]]; then
    # Node-free native package. Refuse a half-converted tree: the marker must
    # match, both stamps must be present and valid, and no Node worker output
    # may leak into the signed package.
    [[ -s "$release/deploy/render-profile" \
       && "$(<"$release/deploy/render-profile")" == rust-v1 ]] || return 1
    for name in render-worker.version render-reader.format; do
      [[ -s "$dist/server/$name" ]] || return 1
    done
    stamp="$(<"$dist/server/render-worker.version")"
    [[ "$stamp" =~ ^[a-f0-9]{64}$ ]] || return 1
    # Any positive reader format the binary advertises is acceptable; the
    # activation check compares it with the running reader.
    [[ "$(<"$dist/server/render-reader.format")" =~ ^[1-9][0-9]{0,3}$ ]] || return 1
    [[ ! -e "$dist/server/chunks" && ! -e "$dist/server/entry.mjs" ]] || return 1
    for name in "$dist/server"/*.mjs; do
      [[ ! -e "$name" ]] || return 1
    done
    printf 'native\n'
  else
    # v1.1.x native package: runtime Node still renders Markdown and previews.
    for name in render-worker.mjs render-worker.version render-reader.format embed-worker.mjs; do
      [[ -s "$dist/server/$name" ]] || return 1
    done
    printf 'native\n'
  fi
}

release_node_free() {
  [[ -s "$1/deploy/render-profile" && "$(<"$1/deploy/render-profile")" == rust-v1 ]]
}

baseline_is_installed() {
  [[ -s "$1/.archive-sha256" && "$(<"$1/.archive-sha256")" == "$BASELINE_DIGEST" ]]
}
