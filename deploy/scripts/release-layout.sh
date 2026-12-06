#!/usr/bin/env bash
# The only historical package the Axum-only installer can hand traffic back to.
BASELINE_COMMIT=975eb44296eb236b91741cc74f5cfc9d2f41cf10
BASELINE_DIGEST=f346999e5b4386b4ad8a7e6ba4d6006bbc7169ca66e5e0a812494bad368d98f3

release_layout() {
  local release="$1" dist="$1/web/dist" name
  [[ -s "$release/VERSION" && -x "$release/bin/sloray" && -s "$dist/server/native-shell/home.html" \
    && -d "$dist/client/_astro" ]] || return 1
  for name in render-worker.mjs render-worker.version render-reader.format embed-worker.mjs; do
    [[ -s "$dist/server/$name" ]] || return 1
  done
  if [[ -e "$release/deploy/web-profile" || -e "$dist/server/entry.mjs" || -e "$release/deploy/systemd/sloray-web.service.in" ]]; then
    [[ "$(<"$release/VERSION")" == v1.0.0 && -s "$release/COMMIT" \
       && "$(<"$release/COMMIT")" == "$BASELINE_COMMIT" \
       && -s "$release/deploy/web-profile" && "$(<"$release/deploy/web-profile")" == native-v1 \
       && -s "$dist/server/entry.mjs" && -s "$release/deploy/systemd/sloray-web.service.in" ]] || return 1
    printf 'baseline\n'
  else
    printf 'native\n'
  fi
}

baseline_is_installed() {
  [[ -s "$1/.archive-sha256" && "$(<"$1/.archive-sha256")" == "$BASELINE_DIGEST" ]]
}
