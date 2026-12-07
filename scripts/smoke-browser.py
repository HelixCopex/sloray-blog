#!/usr/bin/env python3
"""真实数据库与 SSR，使用隔离同源代理运行 Chromium 交互和 axe 审计。"""
import http.client
import http.server
import importlib.util
import json
import os
import pathlib
import subprocess
import threading
import time
from smoke_support import App, ROOT
from comment_fixtures import reader_session
from search_fixtures import seed_search_content

def load(name, file):
    spec = importlib.util.spec_from_file_location(name, file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module

objects_module = load('objects', ROOT/'scripts/fake-objects.py')
# 创建 PNG，不导入会执行媒体测试的 smoke-media.py。
import struct
import zlib
def png():
    def chunk(k,b): return struct.pack('>I',len(b))+k+b+struct.pack('>I',zlib.crc32(k+b))
    pixels = b''.join(b'\0'+b''.join(bytes((0x33,0x66,0x99) if (x//20+y//20)%2 else (0xe7,0xbc,0x80)) for x in range(400)) for y in range(200))
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',400,200,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(pixels))+chunk(b'IEND',b'')

with objects_module.Objects() as objects, App() as app:
    config=json.loads((app.root/'config.json').read_text())
    config |= {'s3':{'endpoint':objects.url,'region':'auto','access_key_id':'test-key','secret_access_key':'test-secret'},'media_public_bucket':'test-public','media_public_base_url':objects.url+'/test-public'}
    (app.root/'config.json').write_text(json.dumps(config))
    time.sleep(2.2)
    seed_search_content(app)
    assert app.json('/api/v1/admin/posts','POST',{'slug':'browser-seed','title':'浏览器测试文章','summary':'在文字与交互之间，留出阅读的空间。','body_md':'# 中文浏览器导航测试\n\n文字留在这里。\n\n```js\nconst reading = true;\n```','status':'published'})[0]==201
    sample = (ROOT / 'tests/fixtures/markdown-sample-zh.md').read_text()
    assert app.json('/api/v1/admin/posts', 'POST', {
        'slug': 'markdown-sample', 'title': '河岸观测手记', 'body_md': sample, 'status': 'published',
    })[0] == 201
    tall_diagram = 'flowchart TD\n' + '\n'.join(f'  A{i}[观测站点 {i}] --> A{i+1}[观测站点 {i+1}]' for i in range(20))
    assert app.json('/api/v1/admin/posts', 'POST', {
        'slug': 'mermaid-pan', 'title': '图表滚动测试', 'status': 'published',
        'body_md': '# 图表滚动\n\n' + ('图表周围的正文。\n\n' * 6) + '```mermaid\n' + tall_diagram + '\n```\n\n' + ('继续阅读页面正文。\n\n' * 30),
    })[0] == 201
    paragraphs = ('在阅读中留出呼吸的空间，让文字沿着清晰的路径展开。' * 8 + '\n\n') * 12
    guide = '# 第一章\n\n' + paragraphs + '## 细节与注释\n\n' + paragraphs + '# 第二章\n\n' + paragraphs + '# 第三章\n\n' + paragraphs
    assert app.json('/api/v1/admin/posts','POST',{'slug':'toc-guide','title':'阅读随动指南','body_md':guide,'status':'published'})[0]==201
    assert app.json('/api/v1/admin/pages','POST',{'slug':'toc-page','title':'页面阅读指南','body_md':guide,'status':'published','show_in_nav':False,'nav_order':0})[0]==201
    numbered = '\n\n'.join(heading + '\n\n' + paragraphs for heading in [
        '## 起始小节', '### 先行细节', '# 第一章', '## 第一节：较长的父章节标题换行后仍应保持树形连线连续',
        '### 细节甲', '### 细节乙', '### 细节丙', '# 第二章', '### 跳级细节与较长的章节标题：检查标题换行后编号是否保持对齐',
    ])
    assert app.json('/api/v1/admin/posts','POST',{'slug':'toc-numbering','title':'章节编号指南','body_md':numbered,'status':'published'})[0]==201
    images = ('# 图片聚焦\n\n![横图](/test-focus.png){width=400 height=200 placeholder=#206090,#102030}\n\n'
              '占位之后的正文。\n\n![竖图](/test-portrait.png){width=200 height=400}\n\n'
              '[![带链接的图](/test-focus.png){width=400 height=200}](/about)')
    assert app.json('/api/v1/admin/posts','POST',{'slug':'image-focus','title':'图像加载指南','body_md':images,'status':'published'})[0]==201
    assert app.json('/api/v1/admin/posts','POST',{'slug':'image-deferred','title':'超大图加载测试','status':'published','body_md':
                    '![超大图](/lightbox-original.svg){width=19200 height=10800 thumbnail=/lightbox-preview.png}\n\n'
                    '![没有缩略图](/lightbox-failed.svg){width=19200 height=10800 placeholder=#206090,#102030}\n\n'
                    '![缩略图损坏](/lightbox-broken-original.svg){width=19200 height=10800 thumbnail=/lightbox-broken.png}'})[0]==201
    app.start_web()
    class Proxy(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_args): pass
        def forward(self):
            rust=self.path.startswith(('/api/', '/login', '/logout', '/setup', '/healthz', '/readyz'))
            conn=http.client.HTTPConnection('127.0.0.1',app.api_port if rust else app.web_port,timeout=30)
            body=self.rfile.read(int(self.headers.get('Content-Length','0')))
            headers={k:v for k,v in self.headers.items() if k.lower() not in ('connection','accept-encoding')}
            conn.request(self.command,self.path,body,headers)
            result=conn.getresponse()
            data=result.read()
            self.send_response(result.status)
            for k,v in result.getheaders():
                if k.lower() not in ('transfer-encoding','connection','content-length'): self.send_header(k,v)
            self.send_header('Content-Length',str(len(data)))
            self.end_headers()
            if self.command!='HEAD':
                try: self.wfile.write(data)
                except (BrokenPipeError, ConnectionResetError): pass
            conn.close()
        do_GET=do_HEAD=do_POST=do_PUT=do_DELETE=forward
    server=http.server.ThreadingHTTPServer(('127.0.0.1',0),Proxy)
    thread=threading.Thread(target=server.serve_forever,daemon=True); thread.start()
    stopped=threading.Event()
    def worker():
        while not stopped.wait(1):
            subprocess.run([str(ROOT/'target/debug/sloray'),'worker','--once'],env=app.env,check=True,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
    worker_thread=threading.Thread(target=worker,daemon=True); worker_thread.start()
    image=app.root/'cover.png'; image.write_bytes(png())
    try:
        env=app.env|{'SLORAY_BROWSER_URL':f'http://127.0.0.1:{server.server_port}','SLORAY_BROWSER_IMAGE':str(image),
                     'SLORAY_TEST_REVISIONS':os.environ.get('SLORAY_TEST_REVISIONS',''),
                     'SLORAY_TEST_DOCK':os.environ.get('SLORAY_TEST_DOCK',''),
                     'SLORAY_TEST_MOTION':os.environ.get('SLORAY_TEST_MOTION',''),
                     'SLORAY_TEST_SETTINGS':os.environ.get('SLORAY_TEST_SETTINGS','')}
        env['SLORAY_TEST_COMMENT_READER'] = reader_session(app)
        env['SLORAY_TEST_DIALOGS'] = os.environ.get('SLORAY_TEST_DIALOGS', '')
        env['SLORAY_TEST_MARKDOWN'] = os.environ.get('SLORAY_TEST_MARKDOWN', '')
        env['SLORAY_TEST_PERFORMANCE'] = os.environ.get('SLORAY_TEST_PERFORMANCE', '')
        env['SLORAY_TEST_SEARCH'] = os.environ.get('SLORAY_TEST_SEARCH', '')
        env['SLORAY_TEST_MEDIA'] = os.environ.get('SLORAY_TEST_MEDIA', '')
        env['SLORAY_TEST_ACCOUNT'] = os.environ.get('SLORAY_TEST_ACCOUNT', '')
        env['SLORAY_TEST_THEMES'] = os.environ.get('SLORAY_TEST_THEMES', '')
        if os.environ.get('SLORAY_TEST_DISCUSSION') == 'only':
            app.sql("""INSERT INTO comments(id,post_id,guest_name,body_md,body_format,status)
                 SELECT gen_random_uuid(),p.id,'测试读者','**引用测试** ![替代文本](https://image.invalid/test) <img src=x> [链接](javascript:alert)','markdown_v1','approved'
                 FROM posts p CROSS JOIN generate_series(1,2) WHERE p.slug='browser-seed'""")
            app.sql("""UPDATE comments SET guest_email_hash=decode(repeat('01',32),'hex');
                UPDATE comments SET github_id=11,email_verified_at=now(),personal_website_url='https://visitor.example/notes'
                WHERE id=(SELECT id FROM comments ORDER BY id LIMIT 1)""")
            # A separate article has an actual 2×2 WebP avatar in local storage.
            app.sql("""INSERT INTO comments(id,post_id,guest_name,body_md,status,personal_website_url,avatar_bytes)
                SELECT gen_random_uuid(),id,'摄影读者','摄影笔记','approved','https://visitor.example/photos',
                decode('UklGRhwAAABXRUJQVlA4TBAAAAAvAUAAAAdQsihy/wMR0f8A','base64')
                FROM posts WHERE slug='image-focus'""")
            config['public_site_url'] = env['SLORAY_BROWSER_URL']
            config['github_oauth'] = {'client_id': 'browser-fixture', 'client_secret': 'browser-fixture'}
            (app.root/'config.json').write_text(json.dumps(config))
            time.sleep(2.2)
            subprocess.run([os.environ.get('NODE_BIN','node'),str(ROOT/'web/scripts/discussion-browser.mjs')],env=env,check=True)
        elif os.environ.get('SLORAY_TEST_ZEN') != 'only':
            subprocess.run([os.environ.get('NODE_BIN','node'),str(ROOT/'web/scripts/browser-test.mjs')],env=env,check=True)
        if os.environ.get('SLORAY_TEST_ZEN') in ('1', 'only'):
            subprocess.run([os.environ.get('NODE_BIN','node'),str(ROOT/'web/scripts/zen-browser.mjs')],env=env,check=True)
    finally:
        stopped.set(); worker_thread.join(timeout=40)
        server.shutdown(); server.server_close(); thread.join()
