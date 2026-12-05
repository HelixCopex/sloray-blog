#!/usr/bin/env python3
"""Verify real publication and enforce zero Markdown parses on the public SSR path."""
from datetime import datetime, timedelta, timezone
import concurrent.futures
import hashlib
import json
import os
import re
import subprocess
from smoke_support import App, ROOT

entry = ROOT / "web/dist/server/render-worker.mjs"

with App(api_environment={"SLORAY_NATIVE_ARTICLE_TEMPLATE_DIR": str(entry.parent / "native-shell")}) as app:
    def cli(*args, check=True):
        run = subprocess.run([str(app.binary), *args, "--entry", str(entry)], env=app.env,
                             capture_output=True, text=True)
        if check:
            assert run.returncode == 0, run.stderr
        return run.returncode

    def public(slug):
        return app.json("/api/v1/posts/" + slug, cookie=False)

    def fragments(keys):
        status, _, data = app.json("/api/v1/render-artifacts/read", "POST", {"keys": keys}, cookie=False, csrf=False)
        assert status == 200, data
        return data["items"]

    post = dict(slug="render-old", title="RenderOldTitle", body_md="# OldHeading\n\n**old-body**", status="published", tags=["old-tag"])
    status, _, saved = app.json("/api/v1/admin/posts", "POST", post)
    assert status == 201, saved
    pid = saved["id"]
    status, _, first = app.json("/api/v1/posts/render-old/comments", "POST", {"body_md":"**old-comment**","as_site_account":True})
    assert status == 201, first
    page = dict(slug="render-page", title="Blocks", summary="", body_md="# BODY", status="published",
                show_in_nav=False, nav_order=1, design={"width":"reading","header":"plain","blocks":[
                    {"kind":"body"},{"kind":"markdown","text":"## Extra\n\nA **block**"}]})
    assert app.json("/api/v1/admin/pages","POST",page)[0] == 201
    legacy = app.start_web(upstreams=f"http://127.0.0.1:{app.api_port}")
    old_html = app.request("/posts/render-old",web=True)[2]
    old_page = app.request("/render-page",web=True)[2]
    assert b'<strong>old-body</strong>' in old_html and b'<strong>old-comment</strong>' in old_html
    legacy_status, legacy_headers, _ = app.request("/posts/render-old")
    assert legacy_status == 501 and legacy_headers["cache-control"] == "no-store"
    legacy.terminate()
    legacy.wait(timeout=10)
    app.processes.remove(legacy)
    cli("render","prepare")
    assert cli("render","activate",check=False) != 0
    cli("render-worker","--once")
    cli("render","activate")
    key = public("render-old")[2]["render_key"]
    ck = public("render-old/comments")[2]["items"][0]["render_key"]
    assert set(fragments([key,ck])) == {key,ck}
    response = app.request("/api/v1/posts/render-old", headers={"x-sloray-render-manifest":"1"})
    assert json.loads(response[2])["body_md"] == "" and public("render-old")[2]["body_md"] == post["body_md"]
    events = app.root / "fragment-events"
    app.start_web(upstreams=f"http://127.0.0.1:{app.api_port}", extra_env={
        "NODE_OPTIONS":"--import="+str(ROOT/"scripts/smoke-render-guard.mjs"), "SLORAY_TEST_RENDER_EVENTS":str(events)})
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as executor:
        reads = list(executor.map(lambda _:app.request("/posts/render-old",web=True), range(8)))
    assert all(status == 200 and html == old_html for status, _, html in reads)
    assert app.request("/render-page",web=True)[2] == old_page
    # Lazy render chunks may never be loaded on the public path. Confirm both
    # declarations match the tripwire in this exact build, even in that case.
    patterns = set()
    for chunk in (app.root / "dist/server/chunks").glob("*.mjs"):
        patterns.update(re.findall(r"function (renderArticle|commentMarkdown)\([^\n]*\) \{", chunk.read_text()))
    assert patterns == {"renderArticle", "commentMarkdown"} and "guard installed" in events.read_text()
    reads_of_key = [line for line in events.read_text().splitlines() if line.startswith('[') and key in json.loads(line)]
    assert 1 <= len(reads_of_key) <= 2, reads_of_key
    etag = reads[0][1]["etag"]
    assert app.request("/posts/render-old",web=True,headers={"If-None-Match":etag})[0] == 304
    status, headers, native = app.request("/posts/render-old")
    assert status == 200 and headers["cache-control"] == "public, no-cache"
    assert b"<strong>old-body</strong>" in native and b"<strong>old-comment</strong>" in native
    assert b"application/ld+json" in native and b"data-heading-id=" in native
    assert b"__SLORAY_" not in native and b"<!--sl:slot:" not in native
    native_etag = headers["etag"]
    assert native_etag == '"' + hashlib.sha256(native).hexdigest() + '"'
    assert native_etag != response[1]["etag"]
    status, cached_headers, body = app.request("/posts/render-old", headers={"If-None-Match": native_etag})
    assert status == 304 and not body and cached_headers["etag"] == native_etag
    native_admin = app.request("/posts/render-old", cookie=app.cookie)[2]
    assert b"/admin/posts/" + pid.encode() in native_admin and b"/admin/posts/" + pid.encode() not in native
    subprocess.run([os.environ.get("NODE_BIN", "node"), str(ROOT / "web/scripts/native-article-browser.mjs"),
                    f"http://127.0.0.1:{app.api_port}", f"http://127.0.0.1:{app.web_port}"], check=True)
    print("PASS legacy and persisted HTML agree; cold, concurrent, hot, page and 304 requests tolerate disabled Markdown parsers")
    post.update(slug="render-new", title="RenderNewTitle", body_md="**intermediate**", tags=["new-tag"])
    status, headers, saved = app.json("/api/v1/admin/posts/"+pid,"PUT",post|{"version":saved["version"]})
    assert status == 200 and headers["x-sloray-render-state"] == "pending"
    post["body_md"] = "**final-text**"
    status, _, saved = app.json("/api/v1/admin/posts/"+pid,"PUT",post|{"version":saved["version"]})
    assert public("render-new")[0] == 404 and public("render-old")[2]["title"] == "RenderOldTitle"
    assert app.json("/api/v1/posts?tag=new-tag",cookie=False)[2]["items"] == []
    for web in (False, True):
        assert b"RenderOldTitle" in app.request("/rss.xml", web=web)[2]
        assert b"/posts/render-new" not in app.request("/sitemap.xml", web=web)[2]
    cli("render-worker","--once")
    assert public("render-old")[0] == 404 and public("render-new")[2]["title"] == "RenderNewTitle"
    assert b"RenderNewTitle" in app.request("/rss.xml")[2]
    assert b"/posts/render-new" in app.request("/sitemap.xml")[2]
    assert b"<strong>final-text</strong>" in app.request("/posts/render-new",web=True)[2]
    assert b"<strong>final-text</strong>" in app.request("/posts/render-new")[2]
    assert key not in fragments([key])
    status, headers, second = app.json("/api/v1/posts/render-new/comments","POST",{"body_md":"second","as_site_account":True})
    assert status == 202 and headers["x-sloray-render-state"] == "pending", (status,headers,second)
    assert len(public("render-new/comments")[2]["items"]) == 1
    cli("render-worker","--once")
    assert len(public("render-new/comments")[2]["items"]) == 2
    assert app.json("/api/v1/admin/comments/"+first["id"],"PUT",{"status":"spam"})[0] == 204
    assert ck not in fragments([ck]) and len(public("render-new/comments")[2]["items"]) == 1
    current = public("render-new")[2]["render_key"]
    last_etag = app.request("/posts/render-new",web=True)[1]["etag"]
    last_native_etag = app.request("/posts/render-new")[1]["etag"]
    assert app.json("/api/v1/admin/posts/"+pid,"PUT",post|{"version":saved["version"],"status":"draft"})[0] == 200
    assert public("render-new")[0] == 404 and not fragments([current])
    assert b"RenderNewTitle" not in app.request("/rss.xml")[2]
    assert b"/posts/render-new" not in app.request("/sitemap.xml")[2]
    assert app.request("/posts/render-new",web=True,headers={"If-None-Match":last_etag})[0] == 404
    status, headers, missing = app.request("/posts/render-new", headers={"If-None-Match": last_native_etag})
    assert status == 404 and headers["cache-control"] == "no-store" and "文章不存在".encode() in missing
    print("PASS interrupted worker, consecutive saves, slug/list/RSS cutover, comment creation/moderation and immediate withdrawal")

    scheduled = dict(slug="render-scheduled", title="Scheduled", body_md="**due**",
                     status="scheduled", published_at=(datetime.now(timezone.utc) + timedelta(hours=1)).isoformat())
    assert app.json("/api/v1/admin/posts", "POST", scheduled)[0] == 201
    cli("render-worker", "--once")
    assert public("render-scheduled")[0] == 404
    app.sql("UPDATE posts SET published_at=now()-interval '1 second' WHERE slug='render-scheduled'")
    subprocess.run([str(app.binary), "worker", "--once"], env=app.env, capture_output=True, check=True)
    assert public("render-scheduled")[0] == 404
    cli("render-worker", "--once")
    status, _, html = app.request("/posts/render-scheduled", web=True)
    assert status == 200 and b'<strong>due</strong>' in html
    print("PASS scheduled post appears only after its due time and completed public snapshot")
