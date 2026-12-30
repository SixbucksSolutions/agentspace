#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Tests the rehearsal verdict, report and cleanup with stand-ins for both relays."""

import contextlib
import importlib.util
import io
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest
from typing import Any
from unittest.mock import patch

sys.dont_write_bytecode = True

SCRIPTS = pathlib.Path(__file__).resolve().parent
CARD = "0658"
BASE_SHA = "a" * 40
CANDIDATE_SHA = "b" * 40
BASE_VERSION = "7.7.1"
CANDIDATE_VERSION = "7.7.0"
BASE_DIGEST = "c" * 64
CANDIDATE_DIGEST = "d" * 64
HOSTS = "17-20"
FLEET_HOSTS = ["17", "18", "19", "20"]
FRESH = [f"v{CARD}-win-01{suffix}" for suffix in "abcd"]
UPGRADE = f"v{CARD}-win-02a"
GPU = f"v{CARD}-gpu-01a"
CUT_FILE = "conformance/operator/test-rehearsal.ps1"
WARNING = f"This host has PowerShell {BASE_VERSION} until its next start, which puts {CANDIDATE_VERSION} in its place"
MAY_GO_IN = "MAY GO IN"
MUST_NOT_GO_IN = "MUST NOT GO IN"


def pins(repo: pathlib.Path, ref: str) -> tuple[str, str, str]:
    return {
        "origin/main": (BASE_SHA, BASE_VERSION, BASE_DIGEST),
        CANDIDATE_SHA: (CANDIDATE_SHA, CANDIDATE_VERSION, CANDIDATE_DIGEST),
    }[ref]


def reply(act: str, rows: list[dict[str, Any]]) -> tuple[int, str]:
    return 0, "NEW-HOSTS " + json.dumps({"act": act, "rows": rows}) + "\n"


def reject_subprocess(*args: object, **kwargs: object) -> None:
    raise AssertionError("The rehearsal test must use stand-ins for every subprocess")


class RelayStandIns:
    def __init__(self, root: pathlib.Path) -> None:
        self.spool = root / "fleet"
        self.spool.mkdir()
        self.introduced: dict[str, str] = {}
        self.by_rehearsal: dict[str, list[str]] = {}
        self.probes: list[str] = []
        self.retired: list[str] = []
        self.checked: list[str] = []
        self.power: list[str] = []
        self.fault = ""
        self.candidate_seconds = 100.0

    def new_host_job(self, spool: pathlib.Path, job: dict[str, Any], timeout: float) -> tuple[int | None, str]:
        if spool == self.spool:
            raise AssertionError("The new-host relay was sent to the Windows fleet spool")
        act = job["act"]
        if act == "rehearse-make":
            return self.make(job)
        if act == "script":
            return self.probe(job["name"])
        if act == "sync":
            if job["hosts"] != [UPGRADE] or job["commit"] != CANDIDATE_SHA:
                raise AssertionError("Sync did not target the upgrade host and candidate commit")
            warnings = [WARNING]
            if self.fault == "missing warning":
                warnings = []
            if self.fault == "duplicate warning":
                warnings.append(WARNING)
            return reply(act, [{"name": UPGRADE, "commit": CANDIDATE_SHA, "warnings": warnings}])
        if act == "restart":
            if job["hosts"] != [UPGRADE]:
                raise AssertionError("Restart did not target the upgrade host")
            return reply(act, [{"name": UPGRADE, "commit": CANDIDATE_SHA, "ready_s": 100.0, "stop_s": 15.0}])
        if act == "retire":
            names = job["hosts"] or self.by_rehearsal.get(job.get("rehearsal", ""), [])
            self.retired.extend(names)
            return reply(
                act,
                [
                    {"name": host} | ({"error": "Planted retire failure"} if self.fault == "retire" else {})
                    for host in names
                ],
            )
        raise AssertionError("Unexpected new-host relay action")

    def make(self, job: dict[str, Any]) -> tuple[int | None, str]:
        if job["card"] != CARD:
            raise AssertionError("The requested hosts were outside the release card")
        if job["systems"] == ["gpu"]:
            names, commits = [GPU], [CANDIDATE_SHA]
        elif job["disks"] == ["D:32"]:
            names, commits = [UPGRADE], [BASE_SHA]
        else:
            names, commits = FRESH, [CANDIDATE_SHA, BASE_SHA, CANDIDATE_SHA, BASE_SHA]
        if job["commits"] != commits:
            raise AssertionError("The new hosts did not request the expected commits")
        marker = job.get("rehearsal")
        if marker:
            self.by_rehearsal.setdefault(marker, []).extend(names)
        rows = []
        for name, commit in zip(names, commits, strict=True):
            self.introduced[name] = commit
            rows.append(
                {
                    "name": name,
                    "commit": commit,
                    "ready_s": self.candidate_seconds if commit == CANDIDATE_SHA else 100.0,
                }
            )
        if names == FRESH and self.fault == "missing fresh arm":
            return None, ""
        return reply("make", rows)

    def probe(self, host: str) -> tuple[int | None, str]:
        self.probes.append(host)
        if host == UPGRADE:
            step = self.probes.count(host)
            if self.fault == "missing upgrade probe" and step == 2:
                return None, ""
            data: dict[str, Any] = {
                "version": BASE_VERSION if step < 3 else CANDIDATE_VERSION,
                "profile": "e" * 64,
                "settings": "f" * 64,
                "data": "a" * 64,
                "old": False,
                "boot": 100 if step < 3 else 200,
            }
            if self.fault == "early upgrade" and step == 2:
                data["version"] = CANDIDATE_VERSION
            if step == 3:
                changes = {
                    "late upgrade": {"version": BASE_VERSION},
                    "lost profile": {"profile": "b" * 64},
                    "lost settings": {"settings": "b" * 64},
                    "changed disk": {"data": "b" * 64},
                    "old folder remains": {"old": True},
                    "did not reboot": {"boot": 100},
                }
                data.update(changes.get(self.fault, {}))
        else:
            version = BASE_VERSION if self.introduced[host] == BASE_SHA else CANDIDATE_VERSION
            if (self.fault == "fresh version" and host == FRESH[0]) or (self.fault == "gpu version" and host == GPU):
                version = BASE_VERSION
            if self.fault == "missing gpu probe" and host == GPU:
                return None, ""
            data = {"version": version}
        return 0, "REHEARSAL " + json.dumps(data) + "\n"

    def fleet_command(self, spool: pathlib.Path, args: list[str]) -> int:
        if spool != self.spool or args[1] != HOSTS:
            raise AssertionError("The check targeted an unexpected Windows fleet")
        act = args[0]
        if act in {"wake", "sleep"}:
            self.power.append(act)
            return int(act == "sleep" and self.fault == "sleep")
        if act != "check" or args[args.index("--list") + 1] != "whole":
            raise AssertionError("The rehearsal did not request the whole Windows check")
        commit = args[args.index("--at") + 1]
        tag = args[args.index("--tag") + 1]
        candidate = commit == CANDIDATE_SHA
        self.checked.append(commit)
        if candidate:
            flags = args.index("--powershell")
            if args[flags + 1 : flags + 3] != [CANDIDATE_VERSION, CANDIDATE_DIGEST]:
                raise AssertionError("Candidate tests were not asked to run with the candidate pin")
            if self.fault == "missing fleet arm":
                return 2
        elif commit != BASE_SHA or args[-3:] != ["--powershell", BASE_VERSION, BASE_DIGEST]:
            raise AssertionError("Baseline tests were not asked to run at main using its PowerShell")
        self.write_run(tag, commit, candidate)
        # Some plants return a clean relay exit to ensure the evidence is checked independently.
        if candidate and self.fault == "fleet skipped":
            return 1
        return 0

    def write_run(self, tag: str, commit: str, candidate: bool) -> None:
        folder = self.spool / "runs" / tag
        folder.mkdir(parents=True)
        run = tag + "-stand-in"
        pieces = []
        results = {}
        for index, (part, passed) in enumerate((("alpha*", 3), ("beta*", 5), ("", 4))):
            name = f"{tag}-{index:04d}"
            host = FLEET_HOSTS[index + int(candidate)]
            kind = "file" if part else "crates"
            piece: dict[str, Any] = {
                "kind": kind,
                "name": name,
                "host": host,
                "again": 0,
                "seconds": 60,
                "limit": 1200,
                "slots": 1,
            }
            if part:
                piece.update(file=CUT_FILE, part=part, args=["-Case", part])
            else:
                piece.update(packages=[], test=None)
            pieces.append(piece)
            result: dict[str, Any] = {
                "name": name,
                "host": host,
                "run": run,
                "ended": "itself",
                "exit": 0,
                "seconds": 2.0,
                "passed": passed,
                "failed": 0,
                "skipped": 0,
                "summary": True,
                "lines": [],
            }
            if not part:
                result["ignored"] = 0
                result["programs"] = [
                    {
                        "name": "example/unit",
                        "exit": 0,
                        "passed": passed,
                        "failed": 0,
                        "ignored": 0,
                        "result": True,
                        "seconds": 2.0,
                    }
                ]
            result["pwsh_version"] = CANDIDATE_VERSION if candidate else BASE_VERSION
            if not candidate and self.fault == "baseline version":
                result["pwsh_version"] = CANDIDATE_VERSION
            if not part and not candidate and self.fault == "missing program":
                result["programs"].append(result["programs"][0] | {"name": "example/second"})
                result["passed"] += passed
            if candidate:
                if self.fault == "redistributed counts" and part:
                    result["passed"] += 1 if index == 0 else -1
                if self.fault == "fleet failed" and index == 0:
                    result.update(exit=1, passed=passed - 1, failed=1)
                if self.fault == "fleet skipped" and index == 0:
                    result.update(passed=passed - 1, skipped=1)
                if self.fault == "fleet version" and index == 0:
                    result["pwsh_version"] = BASE_VERSION
                if self.fault == "missing fleet version" and index == 0:
                    del result["pwsh_version"]
                if self.fault == "missing piece" and index == 0:
                    continue
            results[name] = result
        plan = {"hosts": FLEET_HOSTS, "sha": commit, "tag": tag, "run": run, "whole": {CUT_FILE: 8}, "pieces": pieces}
        saved = {"sha": commit, "tag": tag, "ended": "Ended", "results": results}
        (folder / "plan.json").write_text(json.dumps(plan), encoding="utf-8")
        (folder / "results.json").write_text(json.dumps(saved), encoding="utf-8")


class Rehearsal(unittest.TestCase):
    def setUp(self) -> None:
        # Keeps every file made by the test below the story's checkout.
        self.root = pathlib.Path(self.enterContext(tempfile.TemporaryDirectory(dir=SCRIPTS)))
        self.report = self.root / "report.md"
        self.relays = RelayStandIns(self.root)
        self.enterContext(
            patch.dict(
                "os.environ",
                {"HOME": str(self.root), "USERPROFILE": str(self.root), "AWS_CONFIG_FILE": str(self.root / "aws")},
            )
        )
        self.enterContext(patch.object(subprocess, "Popen", side_effect=reject_subprocess))
        spec = importlib.util.spec_from_file_location("rehearsal", SCRIPTS / "live" / "rehearse-powershell.py")
        assert spec and spec.loader
        self.program = importlib.util.module_from_spec(spec)
        self.enterContext(patch.dict(sys.modules, {spec.name: self.program}))
        spec.loader.exec_module(self.program)
        self.enterContext(patch.object(self.program, "pins", side_effect=pins))
        self.enterContext(patch.object(self.program, "fleet_command", side_effect=self.relays.fleet_command))
        self.enterContext(patch.object(self.program.new_hosts, "ask", side_effect=self.relays.new_host_job))

    def rehearse(self, *flags: str) -> tuple[int, str]:
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = self.program.main(
                [
                    "--commit",
                    CANDIDATE_SHA,
                    "--card",
                    CARD,
                    "--hosts",
                    HOSTS,
                    "--spool",
                    str(self.relays.spool),
                    "--out",
                    str(self.report),
                    *flags,
                ]
            )
        return code, stdout.getvalue()

    def expect_verdict(self, code: int, *flags: str) -> str:
        actual, stdout = self.rehearse(*flags)
        self.assertEqual(actual, code)
        verdict = MAY_GO_IN if code == 0 else MUST_NOT_GO_IN
        self.assertTrue(stdout.strip().splitlines()[-1].startswith(verdict), "The verdict must be the last line")
        page = self.report.read_text(encoding="utf-8")
        self.assertIn(verdict, page)
        self.assertCountEqual(self.relays.retired, self.relays.introduced)
        self.assertEqual(self.relays.power, ["wake", "sleep"])
        return page

    def test_read_the_whole_pin_once_per_script(self) -> None:
        assignments = [
            f"Version = '{BASE_VERSION}'",
            f"ZipSha256 = '{BASE_DIGEST}'",
            "ReleaseBase = 'https://github.com/PowerShell/PowerShell/releases/download'",
        ]

        def source(name: str) -> str:
            return "".join(f"{BASE_SHA}:box/windows/{name}.ps1:$PowerShell7{a}\n" for a in assignments)

        current = source("powershell-7")
        old = source("bootstrap") + source("install")
        for good in (current, old):
            self.assertEqual(self.program.checked_pin(BASE_SHA, good), pins(SCRIPTS, "origin/main"))
        for bad in (
            old.partition("\n")[2],
            old.replace(BASE_VERSION, CANDIDATE_VERSION, 1),
            current * 2,
            current + old,
        ):
            with self.assertRaises(ValueError):
                self.program.checked_pin(BASE_SHA, bad)

    def test_complete_rehearsal_writes_page_and_cleans_up(self) -> None:
        self.relays.candidate_seconds = 110.0
        page = self.expect_verdict(0)
        for value in (BASE_SHA, CANDIDATE_SHA, BASE_VERSION, CANDIDATE_VERSION):
            self.assertIn(value, page)
        self.assertCountEqual(self.relays.checked, [BASE_SHA, CANDIDATE_SHA])
        self.assertCountEqual(self.relays.probes, [*FRESH, UPGRADE, UPGRADE, UPGRADE])

    def test_fresh_hosts_over_the_timing_limit_refuse_the_pin(self) -> None:
        self.relays.candidate_seconds = 110.1
        self.expect_verdict(1)

    def test_wrong_version_from_a_fresh_host_refuses_the_pin(self) -> None:
        self.relays.fault = "fresh version"
        self.expect_verdict(1)

    def test_missing_fresh_arm_is_inconclusive(self) -> None:
        self.relays.fault = "missing fresh arm"
        self.expect_verdict(2)

    def test_upgrade_state_and_version_must_survive_the_expected_steps(self) -> None:
        for fault in (
            "missing warning",
            "duplicate warning",
            "early upgrade",
            "late upgrade",
            "lost profile",
            "lost settings",
            "changed disk",
            "old folder remains",
            "did not reboot",
        ):
            with self.subTest(fault=fault):
                self.fresh_stand_ins(fault)
                self.expect_verdict(1)

    def test_missing_upgrade_probe_is_inconclusive(self) -> None:
        self.relays.fault = "missing upgrade probe"
        self.expect_verdict(2)

    def test_gpu_is_an_additional_new_host(self) -> None:
        self.expect_verdict(0, "--gpu")
        self.assertIn(GPU, self.relays.probes)

    def test_wrong_gpu_version_refuses_the_pin(self) -> None:
        self.relays.fault = "gpu version"
        self.expect_verdict(1, "--gpu")

    def test_missing_gpu_probe_is_inconclusive(self) -> None:
        self.relays.fault = "missing gpu probe"
        self.expect_verdict(2, "--gpu")

    def test_equal_totals_do_not_hide_changes_to_individual_pieces(self) -> None:
        self.relays.fault = "redistributed counts"
        self.expect_verdict(1)

    def test_failed_skipped_and_wrong_version_results_refuse_the_pin(self) -> None:
        for fault in ("fleet failed", "fleet skipped", "fleet version", "baseline version"):
            with self.subTest(fault=fault):
                self.fresh_stand_ins(fault)
                self.expect_verdict(1)

    def test_missing_windows_evidence_is_inconclusive(self) -> None:
        for fault in ("missing fleet arm", "missing piece", "missing fleet version", "missing program"):
            with self.subTest(fault=fault):
                self.fresh_stand_ins(fault)
                self.expect_verdict(2)

    def test_retirement_failure_is_reported(self) -> None:
        self.relays.fault = "retire"
        page = self.expect_verdict(1)
        self.assertIn("retir", page.lower())

    def test_sleep_failure_is_reported(self) -> None:
        self.relays.fault = "sleep"
        page = self.expect_verdict(1)
        self.assertIn("sleep", page.lower())

    def test_dry_run_describes_the_work_without_calling_either_relay(self) -> None:
        with (
            patch.object(self.program, "fleet_command", side_effect=AssertionError("Dry run called the fleet relay")),
            patch.object(
                self.program.new_hosts, "ask", side_effect=AssertionError("Dry run called the new-host relay")
            ),
        ):
            code, stdout = self.rehearse("--dry-run", "--gpu")
        self.assertEqual(code, 0)
        for word in ("gpu", "windows", "sync"):
            self.assertIn(word, stdout.lower())
        self.assertNotIn(MAY_GO_IN, stdout)
        self.assertFalse(self.report.exists())

    def fresh_stand_ins(self, fault: str) -> None:
        root = pathlib.Path(self.enterContext(tempfile.TemporaryDirectory(dir=SCRIPTS)))
        self.report = root / "report.md"
        self.relays = RelayStandIns(root)
        self.relays.fault = fault
        self.enterContext(patch.object(self.program, "fleet_command", side_effect=self.relays.fleet_command))
        self.enterContext(patch.object(self.program.new_hosts, "ask", side_effect=self.relays.new_host_job))


if __name__ == "__main__":
    unittest.main()
