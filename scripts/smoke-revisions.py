#!/usr/bin/env python3
"""Real PostgreSQL: retention, deterministic order, permissions, conflicts and rollback."""
from concurrent.futures import ThreadPoolExecutor
from smoke_support import App

with App() as app:
    draft = {"slug": "revision-retention", "title": "修订测试", "body_md": "正文 1", "status": "draft", "tags": ["original"]}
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
    assert app.sql(f"SELECT count(*) FROM post_revisions WHERE post_id='{identifier}'") == '5'
    assert app.json(path + '/revisions', cookie=False)[0] == 401
    app.json('/api/v1/admin/users', 'POST', {'email':'revision-author@example.com','display_name':'作者','password':'a-test-only-password','role':'author'})
    _, headers, _ = app.request('/login', cookie=app.cookie, form={'email':'revision-author@example.com','password':'a-test-only-password','csrf_token':app.csrf})
    assert app.request(path + '/revisions', cookie=headers['set-cookie'].split(';', 1)[0])[0] == 403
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
    app.sql('ALTER TABLE post_revisions RENAME TO post_revisions_unavailable')
    try:
        status, _, html = app.request(f'/admin/posts/{identifier}', cookie=app.cookie, web=True)
        assert status == 200
        assert '修订历史读取失败，请重试。' in html.decode()
        assert 'id="editor"' in html.decode() and '新版本' in html.decode()
    finally:
        app.sql('ALTER TABLE post_revisions_unavailable RENAME TO post_revisions')
    print('PASS 五版本裁剪、文章隔离、鉴权、并发 409、事务失败回滚、同时间排序与游标')
    print('PASS SSR 首次修订加载失败不阻断编辑器或改变文章正文')
