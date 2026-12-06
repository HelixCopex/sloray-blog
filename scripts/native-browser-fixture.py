#!/usr/bin/env python3
"""Start the real native app and seed a disposable PostgreSQL browser fixture."""
import base64
import hashlib
import json
import os
from pathlib import Path
import sys

from smoke_support import App, ROOT


COVER = '00000000-0000-4000-8000-000000000001'
COVER_BYTES = base64.b64decode('UklGRiYAAABXRUJQVlA4TBkAAAAvP8EnAAdQs840s/8BAUni//9URP/T/vcPAA==')
NETWORK_NAMES = (
    '城市漫步', '街头摄影', '建筑', '光影', '街区', '胶片',
    '阅读', '散文', '书评', '译本', '独立书店', '写作',
    '咖啡', '手冲', '产地', '风味', '烘焙', '器具',
)


def expect(app, path, method, status, body):
    code, _, result = app.json(path, method, body)
    assert code == status, (method, path, code, result)
    return result


def theme_writer(app):
    theme = None
    state = app.json('/api/v1/theme')[2]

    def save(package):
        nonlocal theme, state
        path = '/api/v1/admin/themes'
        if theme is None:
            theme = expect(app, path, 'POST', 201, {'package': package})
        else:
            theme = expect(app, path + '/' + theme['id'], 'PUT', 200,
                           {'package': package, 'version': theme['version']})
        state = expect(app, path + '/active', 'PUT', 200, {
            'theme_id': theme['id'], 'theme_version': theme['version'], 'version': state['version'],
        })
    return save


def seed_home(app):
    digest = hashlib.sha256(COVER_BYTES).hexdigest()
    rendition = json.dumps([{'name': 'display-320', 'width': 320, 'height': 160,
                             'size_bytes': len(COVER_BYTES), 'sha256': digest}])
    app.sql(f"""
        INSERT INTO media(id,object_key,mime,size_bytes,sha256,width,height,verified,variants_generated_at,renditions)
        VALUES ('{COVER}','media/{COVER}/v2/display-320.webp','image/webp',{len(COVER_BYTES)},
                decode('{digest}','hex'),320,160,true,now(),'{rendition}');
        INSERT INTO guestbook_messages(id,author_name,body,status,submission_reason,policy_version)
        VALUES (gen_random_uuid(),'测试访客','首屏测试留言','approved','auto_approved',1);
    """)
    for without_cover, slug, date in [(False, 'covered', '2025-11-01'), (True, 'plain', '2024-12-01')]:
        expect(app, '/api/v1/admin/posts', 'POST', 201, {
            'slug': slug, 'title': '无封面文章' if without_cover else '带封面文章',
            'summary': '文章摘要', 'body_md': '正文', 'published_at': date + 'T00:00:00Z',
            'status': 'published', 'cover_media_id': None if without_cover else COVER,
            'tags': ['design'],
        })
    app.sql("UPDATE tags SET name='设计' WHERE slug='design'")
    app.start_renderer()


def seed_tags(app, scenario):
    # Use real co-occurrences instead of supplying a network DTO. Extra tags join a
    # weaker branch of the first topic, outside the 18-node homepage budget.
    memberships = []

    def add(repeats, *tags):
        memberships.extend([tags] * repeats)

    def topic(start, count, core_weight, extra=False):
        add(core_weight, start, start + 1)
        for child in range(start + 2, start + count):
            add(15 if extra and child == start + count - 1 else 2, start, child)
        if extra:
            for child in range(19, 242):
                add(1, start + count - 1, child)

    if scenario == 'topics':
        for index, start in enumerate((1, 7, 13)):
            topic(start, 6, 24 - index * 4, extra=index == 0)
    elif scenario == 'long-groups':
        topic(1, 9, 10)
        topic(10, 9, 8)
    elif scenario == 'ungrouped':
        topic(1, 6, 10)
        for tag in range(7, 19):
            add(1, tag)
    elif scenario == 'single':
        add(1, 1)
    elif scenario != 'empty':
        raise ValueError(f'unknown fixture scenario: {scenario}')

    sql = ["DELETE FROM posts WHERE slug LIKE 'fixture-net-%'", 'DELETE FROM tags']
    names = list(NETWORK_NAMES)
    if scenario == 'ungrouped':
        names[:2] = ['a' * 160, '关' * 53]
    used = set(tag for post in memberships for tag in post)
    tag_rows = ','.join(f"(gen_random_uuid(),'topic-{tag}','{names[tag - 1] if tag <= 18 else f'标签{tag}'}')"
                        for tag in sorted(used))
    if tag_rows:
        sql.append('INSERT INTO tags(id,slug,name) VALUES ' + tag_rows)
        sql.append(f"""INSERT INTO posts(id,slug,title,body_md,status,published_at,author_id)
            SELECT gen_random_uuid(),'fixture-net-'||n,'话题文章','正文','published',now(),(SELECT id FROM users LIMIT 1)
            FROM generate_series(1,{len(memberships)}) n""")
        rows = ','.join(f'({i},{tag})' for i, tags in enumerate(memberships, 1) for tag in tags)
        sql.append(f"""INSERT INTO post_tags(post_id,tag_id)
            SELECT p.id,t.id FROM (VALUES {rows}) m(post,tag)
            JOIN posts p ON p.slug='fixture-net-'||m.post JOIN tags t ON t.slug='topic-'||m.tag""")
    app.sql(';\n'.join(sql))
    return app.json('/api/v1/tags/network', cookie=False)[2]


def main(origin, suite):
    dist = Path(os.environ.get('SLORAY_TEST_WEB_DIST', ROOT / 'web/dist')).resolve()
    env = {'SLORAY_PUBLIC_SITE_URL': origin}
    if suite == 'home':
        env.update({'SLORAY_MEDIA_PUBLIC_BUCKET': 'fixture', 'SLORAY_MEDIA_PUBLIC_BASE_URL': origin,
                    'SLORAY_S3_ENDPOINT': origin, 'SLORAY_S3_REGION': 'auto',
                    'SLORAY_S3_ACCESS_KEY_ID': 'fixture', 'SLORAY_S3_SECRET_ACCESS_KEY': 'fixture'})
    binary = Path(os.environ.get('SLORAY_TEST_BINARY', ROOT / 'target/debug/sloray')).resolve()
    with App(binary=binary, api_environment=env, native=True, auto_render=False, dist=dist) as app:
        view = app.sql("SELECT pg_get_viewdef('public_post_tags'::regclass, true)").rstrip(';')
        save_theme = theme_writer(app)
        if suite == 'home':
            seed_home(app)
        print(json.dumps({'port': app.api_port, 'cover': base64.b64encode(COVER_BYTES).decode()}), flush=True)
        for line in sys.stdin:
            command = json.loads(line)
            op = command['op']
            result = None
            if op == 'theme':
                save_theme(command['package'])
            elif op == 'graph' and suite == 'tags':
                result = seed_tags(app, command['scenario'])
            elif op == 'fail-tags':
                # Fail the real query without interrupting unrelated SQL on the page.
                app.sql(f'CREATE OR REPLACE VIEW public_post_tags AS SELECT * FROM ({view}) source WHERE (SELECT 1/0)=1')
            elif op == 'restore-tags':
                app.sql('CREATE OR REPLACE VIEW public_post_tags AS ' + view)
            elif op == 'invalidate-pages':
                # Model a content write: any write to a watched table moves the
                # public content epoch, which drops every cached page (ADR-0075).
                app.sql("UPDATE site_identity SET site_name = site_name")
            elif op == 'count-tag-reads' and suite == 'tags':
                # A materialized, volatile anchor advances once per view execution,
                # not per indexed row or per rendered widget.
                app.sql(f"""CREATE SEQUENCE fixture_tag_reads;
                    CREATE OR REPLACE VIEW public_post_tags AS
                    WITH reads AS MATERIALIZED (SELECT nextval('fixture_tag_reads') AS n)
                    SELECT source.* FROM ({view}) source CROSS JOIN reads WHERE reads.n > 0""")
            elif op == 'finish-count' and suite == 'tags':
                result = int(app.sql('SELECT CASE WHEN is_called THEN last_value ELSE 0 END FROM fixture_tag_reads'))
                app.sql('CREATE OR REPLACE VIEW public_post_tags AS ' + view + '; DROP SEQUENCE fixture_tag_reads')
            else:
                raise ValueError(f'unsupported fixture operation: {op}')
            print(json.dumps(result), flush=True)


if __name__ == '__main__':
    main(*sys.argv[1:])
