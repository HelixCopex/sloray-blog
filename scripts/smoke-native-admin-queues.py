#!/usr/bin/env python3
"""Check the Axum page directory and guestbook moderation queue with PostgreSQL."""
import re

from smoke_support import App, ROOT

with App(native=True) as app:
    app.start_web()
    historical_author = app.legacy_author_cookie()
    for route in ('/admin/pages', '/admin/messages', '/admin/comments', '/admin/comments?view=rules'):
        for web in (False, True):
            for cookie in (None, historical_author):
                status, headers, body = app.request(route, web=web, cookie=cookie)
                assert status == 302 and headers['location'] == '/login'
                assert b'data-moderation' not in body and b'admin-page-list' not in body

    for index in range(21):
        status, _, _ = app.json('/api/v1/admin/pages', 'POST', {
            'slug': f'queue-page-{index}', 'title': f'页面 & {index}', 'body_md': '内部正文不要显示',
            'editor_note': '编辑备注不要显示', 'status': 'published' if index == 0 else 'draft',
            'show_in_nav': index == 0, 'nav_order': index,
        })
        assert status == 201

    status, _, message = app.json('/api/v1/messages', 'POST', {
        'body': '待观察的 & 留言', 'as_site_account': True,
    })
    assert status == 201, status
    target = f'/api/v1/admin/messages/{message["id"]}'
    assert app.json(target, 'PUT', {'status': 'pending', 'expected_status': 'approved'}, csrf=False)[0] == 403
    assert app.json(target, 'PUT', {'status': 'pending', 'expected_status': 'approved'})[0] == 204

    def page(path, web, expected=200):
        status, headers, body = app.request(path, web=web, cookie=app.cookie)
        assert status == expected, (path, web, status)
        assert headers['cache-control'] == 'no-store' and 'cookie' in headers['vary'].lower()
        assert b'__SLORAY_' not in body and b'<!--sl:slot:' not in body
        return body.decode()

    for web in (False, True):
        first = page('/admin/pages', web)
        assert '页面 &amp; 0' in first and '/queue-page-0" target="_blank"' in first
        assert '内部正文不要显示' not in first and '编辑备注不要显示' not in first
        assert '页面 &amp; 20' not in first
        (cursor,) = re.findall(r'href="\?cursor=([^"]+)"', first)
        assert '页面 &amp; 20' in page('/admin/pages?cursor=' + cursor, web)
        assert '页面服务暂时不可用' in page('/admin/pages?cursor=broken', web, 422)
        pending = page('/admin/messages?status=unknown', web)
        assert '待观察的 &amp; 留言' in pending and 'data-queue="pending"' in pending
        assert 'data-endpoint="/admin/messages"' in pending and 'data-status="approved"' in pending
        assert '待观察的 &amp; 留言' not in page('/admin/messages?status=approved', web)
        assert '留言列表暂时不可用' in page('/admin/messages?cursor=broken', web, 503)
    assert app.json(target, 'PUT', {'status': 'approved', 'expected_status': 'pending'})[0] == 204
    assert '待观察的 &amp; 留言' not in page('/admin/messages', False)
    assert '待观察的 &amp; 留言' in page('/admin/messages?status=approved', False)

    status, _, post = app.json('/api/v1/admin/posts', 'POST', {
        'slug': 'review-target', 'title': '审核关联文章', 'body_md': '正文', 'status': 'published',
    })
    assert status == 201
    status, _, comment = app.json('/api/v1/posts/review-target/comments', 'POST', {
        'body_md': '**待审预览**\n\n普通 & 文本', 'as_site_account': True,
    })
    assert status == 201
    endpoint = f'/api/v1/admin/comments/{comment["id"]}'
    assert app.json(endpoint, 'PUT', {'status': 'pending', 'expected_status': 'approved'})[0] == 204
    policy_path = '/api/v1/admin/comments/policy'
    policy = app.json(policy_path)[2] | {'hold_terms': ['甲 & 乙', '待审词'], 'allow_guests': False}
    assert app.json(policy_path, 'PUT', policy, csrf=False)[0] == 403
    assert app.json(policy_path, 'PUT', policy)[0] == 200
    for web in (False, True):
        pending = page('/admin/comments', web)
        assert '<strong>待审预览</strong>' in pending and '普通 &amp; 文本' in pending
        assert f'/admin/posts/{post["id"]}' in pending and '审核关联文章' in pending
        assert 'data-queue="pending"' in pending and 'data-status="approved"' in pending
        assert '评论暂时不可用' in page('/admin/comments?cursor=broken', web, 503)
        rules = page('/admin/comments?status=spam&view=rules', web)
        assert 'data-policy-form' in rules and 'data-version="2"' in rules
        assert '甲 &amp; 乙\n待审词' in rules and 'href="?status=spam"' in rules
    assert app.json(endpoint, 'PUT', {'status': 'approved', 'expected_status': 'pending'})[0] == 204
    assert '待审预览' not in page('/admin/comments', False)
    assert '<strong>待审预览</strong>' in page('/admin/comments?status=approved', False)

    # 垃圾留言/垃圾评论的删除入口只在垃圾分页出现，且服务端只允许删除该状态。
    for noun, path, noun_label in (('留言', '/admin/messages', '留言'), ('评论', '/admin/comments', '评论')):
        assert 'data-delete' not in page(f'{path}?status=pending', False), noun
        assert 'data-delete' not in page(f'{path}?status=approved', False), noun
    spam_message = app.json('/api/v1/messages', 'POST', {'body': '垃圾留言内容', 'as_site_account': True})[2]
    message_endpoint = f'/api/v1/admin/messages/{spam_message["id"]}'
    assert app.json(message_endpoint, 'PUT', {'status': 'spam'})[0] == 204
    assert 'data-delete' in page('/admin/messages?status=spam', False)
    # 删除需要 CSRF，且未标记为垃圾时拒绝。
    assert app.request(message_endpoint, 'DELETE', cookie=app.cookie)[0] == 403
    assert app.json(message_endpoint)[0] == 405  # 只接受 PUT/DELETE，没有读取单条的路由
    assert app.json(endpoint, 'DELETE')[0] == 409
    assert app.json(message_endpoint, 'DELETE')[0] == 204
    assert 'data-id="%s"' % spam_message['id'] not in page('/admin/messages?status=spam', False)
    assert app.json(message_endpoint, 'DELETE')[0] == 404

    assert app.json(endpoint, 'PUT', {'status': 'spam', 'expected_status': 'approved'})[0] == 204
    assert 'data-delete' in page('/admin/comments?status=spam', False)
    # 旧数据仍可能用 parent_id 表示回复；删除垃圾父级时不能级联带走正常回复。
    status, _, reply = app.json('/api/v1/posts/review-target/comments', 'POST', {
        'body_md': '保留的回复', 'as_site_account': True,
    })
    assert status == 201
    app.sql(f"UPDATE comments SET parent_id='{comment['id']}' WHERE id='{reply['id']}'")
    assert app.json(endpoint, 'DELETE')[0] == 204
    assert 'data-id="%s"' % comment['id'] not in page('/admin/comments?status=spam', False)
    assert app.json(endpoint, 'DELETE')[0] == 404
    assert app.sql(f"SELECT parent_id IS NULL FROM comments WHERE id='{reply['id']}'") == 't'
    assert '保留的回复' in page('/admin/comments?status=approved', False)
print('PASS native admin pages, guestbook and comment queues preserve visibility, preview, role checks and CSRF')
