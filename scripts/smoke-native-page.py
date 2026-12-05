#!/usr/bin/env python3
"""Verify native standalone page publication and the embed handoff."""
import os
import re
import html as html_lib
import subprocess
from smoke_support import App, ROOT, port

entry = ROOT / "web/dist/server/render-worker.mjs"
shell = entry.parent / "native-shell"

with App(api_environment={"SLORAY_NATIVE_STANDALONE_TEMPLATE_DIR": str(shell)}) as app:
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
    assert app.request("/native-page")[0] == 501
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
    legacy_port = port()
    app.spawn([str(app.binary), 'serve', '--bind', f'127.0.0.1:{legacy_port}'], app.env | {
        'SLORAY_NATIVE_STANDALONE_TEMPLATE_DIR': str(shell),
        'SLORAY_EMBED_ENTRY': str(app.root / 'missing-embed-worker.mjs'),
    })
    original_port = app.api_port
    try:
        app.api_port = legacy_port
        app.wait(lambda: app.request('/healthz')[0] == 200)
        assert app.request('/native-embed')[0] == 501
    finally:
        app.api_port = original_port
    for web in (False, True):
        status, headers, html = app.request("/native-page", web=web)
        assert status == 200 and headers["cache-control"] == "no-store"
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
print("PASS native standalone blocks, isolated embeds, missing-compiler handoff and withdrawal")
