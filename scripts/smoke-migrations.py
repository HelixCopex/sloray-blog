#!/usr/bin/env python3
"""隔离数据库验证所有新增迁移的逆序、重放与空库 fresh。"""
import subprocess
from smoke_support import App, ROOT
with App() as app:
    # 停 API，避免在刻意移除 schema 时后台连接重载制造噪声。
    app.processes[0].terminate(); app.processes[0].wait(timeout=15)
    def cli(*args):
        return subprocess.check_output([str(ROOT/'target/debug/sloray'),'migrate',*args],env=app.env,text=True)
    status=cli('status')
    assert status.count('Applied')==12,status
    cli('down','12')
    assert app.sql("SELECT count(*) FROM pg_tables WHERE schemaname='public'")=='1'
    cli('up')
    assert app.sql("SELECT count(*) FROM pg_tables WHERE schemaname='public'")=='22'
    assert app.sql("SELECT column_default FROM information_schema.columns WHERE table_name='pages' AND column_name='dock_icon'") == "'article'::text"
    assert app.sql("SELECT count(*) FROM information_schema.columns WHERE column_name IN ('editor_note','mobile_dock')") == '4'
    # Existing data before retention, with identical timestamps in each article.
    cli('down','4')
    app.sql("INSERT INTO users(id,email,password_hash,display_name,role) VALUES('00000000-0000-0000-0002-000000000001','migration@example.com','test-only','迁移测试','admin')")
    app.sql("INSERT INTO posts(id,slug,title,body_md,status,author_id) SELECT ('00000000-0000-0000-0000-'||lpad(n::text,12,'0'))::uuid,'migration-revisions-'||n,'测试','当前','draft',users.id FROM users CROSS JOIN generate_series(1,2) n LIMIT 2")
    app.sql("INSERT INTO post_revisions(id,post_id,title,body_md,created_at) SELECT ('00000000-0000-0000-0001-'||lpad((p.n*10+r.n)::text,12,'0'))::uuid,('00000000-0000-0000-0000-'||lpad(p.n::text,12,'0'))::uuid,'测试',r.n::text,'2026-10-01' FROM generate_series(1,2) p(n) CROSS JOIN generate_series(1,9) r(n)")
    cli('up')
    assert app.sql("SELECT count(*) FROM post_revisions") == '10'
    assert app.sql("SELECT string_agg(body_md,',' ORDER BY id DESC) FROM post_revisions WHERE post_id='00000000-0000-0000-0000-000000000001'") == '9,8,7,6,5'
    cli('down','4')
    assert app.sql("SELECT count(*) FROM post_revisions") == '10', 'down cannot recreate pruned history'
    cli('up')
    assert app.sql("SELECT count(*) FROM post_revisions") == '10'
    cli('down','1')
    assert app.sql("SELECT to_regclass('media_upload_manifests') IS NULL") == 't'
    cli('down','1')
    assert app.sql("SELECT count(*) FROM information_schema.columns WHERE table_name='pages' AND column_name='search_vector'") == '0'
    assert app.sql("SELECT count(*) FROM pages WHERE slug='about'") == '1'
    cli('up')
    assert app.sql("SELECT to_regclass('pages_search_idx') IS NOT NULL") == 't'
    cli('down','5')
    assert app.sql("SELECT count(*) FROM information_schema.columns WHERE table_name='pages' AND column_name='dock_icon'") == '0'
    cli('up')
    cli('fresh')
    assert cli('status').count('Applied')==12
    print('PASS 12 条迁移 Applied；旧修订裁剪、媒体清单与页面索引迁移、down all → up、down 5 → up、fresh，22 张表重建成功')
