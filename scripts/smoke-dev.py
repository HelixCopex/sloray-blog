#!/usr/bin/env python3
"""从发布形态的开发包启动 Axum，验证同源资源和已生成的 Markdown。"""
import os
import re
import subprocess
from smoke_support import App, ROOT

with App() as app:
    status, _, post = app.json("/api/v1/admin/posts", "POST", {
        "slug": "dev-smoke", "title": "开发服务器测试", "status": "published",
        "body_md": "## 开发模式 Markdown\n\n**真实内容**\n\n<script>alert(1)</script>",
    })
    assert status == 201
    assert app.json('/api/v1/admin/posts', 'POST', {
        'slug': 'markdown-sample', 'title': '河岸观测手记', 'status': 'published',
        'body_md': (ROOT / 'tests/fixtures/markdown-sample-zh.md').read_text(),
    })[0] == 201
    process = app.start_web()
    env = app.env
    assert app.request("/healthz", web=True)[0] == 200
    assert app.request("/readyz", web=True)[0] == 200
    status, _, body = app.request("/api/v1/posts", web=True)
    assert status == 200 and "dev-smoke" in body.decode()
    status, _, body = app.request("/setup", web=True)
    assert status in (302, 303), status  # 完成初始化后关闭向导。
    status, headers, _ = app.request("/login", web=True)
    assert status == 200 and "set-cookie" in headers
    assert app.request("/admin/settings", web=True)[0] in (302, 303)
    status, _, body = app.request('/admin/settings', cookie=app.cookie, web=True)
    html = body.decode()
    assert status == 200 and '<site-dock ' in html and 'admin-chrome' in html and 'settings-dock' not in html
    token = re.search(r'name="csrf_token"[^>]*value="([a-f0-9]{64})"', html).group(1)
    status, headers, _ = app.request('/admin/settings', cookie=app.cookie, web=True,
        form={'_section': 'site', 'site_name': '开发设置绑定', 'version': 1, 'csrf_token': token},
        headers={'Origin': f'http://127.0.0.1:{app.web_port}'})
    assert status == 303 and headers['location'] == '/admin/settings?saved=site'
    assert app.json('/api/v1/admin/settings')[2]['identity']['site_name'] == '开发设置绑定'
    status, _, body = app.request("/posts/dev-smoke", web=True)
    html = body.decode()
    assert status == 200 and "<strong>真实内容</strong>" in html
    assert "<script>alert(1)</script>" not in html
    version = post["version"]
    status, _, _ = app.json(f"/api/v1/admin/posts/{post['id']}", "PUT", {
        "slug": "dev-smoke", "title": "开发服务器测试", "status": "published",
        "body_md": "**修改即时可见**", "version": version,
    })
    assert status == 200
    assert "<strong>修改即时可见</strong>" in app.request("/posts/dev-smoke", web=True)[2].decode()
    assert process.poll() is None
    subprocess.run([os.environ.get('NODE_BIN', 'node'), str(ROOT / 'web/scripts/markdown-navigation.mjs')],
                   env=env | {'SLORAY_BROWSER_URL': f'http://127.0.0.1:{app.web_port}'}, check=True)
    print("PASS Axum 开发页面、同源 API/登录/探针、设置公共布局/原生提交、Markdown 清洗与内容即时更新")
