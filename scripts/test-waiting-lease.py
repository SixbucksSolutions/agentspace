#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of scripts/live/waiting-lease.py (#0680). Run with `uv run scripts/test-waiting-lease.py`.

RFC 2119 keywords; the capitals are load-bearing. Linux alone, on agentspace's EC2 host. A stand-in plays the keeper program, with
its interpreter's full path. No test MAY reach a real host, AWS or the real agentspace programs, and every path is in a throwaway
folder. What Windows does with the stand-in guard, a .cmd file there, is not shown here.
"""

import contextlib
import importlib.util
import io
import json
import os
import pathlib
import sys
import tempfile
import unittest
from types import SimpleNamespace
from typing import Any

sys.dont_write_bytecode = True
PROGRAM = pathlib.Path(__file__).resolve().parent / "live" / "waiting-lease.py"
NO_ROOM = "The lease's host is not ready: AWS has no m9g.large host free in us-east-2a."

# It says what the test planned, then makes the lease ready, and says no-board until the lease is released.
KEEPER = f"""#!{os.path.realpath(sys.executable)} -I
import json, os, pathlib, subprocess, sys, time
home = pathlib.Path(__file__).parent
(home / "started").write_text(json.dumps([sys.argv[1:], subprocess.run([os.environ["AGENTSPACE_GUARD_CMD"]]).returncode]))
folder = home / ".agentspace"
def say(text):
    with open(folder / "attention.log", "a") as f:
        f.write("2026-12-30T08:15:02Z " + text + "\\n")
def state(new=None):
    if new:
        (folder / "leases.json").write_text(json.dumps({{"leases": [{{"id": "made-up", "state": new}}]}}))
    return json.loads((folder / "leases.json").read_text())["leases"][0]["state"]
for line in json.loads((home / "plan").read_text()):
    if line == "end":
        sys.exit(3)
    say(line)
state("ready")
say("no-board begun lease=made-up project=p host=p reason=X.")
while state() != "released":
    time.sleep(0.01)
say("no-board over lease=made-up project=p host=p reason=Y.")
time.sleep(60)
"""


class WaitingLease(unittest.TestCase):
    def shown(self, *plan: str) -> tuple[list[str], str]:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = pathlib.Path(folder.name)
        (self.home / ".agentspace").mkdir()
        (self.home / "plan").write_text(json.dumps(plan))
        program = self.home / "agentspace-keeper"
        program.write_text(KEEPER)
        program.chmod(0o700)
        spec = importlib.util.spec_from_file_location("waiting_lease", PROGRAM)
        assert spec is not None
        assert spec.loader is not None
        module: Any = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        module.OVER_WITHIN = 2
        leases = self.home / ".agentspace" / "leases.json"

        def lease_cli(*args: str) -> Any:
            self.assertEqual(args[:2], ("lease", "create"))
            self.assertNotIn("--wait", args)
            self.assertEqual(args[args.index("--host") + 1], "0680-arm-tests")
            leases.write_text(json.dumps({"leases": [{"id": "made-up", "state": "pending"}]}))
            return {"id": "made-up", "state": "pending"}

        def release() -> None:
            leases.write_text(json.dumps({"leases": [{"id": "made-up", "state": "released"}]}))

        def text_of(path: pathlib.Path) -> str:
            return path.read_text()

        def whose(folder: pathlib.Path, *, named_only: bool) -> list[str]:
            self.assertEqual(folder, self.home)
            self.assertTrue(named_only)
            return ["--host", "0680-arm-tests"]

        host = SimpleNamespace(
            home=self.home,
            bin=self.home,
            env={"PATH": "/usr/bin:/bin"},
            name="p",
            whose=whose,
            platform="linux/arm64",
            lease_cli=lease_cli,
            release=release,
        )
        fleet = SimpleNamespace(text_of=text_of)
        new: Any = SimpleNamespace(
            PAUSE=0.005, END="", WINDOWS=False, mask=str, ended=str, Trouble=RuntimeError, fleet=fleet
        )
        with contextlib.redirect_stdout(io.StringIO()) as out:
            missing = module.Run(new, host, self.home / "provision").shown("m", True)
        return missing, out.getvalue()

    @staticmethod
    def wait(word: str, reason: str) -> str:
        return f"waiting {word} lease=made-up project=p host=p reason={reason}"

    def test_all_of_it_is_seen(self) -> None:
        missing, said = self.shown(self.wait("begun", NO_ROOM), self.wait("over", "The lease is ready."))
        self.assertEqual(missing, [], said)
        for part in ("waiting begun", "The lease is ready", "waiting over", "no-board begun", "no-board over"):
            self.assertIn(part, said)

    def test_the_keeper_program_gets_a_guard_that_does_nothing_and_no_ssh(self) -> None:
        self.shown(self.wait("begun", NO_ROOM), self.wait("over", "The lease is ready."))
        words, guard = json.loads((self.home / "started").read_text())
        self.assertEqual((words[:2], guard), (["-Watch", "-SshExe"], 0))
        self.assertFalse(pathlib.Path(words[2]).exists())

    def test_a_line_said_twice_is_not_a_pass(self) -> None:
        begun = self.wait("begun", NO_ROOM)
        self.assertEqual(len(self.shown(begun, begun, self.wait("over", "The lease is ready."))[0]), 2)

    def test_a_line_with_another_reason_is_not_a_pass(self) -> None:
        plan = (self.wait("begun", "The lease gives no reason yet."), self.wait("over", "The lease is ready."))
        self.assertEqual(len(self.shown(*plan)[0]), 1)

    def test_a_wait_that_is_not_over_is_not_a_pass(self) -> None:
        self.assertEqual(len(self.shown(self.wait("begun", NO_ROOM))[0]), 1)

    def test_a_keeper_program_that_ends_by_itself_is_a_failure(self) -> None:
        with self.assertRaisesRegex(RuntimeError, "ended by itself: 3"):
            self.shown("end")


if __name__ == "__main__":
    unittest.main()
