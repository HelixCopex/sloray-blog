#!/usr/bin/env python3
"""真实页面、访客申请、后台审批与版本冲突在同一隔离数据库中验证。"""
from smoke_support import App

with App() as app:
    app.start_web()
    public = '/api/v1/pages/friends'
    submit = public + '/friend-requests'
    queue = '/api/v1/admin/friend-requests'
    page = app.json(public, cookie=False)[2]
    edit = f"/api/v1/admin/pages/{page['id']}"
    assert page['dock_icon'] == 'groups' and page['show_in_nav']
    assert app.json('/api/v1/pages/about', cookie=False)[2]['dock_icon'] == 'info'
    assert app.request('/friends', web=True)[0] == 200
    assert b'href="/friends"' in app.request('/', web=True)[2]
    assert b'/friends</loc>' in app.request('/sitemap.xml', web=True)[2]
    assert app.json(queue, cookie=False)[0] == 401
    assert app.request('/admin/friend-requests', web=True)[0] == 302
    assert app.json(queue)[2]['items'] == []

    guest = {'name':'河岸笔记', 'description':'沿河的独立写作', 'url':'HTTPS://River.Example:443'}
    guest_cookie = 'sloray_csrf=' + app.csrf
    def apply(data, source='127.0.0.10', path=submit):
        return app.request(path, method='POST', body=data, csrf=app.csrf, cookie=guest_cookie,
                           headers={'X-Real-IP':source})[0]
    assert app.request(submit, method='POST', body=guest)[0] == 403
    assert apply(guest | {'url':'file:///tmp/site'}) == 422
    assert apply(guest, path='/api/v1/pages/about/friend-requests') == 404
    assert apply(guest) == 201
    assert apply(guest | {'url':'https://river.example/'}) == 409
    assert app.json(public)[2] == page
    item = app.json(queue)[2]['items'][0]
    assert item['url'] == 'https://river.example/' and len(item['groups']) == 1
    approve = {'decision':'approve', 'page_version':page['version'], 'block_index':item['groups'][0]['index']}
    route = queue + '/' + item['id']
    assert app.json(route, 'PUT', approve, csrf=False)[0] == 403
    assert app.json(route, 'PUT', approve | {'block_index':0})[0] == 422

    # The admin changes both section order and appearance with a request outstanding.
    design = page['design']
    group = design['blocks'].pop(1)
    design['blocks'] += [
        {'kind':'markdown','text':'## 章节\n\n扩展段落'},
        {'kind':'action','label':'返回首页','url':'/'},
        {'kind':'embed','title':'交互示例','html':'<output></output>','css':'output{color:teal}',
         'ts':"const count: number = 7; document.querySelector('output')!.textContent = String(count)",'height':160},
        group,
    ]
    edited = page | {'body_md':'## 章节\n\n主正文', 'design':design, 'editor_note':'仅站长可见'}
    assert app.json(edit, 'PUT', edited)[0] == 200
    assert app.json(route, 'PUT', approve)[0] == 409
    item = app.json(queue)[2]['items'][0]
    assert item['groups'][0] == {'title':group['title'], 'index':5}
    review_page = app.request('/admin/friend-requests', web=True, cookie=app.cookie)
    assert review_page[0] == 200 and guest['name'] in review_page[2].decode()
    form = {'id':item['id'],'group':5,'version':item['page_version'],'csrf_token':app.csrf,'decision':'approve'}
    assert app.request('/admin/friend-requests', web=True, cookie=app.cookie, form=form)[0] == 303
    assert app.json(route, 'PUT', approve)[0] == 409
    assert app.json(queue)[2]['items'] == []
    assert app.json(queue+'?status=approved')[2]['items'][0]['id'] == item['id']
    assert apply(guest, source='127.0.0.11') == 409
    for n in range(5):
        assert apply(guest, source='127.0.0.44') == 409
    assert apply(guest, source='127.0.0.44') == 429
    result = app.json(public, cookie=False)[2]
    assert 'editor_note' not in result and result['design']['blocks'][5]['items'][0]['name'] == guest['name']
    assert result['version'] == item['page_version'] + 1
    history = app.json(edit + '/revisions')[2]['items']
    assert history[0]['design'] == design and history[0]['editor_note'] == edited['editor_note']
    html = app.request('/friends', web=True)[2].decode()
    for marker in ['id="章节"', 'id="page:3:章节"', 'sandbox="allow-scripts"', 'title="交互示例"',
                   'href="https://river.example/"', guest['description']]:
        assert marker in html, marker
    assert html.index('主正文') < html.index('扩展段落') and '仅站长可见' not in html
    assert any(hit['slug'] == 'friends' for hit in app.json('/api/v1/search?q=河岸笔记')[2]['items'])

    assert apply({'name':'另一站', 'url':'https://second.example/'}, source='127.0.0.12') == 201
    rejected = app.json(queue)[2]['items'][0]['id']
    assert app.json(queue+'/'+rejected,'PUT',{'decision':'reject'})[0] == 204
    assert app.json(queue+'?status=rejected')[2]['items'][0]['id'] == rejected
    assert app.json(public)[2] == result
    # An older editor can still write Markdown without sending a design object.
    legacy = {k:v for k,v in result.items() if k != 'design'}
    response = app.json(edit, 'PUT', legacy | {'status':'draft','body_md':'旧客户端更新'})
    assert response[0] == 200 and response[2]['design'] == result['design']
    assert apply(guest, source='127.0.0.13') == 404
    assert app.request('/friends', web=True)[0] == 404
    print('PASS 友链默认导航及关于图标、访客申请、网址去重、后台审核、拒绝及撤回')
    print('PASS 旧版本审批保留申请、按最新分组收录、修订与索引、组合页面 SSR、旧客户端保留区块')
