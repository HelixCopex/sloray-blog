#!/usr/bin/env python3
"""Real PostgreSQL: retention, deterministic order, permissions, conflicts and rollback."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
import re
import subprocess
from smoke_support import App, ROOT

with App(api_environment={'SLORAY_NATIVE_POST_EDITOR_TEMPLATE_DIR': str(ROOT / 'web/dist/server/native-shell')}) as app:
    draft = {"slug": "revision-retention", "title": "修订测试", "body_md": "正文 1", "status": "draft", "tags": ["original", "another"]}
    status, _, post = app.json('/api/v1/admin/posts', 'POST', draft)
    assert status == 201
    identifier = post['id']
    path = f'/api/v1/admin/posts/{identifier}'
    for version in range(2, 9):
        status, _, post = app.json(path, 'PUT', draft | {'body_md': f'正文 {version}', 'version': version-1})
        assert status == 200
    history = app.json(path + '/revisions?limit=5')[2]
    assert [row['body_md'] for row in history['items']] == [f'正文 {i}' for i in range(8, 3, -1)]
    assert history['next_cursor'] is None
    # Repeated identical saves must not consume the five retained snapshots or
    # change the timestamp, tags, version, search data or purge queue.
    unchanged = draft | {'body_md': '正文 8', 'version': 8}
    outbox = app.sql('SELECT count(*) FROM outbox')
    for tags in [draft['tags'], ['another', 'original', 'original']]:
        status, _, repeated = app.json(path, 'PUT', unchanged | {'tags': tags})
        assert status == 200 and repeated == post, repeated
        assert app.json(path + '/revisions?limit=5')[2] == history
        assert app.sql('SELECT count(*) FROM outbox') == outbox
    assert app.json(path, 'PUT', unchanged | {'version': 7})[0] == 409
    with ThreadPoolExecutor(max_workers=2) as pool:
        results = list(pool.map(lambda _: app.json(path, 'PUT', unchanged), range(2)))
    assert all(status == 200 and repeated == post for status, _, repeated in results)
    # Every editable field still counts as a change, even without a body diff.
    fields = draft | {'slug': 'revision-fields', 'status': 'published', 'lang': 'en'}
    changed = app.json('/api/v1/admin/posts', 'POST', fields)[2]
    fields['published_at'] = changed['published_at']
    assert app.json(f"/api/v1/admin/posts/{changed['id']}", 'PUT', fields | {'version': 1})[2] == changed
    # Omitting the publication date preserves the current instant instead of using now().
    assert app.json(f"/api/v1/admin/posts/{changed['id']}", 'PUT', fields | {'version': 1, 'published_at': None})[2] == changed
    for update in [{'summary':'摘要'}, {'title':'新标题'}, {'body_md':'新正文'}, {'tags':['replacement']}, {'slug':'revision-fields-new'}, {'lang':'zh'}, {'published_at':'2020-01-01T01:02:03.123456Z'}, {'status':'draft'}]:
        fields |= update
        previous = changed['version']
        status, _, changed = app.json(f"/api/v1/admin/posts/{changed['id']}", 'PUT', fields | {'version': previous})
        assert status == 200 and changed['version'] == previous + 1, changed
        assert app.json(f"/api/v1/admin/posts/{changed['id']}", 'PUT', fields | {'version': changed['version']})[2] == changed
    assert app.sql(f"SELECT count(*) FROM post_revisions WHERE post_id='{identifier}'") == '5'
    assert app.json(path + '/revisions', cookie=False)[0] == 401
    assert app.request(path + '/revisions', cookie=app.legacy_author_cookie())[0] == 401
    # A second article never loses snapshots when another article is pruned.
    second = app.json('/api/v1/admin/posts', 'POST', draft | {'slug':'revision-other'})[2]
    assert len(app.json(f"/api/v1/admin/posts/{second['id']}/revisions")[2]['items']) == 1
    # Failure after revision insertion/pruning must restore both snapshots and article.
    before = app.json(path + '/revisions')[2]
    app.sql("CREATE FUNCTION fail_revision_save() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'test rollback'; END $$")
    app.sql("CREATE TRIGGER fail_revision_save BEFORE INSERT ON post_tags FOR EACH ROW EXECUTE FUNCTION fail_revision_save()")
    assert app.json(path, 'PUT', draft | {'body_md':'不应提交','version':8})[0] == 500
    assert app.json(path + '/revisions')[2] == before
    assert app.json(path)[2]['version'] == 8
    app.sql('DROP TRIGGER fail_revision_save ON post_tags')
    app.sql('DROP FUNCTION fail_revision_save()')
    # Two writes using the same expected version yield one success and one conflict.
    with ThreadPoolExecutor(max_workers=2) as pool:
        results = list(pool.map(lambda body: app.json(path, 'PUT', draft | {'body_md':body,'version':8})[0], ['并发甲','并发乙']))
    assert sorted(results) == [200, 409], results
    assert app.sql(f"SELECT count(*) FROM post_revisions WHERE post_id='{identifier}'") == '5'
    after = app.json(path + '/revisions')[2]
    assert app.json(path, 'PUT', draft | {'version':8})[0] == 409
    assert app.json(path + '/revisions')[2] == after
    # Ties use UUID descending consistently, including keyset pagination.
    app.sql(f"UPDATE post_revisions SET created_at='2026-10-01' WHERE post_id='{identifier}'")
    items = app.json(path + '/revisions')[2]['items']
    assert [item['id'] for item in items] == sorted([item['id'] for item in items], reverse=True)
    page = app.json(path + '/revisions?limit=2')[2]
    next_page = app.json(path + '/revisions?limit=2&cursor=' + page['next_cursor'])[2]
    assert page['items'] + next_page['items'] == items[:4]
    assert app.json(path, 'PUT', draft | {'body_md':'新版本','version':9})[0] == 200
    assert app.json(path + '/revisions')[2]['items'][0]['body_md'] == '新版本'
    assert app.sql(f"SELECT count(*) FROM post_revisions WHERE post_id='{identifier}'") == '5'
    app.start_web()
    for web in (False, True):
        for path in ('/admin/posts/new', f'/admin/posts/{identifier}'):
            code, headers, body = app.request(path, web=web)
            assert code == 302 and headers['location'] == '/login' and b'id="editor"' not in body
        code, _, body = app.request('/admin/posts/new', cookie=app.cookie, web=web)
        assert code == 200 and b'data-id="new"' in body and b'data-delete-content' not in body
        code, _, body = app.request('/admin/posts/not-an-id', cookie=app.cookie, web=web)
        assert code == 400 and b'id="editor"' not in body
        code, headers, body = app.request(f'/admin/posts/{identifier}', cookie=app.cookie, web=web)
        assert code == 200 and headers['cache-control'] == 'no-store'
        assert b'id="editor"' in body and b'data-delete-content' in body
        assert b'data-source-start' in body and '新版本'.encode() in body
        assert b'__SLORAY_' not in body and b'<!--sl:slot:' not in body
        assert len(re.findall(rb'<tbody data-revision-id=', body)) == 5
        seed = re.search(rb'<script\b[^>]*\bdata-revision-seed\b[^>]*>(.*?)</script>', body, re.S)[1]
        assert list(json.loads(seed).values())[0] is None
    app.sql('ALTER TABLE post_revisions RENAME TO post_revisions_unavailable')
    try:
        for web in (False, True):
            status, _, html = app.request(f'/admin/posts/{identifier}', cookie=app.cookie, web=web)
            assert status == 200
            assert '修订历史读取失败，请重试。' in html.decode() and b'data-revision-error hidden' not in html
            assert 'id="editor"' in html.decode() and '新版本' in html.decode()
    finally:
        app.sql('ALTER TABLE post_revisions_unavailable RENAME TO post_revisions')
    browser_session = app.cookie.split(';', 1)[0].split('=', 1)[1]
    subprocess.run([os.environ.get('NODE_BIN', 'node'), str(ROOT / 'web/scripts/native-post-editor-browser.mjs'),
                    f'http://127.0.0.1:{app.api_port}', f'http://127.0.0.1:{app.web_port}', identifier],
                   env=os.environ | {'SLORAY_BROWSER_SESSION': browser_session}, check=True)
    print('PASS 五版本裁剪、文章隔离、鉴权、并发 409、事务失败回滚、同时间排序与游标')
    print('PASS SSR 首次修订加载失败不阻断编辑器或改变文章正文')
    print('PASS 无变更/标签重排/并发重复保存保持版本、时间、修订与 outbox；旧版本 409；元数据变化仍记录版本')
