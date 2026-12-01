#!/usr/bin/env python3
"""Exercise owner authentication, avatar preferences and credential rotation in an isolated DB."""
import concurrent.futures
import hashlib
import json
import subprocess

from smoke_support import App, ROOT

AVATAR = "/api/v1/admin/account/avatar"
PASSWORD = "/api/v1/admin/account/password"
OLD = "a-test-only-password"


def login(app, password, email="admin@example.com"):
    return app.request("/login", cookie=app.cookie,
                       form={"email": email, "password": password, "csrf_token": app.csrf})


def avatar_checks(app):
    assert app.json(AVATAR, cookie=False)[0] == 401
    default = {"source": "auto", "identifier": "", "has_avatar": False}
    assert app.json(AVATAR)[2] == default
    initials = {"source": "initials", "identifier": ""}
    assert app.json(AVATAR, "PUT", initials, csrf=False)[0] == 403
    for source, handle in (("github", "name?x"), ("qq", "@qq.com"), ("cravatar", "not an email")):
        assert app.json(AVATAR, "PUT", {"source": source, "identifier": handle})[0] == 422
    assert app.json(AVATAR)[2] == default
    assert app.json(AVATAR, "PUT", initials)[2] == initials | {"has_avatar": False}

    article = {"slug": "avatar", "title": "头像", "body_md": "测试", "status": "published"}
    assert app.json("/api/v1/admin/posts", "POST", article)[0] == 201
    discussion = "/api/v1/posts/avatar/comments"
    status, _, comment = app.json(discussion, "POST", {"as_site_account": True, "body_md": "站长发言"})
    assert status == 201
    cid = comment["id"]
    image = f"/api/v1/comments/{cid}/avatar"
    subprocess.run([str(ROOT / "target/debug/sloray"), "worker", "--once"], env=app.env,
                   check=True, capture_output=True)
    assert app.sql(f"SELECT processed_at IS NOT NULL AND attempts=0 FROM outbox WHERE topic='comment.avatar' AND payload->>'id'='{cid}'") == "t"
    assert app.json(discussion)[2]["items"][0]["has_avatar"] is False
    assert app.request(image)[0] == 404
    # Returning to auto resumes any per-comment downloads skipped while a choice was active.
    assert app.json(AVATAR, "PUT", {"source": "auto", "identifier": ""})[2] == default
    assert app.sql(f"SELECT count(*) FROM outbox WHERE topic='comment.avatar' AND payload->>'id'='{cid}' AND processed_at IS NULL") == "1"

    # Provider networking and decoding have their own local-HTTP fixture in sloray-media.
    # Distinct bytes here distinguish a saved owner thumbnail from the older comment cache.
    app.sql(f"UPDATE comments SET avatar_bytes=decode('cafe','hex') WHERE id='{cid}'")
    assert app.json(AVATAR)[2]["has_avatar"]
    assert app.request(image)[2] == bytes.fromhex("cafe")
    app.sql("UPDATE site_account SET avatar_source='github', avatar_identifier='example', avatar_webp=decode('beef','hex')")
    assert app.request(AVATAR + "/image")[0] == 401
    assert app.request(AVATAR + "/image", cookie=app.cookie)[2] == bytes.fromhex("beef")
    assert app.request(image)[2] == bytes.fromhex("beef")
    app.json(AVATAR, "PUT", initials)
    assert not app.json(discussion)[2]["items"][0]["has_avatar"]
    assert app.request(image)[0] == 404
    print("PASS 头像输入与 CSRF、站长评论实时切源、首字跳过下载、恢复自动来源重新排队")


def historical_accounts(app):
    for role in ("admin", "author"):
        email = f"retired-{role}@example.com"
        token = f"historic-{role}"
        digest = hashlib.sha256(token.encode()).hexdigest()
        app.sql(f"""WITH old AS (
                INSERT INTO users(id,email,password_hash,display_name,role)
                SELECT gen_random_uuid(),'{email}',password_hash,'旧账号','{role}'
                FROM users WHERE email='admin@example.com' RETURNING id)
            INSERT INTO sessions(id,token_hash,user_id,expires_at)
            SELECT gen_random_uuid(),decode('{digest}','hex'),id,now()+interval '1 day' FROM old""")
        assert login(app, OLD, email)[0] == 401
        cookie = f"sloray_session={token}"
        assert app.request(AVATAR, cookie=cookie)[0] == 401
        assert json.loads(app.request("/api/v1/auth/session", cookie=cookie)[2])["user"] is None
    assert len(app.json("/api/v1/admin/users")[2]) == 1
    assert app.json("/api/v1/admin/users", "POST", {})[0] == 409
    assert app.sql("SELECT count(*) FROM users") == "3"
    print("PASS 单站长登录、历史管理员及作者会话失效、保留原记录、拒绝增设账号")


def password_checks(app):
    new = "a-new-test-password"
    payload = {"current_password": OLD, "new_password": new}
    assert app.json(PASSWORD, "PUT", payload, cookie=False)[0] == 401
    assert app.json(PASSWORD, "PUT", payload, csrf=False)[0] == 403
    for invalid in ({"current_password": "mismatch"}, {"new_password": "short"}, {"new_password": OLD}):
        assert app.json(PASSWORD, "PUT", payload | invalid)[0] == 422
    status, headers, _ = login(app, OLD)
    assert status == 303
    other_cookie = headers["set-cookie"].split(";", 1)[0]

    # Hold the owner row until both rotations are waiting and the login has already
    # verified the old hash. Its final credential check must see the winning update.
    waiting = """SELECT count(*) FROM pg_stat_activity WHERE datname=current_database()
                 AND application_name='sloray' AND wait_event_type='Lock'"""
    choices = [new, new + "-other"]
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        with subprocess.Popen(["psql", "--dbname", app.url, "-XAtq", "-v", "ON_ERROR_STOP=1"],
                              text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as lock:
            lock.stdin.write("BEGIN; SELECT 1 FROM users WHERE email='admin@example.com' FOR UPDATE;\n")
            lock.stdin.flush()
            assert lock.stdout.readline().strip() == "1"
            try:
                changes = [pool.submit(app.json, PASSWORD, "PUT", payload | {"new_password": pwd}) for pwd in choices]
                app.wait(lambda: app.sql(waiting) == "2")
                pending_login = pool.submit(login, app, OLD)
                app.wait(lambda: app.sql(waiting) == "3")
            finally:
                lock.communicate("COMMIT;\n")
        results = [future.result() for future in changes]
        racing_status = pending_login.result()[0]
    statuses = [result[0] for result in results]
    assert statuses.count(204) == 1 and all(s in (204, 401, 422) for s in statuses), statuses
    winner = statuses.index(204)
    assert "Max-Age=0" in results[winner][1]["set-cookie"]
    assert racing_status == 401, racing_status
    for cookie in (app.cookie, other_cookie):
        assert app.request(AVATAR, cookie=cookie)[0] == 401
    assert login(app, OLD)[0] == 401
    assert login(app, choices[1 - winner])[0] == 401
    assert login(app, choices[winner])[0] == 303
    print("PASS 当前密码校验、并发改密只有一个成功、并发旧密码登录与原有会话失效、新密码可登录")


with App() as app:
    historical_accounts(app)
    avatar_checks(app)
    password_checks(app)
