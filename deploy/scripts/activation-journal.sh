#!/usr/bin/env bash
# Loaded by activate-release.sh while holding the host activation lock.

record_activation() {
  local name
  printf '%s\n' "$PREV" > "$SNAPSHOT/previous"
  # 与 $ROOT/previous 符号链接对应：崩溃恢复时要把它还原到激活前的目标。
  printf '%s\n' "${PREVIOUS_BEFORE:-}" > "$SNAPSHOT/previous-link"
  printf '%s\n' "$DEST" > "$SNAPSHOT/target"
  touch "$SNAPSHOT/native-only"
  for name in "${ENABLE_UNITS[@]}"; do
    if ! systemctl is-enabled --quiet "$name"; then
      printf '%s\n' "$name" >> "$SNAPSHOT/disabled"
    fi
  done
  "$CD_HOOK" renderer "$PREV" > "$SNAPSHOT/renderer"
  sync -f "$SNAPSHOT"
  mv -T -- "$SNAPSHOT" "$JOURNAL"
  SNAPSHOT="$JOURNAL"
  sync -f "$JOURNAL"
}

finish_activation() {
  local finished
  finished="$(mktemp -d "$ROOT/.finished.XXXXXXXX")" || return 1
  # Rename first; the existence of JOURNAL always means recovery is required.
  mv -T -- "$JOURNAL" "$finished" || return 1
  sync -f "$ROOT" || return 1
  rm -rf -- "$finished" || log "无法删除已完成的激活记录 $finished"
}

restore_activation() {
  local previous target renderer name previous_link=""
  [[ -d "$JOURNAL" && ! -L "$JOURNAL" ]] || return 1
  [[ -f "$JOURNAL/native-only" ]] || return 1
  previous="$(cat "$JOURNAL/previous")" || return 1
  target="$(cat "$JOURNAL/target")" || return 1
  renderer="$(cat "$JOURNAL/renderer")" || return 1
  [[ -d "$previous" && ! -L "$previous" && "$(dirname "$previous")" == "$RELEASES_DIR" ]] || return 1
  [[ -d "$target" && ! -L "$target" && "$(dirname "$target")" == "$RELEASES_DIR" ]] || return 1
  release_layout "$previous" >/dev/null || return 1
  if [[ "$(readlink -e "$ROOT/current")" != "$previous" ]]; then
    check_render_reader "$target" "$previous" || return 1
    ln -sfn "$previous" "$ROOT/.current.new" || return 1
    mv -Tf "$ROOT/.current.new" "$ROOT/current" || return 1
  fi
  if [[ -f "$JOURNAL/previous-link" ]]; then
    previous_link="$(cat "$JOURNAL/previous-link")"
    if [[ -f "$JOURNAL/web-exposed" ]]; then previous_link="$target"; fi
    [[ -z "$previous_link" || ( -d "$previous_link" && ! -L "$previous_link" && "$(dirname "$previous_link")" == "$RELEASES_DIR" ) ]] || return 1
    if [[ -n "$previous_link" ]]; then
      ln -sfn "$previous_link" "$ROOT/.previous.new" || return 1
      mv -Tf "$ROOT/.previous.new" "$ROOT/previous" || return 1
    else
      rm -f "$ROOT/previous" || return 1
    fi
  fi
  for name in "${UNIT_NAMES[@]}"; do
    if [[ -f "$JOURNAL/$name" ]]; then
      install -m 0644 "$JOURNAL/$name" "$UNIT_DIR/$name" || return 1
    else
      rm -f -- "$UNIT_DIR/$name" || return 1
    fi
  done
  systemctl daemon-reload || return 1
  for name in "${API_INSTANCES[@]}"; do
    systemctl restart "$name" || return 1
    "$CD_HOOK" api "${name##*@}" || return 1
  done
  systemctl restart sloray-render sloray-worker.timer || return 1
  if [[ -f "$JOURNAL/disabled" ]]; then
    while IFS= read -r name; do
      [[ " ${ENABLE_UNITS[*]} " == *" $name "* && -n "$name" ]] || return 1
      systemctl disable "$name" || return 1
    done < "$JOURNAL/disabled"
  fi
  "$CD_HOOK" restore "$previous" "$renderer" || return 1
  rm -f -- "$ROOT/.comment-cutover" || return 1
  finish_activation
}
