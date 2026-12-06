#!/usr/bin/env python3
"""真实 PG / SSR 验证主题包、发布快照、隔离与并发版本。"""
import copy
import re
import json
import subprocess
from concurrent.futures import ThreadPoolExecutor
from smoke_support import App, ROOT

with App(native=True) as app:
    status, _, state = app.json('/api/v1/theme', cookie=False)
    assert status == 200 and state['active_theme_id'] is None and state['version'] == 1
    frontend_default = json.loads(subprocess.check_output(['node', '--input-type=module', '-e', "import { defaultTheme } from './web/src/lib/theme.mjs'; process.stdout.write(JSON.stringify(defaultTheme))"], cwd=ROOT, text=True))
    assert state['package'] == frontend_default, 'Rust 与 Astro 内置主题必须保持一致'
    package = copy.deepcopy(state['package'])
    package['name'] = '测试主题'
    package['palette'] = 'teal'
    package['layout'] |= {'width': 1440, 'columns': 3, 'navigation': 'side', 'home_blocks': ['posts', 'hero', 'widgets'], 'hero_title': '自定义首页'}
    links = [{'label': '关于我们', 'url': '/about'}, {'label': '外部站点', 'url': 'https://example.com/'}]
    package['layout']['footer'] = '页脚文字'
    package['footer_links'] = links
    social = [{'platform': 'github', 'url': 'https://github.com/helix'},
              {'platform': 'rss', 'url': '/rss.xml'}]
    package['social_links'] = social
    package['css'] = '.hero {border: 3px solid red;} /* </style><script>alert(1)</script> */'
    payload = {'package': package}
    assert app.json('/api/v1/admin/themes', 'POST', payload, cookie=False)[0] == 401
    assert app.json('/api/v1/admin/themes', 'POST', payload, csrf=False)[0] == 403
    invalids = [package | {'schema_version': 2}, package | {'javascript': 'evil()'}, package | {'css': 'x' * 65537}, package | {'palette': 'evil'}]
    for layout in [{'width': 1601}, {'columns': 0}, {'home_blocks': ['hero']}, {'home_blocks': ['posts', 'posts']}, {'home_blocks': ['posts', 'pages']}, {'navigation': 'script'},
                   {'home_rows': [{'kind': 'posts'}, {'kind': 'widgets', 'widgets': [{'kind': 'pages'}]}]},
                   {'home_rows': [{'kind': 'posts'}, {'kind': 'widgets', 'widgets': [{'kind': 'subscribe'}]}]},
                   {'home_rows': [{'kind': 'posts'}, {'kind': 'widgets', 'widgets': [{'kind': 'countdown', 'items': [{'title': '无效日期', 'date': '2027-02-30'}]}]}]}]:
        invalids.append(package | {'layout': package['layout'] | layout})
    for invalid_links in [[{'label': '', 'url': '/about'}], [{'label': 'x', 'url': '//host.test'}],
                          [{'label': 'x', 'url': 'data:text/plain,x'}], [links[0]] * 17]:
        invalids.append(package | {'footer_links': invalid_links})
    for invalid_social in [[{'platform': 'myspace', 'url': 'https://example.com'}],
                           [{'platform': 'github', 'url': 'https://github.com/a'}, {'platform': 'github', 'url': 'https://github.com/b'}],
                           [{'platform': 'github', 'url': 'javascript:evil()'}],
                           [{'platform': 'github', 'url': '//evil.test/a'}],
                           [{'platform': 'github', 'url': '/ok', 'extra': 1}],
                           [{'platform': 'github', 'url': '/a'}] * 15]:
        invalids.append(package | {'social_links': invalid_social})
    background = {'image_url': '/favicon.svg', 'blur': 12, 'overlay': 65, 'panel_blur': 20}
    for settings in [{'blur': 41}, {'panel_blur': 41}, {'overlay': 101}, {'image_url': 'javascript:evil()'}, {'image_url': '//evil.test/a'}, {'script': 'evil()'}]:
        invalids.append(package | {'background': background | settings})
    for invalid in invalids:
        assert app.json('/api/v1/admin/themes', 'POST', {'package': invalid})[0] in [400, 422]
    package['background'] = background
    status, _, theme = app.json('/api/v1/admin/themes', 'POST', payload)
    assert status == 201 and theme['version'] == 1
    identifier = theme['id']
    # 保存不发布；旧主题快照不会被编辑隐式覆盖。
    assert app.json('/api/v1/theme', cookie=False)[2]['active_theme_id'] is None
    assert app.json('/api/v1/admin/posts', 'POST', {'slug': 'theme-etag', 'title': '主题缓存验证', 'body_md': '正文', 'status': 'published'})[0] == 201
    app.start_web()
    _, old_headers, _ = app.request('/posts/theme-etag', web=True)
    assert app.request('/posts/theme-etag', web=True, headers={'If-None-Match': old_headers['etag']})[0] == 304
    assert app.request('/admin/themes', web=True)[0] == 403
    assert '自定义首页' not in app.request('/', web=True)[2].decode()
    with ThreadPoolExecutor(max_workers=2) as pool:
        results = list(pool.map(lambda _: app.json('/api/v1/admin/themes/active', 'PUT', {'theme_id': identifier, 'theme_version': 1, 'version': 1})[0], range(2)))
    assert sorted(results) == [200, 409], results
    state = app.json('/api/v1/theme', cookie=False)[2]
    assert state['version'] == 2 and state['package'] == package
    assert app.request('/posts/theme-etag', web=True, headers={'If-None-Match': old_headers['etag']})[0] == 200
    html = app.request('/', web=True)[2].decode()
    assert '自定义首页' in html and 'data-navigation="side"' in html and '--content-width:1440px' in html
    assert 'data-background="image"' in html and '--background-blur:12px' in html and '--panel-blur:20px' in html
    assert '</style><script>alert(1)</script>' not in html and '\\3c /style>' in html
    assert html.index('aria-label="文章列表"') < html.index('class="hero"')
    footer = re.search(r'<footer class="site">(.+?)</footer>', html, re.S).group(1)
    assert footer.index('页脚文字') < footer.index('href="/about">关于我们') < footer.index('href="https://example.com/">外部站点')
    # 社交图标位于页脚最左侧，点击直接跳转，且带外链隔离属性。
    assert footer.index('footer-social-links') < footer.index('footer-main') < footer.index('页脚文字')
    assert footer.index('#mi-social-github') < footer.index('#mi-social-rss')
    assert 'href="https://github.com/helix" target="_blank" rel="noopener noreferrer me" aria-label="GitHub"' in footer
    assert 'href="/rss.xml" target="_blank" rel="noopener noreferrer me" aria-label="RSS"' in footer
    assert app.sql("SELECT count(*) FROM themes WHERE package ? 'footer_links'") == '0'
    assert app.sql("SELECT count(*) FROM theme_settings WHERE package ? 'footer_links'") == '0'
    assert app.sql("SELECT count(*) FROM themes WHERE package ? 'social_links'") == '0'
    assert app.sql("SELECT count(*) FROM theme_settings WHERE package ? 'social_links'") == '0'
    assert 'data-widget-deferred' in html and '/fragments/widgets?row=' in html
    assert '/_server-islands/HomeWidget' not in html
    assert 'countdown-widget' in html and 'guestbook' in html
    assert app.sql("SELECT count(*) FROM outbox WHERE topic='cdn.purge'") != '0'
    # 后台使用默认主题；每次读取同源片段都独立鉴权。
    status, _, admin_html = app.request('/admin/themes', web=True, cookie=app.cookie)
    assert status == 200 and '--content-width:1440px' not in admin_html.decode()
    fragment = '/admin/themes/workbench'
    assert fragment.encode() in admin_html and b'/_server-islands/ThemeWorkbench' not in admin_html
    author = app.legacy_author_cookie()
    for cookie, expected in ((None, 403), (author, 403), (app.cookie, 200)):
        for web in (False, True):
            status, headers, body = app.request('/admin/themes', web=web, cookie=cookie)
            assert status == expected and headers['cache-control'] == 'no-store'
            assert 'cookie' in headers['vary'].lower()
            assert (fragment.encode() in body) == (expected == 200)
            assert b'data-themes' not in body and '测试主题'.encode() not in body
    for web in (False, True):
        for cookie in (None, author):
            status, headers, body = app.request(fragment, web=web, cookie=cookie)
            assert status == 403 and b'data-themes' not in body and '测试主题'.encode() not in body
            assert 'no-store' in headers['cache-control'] and 'cookie' in headers['vary'].lower()
        status, headers, body = app.request(fragment, web=web, cookie=app.cookie)
        assert status == 200 and '测试主题'.encode() in body and b'data-theme-form' in body
        assert 'private' in headers['cache-control'] and 'no-store' in headers['cache-control']
        assert 'cookie' in headers['vary'].lower() and b'__SLORAY_' not in body
    assert app.json(f'/api/v1/admin/themes/{identifier}', 'DELETE', {'version': 1})[0] == 422
    updated = copy.deepcopy(package) | {'name': '尚未发布的修改'}
    del updated['footer_links']  # 客户端只认识旧字段
    assert app.json(f'/api/v1/admin/themes/{identifier}', 'PUT', {'package': updated, 'version': 1})[0] == 200
    assert app.json(f'/api/v1/admin/themes/{identifier}', 'PUT', {'package': updated, 'version': 1})[0] == 409
    assert app.json('/api/v1/theme', cookie=False)[2]['package']['name'] == '测试主题'
    assert app.json('/api/v1/admin/themes/active', 'PUT', {'theme_id': identifier, 'theme_version': 1, 'version': 2})[0] == 409
    assert app.json('/api/v1/admin/themes/active', 'PUT', {'theme_id': identifier, 'version': 2})[0] == 422
    assert app.json('/api/v1/admin/themes/active', 'PUT', {'theme_id': identifier, 'theme_version': 2, 'version': 2})[0] == 200
    active = app.json('/api/v1/theme', cookie=False)[2]['package']
    assert active['name'] == '尚未发布的修改' and active['footer_links'] == links
    updated['footer_links'] = []
    status, _, cleared = app.json(f'/api/v1/admin/themes/{identifier}', 'PUT', {'package': updated, 'version': 2})
    assert status == 200 and cleared['package']['footer_links'] == []
    assert app.json('/api/v1/theme', cookie=False)[2]['package']['footer_links'] == links
    # 旧二进制切换快照时只更新自己认识的列，再次升级不能显示上次的链接。
    app.sql("UPDATE theme_settings SET version=version+1 WHERE id=1")
    assert 'footer_links' not in app.json('/api/v1/theme', cookie=False)[2]['package']
    status, _, active = app.json('/api/v1/admin/themes/active', 'PUT', {'theme_id': identifier, 'theme_version': 3, 'version': 4})
    assert status == 200 and active['package']['footer_links'] == []
    assert app.json('/api/v1/admin/themes/active', 'PUT', {'theme_id': None, 'version': 5})[0] == 200
    assert app.json('/api/v1/admin/themes', cookie=False)[0] == 401
    assert app.json(f'/api/v1/admin/themes/{identifier}', 'DELETE', {'version': 1})[0] == 409
    assert app.json(f'/api/v1/admin/themes/{identifier}', 'DELETE', {'version': 3})[0] == 204
    assert app.json('/api/v1/admin/themes/active', 'PUT', {'theme_id': identifier, 'theme_version': 3, 'version': 6})[0] == 404
    assert not app.json('/api/v1/admin/themes')[2]
    for path, method, body in [('/api/v1/admin/themes', 'GET', None), ('/api/v1/admin/themes', 'POST', payload), ('/api/v1/admin/themes/active', 'PUT', {'theme_id': None, 'version': 4})]:
        assert app.request(path, method=method, body=body, cookie=author, csrf=app.csrf)[0] == 401
    assert app.request('/admin/themes', web=True, cookie=author)[0] == 403
    print('PASS 主题页脚支持多个顺序链接，旧主题包更新保留链接，清空草稿与线上快照独立')
    print('PASS 主题包校验、鉴权/CSRF、并发启用冲突、发布快照、SSR 布局、样式注入隔离、片段鉴权、恢复与删除')
