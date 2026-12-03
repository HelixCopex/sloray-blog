#!/usr/bin/env python3
"""验证媒体两阶段流程与 outbox；网络全部连接本地模拟器。"""
import hashlib
import importlib.util
import json
import struct
import subprocess
import time
import urllib.error
import urllib.request
import uuid
import zlib
from smoke_support import App, ROOT

spec=importlib.util.spec_from_file_location('fake_objects',ROOT/'scripts/fake-objects.py')
module=importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)

def png():
    def chunk(kind, body): return struct.pack('>I',len(body))+kind+body+struct.pack('>I',zlib.crc32(kind+body))
    width, height = 800, 200
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',width,height,8,2,0,0,0))+chunk(b'tEXt',b'GPS\0PRIVATE-METADATA')+chunk(b'IDAT',zlib.compress((b'\0'+b'\x33\x66\x99'*width)*height))+chunk(b'IEND',b'')


def upload_v2(app, objects, legacy, legacy_input):
    config_path = app.root / 'config.json'
    config = json.loads(config_path.read_text())
    single = config | {'media_client_uploads': True,
                       's3': {key: value for key, value in config['s3'].items() if key != 'bucket'}}
    config_path.write_text(json.dumps(single))
    app.wait(lambda: app.json('/api/v1/admin/settings')[2]['runtime']['s3_bucket'] == '')
    assert app.json('/api/v1/admin/media/presign', 'POST', legacy_input)[0] == 422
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
    objects.objects['private/keep-me.png'] = (b'legacy', 'image/png', time.time() - 90000, '')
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
    assert 'private/keep-me.png' in objects.objects
    assert app.json('/api/v1/admin/media/cleanup')[2]['removed'] == 0
    subprocess.check_call([str(ROOT/'target/debug/sloray'), 'worker', '--once'], env=app.env)
    assert any(orphan_key in url for body in objects.purges for url in body.get('files', []))
    print('PASS 清理公开桶只删除超期且无记录引用的对象，保留在用成品、活动上传许可、宽限期内上传和私有原图')
    config_path.write_text(json.dumps(config))
    app.wait(lambda: app.json('/api/v1/admin/settings')[2]['runtime']['s3_bucket'] == 'test')
    print('PASS 单桶成品直传、到期续签仅补缺档、登记幂等、EXIF 建议、106 张媒体翻页、旧链接、清单 GC 与删除')

with module.Objects() as objects, App() as app:
    config=json.loads((app.root/'config.json').read_text())
    config |= {'s3':{'endpoint':objects.url,'bucket':'test','region':'auto','access_key_id':'test-key','secret_access_key':'test-secret'},'media_public_bucket':'test-public','media_public_base_url':objects.url+'/test-public','media_client_uploads':False,'cloudflare_zone_id':'testzone','cloudflare_api_token':'test-token','cloudflare_api_base_url':objects.url}
    (app.root/'config.json').write_text(json.dumps(config))
    time.sleep(2.2)
    body=png()
    input={'content_type':'image/png','size_bytes':len(body),'sha256':hashlib.sha256(body).hexdigest()}
    assert app.json('/api/v1/admin/media/presign','POST',input,cookie=False)[0]==401
    assert app.json('/api/v1/admin/media/presign','POST',input|{'content_type':'image/svg+xml'})[0]==422
    status,_,signed=app.json('/api/v1/admin/media/presign','POST',input)
    assert status==200,(status,signed)
    assert 'X-Amz-Algorithm=AWS4-HMAC-SHA256' in signed['upload_url']
    assert signed['headers']['if-none-match']=='*'
    assert '/test/private/' in signed['upload_url']
    request=urllib.request.Request(signed['upload_url'],data=body,headers=signed['headers'],method='PUT')
    assert urllib.request.urlopen(request).status==200
    try: urllib.request.urlopen(request); raise AssertionError('immutable key overwritten')
    except urllib.error.HTTPError as error: assert error.code==412
    status,_,media=app.json('/api/v1/admin/media','POST',{'upload_id':signed['upload_id']})
    assert status==201,(status,media)
    assert not media['ready'] and not media['variants']
    assert app.json(f"/api/v1/media/{media['id']}",cookie=False)[0]==404
    assert app.json('/api/v1/admin/media','POST',{'upload_id':signed['upload_id']})[2]['id']==media['id']
    subprocess.check_call([str(ROOT/'target/debug/sloray'),'worker','--once'],env=app.env)
    result=app.json(f"/api/v1/media/{media['id']}",cookie=False)[2]
    for key in [k for k in objects.objects if k.startswith('private/')]:
        for url in (objects.url+'/test/'+key,objects.url+'/test-public/'+key):
            try: urllib.request.urlopen(url); raise AssertionError('original publicly readable')
            except urllib.error.HTTPError as error: assert error.code in (403,404)
    assert result['ready'] and result['width']==800 and [v['width'] for v in result['variants']]==[320,640],result
    post = {'slug': 'cover-test', 'title': '带封面的文章', 'body_md': '正文',
            'status': 'published', 'cover_media_id': media['id'], 'tags': ['covers']}
    assert app.json('/api/v1/admin/posts', 'POST', post)[0] == 201
    def listed_post():
        return app.json('/api/v1/posts?tag=covers', cookie=False)[2]['items'][0]
    listed = listed_post()
    assert listed['cover_thumbnail_url'] == result['variants'][0]['url']
    assert listed['cover_srcset'] == ', '.join(f"{v['url']} {v['width']}w" for v in result['variants'])
    variants=[obj for key,obj in objects.objects.items() if key.startswith('public/media/')]
    assert variants and all(obj[0][:4]==b'RIFF' and obj[0][8:12]==b'WEBP' and b'PRIVATE-METADATA' not in obj[0] for obj in variants)
    assert app.json('/api/v1/admin/media/presign','POST',input)[2]['media']['id']==media['id']
    print('PASS 预签名直传、条件创建、防重放覆盖、两阶段登记、私有原图与验证后的 SHA-256 秒传')
    print('PASS worker 生成 WebP 派生图，元数据标记消失，登记重试幂等')
    upload_v2(app, objects, result, input)
    bad=b'<svg><script>bad</script></svg>'
    status,_,signed=app.json('/api/v1/admin/media/presign','POST',input|{'size_bytes':len(bad),'sha256':hashlib.sha256(bad).hexdigest()})
    urllib.request.urlopen(urllib.request.Request(signed['upload_url'],data=bad,headers=signed['headers'],method='PUT'))
    assert app.json('/api/v1/admin/media','POST',{'upload_id':signed['upload_id']})[0]==422
    objects.fail_purge=True
    assert app.json(f"/api/v1/admin/media/{media['id']}",'DELETE',{})[0]==204
    listed = listed_post()
    assert 'cover_thumbnail_url' not in listed and 'cover_srcset' not in listed
    print('PASS 公开列表返回头图缩略图，删除头图后仍可列出文章')
    subprocess.check_call([str(ROOT/'target/debug/sloray'),'worker','--once'],env=app.env)
    assert app.sql(f"SELECT attempts FROM outbox WHERE topic='media.delete' AND payload->>'id'='{media['id']}'")=='1'
    assert app.json(f"/api/v1/media/{media['id']}",cookie=False)[0]==404
    objects.fail_purge=False
    app.sql("UPDATE outbox SET available_at=now()")
    subprocess.check_call([str(ROOT/'target/debug/sloray'),'worker','--once'],env=app.env)
    assert app.sql(f"SELECT processed_at IS NOT NULL FROM outbox WHERE topic='media.delete' AND payload->>'id'='{media['id']}'")=='t'
    assert objects.purges
    objects.objects['private/orphan.png']=(b'orphan','image/png',time.time()-90000,'')
    output=subprocess.check_output([str(ROOT/'target/debug/sloray'),'media-gc'],env=app.env,text=True)
    assert 'candidate private/orphan.png' in output and 'private/orphan.png' in objects.objects
    subprocess.check_call([str(ROOT/'target/debug/sloray'),'media-gc','--apply'],env=app.env)
    assert 'private/orphan.png' not in objects.objects
    print('PASS magic bytes 拒绝伪装 SVG，删除立即隐藏，CDN 失败退避/重试，孤儿 GC 默认 dry-run')
