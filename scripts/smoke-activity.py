#!/usr/bin/env python3
"""真实 Postgres 验证审核、限流、并发计数和重复执行 worker。"""
import concurrent.futures
import json
import subprocess
from smoke_support import App, ROOT
from comment_fixtures import digest, reader_session, submit, visitor_ticket

with App() as app:
    article = {"slug":"activity","title":"活动测试","body_md":"正文","status":"published"}
    status, _, post = app.json("/api/v1/admin/posts","POST",article)
    assert status==201, (status,post)
    pid=post["id"]
    comment={"guest_name":"读者","body_md":"<script>不能执行</script>","parent_id":None}
    assert app.json("/api/v1/posts/activity/comments","POST",comment,csrf=False)[0]==403
    assert app.json("/api/v1/posts/activity/comments","POST",comment|{"website":"spam"})[0]==202
    assert app.json("/api/v1/admin/comments")[2]["items"]==[]
    comment["guest_email"]="reader@example.com"
    ticket=visitor_ticket(app)
    assert submit(app,"activity",comment|{"captcha_token":ticket})[0]==202
    assert app.json("/api/v1/posts/activity/comments",cookie=False)[2]["items"]==[]
    queued=app.json("/api/v1/admin/comments")[2]["items"]
    cid=queued[0]["id"]
    assert app.sql(f"SELECT encode(cravatar_hash,'hex')=md5('reader@example.com') FROM comments WHERE id='{cid}'")=='t'
    assert app.json(f"/api/v1/admin/comments/{cid}","PUT",{"status":"approved"})[0]==204
    first=app.json("/api/v1/posts/activity/comments",cookie=False)[2]["items"][0]
    assert first["site_role"] is None and first["thread_id"]==cid and not first["email_verified"]
    assert first["personal_website_url"] is None
    assert submit(app,"activity",comment|{"captcha_token":ticket})[0]==422
    reader=reader_session(app)
    reply=comment|{"quote_ids":[cid],"thread_id":cid,"verified_email":"reader@example.com"}
    assert submit(app,"activity",reply,reader)[0]==202
    assert submit(app,"activity",reply,reader)[0]==429
    app.sql("DELETE FROM request_limits WHERE scope='comments'")
    assert submit(app,"activity",reply|{"verified_email":"another@example.com"},reader)[0]==403
    queued=app.json("/api/v1/admin/comments")[2]["items"]
    rid=queued[0]["id"]
    assert app.sql(f"SELECT encode(cravatar_hash,'hex')=md5('reader@example.com') FROM comments WHERE id='{rid}'")=='t'
    assert queued[0]["site_role"] is None and queued[0]["email_verified"] and queued[0]["author_name"]=="reader"
    assert app.json(f"/api/v1/admin/comments/{rid}","PUT",{"status":"approved"})[0]==204
    thread=app.json(f"/api/v1/posts/activity/comments?thread={cid}")[2]["items"]
    assert [c["id"] for c in thread]==[cid,rid] and thread[1]["quotes"][0]["target_id"]==cid
    assert app.json(f"/api/v1/admin/comments/{cid}","PUT",{"status":"spam"})[0]==204
    public=app.json(f"/api/v1/posts/activity/comments?thread={cid}&focus={rid}")[2]["items"]
    assert [c["id"] for c in public]==[rid] and all(v is None for v in public[0]["quotes"][0].values())
    assert app.json("/api/v1/admin/posts","POST",article|{"slug":"other-discussion"})[0] == 201
    def seed(slug):
        return app.sql(f"""INSERT INTO comments(id,post_id,guest_name,body_md,status)
            SELECT gen_random_uuid(),id,'访客','另一个话题','approved' FROM posts
            WHERE slug='{slug}' RETURNING id""").splitlines()[0]
    other = seed("other-discussion")
    second_thread = seed("activity")
    app.sql("DELETE FROM request_limits WHERE scope='comments'")
    assert submit(app,"activity",reply|{"quote_ids":[other]},reader)[0] == 422
    assert submit(app,"activity",reply|{"quote_ids":[rid,second_thread]},reader)[0] == 202
    multi = app.json("/api/v1/admin/comments")[2]["items"][0]
    assert multi["thread_id"] == cid
    assert [q["target_id"] for q in multi["quotes"]] == [rid,second_thread]
    assert app.json(f"/api/v1/admin/comments/{multi['id']}","PUT",{"status":"approved"})[0] == 204
    assert len(app.json(f"/api/v1/posts/activity/comments?thread={second_thread}")[2]["items"]) == 1
    app.sql(f"UPDATE comments SET avatar_bytes=decode('52494646','hex') WHERE id='{multi['id']}'")
    assert app.request(f"/api/v1/comments/{multi['id']}/avatar")[0] == 200
    assert app.json(f"/api/v1/admin/comments/{multi['id']}","PUT",{"status":"spam"})[0] == 204
    assert app.request(f"/api/v1/comments/{multi['id']}/avatar")[0] == 404
    # Site session takes precedence over reader cookies and submitted identity fields.
    app.sql("DELETE FROM request_limits WHERE scope='comments'")
    who = app.json('/api/v1/comment-auth/session')[2]['site_account']
    assert who['email']=='admin@example.com' and who['role']=='admin'
    assert app.json('/api/v1/comment-auth/session', cookie=False)[2]['site_account'] is None
    path = '/api/v1/posts/activity/comments'
    staff_body = {'as_site_account':True, 'body_md':'站长直接发布', 'guest_name':'错误昵称',
                  'guest_email':'123@qq.com', 'verified_email':'reader@example.com'}
    assert submit(app, 'activity', staff_body, reader)[0] == 401
    for role in ('admin','author'):
        app.sql(f"UPDATE users SET role='{role}' WHERE id='{who['id']}'")
        status, _, result = app.request(path, 'POST', staff_body, cookie=app.cookie+'; sloray_reader='+reader, csrf=app.csrf)
        assert status == 201
        published = json.loads(result)
        public = app.json(path+'?thread='+published['thread_id'],cookie=False)[2]['items'][0]
        assert public['site_role'] == role and public['author_name']==who['display_name'] and not public['email_verified']
        cid = published['id']
        assert app.sql(f"SELECT encode(cravatar_hash,'hex')=md5('admin@example.com') FROM comments WHERE id='{cid}'")=='t'
        assert app.sql(f"SELECT encode(guest_email_hash,'hex') FROM comments WHERE id='{cid}'") == digest(who['email'])
        assert app.sql(f"SELECT count(*) FROM outbox WHERE topic='comment.avatar' AND payload->>'id'='{cid}'") == '1'
    app.sql(f"UPDATE users SET role='admin' WHERE id='{who['id']}'")
    assert app.json(path+'?thread='+published['thread_id'],cookie=False)[2]['items'][0]['site_role']=='author'
    print("PASS 本站两种角色直接发布、角色快照、账号昵称和邮箱、头像任务及失效会话")
    # Keep this DB/worker test independent of public avatar providers.
    app.sql("UPDATE outbox SET processed_at=now() WHERE topic='comment.avatar'")
    print("PASS 评论先审后发、访客单次核销、同邮箱绿勾隔离、引用撤审、CSRF 和共享限流")
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        results=list(pool.map(lambda _:app.json(f"/api/v1/posts/{pid}/view","POST",{})[0],range(24)))
    assert results==[204]*24,results
    assert app.json(f"/api/v1/posts/{pid}/stats")[2]["view_count"]==1
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        results=list(pool.map(lambda _:app.json(f"/api/v1/posts/{pid}/like","PUT",{})[0],range(12)))
    assert results==[204]*12,results
    assert app.json(f"/api/v1/posts/{pid}/stats")[2]=={"view_count":1,"like_count":1,"liked":True}
    for _ in range(2):
        assert app.json(f"/api/v1/posts/{pid}/like","DELETE",{})[0]==204
    assert app.json(f"/api/v1/posts/{pid}/stats")[2]["like_count"]==0
    app.sql("UPDATE post_stats SET view_count=999,like_count=999")
    output=subprocess.check_output([str(ROOT/"target/debug/sloray"),"rebuild-stats"],env=app.env,text=True)
    assert "2" in output and app.json(f"/api/v1/posts/{pid}/stats")[2]["view_count"]==1
    print("PASS 24 次并发浏览仅计一次，重复点赞/取消幂等，计数可从权威记录重建")
    app.sql("UPDATE posts SET status='scheduled',published_at=now()-interval '1 second' WHERE slug='activity'")
    assert app.json("/api/v1/posts/activity",cookie=False)[0]==404
    assert app.json("/api/v1/posts/activity/comments",cookie=False)[0]==404
    with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
        list(pool.map(lambda _:subprocess.check_call([str(ROOT/"target/debug/sloray"),"worker","--once"],env=app.env),range(2)))
    assert app.json("/api/v1/posts/activity",cookie=False)[2]["version"]==2
    assert app.request("/login",form={"email":"admin@example.com","password":"a-test-only-password"})[0]==403
    print("PASS 两个 worker 只发布一次；HTML 登录缺少 CSRF 被拒绝")
