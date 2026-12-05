#!/usr/bin/env python3
"""Compare the native home and the same-origin widget HTML with Astro."""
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


with App(api_environment={"SLORAY_NATIVE_HOME_TEMPLATE_DIR": str(ROOT / "web/dist/server/native-shell")}) as app:
    for index in range(23):
        created = app.json("/api/v1/admin/posts", "POST", {
            "slug": f"home-native-{index}", "title": f"首页文章 {index}", "summary": "公开内容",
            "body_md": "正文", "status": "published", "tags": ["标签甲", "标签乙"],
        })
        assert created[0] == 201
    app.start_web()
    def get(path, web, status=200):
        code, headers, html = app.request(path, web=web)
        assert code == status and 'no-store' in headers['cache-control'], (path, code)
        assert b'__SLORAY_' not in html and b'<!--sl:slot:' not in html
        return html

    native, astro = (Hooks(get('/', web)) for web in (False, True))
    assert len(native.hrefs) == 20 and native.hrefs == astro.hrefs
    assert native.widgets == astro.widgets and native.bodies == astro.bodies
    assert [kind for kind, _, _ in native.bodies] == ["tags", "countdown", "messages"]
    for url, _ in native.widgets:
        rust, legacy = (Hooks(get(url, web)) for web in (False, True))
        assert rust.bodies == legacy.bodies
        assert rust.bodies[0][2] == 'true'
    for web in (False, True):
        assert '小组件配置已变化'.encode() in get('/fragments/widgets?row=99&widget=99', web, 404)
    subprocess.run([os.environ.get("NODE_BIN", "node"), str(ROOT / "web/scripts/native-home-browser.mjs"),
                    f"http://127.0.0.1:{app.api_port}", f"http://127.0.0.1:{app.web_port}"], check=True)
print('PASS native homepage and widget fragment publication parity')
