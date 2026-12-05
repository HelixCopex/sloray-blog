#!/usr/bin/env python3
"""Exercise the native settings page: identity save, runtime validation and no secret echo."""
import os
import re
import urllib.parse

from smoke_support import App, ROOT


def db_secret():
    parts = urllib.parse.urlsplit(os.environ['SLORAY_TEST_DATABASE_URL'])
    return urllib.parse.unquote(parts.password or '')


shell = str(ROOT / 'web/dist/server/native-shell')
with App(api_environment={'SLORAY_NATIVE_ADMIN_SETTINGS_TEMPLATE_DIR': shell}) as app:
    app.start_web()
    for web in (False, True):
        status, headers, _ = app.request('/admin/settings', web=web)
        assert status == 302 and headers['location'] == '/login'
        status, headers, _ = app.request('/admin/settings/site', web=web)
        assert status == 303 and headers['location'] == '/admin/settings'

    owner_cookie = app.cookie.split(';', 1)[0]
    status, headers, body = app.request('/admin/settings', cookie=owner_cookie)
    assert status == 200
    csrf_tokens = re.findall(rb'name="csrf_token" value="([a-f0-9]{64})"', body)
    assert len(csrf_tokens) == 2 and len(set(csrf_tokens)) == 1
    assert f'sloray_csrf={csrf_tokens[0].decode()};' in headers['set-cookie']

    def get(path='/admin/settings', expected=200):
        status, headers, body = app.request(path, cookie=app.cookie)
        assert status == expected, (path, status)
        assert headers['cache-control'] == 'no-store' and 'cookie' in headers['vary'].lower()
        assert b'__SLORAY_' not in body and b'<!--sl:slot:' not in body
        return body.decode()

    page = get()
    assert '设置' in page and 'data-settings-form="site"' in page and 'data-settings-form="runtime"' in page
    assert '站点标识' in page and '站点地址' in page and '数据库' in page
    secret = db_secret()
    assert not secret or secret not in page
    assert 'name="db_url"' in page and 'name="s3_secret_access_key"' in page and 'name="cloudflare_api_token"' in page

    def post(form, path='/admin/settings'):
        return app.request(path, form=form, cookie=app.cookie)

    # CSRF is enforced by the shared form middleware for /admin/settings.
    identity = app.json('/api/v1/admin/settings')[2]['identity']
    update = {'_section': 'site', 'site_name': '迁移测试站点', 'favicon_url': '/favicon.svg', 'version': identity['version']}
    assert post(update)[0] == 403
    assert post(update, '/admin/settings/site')[0] == 403
    status, headers, _ = post(update | {'csrf_token': app.csrf})
    assert status == 303 and headers['location'] == '/admin/settings?saved=site'
    assert '迁移测试站点' in get('/admin/settings?saved=site')
    stale = post(update | {'csrf_token': app.csrf, 'site_name': '未保存标识'})
    assert stale[0] == 409 and '未保存标识' in stale[2].decode()
    assert f'name="version" value="{identity["version"]}"' in stale[2].decode()
    legacy = post(update | {'csrf_token': app.csrf, '_section': 'runtime', 'version': identity['version'] + 1}, '/admin/settings/site')
    assert legacy[0] == 303 and legacy[1]['location'] == '/admin/settings?saved=site'
    assert app.json('/api/v1/admin/settings')[2]['identity']['site_name'] == '迁移测试站点'

    # Invalid runtime input is rejected without changing the running configuration.
    runtime = app.json('/api/v1/admin/settings')[2]['runtime']
    base = {
        '_section': 'runtime', 'csrf_token': app.csrf, 'site_url': runtime['site_url'],
        'github_client_id': runtime['github_client_id'], 's3_endpoint': runtime['s3_endpoint'],
        's3_region': runtime['s3_region'], 's3_bucket': runtime['s3_bucket'],
        's3_access_key_id': runtime['s3_access_key_id'], 'media_public_bucket': runtime['media_public_bucket'],
        'media_public_base_url': runtime['media_public_base_url'], 'cloudflare_zone_id': runtime['cloudflare_zone_id'],
    }
    bad = post(base | {'db_url': 'not-a-postgres-url'})
    assert bad[0] == 400 and '数据库连接串格式不正确' in bad[2].decode()
    assert b'not-a-postgres-url' not in bad[2]

    # Identical runtime values are a no-op success and never echo stored secrets.
    ok = post(base)
    assert ok[0] == 303 and ok[1]['location'] == '/admin/settings?saved=runtime'
    refreshed = get('/admin/settings?saved=runtime')
    assert '已保存' in refreshed and (not secret or secret not in refreshed)
    assert '迁移测试站点' in refreshed
print('PASS native settings: identity save, runtime validation, no secret echo and save redirects')
