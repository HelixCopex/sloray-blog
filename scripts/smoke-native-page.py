#!/usr/bin/env python3
"""Verify native standalone page publication and isolated embed failures."""
import os
import re
import shutil
import html as html_lib
import subprocess
from smoke_support import App, ROOT

entry = ROOT / "web/dist/server/render-worker.mjs"

with App(native=True, auto_render=False) as app:
    blocks = [
        {"kind": "body"},
        {"kind": "action", "label": "查看标签", "url": "/tags"},
        {"kind": "markdown", "text": "## 附加区块\n\n**附加内容**"},
        {"kind": "links", "title": "友链", "items": [
            {"name": "测试 & 友站", "url": "https://example.net", "description": "站点简介"},
        ]},
        {"kind": "applications"},
    ]
    design = {"width": "wide", "header": "tonal", "blocks": blocks}
    write = {"slug": "native-page", "title": "独立页迁移", "summary": "介绍",
             "body_md": "## 主要章节\n\n**主要内容**", "status": "published",
             "show_in_nav": True, "nav_order": 10, "dock_icon": "article", "design": design}
    status, _, saved = app.json("/api/v1/admin/pages", "POST", write)
    assert status == 201, saved
    embedded = write | {"slug": "native-embed", "design": design | {"blocks": [
        {"kind": "body"}, {"kind": "embed", "title": "隔离示例", "html": "<output></output>",
                            "css": "output{color:teal}", "ts": "const value: number = 1; document.querySelector('output')!.textContent = String(value);", "height": 120},
    ]}}
    assert app.json("/api/v1/admin/pages", "POST", embedded)[0] == 201
    assert app.request("/native-page")[0] == 503
    for arguments in [("render", "prepare"), ("render-worker", "--once"), ("render", "activate")]:
        subprocess.run([str(app.binary), *arguments, "--entry", str(entry)], env=app.env,
                       capture_output=True, check=True)
    app.start_web()
    nonces = set()
    for web in (False, True, False):
        status, headers, html = app.request("/native-embed", web=web)
        assert status == 200 and headers["cache-control"] == "no-store"
        assert b'sandbox="allow-scripts"' in html and b'allow-same-origin' not in html
        assert b'data-heading-id="page:2"' in html
        (srcdoc,) = re.findall(r'\bsrcdoc="([^"]*)"', html.decode())
        document = html_lib.unescape(srcdoc)
        (nonce,) = re.findall(r"script-src 'nonce-([^']+)'", document)
        assert nonce not in nonces and f'nonce="{nonce}"' in document
        assert "default-src 'none'" in document and "form-action 'none'" in document
        assert 'data:text/javascript;base64,' in document
        nonces.add(nonce)
    broken = app.root / 'incomplete-site'
    shutil.copytree(ROOT / 'web/dist', broken)
    shutil.rmtree(broken / 'client/_astro')
    startup = subprocess.run([str(app.binary), 'serve', '--bind', '127.0.0.1:0'],
                             env=app.env | {'SLORAY_WEB_DIR': str(broken)}, capture_output=True, timeout=12)
    assert startup.returncode != 0 and '客户端构建资源'.encode() in startup.stderr
    # Preview compilation is in-process: a missing Node executable must change nothing.
    previous_port = app.web_port
    app.start_web(extra_env={'NODE_BIN': str(app.root / 'missing-node')})
    status, _, embedded_html = app.request('/native-embed', web=True)
    assert status == 200 and b'srcdoc=' in embedded_html
    app.web_port = previous_port
    for web in (False, True):
        status, headers, html = app.request("/native-page", web=web)
        assert status == 200 and headers["cache-control"] == "public, no-cache"
        assert app.request("/native-page", headers={"If-None-Match": headers["etag"]}, web=web)[0] == 304
        assert 'data-width="wide" data-header="tonal"' in html.decode()
        assert '主要内容'.encode() in html and '附加内容'.encode() in html
        assert b'data-page-blocks' in html and b'data-heading-id="page:4"' in html
        assert b'href="https://example.net/"' in html and b'data-slug="native-page"' in html
        assert b'href="/native-page"' in html and b'aria-current="page"' in html
        assert not any(marker in html for marker in (b"__SLORAY_", b"<!--sl:slot:"))
        admin = app.request("/native-page", cookie=app.cookie, web=web)[2]
        edit = f'/admin/pages/{saved["id"]}'.encode()
        assert edit in admin and edit not in html
    subprocess.run([os.environ.get("NODE_BIN", "node"), str(ROOT / "web/scripts/native-page-browser.mjs"),
                    f"http://127.0.0.1:{app.api_port}", f"http://127.0.0.1:{app.web_port}"], check=True)
    assert app.json(f'/api/v1/admin/pages/{saved["id"]}', "PUT", write | {"version": saved["version"], "status": "draft"})[0] == 200
    assert app.request("/native-page")[0] == app.request("/native-page", web=True)[0] == 404
    assert app.request("/api/v1/missing")[1]["content-type"].startswith("application/json")
print("PASS native standalone blocks, isolated embeds, missing-compiler errors and withdrawal")
