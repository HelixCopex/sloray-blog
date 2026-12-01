#!/usr/bin/env python3
"""对真实应用数据库执行逻辑备份并恢复到另一个空库，核对权威记录。"""
import subprocess
import urllib.parse
import uuid
from smoke_support import App, ROOT

with App() as app:
    assert app.json('/api/v1/admin/posts','POST',{'slug':'backup','title':'恢复验证','body_md':'权威原文','status':'published','tags':['备份']})[0]==201
    tag = app.json('/api/v1/tags')[2][0]
    assert app.json(f"/api/v1/admin/tags/{tag['id']}", 'PUT', {'slug': 'backup-tag', 'previous_slug': tag['slug']})[0] == 200
    package = app.json('/api/v1/theme', cookie=False)[2]['package']
    package['css'] = '.hero { padding: 2rem; }'
    package['footer_links'] = [{'label':'关于','url':'/about'}, {'label':'订阅','url':'/rss.xml'}]
    theme = app.json('/api/v1/admin/themes', 'POST', {'package': package})[2]
    assert app.json('/api/v1/admin/themes/active', 'PUT', {'theme_id': theme['id'], 'theme_version': theme['version'], 'version': 1})[0] == 200
    friend = app.json('/api/v1/pages/friends')[2]
    assert app.json('/api/v1/pages/friends/friend-requests','POST',{'name':'还原验证','url':'https://backup.example/','description':''})[0] == 201
    assert app.json(f"/api/v1/admin/pages/{friend['id']}",'PUT',friend | {'summary':'页面修订也参与备份'})[0] == 200
    directory=app.root/'backups'
    env=app.env|{'SLORAY_DATABASE_URL':app.url,'BACKUP_DIR':str(directory),'RETAIN_DAYS':'14'}
    subprocess.check_call([str(ROOT/'deploy/scripts/backup-postgres.sh')],env=env)
    dump=next(directory.glob('*.dump'))
    assert dump.stat().st_mode & 0o777==0o600
    assert directory.stat().st_mode & 0o777==0o700
    subprocess.check_call(['sha256sum','--check',dump.name+'.sha256'],cwd=directory,stdout=subprocess.DEVNULL)
    name='sloray_restore_'+uuid.uuid4().hex
    url=urllib.parse.urlunsplit(urllib.parse.urlsplit(app.base)._replace(path='/'+name))
    app.sql(f'CREATE DATABASE "{name}" TEMPLATE template0 ENCODING \'UTF8\'',app.base)
    try:
        subprocess.check_call(['pg_restore','--exit-on-error','--no-owner','--no-privileges','--dbname',url,str(dump)],stdout=subprocess.DEVNULL)
        for table in ['users','sessions','posts','post_revisions','tags','tag_links','post_tags','comments','comment_quotes','comment_readers','comment_oauth_flows','comment_challenges','comment_tickets','comment_moderation_policy','media','post_view_daily','post_stats','likes','outbox','request_limits','privacy_secrets','search_settings','media_uploads','media_upload_manifests','pages','page_revisions','friend_requests','themes','theme_settings','site_account','site_identity','seaql_migrations']:
            sql=f'SELECT coalesce(jsonb_agg(row_to_json(t) ORDER BY row_to_json(t)::text)::text,\'[]\') FROM "{table}" t'
            assert app.sql(sql)==app.sql(sql,url),table
        print('PASS 0600 逻辑备份、SHA-256 校验、空库完整恢复，32 张表内容与迁移记录逐表一致')
    finally:
        app.sql(f'DROP DATABASE "{name}" WITH (FORCE)',app.base)
