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


def process_port(process):
    """Find the owned listening socket even on v1.0.0, which logs the requested port (0)."""
    proc = Path('/proc') / str(process.pid)
    fds = set()
    for fd in (proc / 'fd').iterdir():
        try:
            target = os.readlink(fd)
        except FileNotFoundError:
            continue
        if target.startswith('socket:['):
            fds.add(target[8:-1])
    for line in (proc / 'net/tcp').read_text().splitlines()[1:]:
        fields = line.split()
        address, state, inode = fields[1], fields[3], fields[9]
        ip, port = address.split(':')
        if ip == '0100007F' and state == '0A' and inode in fds:
            return int(port, 16)
    return None


def check_http(process):
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    for _ in range(100):
        if process.poll() is not None:
            break
        try:
            if port := process_port(process):
                with opener.open(f'http://127.0.0.1:{port}/healthz', timeout=1) as response:
                    if response.status == 200:
                        return port
        except (OSError, urllib.error.URLError):
            pass
        time.sleep(0.1)
    raise RuntimeError(f'production entrypoint did not answer /healthz (exit={process.poll()})')


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def check_response(method, path, status, marker=None, *, port):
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


def node_free(release):
    marker = release / "deploy/render-profile"
    return marker.is_file() and marker.read_text().strip() == "rust-v1"


def smoke_renderer(release):
    binary = release / "bin/sloray"
    server = release / "web/dist/server"
    if node_free(release):
        # The signed package must not carry a JavaScript runtime payload.
        assert not list(server.glob("*.mjs")), "node-free package contains .mjs workers"
        assert not (server / "chunks").exists(), "node-free package contains renderer chunks"
        assert not (server / "entry.mjs").exists(), "node-free package contains an Astro entry"
        version = subprocess.check_output(
            [binary, "render-worker", "--print-version"], text=True, cwd=release,
        ).strip()
        assert re.fullmatch(r"[a-f0-9]{64}", version), version
        assert version == (server / "render-worker.version").read_text().strip()
        # The reader format is a positive integer the binary advertises; the
        # manifest contract below is what actually pins compatibility.
        assert re.fullmatch(r"[1-9][0-9]{0,3}", (server / "render-reader.format").read_text().strip())
        # The packaged binary must render without a database, config or Node.
        request = json.dumps({"kind": "post", "source": {"body_md": "# 验收\n\n**已生成**"}})
        ready, result = subprocess.check_output(
            [binary, "render-worker", "--worker"], input=request + "\n",
            cwd=release, text=True, timeout=30,
        ).splitlines()
        assert json.loads(ready) == {"ready": True, "renderer_version": version}
        assert "已生成" in "".join(json.loads(result)["manifest"]["blocks"][0]["parts"])
        return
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


def smoke_runtime(release):
    binary = release / "bin/sloray"
    server = release / "web/dist/server"
    smoke_renderer(release)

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
        ports = []
        for _ in range(2):
            process = subprocess.Popen([binary, "--config", config, "serve", "--bind", "127.0.0.1:0"],
                                       env=env, cwd=release, stdout=subprocess.DEVNULL)
            cleanup.callback(stop, process)
            port = check_http(process)
            ports.append(port)
            check_response("GET", "/", 200, b"home-masthead", port=port)
        assert ports[0] != ports[1]
        for method, path, status in (
            ('GET', '/readyz', 503), ('GET', '/admin/pages/new', 302),
            ('POST', '/admin/pages/preview', 302), ('POST', '/admin/preview', 401),
            ('POST', '/admin/image-source', 401), ('GET', '/native-shell/home.html', 404),
            ('GET', '/web/dist/server/entry.mjs', 404),
        ):
            check_response(method, path, status, port=ports[0])
        assert check_response('GET', '/admin/posts/new', 302, port=ports[0]).getheader('Location') == '/login'
        if node_free(release):
            print("PASS archive starts both Axum instances with the native renderer and no Node payload")
        else:
            print("PASS archive starts both Axum instances and private Markdown and embed workers without Astro HTTP")


if __name__ == "__main__":
    release = Path(sys.argv[1]).resolve()
    verify_binary(release, sys.argv[2])
    smoke_runtime(release)
