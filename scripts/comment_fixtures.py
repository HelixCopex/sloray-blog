"""Private DB fixtures for isolated comment tests. Production has no test issuer."""
import hashlib
import json
import secrets

ORIGIN = 'http://localhost:4321'


def digest(value):
    return hashlib.sha256(value.encode()).hexdigest()


def visitor_ticket(app, origin=ORIGIN):
    token = secrets.token_hex(32)
    # Ask the real issuance route to initialize its subject salt.
    assert app.request('/api/v1/comment-captcha/api/pow/challenge?siteKey=sloray-comments',
                       headers={'Referer': origin + '/'})[0] == 200
    salt = app.sql("SELECT value FROM privacy_secrets WHERE name='ip'")
    subject = digest(salt + ':127.0.0.1')
    app.sql(f"""INSERT INTO comment_tickets VALUES(decode('{digest(token)}','hex'),
        decode('{subject}','hex'),'{origin}',now()+interval '1 minute')""")
    return token


def reader_session(app):
    token = secrets.token_hex(32)
    app.sql(f"""INSERT INTO comment_readers(session_hash,github_id,login,emails,expires_at)
        VALUES(decode('{digest(token)}','hex'),11,'reader',
        '[{{"email":"reader@example.com","primary":true}},{{"email":"123456@qq.com","primary":false}}]',
        now()+interval '15 minutes')""")
    return token


def submit(app, slug, data, reader=None):
    cookie = 'sloray_csrf=' + app.csrf + ('; sloray_reader=' + reader if reader else '')
    status, _, body = app.request('/api/v1/posts/' + slug + '/comments', 'POST', data,
        cookie=cookie, csrf=app.csrf, headers={'Origin': ORIGIN})
    return status, json.loads(body) if body else None
