#!/usr/bin/env bash
# 项目独享的本地 PostgreSQL；不修改系统服务或既有数据库。
set -euo pipefail
umask 077

REPO="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
source "$REPO/scripts/dev-log.sh"
DB_DIR="${SLORAY_DEV_DB_DIR:-$REPO/.dev-cache/postgres}"
[[ "$DB_DIR" == /* ]] || DB_DIR="$REPO/$DB_DIR"
DB_PORT="${SLORAY_DEV_DB_PORT:-55432}"
ACTION="${1:-start}"
[[ $# -le 1 ]] || die "用法：$0 start|stop|status|url"
[[ "$ACTION" =~ ^(start|stop|status|url)$ ]] || die "用法：$0 start|stop|status|url"
[[ $EUID -ne 0 ]] || die "本地数据库请以普通开发用户运行，不要使用 sudo"
[[ "$DB_PORT" =~ ^[0-9]{1,5}$ ]] || die "SLORAY_DEV_DB_PORT 必须是端口数字"
DB_PORT=$((10#$DB_PORT))
((DB_PORT > 0 && DB_PORT < 65536)) || die "端口必须在 1–65535 之间"

if [[ -z ${PG_BIN:-} ]]; then
  if command -v initdb >/dev/null 2>&1; then
    PG_BIN="$(dirname -- "$(command -v initdb)")"
  else
    for major in 18 17 16; do
      if [[ -x /usr/lib/postgresql/$major/bin/initdb ]]; then
        PG_BIN="/usr/lib/postgresql/$major/bin"
        break
      fi
    done
  fi
fi
[[ -n ${PG_BIN:-} ]] || die "缺少 PostgreSQL 服务端工具 initdb；安装方法见 docs/development.md"
for tool in initdb pg_ctl psql createdb; do
  [[ -x "$PG_BIN/$tool" ]] || die "PG_BIN 中缺少 $tool；请安装同一版本的服务端和客户端"
done
PG_MAJOR="$("$PG_BIN/initdb" --version | sed -E 's/.* ([0-9]+)\..*/\1/')"
if [[ ! "$PG_MAJOR" =~ ^[0-9]+$ ]] || ((PG_MAJOR < 16)); then
  die "需要 PostgreSQL 16 或更新版本"
fi
command -v flock >/dev/null 2>&1 || die "缺少 flock（Linux 的 util-linux 包）"

[[ ! -L "$DB_DIR" ]] || die "数据目录不能是符号链接"
if [[ $ACTION == status && ! -e "$DB_DIR" ]]; then
  die "本地 PostgreSQL 尚未初始化，执行 ./scripts/dev-db.sh start"
fi
mkdir -p -- "$DB_DIR"
DB_DIR="$(cd -- "$DB_DIR" && pwd -P)"
chmod 0700 "$DB_DIR"
exec 9>"$DB_DIR/control.lock"
flock 9
DATA="$DB_DIR/data"
SOCKET="$DB_DIR/socket"
PASSWORD="$DB_DIR/password"
[[ ! -L "$DATA" && ! -L "$SOCKET" && ! -L "$PASSWORD" ]] || die "数据库文件不能是符号链接"
if [[ -f "$DATA/PG_VERSION" && "$(cat "$DATA/PG_VERSION")" != "$PG_MAJOR" ]]; then
  die "已有数据为 PG $(cat "$DATA/PG_VERSION")，请设置 PG_BIN 使用相同大版本；不能原地升级"
fi

running() { "$PG_BIN/pg_ctl" -D "$DATA" status >/dev/null 2>&1; }
active_port() {
  [[ -f "$DB_DIR/port" ]] || die "缺少端口记录；请先 start"
  DB_PORT="$(cat "$DB_DIR/port")"
  [[ "$DB_PORT" =~ ^[0-9]{1,5}$ ]] || die "端口记录损坏"
  DB_PORT=$((10#$DB_PORT))
  ((DB_PORT > 0 && DB_PORT < 65536)) || die "端口记录损坏"
}
sql() {
  PGCONNECT_TIMEOUT=3 PGPASSWORD="$(cat "$PASSWORD")" "$PG_BIN/psql" -X -w \
    -h 127.0.0.1 -p "$DB_PORT" -U sloray -d "$1" -v ON_ERROR_STOP=1 -tAc "$2"
}
check_database() {
  [[ -s "$PASSWORD" ]] || die "缺少数据库密码文件"
  sql sloray 'SELECT version()' || die "PostgreSQL 已运行，但无法连接应用库 sloray（127.0.0.1:$DB_PORT），请检查 $DB_DIR/postgres.log"
  dev_log INFO "本地数据库 sloray 就绪：127.0.0.1:$DB_PORT"
}

case "$ACTION" in
  start)
    if [[ -z ${SLORAY_DEV_DB_PORT+x} && -f "$DB_DIR/port" ]]; then
      active_port
    fi
    if [[ ! -f "$DATA/PG_VERSION" ]]; then
      [[ ! -d "$DATA" ]] || die "初始化未完成，保留目录供排错：$DATA"
      dev_log INFO "正在初始化本地 PostgreSQL，数据目录 $DATA"
      mkdir -p -- "$SOCKET"
      [[ -f "$PASSWORD" ]] || od -An -N24 -tx1 /dev/urandom | tr -d ' \n' >"$PASSWORD"
      chmod 0600 "$PASSWORD"
      "$PG_BIN/initdb" -D "$DATA" --username=sloray --encoding=UTF8 --no-locale \
        --auth-local=trust --auth-host=scram-sha-256 --pwfile="$PASSWORD" >/dev/null || die "初始化失败，请检查 $DATA"
      # Unix socket 只在 0700 私有目录；TCP 仅回环并要求随机密码。
      socket_config="${SOCKET//\'/\'\'}"
      printf "\nlisten_addresses='127.0.0.1'\nunix_socket_directories='%s'\nmax_connections=30\n" \
        "$socket_config" >>"$DATA/postgresql.conf"
    fi
    [[ -s "$PASSWORD" ]] || die "缺少数据库密码文件，不能接管已有数据"
    if running; then
      active_port
      dev_log INFO "本地 PostgreSQL 已运行，复用端口 $DB_PORT"
    else
      dev_log INFO "正在启动本地 PostgreSQL，日志 $DB_DIR/postgres.log"
      printf '%s\n' "$DB_PORT" >"$DB_DIR/port"
      "$PG_BIN/pg_ctl" -D "$DATA" -l "$DB_DIR/postgres.log" -w -t 30 \
        -o "-p $DB_PORT" start 9>&- >/dev/null || die "启动失败，请检查端口占用与 $DB_DIR/postgres.log"
    fi
    exists="$(sql postgres "SELECT 1 FROM pg_database WHERE datname='sloray'")" || die "无法通过维护库 postgres 检查应用库"
    if [[ -z "$exists" ]]; then
      dev_log INFO "正在创建应用库 sloray"
      PGCONNECT_TIMEOUT=3 PGPASSWORD="$(cat "$PASSWORD")" "$PG_BIN/createdb" -w -h 127.0.0.1 -p "$DB_PORT" \
        -U sloray --encoding=UTF8 --template=template0 sloray || die "创建应用库 sloray 失败"
    fi
    check_database >/dev/null
    dev_log INFO "使用 pnpm dev:db url 获取连接串"
    ;;
  stop)
    if running; then
      "$PG_BIN/pg_ctl" -D "$DATA" -m fast -w -t 30 stop >/dev/null || die "停止失败，请检查 $DB_DIR/postgres.log"
      dev_log INFO "本地 PostgreSQL 已停止，数据保留在 $DATA"
    else
      dev_log INFO "本地 PostgreSQL 未运行"
    fi
    ;;
  status)
    [[ -f "$DATA/PG_VERSION" ]] || die "本地 PostgreSQL 尚未初始化，执行 ./scripts/dev-db.sh start"
    running || die "本地 PostgreSQL 已停止，执行 ./scripts/dev-db.sh start"
    active_port
    check_database
    ;;
  url)
    running || die "本地 PostgreSQL 未运行；请先 start"
    active_port
    [[ -s "$PASSWORD" ]] || die "缺少密码文件"
    printf 'postgres://sloray:%s@127.0.0.1:%s/sloray\n' "$(cat "$PASSWORD")" "$DB_PORT"
    ;;
esac
