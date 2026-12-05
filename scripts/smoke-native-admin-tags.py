#!/usr/bin/env python3
"""Exercise native admin tag link editing, its CSRF gate and conflict handling."""
import re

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
    first = next(tag for tag in listing['items'] if tag['name'] == '甲标签')
    second = next(tag for tag in listing['items'] if tag['name'] == '乙标签')

    def get(path, expected=200):
        status, headers, body = app.request(path, cookie=app.cookie)
        assert status == expected, (path, status)
        assert headers['cache-control'] == 'no-store' and 'cookie' in headers['vary'].lower()
        assert b'__SLORAY_' not in body and b'<!--sl:slot:' not in body
        return body.decode()

    page = get('/admin/tags')
    assert '甲标签' in page and '乙标签' in page and f'id="tag-{first["id"]}"' in page
    assert f'/admin/tags/{first["slug"]}' not in page  # path shown as /tags/<slug>
    assert '还没有标签' not in page
    assert '甲标签' in get('/admin/tags?q=' + first['slug'])
    assert '乙标签' not in get('/admin/tags?q=' + first['slug'])
    assert '没有找到匹配的标签' in get('/admin/tags?q=zzz-none')
    empty = get('/admin/tags?q=' + 'x' * 700, 422)
    assert 'notice err' in empty

    def post(form, csrf=True):
        if csrf:
            form = form | {'csrf_token': app.csrf}
        return app.request('/admin/tags', form=form, cookie=app.cookie)

    # CSRF gate: missing token is rejected, nothing changes.
    assert post({'id': first['id'], 'slug': 'renamed-a', 'previous_slug': first['slug']}, csrf=False)[0] == 403
    # Invalid identifier is refused.
    assert post({'id': 'not-a-uuid', 'slug': 'x', 'previous_slug': first['slug']})[0] == 400
    # Successful rename redirects to the saved anchor.
    status, headers, _ = post({'id': first['id'], 'slug': 'renamed-a', 'previous_slug': first['slug']})
    assert status == 303 and headers['location'] == f'/admin/tags?saved={first["id"]}#tag-{first["id"]}'
    renamed = get(f'/admin/tags?saved={first["id"]}')
    assert '标签链接已保存' in renamed and '/tags/renamed-a' in renamed
    # Stale previous_slug now conflicts.
    conflict = post({'id': first['id'], 'slug': 'renamed-b', 'previous_slug': first['slug']})
    assert conflict[0] == 409 and '链接名已被占用' in conflict[2].decode()
    # A second tag cannot claim the same address.
    clash = post({'id': second['id'], 'slug': 'renamed-a', 'previous_slug': second['slug']})
    assert clash[0] == 409
    assert f'/tags/renamed-a' in get('/admin/tags') and '/tags/renamed-b' not in get('/admin/tags')
print('PASS native admin tag list, filter, CSRF gate, rename redirect and conflict handling')
