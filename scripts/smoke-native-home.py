#!/usr/bin/env python3
"""Compare the native home and the same-origin widget HTML across two Axum instances."""
from html.parser import HTMLParser
import os
import subprocess
import uuid

from smoke_support import App, ROOT


class Hooks(HTMLParser):
    def __init__(self, html):
        super().__init__(convert_charrefs=True)
        self.widgets = []
        self.bodies = []
        self.hrefs = []
        self.feed(html.decode())

    def handle_starttag(self, name, attrs):
        attrs = dict(attrs)
        if name == "widget-card":
            self.widgets.append((attrs["data-source"], attrs.get("data-widget-deferred")))
        if attrs.get("class") == "widget-body":
            self.bodies.append((attrs.get("data-kind"), attrs.get("data-widget-placeholder"), attrs.get("data-widget-loaded")))
        if name == "a" and attrs.get("href", "").startswith("/posts/"):
            self.hrefs.append(attrs["href"])


with App(native=True) as app:
    for index in range(23):
        created = app.json("/api/v1/admin/posts", "POST", {
            "slug": f"home-native-{index}", "title": f"首页文章 {index}", "summary": "公开内容",
            "body_md": "正文", "status": "published", "tags": ["标签甲", "标签乙"],
        })
        assert created[0] == 201
    app.start_web()
    def get(path, web, status=200, cache='no-store'):
        code, headers, html = app.request(path, web=web)
        assert code == status and cache in headers['cache-control'], (path, code, headers['cache-control'])
        assert b'__SLORAY_' not in html and b'<!--sl:slot:' not in html
        return html

    # The home document is anonymous-shareable: it revalidates instead of
    # forbidding storage, and a conditional request answers 304.
    native_html = get('/', False, cache='public, no-cache')
    etag = app.request('/', web=False)[1]['etag']
    code, headers, body = app.request('/', web=False, headers={'If-None-Match': etag})
    assert code == 304 and not body and headers['etag'] == etag, (code, len(body))
    native, replica = Hooks(native_html), Hooks(get('/', True, cache='public, no-cache'))
    assert len(native.hrefs) == 20 and native.hrefs == replica.hrefs
    assert native.widgets == replica.widgets and native.bodies == replica.bodies
    assert [kind for kind, _, _ in native.bodies] == ["tags", "countdown", "messages"]
    for url, _ in native.widgets:
        # Widget fragments are public HTML too: tags/messages/note reuse the
        # epoch cache and answer conditional requests. The countdown depends on
        # the wall clock, so it deliberately stays no-store.
        code, headers, html = app.request(url, web=False)
        assert code == 200 and b'__SLORAY_' not in html
        primary, replica = Hooks(html), Hooks(app.request(url, web=True)[2])
        assert primary.bodies == replica.bodies
        assert primary.bodies[0][2] == 'true'
        if primary.bodies[0][0] == 'countdown':
            assert 'no-store' in headers['cache-control'], headers['cache-control']
        else:
            assert 'public, no-cache' in headers['cache-control'], headers['cache-control']
            widget_etag = headers['etag']
            code, headers, body = app.request(
                url, web=False, headers={'If-None-Match': widget_etag})
            assert code == 304 and not body and headers['etag'] == widget_etag, (code, len(body))
    for web in (False, True):
        assert '小组件配置已变化'.encode() in get('/fragments/widgets?row=99&widget=99', web, 404)
    # Guestbook avatars: an old site-account row resolves through site_account
    # even with no email hash and no provider fetch; a plain guest that kept only
    # a SHA-256 email hash has no recoverable image and keeps the initial.
    # A real 1x1 transparent WebP: the screenshot parity check must not see a
    # broken-image icon where the initial used to be.
    webp = '524946464000000057454250565038580a00000010000000000000000000414c504802000000000056503820180000003001009d012a0100010001402625a400037000fefd366800'
    app.sql(f"UPDATE site_account SET avatar_source='github', avatar_webp=decode('{webp}','hex')")
    old_id, gone_id, new_id = uuid.uuid4(), uuid.uuid4(), uuid.uuid4()
    app.sql(f"""WITH owner AS (SELECT user_id FROM site_account LIMIT 1)
        INSERT INTO guestbook_messages(id,user_id,site_role,author_name,body,status)
        SELECT '{old_id}',user_id,'admin','旧站长','旧站长留言','approved' FROM owner""")
    app.sql(f"""INSERT INTO guestbook_messages(id,author_name,email_hash,body,status)
        SELECT '{gone_id}','无据访客',sha256(convert_to('gone@example.com','UTF8')),'无据留言','approved'""")
    app.sql(f"""INSERT INTO guestbook_messages(id,author_name,cravatar_hash,body,status)
        SELECT '{new_id}','新访客',decode(md5('new@example.com'),'hex'),'新访客留言','approved'""")
    assert app.sql(
        f"SELECT count(*) FROM outbox WHERE topic='guestbook.avatar' AND payload->>'id'='{new_id}'"
    ) == '1'
    assert app.sql(
        f"SELECT count(*) FROM outbox WHERE topic='guestbook.avatar' AND payload->>'id'='{old_id}'"
    ) == '0'
    messages_url = next(
        url for (url, _), (kind, _, _) in zip(native.widgets, native.bodies) if kind == 'messages'
    )
    app.wait(lambda: '旧站长留言'.encode() in app.request(messages_url, web=False)[2])
    fragment = app.request(messages_url, web=False)[2].decode()
    assert f'<img width="32" height="32" loading="lazy" decoding="async" src="/api/v1/messages/{old_id}/avatar"' in fragment
    assert f'src="/api/v1/messages/{gone_id}/avatar"' not in fragment
    code, headers, avatar = app.request(f'/api/v1/messages/{old_id}/avatar', web=False)
    assert code == 200 and headers['content-type'] == 'image/webp'
    assert avatar == bytes.fromhex(webp)
    assert app.request(f'/api/v1/messages/{gone_id}/avatar', web=False)[0] == 404
    listed = app.json('/api/v1/messages?limit=6')[2]['items']
    by_id = {item['id']: item for item in listed}
    assert by_id[str(old_id)]['has_avatar'] is True and by_id[str(gone_id)]['has_avatar'] is False
    image_etag = headers['etag']
    code, image_headers, empty = app.request(f'/api/v1/messages/{old_id}/avatar', headers={'If-None-Match': image_etag})
    assert code == 304 and not empty and image_headers['cache-control'] == 'public, max-age=3600'
    app.sql("UPDATE site_account SET avatar_source='initials', avatar_webp=NULL")
    app.wait(lambda: f'/api/v1/messages/{old_id}/avatar'.encode() not in app.request(messages_url)[2])
    assert not next(row for row in app.json('/api/v1/messages?limit=6')[2]['items'] if row['id'] == str(old_id))['has_avatar']
    app.sql("UPDATE site_account SET avatar_source='auto'")
    code, _, published = app.json('/api/v1/messages', 'POST', {
        'body': '新留言', 'as_site_account': True,
    })
    assert code == 201, code
    submitted = published['id']
    assert app.sql(f"SELECT octet_length(cravatar_hash) FROM guestbook_messages WHERE id='{submitted}'") == '16'
    assert app.sql(f"SELECT count(*) FROM outbox WHERE topic='guestbook.avatar' AND payload->>'id'='{submitted}'") == '1'
    # A published post must invalidate the cached home document immediately.
    assert app.json('/api/v1/admin/posts', 'POST', {
        'slug': 'home-cache-invalidation', 'title': '缓存失效验证', 'summary': '',
        'body_md': '正文', 'status': 'published', 'tags': [],
    })[0] == 201
    code, headers, html = app.request('/', web=False)
    assert code == 200 and headers['etag'] != etag and '缓存失效验证'.encode() in html, code
    # A warm conditional request must also work while a database lookup would
    # block. This catches a listener that cannot seed from its only connection.
    validator = headers['etag']
    with subprocess.Popen(['psql', '-XqAt', app.url], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True) as lock:
        try:
            lock.stdin.write("BEGIN; SET LOCAL idle_in_transaction_session_timeout='15s'; "
                             "LOCK content_epoch, posts IN ACCESS EXCLUSIVE MODE; SELECT 'locked';\n")
            lock.stdin.flush()
            assert lock.stdout.readline().strip() == 'locked'
            code, _, empty = app.request('/', headers={'If-None-Match': validator})
            assert code == 304 and not empty
        finally:
            lock.stdin.write('ROLLBACK;\n\\q\n')
            lock.stdin.flush()
    # A signed-in reader never receives the shared anonymous bytes.
    code, headers, html = app.request('/', web=False, cookie=app.cookie)
    assert code == 200 and 'no-store' in headers['cache-control'] and b'/admin/posts' in html, headers
    assert b'/admin/posts' not in native_html
    subprocess.run([os.environ.get("NODE_BIN", "node"), str(ROOT / "web/scripts/native-home-browser.mjs"),
                    f"http://127.0.0.1:{app.api_port}", f"http://127.0.0.1:{app.web_port}"], check=True)
print('PASS native homepage and widget fragment publication parity')
