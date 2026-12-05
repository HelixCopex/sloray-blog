#!/usr/bin/env python3
"""验证文章 API、鉴权、并发版本、SSR、XSS、SEO 与缓存撤回。"""
import json
import xml.etree.ElementTree as ET
from smoke_support import App

with App() as app:
    article = {"slug": "测试文章", "title": "文章 & 测试", "summary": "安全的摘要",
               "body_md": '# 正文\n\n**加粗**\n\n<script>window.pwned=true</script>\n<img src="x" onerror="alert(1)">\n\n[危险](javascript:alert(1))',
               "status": "draft", "tags": ["rust", "博客"], "lang": "zh"}
    assert app.json("/api/v1/admin/posts", "POST", article, cookie=False)[0] == 401
    assert app.json("/api/v1/admin/posts", "POST", article, csrf=False)[0] == 403
    status, _, post = app.json("/api/v1/admin/posts", "POST", article)
    assert status == 201, (status, post)
    # extractor 产生的拒绝也应遵守标准信封，不回显内部解析文本。
    bad_status,_,bad_body=app.request('/api/v1/admin/posts',method='POST',cookie=app.cookie,csrf=app.csrf,headers={'Content-Type':'application/json'})
    assert bad_status==400 and json.loads(bad_body)['error']['code']=='bad_request'
    assert app.json('/api/v1/admin/posts/not-a-uuid')[2]['error']['code']=='bad_request'
    identifier = post["id"]
    assert app.json("/api/v1/posts/测试文章", cookie=False)[0] == 404
    article |= {"status": "published", "version": 1}
    assert app.json(f"/api/v1/admin/posts/{identifier}", "PUT", article)[0] == 200
    assert app.json(f"/api/v1/admin/posts/{identifier}", "PUT", article)[0] == 409
    assert len(app.json(f"/api/v1/admin/posts/{identifier}/revisions")[2]["items"]) == 2
    assert app.json("/api/v1/posts?tag=rust", cookie=False)[2]["items"][0]["id"] == identifier
    assert {t["slug"] for t in app.json("/api/v1/tags", cookie=False)[2]} == {"rust", "博客"}
    print("PASS 文章创建/发布/标签/修订，未登录和缺少 CSRF 拒绝写入，旧版本更新返回 409")
    status, headers, _ = app.json("/api/v1/posts/测试文章", cookie=False)
    assert status == 200
    api_etag = headers["etag"]
    assert app.request("/api/v1/posts/测试文章", headers={"If-None-Match": headers["etag"]})[0] == 304
    legacy = app.legacy_author_cookie()
    assert app.request(f"/api/v1/admin/posts/{identifier}", cookie=legacy)[0] == 401
    assert app.request("/api/v1/admin/tags", cookie=legacy)[0] == 401
    print("PASS 历史作者会话无法访问文章和标签后台，公共详情支持 ETag/304")
    app.start_web()
    for path in ("/missing/path", "/missing-page"):
        status, _, missing = app.request(path, web=True)
        assert status == 404 and b'( ^_^ * )' in missing and b'data-bare' in missing, (path, status)
        assert b'fonts.googleapis.com' not in missing and b'fonts.gstatic.com' not in missing, path
    print("PASS 独立 404 视图保持错误状态，站点 HTML 不引用外部字体服务")
    status, headers, html = app.request("/posts/%E6%B5%8B%E8%AF%95%E6%96%87%E7%AB%A0", web=True)
    assert status == 200, status
    assert b'<strong>' in html and b'window.pwned' not in html and b'onerror=' not in html and b'javascript:' not in html
    assert b'application/ld+json' in html and b'BlogPosting' in html
    assert app.request("/posts/%E6%B5%8B%E8%AF%95%E6%96%87%E7%AB%A0", headers={"If-None-Match": headers["etag"]}, web=True)[0] == 304
    for path in ("/rss.xml", "/sitemap.xml"):
        status, astro_headers, body = app.request(path, web=True)
        assert status == 200
        assert identifier.encode() in body if path == "/rss.xml" else b'%E6%B5%8B' in body
        status, rust_headers, rust_body = app.request(path, headers={"Host": "other.invalid"})
        assert status == 200 and b"other.invalid" not in rust_body
        assert rust_headers["content-type"] == astro_headers["content-type"]
        assert rust_headers["cache-control"] == astro_headers["cache-control"] == "no-cache"
        assert ET.tostring(ET.fromstring(rust_body)) == ET.tostring(ET.fromstring(body)), path
    assert app.request("/admin/posts", web=True)[0] == 302
    assert app.request("/admin/posts", cookie=app.cookie, web=True)[0] == 200
    print("PASS 无 node_modules 的 SSR 发布包、内网 API 故障切换、Markdown 清洗、SEO、后台登录和 HTML ETag")
    article["status"], article["version"] = "draft", 2
    assert app.json(f"/api/v1/admin/posts/{identifier}", "PUT", article)[0] == 200
    assert app.request("/api/v1/posts/测试文章", headers={"If-None-Match": api_etag})[0] == 404
    assert app.request("/posts/%E6%B5%8B%E8%AF%95%E6%96%87%E7%AB%A0", headers={"If-None-Match": headers["etag"]}, web=True)[0] == 404
    assert identifier.encode() not in app.request("/rss.xml")[2]
    assert b"%E6%B5%8B%E8%AF%95%E6%96%87%E7%AB%A0" not in app.request("/sitemap.xml")[2]
    assert app.json(f"/api/v1/admin/posts/{identifier}", "DELETE", {"version": 3})[0] == 204
    assert app.json(f"/api/v1/admin/posts/{identifier}")[0] == 404
    assert app.json("/api/v1/admin/tags")[2]["items"] == []
    print("PASS 撤回后旧 ETag 不会返回 304；软删除后后台和公开接口不可见，无文章使用的标签同步回收")

    article = {"slug": "credits", "title": "翻译", "body_md": "正文", "status": "published"}
    status, _, first = app.json("/api/v1/admin/posts", "POST", article)
    assert status == 201 and (first["source_kind"], first["license_code"], first["license_version"]) == ("original", "by-nc-sa", "4.0")
    path = "/api/v1/admin/posts/" + first["id"]
    update = article | {"version": first["version"], "source_kind": "translation", "source_author": "作者", "source_url": "https://example.com/original"}
    for invalid in ({"source_author": " "}, {"source_title": "字" * 201}, {"source_url": "javascript:void(0)"},
                    {"source_url": "https://user@example.com/"}, {"license_code": "other"},
                    {"license_code": "by", "license_version": "0.0"}, {"source_kind": "unknown"}):
        assert app.json(path, "PUT", update | invalid)[0] == 422, invalid
    status, _, translated = app.json(path, "PUT", update)
    assert status == 200 and translated["license_code"] == "unspecified" and translated["license_version"] is None
    credit = {"source_kind": "reprint", "source_title": "原文", "license_code": "by-sa", "license_version": "2.5"}
    status, _, sourced = app.json(path, "PUT", update | credit | {"version": translated["version"]})
    assert status == 200 and sourced["version"] == translated["version"] + 1
    assert all(sourced[key] == val for key, val in credit.items())
    # Older clients (including image backfill) omit all attribution keys.
    legacy = article | {"version": sourced["version"]}
    assert app.json(path, "PUT", legacy)[2]["version"] == sourced["version"]
    status, _, saved = app.json(path, "PUT", legacy | {"summary": "旧客户端更新"})
    assert status == 200
    public = app.json("/api/v1/posts/credits", cookie=False)[2]
    assert all(public[key] == val for key, val in (credit | {"source_author": "作者", "source_url": "https://example.com/original"}).items())
    status, _, original = app.json(path, "PUT", article | {"version": saved["version"], "source_kind": "original"})
    assert status == 200 and all(original[key] is None for key in ("source_title", "source_author", "source_url"))
    assert (original["license_code"], original["license_version"]) == ("by-nc-sa", "4.0")
    status, _, historic = app.json(path, "PUT", article | {"version": original["version"], "license_version": "1.0"})
    assert status == 200 and historic["license_version"] == "1.0"
    status, _, translation = app.json(path, "PUT", update | {"version": historic["version"], "license_code": "by-nd"})
    assert status == 200 and (translation["license_code"], translation["license_version"]) == ("by-nd", "4.0")
    status, _, old_source = app.json(path, "PUT", update | {"version": translation["version"], "license_version": "2.0"})
    assert status == 200 and old_source["license_version"] == "2.0"
    status, _, original = app.json(path, "PUT", article | {"version": old_source["version"], "source_kind": "original", "license_code": "by-sa"})
    assert status == 200 and (original["license_code"], original["license_version"]) == ("by-sa", "4.0")
    print("PASS 原创与外部来源互换重置默认许可，显式声明的协议采用新来源的版本")
    print("PASS 许可与来源验证、第三方作品默认待声明、旧客户端与无变更保存、历史版本和公开署名")
