#!/usr/bin/env python3
"""Build locally signed Axum fixtures and optionally load the official rollback baseline.

The fixtures are built from the *actual* local Rust binary and prebuilt web/dist.
Each archive carries its own SHA256SUMS and is signed with a temporary Ed25519
fixture key (not the production SLSA signing chain). The key is deleted when the
builder returns; only the public verification key is kept next to the archive
so tests can check tamper rejection.

Layout produced under ``root``::

    archives/<version>.tar.gz
    archives/<version>.tar.gz.sig
    archives/<version>.pub
    releases/<version>/            # verified, unpacked release

``build_rehearsal_releases`` returns ``(baseline, candidate)``.
Asset paths (relative to each release's web/dist/client):

    baseline fixture: _astro/rehearsal-baseline.C0ffee.js
    candidate fixture: _astro/rehearsal-candidate.C0ffee.js
"""
from __future__ import annotations

import gzip
import hashlib
import os
import pathlib
import shutil
import subprocess
import tarfile
import tempfile

BASELINE_VERSION = "rehearsal-baseline-fixture"
CANDIDATE_VERSION = "rehearsal-candidate-fixture"
BASELINE_ASSET = "_astro/rehearsal-baseline.C0ffee.js"
CANDIDATE_ASSET = "_astro/rehearsal-candidate.C0ffee.js"
OFFICIAL_COMMIT = "975eb44296eb236b91741cc74f5cfc9d2f41cf10"
OFFICIAL_DIGEST = "f346999e5b4386b4ad8a7e6ba4d6006bbc7169ca66e5e0a812494bad368d98f3"
VALIDATE_RELEASE = pathlib.Path(__file__).resolve().parents[1] / 'deploy/scripts/validate-release.py'
FINALIZE_RELEASE = pathlib.Path(__file__).resolve().parents[1] / 'deploy/scripts/finalize-release.sh'


def _run(args: list[str], *, cwd: pathlib.Path | None = None) -> str:
    result = subprocess.run(args, cwd=cwd, check=True, capture_output=True, text=True)
    return result.stdout


def _sha256(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _write_manifest(stage: pathlib.Path) -> None:
    files = sorted(
        path.relative_to(stage).as_posix()
        for path in stage.rglob("*")
        if path.is_file() and path.name != "SHA256SUMS"
    )
    lines = [f"{_sha256(stage / name)}  {name}\n" for name in files]
    (stage / "SHA256SUMS").write_text("".join(lines), encoding="utf-8")


def _make_archive(stage: pathlib.Path, version: str, archive: pathlib.Path) -> None:
    with archive.open("wb") as raw:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0, compresslevel=3) as compressed:
            with tarfile.open(fileobj=compressed, mode="w") as bundle:
                for source in sorted(path for path in stage.rglob("*") if path.is_file()):
                    name = f"{version}/{source.relative_to(stage).as_posix()}"
                    info = bundle.gettarinfo(source, arcname=name)
                    info.mtime = 0
                    info.uid = info.gid = 0
                    info.uname = info.gname = ""
                    with source.open("rb") as stream:
                        bundle.addfile(info, stream)


def _sign(archive: pathlib.Path, private_key: pathlib.Path, signature: pathlib.Path) -> None:
    _run(["openssl", "pkeyutl", "-sign", "-inkey", str(private_key),
          "-rawin", "-in", str(archive), "-out", str(signature)])


def _verify_signature(archive: pathlib.Path, signature: pathlib.Path,
                      public_key: pathlib.Path) -> None:
    """Raise on a bad signature; usable by tests for tamper rejection."""
    _run(["openssl", "pkeyutl", "-verify", "-pubin", "-inkey", str(public_key),
          "-rawin", "-in", str(archive), "-sigfile", str(signature)])


def _verify_manifest(release: pathlib.Path, version: str) -> None:
    root = release / version
    if not root.is_dir() or root.is_symlink():
        raise RuntimeError(f"归档缺少唯一的 {version} 目录")
    _run(["python3", str(VALIDATE_RELEASE), "--directory", str(root), "--sealed"])
    _run(["sha256sum", "--strict", "--check", "--quiet", "SHA256SUMS"], cwd=root)


def _stage_release(stage: pathlib.Path, version: str, binary: pathlib.Path,
                    dist: pathlib.Path, asset: str,
                   commit_char: str) -> None:
    stage.mkdir(parents=True, exist_ok=True)
    (stage / "bin").mkdir()
    shutil.copy2(binary, stage / "bin/sloray")
    (stage / "bin/sloray").chmod(0o755)
    shutil.copytree(dist, stage / "web/dist", symlinks=True,
                    ignore=shutil.ignore_patterns("__pycache__", "*.pyc"))
    asset_path = stage / "web/dist/client" / asset
    asset_path.parent.mkdir(parents=True, exist_ok=True)
    asset_path.write_text(f'console.log("{version}");\n', encoding="utf-8")
    (stage / "deploy").mkdir(exist_ok=True)
    (stage / "deploy/README").write_text("本地演练发布，不是生产 SLSA 制品。\n", encoding="utf-8")
    (stage / "VERSION").write_text(f"{version}\n", encoding="utf-8")
    (stage / "COMMIT").write_text(f"{commit_char * 40}\n", encoding="utf-8")
    # Exercise the same node-free conversion the signed builder applies, so the
    # cutover/rollback fixture cannot accidentally depend on shipped Node files.
    _run(["bash", str(FINALIZE_RELEASE), str(stage)])


def _build_one(root: pathlib.Path, binary: pathlib.Path, dist: pathlib.Path,
               version: str, asset: str, commit_char: str,
               private_key: pathlib.Path) -> pathlib.Path:
    archives = root / "archives"
    releases = root / "releases"
    archives.mkdir(parents=True, exist_ok=True)
    releases.mkdir(parents=True, exist_ok=True)
    archive = archives / f"{version}.tar.gz"
    signature = archives / f"{version}.tar.gz.sig"
    public_key = archives / f"{version}.pub"

    with tempfile.TemporaryDirectory(prefix=f"{version}-stage-", dir=root) as tmp:
        staging = pathlib.Path(tmp) / "stage"
        _stage_release(staging, version, binary, dist, asset, commit_char)
        _write_manifest(staging)
        _make_archive(staging, version, archive)

    _run(["openssl", "pkey", "-in", str(private_key), "-pubout", "-out", str(public_key)])
    _sign(archive, private_key, signature)

    # 先验签，再解包；解包后先验清单，最后才放到 releases/ 下的最终路径。
    _verify_signature(archive, signature, public_key)
    return _unpack(root, archive, version)


def _unpack(root: pathlib.Path, archive: pathlib.Path, version: str) -> pathlib.Path:
    releases = root / "releases"
    _run(["python3", str(VALIDATE_RELEASE), "--archive", str(archive)])
    with tempfile.TemporaryDirectory(prefix=f"{version}-verify-", dir=root) as tmp:
        unpacked = pathlib.Path(tmp)
        with tarfile.open(archive, "r:gz") as bundle:
            bundle.extractall(unpacked, filter="data")
        _verify_manifest(unpacked, version)
        destination = releases / version
        if destination.exists() or destination.is_symlink():
            raise FileExistsError(destination)
        os.replace(unpacked / version, destination)
    return destination


def official_baseline(root: pathlib.Path, archive: pathlib.Path) -> pathlib.Path:
    if _sha256(archive) != OFFICIAL_DIGEST:
        raise ValueError("v1.0.0 rollback archive digest does not match the official release")
    release = _unpack(root, archive, "v1.0.0")
    assert (release / "COMMIT").read_text().strip() == OFFICIAL_COMMIT
    assert (release / "deploy/web-profile").read_text().strip() == "native-v1"
    return release


def build_rehearsal_releases(
    root: pathlib.Path, binary: pathlib.Path, dist: pathlib.Path
) -> tuple[pathlib.Path, pathlib.Path]:
    """Build and verify both rehearsal releases; return ``(baseline, candidate)``."""
    root = pathlib.Path(root).resolve()
    binary = pathlib.Path(binary).resolve()
    dist = pathlib.Path(dist).resolve()
    if not binary.is_file():
        raise FileNotFoundError(f"找不到 Rust 二进制：{binary}")
    if not dist.is_dir():
        raise NotADirectoryError(f"找不到预构建 web/dist：{dist}")
    root.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(prefix="native-fixture-key-") as key_dir:
        private_key = pathlib.Path(key_dir) / "fixture.key"
        _run(["openssl", "genpkey", "-algorithm", "ED25519", "-out", str(private_key)])
        baseline = _build_one(root, binary, dist, BASELINE_VERSION, BASELINE_ASSET,
                              "1", private_key)
        candidate = _build_one(root, binary, dist, CANDIDATE_VERSION, CANDIDATE_ASSET,
                               "2", private_key)
    return baseline, candidate
