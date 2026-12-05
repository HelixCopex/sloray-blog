#!/usr/bin/env python3
"""Exercise the native API and private Markdown worker without Astro HTTP."""
import contextlib
import http.client
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request


def check_http(process, url):
    for _ in range(50):
        if process.poll() is not None:
            break
        try:
            with urllib.request.urlopen(url, timeout=1) as response:
                if response.status == 200:
                    return
        except (OSError, urllib.error.URLError):
            time.sleep(0.2)
    raise RuntimeError(f"production entrypoint did not answer {url}")


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def check_response(method, path, status, marker=None):
    with contextlib.closing(http.client.HTTPConnection("127.0.0.1", 49180, timeout=5)) as connection:
        connection.request(method, path)
        response = connection.getresponse()
        body = response.read()
    assert response.status == status, (method, path, response.status)
    if marker is not None:
        assert marker in body, (method, path, marker)
    assert b"__SLORAY_" not in body and b"<!--sl:slot:" not in body, path
    return response


def verify_binary(release, version):
    binary = release / "bin/sloray"
    elf = subprocess.check_output(["readelf", "-h", "-V", binary], text=True)
    symbols = [tuple(map(int, pair)) for pair in re.findall(r"GLIBC_(\d+)\.(\d+)", elf)]
    assert "Advanced Micro Devices X86-64" in elf and symbols and max(symbols) <= (2, 36)
    assert subprocess.check_output([binary, "--version"], text=True).strip() == f"sloray {version}"


def smoke_runtime(release):
    binary = release / "bin/sloray"
    server = release / "web/dist/server"
    request = json.dumps({"kind": "post", "source": {"body_md": "# 验收\n\n**已生成**"}})
    ready, result = subprocess.check_output(
        ["node", server / "render-worker.mjs", "--worker"], input=request + "\n",
        cwd=release, text=True, timeout=30,
    ).splitlines()
    assert json.loads(ready)["renderer_version"] == (server / "render-worker.version").read_text().strip()
    assert "已生成" in "".join(json.loads(result)["manifest"]["blocks"][0]["parts"])

    with contextlib.ExitStack() as cleanup:
        config = Path(cleanup.enter_context(tempfile.TemporaryDirectory())) / "not-initialized.json"
        env = {key: value for key, value in os.environ.items() if not key.startswith("SLORAY_")}
        env["SLORAY_BIND_ADDR"] = "127.0.0.1:49180"
        profile = release / "deploy/web-profile"
        native = profile.is_file()
        if native:
            assert profile.read_text().strip() == "native-v1"
            env["SLORAY_NATIVE_WEB_DIR"] = str(server / "native-shell")
        # The uninitialized API logs a temporary setup token. It is not test evidence.
        process = subprocess.Popen([binary, "--config", config, "serve"], env=env, cwd=release,
                                   stdout=subprocess.DEVNULL)
        cleanup.callback(stop, process)
        check_http(process, "http://127.0.0.1:49180/healthz")
        if not native:
            # The shared builder also packages the older CD rehearsal baseline.
            web = subprocess.Popen(["node", server / "entry.mjs"], cwd=release, env=env | {
                "HOST": "127.0.0.1", "PORT": "49181", "NODE_ENV": "production",
                "SLORAY_API_INTERNAL_URLS": "http://127.0.0.1:49180",
            })
            cleanup.callback(stop, web)
            check_http(web, "http://127.0.0.1:49181/")
            print("PASS legacy archive starts its own Astro Web entrypoint")
            return
        check_response("GET", "/", 200, b"home-masthead")
        check_response("GET", "/readyz", 503)
        assert check_response("GET", "/admin/posts/new", 302).getheader("Location") == "/login"
        check_response("GET", "/admin/pages/new", 302)
        check_response("POST", "/admin/pages/preview", 302)
        check_response("POST", "/admin/preview", 401)
        check_response("POST", "/admin/image-source", 401)
        check_response("GET", "/native-shell/home.html", 404)
        check_response("GET", "/web/dist/server/entry.mjs", 404)
        print("PASS archive starts Axum native web and the Markdown worker without Astro HTTP")


if __name__ == "__main__":
    release = Path(sys.argv[1]).resolve()
    verify_binary(release, sys.argv[2])
    smoke_runtime(release)
