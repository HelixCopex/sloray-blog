#!/usr/bin/env python3
"""Check the Axum page directory and guestbook moderation queue with PostgreSQL."""
import re

from smoke_support import App, ROOT

shell = str(ROOT / 'web/dist/server/native-shell')
with App(api_environment={
    'SLORAY_NATIVE_ADMIN_PAGES_TEMPLATE_DIR': shell,
    'SLORAY_NATIVE_ADMIN_MESSAGES_TEMPLATE_DIR': shell,
}) as app:
    app.start_web()
    historical_author = app.legacy_author_cookie()
    for route in ('/admin/pages', '/admin/messages'):
        for web in (False, True):
            for cookie in (None, historical_author):
                status, headers, body = app.request(route, web=web, cookie=cookie)
                assert status == 302 and headers['location'] == '/login'
                assert b'data-moderation' not in body and b'admin-page-list' not in body

    for index in range(21):
        status, _, _ = app.json('/api/v1/admin/pages', 'POST', {
            'slug': f'queue-page-{index}', 'title': f'页面 & {index}', 'body_md': '内部正文不要显示',
            'editor_note': '编辑备注不要显示', 'status': 'published' if index == 0 else 'draft',
            'show_in_nav': index == 0, 'nav_order': index,
        })
        assert status == 201

    status, _, message = app.json('/api/v1/messages', 'POST', {
        'body': '待观察的 & 留言', 'as_site_account': True,
    })
    assert status == 201, status
    target = f'/api/v1/admin/messages/{message["id"]}'
    assert app.json(target, 'PUT', {'status': 'pending', 'expected_status': 'approved'}, csrf=False)[0] == 403
    assert app.json(target, 'PUT', {'status': 'pending', 'expected_status': 'approved'})[0] == 204

    def page(path, web, expected=200):
        status, headers, body = app.request(path, web=web, cookie=app.cookie)
        assert status == expected, (path, web, status)
        assert headers['cache-control'] == 'no-store' and 'cookie' in headers['vary'].lower()
        assert b'__SLORAY_' not in body and b'<!--sl:slot:' not in body
        return body.decode()

    for web in (False, True):
        first = page('/admin/pages', web)
        assert '页面 &amp; 0' in first and '/queue-page-0" target="_blank"' in first
        assert '内部正文不要显示' not in first and '编辑备注不要显示' not in first
        assert '页面 &amp; 20' not in first
        (cursor,) = re.findall(r'href="\?cursor=([^"]+)"', first)
        assert '页面 &amp; 20' in page('/admin/pages?cursor=' + cursor, web)
        assert '页面服务暂时不可用' in page('/admin/pages?cursor=broken', web, 422)
        pending = page('/admin/messages?status=unknown', web)
        assert '待观察的 &amp; 留言' in pending and 'data-queue="pending"' in pending
        assert 'data-endpoint="/admin/messages"' in pending and 'data-status="approved"' in pending
        assert '待观察的 &amp; 留言' not in page('/admin/messages?status=approved', web)
        assert '留言列表暂时不可用' in page('/admin/messages?cursor=broken', web, 503)
    assert app.json(target, 'PUT', {'status': 'approved', 'expected_status': 'pending'})[0] == 204
    assert '待观察的 &amp; 留言' not in page('/admin/messages', False)
    assert '待观察的 &amp; 留言' in page('/admin/messages?status=approved', False)
print('PASS native admin pages and guestbook moderation preserve visibility, pagination, role checks and CSRF')
