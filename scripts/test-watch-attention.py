#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of scripts/watch-attention.ps1 (E1.20-T01-S03, #0680; D252 A19).

RFC 2119 keywords; the capitals are load-bearing.

Run with `uv run scripts/test-watch-attention.py -v`. The standard library, and PowerShell 7 as `pwsh`.

Each test runs the watch over a throwaway state folder, with a stand-in for the keeper program: a copy of the system's own
shell under a name of its own, which reads its standard input until the test closes it. No test reads the real state folder,
and none ends a process: a stand-in ends when its input is closed, and a watch at the end of its window.
"""

import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from datetime import UTC, datetime, timedelta
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent
WATCH = ROOT / "scripts" / "watch-attention.ps1"
WINDOWS = os.name == "nt"
STAMP = "2026-12-30T08:15:02Z"
WAITING = f"{STAMP} waiting begun lease=aaaaaaaa-0000-4000-8000-000000000000 project=demo host=demo reason=No room."
WAITING_OVER = WAITING.replace("begun", "over").replace("No room.", "The lease is ready.")
UNREAD = WAITING.replace("waiting", "unreadable").replace("aaaaaaaa", "bbbbbbbb")
MISSING = "KEEPER NOT RUNNING"


class Watch(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="agentspace-watch-attention-")
        self.addCleanup(folder.cleanup)
        self.state = Path(folder.name)
        self.log = self.state / "attention.log"
        shell = Path(os.environ["SYSTEMROOT"], "System32", "cmd.exe") if WINDOWS else Path("/bin/dash")
        self.keeper = self.state / ("held-keeper.exe" if WINDOWS else "held-keeper")
        shutil.copy(shell.resolve(), self.keeper)

    def stand_in(self):
        """A program whose file is the stand-in keeper, until its input is closed."""
        words = ["/d", "/c", "set /p x="] if WINDOWS else ["-c", "read x"]
        held = subprocess.Popen(
            [self.keeper, *words], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
        )
        self.addCleanup(self.let_go, held)
        return held

    @staticmethod
    def let_go(held):
        if held.stdin and not held.stdin.closed:
            held.stdin.close()
        held.wait(timeout=60)

    def start(self, seconds):
        env = dict(os.environ, AGENTSPACE_STATE_DIR=str(self.state), USERPROFILE=str(self.state), HOME=str(self.state))
        options = ["-WindowMinutes", str(seconds / 60), "-KeeperExe", str(self.keeper), "-LookSeconds", "0.2"]
        watch = subprocess.Popen(
            ["pwsh", "-NoProfile", "-File", str(WATCH), *options, "-KeeperSeconds", "0.5"],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            env=env,
        )
        self.addCleanup(watch.wait, 120)
        self.assertTrue(self.line(watch).startswith("Armed: "))
        return watch

    @staticmethod
    def line(watch):
        """The watch's next line, waited for."""
        return watch.stdout.readline().removesuffix("\n")

    def end(self, watch):
        """The lines between the first and the last, and that the watch ended by itself, saying so."""
        lines = watch.communicate(timeout=120)[0].splitlines()
        self.assertEqual(watch.returncode, 0)
        self.assertRegex(lines[-1], r"^ATTENTION WATCH window ended after .* minutes; re-arm it$")
        return lines[:-1]

    def write(self, *lines, end="\n"):
        with self.log.open("a", encoding="utf-8", newline="") as log:
            log.write("\n".join(lines) + end)

    def test_what_is_open_is_said_when_it_is_armed_and_what_is_over_is_not(self):
        other = WAITING.replace("aaaaaaaa", "cccccccc")
        self.write(WAITING, other, UNREAD, WAITING_OVER)
        self.stand_in()
        self.assertEqual(self.end(self.start(3)), [f"Still open: {other}", f"Still open: {UNREAD}"])

    def test_disk_notice_tracks_the_host_and_deadline(self):
        first = f"{STAMP} ending begun end={STAMP} project=demo host=demo reason=Source disk."
        moved = first.replace(f"end={STAMP}", "end=2026-12-30T09:15:02Z")
        blocked = first.replace("ending", "disks").replace("Source disk.", "The machine is running.")
        self.write(first, moved, first.replace("begun", "over"), blocked)
        self.stand_in()
        watch = self.start(3)
        self.assertEqual(self.line(watch), f"Still open: {moved}")
        self.assertEqual(self.line(watch), f"Still open: {blocked}")
        closed = [line.replace("begun", "over") for line in (moved, blocked)]
        self.write(*closed)
        self.assertEqual(self.end(watch), closed)

    def test_recent_limit_questions_repeat_at_start_and_new_ones_are_shown_once(self):
        now = datetime.now(UTC)
        question = "limit project=demo request=1 most_hosts asked=9 limit=8"
        recent = f"{now:%Y-%m-%dT%H:%M:%SZ} {question}"
        old = f"{now - timedelta(hours=2):%Y-%m-%dT%H:%M:%SZ} {question}"
        self.write(old, recent)
        self.stand_in()
        watch = self.start(3)
        self.assertEqual(self.line(watch), recent)
        new = recent.replace("request=1 most_hosts asked=9 limit=8", "request=2 gpus asked=l40s limit=l4")
        self.write(new, new + " trailing data")
        self.assertEqual(self.end(watch), [new])

    def test_a_new_line_is_said_once_as_it_stands_and_only_when_it_is_whole(self):
        self.write(WAITING)
        self.stand_in()
        watch = self.start(6)
        self.assertEqual(self.line(watch), f"Still open: {WAITING}")
        self.write(UNREAD[:40], end="")
        time.sleep(1)
        self.write(UNREAD[40:], WAITING_OVER, "A line of another form")
        self.assertEqual(self.end(watch), [UNREAD, WAITING_OVER])

    def test_a_missing_log_is_no_failure_and_its_first_line_is_said(self):
        self.stand_in()
        watch = self.start(5)
        time.sleep(1)
        self.write(UNREAD)
        self.assertEqual(self.end(watch), [UNREAD])

    def test_a_log_that_was_replaced_is_read_from_its_start(self):
        self.write(WAITING, WAITING_OVER)
        self.stand_in()
        watch = self.start(6)
        time.sleep(1)
        self.log.unlink()
        time.sleep(1)
        self.write(UNREAD)
        self.assertEqual(self.end(watch), [UNREAD])

    def test_a_log_that_cannot_be_read_is_said_once_and_what_is_open_comes_after(self):
        if WINDOWS or os.geteuid() == 0:
            self.skipTest("The log is closed to its reader by its mode, which holds for a plain user off Windows")
        self.write(WAITING)
        self.log.chmod(0)
        self.stand_in()
        watch = self.start(5)
        self.assertEqual(self.line(watch), "ATTENTION WATCH cannot read attention.log; it goes on trying")
        self.log.chmod(0o600)
        self.assertEqual(self.end(watch), [f"Still open: {WAITING}"])

    def test_a_keeper_that_does_not_run_is_said_once_and_again_when_it_runs(self):
        watch = self.start(8)
        self.assertIn(MISSING, self.line(watch))
        self.stand_in()
        self.assertEqual(self.end(watch), ["The keeper program runs again"])

    def test_a_keeper_that_ends_is_said(self):
        held = self.stand_in()
        watch = self.start(6)
        time.sleep(1.5)
        self.let_go(held)
        lines = self.end(watch)
        self.assertEqual(len(lines), 1)
        self.assertIn(MISSING, lines[0])

    def test_a_keeper_that_is_back_within_three_more_looks_is_not_said(self):
        held = self.stand_in()
        watch = self.start(6)
        time.sleep(1.5)
        self.let_go(held)
        time.sleep(0.9)
        self.stand_in()
        self.assertEqual(self.end(watch), [])

    def test_a_program_of_the_keepers_name_in_another_folder_is_not_the_keeper(self):
        elsewhere = self.state / "elsewhere"
        elsewhere.mkdir()
        named = self.keeper
        self.keeper = elsewhere / named.name
        shutil.copy(named, self.keeper)
        self.stand_in()
        self.keeper = named
        lines = self.end(self.start(3))
        self.assertEqual(len(lines), 1)
        self.assertIn(MISSING, lines[0])

    def test_it_writes_nothing(self):
        self.write(WAITING)
        before = (sorted(p.name for p in self.state.iterdir()), self.log.read_bytes())
        self.stand_in()
        self.end(self.start(2))
        names = [n for n in sorted(p.name for p in self.state.iterdir()) if not n.startswith(".")]
        self.assertEqual((names, self.log.read_bytes()), before)


if __name__ == "__main__":
    unittest.main()
