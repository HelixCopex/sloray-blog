#!/usr/bin/env bash
# Runs the real installer and rollout against fake systemd and a local release tree.
set -euo pipefail

WORK="$(mktemp -d)"
trap 'rm -rf -- "$WORK"' EXIT
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=deploy/scripts/release-layout.sh
source "$SCRIPT_DIR/release-layout.sh"
export SLORAY_ROOT="$WORK/site" SLORAY_UNIT_DIR="$WORK/systemd" SLORAY_ENV_FILE="$WORK/api.env"
export SYSTEMCTL_LOG="$WORK/systemctl.log" READY_TIMEOUT_SECS=1
export PATH="$WORK/bin:$PATH"
mkdir -p "$WORK/bin" "$SLORAY_ROOT/releases" "$SLORAY_UNIT_DIR"

cat > "$WORK/bin/systemctl" <<'SH'
#!/usr/bin/env bash
set -eu
printf 'systemctl %s\n' "$*" >> "$SYSTEMCTL_LOG"
cmd="$1"; shift
case "$cmd" in
  is-enabled) [[ -L "$SLORAY_UNIT_DIR/wants/${!#}" ]]; exit ;;
  is-active) [[ -f "$SLORAY_UNIT_DIR/active/${!#}" ]]; exit ;;
  daemon-reload) exit 0 ;;
esac
for unit in "$@"; do
  [[ "$unit" != sloray-web* ]]
  case "$cmd" in
    enable) mkdir -p "$SLORAY_UNIT_DIR/wants"; ln -sfn '../unit' "$SLORAY_UNIT_DIR/wants/$unit" ;;
    disable) rm -f "$SLORAY_UNIT_DIR/wants/$unit" ;;
    start|restart) mkdir -p "$SLORAY_UNIT_DIR/active"; touch "$SLORAY_UNIT_DIR/active/$unit" ;;
    stop) rm -f "$SLORAY_UNIT_DIR/active/$unit" ;;
  esac
done
SH
cat > "$WORK/bin/systemd-run" <<'SH'
#!/usr/bin/env bash
printf 'systemd-run %s\n' "$*" >> "$SYSTEMCTL_LOG"
if [[ "${!#}" == media-preflight ]]; then exit "${PREFLIGHT_RC:-0}"; fi
if [[ " $* " == *' render check-reader '* ]]; then exit "${READER_RC:-0}"; fi
SH
cat > "$WORK/bin/curl" <<'SH'
#!/usr/bin/env bash
printf 'curl %s\n' "$*" >> "$SYSTEMCTL_LOG"
if [[ "${!#}" == 'http://127.0.0.1:8080/healthz' && ${FAIL_FRESH:-0} == 1 ]]; then exit 22; fi
SH
printf '#!/usr/bin/env bash\nexit 0\n' > "$WORK/bin/journalctl"
chmod +x "$WORK/bin/"*

cat > "$WORK/site-hook" <<'SH'
#!/usr/bin/env bash
set -eu
case "$1" in
  proxy-ready) [[ ${UNPREPARED:-0} == 0 ]] ;;
  renderer) printf '%064d\n' 1 ;;
  guard) [[ ${CD_STALE:-0} == 0 ]] ;;
  verify|restore) [[ "$(readlink -f "$SLORAY_ROOT/current")" == "$2" ]] ;;
  complete)
    [[ "$(readlink -f "$SLORAY_ROOT/current")" == "$2" ]]
    if [[ ${CD_INTERRUPTED:-0} == 1 ]]; then kill -KILL "$PPID"; fi
    [[ ${CD_INCOMPLETE:-0} == 0 ]]
    ;;
  api) ;;
  *) exit 1 ;;
esac
SH
chmod +x "$WORK/site-hook"
ACTIVATE="$SCRIPT_DIR/activate-release.sh"

make_release() {
  local dir="$WORK/release-$1" dist nodefree="${3:-0}"
  dist="$dir/web/dist"
  mkdir -p "$dir/bin" "$dist/server/native-shell" "$dist/client/_astro" "$dir/deploy/scripts" "$dir/deploy/systemd"
  printf '#!/bin/sh\nexit 0\n' > "$dir/bin/sloray"
  chmod +x "$dir/bin/sloray"
  cp "$SCRIPT_DIR/rollout.sh" "$dir/deploy/scripts/"
  cp "$SCRIPT_DIR/../systemd/"*.in "$dir/deploy/systemd/"
  printf '<html></html>\n' > "$dist/server/native-shell/home.html"
  printf 'export {};\n' > "$dist/server/render-worker.mjs"
  printf 'export {};\n' > "$dist/server/embed-worker.mjs"
  printf '%064d\n' 1 > "$dist/server/render-worker.version"
  printf '1\n' > "$dist/server/render-reader.format"
  if [[ "$nodefree" == 1 ]]; then
    rm -f "$dist/server/render-worker.mjs" "$dist/server/embed-worker.mjs"
    printf 'rust-v1\n' > "$dir/deploy/render-profile"
  fi
  printf '%s\n' "${2:-$1}" > "$dir/VERSION"
  printf '%040d\n' 2 > "$dir/COMMIT"
  printf '%s\n' "$dir"
}

seal_fixture() {
  chmod -R a+rX "$1"
  # shellcheck disable=SC2094
  (cd "$1" && find . -type f ! -path ./SHA256SUMS ! -path ./.archive-sha256 -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)
}

run_cd() {
  SLORAY_CD_HOOK="$WORK/site-hook" SLORAY_ARCHIVE_SHA256="${CD_TEST_DIGEST:-$(printf '%064d' 2)}" \
    SLORAY_RELEASE_VERSION="$(<"$1/VERSION")" SLORAY_RELEASE_COMMIT="$(<"$1/COMMIT")" \
    SLORAY_CD_ROLLBACK_FILE="$WORK/rolled-back" "$ACTIVATE" "$1"
}

run_operator() {
  SLORAY_CD_HOOK="$WORK/site-hook" SLORAY_OPERATOR_ROLLBACK=1 "$ACTIVATE" --installed "$1"
}

reject() {
  if "$@" > "$WORK/rejected.log" 2>&1; then
    printf 'FAIL expected rejection: %s\n' "$*" >&2
    exit 1
  fi
}

points_to() { [[ "$(readlink -e "$SLORAY_ROOT/$1")" == "$SLORAY_ROOT/releases/$2" ]]; }

first="$(make_release fresh-failure)"
FAIL_FRESH=1 reject "$ACTIVATE" "$first"
[[ ! -L "$SLORAY_ROOT/current" && ! -L "$SLORAY_ROOT/previous" ]]
[[ ! -e "$SLORAY_UNIT_DIR/sloray@.service" && ! -L "$SLORAY_UNIT_DIR/wants/sloray@8080" ]]
echo 'PASS fresh activation failure restores missing links and unit definitions'

fresh="$(make_release fresh)"
PREFLIGHT_RC=2 reject "$ACTIVATE" "$fresh"
[[ ! -e "$SLORAY_ROOT/releases/fresh" && ! -L "$SLORAY_ROOT/current" ]]
"$ACTIVATE" "$fresh"
points_to current fresh
[[ ! -L "$SLORAY_ROOT/previous" && ! -f "$SLORAY_UNIT_DIR/sloray-web.service" ]]
grep -F "SLORAY_WEB_DIR=$SLORAY_ROOT/current/web/dist" "$SLORAY_UNIT_DIR/sloray@.service" >/dev/null
grep -F "EnvironmentFile=-$SLORAY_ENV_FILE" "$SLORAY_UNIT_DIR/sloray@.service" >/dev/null
grep -F "render-worker --bootstrap" "$SLORAY_UNIT_DIR/sloray-render.service" >/dev/null
if grep -F -- '--entry' "$SLORAY_UNIT_DIR/sloray-render.service" >/dev/null; then exit 1; fi
echo 'PASS blocked media preflight does not reserve version; fresh installation uses only native units'

blocked_reader="$(make_release blocked-reader)"
printf 'SLORAY_DATABASE_URL=postgres://fixture\n' > "$SLORAY_ENV_FILE"
READER_RC=2 reject "$ACTIVATE" "$blocked_reader"
points_to current fresh
[[ ! -e "$SLORAY_ROOT/releases/blocked-reader" ]]
: > "$SLORAY_ENV_FILE"
echo 'PASS incompatible renderer reader refuses the release before publication'

unsafe="$(make_release invalid '../../escape')"
reject "$ACTIVATE" "$unsafe"
[[ ! -e "$WORK/escape" ]]
untrusted="$(make_release untrusted)"
rm -f "$untrusted/web/dist/server/embed-worker.mjs"
reject "$ACTIVATE" "$untrusted"
echo 'PASS invalid version and incomplete package fail before selection'

baseline="$(make_release v1.0.0)"
printf '%s\n' "$BASELINE_COMMIT" > "$baseline/COMMIT"
printf 'native-v1\n' > "$baseline/deploy/web-profile"
printf 'export {};\n' > "$baseline/web/dist/server/entry.mjs"
printf '[Unit]\nDescription=unused old Web\n' > "$baseline/deploy/systemd/sloray-web.service.in"
printf '[Service]\nExecStart=@SLORAY_BIN@ serve\n' > "$baseline/deploy/systemd/sloray@.service.in"
reject "$ACTIVATE" "$baseline"
seal_fixture "$baseline"
cp -a "$baseline" "$SLORAY_ROOT/releases/v1.0.0"
baseline="$SLORAY_ROOT/releases/v1.0.0"
printf '%064d\n' 3 > "$baseline/.archive-sha256"
reject run_operator "$baseline"
printf '%s\n' "$BASELINE_DIGEST" > "$baseline/.archive-sha256"
run_operator "$baseline"
points_to current v1.0.0
grep -F "SLORAY_NATIVE_WEB_DIR=$SLORAY_ROOT/current/web/dist/server/native-shell" "$SLORAY_UNIT_DIR/sloray@.service" >/dev/null
[[ ! -f "$SLORAY_UNIT_DIR/sloray-web.service" ]]
echo 'PASS v1.0.0 installed digest and native environment required; historical Astro unit stays unused'

candidate="$(make_release v1.1.0)"
seal_fixture "$candidate"
UNPREPARED=1 reject run_cd "$candidate"
CD_STALE=1 reject run_cd "$candidate"
points_to current v1.0.0
run_cd "$candidate"
points_to current v1.1.0
points_to previous v1.0.0
run_cd "$candidate"
CD_TEST_DIGEST="$(printf '%064d' 3)" reject run_cd "$candidate"
echo 'PASS prepared-proxy and ref checks, forward activation, same package health recheck and immutable digest'

run_operator "$baseline"
points_to previous v1.1.0
points_to current v1.0.0
PREFLIGHT_RC=2 reject run_operator "$SLORAY_ROOT/releases/v1.1.0"
points_to current v1.0.0
echo 'PASS operator rollback keeps exposed assets; pending media blocks reactivation'

CD_INCOMPLETE=1 reject run_cd "$candidate"
points_to current v1.0.0
points_to previous v1.1.0
[[ -f "$WORK/rolled-back" && ! -e "$SLORAY_ROOT/.activation" ]]
echo 'PASS failure after native exposure restores working v1.0.0 and candidate assets'

CD_INTERRUPTED=1 reject run_cd "$candidate"
points_to current v1.1.0
[[ -f "$SLORAY_ROOT/.activation/native-only" && -f "$SLORAY_ROOT/.activation/web-exposed" ]]
SLORAY_CD_HOOK="$WORK/site-hook" "$ACTIVATE" --recover
points_to current v1.0.0
points_to previous v1.1.0
[[ ! -e "$SLORAY_ROOT/.activation" ]]
if grep -Eq 'systemctl (start|restart|enable) .*sloray-web|:4321/' "$SYSTEMCTL_LOG"; then exit 1; fi
echo 'PASS interrupted activation recovers links, units and exposed assets without any Astro HTTP operation'

nodefree="$(make_release v1.2.0 v1.2.0 1)"
seal_fixture "$nodefree"
run_cd "$nodefree"
points_to current v1.2.0
[[ "$(release_layout "$SLORAY_ROOT/current")" == native ]]
release_node_free "$SLORAY_ROOT/current"
[[ ! -e "$SLORAY_ROOT/current/web/dist/server/chunks" ]]
echo 'PASS node-free native release activates from a package without Node workers'
