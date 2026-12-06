#!/usr/bin/env python3
"""Classify changed paths so CI only runs the jobs a change can affect.

The full check matrix still runs on `main` pushes and on manual
`workflow_dispatch`. On `dev` pushes and pull requests, docs-only changes skip
the heavy jobs while code, frontend, and deployment changes select the related
jobs.
"""
import argparse
import os
import re
import subprocess
import sys

BACKEND = re.compile(
    r"^(crates/|src/|Cargo\.toml$|Cargo\.lock$|rust-toolchain\.toml$|"
    r"rustfmt\.toml$|deny\.toml$|scripts/|docs/api/|\.github/actions/)"
)
FRONTEND = re.compile(r"^(web/|scripts/|docs/api/|package\.json$|pnpm-lock\.yaml$)")
DEPLOY = re.compile(r"^(deploy/|scripts/|\.github/workflows/|\.github/actions/)")
DOCS = re.compile(
    r"(\.md$|^docs/|^LICENSE$|^\.github/ISSUE_TEMPLATE/|"
    r"^\.github/PULL_REQUEST_TEMPLATE\.md$)"
)
CONTRACT = re.compile(r"^docs/api/")


def changed_files(event, before, base, head):
    """Return changed paths, or None when every job should run."""
    if event == "workflow_dispatch":
        return None
    if event == "pull_request":
        if not base or not head:
            return None
        args = ["git", "diff", "--name-only", f"{base}...{head}"]
    else:
        if not before or set(before) == {"0"}:
            return None
        args = ["git", "diff", "--name-only", f"{before}..{head}"]
    try:
        result = subprocess.run(args, check=True, capture_output=True, text=True)
    except (OSError, subprocess.CalledProcessError):
        # A missing ref or shallow history must not silently skip coverage.
        return None
    return [line for line in result.stdout.splitlines() if line]


def classify(files):
    if files is None:
        return {"backend": True, "frontend": True, "browser_integration": True, "deploy": True, "docs_only": False}
    if not files:
        return {"backend": False, "frontend": False, "browser_integration": False, "deploy": False, "docs_only": True}
    flags = {"backend": False, "frontend": False, "deploy": False}
    docs_only = True
    for path in files:
        recognized = False
        if BACKEND.search(path):
            flags["backend"] = True
            recognized = True
        if FRONTEND.search(path):
            flags["frontend"] = True
            recognized = True
        if DEPLOY.search(path):
            flags["deploy"] = True
            recognized = True
        is_doc = bool(DOCS.search(path)) and not CONTRACT.search(path)
        if is_doc:
            recognized = True
        else:
            docs_only = False
        if not recognized:
            # Unknown path: run the whole matrix instead of silently skipping.
            flags.update(backend=True, frontend=True, deploy=True)
            docs_only = False
    # Shell sources, client assets, patches and build configuration all feed
    # the same release. Exercise the Axum/browser integration when they change.
    browser_integration = any(path.startswith('web/') and not DOCS.search(path) for path in files)
    return {**flags, "browser_integration": browser_integration, "docs_only": docs_only}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--event", required=True)
    parser.add_argument("--before", default="")
    parser.add_argument("--base", default="")
    parser.add_argument("--head", required=True)
    args = parser.parse_args()
    files = changed_files(args.event, args.before, args.base, args.head)
    flags = classify(files)
    print(
        f"changed files: {len(files) if files is not None else 'all (manual/first push)'}",
        file=sys.stderr,
    )
    lines = [f"{key}={'true' if value else 'false'}" for key, value in flags.items()]
    output = os.environ.get("GITHUB_OUTPUT")
    if output:
        with open(output, "a", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
    for line in lines:
        print(line)
    return 0


if __name__ == "__main__":
    sys.exit(main())
