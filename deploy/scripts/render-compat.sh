#!/usr/bin/env bash
# Shared by package installation and atomic release switching.
render_admin() {
  local release="$1"
  shift
  systemd-run --quiet --wait --pipe --collect \
    --property=User=sloray --property=Group=sloray \
    --property="EnvironmentFile=-${SLORAY_ENV_FILE:-/etc/sloray/api.env}" \
    --setenv="SLORAY_CONFIG_FILE=${SLORAY_SHARED:-$ROOT/shared}/config.json" \
    "$release/bin/sloray" render "$@"
}

# Checks take place before touching current. An incompatible legacy reader can
# only take over after the database atomically verifies and drains the active view.
check_render_reader() {
  local inspector="$1" target="$2" format
  [[ -f "$inspector/web/dist/server/render-reader.format" ]] || return 0
  if [[ ! -f "${SLORAY_SHARED:-$ROOT/shared}/config.json" && ! -f "${SLORAY_ENV_FILE:-/etc/sloray/api.env}" ]]; then return 0; fi
  if [[ -f "$target/web/dist/server/render-reader.format" ]]; then
    format="$(cat "$target/web/dist/server/render-reader.format")"
    [[ "$format" =~ ^[1-9][0-9]{0,3}$ ]] || return 1
    render_admin "$inspector" check-reader --format "$format"
  else
    render_admin "$inspector" disable
  fi
}
