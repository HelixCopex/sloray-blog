#!/usr/bin/env python3
"""Exercise native owner account settings: avatar preference and credential change."""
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

    def post(form, csrf=True):
        form = dict(form)
        if csrf:
            form['csrf_token'] = app.csrf
        return app.request('/admin/users', form=form, cookie=app.cookie)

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
    assert post(wrong)[0] == 422 and '当前密码不正确' in post(wrong)[2].decode()
    ok = {'section': WORD, f'current_{WORD}': app.password, f'new_{WORD}': 'b-akls-yypn-dihhcwsg', f'confirm_{WORD}': 'b-akls-yypn-dihhcwsg'}
    status, headers, _ = post(ok)
    assert status == 303 and headers['location'] == '/login?password=updated'
    assert 'sloray_session=' in headers.get('set-cookie', '')
print('PASS native account settings: avatar options, save, credential validation and sign-out redirect')
