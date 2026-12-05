#!/usr/bin/env python3
"""Boot every native route from one bundle using only Axum and the worker."""
import subprocess

from smoke_support import App, ROOT

server = ROOT / 'web/dist/server'
worker = server / 'render-worker.mjs'
with App(api_environment={'SLORAY_NATIVE_WEB_DIR': str(server / 'native-shell'),
                          'SLORAY_NATIVE_HOME_TEMPLATE_DIR': '/not-used-by-complete-profile',
                          'SLORAY_EMBED_ENTRY': '/not-used-by-complete-profile'}) as app:
    status, _, post = app.json('/api/v1/admin/posts', 'POST', {
        'slug': 'native-profile-post', 'title': '整体迁移测试', 'body_md': '**原生文章**',
        'status': 'published', 'tags': ['native-profile-tag'],
    })
    assert status == 201
    coverage = [str(app.binary), 'render', 'check-coverage', '--entry', str(worker)]
    assert subprocess.run(coverage, env=app.env, capture_output=True).returncode != 0
    for args in [('render', 'prepare'), ('render-worker', '--once'), ('render', 'activate')]:
        subprocess.run([str(app.binary), *args, '--entry', str(worker)], env=app.env, check=True, capture_output=True)
    subprocess.run(coverage, env=app.env, check=True, capture_output=True)

    def get(path, expected=200, cookie=None):
        status, headers, raw = app.request(path, cookie=cookie)
        assert status == expected, (path, status, expected)
        assert b'__SLORAY_' not in raw and b'<!--sl:slot:' not in raw, path
        return headers, raw

    public = {
        '/': '整体迁移测试', '/about': '关于', '/friends': '友链',
        '/posts/native-profile-post': '原生文章', '/tags': 'native-profile-tag',
        '/tags/native-profile-tag': '整体迁移测试', '/search?q=整体迁移测试': '整体迁移测试',
        '/rss.xml': 'native-profile-post', '/sitemap.xml': 'native-profile-post',
    }
    for path, marker in public.items():
        assert marker.encode() in get(path)[1], path
    for path, marker in [('/search/?q=整体迁移测试', '整体迁移测试'), ('/tags/', 'native-profile-tag'),
                         ('/posts/native-profile-post/', '原生文章'), ('/about/', '关于')]:
        assert marker.encode() in get(path)[1], path
    assert b'rel="canonical" href="http://localhost:4321/about"' in get('/about/')[1]
    get('/api/v1/ping/', 404)
    get('/login/', 404)
    assert b'<title>' in get('/nonexistent/two-segments', 404)[1]
    assert b'no-store' in get('/nonexistent/two-segments', 404)[0]['cache-control'].encode()
    assert get('/web/dist/server/entry.mjs', 404)[1].find(b'export ') == -1
    assert 'text/html' in get('/fragments/widgets?row=1&widget=0')[0]['content-type']

    for route in ['posts', 'tags', 'pages', 'media', 'comments', 'comments?view=rules', 'messages',
                  'friend-requests', 'themes', 'themes/workbench', 'users', 'settings', 'posts/new',
                  'pages/new', 'posts/' + post['id']]:
        path = '/admin/' + route
        headers, html = get(path, cookie=app.cookie)
        assert 'no-store' in headers['cache-control'] and 'text/html' in headers['content-type'], path
        assert html
    assert get('/admin/settings/site', 303)[0]['location'] == '/admin/settings'
    assert get('/admin/pages/preview', 405)[0]['x-robots-tag'] == 'noindex'
    assert app.request('/admin/image-source', 'POST')[0] == 401
    assert app.request('/admin/preview', 'POST')[0] == 401
    assert '自动审核规则'.encode() in get('/admin/comments/?view=rules', cookie=app.cookie)[1]
    assert app.request('/admin/preview/', 'POST', {'body_md': '**原生预览**'}, cookie=app.cookie, csrf=app.csrf)[0] == 200
    tag = app.json('/api/v1/admin/tags')[2]['items'][0]
    form = {'id': tag['id'], 'slug': 'native-slash-tag', 'previous_slug': tag['slug'], 'csrf_token': app.csrf}
    status, headers, _ = app.request('/admin/tags/?q=native-profile-tag', cookie=app.cookie, form=form)
    assert status == 303 and headers['location'].startswith('/admin/tags?q=native-profile-tag&saved=')
    assert app.json('/api/v1/admin/tags')[2]['items'][0]['slug'] == 'native-slash-tag'
    assert len(app.processes) == 1  # The worker above ran to completion; no Astro HTTP process.
print('PASS full native profile: public pages, feeds, private editors and fragments without Astro HTTP')
