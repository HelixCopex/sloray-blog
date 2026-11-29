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
    assert status.count('Applied')==14,status
    cli('down','14')
    assert app.sql("SELECT count(*) FROM pg_tables WHERE schemaname='public'")=='1'
    cli('up')
    assert app.sql("SELECT count(*) FROM pg_tables WHERE schemaname='public'")=='27'
    assert app.sql("SELECT column_default FROM information_schema.columns WHERE table_name='pages' AND column_name='dock_icon'") == "'article'::text"
    assert app.sql("SELECT count(*) FROM information_schema.columns WHERE column_name IN ('editor_note','mobile_dock')") == '4'
    # Existing data before retention, with identical timestamps in each article.
    cli('down','6')
    app.sql("INSERT INTO users(id,email,password_hash,display_name,role) VALUES('00000000-0000-0000-0002-000000000001','migration@example.com','test-only','迁移测试','admin')")
    app.sql("INSERT INTO posts(id,slug,title,body_md,status,author_id) SELECT ('00000000-0000-0000-0000-'||lpad(n::text,12,'0'))::uuid,'migration-revisions-'||n,'测试','当前','draft',users.id FROM users CROSS JOIN generate_series(1,2) n LIMIT 2")
    app.sql("INSERT INTO post_revisions(id,post_id,title,body_md,created_at) SELECT ('00000000-0000-0000-0001-'||lpad((p.n*10+r.n)::text,12,'0'))::uuid,('00000000-0000-0000-0000-'||lpad(p.n::text,12,'0'))::uuid,'测试',r.n::text,'2026-10-01' FROM generate_series(1,2) p(n) CROSS JOIN generate_series(1,9) r(n)")
    cli('up')
    assert app.sql("SELECT count(*) FROM post_revisions") == '10'
    assert app.sql("SELECT string_agg(body_md,',' ORDER BY id DESC) FROM post_revisions WHERE post_id='00000000-0000-0000-0000-000000000001'") == '9,8,7,6,5'
    cli('down','6')
    assert app.sql("SELECT count(*) FROM post_revisions") == '10', 'down cannot recreate pruned history'
    cli('up')
    assert app.sql("SELECT count(*) FROM post_revisions") == '10'
    cli('down','3')
    assert app.sql("SELECT to_regclass('media_upload_manifests') IS NULL") == 't'
    cli('down','1')
    assert app.sql("SELECT count(*) FROM information_schema.columns WHERE table_name='pages' AND column_name='search_vector'") == '0'
    assert app.sql("SELECT count(*) FROM pages WHERE slug='about'") == '1'
    cli('up')
    assert app.sql("SELECT to_regclass('pages_search_idx') IS NOT NULL") == 't'
    cli('down','7')
    assert app.sql("SELECT count(*) FROM information_schema.columns WHERE table_name='pages' AND column_name='dock_icon'") == '0'
    cli('up')
    # A previous binary may keep inserting legacy parent_id records after an expand.
    cli('down','2')
    def legacy(label, status, parent=None):
        parent_id = f"'{parent}'" if parent else "NULL"
        return app.sql(f"""INSERT INTO comments(id,post_id,parent_id,guest_name,body_md,status)
            SELECT gen_random_uuid(),id,{parent_id},'legacy','{label}','{status}' FROM posts LIMIT 1
            RETURNING id""").splitlines()[0]
    root = legacy('root **plain**', 'approved')
    hidden = legacy('hidden', 'spam', root)
    child = legacy('hidden child', 'approved', hidden)
    cli('up')
    assert app.sql(f"SELECT count(*) FROM comments WHERE thread_id='{root}' AND body_format='plain' AND email_verified_at IS NULL AND site_role IS NULL") == '3'
    assert app.sql(f"SELECT status FROM comments WHERE id='{child}'") == 'pending'
    assert app.sql(f"SELECT count(*) FROM comment_quotes WHERE (comment_id,target_id) IN (('{hidden}'::uuid,'{root}'::uuid),('{child}'::uuid,'{hidden}'::uuid))") == '2'
    during_rollback = legacy('old client', 'pending', child)
    assert app.sql(f"SELECT count(*) FROM comments c JOIN comment_quotes q ON q.comment_id=c.id WHERE c.id='{during_rollback}' AND c.thread_id='{root}' AND q.target_id='{child}'") == '1'
    print('PASS 旧评论树回填、纯文本、隐藏后代转待审和旧二进制兼容写入')
    cli('fresh')
    assert cli('status').count('Applied')==14
    print('PASS 14 条迁移 Applied；旧修订裁剪、媒体清单与页面索引迁移、down all → up、down 6 → up、fresh，27 张表重建成功')
