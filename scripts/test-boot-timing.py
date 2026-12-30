# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The test of when scripts/live/boot-timing.py stops (#0668). It starts no host.

uv run scripts/test-boot-timing.py
"""

import contextlib
import datetime
import importlib.util
import io
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Sequence
from unittest.mock import Mock, patch

SCRIPT = pathlib.Path(__file__).resolve().parent / "live" / "boot-timing.py"
SPEC = importlib.util.spec_from_file_location("boot_timing", SCRIPT)
assert SPEC and SPEC.loader
timing = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(timing)


class LeaseTests(unittest.TestCase):
    def test_a_restart_releases_and_reaches_only_its_host(self) -> None:
        for named in (False, True):
            timing.create_help.cache_clear()
            project = "agentspace-tests" if named else "v0620-w-3000-125"
            host = "0620-w-3000-125-tests"
            target = {"platform": "windows/amd64", "project": project}
            if named:
                target["host"] = host
            operations: list[str] = []

            def run(args: Sequence[object], _seconds: float, words: str) -> subprocess.CompletedProcess[str]:
                argv = [str(a) for a in args]
                operations.append(words)
                if words == "lease create --help":
                    result = "--project <name>" + (" --host <name>" if named else "")
                elif words == "lease list":
                    rows = [
                        dict(target, state="ready", id="ours"),
                        dict(target, state="pending", id="other", host="another"),
                        dict(target, state="ready", id="another-os", platform="linux/arm64"),
                        dict(target, state="ready", id="another-project", project="other"),
                    ]
                    result = json.dumps({"leases": rows})
                elif words == "lease release":
                    self.assertEqual(argv[-1], "ours")
                    result = "{}"
                elif words == "status":
                    self.assertEqual(argv[argv.index("-Host") + 1], f"{project}.{host}" if named else project)
                    result = "State     stopped"
                elif words == "lease create":
                    self.assertEqual(argv[argv.index("--project") + 1], project)
                    self.assertEqual(argv.count("--host"), int(named))
                    if named:
                        self.assertEqual(argv[argv.index("--host") + 1], host)
                        self.assertEqual(argv[argv.index("--for") + 1], "agentspace")
                        self.assertEqual(argv[argv.index("--label") + 1], host.removesuffix("-tests"))
                    result = json.dumps(dict(target, state="ready", ssh={"host_alias": "old"}))
                else:
                    self.assertEqual(words, "ssh")
                    self.assertTrue(argv[-2] == (f"{project}-{host}.{project}.project.agentspace" if named else "old"))
                    result = (
                        "timing-ok" if argv[-1] == "echo timing-ok" else '{"up_ms":0,"reads":1,"bytes":2,"claude":1}'
                    )
                return subprocess.CompletedProcess(argv, 0, result, "")

            def verify(args: list[str]) -> tuple[int, str, str]:
                operations.append("project create")
                self.assertEqual(args[1:4], ["project", "create", "agentspace-tests"])
                return (
                    0,
                    json.dumps({"name": project, "github_token": "missing"}),
                    (
                        "agentspace project create: The GitHub token of agentspace-tests is not stored. A lease works without it; "
                        "gh and git over https on the project's hosts wait for it. To store it, a person runs this "
                        "at a console: agentspace-operator github-token -Project agentspace-tests"
                    ),
                )

            with patch.object(timing, "run", run), patch.object(timing.fleet, "run", verify):
                remember = Mock()
                self.assertEqual(timing.restart("v0620-w-3000-125", "w", remember)["result"], "ok")
                remember.assert_called_once()
            self.assertEqual(
                operations,
                [
                    "lease create --help",
                    *(["project create"] if named else []),
                    "lease list",
                    "lease release",
                    "status",
                    "lease create",
                    "ssh",
                    "ssh",
                ],
            )

    def test_no_restart_with_a_stored_token(self) -> None:
        answer = 0, json.dumps({"name": "agentspace-tests", "github_token": "stored"}), ""
        with (
            patch.object(timing, "create_help", return_value="--project <name> --host <name>"),
            patch.object(timing.fleet, "run", return_value=answer),
            patch.object(timing, "run") as run,
        ):
            with self.assertRaisesRegex(timing.Missed, "GitHub token"):
                timing.restart("v0620-w-3000-125", "w", Mock())
            run.assert_not_called()

        with (
            tempfile.TemporaryDirectory() as folder,
            patch.object(sys, "argv", ["boot-timing", "--out", folder, "--rounds", "1", "v0620-w-3000-125"]),
            patch.object(timing, "run") as cli,
            patch.object(timing.fleet, "run", return_value=answer),
            patch.object(
                timing, "stop_at", return_value=datetime.datetime.now().astimezone() + datetime.timedelta(hours=1)
            ),
            contextlib.redirect_stdout(io.StringIO()),
        ):
            cli.return_value = subprocess.CompletedProcess([], 0, "--project <name> --host <name>", "")
            self.assertEqual(timing.main(), 1)
            cli.assert_called_once()
            self.assertEqual(cli.call_args.args[2], "lease create --help")
            timing.create_help.cache_clear()


class StopTests(unittest.TestCase):
    def test_the_time_that_is_meant(self) -> None:
        """An hour past midnight, given in the evening, was once taken for a time already past."""
        for now, asked, meant in (
            ("2026-12-28T22:00", "1:00", "2026-12-29T01:00"),
            ("2026-12-28T10:00", "21:00", "2026-12-28T21:00"),
            ("2026-12-28T21:30", "21:00", "2026-12-28T21:00"),  # Just past: nothing more starts
            ("2026-12-29T00:30", "1:00", "2026-12-29T01:00"),
            ("2026-12-31T23:00", "0:15", "2027-01-01T00:15"),
        ):
            with self.subTest(now=now, asked=asked):
                found = timing.stop_at(asked, datetime.datetime.fromisoformat(now).astimezone())
                self.assertEqual(found, datetime.datetime.fromisoformat(meant).astimezone())


if __name__ == "__main__":
    unittest.main()
