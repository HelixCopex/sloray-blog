#!/usr/bin/env python3
"""Compare search responses across two Axum instances."""
import os
import re
import subprocess
from html.parser import HTMLParser
from urllib.parse import urlencode

from search_fixtures import seed_search_content
from smoke_support import App, ROOT


class SearchBody(HTMLParser):
    def __init__(self, content):
        super().__init__(convert_charrefs=True)
        self.tokens = []
        self.feed(content)

    def handle_starttag(self, name, attrs):
        self.tokens.append(("open", name, sorted((key, value or "") for key, value in attrs)))

    def handle_endtag(self, name):
        self.tokens.append(("close", name))

    def handle_data(self, data):
        if data.strip():
            self.tokens.append(("text", data.strip()))


assert (ROOT / "web/dist/server/native-shell/search.html").is_file()
with App(native=True) as app:
    seed_search_content(app)
    app.start_web()
    for path, expected, text in [
        ("/search", 200, "全站搜索"),
        ("/search?" + urlencode({"q": "Rust 潮汐"}), 200, "标"),
        ("/search?" + urlencode({"q": "no-result-abcde"}), 200, "没有找到"),
        ("/search?" + urlencode({"q": "Rust", "cursor": "invalid"}), 422, "重新搜索"),
    ]:
        bodies = []
        for web in (False, True):
            status, headers, html = app.request(path, web=web)
            assert status == expected, (path, status)
            policy = "public, no-cache" if expected == 200 else "no-store"
            assert headers["cache-control"] == policy and "cookie" in headers["vary"].lower(), headers["cache-control"]
            content = html.decode()
            assert text in content
            assert 'rel="canonical" href="http://localhost:4321/search"' in content
            assert "__SLORAY_" not in content and "<!--sl:slot:" not in content
            (body,) = re.findall(r'<div id="page-content">(.*?)</main>', content, re.S)
            bodies.append(SearchBody(body).tokens)
        if bodies[0] != bodies[1]:
            from difflib import unified_diff

            raise AssertionError("\n".join(unified_diff([str(token) for token in bodies[1]],
                                                       [str(token) for token in bodies[0]], "replica", "primary", lineterm="")))
    subprocess.run([os.environ.get("NODE_BIN", "node"), str(ROOT / "web/scripts/native-search-browser.mjs"),
                    f"http://127.0.0.1:{app.api_port}", f"http://127.0.0.1:{app.web_port}"], check=True)
print("PASS Axum instances agree on search structure, outcomes and cache policy agree")
