# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Offline tests of the keeper's version watch (#0701, D255 H11)."""

import contextlib
import datetime
import functools
import io
import json
import pathlib
import sys
import tempfile
import time
import types
import unittest
from typing import Any
from unittest import mock

sys.dont_write_bytecode = True

import versions  # noqa: E402  # Keep our own module's bytecode out of the checkout

HERE = pathlib.Path(__file__).resolve().parent
SOURCE = (HERE / "watch-versions.py").read_text("utf-8")
METADATA = "https://raw.githubusercontent.com/PowerShell/PowerShell/master/tools/metadata.json"
GITHUB = "https://api.github.com/repos/{}/releases?per_page=100"
TAILSCALE = "https://pkgs.tailscale.com/stable/?mode=json"
DAY = datetime.timedelta(days=1)
EPOCH = datetime.datetime(2026, 12, 30, 12, tzinfo=datetime.UTC)


class EndOfWatch(Exception):
    """The test has observed every planned day."""


def release(version, published):
    return {"tag_name": f"v{version}", "published_at": published.isoformat(), "draft": False, "prerelease": False}


class WatchVersions(unittest.TestCase):
    source = SOURCE

    def setUp(self):
        folder = pathlib.Path(self.enterContext(tempfile.TemporaryDirectory(prefix="watch-versions-")))
        self.state = folder / "state" / "seen"
        self.root = folder / "checkout"
        self.now = EPOCH
        self.answers: dict[str, Any] = {}
        self.asked: list[str] = []
        self.offline = False
        self.track("box/windows/powershell-7.ps1", "$PowerShell7Version = '7.7.0'\n")
        self.track("box/windows/agentspace-tailscale.ps1", "$tailscaleVersion = '1.90.1'\n")
        self.powershell("7.7.1", EPOCH - 5 * DAY)
        self.tool("alpha", "7.7.1", EPOCH - 5 * DAY)
        self.tool("young", "1.0.1", EPOCH - 2 * DAY)
        self.answers[TAILSCALE] = {"MSIsVersion": "1.106.6"}

    def track(self, name, content):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, "utf-8")

    def powershell(self, version, published, *, lts=("7.6.11",)):
        self.answers[METADATA] = {"StableReleaseTag": f"v{version}", "LTSReleaseTag": [f"v{one}" for one in lts]}
        self.answers[GITHUB.format("PowerShell/PowerShell")] = [release(version, published)]

    def tool(self, name, version, published):
        address = f"https://github.com/example/{name}/releases/download/v1.0.0/archive.zip"
        self.track(f"{name}.py", f'ARCHIVE = "{address}"\n')
        self.answers[GITHUB.format(f"example/{name}")] = [release(version, published)]

    def tracked(self, root):
        return sorted(path.relative_to(root).as_posix() for path in root.rglob("*") if path.is_file())

    def fetch(self, address, question=None):
        self.assertIsNone(question)
        self.assertIn(address, self.answers, f"No answer is kept for {address}")
        self.asked.append(address)
        if self.offline:
            raise versions.NotFoundError("The place answered 503")
        return json.dumps(self.answers[address]).encode(), None

    def run_it(self, *, next_days=(), resume_delay=None):
        """Run the real loop with a clock and a sleep that advances through the stand-ins."""
        module: Any = types.ModuleType("watch_versions_under_test")
        module.__file__ = str(HERE / "watch-versions.py")
        exec(compile(self.source, "watch-versions.py", "exec"), module.__dict__)  # noqa: S102  # Our own script and plants
        said = io.StringIO()
        lines: list[list[str]] = []
        changes = iter(next_days)
        test = self

        class Clock(datetime.datetime):
            @classmethod
            def now(cls, tz=None):
                return test.now.astimezone(tz) if tz else test.now.replace(tzinfo=None)

        def sleep(seconds):
            if resume_delay is not None:
                self.assertEqual(seconds, resume_delay)
                raise EndOfWatch
            self.assertEqual(seconds, DAY.total_seconds())
            lines.append(said.getvalue().splitlines())
            said.seek(0)
            said.truncate(0)
            self.now += DAY
            try:
                change = next(changes)
            except StopIteration:
                raise EndOfWatch from None
            change()

        args = ["watch-versions.py", "--root", str(self.root), "--state", str(self.state)]
        if not next_days and resume_delay is None:
            args.append("--once")
        fetch = functools.lru_cache(None)(self.fetch)
        with (
            mock.patch.object(versions, "tracked", self.tracked),
            mock.patch.object(versions, "fetch", fetch),
            mock.patch.object(versions, "NOW", self.now),
            mock.patch.object(datetime, "datetime", Clock),
            mock.patch.object(sys, "argv", args),
            mock.patch.object(time, "sleep", sleep),
            contextlib.redirect_stdout(said),
            contextlib.redirect_stderr(said),
        ):
            if next_days or resume_delay is not None:
                with self.assertRaises(EndOfWatch):
                    module.main()
            else:
                self.assertEqual(module.main(), 0)
                lines.append(said.getvalue().splitlines())
        return lines

    def test_first_pass_puts_powershell_first_and_skips_young_and_unknown_ages(self):
        # Both tools share a version number, and two files pin PowerShell.
        self.track("box/windows/install.ps1", "$PowerShell7Version = '7.7.0'\n")
        [lines] = self.run_it()
        self.assertEqual(len(lines), 2, lines)
        self.assertIn("PowerShell 7.7.1", lines[0])
        self.assertIn("alpha 7.7.1", lines[1])

    def test_a_new_process_does_not_repeat_a_tool_and_its_version(self):
        [first] = self.run_it()
        self.assertEqual(len(first), 2, first)
        self.assertEqual(self.run_it(), [[]])

    def test_a_monitor_restart_waits_out_the_rest_of_the_day(self):
        self.run_it()
        self.asked.clear()
        self.now += datetime.timedelta(minutes=28)
        self.run_it(resume_delay=DAY.total_seconds() - 28 * 60)
        self.assertFalse(self.asked)

    def test_a_missing_powershell_pin_is_reported(self):
        self.track("box/windows/powershell-7.ps1", "# Lost the pin")
        [lines] = self.run_it()
        self.assertIn("No PowerShell pin found", lines[-1])

    def test_later_passes_see_time_fresh_releases_and_a_newly_pinned_tool(self):
        def no_changes():
            pass

        def new_tool_and_release():
            self.powershell("7.7.2", EPOCH - 3 * DAY)
            self.tool("beta", "1.0.2", EPOCH - 3 * DAY)

        first, second, third = self.run_it(next_days=(no_changes, new_tool_and_release))
        self.assertEqual(len(first), 2, first)
        self.assertEqual(len(second), 1, second)
        self.assertIn("young 1.0.1", second[0])
        self.assertEqual(len(third), 2, third)
        self.assertIn("PowerShell 7.7.2", third[0])
        self.assertIn("beta 1.0.2", third[1])
        self.assertEqual(self.asked.count(METADATA), 3)

    def test_one_line_for_a_day_without_internet_and_then_recovery(self):
        self.offline = True

        def recover():
            self.offline = False

        outage, recovered = self.run_it(next_days=(recover,))
        self.assertEqual(len(outage), 1, outage)
        self.assertRegex(outage[0], r"(?i)internet|network")
        self.assertTrue(recovered, recovered)
        self.assertIn("PowerShell 7.7.1", recovered[0])

    def test_d254_conflict_is_named_before_other_findings(self):
        self.powershell("7.8.0", EPOCH - 5 * DAY)
        [lines] = self.run_it()
        self.assertEqual(len(lines), 2, lines)
        self.assertIn("D254", lines[0])
        self.assertIn("alpha 7.7.1", lines[1])


if __name__ == "__main__":
    unittest.main()
