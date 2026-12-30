# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Checks of sign-in-hosts.py with a made-up lease list and ssh replies (D259 H14).

Run with `uv run scripts/test-sign-in-hosts.py`. Every case gives --check. No program is started.
"""

import contextlib
import importlib.util
import io
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True


def lease(alias, host=None, *, project="demo", platform="linux/arm64", state="ready"):
    row = {"project": project, "platform": platform, "state": state, "ssh": {"host_alias": alias}}
    if host is not None:
        row["host"] = host
    return row


class SignInHosts(unittest.TestCase):
    def check_hosts(self, leases, *args, replies=None):
        asked = []
        output = io.StringIO()

        def run(command, **kwargs):
            if command == ["fake-cli", "lease", "list"]:
                return subprocess.CompletedProcess(command, 0, json.dumps({"leases": leases}))
            self.assertTrue(command[0] == "fake-ssh" and "BatchMode=yes" in command)
            alias, question = command[-2:]
            self.assertIn(question, ("bash -lc 'codex login status'", "bash -lc 'claude auth status'"))
            asked.append((alias, question))
            return subprocess.CompletedProcess(command, (replies or {}).get(alias, 0))

        with tempfile.TemporaryDirectory() as home:
            env = {
                "HOME": home,
                "USERPROFILE": home,
                "AWS_CONFIG_FILE": str(pathlib.Path(home) / "aws-config"),
                "SIGN_IN_AGENTSPACE": "fake-cli",
                "SIGN_IN_SSH": "fake-ssh",
            }
            script = pathlib.Path(__file__).with_name("sign-in-hosts.py")
            with (
                patch.dict(os.environ, env, clear=True),
                patch.object(sys, "argv", [script.name, "--check", *args]),
                patch.object(subprocess, "run", side_effect=run),
                patch.object(subprocess, "Popen", side_effect=AssertionError("A real program was started")),
                contextlib.redirect_stdout(output),
            ):
                spec = importlib.util.spec_from_file_location("sign_in_hosts", script)
                assert spec is not None and spec.loader is not None
                program = importlib.util.module_from_spec(spec)
                spec.loader.exec_module(program)
                with patch.object(program, "sign_in", side_effect=AssertionError("A sign-in was attempted")):
                    result = program.main()
        self.assertTrue(all(alias not in output.getvalue() for alias, _ in asked), "A lease alias was printed")
        return result, output.getvalue().splitlines(), asked

    def test_three_hosts_one_project_and_platform_one_check_each_with_its_own_lease(self):
        leases = [
            lease("first-lease", "compile"),
            lease("unused-lease", "compile"),
            lease("second-lease", "review"),
            lease("third-lease", "test"),
            lease("earlier-lease", "review", state="released"),
            lease("waiting-lease", "deploy", state="pending"),
            lease("other-system", "desktop", platform="windows/amd64"),
            lease("other-project", "compile", project="other"),
        ]
        code, lines, asked = self.check_hosts(
            leases, "--only", "codex", "demo", replies={"second-lease": 1, "third-lease": 255}
        )
        self.assertEqual(code, 1)
        self.assertTrue(
            asked
            == [(alias, "bash -lc 'codex login status'") for alias in ("first-lease", "second-lease", "third-lease")],
            "A host was missed, repeated or asked through the wrong lease",
        )
        self.assertEqual(
            lines,
            [
                "demo.compile (linux/arm64), codex: signed in",
                "demo.review (linux/arm64), codex: NOT signed in",
                "demo.test (linux/arm64), codex: could not be asked",
                "",
                "Left: demo.review (linux/arm64), codex; demo.test (linux/arm64), codex",
            ],
        )

    def test_original_hosts_keep_their_labels_alongside_named_hosts(self):
        leases = [
            lease("first-lease"),
            lease("unused-lease"),
            lease("second-lease", platform="linux/amd64"),
            lease("third-lease", "build", platform="linux/amd64"),
            lease("fourth-lease", "build", project="other"),
        ]
        code, lines, asked = self.check_hosts(leases)
        self.assertEqual(code, 0)
        self.assertEqual(len(asked), 8)
        for host in (
            "demo (linux/arm64)",
            "demo (linux/amd64)",
            "demo.build (linux/amd64)",
            "other.build (linux/arm64)",
        ):
            for program in ("codex", "claude"):
                self.assertEqual(lines.count(f"{host}, {program}: signed in"), 1)
        self.assertEqual(lines[-1], "All signed in")

    def test_a_filter_with_no_ready_linux_host_asks_nothing(self):
        leases = [lease("wrong-project", "test"), lease("wrong-state", "build", project="other", state="expired")]
        code, lines, asked = self.check_hosts(leases, "other")
        self.assertEqual(code, 2)
        self.assertFalse(asked)
        self.assertEqual(lines, ["other: no Linux host with a ready lease", "No host is up to sign in on"])


if __name__ == "__main__":
    unittest.main()
