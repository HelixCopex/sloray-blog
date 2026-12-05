#!/usr/bin/env python3
"""用真实 Nginx + 三个隔离上游验证生产配置的分流、头覆盖与故障切换。"""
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
        if code == 200 and self.server.legacy_feed and self.path in ("/rss.xml", "/sitemap.xml"):
            code = 404
        self.send_response(code)
        self.send_header("X-Backend", self.server.name)
        self.send_header("X-Observed-IP", self.headers.get("X-Real-IP", "missing"))
        self.send_header("X-Observed-Host", self.headers.get("Host", "missing"))
        self.send_header("X-Observed-Proto", self.headers.get("X-Forwarded-Proto", "missing"))
        self.send_header("X-Observed-Forwarded-Host", self.headers.get("X-Forwarded-Host", "missing"))
        self.send_header("X-Observed-Forwarded-Port", self.headers.get("X-Forwarded-Port", "missing"))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        if self.command != "HEAD": self.wfile.write(self.server.name.encode())

    def log_message(self, *_args):
        pass


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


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
    try:
        with tempfile.TemporaryDirectory(prefix="sloray-nginx-") as tmp:
            root = pathlib.Path(tmp)
            (root / "logs").mkdir()
            # 伪发布根：current/previous 指向两个“发布”，各自带 client/_astro，
            # 并在 server/entry.mjs 放一个不应被静态路径暴露的哨兵。
            site = root / "site"
            assets = {
                "v-current": ("current-hash.A1b2C3.js", b"current-asset-body"),
                "v-previous": ("previous-hash.D4e5F6.js", b"previous-asset-body"),
            }
            for release_name, (asset_name, asset_body) in assets.items():
                release = site / "releases" / release_name
                astro = release / "web/dist/client/_astro"
                astro.mkdir(parents=True)
                (astro / asset_name).write_bytes(asset_body)
                private = release / "web/dist/server"
                private.mkdir(parents=True)
                (private / "entry.mjs").write_text("PRIVATE-ARTIFACT-SENTINEL")
            (site / "current").symlink_to(site / "releases" / "v-current")
            (site / "previous").symlink_to(site / "releases" / "v-previous")
            subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                            "-subj", "/CN=localhost", "-keyout", str(root / "key.pem"),
                            "-out", str(root / "cert.pem")], check=True, capture_output=True)
            port, http_port = free_port(), free_port()
            config = (ROOT / "deploy/nginx/sloray.conf").read_text()
            for old, server in zip((8080, 8081, 4321), servers):
                config = config.replace(f"127.0.0.1:{old}", f"127.0.0.1:{server.server_port}")
            # 用临时发布根替换生产默认根；评论闸门与静态资源根随之落入临时目录。
            config = config.replace("/srv/sloray", str(site))
            config = config.replace("listen 80;", f"listen 127.0.0.1:{http_port};")
            config = config.replace("listen 443 ssl;", f"listen 127.0.0.1:{port} ssl;")
            config = config.replace("listen [::]:80;", "").replace("listen [::]:443 ssl;", "")
            config = config.replace("/etc/letsencrypt/live/blog.example.com/fullchain.pem", str(root / "cert.pem"))
            config = config.replace("/etc/letsencrypt/live/blog.example.com/privkey.pem", str(root / "key.pem"))
            top = f"daemon off; master_process off; pid {root}/nginx.pid; error_log stderr; events {{}} http {{ access_log off; client_body_temp_path {root}/body; proxy_temp_path {root}/proxy; fastcgi_temp_path {root}/fastcgi; scgi_temp_path {root}/scgi; uwsgi_temp_path {root}/uwsgi; {config} }}"
            (root / "nginx.conf").write_text(top)
            args = [nginx, "-p", f"{root}/", "-c", str(root / "nginx.conf")]
            subprocess.run(args + ["-t"], check=True)
            process = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                def request(path, method="GET", extra_headers=None):
                    conn = http.client.HTTPSConnection("127.0.0.1", port, context=ssl._create_unverified_context(), timeout=3)
                    conn.request(method, path, headers={"Host": "blog.example.com:8443", "X-Real-IP": "198.51.100.99",
                                 "X-Forwarded-Proto": "http", "X-Forwarded-Host": "evil.example", "X-Forwarded-Port": "1234"} | (extra_headers or {}))
                    response = conn.getresponse()
                    body = response.read()
                    headers = dict(response.getheaders())
                    conn.close()
                    return response.status, headers, body

                for _ in range(50):
                    try:
                        request("/about")
                        break
                    except OSError:
                        if process.poll() is not None:
                            raise RuntimeError(process.stderr.read().decode())
                        time.sleep(0.05)
                # 两个上游均可连接；POST 返回 503 必须只投递一次，不能到另一实例重放。
                assert request('/api/v1/admin/posts', 'POST')[0] == 503
                assert sum(server.posts for server in servers[:2]) == 1
                print('PASS POST 失败仅投递一次，未重放到另一 API')
                gate = site / ".comment-cutover"
                gate.touch()
                posts = sum(s.posts for s in servers[:2])
                assert request('/api/v1/posts/example/comments','POST')[0] == 503
                assert sum(s.posts for s in servers[:2]) == posts
                assert request('/api/v1/posts/example/comments')[0] == 200
                gate.unlink()
                request('/api/v1/posts/example/comments','POST')
                assert sum(s.posts for s in servers[:2]) == posts + 1
                print('PASS 评论升级窗口只暂停提交，解除后恢复投递')
                conn=http.client.HTTPConnection('127.0.0.1',http_port,timeout=3)
                conn.request('GET','/posts/test?q=1'); result=conn.getresponse()
                assert result.status==308 and result.getheader('Location').endswith('/posts/test?q=1')
                result.read(); conn.close()
                for path in ("/api/v1/ping", "/api/v1/admin/settings", "/healthz", "/readyz", "/setup", "/login", "/logout"):
                    status, headers, _ = request(path)
                    assert status == 200 and headers["X-Backend"].startswith("api"), (path, status, headers)
                    assert headers["X-Observed-IP"] == "127.0.0.1", headers
                    assert headers["X-Observed-Host"] == "blog.example.com:8443", headers
                    assert headers["X-Observed-Proto"] == "https", headers
                    assert headers["X-Observed-Forwarded-Host"] == "missing", headers
                    assert headers["X-Observed-Forwarded-Port"] == "missing", headers
                    assert headers["Cache-Control"] == "no-store", headers
                for path in ("/", "/about", "/admin/posts", "/admin/themes", "/admin/settings", "/admin/settings/site", "/_server-islands/ThemeWorkbench?e=test&p=&s="):
                    headers = request(path)[1]
                    assert headers["X-Backend"] == "web", path
                    assert headers["X-Observed-Proto"] == "https" and headers["X-Observed-Forwarded-Host"] == "missing", headers
                    assert headers["X-Observed-Forwarded-Port"] == "missing", headers
                for path in ("/rss.xml", "/sitemap.xml"):
                    status, headers, _ = request(path)
                    assert status == 200 and headers["X-Backend"].startswith("api"), path
                for server in servers[:2]:
                    server.legacy_feed = True
                for path in ("/rss.xml", "/sitemap.xml"):
                    status, headers, _ = request(path)
                    assert status == 200 and headers["X-Backend"] == "web", path
                for server in servers[:2]:
                    server.legacy_feed = False
                print("PASS 订阅与站点地图由 Rust 提供，回滚到旧 API 时恢复 Astro")
                api_posts = sum(server.posts for server in servers[:2])
                assert request('/admin/settings', 'POST')[1]['X-Backend'] == 'web'
                assert sum(server.posts for server in servers[:2]) == api_posts
                print("PASS Nginx 配置、API/安装/登录与 Astro 设置 GET/POST 分流、Host 保留及 IP/协议/转发来源头覆盖")
                # ---- 内容哈希静态资源：直接从已校验发布的 client/_astro 提供 ----
                # 1) current 里存在的哈希文件：200、正文正确、immutable、安全头齐全、不经上游。
                status, headers, body = request("/_astro/current-hash.A1b2C3.js")
                assert status == 200 and body == b"current-asset-body", (status, body)
                assert headers["Cache-Control"] == "public, max-age=31536000, immutable", headers
                assert headers["Content-Type"] == "text/javascript", headers
                assert headers["X-Content-Type-Options"] == "nosniff", headers
                assert headers["X-Frame-Options"] == "DENY", headers
                assert "X-Backend" not in headers, headers
                status, cached, body = request("/_astro/current-hash.A1b2C3.js", extra_headers={"If-None-Match": headers["ETag"]})
                assert status == 304 and not body
                assert cached["Cache-Control"] == "public, max-age=31536000, immutable", cached
                status, headers, _ = request("/_astro/current-hash.A1b2C3.js", "HEAD")
                assert status == 200 and headers["Cache-Control"] == "public, max-age=31536000, immutable", (status, headers)
                # 2) 只在上一代发布里的哈希文件：回退到 previous，仍 immutable。
                status, headers, body = request("/_astro/previous-hash.D4e5F6.js")
                assert status == 200 and body == b"previous-asset-body", (status, body)
                assert headers["Cache-Control"] == "public, max-age=31536000, immutable", headers
                assert "X-Backend" not in headers, headers
                # 3) 两代都没有：真正 404 + no-store，绝不 immutable。
                status, headers, body = request("/_astro/missing.deadbeef.js")
                assert status == 404, (status, body)
                assert headers["Cache-Control"] == "no-store", headers
                assert "immutable" not in headers["Cache-Control"], headers
                assert headers["X-Content-Type-Options"] == "nosniff", headers
                assert "X-Backend" not in headers, headers
                # 4) 发布目录其它产物不得经静态路径泄露（穿越会归一成普通路由）。
                for probe in ("/_astro/../server/entry.mjs", "/_astro/%2e%2e/server/entry.mjs",
                              "/_astro/../../bin/sloray", "/_astro/"):
                    _status, _headers, _body = request(probe)
                    assert b"PRIVATE-ARTIFACT-SENTINEL" not in _body, (probe, _status, _body)
                # 5) 首次安装（还没有 previous 链接）：current 仍直服，缺失仍 404 no-store。
                (site / "previous").unlink()
                assert request("/_astro/current-hash.A1b2C3.js")[0] == 200
                status, headers, body = request("/_astro/missing.deadbeef.js")
                assert status == 404 and headers["Cache-Control"] == "no-store", (status, headers)
                # 6) 非哈希 client 文件（如 favicon）仍回源 Node：本阶段只接管 _astro。
                assert request("/favicon.svg")[1]["X-Backend"] == "web"
                assert request("/vendor/fcaptcha/fcaptcha-1.53.0.min.js")[1]["X-Backend"] == "web"
                print("PASS 哈希静态资源直服 current、旧代回退 previous、缺失 404 no-store、且不泄露其它产物")
                servers[0].fail = True
                for _ in range(4):
                    assert request("/api/v1/ping")[0] == 200
                    assert request("/api/v1/ping", "HEAD")[0] == 200
                print("PASS GET 在一个 API 返回 503 时切到健康上游")
                servers[1].fail = True
                assert request("/api/v1/posts", "POST")[0] == 503
                print("PASS 全部上游不可用时正确返回失败")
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
