#!/usr/bin/env python3
"""Persisted render queue with the in-process renderer: backfill, gating, leases.

The renderer is part of the binary now, so this test deliberately passes a
bogus `--entry` path to prove the old deployment flags are accepted and ignored.
"""
import subprocess

from smoke_support import App, ROOT

with App() as app:
    BINARY = str(app.binary)
    MISSING_ENTRY = "/nonexistent/render-worker.mjs"

    def cli(*args, success=True):
        cmd = subprocess.run([BINARY, *map(str, args)], env=app.env, capture_output=True, timeout=60)
        assert (cmd.returncode == 0) == success, (args[0:2], cmd.returncode, cmd.stderr.decode()[-300:])

    slug = "render-fencing"
    status, _, post = app.json("/api/v1/admin/posts", "POST",
                               {"slug": slug, "title": "渲染任务", "body_md": "first", "status": "published"})
    assert status == 201
    doc = post["id"]
    body = f"SELECT body_md FROM render_public_posts WHERE id='{doc}'"

    # Compatibility: old deploy scripts still pass a Node entry path. The native
    # renderer ignores it, even when the path does not exist.
    cli("render", "prepare", "--entry", MISSING_ENTRY)
    cli("render", "activate", "--entry", MISSING_ENTRY, success=False)
    cli("render-worker", "--once", "--entry", MISSING_ENTRY)
    cli("render", "activate", "--entry", MISSING_ENTRY)
    assert app.sql(body) == "first"
    assert app.sql("SELECT count(*) FROM render_jobs") == "0"
    print("PASS 已发布存量经原生回填；未就绪不能提前启用；旧 --entry 参数被接受并忽略")

    # A job whose lease expired is reclaimed by the next worker run, exactly the
    # recovery path an interrupted renderer used to need.
    post.update(body_md="second")
    status, _, saved = app.json(f"/api/v1/admin/posts/{doc}", "PUT", post | {"version": post["version"]})
    assert status == 200
    predicate = f"kind='post' AND document_id='{doc}'"
    app.sql(f"UPDATE render_jobs SET lease_token=gen_random_uuid(), lease_until=now()-interval '1 second' WHERE {predicate}")
    cli("render-worker", "--once", "--entry", MISSING_ENTRY)
    assert app.sql(body) == "second"
    print("PASS 过期租约由下一次原生 worker 接管并发布最新正文")
