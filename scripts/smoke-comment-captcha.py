#!/usr/bin/env python3
"""Run the pinned upstream widget protocol fixture against two isolated blog APIs."""
import concurrent.futures
import copy
import json
import pathlib
import subprocess
import sys
from urllib.parse import parse_qs, urlsplit

from comment_fixtures import ORIGIN, submit
from smoke_support import App, ROOT, port

upstream = pathlib.Path(sys.argv[1]).resolve()
assert json.loads((upstream / 'client/package.json').read_text())['version'] == '1.53.0'
with App() as a:
    b = copy.copy(a)
    b.api_port = port()
    b.spawn([str(ROOT/'target/debug/sloray'), 'serve', '--bind', f'127.0.0.1:{b.api_port}'],
            a.env | {'SLORAY_DEV_WEB_PORT':'4329','SLORAY_GITHUB_CLIENT_ID': 'fixture', 'SLORAY_GITHUB_CLIENT_SECRET': 'fixture'})
    b.wait(lambda: b.request('/readyz')[0] == 200)
    assert a.json('/api/v1/admin/posts', 'POST', {'slug':'replicas','title':'测试','body_md':'正文','status':'published'})[0] == 201
    endpoint = '/api/v1/comment-captcha'
    headers = {'Origin':ORIGIN, 'Referer':ORIGIN+'/'}
    assert a.request(endpoint+'/api/pow/challenge?siteKey=sloray-comments',headers={'Origin':'https://other.invalid'})[0] == 403
    challenge_path = endpoint+'/api/pow/challenge?siteKey=sloray-comments'
    for origin in ('http://localhost:4329', 'http://127.0.0.1:4329'):
        assert b.request(challenge_path, headers={'Referer':origin+'/posts/replicas'})[0] == 200
        assert a.request(challenge_path, headers={'Origin':origin})[0] == 403
    assert b.request(challenge_path, headers={'Origin':'http://127.0.0.1:9999'})[0] == 403
    # Use the pinned client protocol harness with labelled captures in an isolated database.
    def capture(filename, action=''):
        run = subprocess.run(['node','-e',"""
          const fs=require('node:fs');
          const [root,port,filename,action]=process.argv.slice(1);
          const sample=JSON.parse(fs.readFileSync(root+'/bench/corpus/captured/'+filename+'.json'))[0];
          const signals=sample.signals;
          if(action) signals.meta={...signals.meta,siteKey:'sloray-comments',action};
          require(root+'/bench/lib/pow.js').buildVerifyBody('http://127.0.0.1:'+port+'/api/v1/comment-captcha',
            'sloray-comments',signals,{Origin:'http://localhost:4321'}).then(x=>process.stdout.write(JSON.stringify(x.body)));
        """, str(upstream),str(a.api_port),filename,action],check=True,capture_output=True)
        return json.loads(run.stdout) | {'action':action}

    def verify(node, body, route='/api/verify'):
        status, _, raw = node.request(endpoint+route, 'POST', body, headers=headers)
        assert status == 200, status
        return json.loads(raw)

    widget = capture('human-trackpad')
    assert verify(a,widget)['success']
    proof = capture('human-browser-internal-control-invisible-0000', 'comment_submit')
    assert not verify(b, proof | {'action':'wrong'}, '/api/score')['success']
    invalid = proof | {'signalsJson':proof['signalsJson']+' '}
    assert not verify(b,invalid,'/api/score')['success']
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        verdicts = list(pool.map(lambda app:verify(app,proof,'/api/score'),(b,a)))
    assert sorted(v['success'] for v in verdicts)==[False, True]
    token = next(v['token'] for v in verdicts if v['success'])
    comment={'guest_name':'访客','guest_email':'reader@example.com','body_md':'你好','captcha_token':token}
    assert submit(a,'replicas',comment|{'body_md':''})[0] == 422
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        statuses=list(pool.map(lambda node:submit(node,'replicas',comment)[0],(a,b)))
    assert sorted(statuses)==[202,422],statuses
    assert a.sql("SELECT count(*) FROM comments") == '1'
    print('PASS official invisible and checkbox proof, development loopback origin, wrong origin, commitment integrity, cross-replica challenge consumption, rollback-safe ticket and single comment')
    # No credentials or external requests are needed to exercise binding and denial.
    url='/api/v1/comment-auth/github?return_to=/posts/replicas'
    settings = '/api/v1/admin/settings'
    configured = {'site_url': ORIGIN,'github_client_id':'from-settings','github_client_secret':'from-settings-secret'}
    assert a.json(settings,'PUT',configured)[0] == 200
    b.wait(lambda: b.json(settings)[2]['runtime']['github_client_id'] == 'from-settings')
    assert b.json(settings)[2]['runtime']['github_env_override'] and not a.json(settings)[2]['runtime']['github_env_override']
    assert parse_qs(urlsplit(a.request(url)[1]['location']).query)['client_id'] == ['from-settings']
    assert b.json(settings,'PUT',{'site_url':ORIGIN})[0] == 200
    assert json.loads((a.root/'config.json').read_text())['github_oauth'] == {'client_id':'from-settings','client_secret':'from-settings-secret'}
    status,h,_=b.request(url)
    assert status == 303
    query=parse_qs(urlsplit(h['location']).query)
    assert query['client_id'] == ['fixture']
    assert query['scope']==['user:email'] and query['code_challenge_method']==['S256']
    callback='/api/v1/comment-auth/github/callback?state='+query['state'][0]
    cookie=h['set-cookie'].split(';',1)[0]
    assert b.request(callback)[0]==403
    status,h,_=b.request(callback,cookie=cookie)
    assert status==303 and h['location']==ORIGIN+'/posts/replicas#comment-auth-incomplete'
    assert b.request(callback,cookie=cookie)[0]==400
    assert b.request('/api/v1/comment-auth/github?return_to=https://other.invalid/posts/replicas')[0]==400
    print('PASS OAuth PKCE, browser binding, one-time state, cancelled authorization and same-origin return')
