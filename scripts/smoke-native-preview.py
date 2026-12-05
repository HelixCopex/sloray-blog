#!/usr/bin/env python3
"""Compare authenticated live Markdown preview with the rollback route."""
import http.client
import json
from contextlib import closing

from smoke_support import App, ROOT


shell = str(ROOT / 'web/dist/server/native-shell')
with App(api_environment={'SLORAY_NATIVE_POST_EDITOR_TEMPLATE_DIR': shell}) as app:
    app.start_web()
    path = '/admin/preview'
    source = (
        '# 编辑预览\n\n**正文**与数学 $x^2$\n\n'
        '![图像](/image.webp){width=120 height=80}\n\n'
        '```mermaid\nflowchart LR\nA --> B\n```\n'
    )
    for flags in ({}, {'source_positions': True}, {'measure_diagrams': True},
                  {'source_positions': True, 'measure_diagrams': True}):
        results = [app.request(path, 'POST', {'body_md': source} | flags, cookie=app.cookie,
                               csrf=app.csrf, web=web) for web in (False, True)]
        for status, headers, raw in results:
            assert status == 200 and headers['cache-control'] == 'no-store'
            assert headers['content-type'].startswith('application/json')
            preview = json.loads(raw)
            assert '<strong>正文</strong>' in preview['html'] and '<math' in preview['html']
            assert len(preview['images']) == 1
            assert ('data-source-start' in preview['html']) == flags.get('source_positions', False)
            assert ('character_count' in preview) == flags.get('source_positions', False)
        assert json.loads(results[0][2]) == json.loads(results[1][2]), flags
        if flags.get('measure_diagrams') and not flags.get('source_positions'):
            assert len(json.loads(results[0][2])['diagrams']) == 1

    def raw_post(data, *, cookie=app.cookie, csrf=app.csrf, content_type='application/json'):
        headers = {'Content-Type': content_type}
        if cookie:
            headers['Cookie'] = cookie
        if csrf:
            headers['X-CSRF-Token'] = csrf
        with closing(http.client.HTTPConnection('127.0.0.1', app.api_port, timeout=10)) as connection:
            connection.request('POST', path, data, headers)
            response = connection.getresponse()
            assert response.getheader('Cache-Control') == 'no-store'
            assert response.getheader('Content-Type').startswith('application/json')
            return response.status, json.loads(response.read())

    valid = b'{"body_md":"public test fixture"}'
    for code, result in ((401, raw_post(valid, cookie=None)),
                         (403, raw_post(valid, csrf=None)),
                         (403, raw_post(valid, csrf='0' * 64)),
                         (415, raw_post(valid, content_type='text/plain')),
                         (400, raw_post(b'{malformed JSON')),
                         (422, raw_post(b'{"body_md":false}')),
                         (422, raw_post(json.dumps({'body_md': '中' * 171_000}, ensure_ascii=False).encode())),
                         (413, raw_post(b' ' * 2_100_001))):
        assert result[0] == code, (code, result[0])
        assert set(result[1]) == {'error'} and result[1]['error']['message']
print('PASS native live preview parity, source positions, full image list, diagram measurements and request checks')
