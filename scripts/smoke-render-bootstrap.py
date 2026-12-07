#!/usr/bin/env python3
"""First-install worker waits for setup, then enables initial snapshots without operator commands."""
from pathlib import Path
import subprocess

from smoke_support import App, ROOT


with App(native=True, auto_render=False) as app:
    entry = ROOT / "web/dist/server/render-worker.mjs"
    # The bootstrap worker reports the fingerprint compiled into the native
    # binary. A reference build's version stamp belongs to the Node oracle and
    # must not be used as the expected active version.
    version = subprocess.check_output(
        [str(app.binary), "render-worker", "--print-version"], text=True
    ).strip()
    command = [str(app.binary), "render-worker", "--bootstrap", "--entry", str(entry)]
    created, _, _ = app.json("/api/v1/admin/posts", "POST", {
        "slug": "first-install", "title": "首次安装", "body_md": "**首份公开成品**",
        "status": "published",
    })
    assert created == 201
    assert app.sql("SELECT active_version IS NULL FROM render_control") == "t"

    config = app.root / "worker-config.json"
    env = app.env | {"SLORAY_CONFIG_FILE": str(config)}
    worker = app.spawn(command, env)
    # Setup persists the config only after completing the database migration.
    pending = config.with_suffix(".tmp")
    pending.touch(mode=0o600)
    pending.write_bytes(Path(app.env["SLORAY_CONFIG_FILE"]).read_bytes())
    pending.replace(config)
    app.wait(lambda: app.sql("SELECT active_version FROM render_control") == version)
    code, _, body = app.request("/posts/first-install")
    assert code == 200 and "<strong>首份公开成品</strong>" in body.decode(), code
    worker.terminate()
    worker.wait(timeout=10)
    app.processes.remove(worker)

    subprocess.run([str(app.binary), "render", "disable", "--entry", str(entry)],
                   env=app.env, check=True, capture_output=True)
    app.spawn(command, env)
    app.wait(lambda: app.sql("""SELECT EXISTS (SELECT FROM pg_stat_activity
        WHERE datname=current_database() AND lower(query) LIKE 'listen%sloray_render%')""") == "t")
    assert app.sql("SELECT active_version IS NULL AND previous_version IS NOT NULL FROM render_control") == "t"

print("PASS fresh Axum setup automatically publishes Markdown, without undoing operator disable")
