#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of scripts/live/no-room.py (#0679).

  uv run scripts/test-no-room.py            Runs every test
  uv run scripts/test-no-room.py <test> ... Runs those tests, by name

RFC 2119 keywords; the capitals are load-bearing. Linux alone, on agentspace's EC2 host. Stand-ins play the AWS CLI, the lease CLI
and the operator, each with its interpreter's full path. No test MAY reach a network, a real host, a real AWS or the real
agentspace programs, and every path is in a throwaway folder. What Windows does with the two .cmd files is not shown here.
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
import time
import unittest
from types import SimpleNamespace
from typing import Any

sys.dont_write_bytecode = True
LIVE = pathlib.Path(__file__).resolve().parent / "live"
PROGRAM = LIVE / "no-room.py"
START = ["--region", "us-east-2", "--output", "json", "ec2", "start-instances", "--instance-ids", "i-0123456789abcdef0"]
HEAD = f"#!{os.path.realpath(sys.executable)} -I\nimport json, os, pathlib, subprocess, sys, time\nHERE = pathlib.Path(__file__).parent\n"

AWS = (
    HEAD
    + """
given = "" if sys.stdin.isatty() else sys.stdin.read()
with open(HERE / "aws.log", "a") as f:
    f.write(json.dumps([sys.argv[1:], given, os.environ.get("MADE_UP")]) + "\\n")
print("The real answer")
print("The real error", file=sys.stderr)
sys.exit(7 if "fails" in sys.argv else 0)
"""
)
# As the driver does: a `get` of a pending lease starts a run when the last one is old enough.
LEASE = (
    HEAD
    + """
state = HERE / "state"
if sys.argv[2] == "create":
    assert sys.argv[-7:] == ["1h", "--for", "made-up", "--host", "0678-gpu-tests", "--gpu", "l4"]
    assert sys.argv[sys.argv.index("--size") + 1] == "l"
    state.write_text("pending")
else:
    now, last = state.read_text(), HERE / "last"
    if now == "pending":
        note = HERE / "note"
        if note.exists():
            print("agentspace lease get: warning: " + note.read_text(), file=sys.stderr)
        if not last.exists() or time.time() - float(last.read_text()) > 0.5:
            last.write_text(str(time.time()))
            subprocess.run([os.environ["AGENTSPACE_PROVISION_CMD"], "provision", "-Host", "made up"], check=False)
print(json.dumps({"id": "made-up", "state": state.read_text()}))
"""
)
OPERATOR = (
    HEAD
    + """
assert sys.argv[1:] == ["provision", "-Host", "made up"]
with open(HERE / "runs", "a") as f:
    f.write("begun\\n")
done = subprocess.run([os.environ["AGENTSPACE_AWS_CMD"], "ec2", "start-instances"], stdin=subprocess.DEVNULL, capture_output=True, text=True, check=False)
if done.returncode == 0:
    (HERE / "state").write_text("ready")
elif "InsufficientInstanceCapacity" in done.stderr and "@SAYS@":
    (HERE / "note").write_text("AWS has no m9g.xlarge host free in us-east-2a.")
"""
)


def load() -> Any:
    spec = importlib.util.spec_from_file_location("no_room", PROGRAM)
    assert spec is not None
    assert spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class NoRoom(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.there = pathlib.Path(folder.name)
        self.program("aws", AWS)

    def program(self, name: str, text: str) -> pathlib.Path:
        path = self.there / name
        path.write_text(text)
        path.chmod(0o700)
        return path

    def aws(self, until: str | None, *args: str, given: str = "") -> subprocess.CompletedProcess[str]:
        file = self.there / "until"
        if until is not None:
            file.write_text(until)
        return subprocess.run(
            [sys.executable, "-I", PROGRAM, "aws", file, self.there / "aws", *args],
            input=given,
            capture_output=True,
            text=True,
            check=False,
            env={"MADE_UP": "kept"},
        )

    def calls(self) -> list[Any]:
        log = self.there / "aws.log"
        return [json.loads(line) for line in log.read_text().splitlines()] if log.exists() else []

    def test_a_start_is_refused_in_awss_words_and_never_reaches_aws(self) -> None:
        done = self.aws(str(time.time() + 60), *START)
        self.assertEqual((done.returncode, done.stdout, self.calls()), (254, "", []))
        self.assertIn("(InsufficientInstanceCapacity) when calling the StartInstances operation", done.stderr)

    def test_a_start_after_the_time_goes_to_aws(self) -> None:
        done = self.aws(str(time.time() - 1), *START)
        self.assertEqual((done.returncode, done.stdout), (0, "The real answer\n"))
        self.assertEqual(self.calls(), [[START, "", "kept"]])

    def test_every_other_call_goes_to_aws_as_it_came(self) -> None:
        until = str(time.time() + 60)
        for args in (
            ["ec2", "describe-instances", "--filters", "Name=tag:Name,Values=start-instances", 'a "b" c'],
            ["cloudformation", "deploy", "fails"],
            ["ssm", "start-session", "ec2"],
        ):
            done = self.aws(until, *args, given="kept too")
            self.assertEqual((done.stdout, done.stderr), ("The real answer\n", "The real error\n"))
            self.assertEqual(done.returncode, 7 if "fails" in args else 0)
            self.assertEqual(self.calls()[-1], [args, "kept too", "kept"])

    def test_a_time_that_cannot_be_read_lets_no_start_through(self) -> None:
        for until in (None, "", "soon"):
            self.assertNotEqual(self.aws(until, *START).returncode, 0)
        self.assertEqual(self.calls(), [])

    def shown(self, minutes: float, says: str = "yes") -> tuple[int, str]:
        """`show` on a host of stand-ins, with a real one's few members."""
        self.program("agentspace", LEASE)
        self.program("agentspace-operator", OPERATOR.replace("@SAYS@", says))
        module = load()

        def run(command: list[Any], env: dict[str, str], cwd: pathlib.Path, seconds: float) -> tuple[int, str, str]:
            done = subprocess.run(
                command,
                stdin=subprocess.DEVNULL,
                env=env,
                cwd=cwd,
                timeout=seconds,
                capture_output=True,
                text=True,
                check=False,
            )
            return done.returncode, done.stdout, done.stderr

        env = {"PATH": "/usr/bin:/bin"}
        runs = self.there / "runs"

        def steps(_skip: int) -> list[dict[str, str]]:
            count = len(runs.read_text().splitlines()) if runs.exists() else 0
            return [{"step": "run", "outcome": "begun", "at": "then"}] * count

        def lease_cli(*args: str) -> Any:
            return json.loads(run([self.there / "agentspace", *args], env, self.there, 60)[1])

        host = SimpleNamespace(
            home=self.there,
            bin=self.there,
            env=env,
            name="made-up",
            platform="linux/arm64",
            steps=steps,
            lease_cli=lease_cli,
            log_length=lambda: 0,
            host={"size": "l", "system": "gpu"},
            whose=lambda _bin: ["--for", "made-up", "--host", "0678-gpu-tests"],
        )
        new = SimpleNamespace(PAUSE=0.02, END="", run=run, mask=str, ended=str, Trouble=RuntimeError)
        with contextlib.redirect_stdout(io.StringIO()) as out:
            code = module.show(new, host, module.prepare(host, str(self.there / "aws"), minutes))
        return code, out.getvalue()

    def test_a_lease_says_no_room_and_is_ready_by_a_later_try(self) -> None:
        code, said = self.shown(0.03)
        self.assertEqual(code, 0, said)
        self.assertEqual(said.count("AWS has no m9g.xlarge host free in us-east-2a."), 1, said)
        self.assertIn("Try 2 began", said)
        self.assertRegex(said, r"The lease is ready, after [2-9] tries")
        self.assertEqual(self.calls(), [[["ec2", "start-instances"], "", None]])

    def test_a_path_that_a_cmd_file_cannot_hold_is_refused(self) -> None:
        module = load()
        for name in ('a"b', "a%b", "a'b", "caf\u00e9"):
            host = SimpleNamespace(home=self.there / name, bin=self.there)
            with self.assertRaises(ValueError):
                module.words(host, "aws")
        module.words(SimpleNamespace(home=self.there, bin=self.there), "aws")

    def test_a_ready_lease_with_no_line_shows_nothing(self) -> None:
        code, said = self.shown(0.03, says="")
        self.assertEqual(code, 1, said)
        self.assertIn("Not shown: no line said that AWS has no host free", said)


if __name__ == "__main__":
    unittest.main()
