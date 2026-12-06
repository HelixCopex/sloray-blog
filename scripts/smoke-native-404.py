#!/usr/bin/env python3
"""Compare the packaged 404 and browser assets across Axum instances."""
import argparse
from html.parser import HTMLParser
import os
from pathlib import Path
import subprocess
from urllib.parse import urlsplit

from smoke_support import App, ROOT


class Document(HTMLParser):
    def __init__(self, body):
        super().__init__(convert_charrefs=True)
        self.tags = []
        self.styles = []
        self.title = []
        self.capture = None
        self.feed(body.decode())
        self.close()

    def handle_starttag(self, name, attrs):
        self.tags.append((name, dict(attrs)))
        if name == "style":
            self.styles.append("")
            self.capture = self.styles
        elif name == "title":
            self.title.append("")
            self.capture = self.title

    def handle_endtag(self, name):
        if name in ("style", "title"):
            self.capture = None

    def handle_data(self, data):
        if self.capture is not None:
            self.capture[-1] += data

    def one(self, tag_name, **attrs):
        (element,) = (node for tag, node in self.tags if tag == tag_name
                     and all(node.get(key) == value for key, value in attrs.items()))
        return element

    def assets(self):
        return {urlsplit(url).path for _, attrs in self.tags
                if (url := attrs.get("src") or attrs.get("href"))
                and url.startswith("/_astro/")}


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--dist", type=Path, default=ROOT / "web/dist")
dist = parser.parse_args().dist.resolve()
shell = dist / "server/native-shell/404.html"
assert shell.is_file()
assert not (dist / "client/__sloray-native-shell").exists()
with App(native=True, dist=dist) as app:
    app.start_web()
    app.sql("UPDATE site_identity SET site_name='新的 & 站名',favicon_url='/custom.svg' WHERE id=1")
    path = "/missing/这里不存在"
    results = [app.request(path, web=web) for web in (False, True)]
    for status, headers, body in results:
        assert status == 404 and headers["cache-control"] == "no-store"
        assert headers["content-type"].startswith("text/html")
        assert b"__SLORAY_404_" not in body
    native, replica = (Document(body) for _, _, body in results)
    assert native.title == replica.title == ["页面不存在 - 新的 & 站名"]
    assert native.one("body") == replica.one("body")
    assert "data-bare" in native.one("body")
    for rel in ("icon", "canonical", "alternate"):
        assert native.one("link", rel=rel) == replica.one("link", rel=rel), rel
    for name in ("description", "astro-view-transitions-enabled", "astro-view-transitions-fallback"):
        assert native.one("meta", name=name) == replica.one("meta", name=name), name
    for key in ("page-loader", "page-surface"):
        marker = {"data-astro-transition-persist": key}
        assert native.one("div", **marker) == replica.one("div", **marker), key
    # Stylesheets are inlined into the document, so the styles themselves are the
    # contract: both readers must emit the same CSS and no render-blocking
    # `<link rel=stylesheet>` may reappear (ADR-0075, KI-0005).
    assert native.styles, "内联样式为空"
    assert not [a for a in native.assets() if a.endswith(".css")], "不应再有外链样式"
    assert replica.styles == native.styles
    assert {a for a in native.assets() if a.endswith(".js")} == {a for a in replica.assets() if a.endswith(".js")}
    for asset in native.assets():
        assert (dist / "client" / asset.removeprefix("/")).is_file(), asset
    status, headers, body = app.request("/api/v1/missing")
    assert status == 404 and headers["content-type"].startswith("application/json")
    subprocess.run([os.environ.get("NODE_BIN", "node"), str(ROOT / "web/scripts/native-404-browser.mjs"),
                    f"http://127.0.0.1:{app.api_port}", f"http://127.0.0.1:{app.web_port}"],
                   check=True)
print("PASS Axum 404 matches the second Axum instance site identity, theme CSS, assets and transition markers")
