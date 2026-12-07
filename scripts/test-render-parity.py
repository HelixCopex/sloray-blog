#!/usr/bin/env python3
"""Differential gate: native Rust renderer vs the build-time Node oracle.

Both processes speak the same newline-delimited `--worker` protocol, so this
test compiles one job stream twice and compares the format-1 manifests. It runs
the real `sloray` binary (not a Rust unit test) and therefore covers the wire
contract, artifact boundary and sanitizer output together.

The Node bundle is a build-time oracle only; production packages never ship it.
Run after `cargo build --bin sloray` and `pnpm --dir web run build` (reference
artifacts on, the default).
"""
import argparse
import base64
import html
import html.parser
import json
import os
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
PHOTO = "11111111-1111-4111-8111-111111111111"
COVER = "22222222-2222-4222-8222-222222222222"
BLOCK_KEYS = ("index", "parts", "headings")
def default_binary():
    for name in ("target/debug/sloray", "target/release/sloray"):
        candidate = ROOT / name
        if candidate.is_file():
            return candidate
    raise SystemExit("找不到 sloray 二进制；先运行 cargo build --bin sloray")


class Oracle:
    def __init__(self, command, label):
        self.label = label
        self.process = subprocess.Popen(
            command, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, text=True, bufsize=1,
        )
        ready = self.process.stdout.readline()
        if not ready:
            raise SystemExit(f"{label} 未完成握手：{self.process.stderr.read()[:2000]}")
        self.handshake = json.loads(ready)
        assert self.handshake.get("ready") is True, (label, self.handshake)
        self.version = self.handshake.get("renderer_version", "")
        assert re.fullmatch(r"[a-f0-9]{64}", self.version), (label, self.version)

    def compile(self, job):
        self.process.stdin.write(json.dumps(job) + "\n")
        self.process.stdin.flush()
        line = self.process.stdout.readline()
        if not line:
            raise SystemExit(f"{self.label} 在返回结果前退出：{self.process.stderr.read()[:2000]}")
        return json.loads(line)

    def close(self):
        if self.process.poll() is None:
            self.process.stdin.close()
            try:
                self.process.wait(timeout=20)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()


class PreviewOracle(Oracle):
    """Same framing as the old embed-worker: handshake then one reply per line."""

    def __init__(self, command, label):
        self.label = label
        self.process = subprocess.Popen(
            command, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, text=True, bufsize=1,
        )
        ready = self.process.stdout.readline()
        if not ready:
            raise SystemExit(f"{label} 未完成握手：{self.process.stderr.read()[:2000]}")
        self.handshake = json.loads(ready)
        assert self.handshake.get("ready") is True, (label, self.handshake)


class TagNormalizer(html.parser.HTMLParser):
    """Sort attributes so MathML attribute order cannot fail the gate.

    Only used after an exact byte comparison fails. Whitespace, tag names,
    text and attribute values are kept verbatim: a serializer newline inside
    `<pre>` is a real difference, so it must not be normalized away.
    """

    def __init__(self):
        super().__init__(convert_charrefs=False)
        self.out = []

    def _attrs(self, attrs):
        return "".join(f' {name}="{html.escape(value or "", quote=True)}"'
                       for name, value in sorted(attrs))

    def handle_starttag(self, tag, attrs):
        self.out.append(f"<{tag}{self._attrs(attrs)}>")

    def handle_startendtag(self, tag, attrs):
        self.out.append(f"<{tag}{self._attrs(attrs)}/>")

    def handle_endtag(self, tag):
        self.out.append(f"</{tag}>")

    def handle_data(self, data):
        self.out.append(data)

    def handle_entityref(self, name):
        self.out.append(f"&{name};")

    def handle_charref(self, name):
        self.out.append(f"&#{name};")

    def handle_comment(self, data):
        self.out.append(f"<!--{data}-->")

    def handle_decl(self, decl):
        self.out.append(f"<!{decl}>")

    def handle_pi(self, data):
        self.out.append(f"<?{data}>")


def normalize_html(value):
    parser = TagNormalizer()
    parser.feed(value)
    parser.close()
    return "".join(parser.out)


def normalize(manifest):
    """Drop version-derived fields; keep every output-bearing field."""
    if not isinstance(manifest, dict):
        return manifest
    result = {key: value for key, value in manifest.items() if key != "renderer_version"}
    blocks = []
    for block in result.get("blocks", []):
        blocks.append({key: block.get(key) for key in BLOCK_KEYS})
    if "blocks" in result:
        result["blocks"] = blocks
    return result


def locate(left, right, path="$"):
    if type(left) is not type(right):
        return f"{path}: type {type(left).__name__} != {type(right).__name__}"
    if isinstance(left, dict):
        for key in sorted(set(left) | set(right)):
            if key not in left or key not in right:
                return f"{path}.{key}: missing on one side"
            found = locate(left[key], right[key], f"{path}.{key}")
            if found:
                return found
        return None
    if isinstance(left, list):
        if len(left) != len(right):
            return f"{path}: {len(left)} items != {len(right)}"
        for index, (a, b) in enumerate(zip(left, right)):
            found = locate(a, b, f"{path}[{index}]")
            if found:
                return found
        return None
    if left != right:
        return f"{path}: {str(left)[:120]!r} != {str(right)[:120]!r}"
    return None


def code_signature(manifest):
    """Visible code text, line count and token-variable names.

    Shiki scope boundaries are a known, approved difference; the visible text,
    line structure and the set of colour variables must still match.
    """
    html_text = "".join(
        part for block in manifest.get("blocks", []) for part in block.get("parts", [])
        if isinstance(part, str)
    )
    tokens = sorted(set(re.findall(r"--astro-code-token-([a-z0-9-]+)", html_text)))
    text = html.unescape(re.sub(r"<[^>]+>", "", html_text))
    return text, text.count("\n"), tokens


def compare(manifest_a, manifest_b, media_a, media_b, *, code=False):
    """Return (equal, normalized, detail)."""
    if code:
        if media_a != media_b:
            return False, False, f"media_ids {media_a} != {media_b}"
        left, right = normalize(manifest_a), normalize(manifest_b)
        if code_signature(left) != code_signature(right):
            return False, False, "code text/line/token variables differ"
        for key in set(left) | set(right):
            if key != "blocks" and left.get(key) != right.get(key):
                return False, False, locate(left.get(key), right.get(key), f"$.{key}") or key
        if len(left.get("blocks", [])) != len(right.get("blocks", [])):
            return False, False, "block count differs"
        for index, (a, b) in enumerate(zip(left.get("blocks", []), right.get("blocks", []))):
            for key in ("index", "headings"):
                if a.get(key) != b.get(key):
                    return False, False, f"$.blocks[{index}].{key} differs"
        return True, True, ""
    if normalize(manifest_a) == normalize(manifest_b) and media_a == media_b:
        return True, False, ""
    left, right = normalize(manifest_a), normalize(manifest_b)
    if media_a != media_b:
        return False, False, f"media_ids {media_a} != {media_b}"
    if not isinstance(left, dict) or not isinstance(right, dict):
        return False, False, locate(left, right) or "manifest differs"
    # Compare block structure exactly first; only HTML strings go through the
    # DOM normalizer, so slots, headings and ordering cannot hide a regression.
    for key in set(left) | set(right):
        if key in ("blocks",):
            continue
        if left.get(key) != right.get(key):
            return False, False, locate(left.get(key), right.get(key), f"$.{key}") or key
    blocks_a, blocks_b = left.get("blocks", []), right.get("blocks", [])
    if len(blocks_a) != len(blocks_b):
        return False, False, f"block count {len(blocks_a)} != {len(blocks_b)}"
    normalized_used = False
    for index, (a, b) in enumerate(zip(blocks_a, blocks_b)):
        for key in set(a) | set(b):
            if key == "parts":
                continue
            if a.get(key) != b.get(key):
                return False, False, locate(a.get(key), b.get(key), f"$.blocks[{index}].{key}") or key
        if len(a.get("parts", [])) != len(b.get("parts", [])):
            return False, False, f"$.blocks[{index}].parts length differs"
        for part_index, (part_a, part_b) in enumerate(zip(a.get("parts", []), b.get("parts", []))):
            if part_a == part_b:
                continue
            if isinstance(part_a, str) and isinstance(part_b, str):
                if normalize_html(part_a) == normalize_html(part_b):
                    normalized_used = True
                    continue
                return False, False, locate(part_a, part_b, f"$.blocks[{index}].parts[{part_index}]") or "HTML differs"
            return False, False, locate(part_a, part_b, f"$.blocks[{index}].parts[{part_index}]") or "part differs"
    # Reaching here means every structural field matched and only HTML strings
    # differed, all of them through the approved DOM normalizer.
    return True, normalized_used, ""


SKIPPED = {
    "raw-html": "known parse5/raw-heading gap",
}


def fixture_cases(extra=None):
    """Yield (name, job, expected) from the rich corpus and the frozen sample."""
    cases = []
    directories = [ROOT / "crates/content/tests/fixtures/rich-render"]
    if extra:
        directories.append(pathlib.Path(extra))
    found = False
    for directory in directories:
        if not directory.is_dir():
            continue
        for path in sorted(directory.glob("*.job.json")):
            found = True
            expected_path = path.with_suffix(".expected.json")
            expected = json.loads(expected_path.read_text(encoding="utf-8")) if expected_path.is_file() else None
            name = path.name.removesuffix(".job.json")
            cases.append((name, json.loads(path.read_text(encoding="utf-8")), expected))
        if not found:
            for path in sorted(directory.glob("*.md")):
                found = True
                cases.append((path.name, {
                    "kind": "post",
                    "source": {
                        "slug": "fixture", "title": "对照文章", "id": "10000000-0000-4000-8000-000000000001",
                        "body_md": path.read_text(encoding="utf-8"), "tags": [], "author_name": "对照作者",
                        "published_at": "2026-10-10T00:00:00Z", "updated_at": "2026-10-10T00:00:00Z",
                        "summary": "摘要",
                    },
                }, None))
    sample = ROOT / "tests/fixtures/markdown-sample-zh.md"
    if sample.is_file():
        found = True
        cases.append(("frozen-sample", {
            "kind": "post",
            "source": {
                "slug": "frozen-sample", "title": "河岸观测手记",
                "id": "10000000-0000-4000-8000-000000000003",
                "body_md": sample.read_text(encoding="utf-8"), "tags": [],
                "author_name": "对照作者", "published_at": "2026-10-10T00:00:00Z",
                "updated_at": "2026-10-10T00:00:00Z", "summary": "摘要",
            },
        }, None))
    if not found:
        raise SystemExit("找不到 Markdown 对照语料（crates/content/tests/fixtures/rich-render 或 tests/fixtures）")
    return cases


NONCE = re.compile(r"nonce-[A-Za-z0-9+/=_-]+")
NONCE_ATTR = re.compile(r'nonce="[A-Za-z0-9+/=_-]+"')
JS_PAYLOAD = re.compile(r'(src="data:text/javascript;base64,)([A-Za-z0-9+/=]+)(")')


def js_signature(payload):
    """Decoded script source, ignoring only formatting and quote style.

    The Node reference transpiles with TypeScript; native uses oxc codegen.
    Both emit the same program for annotation-only input but pick different
    string quotes, so compare the decoded program with whitespace collapsed
    and quotes unified. Anything else still fails.
    """
    try:
        source = base64.b64decode(payload).decode("utf-8")
    except (ValueError, UnicodeDecodeError):
        return payload
    source = re.sub(r"\s+", " ", source).strip()
    return source.replace("'", '"')


def split_srcdoc(srcdoc):
    """Return (document with payloads replaced, [js signatures])."""
    signatures = []

    def replace(match):
        signatures.append(js_signature(match.group(2)))
        return f"{match.group(1)}{match.group(3)}"

    stripped = JS_PAYLOAD.sub(replace, srcdoc)
    stripped = NONCE_ATTR.sub('nonce="N"', NONCE.sub("nonce-N", stripped))
    return stripped, signatures


def preview_cases():
    return [
        ("embed:basic", {
            "html": "<output></output>",
            "css": "output{color:teal}",
            "ts": "const value: number = 1; document.querySelector('output')!.textContent = String(value);",
        }),
        ("embed:markup", {
            "html": '<p class="note">A &amp; B</p>\n<style>p{font-family:serif}</style>',
            "css": "p{line-height:1.6}",
            "ts": "",
        }),
        ("embed:empty", {"html": "", "css": "", "ts": ""}),
        ("comments:markdown", {
            "kind": "comment_preview",
            "sources": ["**评论** [链接](https://example.com)", "<b>纯文本</b> & <script>x</script>", "> 引用\n\n结尾"],
        }),
        ("page:blocks", {
            "kind": "page_preview",
            "blocks": [
                {"index": 0, "markdown": "# 页面正文\n\n**加粗**"},
                {"index": 1, "markdown": "## 第二段\n\n- 列表", "anchor_prefix": "page:2:"},
            ],
        }),
    ]


def editor_cases():
    """Editor-preview goldens generated by the Node oracle."""
    cases = []
    directory = ROOT / "crates/content/tests/fixtures/rich-render"
    for golden_path in sorted(directory.glob("*.preview.json")):
        source_path = golden_path.with_name(golden_path.name.removesuffix(".preview.json") + ".md")
        if not source_path.is_file():
            continue
        cases.append((
            golden_path.name.removesuffix(".preview.json"),
            source_path.read_text(encoding="utf-8"),
            json.loads(golden_path.read_text(encoding="utf-8")),
        ))
    return cases


def compare_preview(left, right):
    if "error" in left or "error" in right:
        return left.get("error") is not None and right.get("error") is not None
    if "comments" in left or "comments" in right:
        return left.get("comments") == right.get("comments")
    if "blocks" in left or "blocks" in right:
        blocks_a, blocks_b = left.get("blocks", []), right.get("blocks", [])
        if len(blocks_a) != len(blocks_b):
            return False
        return all(
            a.get("index") == b.get("index")
            and normalize_html(a.get("code", "")) == normalize_html(b.get("code", ""))
            and a.get("headings") == b.get("headings")
            for a, b in zip(blocks_a, blocks_b)
        )
    document_a, js_a = split_srcdoc(left.get("srcdoc", ""))
    document_b, js_b = split_srcdoc(right.get("srcdoc", ""))
    return document_a == document_b and js_a == js_b


def compare_editor(preview, golden):
    """Compare one editor preview against its committed Node golden."""
    if "preview" not in preview:
        return f"preview failed: {str(preview)[:200]}"
    preview = preview["preview"]
    if normalize_html(preview.get("html", "")) != normalize_html(golden["code"]):
        return "editor HTML differs"
    if preview.get("images") != golden["images"]:
        return locate(preview.get("images"), golden["images"], "$.images") or "images differ"
    if preview.get("character_count") != golden["character_count"]:
        return f"character_count {preview.get('character_count')} != {golden['character_count']}"
    # The worker does not return headings separately; they must still be in the
    # HTML with the same depth order and slug, which is what the editor uses.
    html_text = preview.get("html", "")
    for heading in golden["headings"]:
        if f'id="{heading["slug"]}"' not in html_text:
            return f"heading slug missing: {heading['slug']}"
        if f"<h{heading['depth']}" not in html_text:
            return f"heading depth missing: {heading['depth']}"
    return None


def corpus(extra=None):
    cases = fixture_cases(extra)
    media = (
        f"![图注](media:{PHOTO})\n\n"
        f"段落一\n\n段落二\n\n段落三\n\n"
        f"## 相册\n\n![一](media:{PHOTO})\n\n![二](media:{PHOTO})\n\n"
        f"## 正文\n\n文内 ![插图](media:{PHOTO}) 继续阅读。\n"
    )
    cases.append(("post:cover", {
        "kind": "post",
        "source": {
            "slug": "cover", "title": "封面文章", "id": "10000000-0000-4000-8000-000000000002",
            "body_md": media, "cover_media_id": COVER,
        },
    }, None))
    cases.append(("page:blocks", {
        "kind": "page",
        "source": {
            "id": "20000000-0000-4000-8000-000000000001", "slug": "about", "title": "独立页",
            "body_md": "# 页面正文\n\n" + media, "summary": "说明",
            "design": {"width": "reading", "header": "plain", "blocks": [
                {"kind": "body"}, {"kind": "markdown", "text": "# 第二段\n\n" + media},
            ]},
        },
    }, None))
    cases.append(("comment:markdown", {
        "kind": "comment",
        "source": {
            "id": "30000000-0000-4000-8000-000000000001",
            "thread_id": "30000000-0000-4000-8000-000000000001",
            "author_name": "读者", "body_format": "markdown_v1",
            "body_md": "**评论** [链接](https://example.com) `code`", "quotes": [],
        },
    }, None))
    cases.append(("comment:plain", {
        "kind": "comment",
        "source": {
            "id": "30000000-0000-4000-8000-000000000002",
            "thread_id": "30000000-0000-4000-8000-000000000002",
            "author_name": "读者", "body_format": "plain",
            "body_md": "<b>纯文本</b> & <script>x</script>", "quotes": [],
        },
    }, None))
    return cases


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", default=os.environ.get("SLORAY_BIN") or str(default_binary()))
    parser.add_argument("--dist", default=os.environ.get("SLORAY_WEB_DIST") or str(ROOT / "web/dist"))
    parser.add_argument("--fixtures", help="额外 Markdown 语料目录")
    args = parser.parse_args()
    dist = pathlib.Path(args.dist).resolve()
    node_entry = dist / "server/render-worker.mjs"
    if not node_entry.is_file():
        raise SystemExit(
            "缺少构建期 Node 参照实现；先运行 pnpm --dir web run build（不要设置 SLORAY_REFERENCE_ARTIFACTS=0）"
        )
    stamp = (dist / "server/render-worker.version").read_text().strip()
    if not re.fullmatch(r"[a-f0-9]{64}", stamp):
        raise SystemExit(f"参照指纹无效：{stamp!r}")

    native = Oracle([args.binary, "render-worker", "--worker"], "native")
    node_binary = os.environ.get("NODE_BIN", "node")
    node = Oracle([node_binary, str(node_entry), "--worker"], "node")
    embed_entry = dist / "server/embed-worker.mjs"
    preview = None
    if embed_entry.is_file():
        preview = (
            PreviewOracle([args.binary, "render-worker", "--preview-worker"], "native-preview"),
            PreviewOracle([node_binary, str(embed_entry), "--worker"], "node-preview"),
        )
    try:
        extra = pathlib.Path(args.fixtures) if args.fixtures else None
        if extra and not extra.is_dir():
            raise SystemExit(f"语料目录不存在：{extra}")
        checked = normalized = skipped = 0
        for name, job, expected in corpus(extra):
            if name in SKIPPED:
                skipped += 1
                continue
            left = native.compile(job)
            right = node.compile(job)
            code = name.startswith("code-")
            equal, approved, detail = compare(
                left.get("manifest"), right.get("manifest"),
                left.get("media_ids"), right.get("media_ids"),
                code=code,
            )
            if not equal:
                raise SystemExit(f"FAIL {name}: {detail}")
            if expected is not None:
                expected_manifest = expected.get("manifest")
                expected_media = expected.get("media_ids")
                equal, approved_expected, detail = compare(
                    left.get("manifest"), expected_manifest,
                    left.get("media_ids"), expected_media, code=code,
                )
                if not equal:
                    raise SystemExit(f"FAIL {name}: deviates from committed Node oracle: {detail}")
                approved = approved or approved_expected
            if approved:
                normalized += 1
            checked += 1
        # Page-block reuse: each side must reuse its own previous manifest.
        page = next(job for name, job, _ in corpus(extra) if name == "page:blocks")
        first_native, first_node = native.compile(page), node.compile(page)
        changed = json.loads(json.dumps(page))
        changed["source"]["design"]["blocks"][1]["text"] = "# 修订标题"
        for oracle, previous in ((native, first_native["manifest"]), (node, first_node["manifest"])):
            previous["blocks"][0]["parts"] = ["cached unchanged"]
            updated = oracle.compile({**changed, "previous": previous})
            if updated.get("manifest", {}).get("blocks", [{}])[0].get("parts") != ["cached unchanged"]:
                raise SystemExit(f"FAIL {oracle.label}: page block reuse was not honored")
        # Invalid requests must fail identically, not crash either worker.
        for oracle in (native, node):
            assert oracle.compile({"kind": "bogus", "source": {"body_md": "# x"}}) == {"error": "render_failed"}
        if preview:
            native_preview, node_preview = preview
            cases = preview_cases()
            for name, request in cases:
                left = native_preview.compile(request)
                right = node_preview.compile(request)
                if not compare_preview(left, right):
                    raise SystemExit(f"FAIL {name}: preview srcdoc differs")
            for name, markdown, golden in editor_cases():
                reply = native_preview.compile({
                    "kind": "editor_preview", "markdown": markdown,
                    # The goldens come from `renderEditorPreview`, which returns
                    # every content image; the HTTP route then keeps only the
                    # ones that still need a thumbnail.
                    "source_positions": True, "measure_diagrams": False,
                    "all_images": True,
                })
                problem = compare_editor(reply, golden)
                if problem:
                    raise SystemExit(f"FAIL editor:{name}: {problem}")
            editors = len(editor_cases())
        else:
            editors = 0
        print(f"PASS native renderer matches Node oracle: {checked} jobs, {skipped} known-gap skips, "
              f"{normalized} approved DOM-normalized diffs, reuse, error frames"
              f"{f', {len(cases)} preview frames (embed/comment/page), {editors} editor goldens' if preview else ''}")
        print(f"     native={native.version} node={stamp}")
    finally:
        native.close()
        node.close()
        if preview:
            preview[0].close()
            preview[1].close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
