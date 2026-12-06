#!/usr/bin/env python3
"""Test the release policy and exact SSH protocol without contacting GitHub or SV1."""
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import release_gate as gate
import send_release as sender
import server


class FakeGitHub:
    commit = "a" * 40
    tag_commit = commit
    head = commit
    main_check = "success"
    conclusion = "success"
    repo = 101
    attempt = 2
    duplicate = False
    expired = False
    failing_check = None

    def run(self, branch, event):
        return {
            "id": 2 if branch == "main" else 1,
            "head_branch": branch, "event": event, "status": "completed",
            "conclusion": self.conclusion, "run_attempt": self.attempt,
            "head_sha": self.commit, "repository": {"id": 101}, "head_repository": {"id": self.repo},
            "workflow_id": 3, "path": gate.CI_PATH,
        }

    def get(self, path, **params):
        if path == "/git/ref/heads/main":
            return {"object": {"sha": self.head}}
        if path == "/git/ref/tags/v0.3.0":
            return {"object": {"sha": "b" * 40, "type": "tag"}}
        if path.startswith("/git/tags/"):
            return {"object": {"sha": self.tag_commit, "type": "commit"}}
        if path == "/actions/workflows/ci.yml":
            return {"id": 3}
        if path == "/actions/runs/2":
            return self.run("main", "push")
        if path.endswith("/jobs"):
            expected = gate.CHECKS | {gate.PACKAGE, gate.SEAL}
            return {"jobs": [
                {"name": name, "conclusion": (
                    self.main_check if name == gate.SEAL
                    else self.failing_check if name == self.failing_check
                    else "success"
                )} for name in expected
            ]}
        if path.endswith("/artifacts"):
            artifact = {"id": 10 if "package" in params["name"] else 11,
                        "name": params["name"], "expired": self.expired}
            return {"artifacts": [artifact] * (2 if self.duplicate else 1)}
        raise AssertionError(path)


class PolicyTests(unittest.TestCase):
    def release(self, api):
        return gate.release(api, "deploy", api.repo, api.commit, 2, 2, "v0.3.0")

    def test_exact_successful_release(self):
        self.assertEqual(self.release(FakeGitHub()), {
            "version": "v0.3.0", "commit": FakeGitHub.commit, "archive_id": 10, "bundle_id": 11,
        })

    def test_stale_wrong_or_incomplete_release_stops(self):
        for field, value in (
            ("main_check", "failure"), ("conclusion", "cancelled"),
            ("tag_commit", "d" * 40), ("head", "d" * 40), ("attempt", 3),
            ("repo", 999), ("duplicate", True), ("expired", True),
        ):
            with self.subTest(field=field), self.assertRaises(ValueError):
                api = FakeGitHub()
                setattr(api, field, value)
                self.release(api)

    def test_every_required_check_must_pass(self):
        """Each gate check is enforced, not just the seal job.

        The fake used to fail only SEAL, so a regression that stopped verifying
        e.g. migrations or the Rust job would have gone unnoticed.
        """
        for name in sorted(gate.CHECKS | {gate.PACKAGE}):
            with self.subTest(check=name), self.assertRaises(ValueError):
                api = FakeGitHub()
                api.failing_check = name
                self.release(api)

    def test_seal_mode_verifies_the_checks_itself(self):
        """Seal must not rely on its `needs:` list to imply the checks passed."""
        api = FakeGitHub()
        api.failing_check = "迁移（Postgres 18 上 up / down / up）"
        with self.assertRaises(ValueError):
            gate.release(api, "seal", api.repo, api.commit, 2, 2, "v0.3.0")


class SenderTests(unittest.TestCase):
    def test_pinned_key_formats(self):
        for algorithm in ("ecdsa-sha2-nistp384", "ssh-ed25519"):
            self.assertEqual(sender.host_key_algorithm(f"{algorithm} AAAA"), algorithm)
        for invalid in ("ssh-rsa AAAA", "ecdsa-sha2-nistp256 AAAA", "ssh-ed25519 AAAA\nother"):
            with self.assertRaises(sender.DeliveryError):
                sender.host_key_algorithm(invalid)

    def test_auth_failure_distinguished_from_transient_network_error(self):
        self.assertIn("密钥交换", sender.ssh_auth_failure("no matching key exchange method found"))
        self.assertIn("公钥校验", sender.ssh_auth_failure("Host key verification failed"))
        self.assertIn("部署账号", sender.ssh_auth_failure("Permission denied (publickey)."))
        self.assertIsNone(sender.ssh_auth_failure("Connection timed out"))


class ReceiverTests(unittest.TestCase):
    def test_read_protocol_is_separate_between_keys(self):
        with tempfile.TemporaryDirectory() as work, patch.object(server, "STATE", Path(work)), \
                patch.object(server.os, "geteuid", return_value=0):
            for mode in server.KEY_ROLES.values():
                (Path(work) / mode / "42-1").mkdir(parents=True)
            server.set_status(Path(work) / "production/42-1", "success")
            with patch.dict(server.os.environ, {"SUDO_USER": "sloray-rehearse"}):
                self.assertEqual(server.main(["status 42-1"]), {"state": "missing"})
                for command in ("", "run production 42-1", "status 42-1; whoami", "status ../42-1"):
                    with self.assertRaises(server.Rejected):
                        server.main([command])
                with self.assertRaisesRegex(server.Rejected, "unexpected-rehearsal-baseline"):
                    server.main(["submit 42-1 v0.3.0 " + " ".join(["a" * 40] * 2 + ["a" * 64] * 2 + ["1"] * 2)])

    def test_exact_file_size_and_digest(self):
        class Stdin:
            buffer = io.BytesIO(b"abc")
        with tempfile.TemporaryDirectory() as work, patch.object(server.sys, "stdin", Stdin()):
            test_file = Path(work) / "archive"
            with self.assertRaisesRegex(server.Rejected, "upload-digest-mismatch"):
                server.receive_bytes(test_file, 3, "a" * 64)
            self.assertEqual(test_file.read_bytes(), b"abc")
            with self.assertRaisesRegex(server.Rejected, "incomplete-upload"):
                server.receive_bytes(Path(work) / "second", 1, "b" * 64)


if __name__ == "__main__":
    unittest.main(verbosity=2)
