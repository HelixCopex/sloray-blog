#!/usr/bin/env python3
"""Signed fixture archives, two real Axum instances, and real TLS proxy cutover."""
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

from native_release_fixture import _verify_signature, build_rehearsal_releases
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


def start_proxy(app, work, site, api_ports, web_port, https_port):
    cert, key = work / 'local.crt', work / 'local.key'
    (work / 'logs').mkdir(exist_ok=True)
    subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1',
                    '-subj', '/CN=localhost', '-addext', 'subjectAltName=IP:127.0.0.1',
                    '-keyout', str(key), '-out', str(cert)], check=True, capture_output=True)
    config = (ROOT / 'deploy/nginx/sloray-transition.conf').read_text()
    for old, new in zip((8080, 8081, 4321), (*api_ports, web_port)):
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


def switch_mode(site, mode):
    # Same root-owned marker operation as the deployment hook, not host systemd.
    subprocess.run(['bash', '-c', 'ROOT="$1"; source "$2"; switch_web_mode "$3"', 'cutover',
                    str(site), str(ROOT / 'deploy/scripts/web-profile.sh'), mode], check=True)


def exercise(site, legacy, native):
    replace_link(site, 'current', legacy)
    with App(binary=legacy / 'bin/sloray') as app:
        node = os.environ.get('NODE_BIN', 'node')
        status, _, post = app.json('/api/v1/admin/posts', 'POST', {
            'slug': 'signed-cutover', 'title': '签名包切换演练', 'body_md': '**跨模式存续**', 'status': 'published',
        })
        assert status == 201
        server = native / 'web/dist/server'
        worker = server / 'render-worker.mjs'
        for args in [('render', 'prepare'), ('render-worker', '--once'), ('render', 'activate'), ('render', 'check-coverage')]:
            subprocess.run([native / 'bin/sloray', *args, '--entry', worker], env=app.env, check=True, capture_output=True)
        app_port = app.api_port
        web_port, https_port, primary, secondary = port(), port(), port(), port()
        ports = (primary, secondary)
        backends = []
        for target in ports:
            backend = app.spawn([str(native / 'bin/sloray'), 'serve', '--bind', f'127.0.0.1:{target}'],
                                app.env | {'SLORAY_NATIVE_WEB_DIR': str(server / 'native-shell')})
            ready(backend, target, '/readyz')
            backends.append(backend)
        # The legacy process runs only when needed and reads the existing API
        # through a stable port, just as the retained service does in production.
        web_env = app.env | {'HOST': '127.0.0.1', 'PORT': str(web_port),
                             'SLORAY_API_INTERNAL_URLS': f'http://127.0.0.1:{app_port}'}
        web_args = [node, str(legacy / 'web/dist/server/entry.mjs')]
        web = app.spawn(web_args, web_env)
        ready(web, web_port, '/')
        proxy, tls = start_proxy(app, app.root, site, ports, web_port, https_port)

        def request(path, code=200, **kwargs):
            status, headers, raw = probe(https_port, tls, path, **kwargs)
            assert status == code, (path, status, code)
            return headers, raw

        deadline = time.monotonic() + 10
        while True:
            try:
                assert request('/__sloray_web_mode')[1].strip() == b'legacy'
                break
            except OSError:
                if proxy.poll() is not None or time.monotonic() > deadline:
                    raise
                time.sleep(.1)
        slug = '/posts/signed-cutover'
        title = '签名包切换演练'.encode()
        assert title in request(slug)[1]
        assert not (legacy / 'deploy/web-profile').exists()
        assert (native / 'deploy/web-profile').read_text().strip() == 'native-v1'
        old_asset = '/_astro/rehearsal-legacy.C0ffee.js'
        new_asset = '/_astro/rehearsal-native.C0ffee.js'
        assert request(old_asset)[1] == (legacy / ('web/dist/client' + old_asset)).read_bytes()

        replace_link(site, 'previous', legacy)
        replace_link(site, 'current', native)
        switch_mode(site, 'native')
        stop(web)
        assert web.poll() is not None and request('/__sloray_web_mode')[1].strip() == b'native'
        assert request(old_asset)[0]['cache-control'].endswith('immutable')
        assert request(new_asset)[1] == (native / ('web/dist/client' + new_asset)).read_bytes()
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

        replace_link(site, 'previous', native)
        replace_link(site, 'current', legacy)
        web = app.spawn(web_args, web_env)
        ready(web, web_port, '/')
        switch_mode(site, 'legacy')
        # The remaining native API is gone. The proxy must reach the legacy
        # Web process for this request, which uses the original Rust API.
        stop(backends[1])
        assert request('/__sloray_web_mode')[1].strip() == b'legacy'
        assert title in request(slug)[1]
        assert request(new_asset)[1] == (native / ('web/dist/client' + new_asset)).read_bytes()
        print('PASS locally signed archives, two real Axum instances, TLS proxy, Astro stop and legacy rollback')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='sloray-native-cutover-') as path:
        site = Path(path)
        legacy, native = build_rehearsal_releases(site, ROOT / 'target/debug/sloray', ROOT / 'web/dist')
        archives = site / 'archives'
        try:
            _verify_signature(archives / (legacy.name + '.tar.gz'),
                              archives / (native.name + '.tar.gz.sig'), archives / (native.name + '.pub'))
        except subprocess.CalledProcessError:
            pass
        else:
            raise AssertionError('the native signature accepted different archive bytes')
        package_smoke = runpy.run_path(str(ROOT / 'deploy/cd/smoke-package.py'))['smoke_runtime']
        package_smoke(legacy)
        package_smoke(native)
        exercise(site, legacy, native)
