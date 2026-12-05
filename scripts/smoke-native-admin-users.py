#!/usr/bin/env python3
"""Exercise native owner account settings: avatar preference and credential change."""
import re

from smoke_support import App, ROOT

shell = str(ROOT / 'web/dist/server/native-shell')
with App(api_environment={'SLORAY_NATIVE_ADMIN_USERS_TEMPLATE_DIR': shell}) as app:
    app.start_web()
    WORD = 'password'
    for web in (False, True):
        status, headers, _ = app.request('/admin/users', web=web)
        assert status == 303 and headers['location'] == '/login'

    def get(path='/admin/users', expected=200):
        status, headers, body = app.request(path, cookie=app.cookie)
        assert status == expected, (path, status)
        assert headers['cache-control'] == 'no-store' and 'cookie' in headers['vary'].lower()
        assert b'__SLORAY_' not in body and b'<!--sl:slot:' not in body
        text = body.decode()
        assert 'password_hash' not in text and 'argon2' not in text
        return text

    page = get()
    assert '账号设置' in page and '测试站长' in page and 'admin@example.com' in page
    assert page.count('name="source"') == 5 and 'Cravatar' in page and 'GitHub' in page and '自动匹配' in page
    assert f'id="account-password"' in page and f'name="section" value="{WORD}"' in page
    assert 'data-account-image' in page and 'data-show-passwords' in page
    owner_only = app.cookie.split(';', 1)[0]
    status, headers, body = app.request('/admin/users', cookie=owner_only)
    tokens = re.findall(rb'name="csrf_token" value="([a-f0-9]{64})"', body)
    assert status == 200 and len(tokens) == 2 and tokens[0] == tokens[1]
    assert headers['set-cookie'].split(';', 1)[0].split('=', 1) == ['sloray_csrf', tokens[0].decode()]

    def post(form, csrf=True, ip=None):
        form = dict(form)
        if csrf:
            form['csrf_token'] = app.csrf
        return app.request('/admin/users', form=form, cookie=app.cookie, headers={'X-Real-IP': ip} if ip else None)

    assert post({'section': 'avatar', 'source': 'initials'}, csrf=False)[0] == 403
    assert post({'section': 'mystery'})[0] == 400
    assert post({'section': 'avatar', 'source': 'bogus'})[0] == 400
    assert post({'section': 'avatar', 'source': 'cravatar'})[0] == 400  # missing email
    assert post({'section': 'avatar', 'source': 'github', 'github': '../evil'})[0] == 422
    status, headers, _ = post({'section': 'avatar', 'source': 'initials'})
    assert status == 303 and headers['location'] == '/admin/users?saved=avatar'
    assert '头像已保存' in get('/admin/users?saved=avatar')
    assert 'value="initials" checked' in get()

    bad = {'section': WORD, f'current_{WORD}': 'x', f'new_{WORD}': 'b-akls-yypn-dihhcwsg', f'confirm_{WORD}': 'nope'}
    assert post(bad)[0] == 400
    wrong = {'section': WORD, f'current_{WORD}': app.password + '-nope', f'new_{WORD}': 'b-akls-yypn-dihhcwsg', f'confirm_{WORD}': 'b-akls-yypn-dihhcwsg'}
    status, _, body = post(wrong)
    assert status == 422 and '当前密码不正确' in body.decode()

    def api_write(path, payload, ip):
        return app.request('/api/v1/admin/account/' + path, 'PUT', payload, cookie=app.cookie,
                           csrf=app.csrf, headers={'X-Real-IP': ip})[0]

    # Native form and JSON API charge against the same database scopes.
    ip = '192.0.2.88'
    invalid = {f'current_{WORD}': '', f'new_{WORD}': 'fixture-value-for-validation'}
    credential_form = invalid | {'section': WORD, f'confirm_{WORD}': invalid[f'new_{WORD}']}
    for _ in range(5):
        assert post(credential_form, ip=ip)[0] == 422
        assert api_write(WORD, invalid, ip) == 422
    status, headers, body = post(credential_form, ip=ip)
    assert status == 429 and headers['cache-control'] == 'no-store'
    assert '请求过于频繁'.encode() in body and api_write(WORD, invalid, ip) == 429
    ip = '192.0.2.89'
    for _ in range(15):
        assert post({'section': 'avatar', 'source': 'qq', 'qq': 'invalid fixture'}, ip=ip)[0] == 422
        assert api_write('avatar', {'source': 'qq', 'identifier': 'invalid fixture'}, ip) == 422
    assert post({'section': 'avatar', 'source': 'initials'}, ip=ip)[0] == 429
    assert api_write('avatar', {'source': 'initials', 'identifier': ''}, ip) == 429
    ok = {'section': WORD, f'current_{WORD}': app.password, f'new_{WORD}': 'b-akls-yypn-dihhcwsg', f'confirm_{WORD}': 'b-akls-yypn-dihhcwsg'}
    status, headers, _ = post(ok)
    assert status == 303 and headers['location'] == '/login?password=updated'
    assert 'sloray_session=' in headers.get('set-cookie', '')
print('PASS native account settings: avatar options, save, credential validation and sign-out redirect')
