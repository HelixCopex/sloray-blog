#!/usr/bin/env bash
# 完整发布目录 → 原子切换；失败恢复 current 和 systemd 单元。
# 代理配置与 TLS 由主机运维维护，应用发布不覆盖 Nginx 配置。
set -Eeuo pipefail

MODE=install
if [[ "${1:-}" == --installed || "${1:-}" == --recover ]]; then MODE="${1#--}"; shift; fi
SRC="${1:-}"
ROOT="${SLORAY_ROOT:-/srv/sloray}"
KEEP_RELEASES="${KEEP_RELEASES:-5}"
LAYOUT_ONLY="${SLORAY_LAYOUT_ONLY:-0}"
UNIT_DIR="${SLORAY_UNIT_DIR:-/etc/systemd/system}"
SHARED_DIR="${SLORAY_SHARED:-$ROOT/shared}"
CD_HOOK="${SLORAY_CD_HOOK:-}"
DIGEST="${SLORAY_ARCHIVE_SHA256:-}"
ENV_FILE="${SLORAY_ENV_FILE:-/etc/sloray/api.env}"
API_INSTANCES=(sloray@8080 sloray@8081)
ENABLE_UNITS=("${API_INSTANCES[@]}" sloray-worker.timer sloray-render)
UNIT_NAMES=(sloray@.service sloray-worker.service sloray-worker.timer sloray-render.service)
log() { printf '[activate] %s\n' "$*"; }
die() { printf '[activate] 错误: %s\n' "$*" >&2; return 1; }

[[ "$KEEP_RELEASES" =~ ^[1-9][0-9]*$ ]] || die "KEEP_RELEASES 必须是正整数"
ROOT="$(readlink -m "$ROOT")"
[[ "$ROOT" != / ]] || die "发布根目录不能是 /"
for path in "$ROOT" "$UNIT_DIR" "$SHARED_DIR" "$ENV_FILE"; do
  [[ "$path" =~ ^/[A-Za-z0-9_./-]+$ ]] || die "部署路径只能包含字母、数字、斜杠、点、下划线和连字符"
done
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=deploy/scripts/render-compat.sh
source "$SCRIPT_DIR/render-compat.sh"
# shellcheck source=deploy/scripts/release-layout.sh
source "$SCRIPT_DIR/release-layout.sh"
# shellcheck source=deploy/scripts/activation-journal.sh
source "$SCRIPT_DIR/activation-journal.sh"
RELEASES_DIR="$ROOT/releases"
JOURNAL="$ROOT/.activation"
install -d -m 0755 "$RELEASES_DIR"
# 同一主机只允许一个发布者，防止互相切换 symlink 与清理版本。
exec 9>"$ROOT/.deploy.lock"
flock -n 9 || die "另一个发布正在进行"
if [[ -n "$CD_HOOK" ]]; then
  [[ "$CD_HOOK" == /* && -x "$CD_HOOK" && "$LAYOUT_ONLY" != 1 ]] || die "无效的正式发布验收入口"
fi
if [[ -e "$JOURNAL" || -L "$JOURNAL" ]]; then
  [[ -n "$CD_HOOK" ]] || die "检测到未完成的发布，请先用 SV1 部署入口恢复"
  "$CD_HOOK" proxy-ready
  log "恢复未完成的发布"
  restore_activation || die "恢复失败，保留现场"
fi
if [[ "$MODE" == recover ]]; then exit 0; fi

layout="$(release_layout "$SRC")" || die "发布包不是完整的 Axum 站点或不在支持的回切范围"
[[ -x "$SRC/deploy/scripts/rollout.sh" ]] || die "发布目录缺少 rollout.sh"
if [[ "$layout" == baseline ]] && { [[ "$MODE" != installed ]] || ! baseline_is_installed "$SRC"; }; then
  die "只允许回切已验签安装的 v1.0.0 原版"
fi
if [[ "$LAYOUT_ONLY" != 1 ]]; then
  if systemctl is-active --quiet sloray-web || systemctl is-enabled --quiet sloray-web; then
    die "请先完成原生站点切换并停用 sloray-web"
  fi
  if [[ -n "$CD_HOOK" ]]; then "$CD_HOOK" proxy-ready; fi
fi
VERSION="$(cat "$SRC/VERSION")"
[[ "$VERSION" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ && "$VERSION" != *..* ]] || die "非法 VERSION：$VERSION"
DEST="$RELEASES_DIR/$VERSION"
PREV=""
if [[ -e "$ROOT/current" || -L "$ROOT/current" ]]; then
  [[ -L "$ROOT/current" && -d "$ROOT/current" ]] || die "current 不是指向现有发布目录的链接"
  PREV="$(readlink -e "$ROOT/current")"
fi
if [[ -n "$CD_HOOK" ]]; then
  [[ -n "$PREV" && ( -n "$DIGEST" || "$MODE" == installed ) ]] || die "正式自动部署需要已安装的基线与验签摘要"
fi
if [[ -n "$PREV" ]]; then
  [[ "$(dirname "$PREV")" == "$RELEASES_DIR" ]] || die "current 必须指向 releases 内的发布目录"
  previous_layout="$(release_layout "$PREV")" || die "请先将当前版本升级到原生 v1.0.0"
  if [[ "$previous_layout" == baseline ]]; then
    baseline_is_installed "$PREV" || die "当前 v1.0.0 不是受支持的已验签原版"
  fi
fi

validation=()
reuse=0
if [[ "$MODE" == installed ]]; then
  [[ -n "$CD_HOOK" && ! -L "$SRC" && "$(realpath "$SRC")" == "$DEST" ]] || die "回切必须指定已安装的发布目录"
  [[ ! -f "$DEST/.archive-sha256" ]] || validation+=(--sealed --installed)
  reuse=1
elif [[ -n "$DIGEST" ]]; then
  [[ "$DIGEST" =~ ^[a-f0-9]{64}$ && "$VERSION" == "${SLORAY_RELEASE_VERSION:?}" ]] || die "无效的正式发布摘要或版本"
  [[ "$(cat "$SRC/COMMIT")" == "${SLORAY_RELEASE_COMMIT:?}" ]] || die "正式发布的提交不匹配"
  validation+=(--sealed)
  if [[ -e "$DEST" || -L "$DEST" ]]; then
    if [[ ! -d "$DEST" || -L "$DEST" || ! -f "$DEST/.archive-sha256" || ! -f "$DEST/COMMIT" ]] \
      || [[ "$(cat "$DEST/.archive-sha256")" != "$DIGEST" || "$(cat "$DEST/COMMIT")" != "$SLORAY_RELEASE_COMMIT" ]] \
      || ! cmp -s "$SRC/SHA256SUMS" "$DEST/SHA256SUMS"; then
      die "已存在的版本与正式发布包不一致：$VERSION"
    fi
    validation+=(--installed)
    SRC="$DEST"
    reuse=1
  fi
fi
if (( ! reuse )); then
  [[ ! -e "$DEST" && ! -L "$DEST" ]] || die "版本已存在，拒绝覆盖：$VERSION"
fi
python3 "$SCRIPT_DIR/validate-release.py" --directory "$SRC" "${validation[@]}"
if [[ -f "$SRC/SHA256SUMS" ]]; then
  (cd "$SRC" && sha256sum -c --quiet SHA256SUMS) || die "发布目录校验失败"
fi
if [[ -n "$CD_HOOK" && "$PREV" == "$DEST" ]]; then
  "$CD_HOOK" guard
  "$CD_HOOK" verify "$DEST"
  log "$VERSION 已上线，通过健康复查"
  exit 0
fi

# 在触碰 current 或单元前保存回滚材料。
SNAPSHOT="$(mktemp -d "$ROOT/.snapshot.XXXXXXXX")"
COPY=""
trap '[[ "$SNAPSHOT" == "$JOURNAL" ]] || rm -rf -- "$SNAPSHOT"; if [[ -n "$COPY" ]]; then rm -rf -- "$COPY"; fi' EXIT
if [[ "$LAYOUT_ONLY" != 1 ]]; then
  for name in "${UNIT_NAMES[@]}"; do
    [[ ! -L "$UNIT_DIR/$name" ]] || die "单元目标不能是符号链接：$name"
    if [[ -f "$UNIT_DIR/$name" ]]; then cp -a "$UNIT_DIR/$name" "$SNAPSHOT/$name"; fi
  done
fi
changed_current=0
changed_units=0
enable_attempted=0
newly_enabled=()
rollout_started=0
# previous 是发布根下由 root 维护的稳定符号链接，指向被当前发布替换掉的上一代
# 发布目录。代理用它继续提供切换前 HTML 仍引用的旧内容哈希静态资源。
# 它不在只读的 releases/<version> 内，也不随版本目录一起被清理（见下方保留逻辑）。
previous_changed=0
PREVIOUS_BEFORE=""
if [[ -e "$ROOT/previous" || -L "$ROOT/previous" ]]; then
  [[ -L "$ROOT/previous" && -d "$ROOT/previous" ]] || die "previous 不是指向现有发布目录的链接"
  PREVIOUS_BEFORE="$(readlink -e "$ROOT/previous")" || die "无法解析 previous 链接"
  [[ -n "$PREVIOUS_BEFORE" && "$(dirname "$PREVIOUS_BEFORE")" == "$RELEASES_DIR" ]] || die "previous 必须指向 releases 内的发布目录"
fi
rollback() {
  local rc=$? restored=1
  trap - ERR INT TERM
  set +e
  log "发布失败，恢复上一版本与 systemd 单元"
  if [[ -d "$JOURNAL" ]]; then
    if restore_activation; then
      log "回滚完成"
      if [[ -n "${SLORAY_CD_ROLLBACK_FILE:-}" ]]; then touch -- "$SLORAY_CD_ROLLBACK_FILE"; fi
    else
      log "回滚未完成，保留激活记录 $JOURNAL"
    fi
    exit 1
  fi
  if (( ! changed_current && ! changed_units && ! enable_attempted && ! previous_changed )); then
    log "服务与 current 尚未改动"
    exit 1
  fi
  if (( changed_current )) && [[ "$LAYOUT_ONLY" != 1 && -n "$PREV" && -d "$PREV" ]] &&
     ! check_render_reader "$DEST" "$PREV"; then
    log "旧读端不能安全接管当前公开内容；保留当前版本。恢复兼容服务或等待待生成文章就绪，再回滚"
    exit 1
  fi
  if [[ "$LAYOUT_ONLY" != 1 ]]; then
    # Stop the failed release while current and its unit definitions still exist.
    if [[ -z "$PREV" ]] && (( rollout_started )); then
      systemctl stop "${ENABLE_UNITS[@]}" sloray-worker.service || restored=0
    elif [[ -n "$PREV" && -f "$UNIT_DIR/sloray-render.service" ]]; then
      systemctl stop sloray-render || restored=0
    fi
    if (( enable_attempted && ${#newly_enabled[@]} )); then
      systemctl disable "${newly_enabled[@]}" || restored=0
    fi
  fi
  if (( changed_current )); then
    if [[ -n "$PREV" && -d "$PREV" ]]; then
      if ! ln -sfn "$PREV" "$ROOT/.current.new" || ! mv -Tf "$ROOT/.current.new" "$ROOT/current"; then
        restored=0
      fi
    else
      rm -f "$ROOT/current" || restored=0
    fi
  fi
  if (( previous_changed )); then
    local restore_previous="$PREVIOUS_BEFORE"
    if (( changed_current )) && [[ -n "$PREV" ]]; then restore_previous="$DEST"; fi
    if [[ -n "$restore_previous" ]]; then
      if ! ln -sfn "$restore_previous" "$ROOT/.previous.new" || ! mv -Tf "$ROOT/.previous.new" "$ROOT/previous"; then
        restored=0
      fi
    else
      rm -f "$ROOT/previous" || restored=0
    fi
  fi
  if [[ "$LAYOUT_ONLY" != 1 ]]; then
    if (( changed_units )); then
      for name in "${UNIT_NAMES[@]}"; do
        if [[ -f "$SNAPSHOT/$name" ]]; then
          cp -a "$SNAPSHOT/$name" "$UNIT_DIR/$name" || restored=0
        else
          rm -f "$UNIT_DIR/$name" || restored=0
        fi
      done
      systemctl daemon-reload || restored=0
    fi
    if [[ -n "$PREV" && -d "$PREV" ]]; then
      for name in "${API_INSTANCES[@]}"; do systemctl restart "$name" || restored=0; done
      if [[ -f "$UNIT_DIR/sloray-worker.timer" ]]; then systemctl start sloray-worker.timer || restored=0; fi
      if [[ -f "$UNIT_DIR/sloray-render.service" ]]; then systemctl start sloray-render || restored=0; fi
    fi
  fi
  if (( ! restored )); then log "回滚未完成，请核查 systemd 和 current"; fi
  (( rc != 0 )) || rc=1
  exit "$rc"
}
trap rollback ERR INT TERM

if (( ! reuse )); then
  log "安装 $VERSION → $DEST"
  COPY="$(mktemp -d "$ROOT/.install.XXXXXXXX")"
  cp -a -- "$SRC/." "$COPY/"
  if [[ ${EUID} -eq 0 ]]; then chown -R root:root "$COPY"; fi
  chmod 0755 "$COPY"
  if [[ "$LAYOUT_ONLY" != 1 ]]; then
    run_release "$COPY" media-preflight || die "媒体升级预检未通过"
    if [[ -n "$PREV" ]]; then check_render_reader "$PREV" "$COPY"; fi
  fi
  if [[ -n "$DIGEST" ]]; then printf '%s\n' "$DIGEST" > "$COPY/.archive-sha256"; fi
  mv -T -- "$COPY" "$DEST"
  COPY=""
fi

if [[ "$LAYOUT_ONLY" != 1 ]]; then
  if (( reuse )) && [[ "$layout" == native ]]; then
    run_release "$DEST" media-preflight || die "媒体升级预检未通过"
  fi
  if (( reuse )) && [[ -n "$PREV" ]]; then check_render_reader "$PREV" "$DEST"; fi
  if [[ -n "$CD_HOOK" ]]; then
    "$CD_HOOK" guard
    record_activation
  fi
  install -d -m 0755 "$UNIT_DIR"
  # 配置目录必须在服务启动前存在，且仅服务用户可写。
  install -d -m 0700 "$SHARED_DIR"
  if [[ ${EUID} -eq 0 ]]; then chown sloray:sloray "$SHARED_DIR"; fi
  for name in "${UNIT_NAMES[@]}"; do
    tpl="$DEST/deploy/systemd/$name.in"
    [[ -f "$tpl" ]] || die "缺少单元模板 $name"
    # 使用稳定的 current 路径：回滚 symlink 后服务必定启动旧二进制。
    native_exec=()
    if [[ "$layout" == baseline && "$name" == sloray@.service ]]; then
      native_exec=(-e "s|^ExecStart=|ExecStart=/usr/bin/env SLORAY_NATIVE_WEB_DIR=$ROOT/current/web/dist/server/native-shell |")
    fi
    sed "${native_exec[@]}" -e "s|@SLORAY_BIN@|$ROOT/current/bin/sloray|g" \
        -e "s|@SLORAY_SHARED@|$SHARED_DIR|g" \
        -e "s|@WEB_DIR@|$ROOT/current/web/dist|g" \
        -e "s|^EnvironmentFile=-/etc/sloray/api\.env$|EnvironmentFile=-$ENV_FILE|" \
        -e "s|@WEB_WORKDIR@|$ROOT/current/web/dist/server|g" \
        "$tpl" > "$SNAPSHOT/new-$name"
    if ! cmp -s "$SNAPSHOT/new-$name" "$UNIT_DIR/$name"; then
      changed_units=1
      install -m 0644 "$SNAPSHOT/new-$name" "$UNIT_DIR/$name"
    fi
  done
  if (( changed_units )); then systemctl daemon-reload; fi
  # enable can fail after creating only some of the boot links. Preserve the
  # services that were already enabled and undo this attempt's links on rollback.
  for unit in "${ENABLE_UNITS[@]}"; do
    if ! systemctl is-enabled --quiet "$unit"; then newly_enabled+=("$unit"); fi
  done
  enable_attempted=1
  systemctl enable "${ENABLE_UNITS[@]}"
fi

if [[ -n "$CD_HOOK" ]]; then "$CD_HOOK" guard; fi
# 先原子地把 previous 指向被替换的旧 current，再切换 current。这样切换（或回滚）
# 之后，仍引用旧哈希的页面可以从上一代发布取到对应静态资源。
if [[ -n "$PREV" ]]; then
  ln -sfn "$PREV" "$ROOT/.previous.new" || die "无法写入 previous 链接"
  mv -Tf "$ROOT/.previous.new" "$ROOT/previous" || die "无法切换 previous 链接"
  previous_changed=1
else
  rm -f "$ROOT/previous" || die "无法移除 previous 链接"
  previous_changed=0
fi
ln -sfn "$DEST" "$ROOT/.current.new"
# Persist exposure intent before the candidate can answer the first request.
if [[ -n "$CD_HOOK" ]]; then
  touch "$JOURNAL/web-exposed"
  sync -f "$JOURNAL"
fi
# 设置标志先于 mv：即使 mv 被信号打断也能恢复到已知状态。
changed_current=1
mv -Tf "$ROOT/.current.new" "$ROOT/current"
log "current → $VERSION"
if [[ "$LAYOUT_ONLY" != 1 ]]; then
  rollout_started=1
  if [[ "$MODE" == installed ]]; then
    "$SCRIPT_DIR/rollout.sh" --no-migrate
  else
    "$SCRIPT_DIR/rollout.sh"
  fi
fi
if [[ -n "$CD_HOOK" ]]; then
  "$CD_HOOK" complete "$DEST"
elif [[ "$LAYOUT_ONLY" != 1 ]] && release_database_configured; then
  complete_renderer "$DEST"
fi
if [[ -n "$CD_HOOK" ]]; then
  finish_activation
fi
trap - ERR INT TERM

# 保留当前与上一版本；清理失败不影响已成功上线的服务。
kept=0
retained_versions=""
if [[ "$LAYOUT_ONLY" != 1 ]] && [[ -f "$SHARED_DIR/config.json" || -f "${SLORAY_ENV_FILE:-/etc/sloray/api.env}" ]]; then
  if ! retained_versions="$(render_admin "$DEST" retained)"; then
    log "无法核查需保留的渲染器，跳过本次旧版本清理"
    exit 0
  fi
fi
declare -A protected=()
for current_release in "$DEST" "$PREV"; do
  if [[ -f "$current_release/web/dist/server/render-worker.version" ]]; then
    fingerprint="$(cat "$current_release/web/dist/server/render-worker.version")"
    [[ -z "$fingerprint" ]] || protected["$fingerprint"]=1
  fi
done
while IFS= read -r old; do
  [[ -n "$old" ]] || continue
  kept=$((kept + 1))
  [[ "$old" == "$DEST" || "$old" == "$PREV" ]] && continue
  if [[ "${old##*/}" == v1.0.0 ]] && baseline_is_installed "$old"; then continue; fi
  if [[ -s "$old/web/dist/server/render-worker.version" ]]; then
    fingerprint="$(cat "$old/web/dist/server/render-worker.version")"
    if [[ "$fingerprint" =~ ^[a-fA-F0-9]{64}$ && -z ${protected[$fingerprint]:-} ]] &&
       grep -Fxq -- "$fingerprint" <<< "$retained_versions"; then
      protected["$fingerprint"]=1
      continue
    fi
  fi
  if (( kept > KEEP_RELEASES )); then
    log "清理旧版本 $(basename "$old")"
    rm -rf -- "$old" || log "无法清理 $old"
  fi
done < <(find "$RELEASES_DIR" -mindepth 1 -maxdepth 1 -type d -printf '%T@ %p\n' \
          | sort -rn | cut -d' ' -f2-)
log "$VERSION 上线完成"
