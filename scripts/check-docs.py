#!/usr/bin/env python3
"""Check relative Markdown links, image paths, and heading anchors.

External URLs are not fetched; this only verifies that local references resolve
to an existing file and, for Markdown targets, an existing heading anchor.
Run from the repository root. Uses only the Python standard library.
"""
import re
import subprocess
import sys
import unicodedata
from pathlib import Path
from urllib.parse import unquote

INLINE_LINK = re.compile(r"!?\[[^\]]*\]\(([^)\s]+)(?:\s+[\"'][^\"']*[\"'])?\)")
REFERENCE_LINK = re.compile(r"^\s{0,3}\[(?!\^)[^\]]+\]:\s*(\S+)")
HTML_SRC = re.compile(r"(?:src|href)=\"([^\"]+)\"")
HEADING = re.compile(r"^(#{1,6})\s+(.*?)\s*$")
FENCE = re.compile(r"^\s*(```|~~~)")
EXTERNAL = re.compile(r"^(?:[a-z][a-z0-9+.-]*:|//|#|/)", re.IGNORECASE)


def markdown_files():
    result = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "*.md"],
        check=True,
        capture_output=True,
        text=True,
    )
    return [Path(line) for line in result.stdout.splitlines() if line]


def slugify(text):
    text = re.sub(r"`([^`]*)`", r"\1", text)
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"<[^>]+>", "", text)
    text = re.sub(r"[*_~]", "", text)
    text = text.strip().lower()
    kept = []
    for char in text:
        category = unicodedata.category(char)
        if category[0] in "LN" or char in "-_ ":
            kept.append(char)
    return "".join(kept).replace(" ", "-")


def anchors(path):
    result = {}
    counts = {}
    inside_fence = False
    for line in path.read_text(encoding="utf-8").splitlines():
        if FENCE.match(line):
            inside_fence = not inside_fence
            continue
        if inside_fence:
            continue
        match = HEADING.match(line)
        if not match:
            continue
        base = slugify(match.group(2))
        if base not in counts:
            counts[base] = 0
            result[base] = None
        else:
            counts[base] += 1
            result[f"{base}-{counts[base]}"] = None
    return result


def link_targets(path):
    inside_fence = False
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if FENCE.match(line):
            inside_fence = not inside_fence
            continue
        if inside_fence:
            continue
        # Links written as inline code are examples, not references.
        prose = re.sub(r"`[^`]*`", "", line)
        targets = INLINE_LINK.findall(prose)
        reference = REFERENCE_LINK.match(line)
        if reference:
            targets.append(reference.group(1))
        targets.extend(HTML_SRC.findall(line))
        for target in targets:
            yield number, target


def check(files):
    errors = []
    anchor_cache = {}
    for path in files:
        if not path.is_file():
            continue
        for number, target in link_targets(path):
            if EXTERNAL.search(target):
                continue
            target = unquote(target.split("?", 1)[0])
            path_part, _, fragment = target.partition("#")
            if not path_part:
                continue
            resolved = (path.parent / path_part).resolve()
            try:
                resolved.relative_to(Path.cwd().resolve())
            except ValueError:
                errors.append(f"{path}:{number}: 链接越过仓库根目录：{target}")
                continue
            if not resolved.exists():
                errors.append(f"{path}:{number}: 目标不存在：{target}")
                continue
            if fragment and resolved.suffix == ".md":
                if resolved not in anchor_cache:
                    anchor_cache[resolved] = anchors(resolved)
                if fragment not in anchor_cache[resolved]:
                    errors.append(f"{path}:{number}: 锚点不存在：{target}")
    return errors


def main():
    files = markdown_files()
    errors = check(files)
    if errors:
        for error in errors:
            print(f"FAIL {error}", file=sys.stderr)
        return 1
    print(f"PASS 检查 {len(files)} 个 Markdown 文件的相对链接、图片路径与锚点")
    return 0


if __name__ == "__main__":
    sys.exit(main())
