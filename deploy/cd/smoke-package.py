#!/usr/bin/env python3
"""Exercise the three production entrypoints from a standalone archive."""
import contextlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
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


def main():
    release = Path(sys.argv[1]).resolve()
    version = sys.argv[2]
    binary = release / "bin/sloray"
    elf = subprocess.check_output(["readelf", "-h", "-V", binary], text=True)
    symbols = [tuple(map(int, pair)) for pair in re.findall(r"GLIBC_(\d+)\.(\d+)", elf)]
    assert "Advanced Micro Devices X86-64" in elf and symbols and max(symbols) <= (2, 36)
    assert subprocess.check_output([binary, "--version"], text=True).strip() == f"sloray {version}"

    server = release / "web/dist/server"
    request = json.dumps({"kind": "post", "source": {"body_md": "# 验收\n\n**已生成**"}})
    ready, result = subprocess.check_output(
        ["node", server / "render-worker.mjs", "--worker"], input=request + "\n",
        cwd=release, text=True, timeout=30,
    ).splitlines()
    assert json.loads(ready)["renderer_version"] == (server / "render-worker.version").read_text().strip()
    assert "已生成" in "".join(json.loads(result)["manifest"]["blocks"][0]["parts"])

    with contextlib.ExitStack() as cleanup:
        for args, env, port, path in (
            ([binary, "--config", release.parent / "not-initialized.json", "serve"],
             {"SLORAY_BIND_ADDR": "127.0.0.1:49180"}, 49180, "/healthz"),
            (["node", server / "entry.mjs"],
             {"HOST": "127.0.0.1", "PORT": "49181", "NODE_ENV": "production",
              "SLORAY_API_INTERNAL_URLS": "http://127.0.0.1:49180"}, 49181, "/"),
        ):
            process = subprocess.Popen(args, env=os.environ | env, cwd=release)
            cleanup.callback(stop, process)
            check_http(process, f"http://127.0.0.1:{port}{path}")


if __name__ == "__main__":
    main()
