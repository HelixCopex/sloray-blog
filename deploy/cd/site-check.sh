#!/usr/bin/env bash
set -euo pipefail
operation="${1:?health operation}"
ROOT="${SLORAY_ROOT:-/srv/sloray}"
HERE="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=deploy/scripts/render-compat.sh
source "$HERE/installer/render-compat.sh"
# shellcheck source=deploy/scripts/release-layout.sh
source "$HERE/installer/release-layout.sh"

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

proxy_ready() {
  local mode
  mode="$(curl --noproxy '*' -fsS --connect-timeout 3 --max-time 5 \
    --resolve blog.sloray.com:443:127.0.0.1 https://blog.sloray.com/__sloray_native)"
  [[ "$mode" == native ]]
}

health() {
  health_core
  proxy_ready
  if systemctl is-active --quiet sloray-web || systemctl is-enabled --quiet sloray-web; then return 1; fi
  probe http://127.0.0.1:8080/
  probe http://127.0.0.1:8081/
  public_health
}

guard() {
  if [[ "${SLORAY_OPERATOR_ROLLBACK:-0}" != 1 ]]; then
    "$HERE/server.py" refs "${SLORAY_RELEASE_COMMIT:?}" "${SLORAY_RELEASE_VERSION:?}"
  fi
}

case "$operation" in
  guard) guard ;;
  renderer) active_renderer "$2" ;;
  api) wait_probe "http://127.0.0.1:$2/readyz" ;;
  health) health ;;
  proxy-ready) proxy_ready ;;
  verify)
    health
    [[ "$(active_renderer "$2")" == "$(cat "$2/web/dist/server/render-worker.version")" ]]
    ;;
  evidence)
    health
    stamp="$(active_renderer "$ROOT/current")"
    [[ "$stamp" == "$(<"$ROOT/current/web/dist/server/render-worker.version")" ]]
    printf 'native 8080=ready 8081=ready renderer=%s\n' "$stamp"
    ;;
  complete)
    health_core
    complete_renderer "$2"
    guard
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
            worker="$(dirname "$stamp")/render-worker.mjs"
            [[ -s "$worker" ]] || worker=""
            activate_renderer "$2" "$worker"
            exit
          fi
        done
        exit 1
      fi
    fi
    ;;
  *) exit 2 ;;
esac
