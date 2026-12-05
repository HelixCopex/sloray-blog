#!/usr/bin/env python3
"""真实 Nginx 验证过渡候选：标记切换旧版 Web / Axum，且保留请求语义。"""
import contextlib
import http.client
import http.server
import os
import pathlib
import shutil
import socket
import ssl
import subprocess
import tempfile
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parents[1]
SENTINEL = b"PRIVATE-ARTIFACT-SENTINEL"


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.reply()

    def do_POST(self):
        self.server.posts += 1
        self.reply()

    def do_HEAD(self):
        self.reply()

    def reply(self):
        length = int(self.headers.get("Content-Length") or 0)
        request_body = self.rfile.read(length) if length else b""
        code = 503 if self.server.fail or (self.command == "POST" and self.server.post_fail) else 200
        path = self.path.split("?", 1)[0]
        if self.server.legacy_feed and path in ("/rss.xml", "/sitemap.xml"):
            code = 404
        if path == "/admin/pages/preview" and self.command == "POST":
            code = 501
        self.send_response(code)
        self.send_header("X-Backend", self.server.name)
        self.send_header("X-Observed-Path", self.path)
        self.send_header("X-Observed-Body", request_body.decode("utf-8", "replace"))
        self.send_header("X-Observed-IP", self.headers.get("X-Real-IP", "missing"))
        self.send_header("X-Observed-Host", self.headers.get("Host", "missing"))
        self.send_header("X-Observed-Proto", self.headers.get("X-Forwarded-Proto", "missing"))
        self.send_header("X-Observed-Forwarded-Host", self.headers.get("X-Forwarded-Host", "missing"))
        self.send_header("X-Observed-Forwarded-Port", self.headers.get("X-Forwarded-Port", "missing"))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(self.server.name.encode())

    def log_message(self, *_args):
        pass


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def write(path, body):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(body)


def main():
    nginx = os.environ.get("NGINX_BIN") or shutil.which("nginx")
    if not nginx:
        raise SystemExit("需要 nginx；可用 NGINX_BIN 指向本地二进制")
    servers = []
    for name in ("api-a", "api-b", "web"):
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        server.name, server.fail, server.post_fail, server.posts = name, False, True, 0
        server.legacy_feed = False
        threading.Thread(target=server.serve_forever, daemon=True).start()
        servers.append(server)
    api, web = servers[:2], servers[2]
    try:
        with tempfile.TemporaryDirectory(prefix="sloray-nginx-transition-") as tmp:
            root = pathlib.Path(tmp)
            (root / "logs").mkdir()
            site = root / "site"
            current = site / "releases" / "v-current"
            previous = site / "releases" / "v-previous"
            write(current / "web/dist/client/_astro/current-hash.A1b2C3.js", b"current-asset")
            write(current / "web/dist/client/favicon.svg", b"favicon-current")
            write(current / "web/dist/client/licenses/plus-jakarta-sans.txt", b"license-current")
            write(current / "web/dist/client/vendor/fcaptcha/fcaptcha-1.53.0.min.js", b"fcaptcha-current")
            write(current / "web/dist/client/vendor/fcaptcha/LICENSE.txt", b"fcaptcha-license-current")
            write(previous / "web/dist/client/_astro/previous-hash.D4e5F6.js", b"previous-asset")
            write(previous / "web/dist/client/still-ray.svg", b"still-ray-previous")
            write(current / "web/dist/client/licenses/secret.bin", SENTINEL)
            for release in (current, previous):
                write(release / "web/dist/server/entry.mjs", SENTINEL)
                write(release / "web/dist/server/native-shell/404.html", SENTINEL)
            (site / "current").symlink_to(current)
            (site / "previous").symlink_to(previous)
            marker = site / ".native-web"

            subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                            "-subj", "/CN=localhost", "-keyout", str(root / "key.pem"),
                            "-out", str(root / "cert.pem")], check=True, capture_output=True)
            port, http_port = free_port(), free_port()
            config = (ROOT / "deploy/nginx/sloray-transition.conf").read_text()
            assert "error_page 501" not in config, "不能隐式回退 501"
            for old, server in zip((8080, 8081, 4321), servers):
                config = config.replace(f"127.0.0.1:{old}", f"127.0.0.1:{server.server_port}")
            config = config.replace("/srv/sloray", str(site))
            config = config.replace("listen 80;", f"listen 127.0.0.1:{http_port};")
            config = config.replace("listen 443 ssl;", f"listen 127.0.0.1:{port} ssl;")
            config = config.replace("listen [::]:80;", "").replace("listen [::]:443 ssl;", "")
            config = config.replace("/etc/letsencrypt/live/blog.example.com/fullchain.pem", str(root / "cert.pem"))
            config = config.replace("/etc/letsencrypt/live/blog.example.com/privkey.pem", str(root / "key.pem"))
            top = (f"daemon off; master_process off; pid {root}/nginx.pid; error_log stderr; events {{}} "
                   f"http {{ access_log off; client_body_temp_path {root}/body; proxy_temp_path {root}/proxy; "
                   f"fastcgi_temp_path {root}/fastcgi; scgi_temp_path {root}/scgi; uwsgi_temp_path {root}/uwsgi; "
                   f"{config} }}")
            (root / "nginx.conf").write_text(top)
            args = [nginx, "-p", f"{root}/", "-c", str(root / "nginx.conf")]
            subprocess.run(args + ["-t"], check=True)
            process = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                def request(path, method="GET", body=None, source=None):
                    conn = http.client.HTTPSConnection(
                        "127.0.0.1", port, context=ssl._create_unverified_context(), timeout=3,
                        source_address=(source, 0) if source else None)
                    headers = {"Host": "blog.example.com:8443", "X-Real-IP": "198.51.100.99",
                               "X-Forwarded-Proto": "http", "X-Forwarded-Host": "evil.example",
                               "X-Forwarded-Port": "1234"}
                    if body is not None:
                        headers["Content-Type"] = "application/x-www-form-urlencoded"
                    conn.request(method, path, body=body, headers=headers)
                    response = conn.getresponse()
                    result = (response.status, dict(response.getheaders()), response.read())
                    conn.close()
                    return result

                def security(headers):
                    assert headers["X-Content-Type-Options"] == "nosniff", headers
                    assert headers["X-Frame-Options"] == "DENY", headers
                    assert headers["Referrer-Policy"] == "strict-origin-when-cross-origin", headers
                    assert headers["Permissions-Policy"] == "camera=(), microphone=(), geolocation=()", headers
                    assert headers["Strict-Transport-Security"] == "max-age=86400", headers

                def handshake(expected):
                    status, headers, body = request("/__sloray_web_mode")
                    assert status == 200 and body == expected.encode() + b"\n", (status, body)
                    assert headers["Cache-Control"] == "no-store", headers
                    return status, headers, body

                for _ in range(50):
                    try:
                        request("/api/v1/ping")
                        break
                    except OSError:
                        if process.poll() is not None:
                            raise RuntimeError(process.stderr.read().decode())
                        time.sleep(0.05)

                # HTTP 精确 URI 保持。
                exact = "/a%2Fb/post?q=1&next=%2Fhome"
                conn = http.client.HTTPConnection("127.0.0.1", http_port, timeout=3)
                conn.request("GET", exact)
                result = conn.getresponse()
                assert result.status == 308
                assert result.getheader("Location") == f"https://blog.example.com{exact}"
                result.read()
                conn.close()

                # ---- 模式 1：标记不存在 → legacy ----
                assert not marker.exists()
                handshake("legacy")
                status, headers, body = request("/__sloray_web_mode", source="127.0.0.2")
                assert status == 403 and b"legacy" not in body and b"native" not in body, (status, body)
                print("PASS 握手只放行回环；rewrite 阶段守卫拒绝非回环源")

                for path in ("/api/v1/ping", "/healthz", "/readyz", "/setup", "/login", "/logout",
                             "/rss.xml", "/sitemap.xml"):
                    status, headers, _ = request(path)
                    assert status == 200 and headers["X-Backend"].startswith("api"), (path, status, headers)
                    security(headers)
                for path in ("/", "/about", "/posts/example", "/admin/posts", "/admin/settings",
                             "/fragments/widgets", "/admin/themes/workbench"):
                    status, headers, _ = request(path)
                    assert status == 200 and headers["X-Backend"] == "web", (path, status, headers)
                    security(headers)
                print("PASS legacy 模式：API 固定到 Rust，页面到旧版 Web")

                before_web, before_api = web.posts, sum(s.posts for s in api)
                status, headers, _ = request("/admin/settings?x=1", "POST", b"hello=world")
                assert status == 503 and headers["X-Backend"] == "web", (status, headers)
                assert headers["X-Observed-Path"] == "/admin/settings?x=1", headers
                assert headers["X-Observed-Body"] == "hello=world", headers
                assert web.posts == before_web + 1
                status, headers, _ = request("/api/v1/admin/posts?x=1", "POST", b"hello=world")
                assert status == 503 and headers["X-Backend"].startswith("api"), (status, headers)
                assert headers["X-Observed-Path"] == "/api/v1/admin/posts?x=1", headers
                assert headers["X-Observed-Body"] == "hello=world", headers
                assert sum(s.posts for s in api) == before_api + 1
                print("PASS 方法/请求体/查询串原样保留，写入失败不重放")

                # 静态白名单模式无关，在 legacy 下完整检查一次。
                status, headers, body = request("/_astro/current-hash.A1b2C3.js")
                assert status == 200 and body == b"current-asset" and headers["Cache-Control"] == "public, max-age=31536000, immutable"
                status, headers, body = request("/_astro/previous-hash.D4e5F6.js")
                assert status == 200 and body == b"previous-asset" and "immutable" in headers["Cache-Control"]
                for path, expected in (("/favicon.svg", b"favicon-current"),
                                       ("/still-ray.svg", b"still-ray-previous"),
                                       ("/licenses/plus-jakarta-sans.txt", b"license-current"),
                                       ("/vendor/fcaptcha/fcaptcha-1.53.0.min.js", b"fcaptcha-current"),
                                       ("/vendor/fcaptcha/LICENSE.txt", b"fcaptcha-license-current")):
                    status, headers, body = request(path)
                    assert status == 200 and body == expected, (path, status, body)
                    assert headers["Cache-Control"] == "public, max-age=3600", (path, headers)
                    security(headers)
                status, headers, _ = request("/_astro/missing.js")
                assert status == 404 and headers["Cache-Control"] == "no-store"
                status, headers, _ = request("/licenses/missing.txt")
                assert status == 404 and headers["Cache-Control"] == "no-store"
                for probe in ("/server/entry.mjs", "/server/native-shell/404.html",
                              "/_astro/../server/native-shell/404.html", "/licenses/secret.bin"):
                    assert SENTINEL not in request(probe)[2], probe
                print("PASS 静态白名单、current→previous、缓存与安全头、私有产物隔离")

                for server in api:
                    server.legacy_feed = True
                status, headers, body = request("/rss.xml")
                assert status == 200 and headers["X-Backend"] == "web", (status, headers)
                for server in api:
                    server.legacy_feed = False
                print("PASS legacy 模式：订阅 404 才回退旧版 Web")

                # ---- 模式 2：标记存在 → Axum（无需 reload） ----
                marker.touch()
                handshake("native")
                for path in ("/", "/about", "/posts/example", "/admin/posts", "/admin/settings",
                             "/fragments/widgets", "/api/v1/ping", "/healthz", "/rss.xml"):
                    status, headers, _ = request(path)
                    assert status == 200 and headers["X-Backend"].startswith("api"), (path, status, headers)
                    security(headers)
                print("PASS native 模式：页面与 API 都到 Axum，标记切换即时生效")

                before = sum(s.posts for s in api)
                status, headers, _ = request("/admin/settings?x=1", "POST", b"hello=world")
                assert status == 503 and headers["X-Backend"].startswith("api"), (status, headers)
                assert headers["X-Observed-Path"] == "/admin/settings?x=1", headers
                assert headers["X-Observed-Body"] == "hello=world", headers
                assert sum(s.posts for s in api) == before + 1
                status, headers, _ = request("/admin/pages/preview", "POST", b"x=1")
                assert status == 501 and headers["Cache-Control"] == "no-store", (status, headers)
                assert sum(s.posts for s in api) == before + 2
                print("PASS native 模式写入不重放，501 原样透传无隐式回退")

                for server in api:
                    server.legacy_feed = True
                status, headers, body = request("/rss.xml")
                assert status == 404 and SENTINEL not in body, (status, headers)
                for server in api:
                    server.legacy_feed = False
                print("PASS native 模式：订阅 404 不回退旧版")

                assert request("/_astro/current-hash.A1b2C3.js")[0] == 200
                api[0].fail = True
                for _ in range(4):
                    assert request("/api/v1/ping")[0] == 200
                    assert request("/")[1]["X-Backend"].startswith("api")
                print("PASS native 模式两 API 被动故障切换仍有效")
                api[0].fail = False

                gate = site / ".comment-cutover"
                gate.touch()
                before = sum(s.posts for s in api)
                assert request("/api/v1/posts/example/comments", "POST")[0] == 503
                assert sum(s.posts for s in api) == before
                gate.unlink()
                print("PASS 评论闸门在 native 模式仍只暂停 POST")

                # ---- 模式 3：标记删除 → 回滚到 legacy ----
                marker.unlink()
                handshake("legacy")
                assert request("/")[1]["X-Backend"] == "web"
                assert request("/api/v1/ping")[1]["X-Backend"].startswith("api")
                assert request("/_astro/current-hash.A1b2C3.js")[0] == 200
                print("PASS 删除标记后回滚到 legacy，静态仍可用")
            finally:
                process.terminate()
                with contextlib.suppress(subprocess.TimeoutExpired):
                    process.communicate(timeout=5)
                if process.poll() is None:
                    process.kill()
                    process.communicate()
    finally:
        for server in servers:
            server.shutdown()
            server.server_close()


if __name__ == "__main__":
    main()
