#!/usr/bin/env python3
"""Compare the build-time shell on Axum with an original Astro 404."""
import argparse
from html.parser import HTMLParser
import os
from pathlib import Path
import shutil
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
with App(api_environment={"SLORAY_NATIVE_404_TEMPLATE": str(shell)}) as app:
    shutil.copytree(dist, app.root / "dist")
    app.start_web()
    app.sql("UPDATE site_identity SET site_name='新的 & 站名',favicon_url='/custom.svg' WHERE id=1")
    path = "/missing/这里不存在"
    results = [app.request(path, web=web) for web in (False, True)]
    for status, headers, body in results:
        assert status == 404 and headers["cache-control"] == "no-store"
        assert headers["content-type"].startswith("text/html")
        assert b"__SLORAY_404_" not in body
    native, astro = (Document(body) for _, _, body in results)
    assert native.title == astro.title == ["页面不存在 - 新的 & 站名"]
    assert native.one("body") == astro.one("body")
    assert "data-bare" in native.one("body")
    for rel in ("icon", "canonical", "alternate"):
        assert native.one("link", rel=rel) == astro.one("link", rel=rel), rel
    for name in ("description", "astro-view-transitions-enabled", "astro-view-transitions-fallback"):
        assert native.one("meta", name=name) == astro.one("meta", name=name), name
    for key in ("page-loader", "page-surface"):
        marker = {"data-astro-transition-persist": key}
        assert native.one("div", **marker) == astro.one("div", **marker), key
    # Astro inlines small route styles on demand, while the prerender build
    # can merge them into a hashed stylesheet. Inline theme and transition
    # styles must match. An extra Astro inline style must exist in that bundle.
    stylesheet = "\n".join((dist / "client" / asset.removeprefix("/")).read_text()
                           for asset in sorted(native.assets()) if asset.endswith(".css"))
    assert stylesheet
    assert [style for style in astro.styles if style in native.styles] == native.styles
    for style in astro.styles:
        if style not in native.styles:
            assert style.strip() in stylesheet
    assert {a for a in native.assets() if a.endswith(".js")} == {a for a in astro.assets() if a.endswith(".js")}
    for asset in native.assets():
        assert (dist / "client" / asset.removeprefix("/")).is_file(), asset
    status, headers, body = app.request("/api/v1/missing")
    assert status == 404 and headers["content-type"].startswith("application/json")
    subprocess.run([os.environ.get("NODE_BIN", "node"), str(ROOT / "web/scripts/native-404-browser.mjs"),
                    f"http://127.0.0.1:{app.api_port}", f"http://127.0.0.1:{app.web_port}", str(dist / "client")],
                   check=True)
print("PASS Axum 404 matches Astro site identity, theme CSS, assets and transition markers")
