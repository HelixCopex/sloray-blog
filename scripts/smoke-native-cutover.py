#!/usr/bin/env python3
"""Forward and back through one TLS proxy with two real Axum instances."""
import contextlib
import http.client
import os
from pathlib import Path
import runpy
import shutil
import ssl
import subprocess
import tempfile
import time

from native_release_fixture import (
    BASELINE_ASSET, CANDIDATE_ASSET, _verify_signature, build_rehearsal_releases, official_baseline,
)
from smoke_support import App, ROOT, port


def ready(process, number, path):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline and process.poll() is None:
        try:
            with contextlib.closing(http.client.HTTPConnection('127.0.0.1', number, timeout=1)) as conn:
                conn.request('GET', path)
                if conn.getresponse().status == 200:
                    return
        except (OSError, http.client.HTTPException):
            pass
        time.sleep(.1)
    raise AssertionError(f'local service did not become ready on {number}{path}')


def stop(process):
    if process.poll() is None:
        process.terminate()
        process.wait(timeout=12)


def replace_link(site, name, target):
    pending = site / (name + '.next')
    pending.symlink_to(target)
    pending.replace(site / name)


def start_proxy(app, work, site, api_ports, https_port):
    cert, key = work / 'local.crt', work / 'local.key'
    (work / 'logs').mkdir(exist_ok=True)
    subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1',
                    '-subj', '/CN=localhost', '-addext', 'subjectAltName=IP:127.0.0.1',
                    '-keyout', str(key), '-out', str(cert)], check=True, capture_output=True)
    config = (ROOT / 'deploy/nginx/sloray.conf').read_text()
    for old, new in zip((8080, 8081), api_ports):
        config = config.replace(f'127.0.0.1:{old}', f'127.0.0.1:{new}')
    config = (config.replace('/srv/sloray', str(site))
              .replace('listen 80;', f'listen 127.0.0.1:{port()};')
              .replace('listen 443 ssl;', f'listen 127.0.0.1:{https_port} ssl;')
              .replace('listen [::]:80;', '').replace('listen [::]:443 ssl;', '')
              .replace('/etc/letsencrypt/live/blog.example.com/fullchain.pem', str(cert))
              .replace('/etc/letsencrypt/live/blog.example.com/privkey.pem', str(key)))
    temp_paths = ' '.join(f'{name}_temp_path {work}/{name};' for name in
                          ('client_body', 'proxy', 'fastcgi', 'scgi', 'uwsgi'))
    config_path = work / 'local-nginx.conf'
    config_path.write_text(f'daemon off; master_process off; pid {work}/nginx.pid; error_log stderr; events {{}} '
                           f'http {{ access_log off; {temp_paths} {config} }}')
    nginx = os.environ.get('NGINX_BIN') or shutil.which('nginx')
    if not nginx:
        raise RuntimeError('需要 nginx；可用 NGINX_BIN 指定本地测试二进制')
    args = [nginx, '-p', f'{work}/', '-c', str(config_path)]
    subprocess.run(args + ['-t'], check=True)
    return app.spawn(args, app.env), ssl.create_default_context(cafile=str(cert))


def probe(number, tls, path, *, cookie=None, body=None, method='GET', csrf=None):
    headers = {'Host': 'blog.example.com'}
    if cookie:
        headers['Cookie'] = cookie
    if csrf:
        headers['X-CSRF-Token'] = csrf
    if body is not None:
        headers['Content-Type'] = 'application/json'
    with contextlib.closing(http.client.HTTPSConnection('127.0.0.1', number, context=tls, timeout=5)) as conn:
        conn.request(method, path, body, headers)
        response = conn.getresponse()
        return response.status, dict((k.lower(), v) for k, v in response.getheaders()), response.read()


def web_environment(release):
    dist = release / 'web/dist'
    if release.name == 'v1.0.0':
        return {'SLORAY_NATIVE_WEB_DIR': str(dist / 'server/native-shell')}
    return {'SLORAY_WEB_DIR': str(dist)}


def start_axum(app, release, number):
    child = app.spawn([str(release / 'bin/sloray'), 'serve', '--bind', f'127.0.0.1:{number}'],
                      app.env | web_environment(release))
    ready(child, number, '/readyz')
    ready(child, number, '/')
    return child


def activate_renderer(app, release):
    entry = release / 'web/dist/server/render-worker.mjs'
    for args in [('render', 'prepare'), ('render-worker', '--once'), ('render', 'activate'), ('render', 'check-coverage')]:
        subprocess.run([release / 'bin/sloray', *args, '--entry', entry], env=app.env, check=True, capture_output=True)


def exercise(site, baseline, candidate):
    replace_link(site, 'current', baseline)
    with App(binary=baseline / 'bin/sloray', api_environment=web_environment(baseline)) as app:
        node = os.environ.get('NODE_BIN', 'node')
        status, _, post = app.json('/api/v1/admin/posts', 'POST', {
            'slug': 'signed-cutover', 'title': '签名包切换演练', 'body_md': '**跨模式存续**', 'status': 'published',
        })
        assert status == 201
        activate_renderer(app, baseline)
        https_port, primary, secondary = port(), port(), port()
        ports = (primary, secondary)
        backends = [start_axum(app, baseline, target) for target in ports]
        proxy, tls = start_proxy(app, app.root, site, ports, https_port)

        def request(path, code=200, **kwargs):
            status, headers, raw = probe(https_port, tls, path, **kwargs)
            assert status == code, (path, status, code)
            return headers, raw

        deadline = time.monotonic() + 10
        while True:
            try:
                assert request('/__sloray_native')[1].strip() == b'native'
                break
            except OSError:
                if proxy.poll() is not None or time.monotonic() > deadline:
                    raise
                time.sleep(.1)
        slug = '/posts/signed-cutover'
        title = '签名包切换演练'.encode()
        assert title in request(slug)[1]
        assert not (candidate / 'deploy/web-profile').exists()
        assert not (candidate / 'web/dist/server/entry.mjs').exists()
        baseline_client, candidate_client = [r / 'web/dist/client' for r in (baseline, candidate)]
        if baseline.name == 'v1.0.0':
            old_asset = '/' + next(p.relative_to(baseline_client).as_posix()
                                   for p in sorted((baseline_client / '_astro').glob('*.js'))
                                   if not (candidate_client / p.relative_to(baseline_client)).exists())
        else:
            old_asset = '/' + BASELINE_ASSET
        new_asset = '/' + CANDIDATE_ASSET
        assert request(old_asset)[1] == (baseline_client / old_asset[1:]).read_bytes()

        replace_link(site, 'previous', baseline)
        replace_link(site, 'current', candidate)
        for index, number in enumerate(ports):
            stop(backends[index])
            assert title in request(slug)[1]
            backends[index] = start_axum(app, candidate, number)
        activate_renderer(app, candidate)
        assert request('/__sloray_native')[1].strip() == b'native'
        assert request(old_asset)[0]['cache-control'].endswith('immutable')
        assert request(new_asset)[1] == (candidate_client / new_asset[1:]).read_bytes()
        assert request('/__sloray-native-shell/home', 404)[1].find(b'__SLORAY_') == -1
        assert request('/web/dist/server/entry.mjs', 404)[0]['cache-control'] == 'no-store'
        assert title in request(slug)[1] and b'native-web' not in request(slug)[1]
        assert title in request(slug + '/')[1]
        assert b'<link rel="canonical"' in request(slug)[1]
        assert b'signed-cutover' in request('/rss.xml')[1]
        editor = '/admin/posts/' + post['id']
        assert request(editor, 302)[0]['location'] == '/login'
        assert b'id="editor"' in request(editor, cookie=app.cookie)[1]
        request('/admin/image-source', 403, method='POST', cookie=app.cookie)
        request('/admin/preview', 403, method='POST', cookie=app.cookie)
        _, preview = request('/admin/preview/', method='POST', cookie=app.cookie, csrf=app.csrf,
                             body=b'{"body_md":"**through TLS**"}')
        assert b'<strong>through TLS</strong>' in preview
        assert 'favicon.svg' in request('/')[1].decode()
        subprocess.run([node, str(ROOT / 'web/scripts/native-cutover-browser.mjs'),
                        f'https://127.0.0.1:{https_port}', post['id']], check=True,
                       env=os.environ | {'SLORAY_BROWSER_SESSION': app.cookie.split(';', 1)[0].split('=', 1)[1]})
        stop(backends[0])
        assert title in request(slug)[1]

        replace_link(site, 'previous', candidate)
        replace_link(site, 'current', baseline)
        for index, number in enumerate(ports):
            stop(backends[index])
            backends[index] = start_axum(app, baseline, number)
            assert title in request(slug)[1]
        activate_renderer(app, baseline)
        assert request('/__sloray_native')[1].strip() == b'native'
        assert title in request(slug)[1]
        assert request(new_asset)[1] == (candidate_client / new_asset[1:]).read_bytes()
        print(f'PASS {baseline.name} → {candidate.name} → {baseline.name}, two real Axum instances and TLS proxy without Astro HTTP')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='sloray-native-cutover-') as path:
        site = Path(path)
        baseline, candidate = build_rehearsal_releases(site, ROOT / 'target/debug/sloray', ROOT / 'web/dist')
        archives = site / 'archives'
        try:
            _verify_signature(archives / (baseline.name + '.tar.gz'),
                              archives / (candidate.name + '.tar.gz.sig'), archives / (candidate.name + '.pub'))
        except subprocess.CalledProcessError:
            pass
        else:
            raise AssertionError('the native signature accepted different archive bytes')
        package_smoke = runpy.run_path(str(ROOT / 'deploy/cd/smoke-package.py'))['smoke_runtime']
        if archive := os.environ.get('SLORAY_ROLLBACK_ARCHIVE'):
            baseline = official_baseline(site, Path(archive))
        package_smoke(baseline)
        package_smoke(candidate)
        exercise(site, baseline, candidate)
