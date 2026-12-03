#!/usr/bin/env python3
"""生产构建整站 Lighthouse：隔离数据库、真实登录、冷浏览器与默认限速。"""
import argparse
import contextlib
import http.client
import http.server
import hashlib
import importlib.util
import json
import os
import pathlib
import shlex
import socket
import struct
import subprocess
import threading
import time
import urllib.parse
import urllib.request
import zlib

from comment_fixtures import reader_session
from smoke_support import App, ROOT, port

objects_spec = importlib.util.spec_from_file_location("fake_objects", ROOT / "scripts/fake-objects.py")
objects_module = importlib.util.module_from_spec(objects_spec)
objects_spec.loader.exec_module(objects_module)


@contextlib.contextmanager
def proxy(app, web_port, *, admin=False, setup_port=None, comment_state=None):
    reader = reader_session(app) if comment_state == 'comment-reader-open' else None
    class Proxy(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_args):
            pass

        def forward(self):
            path = self.path.split("?", 1)[0]
            if (comment_state == 'comment-step-up-open' and self.command == 'POST'
                    and path == '/api/v1/comment-captcha/api/score'):
                # Isolate the visible step-up UI from risk scoring. This fixture never issues a ticket.
                self.rfile.read(int(self.headers.get("Content-Length", "0")))
                data = b'{"success":false,"reason":"additional_verification_required"}'
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Cache-Control", "no-store")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)
                return
            native = path in ("/login", "/logout", "/setup", "/healthz", "/readyz") or path.startswith("/api/")
            target = (setup_port or app.api_port) if native else web_port
            conn = http.client.HTTPConnection("127.0.0.1", target, timeout=30)
            headers = {k: v for k, v in self.headers.items() if k.lower() not in ("connection", "accept-encoding")}
            # Isolated audit origins supply only the identity required for their UI state.
            # Keep credentials out of CLI arguments and Lighthouse configuration/reports.
            if admin:
                headers["Cookie"] = app.cookie
            elif reader and path.startswith("/api/v1/comment-auth/"):
                headers["Cookie"] = "sloray_reader=" + reader
            body = self.rfile.read(int(self.headers.get("Content-Length", "0")))
            method = self.command
            if admin and comment_state == 'page-preview' and method == 'GET' and path == '/admin/pages/preview':
                # Navigation audits start with GET. Forward the editor's real authenticated preview POST.
                method = 'POST'
                fields = {'title':'未保存的预览样稿','summary':'预览页面编排','slug':'reading','body_md':'## 草稿正文',
                          'design':json.dumps({'width':'wide','header':'tonal','blocks':[{'kind':'body'},{'kind':'applications'}]}),
                          'dock_icon':'reading','csrf_token':app.csrf}
                body = urllib.parse.urlencode(fields).encode()
                headers.update({'Content-Type':'application/x-www-form-urlencoded','Content-Length':str(len(body)),
                                'Origin':'http://' + self.headers['Host']})
            try:
                conn.request(method, self.path, body, headers)
                result = conn.getresponse()
                data = result.read()
                self.send_response(result.status)
                for key, value in result.getheaders():
                    if key.lower() not in ("transfer-encoding", "connection", "content-length"):
                        self.send_header(key, value)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                if self.command != "HEAD":
                    self.wfile.write(data)
            except (BrokenPipeError, ConnectionResetError):
                pass
            finally:
                conn.close()

        do_GET = do_HEAD = do_POST = do_PUT = do_DELETE = forward

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Proxy)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    config_path = app.root / 'config.json'
    previous = config_path.read_text() if comment_state in (
        'comment-open', 'comment-step-up-open', 'comment-composer-help-open', 'comment-guest-faces-open') else None
    try:
        if previous:
            origin = f"http://127.0.0.1:{server.server_port}"
            config_path.write_text(json.dumps(json.loads(previous) | {'public_site_url':origin}))
            app.wait(lambda: app.json('/api/v1/site', cookie=False)[2].get('public_site_url') == origin)
        yield server.server_port
    finally:
        if previous:
            config_path.write_text(previous)
        server.shutdown()
        server.server_close()
        thread.join()


@contextlib.contextmanager
def cold_web(app, dist, log):
    number = port()
    env = app.env | {"HOST": "127.0.0.1", "PORT": str(number),
                     "SLORAY_API_INTERNAL_URLS": f"http://127.0.0.1:{app.api_port}"}
    with log.open("w") as stream:
        proc = subprocess.Popen([os.environ.get("NODE_BIN", "node"), str(dist / "server/entry.mjs")],
                                env=env, stdout=stream, stderr=stream)
        try:
            for _ in range(160):
                if proc.poll() is not None:
                    raise RuntimeError(f"SSR 提前退出，见 {log}")
                try:
                    with socket.create_connection(("127.0.0.1", number), timeout=.1):
                        break
                except OSError:
                    time.sleep(.05)
            else:
                raise RuntimeError("SSR 监听超时")
            yield number
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=8)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()


def seed_media(app, objects):
    config_file = app.root / "config.json"
    config = json.loads(config_file.read_text())
    config.update({"s3": {"endpoint": objects.url, "bucket": "test", "region": "auto",
                          "access_key_id": "test-key", "secret_access_key": "test-secret"},
                   "media_public_bucket": "test-public", "media_public_base_url": objects.url + "/test-public",
                   "media_client_uploads": False})
    config_file.write_text(json.dumps(config))
    time.sleep(2.2)  # The real API watches its deployment configuration.

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    ids = []
    for color in (b"\x33\x66\x99", b"\x99\x66\x33", b"\x33\x99\x66"):
        body = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 400, 200, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress((b"\0" + color * 400) * 200)) + chunk(b"IEND", b""))
        status, _, signed = app.json("/api/v1/admin/media/presign", "POST", {
            "content_type": "image/png", "size_bytes": len(body), "sha256": hashlib.sha256(body).hexdigest()})
        assert status == 200
        with urllib.request.urlopen(urllib.request.Request(
                signed["upload_url"], data=body, headers=signed["headers"], method="PUT")) as response:
            assert response.status == 200
        status, _, media = app.json("/api/v1/admin/media", "POST", {"upload_id": signed["upload_id"]})
        assert status == 201
        ids.append(media["id"])
    subprocess.run([str(ROOT / "target/debug/sloray"), "worker", "--once"], env=app.env,
                   check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    assert app.json(f"/api/v1/media/{media['id']}", cookie=False)[2]["ready"]
    config["media_client_uploads"] = True
    config_file.write_text(json.dumps(config))
    app.wait(lambda: app.json("/api/v1/admin/media/library")[2]["upload_enabled"])
    return ids


def seed(app, objects, theme_file=None):
    gallery_first, gallery_second, cover_id = seed_media(app, objects)
    sample = (ROOT / "docs/markdown-sample.md").read_text()
    payload = {"slug": "lighthouse-sample", "title": "河岸观测手记",
               "summary": "傍晚沿河步行，记录桥下夜鹭停留的位置和水面光线。\n第二天回到同一处，对照照片与现场笔记。\n文末附上两次观测的时间和天气。",
               "body_md": sample, "status": "published", "tags": ["观测", "自然笔记"], "cover_media_id": cover_id}
    status, _, post = app.json("/api/v1/admin/posts", "POST", payload | {"body_md": "# 初稿\n\n观测开始。"})
    assert status == 201
    for revision in range(4):
        status, _, post = app.json(f"/api/v1/admin/posts/{post['id']}", "PUT",
                                  payload | {"version": post["version"], "body_md": sample + "\n" * revision})
        assert status == 200
    assert app.json("/api/v1/admin/posts", "POST", {
        "slug": "lighthouse-gallery", "title": "河岸摄影相册", "summary": "沿河散步时拍下的两张照片。",
        "tags": ["暗房", "摄影"],
        "status": "published", "body_md": (
            f':::gallery[沿河散步]{{place="河岸"}}\n![远处的河畔](media:{gallery_first}){{focal-length="35 mm"}}\n'
            f'![岸边的绿树](media:{gallery_second} "晚霞里的树影"){{aperture="f/2.8"}}\n:::'
        ),
    })[0] == 201
    status, _, page = app.json("/api/v1/admin/pages", "POST", {
        "slug": "reading", "title": "阅读指南", "summary": "完整 Markdown 阅读指南。", "body_md": sample,
        "status": "published", "show_in_nav": True, "nav_order": 1})
    assert status == 201
    friend = app.json("/api/v1/pages/friends")[2]
    intake = "/api/v1/pages/friends/friend-requests"
    queue = "/api/v1/admin/friend-requests"
    for status in ('approved', 'rejected', 'pending'):
        assert app.json(intake, 'POST', {'name':'友邻 '+status,'url':f'https://{status}.example/','description':'独立站点'})[0] == 201
        if status != 'pending':
            item = app.json(queue)[2]['items'][0]
            decision = {'decision':'approve','page_version':item['page_version'],'block_index':item['groups'][0]['index']} if status == 'approved' else {'decision':'reject'}
            assert app.json(queue+'/'+item['id'],'PUT',decision)[0] == 204
    package = json.loads(theme_file.read_text()) if theme_file else app.json("/api/v1/theme", cookie=False)[2]["package"]
    status, _, theme = app.json("/api/v1/admin/themes", "POST", {"package": package})
    assert status == 201
    if theme_file:
        assert app.json("/api/v1/admin/themes/active", "PUT", {
            "theme_id": theme["id"], "theme_version": theme["version"], "version": 1})[0] == 200
    thread = app.sql("INSERT INTO comments(id,post_id,guest_name,body_md,status) SELECT gen_random_uuid(),id,'读者','感谢这份观测记录。','approved' FROM posts WHERE slug='lighthouse-sample' RETURNING id").splitlines()[0]
    app.sql("""INSERT INTO comments(id,post_id,guest_name,body_md,status,submission_reason,policy_version)
        SELECT gen_random_uuid(),id,'访客','想了解这张照片的拍摄时间。','pending','manual',1
        FROM posts WHERE slug='lighthouse-sample'""")
    app.sql("""INSERT INTO guestbook_messages(id,author_name,body,status,submission_reason,policy_version)
        VALUES (gen_random_uuid(),'路过的读者','很喜欢这里的文字与排版节奏。','approved','auto_approved',1),
               (gen_random_uuid(),'新访客','这是一条待审核的首页留言。','pending','manual',1)""")
    # Rebuild derived search data through the normal worker, never write a second authority.
    subprocess.run([str(ROOT / "target/debug/sloray"), "worker", "--once"], env=app.env,
                   check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return [
        ("home", "/", "河岸观测手记", False, 200),
        ("home-topics-open", "/", 'class="tag-topics"', False, 200),
        ("article", "/posts/lighthouse-sample", "河岸观测手记", False, 200),
        ("cover-summary-open", "/posts/lighthouse-sample", "文末附上两次观测", False, 200),
        ("comment-thread", f"/posts/lighthouse-sample?thread={thread}", "感谢这份观测记录", False, 200),
        ("search-open", "/posts/lighthouse-sample", "河岸观测手记", False, 200),
        ("find-open", "/posts/lighthouse-sample", "河岸观测手记", False, 200),
        ("comment-open", "/posts/lighthouse-sample", "河岸观测手记", False, 200),
        ("comment-help-open", "/posts/lighthouse-sample", "河岸观测手记", False, 200),
        ("comment-composer-help-open", "/posts/lighthouse-sample", "河岸观测手记", False, 200),
        ("comment-step-up-open", "/posts/lighthouse-sample", "河岸观测手记", False, 200),
        ("comment-site-open", "/posts/lighthouse-sample", "河岸观测手记", True, 200),
        ("comment-quotes-open", "/posts/lighthouse-sample", "河岸观测手记", True, 200),
        ("comment-faces-open", "/posts/lighthouse-sample", "河岸观测手记", True, 200),
        ("comment-guest-faces-open", "/posts/lighthouse-sample", "河岸观测手记", False, 200),
        ("comment-reader-open", "/posts/lighthouse-sample", "河岸观测手记", False, 200),
        ("image-lightbox-open", "/posts/lighthouse-sample", "河岸观测手记", False, 200),
        ("gallery", "/posts/lighthouse-gallery", 'class="article-gallery"', False, 200),
        ("gallery-lightbox-open", "/posts/lighthouse-gallery", 'class="article-gallery"', False, 200),
        ("gallery-info-lightbox-open", "/posts/lighthouse-gallery", 'class="article-gallery"', False, 200),
        ("about", "/about", "关于", False, 200),
        ("friends", "/friends", "友邻 approved", False, 200),
        ("friend-application-open", "/friends", "填写申请", False, 200),
        ("page", "/reading", "阅读指南", False, 200),
        ("tag", "/tags/观测", "标签：观测", False, 200),
        ("tag-directory", "/tags", "全部标签", False, 200),
        ("search", "/search", "全站搜索", False, 200),
        ("search-results", "/search?q=观测", 'href="/posts/lighthouse-sample"', False, 200),
        ("search-tag", "/search?q=自然笔记", "与「自然笔记」共同出现", False, 200),
        ("search-empty", "/search?q=zznomatchzz", "没有找到", False, 200),
        ("not-found", "/missing-page", "页面不存在", False, 404),
        ("not-found-template", "/missing/path", "404", False, 404),
        ("login", "/login", "current-password", False, 200),
        ("login-password-updated", "/login?password=updated", "密码已更新，请使用新密码登录。", False, 200),
        ("setup", "/setup", "初始化静缐博客", False, 200),
        ("admin-tags", "/admin/tags", "标签管理", True, 200),
        ("posts", "/admin/posts", "河岸观测手记", True, 200),
        ("post-new", "/admin/posts/new", 'id="editor"', True, 200),
        ("post-edit", f"/admin/posts/{post['id']}", 'data-markdown-preview', True, 200),
        ("pages", "/admin/pages", "阅读指南", True, 200),
        ("page-new", "/admin/pages/new", 'id="editor"', True, 200),
        ("page-edit", f"/admin/pages/{page['id']}", 'data-markdown-preview', True, 200),
        ("friends-edit", f"/admin/pages/{friend['id']}", 'data-page-composer', True, 200),
        ("page-history-open", f"/admin/pages/{friend['id']}", 'data-page-history', True, 200),
        ("page-preview", "/admin/pages/preview", "未保存的预览样稿", True, 200),
        ("friend-requests", "/admin/friend-requests", "友邻 pending", True, 200),
        ("friend-requests-approved", "/admin/friend-requests?status=approved", "友邻 approved", True, 200),
        ("friend-requests-rejected", "/admin/friend-requests?status=rejected", "友邻 rejected", True, 200),
        ("comment-policy", "/admin/comments?view=rules", "data-policy-form", True, 200),
        ("comments", "/admin/comments", "data-moderation", True, 200),
        ("messages", "/admin/messages", "data-moderation", True, 200),
        ("media", "/admin/media", "媒体管理", True, 200),
        ("themes", "/admin/themes", "主题", True, 200),
        ("footer-link-open", "/admin/themes", "主题", True, 200),
        ("users", "/admin/users", "修改密码", True, 200),
        *((f"avatar-{source}-open", "/admin/users", "个人头像", True, 200) for source in ("github", "cravatar", "qq")),
        ("settings", "/admin/settings", "站点", True, 200),
        ("site-settings", "/admin/settings/site", "", True, 303),
    ]


def category_scores(report, minimum, *, exclude_seo=False):
    scores, failures = {}, []
    categories = report.get("categories")
    if not isinstance(categories, dict):
        categories = {}
    for key in ("performance", "accessibility", "best-practices", "seo"):
        category = categories.get(key)
        value = category.get("score") if isinstance(category, dict) else None
        if isinstance(value, bool) or not isinstance(value, (int, float)) or not 0 <= value <= 1:
            failures.append(f"{key}: 缺少或无效评分（{value!r}）")
            continue
        scores[key] = value * 100
        if value < minimum / 100 and not (exclude_seo and key == "seo"):
            failures.append(f"{key}: {scores[key]} < {minimum}")
    return scores, failures


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=pathlib.Path, default=ROOT / ".dev-cache/lighthouse")
    parser.add_argument("--dist", type=pathlib.Path, default=ROOT / "web/dist")
    parser.add_argument("--lighthouse", default="pnpm --dir web dlx lighthouse@13.6.0")
    parser.add_argument("--theme", type=pathlib.Path, help="导出的主题包 JSON；仅在隔离库启用")
    parser.add_argument("--profiles", nargs="+", choices=("mobile", "desktop"), default=["mobile", "desktop"])
    parser.add_argument("--pages", nargs="+")
    parser.add_argument("--runs", type=int, default=1)
    parser.add_argument("--minimum", type=int, default=90)
    args = parser.parse_args()
    if args.runs <= 0 or not 90 <= args.minimum <= 100:
        parser.error("运行次数必须大于 0，评分门槛必须在 90–100 之间")
    args.output = args.output.resolve()
    args.output.mkdir(parents=True, exist_ok=True)
    assert (args.dist / "server/entry.mjs").is_file(), "先运行 pnpm --dir web run build"
    chrome = subprocess.check_output([os.environ.get("NODE_BIN", "node"), "--input-type=module", "-e",
        "import { chromium } from 'playwright'; process.stdout.write(chromium.executablePath())"],
        cwd=ROOT / "web", text=True).strip()
    results, response_checks = [], []
    with objects_module.Objects() as objects, App() as app:
        pages = seed(app, objects, args.theme)
        if args.pages:
            assert set(args.pages) <= {item[0] for item in pages}, "未知页面名称"
            pages = [item for item in pages if item[0] in args.pages]
        setup_port = port()
        app.spawn([str(ROOT / "target/debug/sloray"), "serve", "--bind", f"127.0.0.1:{setup_port}"],
                  app.env | {"SLORAY_CONFIG_FILE": str(app.root / "unconfigured/config.json")})
        for profile in args.profiles:
            for name, path, marker, admin, status in pages:
                for run in range(1, args.runs + 1):
                    prefix = args.output / f"{profile}-{name}-{run}"
                    with cold_web(app, args.dist.resolve(), prefix.with_suffix(".server.log")) as web_port:
                        with proxy(app, web_port, admin=admin, comment_state=name, setup_port=setup_port if name == "setup" else None) as public_port:
                            encoded = urllib.parse.quote(path, safe="/%?=&+")
                            url = f"http://127.0.0.1:{public_port}{encoded}"
                            # Lighthouse rejects error documents without assigning scores. Keep the
                            # real 404 and verify its response separately; never rewrite it to 200.
                            if status != 200:
                                conn = http.client.HTTPConnection("127.0.0.1", public_port)
                                conn.request("GET", encoded)
                                response = conn.getresponse()
                                assert response.status == status and marker in response.read().decode()
                                if status == 303:
                                    assert response.getheader("Location") == "/admin/settings"
                                conn.close()
                                response_checks.append({"path": path, "profile": profile, "status": status})
                                (args.output / "response-checks.json").write_text(json.dumps(response_checks, indent=2) + "\n")
                                print(profile, name, f"PASS HTTP {status}（错误页/重定向单列）", flush=True)
                                continue
                            command = shlex.split(args.lighthouse) + [url,
                                "--chrome-flags=--headless --disable-dev-shm-usage", "--quiet",
                                "--only-categories=performance,accessibility,best-practices,seo",
                                "--output=json", "--output=html", f"--output-path={prefix}"]
                            ui_state = name.removesuffix("-open") if name.endswith("-open") else None
                            if ui_state:
                                command.append(f"--config-path={ROOT / 'scripts/lighthouse-ui-state.mjs'}")
                            if profile == "desktop":
                                command.append("--preset=desktop")
                            audit_env = os.environ | {"CHROME_PATH": chrome}
                            if ui_state:
                                prefix.with_suffix(".state.json").unlink(missing_ok=True)
                                audit_env |= {"SLORAY_LIGHTHOUSE_UI_STATE": ui_state, "SLORAY_LIGHTHOUSE_PROFILE": profile,
                                              "SLORAY_LIGHTHOUSE_UI_STATE_OUTPUT": str(prefix.with_suffix(".state.json"))}
                            with prefix.with_suffix(".log").open("w") as stream:
                                subprocess.run(command, cwd=ROOT, env=audit_env,
                                               stdout=stream, stderr=subprocess.STDOUT, check=True)
                            report = json.loads(prefix.with_suffix(".report.json").read_text())
                            assert not report.get("runtimeError"), report.get("runtimeError")
                            assert report["finalDisplayedUrl"] == url, "审计重定向后页面不能代替目标页面"
                            assert report["configSettings"]["formFactor"] == profile
                            assert not report["configSettings"]["disableStorageReset"], "必须使用冷缓存"
                            # Validate the actual response after auditing, keeping the first request cold.
                            conn = http.client.HTTPConnection("127.0.0.1", public_port)
                            conn.request("GET", encoded)
                            response = conn.getresponse()
                            html = response.read().decode()
                            assert response.status == status, (name, response.status, status)
                            assert marker in html, (name, "找不到页面标记", marker)
                            conn.close()
                            state = None
                            if ui_state:
                                state = json.loads(prefix.with_suffix(".state.json").read_text())
                                expected = {"kind": ui_state, "phase": "open", "visible": True,
                                            "modal": ui_state.startswith("comment") or ui_state.endswith("lightbox")}
                                if ui_state == "home-topics":
                                    tags = state.get("visibleGroups", [])
                                    assert {frozenset(group) for group in tags} == {
                                        frozenset(("观测", "自然笔记")), frozenset(("摄影", "暗房"))
                                    }, state
                                    expected.update(clickedTopic=2, openedTopics=2, visibleGroups=tags)
                                if ui_state == "find":
                                    assert state.get("matches", 0) > 0, state
                                    expected["matches"] = state["matches"]
                                if ui_state == "comment-step-up":
                                    expected.update(checkbox="unchecked", fixture="step-up-required")
                                assert state == expected, state
                            audits = report["audits"]
                            excluded = {}
                            if path.partition("?")[0] in ("/login", "/setup"):
                                if '<meta name="robots" content="noindex, nofollow">' not in html:
                                    raise AssertionError(f"{name}: SEO 豁免必须确认 noindex, nofollow")
                                excluded["seo"] = "登录/安装入口有意 noindex；保留原始 SEO 分数，不参与门槛"
                            scores, failures = category_scores(report, args.minimum, exclude_seo=bool(excluded))
                            result = {"page": name, "path": path, "profile": profile, "run": run, "scores": scores,
                                "excluded_categories": excluded,
                                "failures": failures,
                                "lcp_ms": round(audits["largest-contentful-paint"]["numericValue"]),
                                "tbt_ms": round(audits["total-blocking-time"]["numericValue"]),
                                "cls": audits["cumulative-layout-shift"]["numericValue"],
                                "report": str(prefix.with_suffix(".report.html"))}
                            if state:
                                result["ui_state"] = state
                            results.append(result)
                            (args.output / "summary.json").write_text(json.dumps(results, ensure_ascii=False, indent=2) + "\n")
                            score_text = " ".join(f"{key}={value}" for key, value in scores.items())
                            print(profile, name, score_text, f"LCP {result['lcp_ms']}ms TBT {result['tbt_ms']}ms CLS {result['cls']:.4f}", flush=True)
                            for reason in failures:
                                print(f"FAIL {profile} {name} 第 {run} 次：{reason}", flush=True)
    failures = [item for item in results if item["failures"]]
    print(f"{'FAIL' if failures else 'PASS'} {len(results)} 份报告，评分门槛 {args.minimum}，{len(failures)} 份未达标（含缺失或无效评分）；登录/安装页保留 noindex，SEO 单列", flush=True)
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
