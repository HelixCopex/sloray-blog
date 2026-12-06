#!/usr/bin/env bash
# 不接触真实 systemd；验证生产 rollout 的控制流和就绪等待。
set -euo pipefail
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/bin" "$WORK/root/current/bin" "$WORK/root/shared"
export SLORAY_ROOT="$WORK/root" SLORAY_ENV_FILE="$WORK/api.env"
export SLORAY_SHARED="$WORK/root/shared" READY_TIMEOUT_SECS=2
export TEST_LOG="$WORK/calls" TEST_COUNTER="$WORK/counter"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cat > "$WORK/bin/systemctl" <<'SH'
#!/usr/bin/env bash
printf 'systemctl %s\n' "$*" >> "$TEST_LOG"
SH
cat > "$WORK/bin/systemd-run" <<'SH'
#!/usr/bin/env bash
printf 'systemd-run %s\n' "$*" >> "$TEST_LOG"
exit "${MIGRATION_RC:-0}"
SH
cat > "$WORK/bin/sleep" <<'SH'
#!/usr/bin/env bash
exit 0
SH
cat > "$WORK/bin/curl" <<'SH'
#!/usr/bin/env bash
printf 'curl %s\n' "$*" >> "$TEST_LOG"
case "${!#}" in
  http://127.0.0.1:8081/readyz)
    if [[ "${SECOND_API_FAIL:-0}" == 1 ]]; then exit 22; fi
    ;;
  http://127.0.0.1:8080/)
    if [[ "${WEB_FAIL:-0}" == 1 ]]; then exit 22; fi
    # 页面探针失败时也必须重试，不能把 readyz 当作整站验收。
    if [[ ! -f "$TEST_COUNTER.web" ]]; then touch "$TEST_COUNTER.web"; exit 7; fi
    ;;
esac
n=0
if [[ -f "$TEST_COUNTER" ]]; then n=$(cat "$TEST_COUNTER"); fi
n=$((n + 1)); printf '%s' "$n" > "$TEST_COUNTER"
if [[ "${PROBE_ALWAYS_FAIL:-0}" == 1 ]]; then exit 22; fi
if [[ "$n" == 1 ]]; then exit 22; fi
SH
chmod +x "$WORK/bin/"*
export PATH="$WORK/bin:$PATH"

"$SCRIPT_DIR/rollout.sh" > "$WORK/first.log"
grep -q '/healthz' "$TEST_LOG"
if grep -q ':4321/' "$TEST_LOG"; then echo 'FAIL 首次安装访问了已退役端口'; exit 1; fi
if grep -q 'systemd-run' "$TEST_LOG"; then echo 'FAIL 初次启动不应提前迁移'; exit 1; fi
echo 'PASS 首次启动检查 healthz；第一次探测失败后仍等待成功'

printf '{}' > "$SLORAY_SHARED/config.json"
printf 'SLORAY_DATABASE_URL=postgres://test\n' > "$SLORAY_ENV_FILE"
: > "$TEST_LOG"
printf '0' > "$TEST_COUNTER"
"$SCRIPT_DIR/rollout.sh" > "$WORK/configured.log"
grep -q "EnvironmentFile=-$SLORAY_ENV_FILE" "$TEST_LOG"
grep -q '/readyz' "$TEST_LOG"
[[ "$(grep -c 'http://127.0.0.1:8080/$' "$TEST_LOG")" == 2 ]]
grep -q 'http://127.0.0.1:8081/$' "$TEST_LOG"
grep -q 'systemctl restart sloray@8081' "$TEST_LOG"
echo 'PASS 已配置发布沿用 API 环境文件，逐个等待 readyz'
echo 'PASS 两个 Axum 首页均就绪，首个首页延迟后重试成功'

: > "$TEST_LOG"
if MIGRATION_RC=1 "$SCRIPT_DIR/rollout.sh" > "$WORK/migration.log" 2>&1; then
  echo 'FAIL 迁移失败被忽略'; exit 1
fi
if grep -q 'systemctl restart' "$TEST_LOG"; then echo 'FAIL 迁移失败后重启了服务'; exit 1; fi
echo 'PASS 迁移失败在重启前中止'

: > "$TEST_LOG"
MIGRATION_RC=1 "$SCRIPT_DIR/rollout.sh" --no-migrate > "$WORK/rollback.log"
if grep -q 'systemd-run' "$TEST_LOG"; then echo 'FAIL 人工回切执行了旧迁移'; exit 1; fi
grep -q 'systemctl restart sloray@8081' "$TEST_LOG"
echo 'PASS 人工回切保留已迁移的 schema 并逐个重启 API'

: > "$TEST_LOG"
if PROBE_ALWAYS_FAIL=1 "$SCRIPT_DIR/rollout.sh" > "$WORK/timeout.log" 2>&1; then
  echo 'FAIL 等待超时被忽略'; exit 1
fi
if grep -q 'systemctl restart sloray@8081' "$TEST_LOG"; then echo 'FAIL 第一实例失败后重启了第二实例'; exit 1; fi
echo 'PASS 第一实例就绪超时后保留第二实例'

: > "$TEST_LOG"
if SECOND_API_FAIL=1 "$SCRIPT_DIR/rollout.sh" > "$WORK/second-timeout.log" 2>&1; then
  echo 'FAIL 第二个 API 未就绪却继续发布'; exit 1
fi
grep -q 'systemctl restart sloray@8081' "$TEST_LOG"
if grep -q 'systemctl start sloray-worker.timer' "$TEST_LOG"; then echo 'FAIL API 未就绪却启动了 worker'; exit 1; fi
echo 'PASS 第二个 API 就绪超时后中止发布'

: > "$TEST_LOG"
if WEB_FAIL=1 "$SCRIPT_DIR/rollout.sh" > "$WORK/web-timeout.log" 2>&1; then
  echo 'FAIL Web 未就绪却报告发布成功'; exit 1
fi
if grep -q 'systemctl start sloray-worker.timer' "$TEST_LOG"; then echo 'FAIL Web 失败后启动了 worker'; exit 1; fi
if grep -q 'systemctl restart sloray@8081' "$TEST_LOG"; then echo 'FAIL 第一实例页面未就绪却启动了第二实例'; exit 1; fi
echo 'PASS 第一实例首页持续不可用时保留第二实例并中止发布'
echo '结果：全部通过'
