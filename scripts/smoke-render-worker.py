#!/usr/bin/env python3
"""真实 Postgres 与独立 Node worker：回填、重试、迟到响应和租约恢复。"""
import json
import shutil
import subprocess
import time

from smoke_support import App, ROOT

BINARY = str(ROOT / "target/debug/sloray")


def wait(check):
    end = time.monotonic() + 15
    while time.monotonic() < end:
        if check():
            return
        time.sleep(0.05)
    raise AssertionError("等待渲染队列状态超时")


with App() as app:
    # Exercise the actual release tree, outside the checkout and node_modules.
    shutil.copytree(ROOT / "web/dist", app.root / "dist")
    ENTRY = app.root / "dist/server/render-worker.mjs"
    def cli(*args, success=True):
        cmd = subprocess.run([BINARY, *map(str, args)], env=app.env, capture_output=True, timeout=60)
        assert (cmd.returncode == 0) == success, (args[0:2], cmd.returncode, cmd.stderr.decode()[-300:])

    slug = "render-fencing"
    status, _, post = app.json("/api/v1/admin/posts", "POST",
                               {"slug": slug, "title": "渲染任务", "body_md": "first", "status": "published"})
    assert status == 201
    doc = post["id"]
    predicate = f"kind='post' AND document_id='{doc}'"
    body = f"SELECT body_md FROM render_public_posts WHERE id='{doc}'"

    def edit(text):
        app.sql(f"UPDATE posts SET body_md='{text}',version=version+1 WHERE id='{doc}'")

    cli("render", "prepare", "--entry", ENTRY)
    cli("render", "activate", "--entry", ENTRY, success=False)
    cli("render-worker", "--once", "--entry", ENTRY)
    cli("render", "activate", "--entry", ENTRY)
    assert app.sql(body) == "first"
    assert app.sql("SELECT count(*) FROM render_jobs") == "0"
    print("PASS 已发布存量经真实 Node 回填，未就绪不能提前启用")

    # A deterministic test double shares the advertised fingerprint, allowing
    # us to pause exactly between claiming an input and returning a result.
    version = (ENTRY.parent / "render-worker.version").read_text().strip()
    fixture = app.root / "controlled.mjs"
    fixture.write_text("""
import fs from 'node:fs';
import readline from 'node:readline';
import {fileURLToPath} from 'node:url';
const file = name => fileURLToPath(new URL(name, import.meta.url));
console.log(JSON.stringify({ready:true,renderer_version:VERSION}));
for await (const line of readline.createInterface({input:process.stdin})) {
  const {kind} = JSON.parse(line);
  if (fs.existsSync(file('fail'))) { console.log('{"error":"render_failed"}'); continue; }
  fs.writeFileSync(file('claimed'), '');
  const deadline = Date.now() + 20000;
  while (!fs.existsSync(file('release')) && Date.now()<deadline) {
    await new Promise(r => setTimeout(r,10));
  }
  console.log(JSON.stringify({manifest:{format:1,kind,blocks:[],stale_test:true},media_ids:[]}));
}
""".replace("VERSION", json.dumps(version)))

    edit("second")
    (app.root / "fail").touch()
    cli("render-worker", "--once", "--entry", fixture, success=False)
    assert app.sql(f"SELECT last_error FROM render_jobs WHERE {predicate}") == "render_failed"
    assert app.sql(body) == "first"
    cli("render", "disable", success=False)
    app.sql(f"UPDATE render_jobs SET available_at=now() WHERE {predicate}")
    (app.root / "fail").unlink()
    old = app.spawn([BINARY, "render-worker", "--once", "--entry", str(fixture)], app.env)
    wait((app.root / "claimed").exists)
    edit("newest")
    current = app.spawn([BINARY, "render-worker", "--entry", str(ENTRY)], app.env)
    wait(lambda: app.sql(body) == "newest")
    (app.root / "release").touch()
    assert old.wait(timeout=12) == 0
    assert app.sql("SELECT count(*) FROM render_artifacts WHERE manifest ? 'stale_test'") == "0"
    # Test processes that intentionally exit have already been reaped.
    current.terminate()
    current.wait(timeout=10)
    print("PASS 失败任务记录退避，旧正文继续可读；新代际已生效后拒绝迟到成品")

    (app.root / "release").unlink()
    (app.root / "claimed").unlink()
    edit("recovered")
    lost = app.spawn([BINARY, "render-worker", "--once", "--entry", str(fixture)], app.env)
    wait((app.root / "claimed").exists)
    lost.terminate()
    lost.wait(timeout=10)
    (app.root / "release").touch()
    assert app.sql(f"SELECT lease_token IS NOT NULL FROM render_jobs WHERE {predicate}") == "t"
    app.sql(f"UPDATE render_jobs SET lease_until=now()-interval '1 second' WHERE {predicate}")
    cli("render-worker", "--once", "--entry", ENTRY)
    assert app.sql(body) == "recovered"
    cli("render", "disable")
    print("PASS worker 中止后新进程接管过期租约；追平公开源后可安全退回旧读端")
