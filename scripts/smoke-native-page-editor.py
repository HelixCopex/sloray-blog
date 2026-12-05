#!/usr/bin/env python3
"""Verify page editor access, block payloads, and a real composer save."""
import os
import re
import subprocess

from smoke_support import App, ROOT

shell = str(ROOT / 'web/dist/server/native-shell')
with App(api_environment={'SLORAY_NATIVE_PAGE_EDITOR_TEMPLATE_DIR': shell,
                          'SLORAY_NATIVE_POST_EDITOR_TEMPLATE_DIR': shell}) as app:
    app.start_web()
    status, _, saved = app.json('/api/v1/admin/pages', 'POST', {
        'slug': 'native-page-compose', 'title': '独立页 & 区块', 'body_md': '**预览正文**',
        'editor_note': '私有备注', 'status': 'draft', 'show_in_nav': False, 'nav_order': -11,
        'dock_icon': 'school', 'design': {'width': 'wide', 'header': 'tonal', 'blocks': [
            {'kind': 'links', 'title': '分组 & 链接', 'items': [{'name': '书签', 'url': 'https://example.net/'}]},
            {'kind': 'body'}, {'kind': 'markdown', 'text': '额外 Markdown'},
            {'kind': 'action', 'label': '返回首页', 'url': '/'}, {'kind': 'applications'},
            {'kind': 'embed', 'title': '样例组件', 'html': '<output>示例</output>', 'css': '', 'ts': '', 'height': 160},
        ]},
    })
    assert status == 201
    route = f'/admin/pages/{saved["id"]}'
    author = app.legacy_author_cookie()
    for web in (False, True):
        for cookie in (None, author):
            for path in ('/admin/pages/new', route):
                code, headers, html = app.request(path, cookie=cookie, web=web)
                assert code == 302 and headers['location'] == '/login'
                assert '私有备注'.encode() not in html and b'id="editor"' not in html
        code, headers, new = app.request('/admin/pages/new', web=web, cookie=app.cookie)
        assert code == 200 and headers['cache-control'] == 'no-store'
        assert b'data-id="new"' in new and b'data-page-history' not in new and b'data-delete-content' not in new
        code, _, missing = app.request('/admin/pages/00000000-0000-0000-0000-000000000000', web=web, cookie=app.cookie)
        assert code == 404 and b'id="editor"' not in missing
        code, headers, edit = app.request(route, web=web, cookie=app.cookie)
        assert code == 200 and headers['cache-control'] == 'no-store'
        assert b'__SLORAY_' not in edit and b'<!--sl:slot:' not in edit
        assert b'data-page-history' in edit and b'data-delete-content' in edit
        assert '<strong>预览正文</strong>'.encode() in edit and '私有备注'.encode() in edit
        assert '独立页 &amp; 区块'.encode() in edit
        assert b'&lt;output&gt;' in edit and b'<output>' not in edit
        assert b'value="school" checked' in edit
        # All six live blocks are present in addition to the six inert add templates.
        assert re.findall(rb'data-kind="(links|body|markdown|action|applications|embed)"', edit)[:6] == [
            b'links', b'body', b'markdown', b'action', b'applications', b'embed',
        ]
    owner_cookie = app.cookie.split(';', 1)[0]
    status, headers, first = app.request(route, cookie=owner_cookie)
    assert status == 200
    csrf = re.search(rb'data-preview-csrf="([a-f0-9]{64})"', first)[1].decode()
    assert headers['set-cookie'].split(';', 1)[0].split('=', 1) == ['sloray_csrf', csrf]
    subprocess.run([os.environ.get('NODE_BIN', 'node'), str(ROOT / 'web/scripts/native-page-editor-browser.mjs'),
                    f'http://127.0.0.1:{app.api_port}', f'http://127.0.0.1:{app.web_port}', route],
                   env=os.environ | {'SLORAY_BROWSER_SESSION': owner_cookie.split('=', 1)[1]}, check=True)
print('PASS native page composer ownership, fields, block order, defaults and versions')
