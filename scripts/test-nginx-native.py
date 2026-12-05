#!/usr/bin/env python3
"""用真实 Nginx 验证 native-only 候选：动态只到 API，静态只到白名单文件。"""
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
        code = 503 if self.server.fail or (self.command == "POST" and self.server.post_fail) else 200
        # 原生交接状态必须原样透传，不被当作可重试的 5xx，也不能被静态回退吞掉。
        if self.path == "/admin/pages/preview" and self.command == "POST":
            code = 501
        self.send_response(code)
        self.send_header("X-Backend", self.server.name)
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
    for name in ("api-a", "api-b"):
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        server.name, server.fail, server.post_fail, server.posts = name, False, True, 0
        threading.Thread(target=server.serve_forever, daemon=True).start()
        servers.append(server)
    try:
        with tempfile.TemporaryDirectory(prefix="sloray-nginx-native-") as tmp:
            root = pathlib.Path(tmp)
            (root / "logs").mkdir()
            site = root / "site"
            current = site / "releases" / "v-current"
            previous = site / "releases" / "v-previous"

            # current：白名单文件 + 不该经静态路径读到的私有产物。
            write(current / "web/dist/client/_astro/current-hash.A1b2C3.js", b"current-asset")
            write(current / "web/dist/client/favicon.svg", b"favicon-current")
            write(current / "web/dist/client/licenses/plus-jakarta-sans.txt", b"license-current")
            write(current / "web/dist/client/vendor/fcaptcha/fcaptcha-1.53.0.min.js", b"fcaptcha-current")
            write(current / "web/dist/client/vendor/fcaptcha/LICENSE.txt", b"fcaptcha-license-current")
            write(current / "web/dist/client/licenses/secret.bin", SENTINEL)
            write(current / "web/dist/client/vendor/fcaptcha/other.js", SENTINEL)
            # previous：只在这里存在的旧哈希与 still-ray.svg。
            write(previous / "web/dist/client/_astro/previous-hash.D4e5F6.js", b"previous-asset")
            write(previous / "web/dist/client/still-ray.svg", b"still-ray-previous")
            for release in (current, previous):
                write(release / "web/dist/server/entry.mjs", SENTINEL)
                write(release / "web/dist/server/native-shell/404.html", SENTINEL)
            (site / "current").symlink_to(current)
            (site / "previous").symlink_to(previous)

            subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                            "-subj", "/CN=localhost", "-keyout", str(root / "key.pem"),
                            "-out", str(root / "cert.pem")], check=True, capture_output=True)
            port, http_port = free_port(), free_port()
            config = (ROOT / "deploy/nginx/sloray-native.conf").read_text()
            assert "4321" not in config, "native 候选不能包含旧 Astro 上游"
            for old, server in zip((8080, 8081), servers):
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
                def request(path, method="GET", extra_headers=None):
                    conn = http.client.HTTPSConnection("127.0.0.1", port,
                                                      context=ssl._create_unverified_context(), timeout=3)
                    conn.request(method, path,
                                 headers={"Host": "blog.example.com:8443", "X-Real-IP": "198.51.100.99",
                                          "X-Forwarded-Proto": "http", "X-Forwarded-Host": "evil.example",
                                          "X-Forwarded-Port": "1234"} | (extra_headers or {}))
                    response = conn.getresponse()
                    body = response.read()
                    headers = dict(response.getheaders())
                    conn.close()
                    return response.status, headers, body

                for _ in range(50):
                    try:
                        request("/api/v1/ping")
                        break
                    except OSError:
                        if process.poll() is not None:
                            raise RuntimeError(process.stderr.read().decode())
                        time.sleep(0.05)

                def security(headers):
                    assert headers["X-Content-Type-Options"] == "nosniff", headers
                    assert headers["X-Frame-Options"] == "DENY", headers
                    assert headers["Referrer-Policy"] == "strict-origin-when-cross-origin", headers
                    assert headers["Permissions-Policy"] == "camera=(), microphone=(), geolocation=()", headers
                    assert headers["Strict-Transport-Security"] == "max-age=86400", headers

                # HTTP：整段 request_uri 原样保留（含查询与编码字符），且 HTTP 不提供任何内容。
                exact = "/a%2Fb/post?q=1&next=%2Fhome"
                conn = http.client.HTTPConnection("127.0.0.1", http_port, timeout=3)
                conn.request("GET", exact)
                result = conn.getresponse()
                assert result.status == 308, result.status
                assert result.getheader("Location") == f"https://blog.example.com{exact}", result.getheaders()
                result.read()
                conn.close()

                # 动态全部到 API；没有 web 上游，所以任何落到静态白名单之外的请求都必须有 X-Backend。
                dynamic = ("/", "/about", "/posts/example", "/tags", "/tags/example", "/search",
                           "/admin/posts", "/admin/themes", "/admin/settings", "/admin/settings/site",
                           "/admin/themes/workbench", "/fragments/widgets", "/admin/image-source",
                           "/api/v1/ping", "/healthz", "/readyz", "/setup", "/login", "/logout",
                           "/rss.xml", "/sitemap.xml")
                for path in dynamic:
                    status, headers, _ = request(path)
                    assert status == 200 and headers["X-Backend"].startswith("api"), (path, status, headers)
                    assert headers["X-Observed-IP"] == "127.0.0.1", headers
                    assert headers["X-Observed-Host"] == "blog.example.com:8443", headers
                    assert headers["X-Observed-Proto"] == "https", headers
                    assert headers["X-Observed-Forwarded-Host"] == "missing", headers
                    assert headers["X-Observed-Forwarded-Port"] == "missing", headers
                    assert headers["Cache-Control"] == "no-store", headers
                    security(headers)
                print("PASS 动态请求（含订阅/后台/片段/image-source）只到 API，头覆盖与安全头正确")

                # 501 交接状态原样透传，不重试、不被静态回退吞掉。
                before = sum(server.posts for server in servers)
                status, headers, _ = request("/admin/pages/preview", "POST")
                assert status == 501 and headers["Cache-Control"] == "no-store", (status, headers)
                assert sum(server.posts for server in servers) == before + 1
                print("PASS 501 artifact-less 交接原样透传，未重放")

                # 评论闸门：POST 503 只投递一次，GET 仍可用。
                gate = site / ".comment-cutover"
                gate.touch()
                before = sum(server.posts for server in servers)
                assert request("/api/v1/posts/example/comments", "POST")[0] == 503
                assert sum(server.posts for server in servers) == before
                assert request("/api/v1/posts/example/comments")[0] == 200
                gate.unlink()
                assert request("/api/v1/posts/example/comments", "POST")[0] == 503
                assert sum(server.posts for server in servers) == before + 1
                print("PASS 评论闸门只暂停 POST 且不重放")

                # _astro：存在资源 immutable、304 保留缓存头、HEAD 正常、缺失 404 no-store。
                status, headers, body = request("/_astro/current-hash.A1b2C3.js")
                assert status == 200 and body == b"current-asset", (status, body)
                assert headers["Cache-Control"] == "public, max-age=31536000, immutable", headers
                assert headers["Content-Type"] == "text/javascript", headers
                assert "X-Backend" not in headers, headers
                security(headers)
                status, cached, body = request("/_astro/current-hash.A1b2C3.js",
                                               extra_headers={"If-None-Match": headers["ETag"]})
                assert status == 304 and not body, (status, body)
                assert cached["Cache-Control"] == "public, max-age=31536000, immutable", cached
                status, headers, _ = request("/_astro/current-hash.A1b2C3.js", "HEAD")
                assert status == 200 and headers["Cache-Control"] == "public, max-age=31536000, immutable", (status, headers)
                status, headers, body = request("/_astro/previous-hash.D4e5F6.js")
                assert status == 200 and body == b"previous-asset", (status, body)
                assert headers["Cache-Control"] == "public, max-age=31536000, immutable", headers
                status, headers, body = request("/_astro/missing.deadbeef.js")
                assert status == 404 and headers["Cache-Control"] == "no-store", (status, headers)
                assert "immutable" not in headers["Cache-Control"], headers
                security(headers)

                # 非哈希白名单：current 命中、previous 回退、缓存不是 immutable。
                static_ok = {
                    "/favicon.svg": (b"favicon-current", "image/svg+xml"),
                    "/licenses/plus-jakarta-sans.txt": (b"license-current", "text/plain"),
                    "/vendor/fcaptcha/fcaptcha-1.53.0.min.js": (b"fcaptcha-current", "text/javascript"),
                    "/vendor/fcaptcha/LICENSE.txt": (b"fcaptcha-license-current", "text/plain"),
                    "/still-ray.svg": (b"still-ray-previous", "image/svg+xml"),
                }
                for path, (expected, content_type) in static_ok.items():
                    status, headers, body = request(path)
                    assert status == 200 and body == expected, (path, status, body)
                    assert headers["Cache-Control"] == "public, max-age=3600", (path, headers)
                    assert "immutable" not in headers["Cache-Control"], headers
                    assert headers["Content-Type"] == content_type, (path, headers)
                    assert "X-Backend" not in headers, (path, headers)
                    security(headers)
                status, headers, body = request("/licenses/missing.txt")
                assert status == 404 and headers["Cache-Control"] == "no-store", (status, headers)
                assert "X-Backend" not in headers, headers
                security(headers)
                print("PASS 白名单静态文件只从 current→previous 提供，缓存与安全头正确，缺失 404 no-store")

                # 私有产物与非白名单文件始终不可从静态路径读取。
                for probe in ("/server/entry.mjs", "/server/native-shell/404.html",
                              "/native-shell/404.html", "/_astro/../server/native-shell/404.html",
                              "/_astro/%2e%2e/server/entry.mjs", "/licenses/../server/native-shell/404.html",
                              "/vendor/fcaptcha/../../server/entry.mjs", "/licenses/secret.bin",
                              "/vendor/fcaptcha/other.js", "/licenses/../../client/favicon.svg"):
                    _status, _headers, _body = request(probe)
                    assert SENTINEL not in _body, (probe, _status, _body)
                print("PASS 私有 shell/产物与非白名单 client 文件均未从磁盘提供")

                # 故障切换仍然只发生在两个 API 之间。
                servers[0].fail = True
                for _ in range(4):
                    assert request("/api/v1/ping")[0] == 200
                    assert request("/api/v1/ping", "HEAD")[0] == 200
                print("PASS API 被动故障切换正常")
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
