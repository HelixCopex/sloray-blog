#!/usr/bin/env python3
"""Compare the native administrator post list with production Astro SSR."""
from html.parser import HTMLParser
import os
import subprocess
from urllib.parse import urlsplit

from smoke_support import App, ROOT


class Page(HTMLParser):
    def __init__(self, html):
        super().__init__(convert_charrefs=True)
        self.tags = []
        self.feed(html.decode())

    def handle_starttag(self, name, attrs):
        self.tags.append((name, dict(attrs)))

    def find(self, name=None, **attrs):
        return [node for tag, node in self.tags if (name is None or name == tag)
                and all(node.get(key) == value for key, value in attrs.items())]


dist = ROOT / 'web/dist'
shell = str(dist / 'server/native-shell')
with App(api_environment={
        'SLORAY_NATIVE_ADMIN_POSTS_TEMPLATE_DIR': shell,
        'SLORAY_NATIVE_ADMIN_THEMES_TEMPLATE_DIR': shell,
        'SLORAY_NATIVE_THEME_TEMPLATE_DIR': shell,
        'SLORAY_NATIVE_ADMIN_MEDIA_TEMPLATE_DIR': shell,
}) as app:
    app.start_web()
    author = app.legacy_author_cookie()
    for cookie in (None, author):
        for web in (False, True):
            status, headers, body = app.request('/admin/posts', cookie=cookie, web=web)
            assert status == 302 and headers['location'] == '/login', (web, status, headers)
            assert b'class="content-list"' not in body
            status, headers, body = app.request('/admin/media', cookie=cookie, web=web)
            assert status == 302 and headers['location'] == '/login'
            assert b'data-media-picker' not in body

    def compare(path, expected):
        responses = [app.request(path, cookie=app.cookie, web=web) for web in (False, True)]
        for status, headers, html in responses:
            assert status == expected, (path, status)
            assert headers['cache-control'] == 'no-store' and 'cookie' in headers['vary'].lower()
            assert 'sloray_csrf=' in headers['set-cookie']
            assert b'__SLORAY_' not in html and b'<!--sl:slot:' not in html
            assert '管理后台'.encode() in html and '测试站长'.encode() in html
        native, astro = (Page(html) for _, _, html in responses)
        for attrs in ({'class': 'admin-chrome'}, {'data-astro-transition-persist': 'admin-tabs'}):
            assert native.find(**attrs) == astro.find(**attrs)
        assert native.find('a', href='/admin/posts', **{'aria-current': 'page'}) == astro.find('a', href='/admin/posts', **{'aria-current': 'page'})
        for element, key in (('script', 'src'), ('link', 'href')):
            for attrs in native.find(element):
                asset = urlsplit(attrs.get(key, '')).path
                if asset.startswith('/_astro/'):
                    assert (dist / 'client' / asset.removeprefix('/')).is_file(), asset
        return native, responses[0][2]

    empty, html = compare('/admin/posts', 200)
    assert '还没有文章'.encode() in html and not empty.find('post-image-backfill')
    posts = []
    for index in range(21):
        status, _, post = app.json('/api/v1/admin/posts', 'POST', {
            'slug': f'admin-list-{index}', 'title': f'测试 & 文章 {index}', 'body_md': '正文',
            'status': 'draft' if index < 20 else 'published',
        })
        assert status == 201
        posts.append(post)
    native, html = compare('/admin/posts', 200)
    assert native.find('post-image-backfill') and native.find('a', href='/posts/admin-list-20')
    assert '测试 &amp; 文章 20'.encode() in html
    assert f'/admin/posts/{posts[0]["id"]}'.encode() not in html
    (pager,) = [attrs['href'] for attrs in native.find('a') if attrs.get('href', '').startswith('?cursor=')]
    _, html = compare('/admin/posts' + pager, 200)
    assert f'/admin/posts/{posts[0]["id"]}'.encode() in html
    _, failed = compare('/admin/posts?cursor=broken', 503)
    assert '服务暂时不可用'.encode() in failed and b'content-list' not in failed
    token = app.cookie.split(';', 1)[0].split('=', 1)[1]
    for web in (False, True):
        status, headers, body = app.request('/admin/media', cookie=app.cookie, web=web)
        assert status == 200 and headers['cache-control'] == 'no-store'
        assert b'data-media-picker' in body and b'data-clean-media-bucket' in body
        assert b'data-current-tab="/admin/media"' in body
    subprocess.run([os.environ.get('NODE_BIN', 'node'), str(ROOT / 'web/scripts/native-admin-posts-browser.mjs'),
                    f'http://127.0.0.1:{app.api_port}', f'http://127.0.0.1:{app.web_port}'],
                   env=os.environ | {'SLORAY_BROWSER_SESSION': token}, check=True)
print('PASS native administrator post list authority, shell, empty state, paging and failure')
