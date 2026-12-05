#!/usr/bin/env bash
set -euo pipefail
operation="${1:?health operation}"
ROOT="${SLORAY_ROOT:-/srv/sloray}"
HERE="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=deploy/scripts/render-compat.sh
source "$HERE/installer/render-compat.sh"
# shellcheck source=deploy/scripts/web-profile.sh
source "$HERE/installer/web-profile.sh"

probe() {
  local response
  response="$(curl --noproxy '*' -sS --connect-timeout 3 --max-time 5 -o /dev/null -w '%{http_code}' "$@")"
  [[ "$response" == 200 ]]
}

wait_probe() {
  local url="$1" deadline=$((SECONDS + 30))
  until probe "$url"; do
    (( SECONDS < deadline )) || return 1
    sleep 1
  done
}

health_core() {
  systemctl is-active --quiet sloray@8080
  systemctl is-active --quiet sloray@8081
  systemctl is-active --quiet sloray-render
  systemctl is-active --quiet sloray-worker.timer
  probe http://127.0.0.1:8080/readyz
  probe http://127.0.0.1:8081/readyz
}

public_health() {
  for path in / /readyz; do
    probe --resolve blog.sloray.com:443:127.0.0.1 "https://blog.sloray.com$path"
  done
}

proxy_mode() {
  local want=legacy mode
  if native_web_live; then want=native; fi
  mode="$(curl --noproxy '*' -fsS --connect-timeout 3 --max-time 5 \
    --resolve blog.sloray.com:443:127.0.0.1 https://blog.sloray.com/__sloray_web_mode)"
  [[ "$mode" == "$want" ]]
}

legacy_health() {
  systemctl is-active --quiet sloray-web
  probe http://127.0.0.1:4321/
}

health() {
  health_core
  if native_web_live; then
    proxy_mode
    if systemctl is-active --quiet sloray-web; then return 1; fi
    probe http://127.0.0.1:8080/
    probe http://127.0.0.1:8081/
  else
    legacy_health
    if [[ -f "$ROOT/.enable-native-web" ]]; then proxy_mode; fi
  fi
  public_health
}

active_renderer() {
  local status
  status="$(render_admin "$1" status --entry "$1/web/dist/server/render-worker.mjs")"
  [[ "$status" =~ (^|[[:space:]])active=([a-f0-9]{64}|-)([[:space:]]|$) ]] || return 1
  printf '%s\n' "${BASH_REMATCH[2]}"
}

guard() {
  if [[ "${SLORAY_OPERATOR_ROLLBACK:-0}" != 1 ]]; then
    "$HERE/server.py" refs "${SLORAY_RELEASE_COMMIT:?}" "${SLORAY_RELEASE_VERSION:?}"
  fi
}

activate_renderer() {
  local release="$1" entry="$2" deadline=$((SECONDS + 600))
  until render_admin "$release" activate --entry "$entry"; do
    (( SECONDS < deadline )) || return 1
    systemctl is-active --quiet sloray-render || return 1
    sleep 10
  done
}

wait_coverage() {
  local release="$1" entry="$2" deadline=$((SECONDS + 600))
  until render_admin "$release" check-coverage --entry "$entry"; do
    (( SECONDS < deadline )) || return 1
    systemctl is-active --quiet sloray-render || return 1
    sleep 10
  done
}

case "$operation" in
  guard) guard ;;
  renderer) active_renderer "$2" ;;
  api) wait_probe "http://127.0.0.1:$2/readyz" ;;
  health) health ;;
  proxy-mode) proxy_mode ;;
  legacy-web) wait_probe http://127.0.0.1:4321/ ;;
  rollout) "$HERE/installer/rollout.sh" ;;
  restart) "$HERE/installer/rollout.sh" --no-migrate ;;
  verify)
    health
    [[ "$(active_renderer "$2")" == "$(cat "$2/web/dist/server/render-worker.version")" ]]
    ;;
  complete)
    health_core
    entry="$2/web/dist/server/render-worker.mjs"
    if [[ "$(active_renderer "$2")" != "$(cat "$2/web/dist/server/render-worker.version")" ]]; then
      render_admin "$2" prepare --entry "$entry"
      activate_renderer "$2" "$entry"
    fi
    if native_web_target "$2"; then
      probe http://127.0.0.1:8080/
      probe http://127.0.0.1:8081/
      if ! native_web_live; then wait_coverage "$2" "$entry"; fi
      proxy_mode
      guard
      record_native_exposure "$2"
      switch_web_mode native
      proxy_mode
      public_health
      systemctl disable --now sloray-web
    fi
    health
    ;;
  restore)
    health
    if [[ "$(active_renderer "$2")" != "$3" ]]; then
      if [[ "$3" == - ]]; then
        render_admin "$2" disable
      else
        [[ "$3" =~ ^[a-f0-9]{64}$ ]]
        for stamp in "$ROOT"/releases/*/web/dist/server/render-worker.version; do
          if [[ -f "$stamp" && "$(cat "$stamp")" == "$3" ]]; then
            activate_renderer "$2" "$(dirname "$stamp")/render-worker.mjs"
            exit
          fi
        done
        exit 1
      fi
    fi
    ;;
  *) exit 2 ;;
esac
