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


def check_response(method, path, status, marker=None, port=49180):
    with contextlib.closing(http.client.HTTPConnection("127.0.0.1", port, timeout=5)) as connection:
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
    embed = subprocess.check_output(
        ["node", server / "embed-worker.mjs", "--worker"],
        input=json.dumps({"html": "<p>preview</p>", "css": "", "ts": ""}) + "\n",
        cwd=release, text=True, timeout=30,
    ).splitlines()
    assert json.loads(embed[0]) == {"ready": True, "protocol": 1}
    assert "<p>preview</p>" in json.loads(embed[1])["srcdoc"]

    with contextlib.ExitStack() as cleanup:
        config = Path(cleanup.enter_context(tempfile.TemporaryDirectory())) / "not-initialized.json"
        env = {key: value for key, value in os.environ.items() if not key.startswith("SLORAY_")}
        profile = release / "deploy/web-profile"
        if profile.is_file():
            assert (release / "VERSION").read_text().strip() == "v1.0.0"
            assert (release / "COMMIT").read_text().strip() == "975eb44296eb236b91741cc74f5cfc9d2f41cf10"
            assert profile.read_text().strip() == "native-v1"
            env["SLORAY_NATIVE_WEB_DIR"] = str(server / "native-shell")
        else:
            assert not (server / "entry.mjs").exists()
            assert not (release / "deploy/systemd/sloray-web.service.in").exists()
        # Keep the uninitialized CLI's temporary setup token out of the test log.
        for port in (49180, 49181):
            address = f"127.0.0.1:{port}"
            process = subprocess.Popen([binary, "--config", config, "serve", "--bind", address],
                                       env=env, cwd=release, stdout=subprocess.DEVNULL)
            cleanup.callback(stop, process)
            check_http(process, f"http://{address}/healthz")
            check_response("GET", "/", 200, b"home-masthead", port=port)
        check_response("GET", "/", 200, b"home-masthead")
        check_response("GET", "/readyz", 503)
        assert check_response("GET", "/admin/posts/new", 302).getheader("Location") == "/login"
        check_response("GET", "/admin/pages/new", 302)
        check_response("POST", "/admin/pages/preview", 302)
        check_response("POST", "/admin/preview", 401)
        check_response("POST", "/admin/image-source", 401)
        check_response("GET", "/native-shell/home.html", 404)
        check_response("GET", "/web/dist/server/entry.mjs", 404)
        print("PASS archive starts both Axum instances and private Markdown and embed workers without Astro HTTP")


if __name__ == "__main__":
    release = Path(sys.argv[1]).resolve()
    verify_binary(release, sys.argv[2])
    smoke_runtime(release)
