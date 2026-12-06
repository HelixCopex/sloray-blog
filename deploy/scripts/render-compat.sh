#!/usr/bin/env bash
# Shared by package installation and atomic release switching.
run_release() {
  local release="$1"
  shift
  systemd-run --quiet --wait --pipe --collect \
    --property=User=sloray --property=Group=sloray \
    --property="EnvironmentFile=-${SLORAY_ENV_FILE:-/etc/sloray/api.env}" \
    --setenv="SLORAY_CONFIG_FILE=${SLORAY_SHARED:-$ROOT/shared}/config.json" \
    "$release/bin/sloray" "$@"
}

render_admin() {
  local release="$1"
  shift
  run_release "$release" render "$@"
}

release_database_configured() {
  local config="${SLORAY_SHARED:-$ROOT/shared}/config.json" env_file="${SLORAY_ENV_FILE:-/etc/sloray/api.env}"
  [[ -f "$config" ]] || { [[ -f "$env_file" ]] && grep -Eq '^SLORAY_DATABASE_URL=.+' "$env_file"; }
}

active_renderer() {
  local status
  status="$(render_admin "$1" status --entry "$1/web/dist/server/render-worker.mjs")"
  [[ "$status" =~ (^|[[:space:]])active=([a-f0-9]{64}|-)([[:space:]]|$) ]] || return 1
  printf '%s\n' "${BASH_REMATCH[2]}"
}

activate_renderer() {
  local release="$1" entry="$2" deadline=$((SECONDS + 600))
  until render_admin "$release" activate --entry "$entry"; do
    (( SECONDS < deadline )) || return 1
    systemctl is-active --quiet sloray-render || return 1
    sleep 10
  done
}

complete_renderer() {
  local release="$1" entry active
  entry="$release/web/dist/server/render-worker.mjs"
  active="$(active_renderer "$release")" || return 1
  if [[ "$active" != "$(<"$release/web/dist/server/render-worker.version")" ]]; then
    render_admin "$release" prepare --entry "$entry"
    activate_renderer "$release" "$entry"
  fi
}

# Checks take place before touching current or restoring an older reader.
check_render_reader() {
  local inspector="$1" target="$2" format
  if ! release_database_configured; then return 0; fi
  [[ -f "$inspector/web/dist/server/render-reader.format" && -f "$target/web/dist/server/render-reader.format" ]] || return 1
  format="$(<"$target/web/dist/server/render-reader.format")"
  [[ "$format" =~ ^[1-9][0-9]{0,3}$ ]] || return 1
  render_admin "$inspector" check-reader --format "$format"
}
