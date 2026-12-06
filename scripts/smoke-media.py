#!/usr/bin/env python3
"""验证媒体两阶段流程与 outbox；网络全部连接本地模拟器。"""
import base64
import copy
import hashlib
import importlib.util
import json
import struct
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
from smoke_support import App, ROOT, port

spec=importlib.util.spec_from_file_location('fake_objects',ROOT/'scripts/fake-objects.py')
module=importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def restore_media(app, objects, legacy, registered):
    # Simulate the independent public-object backup and its own v1 digest list.
    backup = app.root / 'media-backup'
    backup.mkdir(mode=0o700)
    dump = backup / 'database.dump'
    subprocess.check_call(['pg_dump', '--format=custom', '--no-owner', '--no-privileges',
                           '--file', str(dump), '--dbname', app.url])
    metadata = {}
    for key, (body, mime, modified, cache) in objects.objects.items():
        assert key.startswith('public/media/')
        relative = key.removeprefix('public/')
        target = backup / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(body)
        metadata[relative] = {'mime': mime, 'modified': modified, 'cache': cache,
                              'size': len(body), 'sha256': hashlib.sha256(body).hexdigest()}
    metadata_file = backup / 'objects.json'
    metadata_file.write_text(json.dumps(metadata))

    name = 'sloray_media_restore_' + uuid.uuid4().hex
    restored_db = urllib.parse.urlunsplit(urllib.parse.urlsplit(app.base)._replace(path='/' + name))
    app.sql(f'CREATE DATABASE "{name}" TEMPLATE template0 ENCODING \'UTF8\'', app.base)
    server = None
    try:
        subprocess.check_call(['pg_restore', '--exit-on-error', '--no-owner', '--no-privileges',
                               '--dbname', restored_db, str(dump)])
        with module.Objects() as recovered:
            metadata = json.loads(metadata_file.read_text())
            expected = {}
            for image in (legacy, registered):
                media_id = image['id']
                for variant in image['variants'] + image['detail_variants']:
                    key = urllib.parse.urlsplit(variant['url']).path.removeprefix('/test-public/')
                    expected[key] = media_id
            assert len(expected) == 5 and set(expected) == set(metadata)
            renditions = json.loads(app.sql(f"SELECT renditions FROM media WHERE id='{registered['id']}'", restored_db))
            manifest = {f"media/{registered['id']}/v2/{part['name']}.webp": part for part in renditions}
            assert app.sql(f"SELECT renditions IS NULL FROM media WHERE id='{legacy['id']}'", restored_db) == 't'
            for key, info in metadata.items():
                body = (backup / key).read_bytes()
                size, sha256 = info['size'], info['sha256']
                if key in manifest:
                    size, sha256 = manifest[key]['size_bytes'], manifest[key]['sha256']
                else:
                    assert key.startswith(f"media/{legacy['id']}/v1/")
                assert info['mime'] == 'image/webp' and len(body) == size and hashlib.sha256(body).hexdigest() == sha256
                recovered.objects['public/' + key] = (body, info['mime'], info['modified'], info['cache'])

            node = copy.copy(app)
            node.api_port = port()
            config = json.loads((app.root / 'config.json').read_text())
            config.update(database_url=restored_db, media_public_base_url=recovered.url + '/test-public')
            config['s3']['endpoint'] = recovered.url
            config['cloudflare_api_base_url'] = recovered.url
            path = backup / 'recovery.json'
            path.write_text(json.dumps(config))
            env = app.env | {'SLORAY_CONFIG_FILE': str(path)}
            server = node.spawn([str(app.binary), 'serve', '--bind', f'127.0.0.1:{node.api_port}'], env)
            node.wait(lambda: node.request('/readyz')[0] == 200)
            observed = set()
            for image in (legacy, registered):
                media_id = image['id']
                path = f'/api/v1/admin/media/{media_id}'
                assert node.json(path, cookie=False)[0] == 401
                status, _, owner = node.json(path)
                assert status == 200 and owner['id'] == media_id and owner['ready']
                status, _, public = node.json(f'/api/v1/media/{media_id}', cookie=False)
                assert status == 200 and public == owner
                for variant in public['variants'] + public['detail_variants']:
                    url = variant['url']
                    key = urllib.parse.urlsplit(url).path.removeprefix('/test-public/')
                    assert expected[key] == media_id
                    observed.add(key)
                    with urllib.request.urlopen(url) as response:
                        body = response.read()
                        assert response.headers.get_content_type() == 'image/webp'
                    info = manifest.get(key, metadata[key])
                    assert len(body) == info.get('size_bytes', metadata[key]['size'])
                    assert hashlib.sha256(body).hexdigest() == info['sha256']
            assert observed == set(expected)
        print('PASS 数据库与公开成品隔离恢复：原键/MIME，v1 独立摘要、v2 清单摘要，管理员与匿名读取')
    finally:
        if server is not None:
            server.terminate()
            server.wait(timeout=15)
            app.processes.remove(server)
        app.sql(f'DROP DATABASE "{name}" WITH (FORCE)', app.base)


def upload_v2(app, objects, legacy):
    assert app.json(f"/api/v1/media/{legacy['id']}", cookie=False)[2]['variants'] == legacy['variants']
    assert all(urllib.request.urlopen(variant['url']).status == 200 for variant in legacy['variants'])
    storage_bodies = [urllib.request.urlopen(variant['url']).read() for variant in legacy['variants']]
    data = dict(zip(('display-320', 'display-640', 'detail-2560'), [*storage_bodies, storage_bodies[-1]]))
    parts = []
    for (name, body), width in zip(data.items(), (320, 640, 640)):
        parts.append({'name': name, 'width': width, 'height': width // 4, 'size_bytes': len(body),
                      'sha256': hashlib.sha256(body).hexdigest()})
    base = '/api/v1/admin/media/uploads'
    request_id = str(uuid.uuid4())
    manifest = {'id': request_id, 'width': 640, 'height': 160, 'profile': 'photography', 'renditions': parts,
                'photo_info': {'camera': 'Sample camera', 'iso': '400'}}

    def put(part, body=None):
        return urllib.request.urlopen(urllib.request.Request(
            part['upload_url'], data=data[part['name']] if body is None else body, headers=part['headers'], method='PUT',
        )).status

    assert app.json(base, 'POST', manifest, cookie=False)[0] == 401
    assert app.json(base, 'POST', manifest | {'renditions': parts[:-1]})[0] == 422
    status, _, permit = app.json(base, 'POST', manifest)
    assert status == 200, permit
    first = permit['parts'][0]
    assert '/test-public/' in first['upload_url'] and '/v2/' in first['upload_url']
    assert first['headers']['content-type'] == 'image/webp' and first['headers']['if-none-match'] == '*'
    assert 'x-amz-checksum-sha256' in first['headers'] or 'x-amz-checksum-sha256' in first['upload_url'].lower()
    try:
        put(first, b'wrong bytes')
        raise AssertionError('bad checksum accepted by storage')
    except urllib.error.HTTPError as error:
        assert error.code == 400
    assert put(first) == 200
    assert urllib.request.urlopen(first['upload_url'].split('?')[0]).status == 200
    assert app.json(base + '/' + request_id, 'POST', {})[0] == 422
    app.sql(f"UPDATE media_upload_manifests SET expires_at=now()-interval '1 minute' WHERE id='{request_id}'")
    status, _, permit = app.json(base, 'POST', manifest)
    assert status == 200 and [part['name'] for part in permit['parts']] == ['display-640', 'detail-2560']
    for part in permit['parts']:
        assert put(part) == 200
    status, _, registered = app.json(base + '/' + request_id, 'POST', {})
    assert status == 201, registered
    assert app.json(base + '/' + request_id, 'POST', {})[2] == registered
    assert app.json(base, 'POST', manifest)[2]['media'] == registered
    public = app.json(f"/api/v1/media?ids={registered['id']}%2C{legacy['id']}")[2]
    assert {item['id'] for item in public} == {registered['id'], legacy['id']}
    assert registered['photo_info']['camera'] == 'Sample camera' and all('photo_info' not in item for item in public)
    assert len(registered['detail_variants']) == 1 and len(registered['variants']) == 2
    restore_media(app, objects, legacy, registered)
    app.sql("""INSERT INTO media(id,object_key,mime,size_bytes,sha256,created_at)
        SELECT gen_random_uuid(),'private/page-fixture-'||n,'image/png',1,decode(repeat('00',32),'hex'),'2000-01-01'
        FROM generate_series(1,104) n""")
    seen = set()
    query = ''
    for count in (48, 48, 10):
        page = app.json('/api/v1/admin/media/library' + query)[2]
        batch = {item['id'] for item in page['items']}
        assert len(batch) == count and not seen.intersection(batch)
        seen.update(batch)
        query = '?before=' + (page['next'] or '')
    assert registered['id'] in seen and page['next'] is None
    app.sql("DELETE FROM media WHERE object_key LIKE 'private/page-fixture-%'")

    # A signed manifest cannot make a type-mismatched or metadata-bearing
    # object selectable, even if the bucket accepted the declared checksum.
    bad = data['display-320'] + b'EXIF' + struct.pack('<I', 4) + b'GPS!'
    bad = bad[:4] + struct.pack('<I', len(bad) - 8) + bad[8:]
    bad_id = str(uuid.uuid4())
    bad_parts = [parts[0] | {'sha256': hashlib.sha256(bad).hexdigest(), 'size_bytes': len(bad)}, *parts[1:]]
    bad_manifest = manifest | {'id': bad_id, 'renditions': bad_parts}
    status, _, bad_ticket = app.json(base, 'POST', bad_manifest)
    assert status == 200, bad_ticket
    assert put(bad_ticket['parts'][0], bad) == 200
    assert app.json(base + '/' + bad_id, 'POST', {})[0] == 422
    assert app.json(base + '/' + bad_id, 'DELETE', {})[0] == 204
    assert app.json(base, 'POST', bad_manifest)[0] == 422
    bad_key = next(key for key, value in objects.objects.items() if value[0] == bad)
    app.sql(f"UPDATE media_upload_manifests SET expires_at=now()-interval '25 hours' WHERE id='{bad_id}'")
    cli = [str(ROOT/'target/debug/sloray'), 'media-gc']
    assert bad_key.removeprefix('public/') in subprocess.check_output(cli, env=app.env, text=True)
    assert bad_key in objects.objects
    subprocess.check_call([*cli, '--apply'], env=app.env)
    assert bad_key not in objects.objects
    assert not app.sql(f"SELECT id FROM media_upload_manifests WHERE id='{bad_id}'")
    assert app.json(f"/api/v1/admin/media/{registered['id']}", 'DELETE', {})[0] == 204
    subprocess.check_call([str(ROOT/'target/debug/sloray'), 'worker', '--once'], env=app.env)
    assert all(registered['id'] not in key for key in objects.objects)
    assert app.json(f"/api/v1/media/{registered['id']}", cookie=False)[0] == 404

    # The admin cleanup removes only public objects that no current record or
    # upload permit references and that are older than the upload grace period.
    keep_id = str(uuid.uuid4())
    keep_key = f'media/{keep_id}/v2/display-320.webp'
    orphan_key = f'media/{uuid.uuid4()}/v2/display-320.webp'
    recent_key = f'media/{uuid.uuid4()}/v2/display-320.webp'
    permit_id = str(uuid.uuid4())
    permit_media = str(uuid.uuid4())
    permit_key = f'media/{permit_media}/v2/display-320.webp'
    keep_body = b'keep'
    permit_body = b'pending'
    keep_hash = hashlib.sha256(keep_body).hexdigest()
    permit_hash = hashlib.sha256(permit_body).hexdigest()
    rendition = {'name': 'display-320', 'width': 320, 'height': 80, 'size_bytes': len(keep_body), 'sha256': keep_hash}
    permit_rendition = {'name': 'display-320', 'width': 320, 'height': 80, 'size_bytes': len(permit_body), 'sha256': permit_hash}
    app.sql(f"""INSERT INTO media(id,object_key,mime,size_bytes,sha256,verified,variants_generated_at,renditions)
        VALUES('{keep_id}','{keep_key}','image/webp',{len(keep_body)},decode('{keep_hash}','hex'),true,now(),
        '{json.dumps([rendition])}'::jsonb)""")
    app.sql(f"""INSERT INTO media_upload_manifests(id,media_id,owner_id,bucket,manifest,expires_at)
        SELECT '{permit_id}','{permit_media}',id,'test-public',
        '{json.dumps({"id": permit_id, "width": 320, "height": 80, "profile": "standard", "renditions": [permit_rendition], "photo_info": None})}'::jsonb,
        now()+interval '10 minutes' FROM users LIMIT 1""")
    objects.objects['public/' + keep_key] = (keep_body, 'image/webp', time.time() - 90000, '')
    objects.objects['public/' + permit_key] = (permit_body, 'image/webp', time.time() - 90000, '')
    objects.objects['public/' + orphan_key] = (b'orphan', 'image/webp', time.time() - 90000, '')
    objects.objects['public/' + recent_key] = (b'recent', 'image/webp', time.time(), '')
    objects.objects['private/old.png'] = (b'legacy', 'image/png', time.time() - 90000, '')
    legacy_public = len([key for key in objects.objects if key.startswith('public/media/') and '/v1/' in key])
    protected = legacy_public + 3
    assert app.json('/api/v1/admin/media/cleanup', cookie=False)[0] == 401
    assert app.json('/api/v1/admin/media/cleanup', 'POST', {}, csrf=False)[0] == 403
    preview = app.json('/api/v1/admin/media/cleanup')[2]
    assert preview == {'scanned': protected + 1, 'retained': protected, 'removed': 1}, preview
    cleaned = app.json('/api/v1/admin/media/cleanup', 'POST', {})
    assert cleaned[0] == 200 and cleaned[2] == {'scanned': protected + 1, 'retained': protected, 'removed': 1}, cleaned
    assert 'public/' + orphan_key not in objects.objects
    assert 'public/' + keep_key in objects.objects and 'public/' + permit_key in objects.objects
    assert 'public/' + recent_key in objects.objects
    assert 'private/old.png' in objects.objects
    assert all(urllib.request.urlopen(variant['url']).status == 200 for variant in legacy['variants'])
    assert app.json('/api/v1/admin/media/cleanup')[2]['removed'] == 0
    subprocess.check_call([str(ROOT/'target/debug/sloray'), 'worker', '--once'], env=app.env)
    assert any(orphan_key in url for body in objects.purges for url in body.get('files', []))
    print('PASS 清理公开桶只删除超期且无记录引用的对象，保留在用成品、活动上传许可、宽限期内上传和私有原图')
    print('PASS 单桶成品直传、到期续签仅补缺档、登记幂等、EXIF 建议、106 张媒体翻页、旧链接、清单 GC 与删除')


def preflight(app, expected=0, extra_env=None):
    run = subprocess.run([str(app.binary), 'media-preflight'], env=app.env | (extra_env or {}),
                         capture_output=True, text=True)
    assert (run.returncode == 0) == (expected == 0), (run.returncode, run.stderr)
    return run.stderr


with module.Objects() as objects, App() as app:
    config_path = app.root / 'config.json'
    config = json.loads(config_path.read_text())
    config |= {'s3': {'endpoint': objects.url, 'region': 'auto', 'access_key_id': 'test-key',
                      'secret_access_key': 'test-secret', 'bucket': None}, 'media_client_uploads': True,
               'media_public_bucket': 'test-public', 'media_public_base_url': objects.url + '/test-public',
               'cloudflare_zone_id': 'testzone', 'cloudflare_api_token': 'test-token', 'cloudflare_api_base_url': objects.url}
    config_path.write_text(json.dumps(config))
    app.wait(lambda: app.json('/api/v1/admin/media/library')[2]['upload_enabled'])
    replica_port = port()
    app.spawn([str(app.binary), 'serve', '--bind', f'127.0.0.1:{replica_port}'], app.env)
    app.wait(lambda: urllib.request.urlopen(f'http://127.0.0.1:{replica_port}/readyz').status == 200)
    preflight(app, extra_env={'SLORAY_S3_BUCKET': '', 'SLORAY_MEDIA_CLIENT_UPLOADS': 'true'})
    preflight(app, 1, {'SLORAY_S3_BUCKET': 'test'})
    preflight(app, 1, {'SLORAY_MEDIA_CLIENT_UPLOADS': 'false'})
    assert app.request('/api/v1/admin/media/presign', 'POST', {}, cookie=app.cookie, csrf=app.csrf)[0] == 405
    assert app.request('/api/v1/admin/media', 'POST', {}, cookie=app.cookie, csrf=app.csrf)[0] == 405
    assert app.json('/api/v1/admin/media')[0] == 200
    # Restore a v1 row and its two public WebPs from a pre-upgrade backup.
    media_id = str(uuid.uuid4())
    app.sql(f"""INSERT INTO media(id,object_key,mime,size_bytes,sha256,width,height)
        VALUES('{media_id}','private/old.png','image/png',1,decode(repeat('00',32),'hex'),800,200)""")
    app.sql("""INSERT INTO media_uploads(id,owner_id,object_key,mime,size_bytes,sha256,expires_at)
        SELECT gen_random_uuid(),id,'private/pending','image/png',1,decode(repeat('00',32),'hex'),now()+interval '10 minutes' FROM users LIMIT 1""")
    app.sql(f"""INSERT INTO outbox(id,topic,payload,available_at) VALUES
        (gen_random_uuid(),'media.generate','{{"id":"{media_id}"}}',now()+interval '1 day'),
        (gen_random_uuid(),'media.delete','{{"id":"{media_id}","key":"private/former"}}',now()+interval '1 day')""")
    message = preflight(app, 1)
    for count in ('有效原图许可 1', '未就绪旧媒体 1', '待派生任务 1', '待删除原图任务 1'):
        assert count in message, message
    assert preflight(app, 1) == message
    assert not objects.requests
    blocked_config = app.root / 'old-media.json'
    blocked_config.write_text(json.dumps(config | {'s3': config['s3'] | {'bucket': 'originals'}}))
    assert 's3.bucket' in preflight(app, 1, {'SLORAY_CONFIG_FILE': str(blocked_config), 'SLORAY_S3_BUCKET': ''})
    app.sql(f"UPDATE media SET verified=true,variants_generated_at=now() WHERE id='{media_id}'")
    app.sql("UPDATE media_uploads SET expires_at=now()-interval '1 hour'")
    app.sql("UPDATE outbox SET processed_at=now() WHERE topic IN ('media.generate','media.delete')")
    preflight(app)
    v1 = {320: 'UklGRiQAAABXRUJQVlA4TBcAAAAvP8ETAAdQs840s/8BAEX6/58i+p/6AQA=',
          640: 'UklGRioAAABXRUJQVlA4TB4AAAAvf8InAAdQs840s/8BBWkbMPUvfzei/8n9v//3XwE='}
    for width, blob in v1.items():
        objects.objects[f'public/media/{media_id}/v1/{width}.webp'] = (base64.b64decode(blob), 'image/webp', time.time()-90000, '')
    result = app.json(f'/api/v1/media/{media_id}', cookie=False)[2]
    assert [v['width'] for v in result['variants']] == [320, 640]
    assert all('/v1/' in v['url'] for v in result['variants'])
    media = result
    post = {'slug': 'cover-test', 'title': '带封面的文章', 'body_md': '正文',
            'status': 'published', 'cover_media_id': media['id'], 'tags': ['covers']}
    assert app.json('/api/v1/admin/posts', 'POST', post)[0] == 201
    def listed_post():
        return app.json('/api/v1/posts?tag=covers', cookie=False)[2]['items'][0]
    listed = listed_post()
    assert listed['cover_thumbnail_url'] == result['variants'][0]['url']
    assert listed['cover_srcset'] == ', '.join(f"{v['url']} {v['width']}w" for v in result['variants'])
    upload_v2(app, objects, result)
    objects.fail_purge=True
    assert app.json(f"/api/v1/admin/media/{media['id']}",'DELETE',{})[0]==204
    preflight(app)  # A queued deletion of public v1 WebPs needs no private storage.
    listed = listed_post()
    assert 'cover_thumbnail_url' not in listed and 'cover_srcset' not in listed
    print('PASS 公开列表返回头图缩略图，删除头图后仍可列出文章')
    subprocess.check_call([str(ROOT/'target/debug/sloray'),'worker','--once'],env=app.env)
    assert app.sql(f"SELECT attempts FROM outbox WHERE topic='media.delete' AND payload ? 'public_v1' AND payload->>'id'='{media['id']}'")=='1'
    assert app.json(f"/api/v1/media/{media['id']}",cookie=False)[0]==404
    objects.fail_purge=False
    app.sql("UPDATE outbox SET available_at=now()")
    subprocess.check_call([str(ROOT/'target/debug/sloray'),'worker','--once'],env=app.env)
    assert app.sql(f"SELECT processed_at IS NOT NULL FROM outbox WHERE topic='media.delete' AND payload ? 'public_v1' AND payload->>'id'='{media['id']}'")=='t'
    assert not any(f'public/media/{media_id}/v1/' in key for key in objects.objects)
    assert 'private/old.png' in objects.objects
    assert all(path != '/test' and not path.startswith('/test/') for _, path in objects.requests)
    assert objects.purges
    print('PASS 升级预检识别配置、在途许可、未完成旧图和延后任务；公开 v1 删除与 CDN 重试均成功')
