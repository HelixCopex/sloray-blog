#!/usr/bin/env bash
# 用 Axum 提供同源页面和 API；应用迁移后启动并同步渲染器。
set -euo pipefail
umask 077

REPO="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
source "$REPO/scripts/dev-log.sh"
[[ $# == 0 ]] || die "用法：pnpm dev（配置及端口通过环境变量指定，见 docs/development.md）"
for tool in cargo node pnpm python3 curl setsid; do
  command -v "$tool" >/dev/null 2>&1 || die "缺少 $tool；见 docs/development.md"
done
node "$REPO/deploy/scripts/check-node.cjs" || die "Node 版本检查失败，见 docs/development.md"

if [[ -z ${SLORAY_CONFIG_FILE:-} ]]; then
  if [[ -f "$REPO/.dev-cache/runtime/config.json" && -f "$REPO/web/.dev-cache/runtime/config.json" ]]; then
    die "根目录和 web 下都有 config.json；请显式指定 SLORAY_CONFIG_FILE，避免使用错误的配置"
  fi
  SLORAY_CONFIG_FILE="$REPO/.dev-cache/runtime/config.json"
  if [[ -f "$REPO/web/.dev-cache/runtime/config.json" ]]; then
    SLORAY_CONFIG_FILE="$REPO/web/.dev-cache/runtime/config.json"
    dev_log INFO "复用之前在 web 目录创建的配置"
  fi
fi
# 在切换工作目录之前解析调用者传入的相对路径；不复制或读取密钥。
SLORAY_CONFIG_FILE="$(python3 -c 'import os,sys; print(os.path.abspath(sys.argv[1]))' "$SLORAY_CONFIG_FILE")"
export SLORAY_CONFIG_FILE
WEB_PORT="${SLORAY_DEV_WEB_PORT:-${SLORAY_DEV_API_PORT:-4321}}"
listen_url="http://127.0.0.1:$WEB_PORT"
port_error="$(python3 - "$WEB_PORT" 2>&1 <<'PY'
import socket, sys
try:
    port = int(sys.argv[1])
    if not 1 <= port <= 65535:
        raise ValueError
except ValueError:
    sys.exit('Axum 端口必须是 1–65535 整数')
with socket.socket() as listener:
    listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    try:
        listener.bind(('127.0.0.1', port))
    except OSError:
        sys.exit(f'Axum 端口 {port} 不可用，请先停止旧开发终端或指定其它端口')
PY
)" || die "$port_error"
export ASTRO_TELEMETRY_DISABLED=1
LOG_DIR="$REPO/.dev-cache/dev"
mkdir -p -- "$LOG_DIR"
chmod 0700 "$LOG_DIR"
cd "$REPO"
installed_lock="$REPO/web/node_modules/.pnpm/lock.yaml"
if [[ -x "$REPO/web/node_modules/.bin/astro" && ! "$REPO/web/pnpm-workspace.yaml" -nt "$installed_lock" ]] &&
  cmp -s "$REPO/web/pnpm-lock.yaml" "$installed_lock" && node "$REPO/scripts/dev-dependencies.cjs"; then
  dev_log INFO "复用与锁文件一致的前端依赖"
else
  dev_log INFO "正在同步前端锁定依赖"
  pnpm --dir "$REPO/web" install --frozen-lockfile >&2 || die "同步前端依赖失败，请检查 pnpm store 权限后重试" "$?"
fi
# Astro moves prerendered assets on the source filesystem. Copy the finished
# bundle into the chosen cache afterwards, which can be on another filesystem.
cache_dir="${SLORAY_DEV_CACHE_DIR:-$REPO/.dev-cache}"
mkdir -p -- "$cache_dir" "$REPO/web/.astro"
cache_dir="$(realpath -- "$cache_dir")"
build_dir="$(mktemp -d "$REPO/web/.astro/dev-web.XXXXXXXX")"
SLORAY_WEB_DIR="$(mktemp -d "$cache_dir/dev-web.XXXXXXXX")"
clean_bundle() {
  [[ ${build_dir%/*} != "$REPO/web/.astro" ]] || rm -rf -- "$build_dir"
  [[ ${SLORAY_WEB_DIR%/*} != "$cache_dir" ]] || rm -rf -- "$SLORAY_WEB_DIR"
}
trap clean_bundle EXIT
export SLORAY_WEB_DIR
renderer="$SLORAY_WEB_DIR/server/render-worker.mjs"
dev_log INFO "正在构建 Axum 页面壳、浏览器资源与私有渲染入口"
pnpm --dir "$REPO/web" run build --outDir "$build_dir" >&2 || die "构建站点产物失败" "$?"
cp -a -- "$build_dir/." "$SLORAY_WEB_DIR/"
dev_log INFO "正在构建 Rust 开发二进制"
cargo build --locked --bin sloray >&2 || die "构建 Rust 开发二进制失败" "$?"
# 与 cargo 的标准自定义构建目录保持一致。
BINARY="${CARGO_TARGET_DIR:-$REPO/target}/debug/sloray"
[[ -x "$BINARY" ]] || die "未找到 $BINARY；此脚本使用 Cargo 默认的 debug 构建目录"

db_dir="${SLORAY_DEV_DB_DIR:-$REPO/.dev-cache/postgres}"
db_mode="$(node "$REPO/scripts/dev-database.cjs" "$SLORAY_CONFIG_FILE" "$db_dir")" || die "无法判断开发数据库来源"
if [[ "$db_mode" == managed ]]; then
  "$REPO/scripts/dev-db.sh" start >/dev/null || die "本地数据库启动失败；检查 pnpm dev:db status"
  dev_log INFO "连接串可用 pnpm dev:db url 查看，首次安装时填入 /setup"
else
  dev_log INFO "保留已配置的数据库连接，不启动项目 PostgreSQL"
fi

PIDS=()
NAMES=()
cleanup() {
  trap '' INT TERM
  local pid
  dev_log INFO "正在停止本次启动的开发进程"
  for pid in "${PIDS[@]}"; do kill -TERM -- "-$pid" 2>/dev/null || true; done
  # 给进程最多约五秒正常退出，再收回残留子进程，避免 pnpm 留下监听端口。
  for _ in {1..25}; do
    local active=0
    for pid in "${PIDS[@]}"; do
      if kill -0 -- "-$pid" 2>/dev/null; then active=1; fi
    done
    ((active)) || break
    sleep 0.2
  done
  for pid in "${PIDS[@]}"; do kill -KILL -- "-$pid" 2>/dev/null || true; done
  for pid in "${PIDS[@]}"; do wait "$pid" 2>/dev/null || true; done
  clean_bundle
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
start() {
  local name="$1"
  shift
  setsid "$@" >>"$LOG_DIR/$name.log" 2>&1 &
  PIDS+=("$!")
  NAMES+=("$name")
  dev_log INFO "已启动 $name，日志 $LOG_DIR/$name.log"
}
start api "$BINARY" serve --bind "127.0.0.1:$WEB_PORT"
dev_log INFO "浏览器 $listen_url，配置 $SLORAY_CONFIG_FILE"
dev_log INFO "数据库就绪后自动迁移并启动 worker。更改页面壳后重新运行 pnpm dev"

migration_started=0
last_readiness=""
next_probe=0
monitor_database() {
  local http_code
  http_code="$(curl -q --noproxy '*' --silent --output /dev/null --write-out '%{http_code}' \
    --connect-timeout 1 --max-time 2 "$listen_url/readyz")" || http_code=000
  [[ "$http_code" != "$last_readiness" ]] || return 0
  case "$http_code" in
    200)
      dev_log INFO "API 已确认数据库就绪（/readyz HTTP 200）"
      if ((migration_started == 0)); then
        start migrate "$BINARY" migrate up
        migration_started=1
      fi
      ;;
    503)
      dev_log WARN "数据库未就绪（/readyz HTTP 503），请检查数据库连接，首次安装请访问 http://127.0.0.1:$WEB_PORT/setup"
      ;;
    000)
      if [[ -z "$last_readiness" ]]; then
        dev_log INFO "正在等待 API 响应 /readyz"
      else
        dev_log WARN "未收到 /readyz 的完整响应，请检查 $LOG_DIR/api.log"
      fi
      ;;
    *) dev_log WARN "/readyz 返回意外的 HTTP $http_code，请检查 $LOG_DIR/api.log" ;;
  esac
  last_readiness="$http_code"
}

while :; do
  for i in "${!PIDS[@]}"; do
    if ! kill -0 "${PIDS[$i]}" 2>/dev/null; then
      status=0
      wait "${PIDS[$i]}" || status=$?
      if ((status == 0)); then
        task=${NAMES[$i]}
        unset 'PIDS[i]' 'NAMES[i]'
        case "$task" in
          migrate) start render-prepare "$BINARY" render prepare --entry "$renderer" ;;
          render-prepare) start render-initial "$BINARY" render-worker --once --entry "$renderer" ;;
          render-initial) start render-activate "$BINARY" render activate --entry "$renderer" ;;
          render-activate)
            start worker "$BINARY" worker
            start render-worker "$BINARY" render-worker --entry "$renderer"
            dev_log INFO "worker 已持续运行，Markdown 成品已就绪"
            ;;
          *) die "$task 意外退出（状态 0）" ;;
        esac
        continue
      fi
      if [[ ${NAMES[$i]} == migrate ]]; then
        die "数据库迁移失败（状态 $status），请检查 $LOG_DIR/migrate.log"
      fi
      die "${NAMES[$i]} 意外退出（状态 $status），请检查 $LOG_DIR/${NAMES[$i]}.log"
    fi
  done
  if ((SECONDS >= next_probe)); then
    monitor_database
    # 首次就绪前尽快启动迁移，此后降低探测频率，仍每秒检查子进程。
    next_probe=$((SECONDS + (migration_started ? 5 : 1)))
  fi
  sleep 1
done
