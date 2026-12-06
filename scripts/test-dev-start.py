#!/usr/bin/env python3
"""真实进程/HTTP 验证依赖同步、迁移顺序、共用配置及进程组清理。"""
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parent.parent


def port():
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        return listener.getsockname()[1]


def wait(condition):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if condition():
            return
        time.sleep(0.1)
    raise AssertionError("启动器状态等待超时")


def alive(pid):
    try:
        # 被 PID 1 尚未回收的 zombie 已经退出，不再占有端口或执行任务。
        return Path(f"/proc/{pid}/stat").read_text().split(") ", 1)[1][0] != "Z"
    except FileNotFoundError:
        return False


MOCK = '''#!/usr/bin/env python3
import http.server, json, os, pathlib, subprocess, sys, time
root = pathlib.Path(os.environ['DEV_TEST_ROOT'])
mode = 'install' if 'install' in sys.argv else ('build' if 'build' in sys.argv else sys.argv[1])
if mode == 'render': mode = 'render-' + sys.argv[2]
if mode == 'render-worker' and '--once' in sys.argv: mode = 'render-initial'
state = root / (mode + '.json')
pending = state.with_suffix('.tmp')
pending.write_text(json.dumps({
    'pid': os.getpid(), 'config': os.environ['SLORAY_CONFIG_FILE'], 'args': sys.argv[1:],
    'bundle': os.environ.get('SLORAY_WEB_DIR')}))
pending.replace(state)
if mode == 'build': sys.exit(0)
if mode == 'install':
    if os.environ.get('DEV_TEST_FAIL_INSTALL'): sys.exit(8)
    (root / 'web/node_modules').mkdir(exist_ok=True)
    sys.exit(0)
if mode == 'migrate':
    assert sys.argv[2:] == ['up'], '开发启动只能 migrate up'
    if os.environ.get('DEV_TEST_MIGRATION_CHILD'):
        subprocess.Popen([sys.executable, __file__, 'migration-child'])
    while os.environ.get('DEV_TEST_BLOCK_MIGRATION') and not (root / 'finish-migration').exists():
        time.sleep(0.1)
    if os.environ.get('DEV_TEST_FAIL_MIGRATION'): sys.exit(9)
    (root / 'migrated').touch()
    sys.exit(0)
for step, previous, marker in (
    ('render-prepare', 'migrated', 'prepared'),
    ('render-initial', 'prepared', 'rendered'),
    ('render-activate', 'rendered', 'activated'),
):
    if mode == step:
        assert (root / previous).exists(), '渲染初始化顺序错误'
        if os.environ.get('DEV_TEST_FAIL_RENDER') == step: sys.exit(6)
        (root / marker).touch()
        sys.exit(0)
if mode in ('worker','render-worker'): assert (root / 'activated').exists(), '启用渲染后才能启动 worker'
if mode == 'worker' and os.environ.get('DEV_TEST_FAIL_WORKER'):
    sys.exit(7)
if mode in ('worker', 'render-worker', 'grandchild', 'migration-child'):
    while True: time.sleep(1)
assert mode == 'serve', mode
subprocess.Popen([sys.executable, __file__, 'grandchild'])
port = int(sys.argv[-1].split(':')[-1])
class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        code = 200
        if self.path == '/readyz':
            code = 200 if (root / 'ready').exists() else 503
            if (root / 'redirect').exists(): code = 302
            if mode == 'serve':
                with (root / 'probes').open('a') as probes:
                    print(code, file=probes)
        self.send_response(code)
        self.end_headers()
    def log_message(self, *args): pass
http.server.HTTPServer.allow_reuse_address = True
http.server.HTTPServer(('127.0.0.1', port), Handler).serve_forever()
'''


with tempfile.TemporaryDirectory(prefix="sloray dev start ") as directory:
    fixture = Path(directory)
    (fixture / "scripts").mkdir()
    (fixture / "deploy/scripts").mkdir(parents=True)
    shutil.copyfile(ROOT / "deploy/scripts/check-node.cjs", fixture / "deploy/scripts/check-node.cjs")
    (fixture / "web").mkdir()
    (fixture / "tools").mkdir()
    launcher = fixture / "scripts/dev-start.sh"
    shutil.copyfile(ROOT / "scripts/dev-start.sh", launcher)
    shutil.copyfile(ROOT / "scripts/dev-log.sh", fixture / "scripts/dev-log.sh")
    for helper in ("dev-database.cjs", "dev-dependencies.cjs"):
        shutil.copyfile(ROOT / "scripts" / helper, fixture / "scripts" / helper)
    database = fixture / "scripts/dev-db.sh"
    database.write_text('#!/usr/bin/env bash\nset -eu\n[[ "$1" == start ]]\ntouch "$DEV_TEST_ROOT/local-db-started"\n')
    database.chmod(0o755)
    launcher.chmod(0o755)
    mock = fixture / "tools/mock"
    mock.write_text(MOCK)
    mock.chmod(0o755)
    cargo = fixture / "tools/cargo"
    cargo.write_text('''#!/usr/bin/env bash
set -eu
mkdir -p "$DEV_TEST_ROOT/target/debug"
cp "$DEV_TEST_ROOT/tools/mock" "$DEV_TEST_ROOT/target/debug/sloray"
''')
    cargo.chmod(0o755)
    shutil.copyfile(mock, fixture / "tools/pnpm")
    (fixture / "tools/pnpm").chmod(0o755)
    legacy = fixture / "web/.dev-cache/runtime/config.json"
    legacy.parent.mkdir(parents=True)
    legacy.write_text('{"database_url":"postgres://external.example/test","secret":"must-not-be-printed"}')
    env = {key: value for key, value in os.environ.items()
           if not key.startswith("SLORAY_") and key != "CARGO_TARGET_DIR"}
    web_port, old_port = port(), port()
    while old_port == web_port:
        old_port = port()
    env |= {"PATH": f"{fixture / 'tools'}:{env['PATH']}",
            "DEV_TEST_ROOT": str(fixture), "SLORAY_DEV_API_PORT": str(old_port),
            "SLORAY_DEV_WEB_PORT": str(web_port)}

    def database_mode(config, **overrides):
        return subprocess.check_output(['node', fixture / 'scripts/dev-database.cjs', config, fixture / 'pg'],
                                       cwd=fixture, env=env | overrides, text=True).strip()

    missing = fixture / 'not-initialized.json'
    assert database_mode(missing) == 'managed'
    assert database_mode(legacy) == 'external'
    assert database_mode(missing, SLORAY_DEV_DB_MODE='external') == 'external'
    (fixture / '.env').write_text('SLORAY_DATABASE_URL="postgres://external.example/test"\n')
    assert database_mode(missing) == 'external'
    (fixture / '.env').unlink()
    local = fixture / 'local.json'
    local.write_text('{"database_url":"postgres://sloray:fixture@127.0.0.1:55433/sloray"}')
    (fixture / 'pg').mkdir()
    (fixture / 'pg/port').write_text('55433\n')
    assert database_mode(local) == 'managed'
    print('PASS 首次安装、已配置外部库、.env 覆盖及项目库自定义端口的识别')

    def record(name):
        return json.loads((fixture / f"{name}.json").read_text())

    def run(extra=None, cwd=None):
        return subprocess.Popen([str(launcher)], cwd=cwd or fixture, env=env | (extra or {}),
                                stdout=output, stderr=output)

    def verify_cleanup():
        for name in services:
            if (fixture / f"{name}.json").exists():
                wait(lambda: not alive(record(name)["pid"]))
        if (fixture / "serve.json").exists():
            assert not Path(record("serve")["bundle"]).exists(), "退出后必须回收私有构建产物"

    services = ("serve", "worker", "render-worker", "grandchild", "migrate", "migration-child",
                "render-prepare", "render-initial", "render-activate")
    def clear():
        for name in ("install", "build", *services):
            (fixture / f"{name}.json").unlink(missing_ok=True)
        for name in ("migrated", "finish-migration", "prepared", "rendered", "activated"):
            (fixture / name).unlink(missing_ok=True)

    def stop(process):
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=12)

    def response_status(path):
        connection = http.client.HTTPConnection("127.0.0.1", int(env["SLORAY_DEV_WEB_PORT"]), timeout=2)
        connection.request("GET", path)
        response = connection.getresponse()
        response.read()
        connection.close()
        return response.status

    with open(fixture / "output.log", "w+") as output:
        def logs():
            return (fixture / "output.log").read_text()

        process = run({"DEV_TEST_BLOCK_MIGRATION": "1"})
        try:
            wait(lambda: (fixture / "serve.json").exists() and (fixture / "grandchild.json").exists())
            assert record("serve")["args"] == ["serve", "--bind", f"127.0.0.1:{env['SLORAY_DEV_WEB_PORT']}"]
            with socket.socket() as old_listener:
                old_listener.bind(("127.0.0.1", int(env["SLORAY_DEV_API_PORT"])))
            wait(lambda: "HTTP 503" in logs())
            assert not (fixture / "worker.json").exists(), "未就绪不能启动 worker"
            assert not (fixture / "migrate.json").exists(), "数据库不可用时不尝试迁移"
            assert not (fixture / "local-db-started").exists(), "已有外部数据库时不能启动项目库"
            assert response_status("/setup") == 200 and response_status("/readyz") == 503
            assert (fixture / "web/node_modules").is_dir(), "首次启动自动安装依赖"
            assert record("install")["args"] == ["--dir", str(fixture / "web"), "install", "--frozen-lockfile"]
            (fixture / "redirect").touch()
            wait(lambda: "HTTP 302" in logs())
            assert not (fixture / "migrate.json").exists(), "重定向不能触发迁移"
            (fixture / "ready").touch()
            (fixture / "redirect").unlink()
            wait(lambda: (fixture / "migrate.json").exists())
            time.sleep(1.5)
            assert not (fixture / "worker.json").exists(), "迁移尚未完成不能启动 worker"
            (fixture / "finish-migration").touch()
            wait(lambda: (fixture / "worker.json").exists())
            wait(lambda: (fixture / "render-worker.json").exists())
            worker_pid = record("worker")["pid"]
            (fixture / "ready").unlink()
            wait(lambda: logs().count("HTTP 503") == 2)
            probe_log = fixture / "probes"
            previous_count = probe_log.read_text().count("503")
            wait(lambda: probe_log.read_text().count("503") > previous_count)
            (fixture / "ready").touch()
            wait(lambda: logs().count("HTTP 200") == 2)
            assert logs().count("HTTP 503") == 2
            assert logs().count("已启动 migrate，") == 1
            assert record("worker")["pid"] == worker_pid
            print("PASS 重定向阻止迁移，运行期数据库掉线及恢复只记录状态变化，恢复后复用 worker")
            for name in ("install", "serve", "migrate", "worker", "render-prepare", "render-initial", "render-activate"):
                assert record(name)["config"] == str(legacy)
            for name in ("render-prepare", "render-initial", "render-activate", "render-worker"):
                assert record(name)["args"][-1] == str(Path(record("serve")["bundle"]) / "server/render-worker.mjs")
            process.send_signal(signal.SIGINT)
            assert process.wait(timeout=12) == 130
            verify_cleanup()
            for log in (fixture / ".dev-cache/dev").glob("*.log"):
                assert log.stat().st_mode & 0o777 == 0o600
            print("PASS 首次依赖安装、旧 web 配置复用、等待数据库和迁移后启动 worker、私有日志及 Ctrl+C 清理")
        finally:
            stop(process)

        # 显式相对配置在 cd 前解析；worker 退出必须带走其它服务。
        clear()
        process = run({"SLORAY_CONFIG_FILE": ".dev-cache/runtime/config.json",
                       "DEV_TEST_FAIL_WORKER": "1"}, cwd=fixture / "web")
        try:
            assert process.wait(timeout=15) != 0
            assert record("worker")["config"] == str(legacy)
            verify_cleanup()
            output.flush()
            text = (fixture / "output.log").read_text()
            assert "worker 意外退出（状态 7）" in text
            assert "must-not-be-printed" not in text
            assert all(re.fullmatch(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d{4} "
                                    r"\[(INFO|WARN|ERROR)\] \[dev-start.sh\] .+", line)
                       for line in text.splitlines())
            print("PASS 相对路径共用配置、worker 失败停止全部服务、未输出配置密钥")
        finally:
            stop(process)

        clear()
        process = run({"DEV_TEST_FAIL_MIGRATION": "1"})
        try:
            assert process.wait(timeout=15) != 0
            assert not (fixture / "worker.json").exists()
            verify_cleanup()
            output.flush()
            assert "数据库迁移失败（状态 9）" in (fixture / "output.log").read_text()
            print("PASS 迁移失败阻止 worker，停止 Axum 并提示迁移日志")
        finally:
            stop(process)

        clear()
        process = run({"DEV_TEST_FAIL_RENDER": "render-initial"})
        try:
            assert process.wait(timeout=15) != 0
            assert not (fixture / "render-activate.json").exists() and not (fixture / "worker.json").exists()
            verify_cleanup()
            assert "render-initial 意外退出（状态 6）" in logs()
            print("PASS 首轮渲染失败阻止启用成品和 worker，并回收 Axum 与构建产物")
        finally:
            stop(process)

        clear()
        process = run({"DEV_TEST_BLOCK_MIGRATION": "1", "DEV_TEST_MIGRATION_CHILD": "1"})
        try:
            wait(lambda: (fixture / "migration-child.json").exists())
            process.send_signal(signal.SIGINT)
            assert process.wait(timeout=12) == 130
            assert not (fixture / "worker.json").exists()
            verify_cleanup()
            print("PASS Ctrl+C 中断迁移时清理迁移进程组及子进程")
        finally:
            stop(process)

        clear()
        process = run({"DEV_TEST_FAIL_INSTALL": "1"})
        assert process.wait(timeout=5) != 0
        assert not (fixture / "serve.json").exists() and not (fixture / "build.json").exists()
        print("PASS 锁定依赖安装失败时不启动任何业务服务")

        # 没有配置的新环境仍能使用安装向导，不执行无连接串的迁移。
        clear()
        legacy.unlink()
        (fixture / "ready").unlink()
        process = run()
        try:
            wait(lambda: (fixture / "grandchild.json").exists())
            time.sleep(1.5)
            assert response_status("/setup") == 200
            assert (fixture / "local-db-started").exists(), "首次启动应自动启动项目库"
            assert not (fixture / "migrate.json").exists() and not (fixture / "worker.json").exists()
            assert record("serve")["config"] == str(fixture / ".dev-cache/runtime/config.json")
            process.send_signal(signal.SIGTERM)
            assert process.wait(timeout=12) == 143
            verify_cleanup()
            print("PASS 无配置首次启动保留 /setup，SIGTERM 停止全部服务")
        finally:
            stop(process)

        # 拒绝占用端口，既有服务仍可使用；不尝试杀掉其它开发终端。
        with socket.socket() as existing:
            existing.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            existing.bind(("127.0.0.1", int(env["SLORAY_DEV_WEB_PORT"])))
            existing.listen()
            assert run().wait(timeout=5) != 0
            existing.getsockname()
        primary = fixture / ".dev-cache/runtime/config.json"
        primary.parent.mkdir(parents=True)
        primary.write_text("{}")
        legacy.write_text('{"secret":"must-not-be-printed"}')
        assert run().wait(timeout=5) != 0
        output.flush()
        assert "先停止旧开发终端" in (fixture / "output.log").read_text()
        assert "请显式指定 SLORAY_CONFIG_FILE" in (fixture / "output.log").read_text()
        print("PASS 端口冲突及两份配置时明确拒绝启动，不接管既有进程")
