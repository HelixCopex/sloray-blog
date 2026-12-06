#!/usr/bin/env python3
"""Stream one immutable release to the constrained SV1 SSH command."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time


class DeliveryError(Exception):
    pass


HYBRID_KEX = "mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com"


def host_key_algorithm(host_key):
    pin = re.fullmatch(r"(ecdsa-sha2-nistp384|ssh-ed25519) [a-zA-Z0-9+/=]+", host_key)
    if not pin:
        raise DeliveryError("缺少 SV1 已核验的 P-384 或 Ed25519 主机公钥")
    return pin[1]


def ssh_auth_failure(stderr):
    reasons = {
        "no matching key exchange method found": "SV1 与部署客户端没有共同的密钥交换算法",
        "no matching host key type found": "SV1 不提供当前固定的主机公钥算法",
        "Host key verification failed": "SV1 主机公钥校验失败",
        "Permission denied (publickey": "SV1 未接受专用部署账号的公钥",
        "Bad SSH2 KexAlgorithms": "部署客户端不支持要求的混合密钥交换算法",
    }
    return next((reason for text, reason in reasons.items() if text in stderr), None)


def ssh_transport_failure(stderr):
    """Reasons SSH itself could not reach or authenticate to the host.

    Without this, an unrecognised exit-255 message fell through to the JSON
    parse, became `unreachable`, and was retried as if the host were flaky —
    turning a permanent configuration error into a slow, misdiagnosed timeout.
    """
    reasons = {
        "Connection refused": "SV1 拒绝连接",
        "Connection timed out": "连接 SV1 超时",
        "Connection closed by": "SV1 关闭了连接",
        "Too many authentication failures": "SV1 认证失败次数过多",
        "Network is unreachable": "到 SV1 的网络不可达",
        "Could not resolve hostname": "无法解析 SV1 主机名",
    }
    return next((reason for text, reason in reasons.items() if text in stderr), None)


def fingerprint(path):
    with path.open("rb") as data:
        return hashlib.file_digest(data, "sha256").hexdigest()


def delivery(mode, directory):
    archive = directory / "sloray-linux-amd64.tar.gz"
    bundles = [path for path in directory.iterdir() if path.suffix in (".jsonl", ".json")]
    if len(bundles) != 1:
        raise DeliveryError("需要唯一的构建来源证明")
    bundle = bundles[0]
    env = os.environ
    request_id = f"{env['GITHUB_RUN_ID']}-{env['GITHUB_RUN_ATTEMPT']}"
    version, commit, source = env["RELEASE_VERSION"], env["RELEASE_COMMIT"], env["GITHUB_SHA"]
    host, host_key = env["CD_HOST"], env["CD_HOST_KEY"].strip()
    if not re.fullmatch(r"[a-zA-Z0-9][.a-zA-Z0-9-]*", host):
        raise DeliveryError("缺少有效的 SV1 SSH 地址")
    host_algorithm = host_key_algorithm(host_key)
    private_key = env["CD_SSH_KEY"].strip()
    if not private_key.startswith("-----BEGIN OPENSSH PRIVATE KEY-----"):
        raise DeliveryError("缺少 SV1 部署环境的专用 SSH 密钥")
    user = {"production": "sloray-deploy", "rehearsal": "sloray-rehearse"}[mode]
    metadata = [request_id, version, commit, source, fingerprint(archive), fingerprint(bundle),
                str(archive.stat().st_size), str(bundle.stat().st_size)]
    if any(not re.fullmatch(r"[a-zA-Z0-9.-]+", value) for value in metadata):
        raise DeliveryError("发布参数有误")
    with tempfile.TemporaryDirectory() as private, tempfile.TemporaryFile() as payload:
        key = Path(private) / "key"
        key.touch(mode=0o600)
        key.write_text(private_key + "\n")
        known_hosts = Path(private) / "known_hosts"
        known_hosts.write_text("sloray-sv1 " + host_key + "\n")
        ssh = [
            "ssh", "-F", "/dev/null", "-T", "-i", str(key),
            "-o", "IdentitiesOnly=yes", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes",
            "-o", f"UserKnownHostsFile={known_hosts}", "-o", "GlobalKnownHostsFile=/dev/null",
            "-o", "HostKeyAlias=sloray-sv1", "-o", "ConnectTimeout=12",
            "-o", f"HostKeyAlgorithms={host_algorithm}", "-o", f"KexAlgorithms={HYBRID_KEX}",
            "-o", "ServerAliveInterval=10", "-o", "ServerAliveCountMax=3", f"{user}@{host}",
        ]
        for file in (archive, bundle):
            with file.open("rb") as part:
                shutil.copyfileobj(part, payload)

        def call(command, stream=None):
            try:
                response = subprocess.run(
                    [*ssh, command], stdin=stream if stream is not None else subprocess.DEVNULL,
                    capture_output=True, text=True, timeout=150 if stream is not None else 25,
                )
                if response.returncode == 255:
                    reason = ssh_auth_failure(response.stderr) or ssh_transport_failure(response.stderr)
                    raise DeliveryError(reason or f"SSH 到 SV1 失败：{response.stderr.strip()[:200]}")
                result = json.loads(response.stdout)
                if result["state"] == "rejected":
                    if result["reason"] in {"another-upload-in-progress", "another-task-in-progress"}:
                        return {"state": "uploaded"}
                    raise DeliveryError(result["reason"])
                return result
            except subprocess.TimeoutExpired:
                return {"state": "unreachable"}
            except (ValueError, KeyError) as error:
                # A malformed response is a protocol regression, not host flakiness.
                # Retrying it as `unreachable` hid the real fault behind a timeout.
                raise DeliveryError(f"SV1 返回了无法解析的响应：{error}") from error

        for retry in range(3):
            status = call(f"status {request_id}")
            if status["state"] not in {"missing", "unreachable", "uploaded"}:
                break
            payload.seek(0)
            status = call("submit " + " ".join(metadata), payload)
            if status["state"] not in {"missing", "unreachable", "uploaded"}:
                break
            time.sleep(3 * (retry + 1))

        last = ""
        deadline = time.monotonic() + 1250
        while time.monotonic() < deadline:
            state = status["state"]
            if state != last:
                print(f"SV1 {request_id}: {state}", flush=True)
                last = state
            if state == "success":
                if status.get("current") != commit:
                    raise DeliveryError("SV1 返回的运行提交与发布提交不同")
                evidence = status.get("evidence", "")
                if not re.fullmatch(r"native 8080=ready 8081=ready renderer=[a-f0-9]{64}", evidence):
                    raise DeliveryError("SV1 未返回双实例就绪及原生渲染器证据")
                print(f"SV1 {request_id}: {evidence}", flush=True)
                return status
            if state in {"failed", "rolled_back", "interrupted"}:
                raise DeliveryError(f"{state} ({status.get('reason', 'installation')})")
            if state in {"missing", "uploaded"}:
                raise DeliveryError("SV1 尚未接收并启动此发布")
            time.sleep(5)
            status = call(f"status {request_id}")
    raise DeliveryError("等待 SV1 超时。主机任务独立运行，可按本次编号查询状态。")


def main():
    mode = sys.argv[1]
    result = "failure"
    details = ""
    try:
        status = delivery(mode, Path(sys.argv[2]))
        subprocess.run(
            ["curl", "-fsS", "--retry", "4", "--retry-all-errors", "--max-time", "8",
             "-o", "/dev/null", "https://blog.sloray.com/",
             "--next", "-fsS", "--retry", "4", "--retry-all-errors", "--max-time", "8",
             "-o", "/dev/null", "https://blog.sloray.com/readyz"],
            check=True,
        )
        result = "success"
        details = f"current/COMMIT: `{status['current']}`"
    except (DeliveryError, KeyError, OSError, subprocess.CalledProcessError) as error:
        details = str(error)
        print(details, file=sys.stderr)
    finally:
        env = os.environ
        ci_link = ""
        if env.get("CI_RUN", "").isdigit():
            ci_link = f"\n- [main CI]({env['GITHUB_SERVER_URL']}/{env['GITHUB_REPOSITORY']}/actions/runs/{env['CI_RUN']})"
        with open(env["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
            print(f"## SV1 {mode} · {result}\n\n"
                  f"- Release: `{env['RELEASE_VERSION']}` / `{env['RELEASE_COMMIT']}`\n"
                  f"- Request: `{env['GITHUB_RUN_ID']}-{env['GITHUB_RUN_ATTEMPT']}`\n"
                  f"- {details}{ci_link}", file=summary)
    return int(result != "success")


if __name__ == "__main__":
    sys.exit(main())
