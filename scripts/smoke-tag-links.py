#!/usr/bin/env python3
"""标签改址、历史地址与可见性在真实文章写入及 PostgreSQL 事务中的行为。"""
from concurrent.futures import ThreadPoolExecutor
from html.parser import HTMLParser
from urllib.parse import quote
from smoke_support import App, ROOT

with App(api_environment={"SLORAY_NATIVE_TAG_DETAIL_TEMPLATE_DIR": str(ROOT / "web/dist/server/native-shell")}) as app:
    def post(slug, tags, status="published"):
        article = {"slug": slug, "title": slug, "body_md": "正文", "status": status, "tags": tags}
        result, _, record = app.json("/api/v1/admin/posts", "POST", article)
        assert result == 201, (result, record)
        return article, record

    def rename(tag, previous, target, **kwargs):
        return app.json(f"/api/v1/admin/tags/{tag['id']}", "PUT",
                        {"slug": target, "previous_slug": previous}, **kwargs)

    article, first = post("first", ["摄影", "日记"])
    _, draft = post("draft-only", ["隐藏"], "draft")
    _, second = post("second", ["摄影"])
    _, doomed = post("doomed", ["摄影", "只删一次"], "draft")
    assert app.json(f"/api/v1/admin/posts/{doomed['id']}", "DELETE", {"version": doomed["version"]})[0] == 204
    assert [t["name"] for t in app.json("/api/v1/admin/tags?q=只删一次")[2]["items"]] == []
    assert [t["name"] for t in app.json("/api/v1/admin/tags?q=摄影")[2]["items"]] == ["摄影"]
    assert app.sql("SELECT count(*) FROM tag_links WHERE slug='只删一次'") == '0'
    print("PASS 删除文章后仅回收没有其他未删除文章使用的标签，共享标签保留")
    photo, diary = (next(tag for tag in first["tags"] if tag["name"] == name) for name in ("摄影", "日记"))
    assert app.json("/api/v1/admin/tags", cookie=False)[0] == 401
    assert [t["name"] for t in app.json("/api/v1/admin/tags?q=隐藏")[2]["items"]] == ["隐藏"]
    assert app.json("/api/v1/tags/by-slug/隐藏", cookie=False)[0] == 404
    assert rename(photo, "摄影", "photo", cookie=False)[0] == 401
    assert rename(photo, "摄影", "photo", csrf=False)[0] == 403
    assert rename(photo, "摄影", "../path")[0] == 422
    assert rename(photo, "摄影", "日记")[0] == 409
    first_page = app.json("/api/v1/posts?tag=摄影&limit=1", cookie=False)[2]
    assert first_page["next_cursor"] and first_page["items"][0]["id"] == second["id"]
    directory = app.json("/api/v1/tag-directory?limit=1", cookie=False)[2]
    assert len(directory["items"]) == 1 and directory["next_cursor"]
    assert rename(photo, "摄影", "photo")[0] == 200
    directory_next = app.json("/api/v1/tag-directory?limit=1&cursor=" + directory["next_cursor"], cookie=False)[2]
    assert directory_next["next_cursor"] is None
    assert {t["id"] for t in directory["items"] + directory_next["items"]} == {diary["id"], photo["id"]}
    live_directory = app.json("/api/v1/tag-directory", cookie=False)[2]["items"]
    assert {t["slug"] for t in live_directory} == {"photo", "日记"}
    assert rename(photo, "摄影", "photo")[0] == 200
    assert rename(photo, "摄影", "another")[0] == 409
    assert rename(photo, "photo", "photography")[0] == 200
    assert rename(diary, "日记", "photo")[0] == 409
    assert rename(photo, "photography", "photo")[0] == 200
    for path in ("摄影", "photo", "photography"):
        status, _, tag = app.json("/api/v1/tags/by-slug/" + path, cookie=False)
        assert status == 200 and tag == photo | {"slug": "photo"}
        page = app.json(f"/api/v1/posts?tag={path}&cursor={first_page['next_cursor']}", cookie=False)[2]
        assert [p["id"] for p in page["items"]] == [first["id"]]
    for equivalent in (["摄影", "日记"], ["photo", "日记"], ["photography", "日记", "摄影"]):
        result, _, unchanged = app.json(f"/api/v1/admin/posts/{first['id']}", "PUT",
                                        article | {"version": first["version"], "tags": equivalent})
        assert result == 200 and unchanged["version"] == first["version"]
    assert len(app.json("/api/v1/tags", cookie=False)[2]) == 2
    print("PASS 管理员鉴权及 CSRF、验证与冲突、历史路径及游标、别名保存不产生重复标签或修订")

    with ThreadPoolExecutor(max_workers=2) as pool:
        races = [pool.submit(rename, photo, "photo", "one-owner"), pool.submit(rename, diary, "日记", "one-owner")]
        assert sorted(f.result()[0] for f in races) == [200, 409]
    claimed = app.json("/api/v1/tags/by-slug/one-owner", cookie=False)[2]
    assert rename(claimed, "one-owner", "photo" if claimed["id"] == photo["id"] else "日记")[0] == 200
    app.sql("""DO $$ BEGIN
      BEGIN INSERT INTO tags(id,slug,name) VALUES(gen_random_uuid(),'one-owner','other tag');
      RAISE EXCEPTION 'legacy writer stole a reserved path';
      EXCEPTION WHEN unique_violation THEN NULL; END;
    END $$""")
    with ThreadPoolExecutor(max_workers=2) as pool:
        edit = pool.submit(rename, diary, "日记", "simultaneous")
        write = pool.submit(app.json, "/api/v1/admin/posts", "POST", {
            "slug": "simultaneous-post", "title": "race", "body_md": "正文",
            "status": "published", "tags": ["simultaneous"]})
        edit_status, write_status = edit.result()[0], write.result()[0]
    assert (edit_status, write_status) in ((200, 201), (200, 409), (409, 201))
    if write_status == 409:
        _, concurrent = post("simultaneous-post", ["simultaneous"])
    else:
        concurrent = write.result()[2]
    owner = app.json("/api/v1/tags/by-slug/simultaneous", cookie=False)[2]
    assert concurrent["tags"] == [owner]
    if edit_status == 200:
        assert owner["id"] == diary["id"]
    print("PASS 两个标签并发抢占同一路径、与文章新增标签并发及旧写入均保持路径唯一")

    app.sql("""INSERT INTO tags(id,slug,name)
               SELECT gen_random_uuid(), '目录-'||n, '目录-'||n FROM generate_series(1,75) n""")
    seen, after = set(), None
    for size in (30, 30, 15):
        query = "/api/v1/admin/tags?q=目录" + ("&after=" + after if after else "")
        status, _, batch = app.json(query)
        ids = {tag["id"] for tag in batch["items"]}
        assert status == 200 and len(ids) == size and not seen.intersection(ids)
        seen.update(ids)
        after = batch["next_after"]
    assert not after and len(seen) == 75
    assert app.json("/api/v1/tags/by-slug/目录-75", cookie=False)[0] == 404
    print("PASS 后台筛选 75 个标签，连续三页无遗漏或重复；未关联公开文章的标签不可访问")

    app.start_web()
    for web in (False, True):
        for old in ("摄影", "photography"):
            status, headers, _ = app.request("/tags/" + old + "?cursor=" + first_page["next_cursor"], web=web)
            assert status == 301 and headers["location"] == "/tags/photo?cursor=" + first_page["next_cursor"]
            assert headers["cache-control"] == "no-store"
        current_page = "/tags/photo?cursor=" + first_page["next_cursor"]
        status, headers, html = app.request(current_page, web=web)
        assert status == 200 and f'rel="canonical" href="http://localhost:4321{current_page}"' in html.decode()
        assert headers["cache-control"] == "no-store" and b'href="/posts/first"' in html and b'href="/posts/second"' not in html
        for path in ("/tags/隐藏", "/tags/not-found"):
            status, headers, html = app.request(path, web=web)
            assert status == 404 and headers["cache-control"] == "no-store"
            assert b"data-bare" in html and "这个标签没有公开文章".encode() in html
        status, _, html = app.request("/tags/photo", web=web)
        assert status == 200 and "标签：摄影" in html.decode()
        assert b'<article class="post-card card-filled">' in html
        assert b'href="/posts/first"' in html and b'href="/posts/second"' in html
        assert app.request("/tags/photo?cursor=invalid", web=web)[0] == 422
    sitemap = app.request("/sitemap.xml", web=True)[2].decode()
    assert "/tags/photo</loc>" in sitemap and "/tags/photography</loc>" not in sitemap
    assert "/tags/" + quote("隐藏") not in sitemap
    assert app.request("/admin/tags", web=True)[0] == 302
    assert "标签管理" in app.request("/admin/tags", cookie=app.cookie, web=True)[2].decode()
    print("PASS 服务端标签页面显示名称、旧地址直接 301 并保留分页、站点地图只收录当前公开地址")

    # Legacy imports can have a descriptive display name that was never a valid article key.
    app.sql("""INSERT INTO tags(id,slug,name) VALUES(gen_random_uuid(),'legacy-key','Light Study')""")
    input_post, imported = post("imported-tag", ["legacy-key"])
    tag = imported["tags"][0]
    assert rename(tag, "legacy-key", "light-study")[0] == 200
    path = f"/admin/posts/{imported['id']}"
    class Editor(HTMLParser):
        tag_field = None
        def handle_starttag(self, name, attrs):
            fields = dict(attrs)
            if name == "input" and fields.get("id") == "tags":
                self.tag_field = fields["value"]

    editor = Editor()
    status, _, html = app.request(path, cookie=app.cookie, web=True)
    assert status == 200
    editor.feed(html.decode())
    assert editor.tag_field == "light-study" and "Light Study（light-study）" in html.decode()
    result, _, saved = app.json("/api/v1" + path, "PUT",
                                input_post | {"tags": editor.tag_field.split(", "), "version": imported["version"]})
    assert result == 200 and saved["version"] == imported["version"]
    assert saved["tags"] == [tag | {"slug": "light-study"}]
    public = app.json("/api/v1/posts/imported-tag", cookie=False)[2]
    assert public["tags"] == saved["tags"]
    assert app.sql("SELECT count(*) FROM tags WHERE slug IN ('legacy-key','Light Study','light-study')") == '1'
    print("PASS 导入标签的显示名含空格且不同于原始链接名：编辑器回填可保存的地址，标签 ID 和修订版本保持不变")
