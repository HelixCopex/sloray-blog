#!/usr/bin/env python3
"""Exercise native admin tag link editing, its CSRF gate and conflict handling."""
import re
from html import unescape
from urllib.parse import urlencode

from smoke_support import App, ROOT

shell = str(ROOT / 'web/dist/server/native-shell')
with App(api_environment={'SLORAY_NATIVE_ADMIN_TAGS_TEMPLATE_DIR': shell}) as app:
    app.start_web()
    author = app.legacy_author_cookie()
    for cookie, expected in ((None, 302), (author, 302)):
        status, headers, body = app.request('/admin/tags', cookie=cookie)
        assert status == expected, (cookie, status)
        assert headers['location'] == '/login'

    # Create two published posts so two public tags exist.
    for index, name in enumerate(('甲标签', '乙标签')):
        status, _, _ = app.json('/api/v1/admin/posts', 'POST', {
            'slug': f'tag-target-{index}', 'title': f'标签文章 {index}', 'body_md': '正文',
            'status': 'published', 'tags': [name],
        })
        assert status == 201
    listing = app.json('/api/v1/admin/tags')[2]
    tags = {tag['id']: tag for tag in listing['items'] if tag['name'] in ('甲标签', '乙标签')}

    def get(path, expected=200):
        status, headers, body = app.request(path, cookie=app.cookie)
        assert status == expected, (path, status)
        assert headers['cache-control'] == 'no-store' and 'cookie' in headers['vary'].lower()
        assert b'__SLORAY_' not in body and b'<!--sl:slot:' not in body
        return body.decode()

    page = get('/admin/tags')
    ordered_ids = [tag_id for tag_id in re.findall(r'<li id="tag-([\w-]+)"', page) if tag_id in tags]
    second, first = (tags[tag_id] for tag_id in ordered_ids)
    assert '甲标签' in page and '乙标签' in page and f'id="tag-{first["id"]}"' in page
    assert f'/admin/tags/{first["slug"]}' not in page  # path shown as /tags/<slug>
    assert '还没有标签' not in page
    assert first['name'] in get('/admin/tags?q=' + first['slug'])
    assert second['name'] not in get('/admin/tags?q=' + first['slug'])
    assert '没有找到匹配的标签' in get('/admin/tags?q=zzz-none')
    empty = get('/admin/tags?q=' + 'x' * 700, 422)
    assert 'notice err' in empty

    def post(form, csrf=True, path='/admin/tags'):
        if csrf:
            form = form | {'csrf_token': app.csrf}
        return app.request(path, form=form, cookie=app.cookie)

    def row_form(html, tag_id):
        row = html.split(f'<li id="tag-{tag_id}"', 1)[1].split('</li>', 1)[0]
        action = unescape(re.search(r'<form\b[^>]*\baction="([^"]*)"', row)[1])
        fields = {
            key: unescape(value)
            for key, value in re.findall(r'<input\b[^>]*\bname="([^"]+)"[^>]*\bvalue="([^"]*)"', row)
        }
        return action, fields

    # CSRF gate: missing token is rejected, nothing changes.
    assert post({'id': first['id'], 'slug': 'renamed-a', 'previous_slug': first['slug']}, csrf=False)[0] == 403
    # Invalid identifier is refused.
    assert post({'id': 'not-a-uuid', 'slug': 'x', 'previous_slug': first['slug']})[0] == 400
    # A list failure must not fall through to the write, even with valid CSRF.
    valid_edit = {'id': first['id'], 'slug': 'blocked-rename', 'previous_slug': first['slug']}
    assert post(valid_edit, path='/admin/tags?q=' + 'x' * 700)[0] == 422
    assert post(valid_edit, path='/admin/tags?after=invalid')[0] == 400
    assert row_form(get('/admin/tags'), first['id'])[1]['previous_slug'] == first['slug']

    # A first authenticated load has the session cookie but no CSRF cookie.
    # Use the exact emitted cookie and rendered token to submit the form.
    context = urlencode({'q': '标签', 'after': second['id']})
    path = '/admin/tags?' + context
    session_cookie = app.cookie.split(';', 1)[0]
    status, headers, raw = app.request(path, cookie=session_cookie)
    assert status == 200
    action, fields = row_form(raw.decode(), first['id'])
    assert action == path
    csrf_cookie = headers['set-cookie'].split(';', 1)[0]
    token = csrf_cookie.split('=', 1)[1]
    assert re.fullmatch(r'[0-9a-f]{64}', token) and fields['csrf_token'] == token
    status, headers, _ = app.request(action, form=fields | {'slug': 'renamed-a'},
                                     cookie=f'{session_cookie}; {csrf_cookie}')
    saved = f'{path}&saved={first["id"]}'
    assert status == 303 and headers['location'] == f'{saved}#tag-{first["id"]}'
    renamed = get(saved)
    assert '标签链接已保存' in renamed and '/tags/renamed-a' in renamed
    assert row_form(renamed, first['id'])[0] == path  # not the saved notice parameter
    # Stale previous_slug conflicts, while the current slug remains the retry base.
    conflict = post({'id': first['id'], 'slug': 'renamed-b', 'previous_slug': first['slug']}, path=path)
    assert conflict[0] == 409 and '链接名已被占用' in conflict[2].decode()
    action, fields = row_form(conflict[2].decode(), first['id'])
    assert action == path and fields['previous_slug'] == 'renamed-a' and fields['slug'] == 'renamed-b'
    # Validation echoes only the target row and never interprets the value as HTML.
    bad_slug = '无效 "<标签>" &'
    invalid = post({'id': first['id'], 'slug': bad_slug, 'previous_slug': 'renamed-a'})
    assert invalid[0] == 422
    invalid_html = invalid[2].decode()
    assert bad_slug not in invalid_html
    assert row_form(invalid_html, first['id'])[1]['slug'] == bad_slug
    assert row_form(invalid_html, first['id'])[1]['previous_slug'] == 'renamed-a'
    assert row_form(invalid_html, second['id'])[1]['slug'] == second['slug']
    # A second tag cannot claim the same address.
    clash = post({'id': second['id'], 'slug': 'renamed-a', 'previous_slug': second['slug']})
    assert clash[0] == 409
    assert f'/tags/renamed-a' in get('/admin/tags') and '/tags/renamed-b' not in get('/admin/tags')
print('PASS native admin tag list, filter, CSRF gate, rename redirect and conflict handling')
