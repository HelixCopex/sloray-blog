# shellcheck shell=bash
# 开发脚本共用的终端日志。stdout 留给 url 等命令的返回值。
dev_log() {
  printf '%(%Y-%m-%dT%H:%M:%S%z)T [%s] [%s] %s\n' -1 "$1" "${0##*/}" "$2" >&2
}

die() {
  dev_log ERROR "$1"
  exit "${2:-1}"
}
