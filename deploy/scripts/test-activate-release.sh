#!/usr/bin/env bash
#
# 在沙箱里真跑一遍 activate-release.sh：验证原子切换、版本保留与**回滚**。
#
# 这些逻辑只会在发布失败时才生效 —— 那是你最不希望它第一次被执行的时刻。
# 所以用假的 systemctl 与假的 rollout.sh 把它跑通。
#
# 用法：deploy/scripts/test-activate-release.sh
set -euo pipefail

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

ROOT="$WORK/srv/sloray"
UNIT_DIR="$WORK/etc/systemd/system"
PROXY_DIR="$WORK/etc/nginx"
mkdir -p "$ROOT/releases" "$UNIT_DIR" "$PROXY_DIR"
: > "$PROXY_DIR/sloray.conf"

# 用文件记录 enable 和 start 状态，检查回滚时仍有操作单元所需的定义。
BIN="$WORK/bin"; mkdir -p "$BIN"
cat > "$BIN/systemctl" <<'SH'
#!/usr/bin/env bash
printf 'systemctl %s\n' "$*" >> "${SYSTEMCTL_LOG:-/dev/null}"
set -eu
cmd="$1"
shift
now=0
if [[ "${1:-}" == --now ]]; then now=1; shift; fi
case "$cmd" in
  is-enabled) [[ -L "$SLORAY_UNIT_DIR/test.wants/${!#}" ]]; exit ;;
  is-active) [[ -f "$SLORAY_UNIT_DIR/test.active/${!#}" ]]; exit ;;
  restart) [[ "${RESTART_FAIL:-0}" == 0 ]] || exit 1 ;;
  daemon-reload) exit 0 ;;
esac
for unit in "$@"; do
  case "$unit" in
    sloray@*) definition="sloray@.service" ;;
    *.service|*.timer) definition="$unit" ;;
    *) definition="$unit.service" ;;
  esac
  [[ -f "$SLORAY_UNIT_DIR/$definition" ]] || exit 1
  case "$cmd" in
    enable)
      mkdir -p "$SLORAY_UNIT_DIR/test.wants"
      ln -sfn "../$definition" "$SLORAY_UNIT_DIR/test.wants/$unit"
      ;;
    disable)
      rm -f "$SLORAY_UNIT_DIR/test.wants/$unit"
      if (( now )); then rm -f "$SLORAY_UNIT_DIR/test.active/$unit"; fi
      ;;
    start|restart) mkdir -p "$SLORAY_UNIT_DIR/test.active"; touch "$SLORAY_UNIT_DIR/test.active/$unit" ;;
    stop) rm -f "$SLORAY_UNIT_DIR/test.active/$unit" ;;
  esac
done
SH
chmod +x "$BIN/systemctl"
export PATH="$BIN:$PATH"
export SYSTEMCTL_LOG="$WORK/systemctl.log"
export SLORAY_ENV_FILE="$WORK/api.env"
cat > "$BIN/systemd-run" <<'SH'
#!/usr/bin/env bash
printf 'systemd-run %s\n' "$*" >> "$SYSTEMCTL_LOG"
if [[ "${*: -2}" == 'render disable' ]]; then exit "${LEGACY_RC:-0}"; fi
if [[ " $* " == *" render status "* ]]; then printf 'active=%064d remaining=0\n' 1; fi
SH
chmod +x "$BIN/systemd-run"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ACTIVATE="$SCRIPT_DIR/activate-release.sh"

FAILED=0
check() { # check <描述> <期望> <实际>
  if [[ "$2" == "$3" ]]; then
    printf '  PASS  %s\n' "$1"
  else
    printf '  FAIL  %s\n        期望: %s\n        实际: %s\n' "$1" "$2" "$3"
    FAILED=1
  fi
}

# 组装一个假的发布目录。$2 是 rollout.sh 的退出码 —— 用来注入发布失败。
make_release() {
  # 注意：`local` 会在赋值之前先把所有参数展开，
  # 所以 d=... 里的 $name 必须放到另一条 local 语句里，否则 set -u 会报未绑定。
  local name="$1" rc="$2" ver="${3:-$1}"
  local d="$WORK/stage-$name"
  rm -rf "$d"
  mkdir -p "$d/bin" "$d/web/dist/server" "$d/deploy/systemd" "$d/deploy/scripts"
  printf '#!/bin/sh\nexit 0\n' > "$d/bin/sloray"
  chmod +x "$d/bin/sloray"
  printf 'export {};\n' > "$d/web/dist/server/entry.mjs"
  printf 'export {};\n' > "$d/web/dist/server/render-worker.mjs"
  printf '%064d\n' 1 > "$d/web/dist/server/render-worker.version"
  printf '1\n' > "$d/web/dist/server/render-reader.format"
  # 单元现在是**模板**（.service.in），由 activate-release.sh 渲染。
  printf '[Unit]\nDescription=fake\nExecStart=@SLORAY_BIN@ serve\nReadWritePaths=@SLORAY_SHARED@\n' \
    > "$d/deploy/systemd/sloray@.service.in"
  printf '[Unit]\nDescription=fakeweb\nExecStart=/usr/bin/node @WEB_ENTRY@\nWorkingDirectory=@WEB_WORKDIR@\n' \
    > "$d/deploy/systemd/sloray-web.service.in"
  cp "$SCRIPT_DIR/../systemd/sloray-worker.service.in" "$d/deploy/systemd/"
  cp "$SCRIPT_DIR/../systemd/sloray-worker.timer.in" "$d/deploy/systemd/"
  cp "$SCRIPT_DIR/../systemd/sloray-render.service.in" "$d/deploy/systemd/"
  printf '#!/bin/sh\nexit %s\n' "$rc" > "$d/deploy/scripts/rollout.sh"
  chmod +x "$d/deploy/scripts/rollout.sh"
  printf '%s\n' "$ver" > "$d/VERSION"
  printf '%s\n' "$d"
}

run_activate() {
  SLORAY_ROOT="$ROOT" \
  SLORAY_UNIT_DIR="$UNIT_DIR" \
  KEEP_RELEASES=5 \
    "$ACTIVATE" "$1"
}

echo "== 首次安装失败应恢复未安装状态 =="
initial_failure="$(make_release initial-failure 1)"
cat > "$initial_failure/deploy/scripts/rollout.sh" <<'SH'
#!/bin/sh
set -e
systemctl start sloray@8080 sloray@8081 sloray-web sloray-worker.timer sloray-worker.service sloray-render
exit 1
SH
if run_activate "$initial_failure" > "$WORK/first-failure.log" 2>&1; then
  echo '  FAIL  首次安装失败却报告成功'; FAILED=1
fi
check "首次失败不留下 current 或悬空链接" no "$([[ -e "$ROOT/current" || -L "$ROOT/current" ]] && echo yes || echo no)"
check "已启动的单元在删除定义前全部停止" "" "$(find "$UNIT_DIR/test.active" -type f -print)"
check "首次 enable 产生的开机链接已撤销" "" "$(find "$UNIT_DIR/test.wants" -type l -print)"
check "此次安装的单元已删除" "" "$(find "$UNIT_DIR" -maxdepth 1 -type f -print)"
check "删除定义后重新载入 systemd" "systemctl daemon-reload" "$(tail -n 1 "$SYSTEMCTL_LOG")"

echo "== 1) 首次安装 v1 =="
release1="$(make_release v1 0)"
if run_activate "$release1" > "$WORK/out1.log" 2>&1; then
  printf '  PASS  安装返回 0\n'
else
  printf '  FAIL  首次安装失败\n'; sed 's/^/        /' "$WORK/out1.log"; FAILED=1
fi
check "current 指向 v1"  "$ROOT/releases/v1" "$(readlink -f "$ROOT/current")"
check "VERSION 内容正确" "v1"               "$(cat "$ROOT/current/VERSION")"
check "二进制可执行位保留" "yes"            "$([[ -x "$ROOT/current/bin/sloray" ]] && echo yes || echo no)"
check "systemd 单元已渲染安装" "yes" "$([[ -f "$UNIT_DIR/sloray@.service" ]] && echo yes || echo no)"
check "占位符已全部替换"        "yes" "$(grep -q '@SLORAY_BIN@\|@SLORAY_SHARED@' "$UNIT_DIR/sloray@.service" 2>/dev/null && echo no || echo yes)"
check "单元指向稳定 current 二进制" "yes" "$(grep -q "$ROOT/current/bin/sloray" "$UNIT_DIR/sloray@.service" 2>/dev/null && echo yes || echo no)"
check "Web 单元也渲染了"        "yes" "$(grep -q '@WEB_ENTRY@' "$UNIT_DIR/sloray-web.service" 2>/dev/null && echo no || echo yes)"
check "独立渲染服务使用同一发布的成品入口" yes "$(grep -Fq "render-worker --entry $ROOT/current/web/dist/server/render-worker.mjs" "$UNIT_DIR/sloray-render.service" && echo yes || echo no)"
check "调用了 systemctl"   "yes"            "$([[ -s "$SYSTEMCTL_LOG" ]] && echo yes || echo no)"
check "首次安装不残留 previous" "no" "$([[ -e "$ROOT/previous" || -L "$ROOT/previous" ]] && echo yes || echo no)"

echo
echo "== 2) 升级到 v2；v1 应保留、单元未变化时不应重复 reload =="
rm -f "$SYSTEMCTL_LOG"
release2="$(make_release v2 0)"
if run_activate "$release2" > "$WORK/out2.log" 2>&1; then
  printf '  PASS  安装返回 0（说明 units 未变化时不会误触 systemd）\n'
else
  printf '  FAIL  第二次安装失败（很可能是 set -e 与 (( )) 的交互问题）\n'
  sed 's/^/        /' "$WORK/out2.log"; FAILED=1
fi
check "current 指向 v2"      "$ROOT/releases/v2" "$(readlink -f "$ROOT/current")"
check "v1 仍在 releases 里"  "yes"              "$([[ -d "$ROOT/releases/v1" ]] && echo yes || echo no)"
check "previous 指向被替换的 v1" "$ROOT/releases/v1" "$(readlink -f "$ROOT/previous")"

echo
echo "== 3) v3 的 rollout 失败 → 必须自动回滚到 v2 =="
release3="$(make_release v3 1)"
mkdir -p "$release3/web/dist/client/vendor/fcaptcha"
cat > "$release3/deploy/scripts/rollout.sh" <<'SH'
#!/bin/sh
test -f "$SLORAY_ROOT/.comment-cutover" && touch "$SLORAY_ROOT/gate-observed"
exit 1
SH
if run_activate "$release3" > "$WORK/out3.log" 2>&1; then
  printf '  FAIL  失败的发布竟然返回了 0\n'; FAILED=1
else
  printf '  PASS  失败的发布返回非 0\n'
fi
check "旧协议切换期间已暂停评论写入" yes "$(test -f "$ROOT/gate-observed" && echo yes || echo no)"
check "回滚后已恢复评论写入" no "$(test -f "$ROOT/.comment-cutover" && echo yes || echo no)"
check "current 已回滚到 v2"   "$ROOT/releases/v2" "$(readlink -f "$ROOT/current")"
check "回滚后 previous 恢复为 v1" "$ROOT/releases/v1" "$(readlink -f "$ROOT/previous")"
check "原有五个开机链接在升级回滚后全部保留" 5 "$(find "$UNIT_DIR/test.wants" -type l | wc -l)"
check "v2 的产物完好"         "v2"               "$(cat "$ROOT/current/VERSION")"
check "v3 目录保留以便排查"   "yes"              "$([[ -d "$ROOT/releases/v3" ]] && echo yes || echo no)"
check "回滚时重启了服务"      "yes"              "$(grep -q 'systemctl restart' "$SYSTEMCTL_LOG" && echo yes || echo no)"

echo
echo "== 4) 路径穿越防护：VERSION 里的 ../ 不能逃出 releases =="
# 这是真实威胁：VERSION 来自发布包/构建产物，而 DEST 会被 rm -rf。
# 只在字符串上做前缀比较是不够的 —— releases/../../x 确实以 releases/ 开头。
evil="$(make_release evil 0 '../../pwned')"
if run_activate "$evil" >/dev/null 2>&1; then
  printf '  FAIL  竟然接受了含 ../ 的 VERSION\n'; FAILED=1
else
  printf '  PASS  含 ../ 的 VERSION 被拒绝\n'
fi
check "releases 之外没有出现任何东西" "no" \
  "$([[ -e "$WORK/pwned" ]] && echo yes || echo no)"

echo
echo "== 5) 绝对路径 VERSION 同样要被拒绝 =="
evil2="$(make_release evil2 0 '/tmp/pwned-abs')"
if run_activate "$evil2" >/dev/null 2>&1; then
  printf '  FAIL  竟然接受了绝对路径 VERSION\n'; FAILED=1
else
  printf '  PASS  绝对路径 VERSION 被拒绝\n'
fi

echo
check "回滚后单元仍通过 current 启动" "yes" "$(grep -q "$ROOT/current/bin/sloray" "$UNIT_DIR/sloray@.service" && echo yes || echo no)"
echo "== 6) 已存在的版本必须拒绝，不能删掉正在运行的产物 =="
if run_activate "$release2" >/dev/null 2>&1; then
  printf '  FAIL  重复版本被覆盖\n'; FAILED=1
else
  printf '  PASS  重复版本被拒绝\n'
fi
check "当前版本仍完好" "v2" "$(cat "$ROOT/current/VERSION")"

echo
echo "== 7) 回滚的服务重启失败，评论暂停直到下次成功激活 =="
release4="$(make_release v4 1)"
mkdir -p "$release4/web/dist/client/vendor/fcaptcha"
if RESTART_FAIL=1 run_activate "$release4" > "$WORK/out4.log" 2>&1; then
  echo '  FAIL  回滚未完成却报告成功'; FAILED=1
fi
check "恢复服务失败时保留暂停标记" yes "$(test -f "$ROOT/.comment-cutover" && echo yes || echo no)"
# 管理员重新部署相同旧协议的干净副本时，也应处理上次留下的标记。
recovery="$(make_release recovered 0)"
cat > "$recovery/deploy/scripts/rollout.sh" <<'SH'
#!/bin/sh
test -f "$SLORAY_ROOT/.comment-cutover"
SH
run_activate "$recovery" > "$WORK/recovery.log" 2>&1
check "成功恢复后重新接受评论" no "$(test -f "$ROOT/.comment-cutover" && echo yes || echo no)"

release5="$(make_release v5 0)"
mkdir -p "$release5/web/dist/client/vendor/fcaptcha"
cp "$recovery/deploy/scripts/rollout.sh" "$release5/deploy/scripts/rollout.sh"
run_activate "$release5" > "$WORK/out5.log" 2>&1
check "新评论协议上线后重新接受评论" no "$(test -f "$ROOT/.comment-cutover" && echo yes || echo no)"

echo "== 8) 旧读端回滚先核查数据库中的公开快照 =="
touch "$SLORAY_ENV_FILE"
rm "$ROOT/current/web/dist/server/render-reader.format"
bad="$(make_release incompatible 1)"
if LEGACY_RC=1 run_activate "$bad" > "$WORK/incompatible.log" 2>&1; then FAILED=1; fi
check "存在尚未公开的改稿时不回滚到原文读端" "$ROOT/releases/incompatible" "$(readlink -f "$ROOT/current")"
check "旧读端切换调用可见性检查" yes "$(grep -q 'render disable' "$SYSTEMCTL_LOG" && echo yes || echo no)"
# Recreate the old deployment as the previous release and allow a drained cutover.
ln -sfn "$ROOT/releases/v5" "$ROOT/current"
drained="$(make_release drained 1)"
if run_activate "$drained" > "$WORK/drained.log" 2>&1; then FAILED=1; fi
check "全部源与公开成品一致时恢复旧版本" "$ROOT/releases/v5" "$(readlink -f "$ROOT/current")"

echo "== 9) 正式部署的复查、回滚、同包重试与主机任务中断 =="
baseline="$(make_release v1.0.0 0)"
run_activate "$baseline" > "$WORK/cd-baseline.log" 2>&1
cat > "$WORK/site-hook" <<'SH'
#!/usr/bin/env bash
set -eu
case "$1" in
  renderer) printf '%064d\n' 1 ;;
  guard) [[ ${CD_STALE:-0} == 0 ]] ;;
  verify) test "$(readlink -f "$SLORAY_ROOT/current")" = "$2" ;;
  restart) printf 'operator restart\n' >> "$SYSTEMCTL_LOG" ;;
  complete)
    test "$(readlink -f "$SLORAY_ROOT/current")" = "$2"
    if [[ ${CD_INTERRUPTED:-0} == 1 ]]; then kill -KILL "$PPID"; fi
    [[ ${CD_INCOMPLETE:-0} == 0 ]]
    ;;
  restore) test "$(readlink -f "$SLORAY_ROOT/current")" = "$2" ;;
  api) ;;
  *) exit 1 ;;
esac
SH
chmod +x "$WORK/site-hook"
seal_fixture() {
  printf '%040d\n' 2 > "$1/COMMIT"
  # shellcheck disable=SC2094
  (cd "$1" && find . -type f ! -path ./SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
}
run_cd() {
  SLORAY_CD_HOOK="$WORK/site-hook" SLORAY_ARCHIVE_SHA256="${CD_TEST_DIGEST:-$(printf '%064d' 1)}" \
    SLORAY_RELEASE_VERSION="$(cat "$1/VERSION")" SLORAY_RELEASE_COMMIT="$(cat "$1/COMMIT")" \
    SLORAY_CD_ROLLBACK_FILE="$WORK/rollback" run_activate "$1"
}
candidate="$(make_release v1.1.0 0)"
seal_fixture "$candidate"
if CD_STALE=1 run_cd "$candidate" > "$WORK/cd-stale.log" 2>&1; then FAILED=1; fi
check "过期 main 在切流量前中止" v1.0.0 "$(cat "$ROOT/current/VERSION")"
if CD_INCOMPLETE=1 run_cd "$candidate" > "$WORK/cd-candidate.log" 2>&1; then FAILED=1; fi
check "候选渲染器未就绪时恢复上一版与单元" v1.0.0 "$(cat "$ROOT/current/VERSION")"
check "回滚标记只在复查恢复后写入" yes "$(test -f "$WORK/rollback" && echo yes || echo no)"
run_cd "$candidate" > "$WORK/cd-retry.log" 2>&1
check "同包重试复用已校验的版本目录" v1.1.0 "$(cat "$ROOT/current/VERSION")"
: > "$SYSTEMCTL_LOG"
run_cd "$candidate" > "$WORK/cd-repeat.log" 2>&1
check "已上线的重复请求只复查，不重启服务" "" "$(cat "$SYSTEMCTL_LOG")"
if CD_TEST_DIGEST="$(printf '%064d' 2)" run_cd "$candidate" > "$WORK/cd-digest.log" 2>&1; then FAILED=1; fi
check "同版本不同摘要拒绝覆盖" yes "$(grep -q '与正式发布包不一致' "$WORK/cd-digest.log" && echo yes || echo no)"
interrupted="$(make_release v1.2.0 0)"
seal_fixture "$interrupted"
if CD_INTERRUPTED=1 run_cd "$interrupted" > "$WORK/cd-interrupt.log" 2>&1; then FAILED=1; fi
check "进程被终止后激活状态可恢复" yes "$(test -d "$ROOT/.activation" && echo yes || echo no)"
run_cd "$interrupted" > "$WORK/cd-resume.log" 2>&1
check "中断重试先恢复再重新激活" yes "$(grep -q '恢复未完成的发布' "$WORK/cd-resume.log" && echo yes || echo no)"
check "恢复重试完成并关闭激活记录" v1.2.0 "$(cat "$ROOT/current/VERSION")"
check "中断恢复后 previous 指向上一代 v1.1.0" "$ROOT/releases/v1.1.0" "$(readlink -f "$ROOT/previous")"
check "激活记录已清理" no "$(test -e "$ROOT/.activation" && echo yes || echo no)"
: > "$SYSTEMCTL_LOG"
SLORAY_CD_HOOK="$WORK/site-hook" SLORAY_ROOT="$ROOT" SLORAY_UNIT_DIR="$UNIT_DIR" \
  "$ACTIVATE" --installed "$ROOT/releases/v1.1.0" > "$WORK/cd-operator.log" 2>&1
check "人工回切直接重启已安装版本" v1.1.0 "$(cat "$ROOT/current/VERSION")"
check "人工回切通过主机入口执行" yes "$(grep -q 'operator restart' "$SYSTEMCTL_LOG" && echo yes || echo no)"

echo "== 10) 原生切换和回切恢复代理、启动状态与上一代资产链接 =="
mkdir -p "$WORK/installer"
cp "$SCRIPT_DIR/../cd/site-check.sh" "$WORK/site-hook"
cp "$SCRIPT_DIR"/{render-compat,web-profile,rollout}.sh "$WORK/installer/"
printf '#!/bin/sh\nexit 0\n' > "$WORK/server.py"
chmod +x "$WORK/server.py"
cat > "$BIN/curl" <<'SH'
#!/usr/bin/env bash
set -eu
url="${!#}"
printf 'probe %s\n' "$url" >> "$SYSTEMCTL_LOG"
case "$url" in
  */__sloray_web_mode)
    if [[ -f "$SLORAY_ROOT/.native-web" ]]; then echo native; else echo legacy; fi
    ;;
  https://blog.sloray.com/)
    if [[ "${NATIVE_VERIFY_FAIL:-0}" == 1 && -f "$SLORAY_ROOT/.native-web" && ! -f "$SLORAY_UNIT_DIR/test.active/sloray-web" ]]; then
      printf 502
    elif [[ "${LEGACY_VERIFY_FAIL:-0}" == 1 && ! -f "$SLORAY_ROOT/.native-web" ]]; then
      printf 502
    else printf 200; fi
    ;;
  http://127.0.0.1:8081/)
    if [[ "${NATIVE_PRECHECK_FAIL:-0}" == 1 ]]; then exit 22; fi
    if [[ " $* " == *" -w "* ]]; then printf 200; fi
    ;;
  *)
    if [[ " $* " == *" -w "* ]]; then printf 200; fi
    ;;
esac
SH
chmod +x "$BIN/curl"
touch "$ROOT/.enable-native-web"
native="$(make_release v1.3.0 0)"
mkdir -p "$native/web/dist/server/native-shell"
printf 'native-v1\n' > "$native/deploy/web-profile"
printf '<!doctype html>\n' > "$native/web/dist/server/native-shell/home.html"
printf 'export {};\n' > "$native/web/dist/server/embed-worker.mjs"
seal_fixture "$native"

previous_before_native="$(readlink -f "$ROOT/previous")"
if NATIVE_PRECHECK_FAIL=1 READY_TIMEOUT_SECS=1 run_cd "$native" > "$WORK/cd-native-precheck.log" 2>&1; then FAILED=1; fi
check "尚未切流量时失败保留原 previous" "$previous_before_native" "$(readlink -f "$ROOT/previous")"

if NATIVE_VERIFY_FAIL=1 run_cd "$native" > "$WORK/cd-native-fail.log" 2>&1; then FAILED=1; fi
check "原生切换检查失败后恢复旧版" v1.1.0 "$(cat "$ROOT/current/VERSION")"
check "回滚恢复旧代理模式" no "$(test -f "$ROOT/.native-web" && echo yes || echo no)"
check "回滚恢复 Web 服务和开机链接" yes "$(test -f "$UNIT_DIR/test.active/sloray-web" && test -L "$UNIT_DIR/test.wants/sloray-web" && echo yes || echo no)"
check "回滚清理激活记录" no "$(test -e "$ROOT/.activation" && echo yes || echo no)"
check "切过流量的失败候选保留静态资源" "$ROOT/releases/v1.3.0" "$(readlink -f "$ROOT/previous")"

run_cd "$native" > "$WORK/cd-native-pass.log" 2>&1
check "原生签名包可以重试并切换" v1.3.0 "$(cat "$ROOT/current/VERSION")"
check "原生代理模式启用" yes "$(test -f "$ROOT/.native-web" && echo yes || echo no)"
check "原生模式不运行和启用 Astro Web" yes "$(test ! -e "$UNIT_DIR/test.active/sloray-web" && test ! -L "$UNIT_DIR/test.wants/sloray-web" && echo yes || echo no)"
check "API 原生入口绑定当前已校验发布目录" yes "$(grep -q "SLORAY_NATIVE_WEB_DIR=$ROOT/current/web/dist/server/native-shell" "$UNIT_DIR/sloray@.service" && echo yes || echo no)"
check "检查公开成品覆盖后再切换" yes "$(grep -q 'render check-coverage' "$SYSTEMCTL_LOG" && echo yes || echo no)"

if LEGACY_VERIFY_FAIL=1 SLORAY_OPERATOR_ROLLBACK=1 SLORAY_CD_HOOK="$WORK/site-hook" SLORAY_ROOT="$ROOT" SLORAY_UNIT_DIR="$UNIT_DIR" \
  "$ACTIVATE" --installed "$ROOT/releases/v1.1.0" > "$WORK/cd-legacy-fail.log" 2>&1; then FAILED=1; fi
check "旧版回切验收失败时恢复原生发布" v1.3.0 "$(cat "$ROOT/current/VERSION")"
check "旧版回切失败时恢复原生代理模式" yes "$(test -f "$ROOT/.native-web" && echo yes || echo no)"
check "旧版回切失败时仍不运行和启用 Astro Web" yes "$(test ! -e "$UNIT_DIR/test.active/sloray-web" && test ! -L "$UNIT_DIR/test.wants/sloray-web" && echo yes || echo no)"

SLORAY_OPERATOR_ROLLBACK=1 SLORAY_CD_HOOK="$WORK/site-hook" SLORAY_ROOT="$ROOT" SLORAY_UNIT_DIR="$UNIT_DIR" \
  "$ACTIVATE" --installed "$ROOT/releases/v1.1.0" > "$WORK/cd-native-rollback.log" 2>&1
check "人工回切旧版重新启动 Web" yes "$(test -f "$UNIT_DIR/test.active/sloray-web" && echo yes || echo no)"
check "人工回切旧版还原代理模式" no "$(test -f "$ROOT/.native-web" && echo yes || echo no)"
check "回切保留原生上一代静态资源" "$ROOT/releases/v1.3.0" "$(readlink -f "$ROOT/previous")"

echo
if (( FAILED )); then
  echo "结果：有失败项"
  exit 1
fi
echo "结果：全部通过"
