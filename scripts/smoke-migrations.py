#!/usr/bin/env python3
"""隔离数据库验证所有新增迁移的逆序、重放与空库 fresh。"""
import subprocess
from smoke_support import App, ROOT, migration_count, schema_table_count
from comment_fixtures import reader_session
with App() as app:
    # 停 API，避免在刻意移除 schema 时后台连接重载制造噪声。
    app.processes[0].terminate(); app.processes[0].wait(timeout=15)
    def cli(*args):
        return subprocess.check_output([str(ROOT/'target/debug/sloray'),'migrate',*args],env=app.env,text=True)
    def down_to(version):
        cli('down', str(cli('status').count('Applied') - version))
    status=cli('status')
    assert status.count('Applied')==migration_count(),status
    down_to(0)
    assert app.sql("SELECT count(*) FROM pg_tables WHERE schemaname='public'")=='1'
    cli('up')
    assert app.sql("SELECT count(*) FROM pg_tables WHERE schemaname='public'")==str(schema_table_count())
    assert app.sql("SELECT column_default FROM information_schema.columns WHERE table_name='pages' AND column_name='dock_icon'") == "'article'::text"
    assert app.sql("SELECT count(*) FROM information_schema.columns WHERE column_name IN ('editor_note','mobile_dock')") == '4'
    # Existing data before retention, with identical timestamps in each article.
    down_to(8)
    app.sql("INSERT INTO users(id,email,password_hash,display_name,role) VALUES('00000000-0000-0000-0002-000000000001','migration@example.com','test-only','迁移测试','admin')")
    app.sql("INSERT INTO posts(id,slug,title,body_md,status,author_id) SELECT ('00000000-0000-0000-0000-'||lpad(n::text,12,'0'))::uuid,'migration-revisions-'||n,'测试','当前','draft',users.id FROM users CROSS JOIN generate_series(1,2) n LIMIT 2")
    app.sql("INSERT INTO post_revisions(id,post_id,title,body_md,created_at) SELECT ('00000000-0000-0000-0001-'||lpad((p.n*10+r.n)::text,12,'0'))::uuid,('00000000-0000-0000-0000-'||lpad(p.n::text,12,'0'))::uuid,'测试',r.n::text,'2026-10-01' FROM generate_series(1,2) p(n) CROSS JOIN generate_series(1,9) r(n)")
    cli('up')
    assert app.sql("SELECT count(*) FROM post_revisions") == '10'
    assert app.sql("SELECT string_agg(body_md,',' ORDER BY id DESC) FROM post_revisions WHERE post_id='00000000-0000-0000-0000-000000000001'") == '9,8,7,6,5'
    down_to(8)
    assert app.sql("SELECT count(*) FROM post_revisions") == '10', 'down cannot recreate pruned history'
    cli('up')
    assert app.sql("SELECT count(*) FROM post_revisions") == '10'
    down_to(11)
    assert app.sql("SELECT to_regclass('media_upload_manifests') IS NULL") == 't'
    cli('down','1')
    assert app.sql("SELECT count(*) FROM information_schema.columns WHERE table_name='pages' AND column_name='search_vector'") == '0'
    assert app.sql("SELECT count(*) FROM pages WHERE slug='about'") == '1'
    cli('up')
    assert app.sql("SELECT to_regclass('pages_search_idx') IS NOT NULL") == 't'
    down_to(7)
    assert app.sql("SELECT count(*) FROM information_schema.columns WHERE table_name='pages' AND column_name='dock_icon'") == '0'
    cli('up')
    # A previous binary may keep inserting legacy parent_id records after an expand.
    down_to(12)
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
    down_to(14)
    reader_session(app)
    qq = legacy('old QQ', 'approved')
    site = legacy('old account', 'approved')
    reader = legacy('old OAuth reader', 'pending')
    unknown = legacy('old guest without address', 'approved')
    app.sql(f"""UPDATE comments SET qq_number='10000',guest_email_hash=sha256('10000@qq.com'::bytea) WHERE id='{qq}';
        UPDATE comments c SET user_id=u.id,site_role='admin',guest_email_hash=sha256(convert_to(u.email,'UTF8')),
            avatar_bytes=decode('52494646','hex') FROM users u WHERE c.id='{site}' AND u.email='migration@example.com';
        UPDATE comments SET github_id=11,email_verified_at=now(),guest_email_hash=sha256('reader@example.com'::bytea) WHERE id='{reader}';
        UPDATE comments SET guest_email_hash=sha256('unavailable@example.com'::bytea) WHERE id='{unknown}'""")
    cli('up')
    for cid, address in ((qq,'10000@qq.com'),(site,'migration@example.com'),(reader,'reader@example.com')):
        assert app.sql(f"SELECT encode(cravatar_hash,'hex')=md5('{address}') FROM comments WHERE id='{cid}'")=='t'
    assert app.sql(f"SELECT cravatar_hash IS NULL FROM comments WHERE id='{unknown}'")=='t'
    assert app.sql(f"SELECT encode(avatar_bytes,'hex') FROM comments WHERE id='{site}'")=='52494646'
    assert app.sql(f"SELECT string_agg(payload->>'id',',') FROM outbox WHERE topic='comment.avatar' AND payload->>'id' IN ('{site}','{reader}','{qq}','{unknown}')")==qq
    print('PASS 旧评论按原邮箱摘要回填 Cravatar，仅为缺头像的已公开评论补发任务')
    down_to(16)
    before = legacy('before website migration', 'pending')
    cli('up')
    after = legacy('old writer after migration', 'approved')
    assert app.sql(f"SELECT count(*) FROM comments WHERE id IN ('{before}','{after}') AND personal_website_url IS NULL") == '2'
    print('PASS 个人网站 expand 迁移保留历史评论，旧写入无需新列')
    down_to(17)
    app.sql("INSERT INTO tags(id,slug,name) VALUES(gen_random_uuid(),'existing-tag','existing-tag')")
    cli('up')
    app.sql("INSERT INTO tags(id,slug,name) VALUES(gen_random_uuid(),'legacy-insert','legacy-insert')")
    assert app.sql("SELECT count(*) FROM tags t JOIN tag_links l ON l.tag_id=t.id AND l.slug=t.slug WHERE t.link_slug IS NULL AND t.slug IN ('existing-tag','legacy-insert')") == '2'
    print('PASS 迁移登记已有标签路径，并兼容旧版文章的标签写入')
    down_to(19)
    cli('up')
    defaults = "source_kind='original' AND license_code='by-nc-sa' AND license_version='4.0'"
    assert app.sql(f"SELECT bool_and({defaults}) FROM posts") == 't'
    app.sql("INSERT INTO posts(id,slug,title,body_md,status,author_id) SELECT gen_random_uuid(),'legacy-post','旧写入','正文','draft',id FROM users LIMIT 1")
    assert app.sql(f"SELECT {defaults} FROM posts WHERE slug='legacy-post'") == 't'
    print('PASS 协议与来源 expand 迁移为历史文章和旧版写入返回相同默认值')
    down_to(20)
    app.sql("INSERT INTO pages(id,slug,title,body_md,status) VALUES(gen_random_uuid(),'friends','原来的页面','原来的正文','published')")
    app.sql("UPDATE pages SET dock_icon='palette' WHERE slug='about'")
    cli('up')
    assert app.sql("SELECT body_md FROM pages WHERE slug='friends'") == '原来的正文'
    assert app.sql("SELECT dock_icon FROM pages WHERE slug='about'") == 'palette'
    assert app.sql("SELECT coalesce(display_dock_icon,dock_icon) FROM pages WHERE slug='friends-2' AND status='published' AND show_in_nav") == 'groups'
    assert app.sql("SELECT dock_icon FROM pages WHERE slug='friends-2'") == 'person'
    print('PASS 存量 /friends、自选关于图标和旧页面原文保留，默认友链使用空闲地址')
    down_to(23)
    app.sql("""UPDATE users SET created_at='2026-01-02' WHERE email='migration@example.com';
        INSERT INTO users(id,created_at,email,password_hash,display_name,role) VALUES
        ('00000000-0000-0000-0000-000000000002','2026-01-01','former@example.com','old','旧作者','author'),
        ('00000000-0000-0000-0000-000000000009','2026-01-02','owner@example.com','old','共同管理员','admin')""")
    cli('up')
    assert app.sql('SELECT user_id FROM site_account') == '00000000-0000-0000-0000-000000000009'
    assert app.sql('SELECT count(*) FROM users') == '3'
    assert app.sql("SELECT count(*)>0 FROM posts JOIN users ON users.id=posts.author_id WHERE users.email='migration@example.com'") == 't'
    print('PASS 多账号旧库按管理员创建时间和 ID 绑定站长，保留历史账号与文章署名')
    cli('fresh')
    assert cli('status').count('Applied')==migration_count()
    print(f'PASS {migration_count()} 条迁移 Applied；旧修订裁剪、媒体清单与页面索引迁移、down all → up、回到第八版 → up、fresh，{schema_table_count()} 张表重建成功')
