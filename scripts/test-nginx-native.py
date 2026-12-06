#!/usr/bin/env python3
"""用真实 Nginx 验证生产代理模板，所有请求仅访问本地测试夹具。"""
from collections import Counter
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
CALLBACK = "/api/v1/comment-auth/github/callback?code=fixture-only&state=fixture-state"
CURRENT_JS = "/_astro/current-hash.A1b2C3.js"
PREVIOUS_JS = "/_astro/previous-hash.D4e5F6.js"


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.reply()

    def do_POST(self):
        self.reply()

    do_PATCH = do_POST

    def do_HEAD(self):
        self.reply()

    def reply(self):
        request_body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        self.server.calls[self.command, self.path] += 1
        code = self.server.responses.get((self.command, self.path), self.server.status)
        self.send_response(code)
        self.send_header("X-Backend", self.server.name)
        self.send_header("X-Observed-Path", self.path)
        self.send_header("X-Observed-Body", request_body.decode("ascii"))
        self.send_header("X-Observed-IP", self.headers.get("X-Real-IP", "missing"))
        self.send_header("X-Observed-Forwarded-For", self.headers.get("X-Forwarded-For", "missing"))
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
        server.name, server.status, server.responses, server.calls = name, 200, {}, Counter()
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
            write(current / ("web/dist/client" + CURRENT_JS), b"current-asset")
            write(current / "web/dist/client/favicon.svg", b"favicon-current")
            write(current / "web/dist/client/licenses/plus-jakarta-sans.txt", b"license-current")
            write(current / "web/dist/client/vendor/fcaptcha/fcaptcha-1.53.0.min.js", b"fcaptcha-current")
            write(current / "web/dist/client/vendor/fcaptcha/LICENSE.txt", b"fcaptcha-license-current")
            write(current / "web/dist/client/licenses/secret.bin", SENTINEL)
            write(current / "web/dist/client/vendor/fcaptcha/other.js", SENTINEL)
            # previous：只在这里存在的旧哈希与 still-ray.svg。
            write(previous / ("web/dist/client" + PREVIOUS_JS), b"previous-asset")
            write(previous / ("web/dist/client" + CURRENT_JS), b"shadowed-asset")
            write(previous / "web/dist/client/still-ray.svg", b"still-ray-previous")
            for release in (current, previous):
                write(release / "web/dist/server/render-worker.mjs", SENTINEL)
                write(release / "web/dist/server/embed-worker.mjs", SENTINEL)
                write(release / "web/dist/server/native-shell/404.html", SENTINEL)
            (site / "current").symlink_to(current)
            (site / "previous").symlink_to(previous)

            subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                            "-subj", "/CN=localhost", "-addext", "subjectAltName=IP:127.0.0.1",
                            "-keyout", str(root / "key.pem"),
                            "-out", str(root / "cert.pem")], check=True, capture_output=True)
            port, http_port = free_port(), free_port()
            config = (ROOT / "deploy/nginx/sloray.conf").read_text()
            assert "4321" not in config and ".native-web" not in config, "生产模板不能包含旧 Astro 路由"
            for old, server in zip((8080, 8081), servers):
                config = config.replace(f"127.0.0.1:{old}", f"127.0.0.1:{server.server_port}")
            config = config.replace("/srv/sloray", str(site))
            config = config.replace("listen 80;", f"listen 127.0.0.1:{http_port};")
            config = config.replace("listen 443 ssl;", f"listen 127.0.0.1:{port} ssl;")
            config = config.replace("listen [::]:80;", "").replace("listen [::]:443 ssl;", "")
            config = config.replace("/etc/letsencrypt/live/blog.example.com/fullchain.pem", str(root / "cert.pem"))
            config = config.replace("/etc/letsencrypt/live/blog.example.com/privkey.pem", str(root / "key.pem"))
            access_log = root / "logs/access.log"
            top = (f"daemon off; master_process off; pid {root}/nginx.pid; error_log stderr; events {{}} "
                   f"http {{ access_log {access_log}; client_body_temp_path {root}/body; proxy_temp_path {root}/proxy; "
                   f"fastcgi_temp_path {root}/fastcgi; scgi_temp_path {root}/scgi; uwsgi_temp_path {root}/uwsgi; "
                   f"{config} }}")
            (root / "nginx.conf").write_text(top)
            args = [nginx, "-p", f"{root}/", "-c", str(root / "nginx.conf")]
            subprocess.run(args + ["-t"], check=True)
            process = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                tls = ssl.create_default_context(cafile=str(root / "cert.pem"))

                def request(path, method="GET", extra_headers=None, *, body=None, source=None):
                    with contextlib.closing(http.client.HTTPSConnection(
                        "127.0.0.1", port, context=tls, timeout=3,
                        source_address=(source, 0) if source else None,
                    )) as conn:
                        conn.request(method, path, body=body,
                                     headers={"Host": "blog.example.com:8443", "X-Real-IP": "198.51.100.99",
                                              "X-Forwarded-For": "198.51.100.99, 127.0.0.1",
                                              "X-Forwarded-Proto": "http", "X-Forwarded-Host": "untrusted.example",
                                              "X-Forwarded-Port": "1234"} | (extra_headers or {}))
                        response = conn.getresponse()
                        return response.status, dict(response.getheaders()), response.read()

                def deliveries(method, path):
                    return sum(server.calls[method, path] for server in servers)

                for _ in range(50):
                    try:
                        request("/api/v1/ping")
                        break
                    except OSError:
                        if process.poll() is not None:
                            raise RuntimeError(process.stderr.read().decode())
                        time.sleep(0.05)
                else:
                    raise RuntimeError("Nginx 未就绪")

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

                probe_path = "/__sloray_native"
                status, headers, body = request(probe_path)
                assert status == 200 and body == b"native\n", (status, body)
                assert headers["Cache-Control"] == "no-store", headers
                assert headers["Content-Type"] == "text/plain", headers
                status, _, body = request(probe_path, source="127.0.0.2")
                assert status == 403 and b"native" not in body, (status, body)
                assert deliveries("GET", probe_path) == 0
                print("PASS 原生代理探针仅接受指定回环来源，且不转发到 API")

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
                    assert headers["X-Observed-Forwarded-For"] == "127.0.0.1", headers
                    assert headers["X-Observed-Host"] == "blog.example.com:8443", headers
                    assert headers["X-Observed-Proto"] == "https", headers
                    assert headers["X-Observed-Forwarded-Host"] == "missing", headers
                    assert headers["X-Observed-Forwarded-Port"] == "missing", headers
                    assert headers["Cache-Control"] == "no-store", headers
                    security(headers)
                print("PASS 动态请求（含订阅/后台/片段/image-source）只到 API，头覆盖与安全头正确")

                for path in ("/rss.xml", "/sitemap.xml", "/missing-page"):
                    before = deliveries("GET", path)
                    for server in servers:
                        server.responses["GET", path] = 404
                    status, headers, _ = request(path)
                    assert status == 404 and headers["Cache-Control"] == "no-store", (path, status, headers)
                    assert deliveries("GET", path) == before + 1, path
                print("PASS 动态和订阅的 404 保持原状态，不走旧回退")

                # 普通后台表单和 API 写入都必须保留请求语义，不能重放失败的写入。
                for method, path in (("POST", "/admin/settings?x=1&next=%2Fhome"),
                                     ("PATCH", "/api/v1/admin/posts/example?x=1")):
                    for server in servers:
                        server.responses[method, path] = 503
                    status, headers, _ = request(path, method, body=b"hello=world",
                                                 extra_headers={"Content-Type": "application/x-www-form-urlencoded"})
                    assert status == 503 and headers["Cache-Control"] == "no-store", (status, headers)
                    assert headers["X-Observed-Path"] == path and headers["X-Observed-Body"] == "hello=world", headers
                    assert deliveries(method, path) == 1, (method, path)
                print("PASS 写入转发保留方法、查询串和请求体，上游 503 时不重放")

                # 评论闸门仅暂停写入，撤销后恢复提交。
                comment = "/api/v1/posts/example/comments"
                gate = site / ".comment-cutover"
                gate.touch()
                assert request(comment, "POST")[0] == 503
                assert deliveries("POST", comment) == 0
                assert request(comment)[0] == 200
                gate.unlink()
                assert request(comment, "POST")[0] == 200
                assert deliveries("POST", comment) == 1
                print("PASS 评论闸门只暂停 POST，解除后恢复投递")

                for server in servers:
                    server.responses["GET", CALLBACK] = 503
                status, headers, _ = request(CALLBACK)
                assert status == 503 and headers["X-Observed-Path"] == CALLBACK, (status, headers)
                assert deliveries("GET", CALLBACK) == 1
                log = access_log.read_text()
                assert "/api/v1/ping" in log and "fixture-only" not in log and "fixture-state" not in log
                print("PASS OAuth 回调不重试，查询参数不记入访问日志")

                # _astro：存在资源 immutable、304 保留缓存头、HEAD 正常、缺失 404 no-store。
                status, headers, body = request(CURRENT_JS)
                assert status == 200 and body == b"current-asset", (status, body)
                assert headers["Cache-Control"] == "public, max-age=31536000, immutable", headers
                assert headers["Content-Type"] == "text/javascript", headers
                assert "X-Backend" not in headers, headers
                security(headers)
                status, cached, body = request(CURRENT_JS, extra_headers={"If-None-Match": headers["ETag"]})
                assert status == 304 and not body, (status, body)
                assert cached["Cache-Control"] == "public, max-age=31536000, immutable", cached
                security(cached)
                status, headers, body = request(CURRENT_JS, "HEAD")
                assert status == 200 and not body, (status, body)
                assert headers["Cache-Control"] == "public, max-age=31536000, immutable", headers
                status, headers, body = request(PREVIOUS_JS)
                assert status == 200 and body == b"previous-asset", (status, body)
                assert headers["Cache-Control"] == "public, max-age=31536000, immutable", headers
                assert "X-Backend" not in headers, headers
                security(headers)
                status, headers, body = request("/_astro/missing.deadbeef.js")
                assert status == 404 and headers["Cache-Control"] == "no-store", (status, headers)
                assert "X-Backend" not in headers, headers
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

                # 普通路径经过 Axum，发布目录内的私有文件和非白名单 client 文件不直出。
                for path in ("/server/render-worker.mjs", "/server/embed-worker.mjs",
                             "/server/native-shell/404.html", "/native-shell/404.html",
                             "/licenses/secret.bin", "/vendor/fcaptcha/other.js"):
                    status, headers, body = request(path)
                    assert status == 200 and headers["X-Backend"].startswith("api-"), (path, status, headers)
                    assert SENTINEL not in body, path
                print("PASS 私有页面壳和编译器、非白名单 client 文件均不从磁盘提供")

                # 首次安装没有 previous 链接，当前资源仍可用。
                (site / "previous").unlink()
                assert request(CURRENT_JS)[2] == b"current-asset"
                for path in (PREVIOUS_JS, "/still-ray.svg"):
                    status, headers, _ = request(path)
                    assert status == 404 and headers["Cache-Control"] == "no-store", (path, status, headers)
                    assert "X-Backend" not in headers, headers
                print("PASS 首次安装没有 previous 时，当前资源仍直出，缺失返回 404 no-store")

                # 确认至少一次请求确实抵达故障实例，健康实例完成响应。
                servers[0].responses["GET", "/failover-check"] = 503
                for _ in range(4):
                    status, headers, _ = request("/failover-check")
                    assert status == 200 and headers["X-Backend"] == "api-b", (status, headers)
                assert servers[0].calls["GET", "/failover-check"] >= 1
                assert request("/failover-check", "HEAD")[0] == 200
                for server in servers:
                    server.status = 503
                status, headers, _ = request("/readyz")
                # 503 可由应用返回，两个上游都被被动摘除时则由 Nginx 返回 502。
                assert status in (502, 503), (status, headers)
                assert headers.get("Cache-Control") in (None, "no-store"), headers
                assert request(CURRENT_JS)[2] == b"current-asset"
                print("PASS GET 从故障 API 切换到健康 API，两台均故障时就绪失败但静态仍可用")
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
