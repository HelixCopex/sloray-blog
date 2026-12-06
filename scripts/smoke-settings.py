#!/usr/bin/env python3
"""隔离数据库验证设置契约、密钥保留、权限/CSRF 与 Axum 原生表单。"""
import copy
import fcntl
import http.client
import json
import os
import re
import shutil
import ssl
import subprocess
import urllib.parse
from concurrent.futures import ThreadPoolExecutor
from smoke_support import App, ROOT, port

FIELDS = ('site_url', 's3_endpoint', 's3_region', 's3_access_key_id',
          'media_public_base_url', 'media_public_bucket', 'cloudflare_zone_id', 'github_client_id')


def https_form_test(app):
    nginx = os.environ.get('NGINX_BIN') or shutil.which('nginx')
    if not nginx:
        print('SKIP 设置 HTTPS 原生表单：需要 nginx 或 NGINX_BIN')
        return
    root = app.root / 'nginx'
    root.mkdir()
    (root / 'logs').mkdir()
    subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1',
                    '-subj', '/CN=localhost', '-keyout', str(root / 'key.pem'),
                    '-out', str(root / 'cert.pem')], check=True, capture_output=True)
    tls_port = port()
    config = (ROOT / 'deploy/nginx/sloray.conf').read_text()
    for old, new in ((8080, app.api_port), (8081, port())):
        config = config.replace(f'127.0.0.1:{old}', f'127.0.0.1:{new}')
    config = config.replace('listen 80;', f'listen 127.0.0.1:{port()};')
    config = config.replace('listen 443 ssl;', f'listen 127.0.0.1:{tls_port} ssl;')
    config = config.replace('listen [::]:80;', '').replace('listen [::]:443 ssl;', '')
    config = config.replace('/etc/letsencrypt/live/blog.example.com/fullchain.pem', str(root / 'cert.pem'))
    config = config.replace('/etc/letsencrypt/live/blog.example.com/privkey.pem', str(root / 'key.pem'))
    (root / 'nginx.conf').write_text(f'daemon off; master_process off; pid {root}/nginx.pid; error_log stderr; '
        f'events {{}} http {{ access_log off; client_body_temp_path {root}/body; proxy_temp_path {root}/proxy; fastcgi_temp_path {root}/fastcgi; scgi_temp_path {root}/scgi; uwsgi_temp_path {root}/uwsgi; {config} }}')
    app.spawn([nginx, '-p', f'{root}/', '-c', str(root / 'nginx.conf')], app.env)

    def request(form=None, cookie=None, origin='https://blog.example.com:8443'):
        conn = http.client.HTTPSConnection('127.0.0.1', tls_port, context=ssl._create_unverified_context(), timeout=10)
        # Host includes a nonstandard public port; clients cannot override the trusted forwarded source.
        headers = {'Host': 'blog.example.com:8443', 'Cookie': cookie or app.cookie,
                   'X-Forwarded-Host': 'evil.example', 'X-Forwarded-Proto': 'http', 'X-Forwarded-Port': '1234'}
        if form is not None:
            headers |= {'Origin': origin, 'Content-Type': 'application/x-www-form-urlencoded'}
        conn.request('POST' if form is not None else 'GET', '/admin/settings',
                     urllib.parse.urlencode(form) if form is not None else None, headers)
        response = conn.getresponse()
        result = response.status, {k.lower(): v for k, v in response.getheaders()}, response.read()
        conn.close()
        return result

    app.wait(lambda: request()[0] == 200)
    current = app.json('/api/v1/admin/settings')[2]['runtime']
    payload = {key: current[key] for key in FIELDS} | {'site_url': 'https://blog.example.com:8443'}
    assert app.json('/api/v1/admin/settings', 'PUT', payload)[0] == 200
    session_cookie = app.cookie.split(';', 1)[0]
    status, headers, body = request(cookie=session_cookie)
    assert status == 200 and 'Secure' in headers['set-cookie']
    token = re.search(r'name="csrf_token"[^>]*value="([a-f0-9]{64})"', body.decode()).group(1)
    cookie = session_cookie + '; ' + headers['set-cookie'].split(';', 1)[0]
    payload |= {'_section': 'runtime', 'csrf_token': token}
    config_file = app.root / 'config.json'
    before = config_file.read_bytes()
    assert request(payload | {'csrf_token': 'wrong'}, cookie)[0] == 403
    assert request(payload | {'site_url': 'https://evil.example'}, cookie, 'https://evil.example')[0] == 403
    assert config_file.read_bytes() == before, 'HTTPS rejected submission modified configuration'
    status, headers, _ = request(payload, cookie)
    assert status == 303 and headers['location'] == '/admin/settings?saved=runtime', (status, headers)
    print('PASS 真实 Nginx HTTPS 设置原生提交、Secure CSRF Cookie、非标准公网端口、恶意 Origin/转发头拦截')


with App(native=True) as app:
    path = '/api/v1/admin/settings'
    assert app.json(path, cookie=False)[0] == 401
    saved = app.json(path)[2]
    assert saved['identity']['version'] == 1
    callback_path = '/api/v1/comment-auth/github/callback'
    callback = 'http://localhost:4321' + callback_path
    assert saved['runtime']['github_callback_url'] == callback
    assert 's3_bucket' not in saved['runtime']
    assert not saved['runtime']['github_secret_configured']
    def oauth_query(node):
        status, headers, _ = node.request('/api/v1/comment-auth/github?return_to=/posts/test')
        assert status == 303
        return urllib.parse.parse_qs(urllib.parse.urlsplit(headers['location']).query)
    replica = copy.copy(app)
    replica.api_port = port()
    replica.spawn([str(ROOT/'target/debug/sloray'), 'serve', '--bind', f'127.0.0.1:{replica.api_port}'], app.env)
    replica.wait(lambda: replica.request('/readyz')[0] == 200)
    session = '/api/v1/comment-auth/session'
    assert not replica.json(session, cookie=False)[2]['github_available']
    payload = {key: saved['runtime'][key] for key in FIELDS}
    payload |= {'db_url': '', 's3_secret_access_key': '', 'cloudflare_api_token': '', 'clear_cdn': False}
    author_cookie = app.legacy_author_cookie()
    assert app.request(path, cookie=author_cookie)[0] == 401
    assert app.request(path, 'PUT', payload, cookie=author_cookie, csrf=app.csrf)[0] == 401
    assert app.json(path, 'PUT', payload, csrf=False)[0] == 403
    configured = payload | {'s3_endpoint': 'https://objects.example.com', 's3_region': 'auto',
        's3_access_key_id': 'test-key', 's3_secret_access_key': 'test-private',
        'media_public_bucket': 'variants', 'media_public_base_url': 'https://media.example.com',
        'cloudflare_zone_id': 'testzone', 'cloudflare_api_token': 'test-cdn-private',
        'github_client_id':'settings-fixture','github_client_secret':'github-fixture-private'}
    status, _, response = app.json(path, 'PUT', configured)
    assert status == 200, status
    text = json.dumps(response)
    for secret in ('test-private', 'test-cdn-private', 'github-fixture-private', app.url):
        assert secret not in text, 'read response leaked credentials'
    assert response['runtime']['s3_secret_configured'] and response['runtime']['cdn_token_configured']
    assert response['runtime']['github_secret_configured']
    assert response['runtime']['github_client_id'] == 'settings-fixture'
    assert oauth_query(app)['redirect_uri'] == [callback]
    # 首页留言和文章评论都能发起授权；其他地址不能成为授权后的落点。
    for return_to, expected in (('/', '/'), ('/posts/test', '/posts/test'), ('/about', '/about')):
        status, headers, _ = app.request(f'/api/v1/comment-auth/github?return_to={return_to}')
        assert status == 303, (return_to, status)
        assert 'github.com/login/oauth/authorize' in headers['location']
    for return_to in ('/admin/comments', '/api/v1/admin/messages', 'https://evil.example/posts/x', '//evil.example/posts/x'):
        assert app.request(f'/api/v1/comment-auth/github?return_to={return_to}')[0] == 400, return_to
    # The stored flow target is the resolved same-origin page, not the raw input.
    status, headers, _ = app.request('/api/v1/comment-auth/github?return_to=/')
    assert status == 303
    flow = headers['set-cookie'].split(';', 1)[0]
    state = urllib.parse.parse_qs(urllib.parse.urlsplit(headers['location']).query)['state'][0]
    assert app.sql(f"SELECT return_to FROM comment_oauth_flows WHERE state_hash=sha256('{state}'::bytea)") == 'http://localhost:4321/'
    # The callback only redirects back to the stored page and clears the flow cookie.
    status, headers, _ = app.request(f'/api/v1/comment-auth/github/callback?state={state}&code=', cookie=flow)
    assert status == 303 and headers['location'] == 'http://localhost:4321/#comment-auth-incomplete', headers
    replica.wait(lambda: replica.json(session, cookie=False)[2]['github_available'])
    assert oauth_query(replica)['client_id'] == ['settings-fixture']
    blank = configured | {'s3_secret_access_key': '', 'cloudflare_api_token': '', 'github_client_secret':''}
    lock_fd = os.open(app.root, os.O_RDONLY)
    try:
        fcntl.flock(lock_fd, fcntl.LOCK_EX)
        for node in (app, replica):
            assert node.json(path, 'PUT', blank)[0] == 409
    finally:
        os.close(lock_fd)
    assert app.json(path, 'PUT', blank | {'github_client_secret': 'cross-instance-private'})[0] == 200
    # 刚刷新过的副本可保存，仍持旧快照的副本返回冲突；两种情况均须保留新密钥。
    assert replica.json(path, 'PUT', blank)[0] in (200, 409)
    config_path = app.root / 'config.json'
    assert json.loads(config_path.read_bytes())['github_oauth']['client_secret'] == 'cross-instance-private'
    assert app.json(path, 'PUT', blank)[0] == 200
    config = json.loads(config_path.read_text())
    assert config['s3']['secret_access_key'] == 'test-private' and config['cloudflare_api_token'] == 'test-cdn-private'
    assert config_path.stat().st_mode & 0o777 == 0o600
    assert config['github_oauth']['client_secret'] == 'cross-instance-private'
    print('PASS 两个 API 共享部署配置写锁；另一实例保存时保留刚轮换的密钥')
    # Older forms omit both GitHub fields when saving unrelated settings.
    legacy = {k:v for k,v in blank.items() if not k.startswith('github_')}
    assert app.json(path, 'PUT', legacy)[2]['runtime']['github_client_id'] == 'settings-fixture'
    before = config_path.read_bytes()
    assert app.json(path, 'PUT', blank | {'github_client_id':'different-app'})[0] == 400
    assert app.json(path, 'PUT', blank | {'db_url': 'mysql://invalid'})[0] == 400
    assert app.json(path, 'PUT', blank | {'db_url': 'postgres://test:unavailable@127.0.0.1:1/missing'})[0] == 400
    assert app.json(path, 'PUT', blank | {'media_public_bucket': ''})[0] == 400
    assert config_path.read_bytes() == before, 'invalid settings changed active configuration'
    identity = response['identity'] | {'site_name': '统一设置测试', 'favicon_url': '/favicon.svg'}
    with ThreadPoolExecutor(max_workers=2) as pool:
        results = list(pool.map(lambda _: app.json(path + '/site', 'PUT', identity)[0], range(2)))
    assert sorted(results) == [200, 409], results
    assert config_path.read_bytes() == before, 'identity write changed deployment credentials'
    assert app.json(path + '/site', 'PUT', identity | {'favicon_url': 'javascript:alert(1)'})[0] == 422
    assert app.json(path, 'PUT', blank | {'clear_cdn': True})[0] == 200
    config = json.loads(config_path.read_text())
    assert config['cloudflare_api_token'] is None and config['s3']['secret_access_key'] == 'test-private'
    print('PASS 设置 JSON 管理员/CSRF、读取脱敏、空密钥保留、显式清除 CDN、非法配置不落盘与站点标识版本冲突')

    session_cookie = app.cookie.split(';', 1)[0]
    status, headers, body = app.request('/admin/settings', cookie=session_cookie)
    html = body.decode()
    assert status == 200 and '<site-dock ' in html and 'admin-chrome' in html
    assert 'settings-dock' not in html
    assert callback in html and 'name="github_client_secret"' in html
    assert all(secret not in html for secret in ('test-private', 'test-cdn-private', 'cross-instance-private', app.url))
    token = re.search(r'name="csrf_token"[^>]*value="([a-f0-9]{64})"', html).group(1)
    csrf_cookie = headers['set-cookie'].split(';', 1)[0]
    assert csrf_cookie == 'sloray_csrf=' + token, 'form CSRF token and cookie differ'
    cookie = session_cookie + '; ' + csrf_cookie
    payload = {key: app.json(path)[2]['runtime'][key] for key in FIELDS} | {'_section': 'runtime', 'csrf_token': token}
    origin = {'Origin': f'http://127.0.0.1:{app.api_port}'}
    before = config_path.read_bytes()
    assert app.request('/admin/settings', cookie=cookie, form=payload | {'csrf_token': 'wrong'}, headers=origin)[0] == 403
    assert config_path.read_bytes() == before, 'invalid CSRF proof was accepted'
    bad = payload | {'github_client_secret':'rejected-secret','site_url':'not a URL'}
    status, _, html = app.request('/admin/settings', cookie=cookie, form=bad, headers=origin)
    assert status == 400 and b'rejected-secret' not in html and config_path.read_bytes() == before
    status, headers, _ = app.request('/admin/settings', cookie=cookie, form=payload | {'github_client_secret':'rotated-secret'}, headers=origin)
    assert status == 303 and headers['location'] == '/admin/settings?saved=runtime'
    identity = app.json(path)[2]['identity'] | {'site_name': '原生表单设置', 'csrf_token': token}
    status, headers, _ = app.request('/admin/settings/site', cookie=cookie, form=identity, headers=origin)
    assert status == 303 and headers['location'] == '/admin/settings?saved=site'
    assert app.json(path)[2]['identity']['site_name'] == '原生表单设置'
    print('PASS Axum 设置公共布局、CSRF Cookie、无 JS 原生保存及旧表单路径')
    assert json.loads(config_path.read_text())['github_oauth']['client_secret'] == 'rotated-secret'
    runtime = app.json(path)[2]['runtime']
    active = {key: runtime[key] for key in FIELDS}
    changed = active | {'site_url': 'https://blog.example.com:8443'}
    assert app.json(path, 'PUT', changed)[2]['runtime']['github_callback_url'] == 'https://blog.example.com:8443' + callback_path
    assert oauth_query(app)['redirect_uri'] == ['https://blog.example.com:8443' + callback_path]
    assert app.json(path, 'PUT', active | {'clear_github_oauth':True})[0] == 200
    replica.wait(lambda: not replica.json(session, cookie=False)[2]['github_available'])
    assert app.request('/api/v1/comment-auth/github?return_to=/posts/test')[0] == 404
    assert 'rotated-secret' not in config_path.read_text()
    assert app.json(path,'PUT',{k:v for k,v in active.items() if k != 'github_client_id'} | {'site_url':''})[2]['runtime']['github_callback_url'] is None
    print('PASS OAuth 回调地址与授权 URL 一致、双实例热加载、密钥保留/轮换/移除、表单错误不回显')
    https_form_test(app)
