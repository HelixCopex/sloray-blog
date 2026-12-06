#!/usr/bin/env python3
"""Compare the native home and the same-origin widget HTML across two Axum instances."""
from html.parser import HTMLParser
import os
import subprocess

from smoke_support import App, ROOT


class Hooks(HTMLParser):
    def __init__(self, html):
        super().__init__(convert_charrefs=True)
        self.widgets = []
        self.bodies = []
        self.hrefs = []
        self.feed(html.decode())

    def handle_starttag(self, name, attrs):
        attrs = dict(attrs)
        if name == "widget-card":
            self.widgets.append((attrs["data-source"], attrs.get("data-widget-deferred")))
        if attrs.get("class") == "widget-body":
            self.bodies.append((attrs.get("data-kind"), attrs.get("data-widget-placeholder"), attrs.get("data-widget-loaded")))
        if name == "a" and attrs.get("href", "").startswith("/posts/"):
            self.hrefs.append(attrs["href"])


with App(native=True) as app:
    for index in range(23):
        created = app.json("/api/v1/admin/posts", "POST", {
            "slug": f"home-native-{index}", "title": f"首页文章 {index}", "summary": "公开内容",
            "body_md": "正文", "status": "published", "tags": ["标签甲", "标签乙"],
        })
        assert created[0] == 201
    app.start_web()
    def get(path, web, status=200, cache='no-store'):
        code, headers, html = app.request(path, web=web)
        assert code == status and cache in headers['cache-control'], (path, code, headers['cache-control'])
        assert b'__SLORAY_' not in html and b'<!--sl:slot:' not in html
        return html

    # The home document is anonymous-shareable: it revalidates instead of
    # forbidding storage, and a conditional request answers 304.
    native_html = get('/', False, cache='public, no-cache')
    etag = app.request('/', web=False)[1]['etag']
    code, headers, body = app.request('/', web=False, headers={'If-None-Match': etag})
    assert code == 304 and not body and headers['etag'] == etag, (code, len(body))
    native, replica = Hooks(native_html), Hooks(get('/', True, cache='public, no-cache'))
    assert len(native.hrefs) == 20 and native.hrefs == replica.hrefs
    assert native.widgets == replica.widgets and native.bodies == replica.bodies
    assert [kind for kind, _, _ in native.bodies] == ["tags", "countdown", "messages"]
    for url, _ in native.widgets:
        # Widget fragments stay uncached: the browser polls them for refreshes.
        primary, replica = (Hooks(get(url, web)) for web in (False, True))
        assert primary.bodies == replica.bodies
        assert primary.bodies[0][2] == 'true'
    for web in (False, True):
        assert '小组件配置已变化'.encode() in get('/fragments/widgets?row=99&widget=99', web, 404)
    # A published post must invalidate the cached home document immediately.
    assert app.json('/api/v1/admin/posts', 'POST', {
        'slug': 'home-cache-invalidation', 'title': '缓存失效验证', 'summary': '',
        'body_md': '正文', 'status': 'published', 'tags': [],
    })[0] == 201
    code, headers, html = app.request('/', web=False)
    assert code == 200 and headers['etag'] != etag and '缓存失效验证'.encode() in html, code
    # A signed-in reader never receives the shared anonymous bytes.
    code, headers, html = app.request('/', web=False, cookie=app.cookie)
    assert code == 200 and 'no-store' in headers['cache-control'] and b'/admin/posts' in html, headers
    assert b'/admin/posts' not in native_html
    subprocess.run([os.environ.get("NODE_BIN", "node"), str(ROOT / "web/scripts/native-home-browser.mjs"),
                    f"http://127.0.0.1:{app.api_port}", f"http://127.0.0.1:{app.web_port}"], check=True)
print('PASS native homepage and widget fragment publication parity')
