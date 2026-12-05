#!/usr/bin/env bash
# Loaded by the installer, rollout and CD health check. Only root writes the
# host enrollment and live proxy markers; a signed release supplies capability.

native_web_target() {
  [[ -f "$ROOT/.enable-native-web" && -f "$1/deploy/web-profile" ]] &&
    [[ "$(<"$1/deploy/web-profile")" == native-v1 ]]
}

native_web_live() {
  [[ -f "$ROOT/.native-web" ]]
}

# Journal before making candidate HTML reachable. Recovery can then keep its
# hashed assets even if the cutover process dies immediately after promotion.
record_native_exposure() {
  local journal="$ROOT/.activation"
  [[ -d "$journal" && ! -L "$journal" && -f "$journal/target" && "$(<"$journal/target")" == "$1" ]] || return 1
  touch "$journal/web-exposed" || return 1
  sync -f "$journal" || return 1
}

switch_web_mode() {
  case "$1" in
    native) [[ ! -L "$ROOT/.native-web" ]] && touch -- "$ROOT/.native-web" || return 1 ;;
    legacy) rm -f -- "$ROOT/.native-web" || return 1 ;;
    *) return 1 ;;
  esac
  # Persist the directory entry before completing the activation journal.
  sync -f "$ROOT" || return 1
}
