#!/usr/bin/env python3
"""真实评论入口的规则版本、权限、判定边界和人工覆盖。"""
import argparse
from pathlib import Path
from smoke_support import App, port
from comment_fixtures import reader_session, submit, visitor_ticket

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--previous-binary', type=Path, help='验证不支持个人网站的上一版可执行文件')
args = parser.parse_args()

with App() as app:
    path = '/api/v1/admin/comments/policy'
    queue = '/api/v1/admin/comments'
    public = '/api/v1/posts/review/comments'
    assert app.json('/api/v1/admin/posts','POST', dict(slug='review',title='审核测试',body_md='正文',status='published'))[0] == 201
    policy = app.json(path)[2]
    assert policy['enabled'] is False and policy['version'] == 1
    assert app.json(path, cookie=False)[0] == 401
    assert app.json(path,'PUT',policy,csrf=False)[0] == 403
    def save(**changes):
        return app.json(path,'PUT',policy | changes)
    def post(body, *, reader=None, nickname='读者', wrapped=False, **extra):
        app.sql("DELETE FROM request_limits WHERE scope='comments'")
        identity = {'verified_email':'reader@example.com'} if reader else {
            'guest_name':nickname, 'guest_email':'reader@example.com','captcha_token':visitor_ticket(app)}
        comment = identity | {'body_md':body} | extra
        return submit(app, 'review', {'comment':comment} if wrapped else comment, reader)
    def latest(status):
        page = app.json(queue+'?status='+status)[2]
        comment = page['items'][0]
        return comment['id'], page['context'][comment['id']]
    reader = reader_session(app)
    trapped = {'comment': {'body_md':'已填写蜜罐', 'website':'spam', 'personal_website_url':'https://reader.example'}}
    assert app.json(public, 'POST', trapped, csrf=False)[0] == 403
    assert app.json(public, 'POST', trapped)[0] == 202
    assert app.sql('SELECT count(*) FROM comments') == '0'
    assert post('旧评论',reader=reader)[0] == 202
    old, detail = latest('pending')
    assert detail['submission_reason'] == 'manual' and detail['policy_version'] == 1
    for invalid in [{'max_chars':0}, {'max_urls':101}, {'max_quotes':-1}, {'hold_terms':['x'*65]},
                    {'enabled':True, 'allow_readers':False, 'allow_guests':False}]:
        assert save(**invalid)[0] == 422
    status, _, policy = save(enabled=True, max_chars=12, max_urls=0, max_quotes=0, hold_terms=[' 广告 ', 'SALE'])
    assert status == 200 and policy['hold_terms'] == ['广告','SALE'] and policy['version'] == 2
    assert save(version=1)[0] == 409
    assert latest('pending')[0] == old
    status, published = post('界'*12,reader=reader)
    assert status == 201
    cid = published['id']
    assert latest('approved')[1]['submission_reason'] == 'auto_approved'
    assert app.sql(f"SELECT count(*) FROM outbox WHERE topic='comment.avatar' AND payload->>'id'='{cid}'") == '1'
    for body, extra, reason in [('界'*13, {}, 'length'), ('HtTpS://x',{},'urls'), ('这是SaLe',{},'term'),
                                ('引用',{'quote_ids':[cid]},'quotes'),
                                ('我的主页', {'personal_website_url':'https://reader.example/'}, 'urls')]:
        assert post(body,reader=reader,**extra)[0] == 202
        assert latest('pending')[1]['submission_reason'] == reason
    assert post('访客')[0] == 202 and latest('pending')[1]['submission_reason'] == 'identity'
    status, _, policy = save(allow_guests=True,max_urls=1,max_quotes=1)
    assert status == 200
    app.sql("DELETE FROM request_limits WHERE scope='comments'")
    guest = {'guest_name':'读者', 'guest_email':'reader@example.com', 'body_md':'验证重试',
             'captcha_token':visitor_ticket(app)}
    assert submit(app, 'review', {'comment':guest | {'personal_website_url':'not-an-address'}})[0] == 422
    assert submit(app, 'review', {'comment':guest | {'personal_website_url':'https://reader.example/'}})[0] == 201
    assert post('Hi',nickname='广告')[0] == 202 and latest('pending')[1]['submission_reason'] == 'term'
    assert post('HTTP://x', quote_ids=[cid,cid])[0] == 201
    for address in ('//missing-scheme.example', 'http:missing-slashes.example', 'http:example.com/?next=https://reader.example',
                    'https:///missing-authority.example', 'javascript:void(0)', 'https://user:secret@example.com',
                    'https://read\ner.example', 'https://reader.example/' + 'x' * 2048,
                    'https://reader.example/' + '页' * 500):
        assert post('无效地址', reader=reader, personal_website_url=address)[0] == 422
    for identity in (reader, None):
        raw = ' HTTPS://Reader.Example:443/about?q=1#me '
        status, created = post('我的主页', reader=identity, wrapped=bool(identity), personal_website_url=raw)
        assert status == 201
        items = app.json(public, cookie=False)[2]['items']
        published = next(c for c in items if c['id'] == created['id'])
        assert published['personal_website_url'] == 'https://reader.example/about?q=1#me'
        assert published['email_verified'] == bool(identity)
    status, created = post('没有主页', reader=reader, personal_website_url='   ')
    assert status == 201 and app.json(public, cookie=False)[2]['items'][0]['personal_website_url'] is None
    assert app.json(public, 'POST', {'body_md':'账号评论', 'personal_website_url':'https://unused.example'})[0] == 201
    assert app.json(public, cookie=False)[2]['items'][0]['personal_website_url'] is None
    assert post('HTTP://x', wrapped=True, personal_website_url='https://queue.example')[0] == 202
    held_id, held_context = latest('pending')
    held = app.json(queue+'?status=pending')[2]['items'][0]
    assert held['personal_website_url'] == 'https://queue.example/' and held_context['submission_reason'] == 'urls'
    assert held_id not in {c['id'] for c in app.json(public, cookie=False)[2]['items']}
    assert app.json(queue+'/'+held_id, 'PUT', {'status':'approved'})[0] == 204
    visible = next(c for c in app.json(public, cookie=False)[2]['items'] if c['id'] == held_id)
    assert visible['personal_website_url'] == 'https://queue.example/'
    assert app.json(queue+'/'+held_id, 'PUT', {'status':'spam'})[0] == 204
    assert held_id not in {c['id'] for c in app.json(public, cookie=False)[2]['items']}
    print('PASS 两类外部身份网站规范化、本站账号忽略、网址上限和审核可见性')
    assert submit(app,'review',{'body_md':'未验证','guest_email':'a@b.com','guest_name':'访客'})[0] == 422
    assert app.json(queue+'/'+cid,'PUT',{'status':'spam','expected_status':'approved'})[0] == 204
    assert app.json(queue+'/'+cid,'PUT',{'status':'pending','expected_status':'approved'})[0] == 409
    assert app.json(queue+'?status=spam')[2]['context'][cid]['submission_reason']=='auto_approved'
    page = app.json(public,cookie=False)[2]
    assert 'context' not in page and not any('submission_reason' in c for c in page['items'])
    assert not any(c['id'] == cid for c in page['items'])
    assert save(enabled=False)[0] == 200 and post('人工',reader=reader)[0] == 202
    app.sql("UPDATE users SET role='author'")
    assert app.json(path)[0] == 403 and save()[0] == 403
    assert app.json(queue)[0] == 200
    app.sql("INSERT INTO users(id,email,password_hash,display_name,role) VALUES(gen_random_uuid(),'other@example.com','x','其他作者','author'); UPDATE posts SET author_id=(SELECT id FROM users WHERE email='other@example.com')")
    assert app.json(queue)[2]['items'] == [] and app.json(queue)[2]['context'] == {}
    assert app.json(queue+'/'+cid,'PUT',{'status':'approved','expected_status':'spam'})[0] == 404
    print('PASS 默认留审、身份与内容边界、规则即时生效、旧状态保留、公开与审核数据隔离')
    print('PASS 站长权限、作者范围、CSRF、并发版本、人工覆盖与头像任务')
    if args.previous_binary:
        current_port = app.api_port
        app.api_port = port()
        app.spawn([str(args.previous_binary.resolve()), 'serve', '--bind', f'127.0.0.1:{app.api_port}'], app.env)
        app.wait(lambda: app.request('/readyz')[0] == 200)
        old_schema = app.json('/api/v1/openapi.json')[2]['components']['schemas']['WriteComment']
        assert 'personal_website_url' not in old_schema['properties']
        before = int(app.sql('SELECT count(*) FROM comments'))
        assert post('回滚测试', reader=reader, wrapped=True, personal_website_url='https://reader.example')[0] == 422
        assert int(app.sql('SELECT count(*) FROM comments')) == before
        assert post('旧客户端', reader=reader)[0] == 202
        assert int(app.sql('SELECT count(*) FROM comments')) == before + 1
        app.api_port = current_port
        assert app.sql("SELECT personal_website_url IS NULL FROM comments WHERE body_md='旧客户端'") == 't'
        print('PASS 真实旧 API 拒绝网站外层（422，新增 0 行），裸请求 202 且网址为空')
