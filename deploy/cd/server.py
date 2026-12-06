#!/usr/bin/python3 -I
"""Root-owned SSH receiver. SSH callers may queue or read their own deployment class."""
import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HOME_DIR = Path(__file__).resolve().parent
STATE = Path("/var/lib/sloray-cd")
ROOT = Path("/srv/sloray")
INSTALLER = HOME_DIR / "installer/install-release.sh"
ACTIVATOR = HOME_DIR / "installer/activate-release.sh"
SITE_CHECK = HOME_DIR / "site-check.sh"
REPO = "HelixCopex/sloray-blog"
KEY_ROLES = {"sloray-deploy": "production", "sloray-rehearse": "rehearsal"}
BASELINE = "975eb44296eb236b91741cc74f5cfc9d2f41cf10"
ACTIVE_UNITS = ["sloray@8080", "sloray@8081", "sloray-web", "sloray-render", "sloray-worker.timer"]
PENDING = {"queued", "running"}
REQUEST = re.compile(r"[1-9][0-9]{0,19}-[1-9][0-9]{0,5}")
VERSION = re.compile(r"v(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})")
SHA = re.compile(r"[a-f0-9]{40}")
DIGEST = re.compile(r"[a-f0-9]{64}")
ARCHIVE = "sloray-linux-amd64.tar.gz"
BUNDLE = "provenance.jsonl"


class Rejected(Exception):
    """The message is safe to return to the hosted workflow."""


def require(ok, reason):
    if not ok:
        raise Rejected(reason)


def run(*args, timeout=30, env=None, stdout=False, check=True):
    return subprocess.run(
        args, check=check, timeout=timeout, env=env, stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE if stdout else None, text=True,
    ).stdout


def verify_refs(commit, version):
    require(SHA.fullmatch(commit) and VERSION.fullmatch(version), "invalid-ref")
    tag = f"refs/tags/{version}"
    refs = run(
        "/usr/bin/git", "-c", "credential.helper=", "ls-remote", f"https://github.com/{REPO}.git",
        "refs/heads/main", tag, tag + "^{}", stdout=True,
        env={"PATH": "/usr/bin:/bin", "GIT_TERMINAL_PROMPT": "0", "HOME": "/nonexistent"},
    )
    values = {ref: sha for sha, ref in (line.split() for line in refs.splitlines())}
    require(values.get("refs/heads/main") == commit, "stale-main")
    require(values.get(tag + "^{}") == commit, "unexpected-release-tag")


def version_key(version):
    match = VERSION.fullmatch(version)
    require(match, "invalid-version")
    return tuple(int(part) for part in match.groups())


def read_status(folder):
    try:
        return json.loads((folder / "state.json").read_text())
    except FileNotFoundError:
        return {"state": "missing"}


def sync_dir(folder):
    fd = os.open(folder, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def set_status(folder, state, **data):
    content = {"state": state, "time": int(time.time()), **data}
    with tempfile.NamedTemporaryFile(mode="w", dir=folder, delete=False) as file:
        json.dump(content, file)
        file.flush()
        os.fsync(file.fileno())
    os.replace(file.name, folder / "state.json")
    sync_dir(folder)
    return content


def unit_name(mode, ident):
    return f"sloray-cd-{mode}-{ident}"


def status(mode, folder):
    info = read_status(folder)
    if info["state"] in PENDING and time.time() - info["time"] > 45:
        active = run("/usr/bin/systemctl", "show", "--value", "-p", "ActiveState",
                     unit_name(mode, folder.name), stdout=True, check=False).strip()
        if active not in {"active", "activating", "deactivating", "reloading"}:
            info = read_status(folder)
            if info["state"] in PENDING:
                return info | {"state": "interrupted", "reason": "host-task-ended"}
    return info


def receive_bytes(destination, size, expected):
    digest = hashlib.sha256()
    with destination.open("xb") as output:
        while size:
            chunk = sys.stdin.buffer.read(min(size, 1024 * 1024))
            require(chunk, "incomplete-upload")
            digest.update(chunk)
            output.write(chunk)
            size -= len(chunk)
        output.flush()
        os.fsync(output.fileno())
    require(digest.hexdigest() == expected, "upload-digest-mismatch")


@contextlib.contextmanager
def lock(file, nonblocking=False):
    with file.open("a") as handle:
        try:
            fcntl.flock(handle, fcntl.LOCK_EX | (fcntl.LOCK_NB if nonblocking else 0))
        except BlockingIOError as error:
            raise Rejected("another-upload-in-progress") from error
        yield


def timed_out(_signum, _frame):
    raise Rejected("upload-timeout")


def check_inflight(mode, home, requested):
    for folder in home.iterdir():
        if folder == requested or not REQUEST.fullmatch(folder.name):
            continue
        state = status(mode, folder)
        if state["state"] in PENDING:
            raise Rejected("another-task-in-progress")
        if state["state"] == "interrupted" or time.time() - state.get("time", 0) > 3600:
            for name in (ARCHIVE, BUNDLE):
                (folder / name).unlink(missing_ok=True)
        if time.time() - state.get("time", 0) > 30 * 86400:
            shutil.rmtree(folder)


def submit(mode, folder, fields):
    version, commit, source, digest, proof_digest, size, proof_size = fields
    require(VERSION.fullmatch(version) and SHA.fullmatch(commit) and SHA.fullmatch(source)
            and DIGEST.fullmatch(digest) and DIGEST.fullmatch(proof_digest), "invalid-release-metadata")
    require(re.fullmatch(r"[1-9][0-9]{0,8}", size) and int(size) <= 160 * 1024**2
            and re.fullmatch(r"[1-9][0-9]{0,6}", proof_size) and int(proof_size) <= 1024**2, "upload-size-limit")
    if mode == "production":
        require(commit == source, "unexpected-source-commit")
    else:
        require((commit, version) == (BASELINE, "v1.0.0"), "unexpected-rehearsal-baseline")
    metadata = dict(zip(("version", "commit", "source", "digest", "proof_digest"), fields[:5], strict=True))
    with lock(folder.parent / ".upload.lock", nonblocking=True):
        check_inflight(mode, folder.parent, folder)
        if folder.exists():
            require(json.loads((folder / "release.json").read_text()) == metadata, "request-id-conflict")
            result = status(mode, folder)
            if result["state"] != "uploaded":
                return result
        else:
            signal.signal(signal.SIGALRM, timed_out)
            with tempfile.TemporaryDirectory(prefix=".upload-", dir=folder.parent) as temp:
                staging = Path(temp) / "request"
                staging.mkdir(mode=0o700)
                signal.alarm(130)
                try:
                    receive_bytes(staging / ARCHIVE, int(size), digest)
                    receive_bytes(staging / BUNDLE, int(proof_size), proof_digest)
                    require(not sys.stdin.buffer.read(1), "unexpected-upload-data")
                finally:
                    signal.alarm(0)
                with (staging / "release.json").open("w") as manifest:
                    json.dump(metadata, manifest)
                    manifest.flush()
                    os.fsync(manifest.fileno())
                set_status(staging, "uploaded")
                staging.rename(folder)
                sync_dir(folder.parent)
        set_status(folder, "queued")
        try:
            run("/usr/bin/systemd-run", "--quiet", "--collect", f"--unit={unit_name(mode, folder.name)}",
                "--property=Type=exec", "--property=RuntimeMaxSec=1400", "--property=TimeoutStopSec=120",
                HOME_DIR / "server.py", "run", mode, folder.name, timeout=20, stdout=True)
        except (OSError, subprocess.SubprocessError):
            if read_status(folder)["state"] == "queued":
                set_status(folder, "uploaded")
            raise
        return read_status(folder)


def check_provenance(mode, folder, metadata):
    for name, field in ((ARCHIVE, "digest"), (BUNDLE, "proof_digest")):
        with (folder / name).open("rb") as uploaded:
            require(hashlib.file_digest(uploaded, "sha256").hexdigest() == metadata[field], "stored-digest-mismatch")
    workflow, ref = ("ci.yml", "main") if mode == "production" else ("cd-rehearsal.yml", "dev")
    run(HOME_DIR / "gh", "attestation", "verify", folder / ARCHIVE,
        "--repo", REPO, "--bundle", folder / BUNDLE,
        "--cert-identity", f"https://github.com/{REPO}/.github/workflows/{workflow}@refs/heads/{ref}",
        "--source-ref", f"refs/heads/{ref}", "--source-digest", metadata["source"],
        "--signer-digest", metadata["source"], "--deny-self-hosted-runners",
        "--predicate-type", "https://slsa.dev/provenance/v1", timeout=90,
        env={"PATH": "/usr/bin:/bin", "HOME": str(STATE), "GH_PROMPT_DISABLED": "1"})


def deployment_env(metadata):
    return {
        "PATH": "/usr/sbin:/usr/bin:/sbin:/bin", "HOME": "/root",
        "SLORAY_CD_HOOK": str(SITE_CHECK), "SLORAY_ARCHIVE_SHA256": metadata["digest"],
        "SLORAY_RELEASE_COMMIT": metadata["commit"], "SLORAY_RELEASE_VERSION": metadata["version"],
    }


def live_commit():
    return (ROOT / "current/COMMIT").read_text().strip()


def invocations():
    return [run("/usr/bin/systemctl", "show", "--value", "-p", "InvocationID", name, stdout=True)
            for name in ACTIVE_UNITS]


def deploy(mode, folder):
    with lock(STATE / "deployment.lock"):
        set_status(folder, "running")
        stage = "provenance"
        previous = ""
        try:
            data = json.loads((folder / "release.json").read_text())
            check_provenance(mode, folder, data)
            stage = "refs"
            verify_refs(data["commit"], data["version"])
            env = deployment_env(data)
            stage = "installation"
            if mode == "rehearsal":
                require(live_commit() == data["commit"], "rehearsal-baseline-changed")
                before = invocations()
                run(SITE_CHECK, "health", env=env)
                run(INSTALLER, "--verify-only", folder / ARCHIVE, env=env, timeout=90)
                run(SITE_CHECK, "health", env=env)
                require(before == invocations() and live_commit() == data["commit"],
                        "rehearsal-baseline-changed")
            else:
                if (ROOT / ".activation").exists():
                    run(ACTIVATOR, "--recover", env=env, timeout=740)
                previous = live_commit()
                running = (ROOT / "current/VERSION").read_text().strip()
                require(version_key(data["version"]) >= version_key(running), "release-version-regressed")
                env["SLORAY_CD_ROLLBACK_FILE"] = str(folder / "rolled-back")
                run(INSTALLER, folder / ARCHIVE, env=env, timeout=1250)
            require(live_commit() == data["commit"], "active-commit-mismatch")
            evidence = run(SITE_CHECK, "evidence", env=env, stdout=True)
            set_status(folder, "success", current=data["commit"], evidence=evidence.strip())
        except (Rejected, OSError, subprocess.SubprocessError, ValueError, KeyError) as error:
            print(f"SV1 {stage}: {error}", file=sys.stderr)
            reason = str(error) if isinstance(error, Rejected) else stage
            restored = False
            if previous and (folder / "rolled-back").is_file():
                with contextlib.suppress(OSError, subprocess.SubprocessError):
                    if live_commit() == previous:
                        run(SITE_CHECK, "health")
                        restored = True
            set_status(folder, "rolled_back" if restored else "failed", reason=reason)
        finally:
            for name in (ARCHIVE, BUNDLE):
                (folder / name).unlink(missing_ok=True)


def operator(args):
    if args[:1] == ["refs"] and len(args) == 3:
        verify_refs(*args[1:])
    elif args[:1] == ["run"] and len(args) == 3 and args[1] in KEY_ROLES.values() and REQUEST.fullmatch(args[2]):
        deploy(args[1], STATE / args[1] / args[2])
    elif args[:1] == ["rollback"] and len(args) == 2 and VERSION.fullmatch(args[1]):
        with lock(STATE / "deployment.lock"):
            run(ACTIVATOR, "--installed", ROOT / "releases" / args[1], timeout=1250, env={
                "PATH": "/usr/sbin:/usr/bin:/sbin:/bin", "HOME": "/root",
                "SLORAY_CD_HOOK": str(SITE_CHECK), "SLORAY_OPERATOR_ROLLBACK": "1",
            })
    else:
        raise Rejected("invalid-operator-command")


def main(args):
    require(os.geteuid() == 0, "requires-root")
    os.umask(0o077)
    user = os.environ.get("SUDO_USER")
    if user not in KEY_ROLES:
        operator(args)
        return
    require(len(args) == 1 and len(args[0]) <= 400, "invalid-command")
    require(re.fullmatch(r"[a-zA-Z0-9. -]+", args[0]), "invalid-command")
    command, *parameters = args[0].split()
    require(parameters and REQUEST.fullmatch(parameters[0]), "invalid-request-id")
    mode = KEY_ROLES[user]
    folder = STATE / mode / parameters[0]
    if command == "status" and len(parameters) == 1:
        return status(mode, folder)
    if command == "submit" and len(parameters) == 8:
        return submit(mode, folder, parameters[1:])
    raise Rejected("invalid-command")


if __name__ == "__main__":
    try:
        output = main(sys.argv[1:])
        if output:
            print(json.dumps(output), flush=True)
    except (Rejected, OSError, subprocess.SubprocessError, ValueError, KeyError) as error:
        print(json.dumps({"state": "rejected", "reason": str(error) if isinstance(error, Rejected) else "host-error"}))
        sys.exit(1)
