#!/usr/bin/env python3
"""真实评论入口的规则版本、权限、判定边界和人工覆盖。"""
from smoke_support import App
from comment_fixtures import reader_session, submit, visitor_ticket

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
    def post(body, *, reader=None, nickname='读者', **extra):
        app.sql("DELETE FROM request_limits WHERE scope='comments'")
        identity = {'verified_email':'reader@example.com'} if reader else {
            'guest_name':nickname, 'guest_email':'reader@example.com','captcha_token':visitor_ticket(app)}
        return submit(app, 'review', identity | {'body_md':body} | extra, reader)
    def latest(status):
        page = app.json(queue+'?status='+status)[2]
        comment = page['items'][0]
        return comment['id'], page['context'][comment['id']]
    reader = reader_session(app)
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
                                ('引用',{'quote_ids':[cid]},'quotes')]:
        assert post(body,reader=reader,**extra)[0] == 202
        assert latest('pending')[1]['submission_reason'] == reason
    assert post('访客')[0] == 202 and latest('pending')[1]['submission_reason'] == 'identity'
    status, _, policy = save(allow_guests=True,max_urls=1,max_quotes=1)
    assert status == 200
    assert post('Hi',nickname='广告')[0] == 202 and latest('pending')[1]['submission_reason'] == 'term'
    assert post('HTTP://x', quote_ids=[cid,cid])[0] == 201
    assert submit(app,'review',{'body_md':'未验证','guest_email':'a@b.com','guest_name':'访客'})[0] == 422
    assert app.json(queue+'/'+cid,'PUT',{'status':'spam','expected_status':'approved'})[0] == 204
    assert app.json(queue+'/'+cid,'PUT',{'status':'pending','expected_status':'approved'})[0] == 409
    assert latest('spam')[1]['submission_reason']=='auto_approved'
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
