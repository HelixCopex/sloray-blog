#!/usr/bin/env bash
set -euo pipefail
operation="${1:?health operation}"
ROOT="${SLORAY_ROOT:-/srv/sloray}"
HERE="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=deploy/scripts/render-compat.sh
source "$HERE/installer/render-compat.sh"

probe() {
  local response
  response="$(curl --noproxy '*' -sS --connect-timeout 3 --max-time 5 -o /dev/null -w '%{http_code}' "$@")"
  [[ "$response" == 200 ]]
}

api_health() {
  local port="$1" deadline=$((SECONDS + 30))
  until probe "http://127.0.0.1:$port/readyz"; do
    (( SECONDS < deadline )) || return 1
    sleep 1
  done
}

health() {
  systemctl is-active --quiet sloray@8080
  systemctl is-active --quiet sloray@8081
  systemctl is-active --quiet sloray-web
  systemctl is-active --quiet sloray-render
  systemctl is-active --quiet sloray-worker.timer
  probe http://127.0.0.1:8080/readyz
  probe http://127.0.0.1:8081/readyz
  probe http://127.0.0.1:4321/
  for path in / /readyz; do
    probe --resolve blog.sloray.com:443:127.0.0.1 "https://blog.sloray.com$path"
  done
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

case "$operation" in
  guard)
    if [[ "${SLORAY_OPERATOR_ROLLBACK:-0}" != 1 ]]; then
      "$HERE/server.py" refs "${SLORAY_RELEASE_COMMIT:?}" "${SLORAY_RELEASE_VERSION:?}"
    fi
    ;;
  renderer) active_renderer "$2" ;;
  api) api_health "$2" ;;
  health) health ;;
  restart) "$HERE/installer/rollout.sh" --no-migrate ;;
  verify)
    health
    [[ "$(active_renderer "$2")" == "$(cat "$2/web/dist/server/render-worker.version")" ]]
    ;;
  complete)
    health
    entry="$2/web/dist/server/render-worker.mjs"
    if [[ "$(active_renderer "$2")" != "$(cat "$2/web/dist/server/render-worker.version")" ]]; then
      render_admin "$2" prepare --entry "$entry"
      activate_renderer "$2" "$entry"
    fi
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
