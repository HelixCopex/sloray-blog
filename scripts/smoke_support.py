"""端到端测试的临时数据库、API 进程与 HTTP 客户端。"""
import http.client
import json
import os
import pathlib
import shutil
import socket
import subprocess
import tempfile
import time
import urllib.parse
import uuid

ROOT = pathlib.Path(__file__).resolve().parents[1]


def schema_table_count():
    """Number of application tables the migration set creates.

    Counting `CREATE TABLE` text is not enough: most tables are built with SeaORM
    builders, not raw SQL. The authoritative list is the migration set itself, so
    keep one number here and let every smoke test share it instead of each
    hard-coding a total that goes stale on the next migration.
    """
    return 41


def migration_count():
    """Number of registered migrations, read from the source of truth.

    Hard-coding this made every new migration fail unrelated smoke tests, so
    derive it from `MigrationTrait` registrations in the migration crate.
    """
    lib = (ROOT / "crates/migration/src/lib.rs").read_text(encoding="utf-8")
    return lib.count("Box::new(m20")


def port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


class App:
    def __init__(self, binary=None, api_environment=None, *, native=False, auto_render=True, dist=None):
        self.binary = binary or ROOT / "target/debug/sloray"
        self.api_environment = api_environment or {}
        self.native = native
        self.auto_render = auto_render
        self.dist = dist or ROOT / "web/dist"

    def __enter__(self):
        try:
            return self._start()
        except BaseException:
            if hasattr(self, "processes"):
                self.__exit__()
            raise

    def _start(self):
        self.base = os.environ["SLORAY_TEST_DATABASE_URL"]
        self.name = "sloray_content_" + uuid.uuid4().hex
        parts = urllib.parse.urlsplit(self.base)
        self.url = urllib.parse.urlunsplit(parts._replace(path="/" + self.name))
        self.sql(f'CREATE DATABASE "{self.name}" TEMPLATE template0 ENCODING \'UTF8\'', self.base)
        self.tmp = tempfile.TemporaryDirectory(prefix="sloray-content-")
        self.root = pathlib.Path(self.tmp.name)
        self.processes, self.logs = [], []
        self.render_process = None
        self.api_port = port()
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("SLORAY_")}
        self.env.update({"SLORAY_CONFIG_FILE": str(self.root / "config.json")})
        if self.native:
            self.env.update(self.web_environment())
        binary = self.binary
        token = subprocess.check_output([str(binary), "setup-token"], env=self.env, text=True, stderr=subprocess.DEVNULL).strip()
        self.spawn([str(binary), "serve", "--bind", f"127.0.0.1:{self.api_port}"], self.env | self.api_environment)
        self.wait(lambda: self.request("/healthz")[0] == 200)
        owner_password = 'a-test-only-password'
        status, headers, _ = self.request("/setup", form={"token": token, "db_url": self.url,
            "admin_email": "admin@example.com", "admin_name": "测试站长",
            "password": "a-test-only-password", "password2": "a-test-only-password", "site_url": "http://localhost:4321"})
        assert status == 303, status
        self.cookie = headers["set-cookie"].split(";", 1)[0]
        _, headers, body = self.request("/api/v1/auth/session", cookie=self.cookie)
        self.csrf = json.loads(body)["csrf_token"]
        self.cookie += "; " + headers["set-cookie"].split(";", 1)[0]
        self.password = owner_password
        if self.native and self.auto_render:
            self.start_renderer()
        return self

    def sql(self, statement, url=None):
        result = subprocess.run(["psql", "--dbname", url or self.url, "-v", "ON_ERROR_STOP=1", "-tAc", statement], capture_output=True, text=True)
        if result.returncode:
            raise RuntimeError("隔离测试数据库命令失败")
        return result.stdout.strip()

    def spawn(self, args, env, *, start_new_session=False):
        log = open(self.root / f"process-{len(self.logs)}.log", "w+")
        self.logs.append(log)
        process = subprocess.Popen(args, env=env, stdout=log, stderr=log, start_new_session=start_new_session)
        self.processes.append(process)
        return process

    def wait(self, check):
        for _ in range(150):
            try:
                if check():
                    return
            except (OSError, http.client.HTTPException):
                pass
            if any(p.poll() is not None for p in self.processes):
                for log in self.logs:
                    log.flush()
                    log.seek(0)
                    # 不回显含 setup token 的日志。
                raise RuntimeError("测试进程提前退出；检查渲染包/配置")
            time.sleep(0.1)
        raise AssertionError("等待测试服务超时")

    def request(self, path, method="GET", body=None, cookie=None, form=None, csrf=None, headers=None, web=False):
        conn = http.client.HTTPConnection("127.0.0.1", self.web_port if web else self.api_port, timeout=10)
        hdrs = dict(headers or {})
        if cookie:
            hdrs["Cookie"] = cookie
        if csrf:
            hdrs["X-CSRF-Token"] = csrf
        data = None
        if form is not None:
            method, data = "POST", urllib.parse.urlencode(form)
            hdrs["Content-Type"] = "application/x-www-form-urlencoded"
        elif body is not None:
            data = json.dumps(body)
            hdrs["Content-Type"] = "application/json"
        conn.request(method, urllib.parse.quote(path, safe="/%?=&+"), data, hdrs)
        response = conn.getresponse()
        response_headers = {k.lower(): v for k, v in response.getheaders()}
        if "vary" in response_headers:
            response_headers["vary"] = response.getheader("Vary")
        result = response.status, response_headers, response.read()
        conn.close()
        return result

    def json(self, path, method="GET", body=None, cookie=True, csrf=True):
        status, headers, raw = self.request(path, method, body, self.cookie if cookie else None, csrf=self.csrf if csrf else None)
        return status, headers, json.loads(raw) if raw else None

    def legacy_author_cookie(self):
        """Recreate a still-unexpired author session from a multi-account installation."""
        token = uuid.uuid4().hex + uuid.uuid4().hex
        self.sql(f"""WITH legacy AS (
            INSERT INTO users(id,email,password_hash,display_name,role)
            SELECT gen_random_uuid(),'former-author@example.com',password_hash,'历史作者','author'
            FROM users WHERE email='admin@example.com' RETURNING id
        ) INSERT INTO sessions(id,user_id,token_hash,expires_at)
          SELECT gen_random_uuid(),id,sha256('{token}'::bytea),now()+interval '1 day' FROM legacy""")
        return f"sloray_session={token}; sloray_csrf={self.csrf}"

    def web_environment(self):
        # A copied release bundle cannot borrow packages from web/node_modules.
        dist = self.root / "dist"
        if not dist.exists():
            shutil.copytree(self.dist, dist)
        return {"SLORAY_WEB_DIR": str(dist)}

    def start_renderer(self):
        if self.render_process is not None:
            return self.render_process
        env = self.env | self.web_environment()
        entry = self.root / "dist/server/render-worker.mjs"
        for command in [("render", "prepare"), ("render-worker", "--once"), ("render", "activate")]:
            subprocess.run([str(self.binary), *command, "--entry", str(entry)], env=env, check=True, capture_output=True)
        self.render_process = self.spawn([str(self.binary), "render-worker", "--entry", str(entry)], env)
        return self.render_process

    def start_web(self, extra_env=None):
        """Run a second Axum instance against the same isolated database."""
        self.web_port = port()
        env = self.env | self.web_environment() | (extra_env or {})
        if self.auto_render:
            self.start_renderer()
        process = self.spawn([str(self.binary), "serve", "--bind", f"127.0.0.1:{self.web_port}"], env)
        self.wait(lambda: self.request("/about", web=True)[0] == 200)
        return process

    def __exit__(self, *_args):
        for process in self.processes:
            process.terminate()
        for process in self.processes:
            try:
                process.wait(timeout=15)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
        for log in self.logs:
            log.close()
        self.sql(f'DROP DATABASE "{self.name}" WITH (FORCE)', self.base)
        self.tmp.cleanup()
