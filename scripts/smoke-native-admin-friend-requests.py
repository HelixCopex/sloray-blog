#!/usr/bin/env python3
"""Exercise the native friend-request review queue and its form decisions."""
import re

from smoke_support import App, ROOT

shell = str(ROOT / 'web/dist/server/native-shell')
with App(api_environment={'SLORAY_NATIVE_ADMIN_FRIEND_REQUESTS_TEMPLATE_DIR': shell}) as app:
    app.start_web()
    guest_cookie = 'sloray_csrf=' + app.csrf
    submit = '/api/v1/pages/friends/friend-requests'
    queue = '/api/v1/admin/friend-requests'

    def apply(name, url, source):
        status, _, _ = app.request(submit, method='POST', body={'name': name, 'url': url}, csrf=app.csrf, cookie=guest_cookie, headers={'X-Real-IP': source})
        assert status == 201, status

    # Session gate: anonymous is redirected before any queue data is read.
    for web in (False, True):
        status, headers, body = app.request('/admin/friend-requests', web=web)
        assert status == 302 and headers['location'] == '/login'
        assert b'class="requests"' not in body

    def get(path='/admin/friend-requests', expected=200):
        status, headers, body = app.request(path, cookie=app.cookie)
        assert status == expected, (path, status)
        assert headers['cache-control'] == 'no-store' and 'cookie' in headers['vary'].lower()
        assert b'__SLORAY_' not in body and b'<!--sl:slot:' not in body
        return body.decode()

    assert '暂无待审核的友链申请' in get()
    apply('河岸笔记', 'https://river.example/', '127.0.0.21')
    item = app.json(queue)[2]['items'][0]
    assert len(item['groups']) >= 1
    group = item['groups'][0]['index']
    pending = get()
    assert '河岸笔记' in pending and 'data-admin-friend-requests' in pending
    assert f'name="group"' in pending and '收录' in pending and '拒绝' in pending
    assert 'aria-current="page"' in pending and 'status=pending' in pending
    assert '<option value="%d">' % group in pending

    # Legacy form actions keep the active filter and the raw `after` cursor.
    assert 'action="/admin/friend-requests?status=pending"' in pending
    after_id = 'ffffffff-ffff-ffff-ffff-ffffffffffff'
    filtered = get('/admin/friend-requests?status=pending&after=' + after_id)
    assert 'action="/admin/friend-requests?status=pending&amp;after=' + after_id + '"' in filtered

    # First authenticated GET without a CSRF cookie: the form token must be the
    # very token the response sets. Otherwise the first review is rejected.
    session_cookie = app.cookie.split(';', 1)[0]
    status, headers, body = app.request('/admin/friend-requests', cookie=session_cookie)
    assert status == 200, status
    token = re.search(r'name="csrf_token" value="([0-9a-f]{64})"', body.decode())
    assert token, 'form CSRF token missing'
    first_cookie = session_cookie + '; sloray_csrf=' + token.group(1)
    assert 'sloray_csrf=' + token.group(1) in headers.get('set-cookie', ''), headers
    # The fresh cookie verifies the same form; only the decision is invalid.
    status, _, _ = app.request('/admin/friend-requests', form={
        'id': item['id'], 'group': group, 'version': item['page_version'],
        'decision': 'nope', 'csrf_token': token.group(1),
    }, cookie=first_cookie)
    assert status == 400, status

    def post(form, csrf=True):
        if csrf:
            form = form | {'csrf_token': app.csrf}
        return app.request('/admin/friend-requests', form=form, cookie=app.cookie)

    # Error responses keep the baseline shell, no-store headers and alert notice.
    def rejected(form, expected, csrf=True):
        status, headers, body = post(form, csrf=csrf)
        assert status == expected, (form, status)
        assert headers['cache-control'] == 'no-store' and 'cookie' in headers['vary'].lower()
        assert b'__SLORAY_' not in body and b'<!--sl:slot:' not in body
        assert b'role="alert" class="notice err"' in body, body[:400]

    rejected({'id': item['id'], 'group': group, 'version': item['page_version'], 'decision': 'approve'}, 403, csrf=False)
    rejected({'id': 'bad-id', 'group': group, 'version': item['page_version'], 'decision': 'approve'}, 400)
    rejected({'id': item['id'], 'group': group, 'version': item['page_version'], 'decision': 'nope'}, 400)
    status, headers, _ = post({'id': item['id'], 'group': group, 'version': item['page_version'], 'decision': 'approve'})
    assert status == 303, status
    location = headers['location']
    assert location.startswith('/admin/friend-requests?status=pending&result=')
    assert location.rsplit('result=', 1)[1] in ('generating', 'approve')
    assert '河岸笔记' not in get()
    assert '河岸笔记' in get('/admin/friend-requests?status=approved')
    assert '已收录' in get('/admin/friend-requests?status=approved&result=approve')

    apply('另一站', 'https://second.example/', '127.0.0.22')
    second = app.json(queue)[2]['items'][0]
    status, headers, _ = post({'id': second['id'], 'decision': 'reject'})
    assert status == 303 and headers['location'] == '/admin/friend-requests?status=pending&result=reject'
    assert '另一站' in get('/admin/friend-requests?status=rejected')
    assert '已拒绝这条申请' in get('/admin/friend-requests?status=rejected&result=reject')
    # Unknown status falls back to the pending tab.
    assert 'status=pending' in get('/admin/friend-requests?status=bogus')
print('PASS native friend-request queue: filters, CSRF gate, approve/reject redirects and result notices')
