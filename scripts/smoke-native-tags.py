#!/usr/bin/env python3
"""Compare tag-directory responses across two Axum instances."""
import os
import re
import subprocess
from html.parser import HTMLParser
from urllib.parse import urlsplit

from smoke_support import App, ROOT


class Document(HTMLParser):
    def __init__(self, body):
        super().__init__(convert_charrefs=True)
        self.tags = []
        self.feed(body.decode())
        self.close()

    def handle_starttag(self, name, attrs):
        self.tags.append((name, dict(attrs)))

    def select(self, element, **attrs):
        return [node for tag, node in self.tags if tag == element
                and all(node.get(key) == value for key, value in attrs.items())]

    def links(self, predicate):
        return [link for link in self.select("a") if predicate(link)]


dist = ROOT / "web/dist"
assert (dist / "server/native-shell/tags.html").is_file()
assert not (dist / "client/__sloray-native-shell").exists()
with App(native=True) as app:
    app.start_web()

    def compare(path, expected, cookie=None):
        output = [app.request(path, cookie=cookie, web=web) for web in (False, True)]
        docs = []
        for status, headers, body in output:
            # Successful public pages revalidate (`public, no-cache`) so a repeat
            # visit costs one conditional request; error states are never cached.
            policy = ("private, no-store" if cookie else "public, no-cache") if expected == 200 else "no-store"
            assert status == expected and headers["cache-control"] == policy, (path, status, headers["cache-control"])
            assert "cookie" in headers["vary"].lower(), headers["vary"]
            assert b"__SLORAY_" not in body and b"<!--sl:slot:" not in body
            assert bool(headers.get("set-cookie")) == bool(cookie)
            docs.append(Document(body))
        native, replica = docs
        for rel in ("canonical", "icon", "alternate", "next"):
            assert native.select("link", rel=rel) == replica.select("link", rel=rel), rel
        assert native.select("site-dock") == replica.select("site-dock")
        assert native.select("site-wallpaper") == replica.select("site-wallpaper")
        assert native.select("body") == replica.select("body")
        assert native.links(lambda link: "data-dock-choice" in link) == replica.links(lambda link: "data-dock-choice" in link)
        assert native.links(lambda link: link.get("href", "").startswith("/tags/")) == replica.links(lambda link: link.get("href", "").startswith("/tags/"))
        for element, key in (("script", "src"), ("link", "href")):
            for item in native.select(element):
                asset = urlsplit(item.get(key, "")).path
                if asset.startswith("/_astro/"):
                    assert (dist / "client" / asset.removeprefix("/")).is_file(), asset
        return native, output[0][2]

    _, empty = compare("/tags", 200)
    assert "还没有公开标签。".encode() in empty
    for index in range(3):
        status, _, _ = app.json("/api/v1/admin/posts", "POST", {
            "slug": f"native-tag-post-{index}", "title": "标签迁移", "status": "published", "body_md": "正文",
            "tags": [f"迁移标签{i:02}" for i in range(index * 17, (index + 1) * 17)],
        })
        assert status == 201
    guest, _ = compare("/tags", 200)
    assert not guest.links(lambda link: link.get("data-dock-choice") == "admin")
    logged_in, body = compare("/tags", 200, app.cookie)
    assert logged_in.links(lambda link: link.get("data-dock-choice") == "admin")
    (next_page,) = logged_in.links(lambda link: link.get("rel") == "next")
    after, _ = compare(next_page["href"], 200)
    assert len(after.links(lambda link: link.get("href", "").startswith("/tags/"))) == 3
    _, bad_cursor = compare("/tags?cursor=not-a-uuid", 400)
    assert "这个分页链接无效。".encode() in bad_cursor
    assert re.search(rb"tag-directory-list", body)
    subprocess.run([os.environ.get("NODE_BIN", "node"), str(ROOT / "web/scripts/native-tags-browser.mjs"),
                    f"http://127.0.0.1:{app.api_port}", f"http://127.0.0.1:{app.web_port}"], check=True)

    package = app.json("/api/v1/theme", cookie=False)[2]["package"]
    package.update(name="标签页迁移主题", palette="teal", font="serif",
                   css=".tag-directory-nav { gap: 1rem; }",
                   background={"image_url": "/favicon.svg", "blur": 12, "overlay": 65, "panel_blur": 20},
                   mobile_dock={"other": ["home", "search", "appearance"]},
                   footer_links=[{"label": "项目文档", "url": "https://example.com"}])
    package["layout"]["posts"] = "cards"
    status, _, theme = app.json("/api/v1/admin/themes", "POST", {"package": package})
    assert status == 201
    assert app.json("/api/v1/admin/themes/active", "PUT", {
        "theme_id": theme["id"], "theme_version": theme["version"], "version": 1,
    })[0] == 200
    custom, custom_body = compare("/tags", 200, app.cookie)
    assert custom.select("body")[0]["data-background"] == "image"
    assert custom.select("body")[0]["data-post-style"] == "cards"
    assert custom.select("site-wallpaper")[0]["data-src"] == "/favicon.svg"
    assert custom.links(lambda link: link.get("href") == "https://example.com/")
    assert b'--background-overlay:0.65' in custom_body and b'gap: 1rem;' in custom_body
print("PASS Axum instances agree for /tags on links, pagination, session and cache policy")
