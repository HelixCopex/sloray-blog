#!/usr/bin/env python3
"""Local production-build SSR capacity comparison in a disposable PostgreSQL database."""
import argparse
import concurrent.futures
from collections import Counter
import hashlib
import http.client
import json
import math
import os
import pathlib
import platform
import subprocess
import threading
import time
from datetime import datetime, timezone

from smoke_support import App, ROOT, port

API_TRACE = {"RUST_LOG": "warn,sqlx::pool::acquire=trace", "SLORAY_LOG_FORMAT": "json"}


def quantiles(values):
    ordered = sorted(values)
    def percentile(fraction):
        return round(ordered[math.ceil(len(ordered) * fraction) - 1], 4) if ordered else None
    return {"n": len(ordered), "p50_ms": percentile(.50), "p95_ms": percentile(.95)}


def fetch(target, path):
    connection = http.client.HTTPConnection("127.0.0.1", target, timeout=45)
    try:
        connection.request("GET", path)
        response = connection.getresponse()
        status = response.status
        body = response.read()
        return status, len(body)
    finally:
        connection.close()


def rss(pid):
    try:
        for line in pathlib.Path(f"/proc/{pid}/status").read_text().splitlines():
            if line.startswith("VmRSS:"):
                return int(line.split()[1])
    except (FileNotFoundError, ProcessLookupError):
        pass
    return 0


def descendants(pid):
    children = set()
    for entry in pathlib.Path(f"/proc/{pid}/task").glob("*/children"):
        try:
            children.update(int(child) for child in entry.read_text().split())
        except (FileNotFoundError, ProcessLookupError):
            pass
    return children


def cpu_ticks(pid):
    try:
        fields = pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(") ", 1)[1].split()
        return int(fields[11]) + int(fields[12])
    except (FileNotFoundError, ProcessLookupError):
        return 0


def snapshot(ssr, worker):
    children = descendants(worker.pid)
    node = sum(rss(pid) for pid in children)
    parent = rss(worker.pid)
    return {"ssr": rss(ssr.pid), "worker_rust": parent, "worker_children": node,
            "worker_total": parent + node}, sum(cpu_ticks(pid) for pid in children)


def pool_metrics(log, offset):
    values = []
    with open(log, "rb") as stream:
        stream.seek(offset)
        for raw in stream:
            if b'acquired_after_secs' not in raw:
                continue
            try:
                line = json.loads(raw)
                if line.get("target") == "sqlx::pool::acquire":
                    values.append(1000 * float(line["fields"]["acquired_after_secs"]))
            except (KeyError, ValueError):
                continue
    return quantiles(values)


def measure(requests, clients, ssr, worker, logs):
    # Correlate acquisition events by process and byte range; never copy SQL, headers or URLs from API logs.
    offsets = [p.stat().st_size for p in logs]
    peak, start_ticks = snapshot(ssr, worker)
    stop = threading.Event()
    def sample():
        while not stop.wait(.1):
            usage, _ = snapshot(ssr, worker)
            for key, value in usage.items():
                peak[key] = max(peak[key], value)
    sampler = threading.Thread(target=sample, daemon=True)
    sampler.start()
    def send(req):
        tag, target, path = req
        start = time.perf_counter_ns()
        try:
            status, size = fetch(target, path)
        except (OSError, http.client.HTTPException) as error:
            status, size = type(error).__name__, 0
        return {"route": tag, "status": status, "ms": round((time.perf_counter_ns() - start) / 1e6, 4), "bytes": size}
    try:
        start = time.perf_counter()
        with concurrent.futures.ThreadPoolExecutor(max_workers=clients) as pool:
            rows = list(pool.map(send, requests))
        elapsed = time.perf_counter() - start
    finally:
        stop.set()
        sampler.join()
    last, end_ticks = snapshot(ssr, worker)
    for key, value in last.items():
        peak[key] = max(peak[key], value)
    successes = [row for row in rows if row["status"] == 200]
    return {"clients": clients, "total": len(rows), "success": len(successes),
            "statuses": dict(Counter(str(row["status"]) for row in rows)), "seconds": round(elapsed, 6),
            "successful_rps": round(len(successes) / elapsed, 3), **quantiles([row["ms"] for row in successes]),
            "rss_sampled_peak_kib": peak, "worker_child_cpu_ms": round(1000 * (end_ticks - start_ticks) / os.sysconf("SC_CLK_TCK"), 2),
            "pool_acquire": {f"api{i + 1}": pool_metrics(path, off) for i, (path, off) in enumerate(zip(logs, offsets))},
            "samples": rows}


def checked(app, path, method, data, status):
    code, _, value = app.json(path, method, data)
    if code != status:
        raise RuntimeError(f"{method} {path.split('?')[0]} returned {code}")
    return value


def stop_process(app, process):
    process.terminate()
    process.wait(timeout=30)
    app.processes.remove(process)


def wait_for(check, seconds, label, processes=()):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if any(p.poll() is not None for p in processes):
            raise RuntimeError(f"{label}: subprocess exited")
        if check():
            return
        time.sleep(.035)
    raise RuntimeError(f"{label}: timeout")


def file_hash(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def run(args, result):
    entry = ROOT / "web/dist/server/render-worker.mjs"
    sample = (ROOT / "docs/markdown-sample.md").read_text()
    big = sample * 12
    result.update({"method": "HTTP/1.1 loopback, new connection per anonymous GET, closed-loop; success=200; nearest-rank",
                   "node": subprocess.check_output([os.environ.get("NODE_BIN", "node"), "-v"], text=True).strip(),
                   "system": platform.platform(), "cpu_count": os.cpu_count(), "renderer": entry.with_name("render-worker.version").read_text().strip(),
                   "binary_sha256": file_hash(args.binary),
                   "sample_sha256": hashlib.sha256(sample.encode()).hexdigest(), "article_bytes": len(sample.encode()),
                   "long_draft_bytes_approx": len(big.encode()), "rounds": args.rounds, "requests_per_case": args.requests,
                   "pg": None, "runs": [], "cleanup": "pending"})
    app = App(binary=args.binary, api_environment=API_TRACE)
    try:
        with app:
            result["database"] = app.name
            result["pg"] = app.sql("SHOW server_version")
            cli = lambda *cmd: subprocess.run([str(app.binary), *cmd, "--entry", str(entry)], env=app.env, check=True,
                                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=300)
            # The setup service starts without a config; restart it like an installed instance
            # so both probes use the configured JSON subscriber and instrumented PostgreSQL pool.
            stop_process(app, app.processes[0])
            api1 = app.spawn([str(app.binary), "serve", "--bind", f"127.0.0.1:{app.api_port}"], app.env | API_TRACE)
            log1 = pathlib.Path(app.logs[-1].name)
            app.wait(lambda: fetch(app.api_port, "/readyz")[0] == 200)
            api2port = port()
            api2 = app.spawn([str(app.binary), "serve", "--bind", f"127.0.0.1:{api2port}"], app.env | API_TRACE)
            app.wait(lambda: fetch(api2port, "/readyz")[0] == 200)
            logs = [log1, pathlib.Path(app.logs[-1].name)]
            for number, (target, log) in enumerate(zip([app.api_port, api2port], logs), 1):
                offset = log.stat().st_size
                if fetch(target, "/api/v1/posts?limit=1")[0] != 200:
                    raise RuntimeError(f"API {number} readiness read failed")
                wait_for(lambda: pool_metrics(log, offset)["n"] > 0, 5, f"API {number} acquisition trace")

            posts = "/api/v1/admin/posts"
            def post(slug, body, status="published"):
                return {"slug": slug, "title": slug, "body_md": body, "status": status, "tags": []}
            checked(app, posts, "POST", post("bench-hot", sample), 201)
            checked(app, "/api/v1/posts/bench-hot/comments", "POST", {"body_md": "**cached comment**", "as_site_account": True}, 201)
            checked(app, "/api/v1/admin/pages", "POST", {"slug": "bench-page", "title": "Bench page", "summary": "",
                    "body_md": sample, "status": "published", "show_in_nav": False, "nav_order": 20}, 201)
            for i in range(args.requests):
                checked(app, posts, "POST", post(f"bench-tail-{i}", f"{sample}\n\nTail {i}."), 201)
            drafts = [checked(app, posts, "POST", post(f"bench-draft-{i}", "Draft", "draft"), 201) for i in range(3)]
            cli("render", "prepare")
            worker = app.spawn([str(app.binary), "render-worker", "--entry", str(entry)], app.env)
            def empty():
                return app.sql("SELECT count(*) FROM render_jobs") == "0"
            wait_for(empty, 300, "initial backfill", (worker,))
            active = False
            for iteration in range(args.rounds):
                order = ["legacy", "active"] if iteration % 2 == 0 else ["active", "legacy"]
                for mode in order:
                    if active != (mode == "active"):
                        cli("render", "activate" if mode == "active" else "disable")
                        active = mode == "active"
                    primary = [app.api_port, api2port] if iteration % 2 == 0 else [api2port, app.api_port]
                    ssr = app.start_web(upstreams=",".join(f"http://127.0.0.1:{p}" for p in primary))
                    row = {"round": iteration + 1, "mode": mode, "ssr_primary": 1 if primary[0] == app.api_port else 2, "cases": {}}
                    result["runs"].append(row)
                    hot = ("article_html", app.web_port, "/posts/bench-hot")
                    page = ("page_html", app.web_port, "/bench-page")
                    mixed = [hot, page, ("home_html", app.web_port, "/"),
                             ("article_api2", api2port, "/api/v1/posts/bench-hot"),
                             ("comments_api2", api2port, "/api/v1/posts/bench-hot/comments"),
                             ("list_api1", app.api_port, "/api/v1/posts?limit=20")]
                    for trace in [hot, page] * 4 + mixed:
                        if fetch(trace[1], trace[2])[0] != 200:
                            raise RuntimeError(f"warmup failed: {trace[0]}")
                    def record(name, items):
                        data = measure(items, 8, ssr, worker, logs)
                        row["cases"][name] = data
                        print(iteration + 1, mode, name, data["success"], "/", data["total"],
                              "rps", data["successful_rps"], "p95_ms", data["p95_ms"], flush=True)
                    record("hot", [hot] * args.requests)
                    record("cold_unique", [("article_html", app.web_port, f"/posts/bench-tail-{i}") for i in range(args.requests)])
                    record("mixed", [mixed[i % len(mixed)] for i in range(args.requests)])
                    def save(pair):
                        index, draft = pair
                        data = post(draft["slug"], f"{big}\n{mode} {iteration} {index}", "draft")
                        updated = checked(app, f"{posts}/{draft['id']}", "PUT", data | {"version": draft["version"]}, 200)
                        draft["version"] = updated["version"]
                    with concurrent.futures.ThreadPoolExecutor(max_workers=len(drafts)) as writers:
                        futures = [writers.submit(save, pair) for pair in enumerate(drafts)]
                        wait_for(lambda: app.sql("SELECT EXISTS(SELECT FROM render_jobs WHERE lease_token IS NOT NULL)") == "t",
                                 45, "background render lease", (worker, api1, api2))
                        record("hot_during_background", [hot] * args.requests)
                        for future in futures:
                            future.result()
                    wait_for(empty, 180, "background completion", (worker,))
                    stop_process(app, ssr)
    finally:
        if hasattr(app, "name"):
            result["cleanup"] = ("confirmed_dropped" if app.sql(f"SELECT count(*) FROM pg_database WHERE datname='{app.name}'", app.base) == "0"
                                 else "still_present")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=pathlib.Path)
    parser.add_argument("--binary", type=pathlib.Path, default=ROOT / "target/release/sloray")
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--requests", type=int, default=48)
    args = parser.parse_args()
    if args.rounds < 3 or args.requests < 20:
        parser.error("use at least 3 rounds and 20 requests per case")
    args.binary = args.binary.resolve()
    result = {"started_utc": datetime.now(timezone.utc).isoformat()}
    try:
        run(args, result)
        failures = [name for row in result["runs"] for name, case in row["cases"].items() if case["success"] != case["total"]]
        if failures:
            raise RuntimeError(f"HTTP failures in {failures}")
        for row in result["runs"]:
            pools = row["cases"]["mixed"]["pool_acquire"]
            if any(not metrics["n"] for metrics in pools.values()):
                raise RuntimeError("missing SQLx acquisition samples on a mixed-workload API")
    finally:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(result | {"finished_utc": datetime.now(timezone.utc).isoformat()}, ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
