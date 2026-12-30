# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Tests of the fast scratch rehearsal (#0714). No guest code runs and no real relay is contacted."""

import base64
import contextlib
import importlib.util
import io
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import threading
import unittest
from collections import Counter
from typing import Any
from unittest.mock import patch

sys.dont_write_bytecode = True
HERE = pathlib.Path(__file__).resolve().parent
SHA = "a" * 40
LEAK = "private-error-text"
Event = tuple[str, str, int]


class Relay:
    """Fake the spool boundary, leaving the production job builder and reply checks in the path."""

    def __init__(self, fault: Event | None = None, mode: str = "error") -> None:
        self.fault = fault
        self.mode = mode
        self.made: dict[str, dict[str, Any]] = {}
        self.marks: dict[str, str] = {}
        self.labels: dict[str, str] = {}
        self.retired: set[str] = set()
        self.counts: Counter[tuple[str, str]] = Counter()
        self.events: set[Event] = set()
        self.lock = threading.Lock()
        self.peak = 0

    def ask(self, spool: pathlib.Path, job: dict[str, Any], seconds: int) -> tuple[int | None, str]:
        with self.lock:
            return self.reply(job)

    def reply(self, job: dict[str, Any]) -> tuple[int | None, str]:
        mark = job["rehearsal"]
        act = job["act"]
        fast = act in ("scratch-rehearse-make", "scratch-size")
        step = act
        answer = ""
        if act in ("scratch-rehearse-make", "rehearse-make"):
            act = "make"
            (kind,) = job["systems"]
            assert job["card"] == "0640" and job["commits"] == [SHA]
            assert job["disks"] == (["D:32"] if kind in ("win", "gpu") else ["scratch-proof:32"])
            assert job["fast_scratch"] is fast
            name = f"v0640-{kind}-{len(self.made) + 1:02d}a"
            self.marks[name] = mark
            self.labels[name] = f"{kind}-{job['size']}-" + ("fast" if fast else "plain")
            self.made[name] = {
                "name": name,
                "system": {"arm": "linux/arm64", "amd": "linux/amd64"}.get(kind, "windows/amd64"),
                "commit": SHA,
                "size": job["size"],
                "bare": False,
            }
            self.peak = max(self.peak, len(self.made) - len(self.retired))
            names = [name]
        elif act == "retire":
            names = [key for key, owner in self.marks.items() if owner == mark]
        elif act == "script":
            names = [job["name"]]
        else:
            names = job["hosts"]
            if job.get("pair"):
                assert len(names) == 2 and act == "scratch-size"
                assert self.labels[names[0]].endswith("-fast") and self.labels[names[1]].endswith("-plain")
            else:
                assert len(names) == 1
        assert all(self.marks[n] == mark and n not in self.retired for n in names)
        name = names[0]
        rows = [self.made[n].copy() for n in names]
        row = rows[0]
        if act == "script":
            assert job["name"] == row["name"]
            text = base64.b64decode(job["script"]).decode()
            (proof,) = re.findall(r"Proof ([0-9a-f]{32}) ([a-z]+)", text)
            nonce, step = proof
            assert nonce != mark
            answer = f"Proof {nonce} {step} "
        elif act == "retire":
            self.retired.update(names)
        elif act == "scratch-size":
            act = "size"
        what = self.labels[name], step
        self.counts[what] += 1
        event = (*what, self.counts[what])
        self.events.add(event)
        fault = self.mode if self.fault == event else ""
        if fault == "error":
            return 2, LEAK
        if fault == "missing":
            return 0, ""
        if fault == "lost":
            return None, LEAK
        if act == "script":
            if step == "diagnostic":
                value = "1100110"
            elif step == "seed":
                value = "125.000" if fault == "slow" else "125.001"
            elif step == "boot":
                value = str(self.counts[what]) * 64
            else:
                value = "ok"
            stdout = answer + value + ("\n" + answer + value if fault == "repeat" else "\n")
            return 0, stdout + "\n[stderr]\nThe host is ready.\n"
        if act in ("make", "size"):
            for item in rows:
                item.update(ready_s=20, answer_s=1, stop_s=4)
            if fault == "both":
                rows[1]["fast_scratch"] = True
            if fast and fault != "omitted":
                row["fast_scratch"] = True
            if fault == "stale":
                row["commit"] = "b" * 40
            if fault == "invalid":
                row["ready_s"] = True
        elif act == "scratch-down":
            row["stop_s"] = 45
        elif act == "scratch-beside":
            row["reason"] = "no_capacity"
        else:
            assert act == "retire"
        return 0, "NEW-HOSTS " + json.dumps({"act": act, "rows": rows})


class Rehearsal(unittest.TestCase):
    def setUp(self) -> None:
        root = pathlib.Path(self.enterContext(tempfile.TemporaryDirectory(dir=HERE)))
        self.enterContext(
            patch.dict(os.environ, {"HOME": str(root), "USERPROFILE": str(root), "AWS_CONFIG_FILE": str(root / "aws")})
        )
        self.enterContext(patch.object(subprocess, "Popen", side_effect=AssertionError("Unexpected child process")))
        spec = importlib.util.spec_from_file_location("scratch", HERE / "live" / "fast-scratch.py")
        assert spec and spec.loader
        self.program = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.program)
        self.enterContext(patch.object(self.program.hosts.spool_of, "commit", return_value=SHA))
        self.enterContext(patch.object(self.program.time, "sleep", side_effect=AssertionError("Unexpected retry")))

    def verdict(self, relay: Relay, *args: str, yes: bool = False) -> str:
        out = io.StringIO()
        with patch.object(self.program.hosts, "ask", relay.ask), contextlib.redirect_stdout(out):
            code = self.program.main(["--commit", SHA, *args])
        text = out.getvalue()
        self.assertNotIn(LEAK, text)
        self.assertEqual(code, 0 if yes else 1, text)
        self.assertEqual(text.splitlines()[-1], "Yes" if yes else "No")
        self.assertTrue(relay.retired == relay.made.keys(), "Every reservation needs a retire attempt")
        return text

    def test_every_failed_or_unreported_job_refuses_the_release(self) -> None:
        relay = Relay()
        text = self.verdict(relay, yes=True)
        self.assertEqual(len(relay.made), 8)
        # 27 jobs for each Linux pair, nine for Windows, four for raw GPU and three for each claimed GPU.
        self.assertEqual(len(relay.events), 2 * 27 + 9 + 4 + 2 * 3)
        self.assertLessEqual(relay.peak, 7)
        self.assertEqual(text.count("MiB/s"), 3)
        self.assertEqual(sum("Start " in line for line in text.splitlines()), 12)
        self.assertEqual(sum(step == "foreign" for _, step, _ in relay.events), 1)
        for event in sorted(relay.events):
            for mode in ("error", "missing"):
                with self.subTest(event=event, mode=mode):
                    bad = Relay(event, mode)
                    self.verdict(bad)
                    self.assertIn(event, bad.events)

    def test_evidence_must_match_the_run_and_exceed_125(self) -> None:
        for step, mode in (
            ("seed", "slow"),
            ("kept", "repeat"),
            ("scratch-rehearse-make", "lost"),
            ("scratch-size", "both"),
            ("scratch-size", "stale"),
            ("scratch-size", "omitted"),
            ("scratch-size", "invalid"),
        ):
            with self.subTest(step=step, mode=mode):
                self.verdict(Relay(("arm-xl-fast", step, 1), mode))

    def test_a_failed_probe_reports_only_the_fixed_disk_flags_before_retirement(self) -> None:
        relay = Relay(("arm-xl-fast", "seed", 1))
        text = self.verdict(relay, "--trial", "arm")
        self.assertLess(text.index("Busy in journal=yes"), text.index("Retire passed"))

    def test_a_bad_trial_request_cannot_start_the_full_run(self) -> None:
        for args in (("--trial", "unknown"), ("--tria", "arm")):
            with self.subTest(args=args):
                relay = Relay()
                self.verdict(relay, *args)
                self.assertFalse(relay.events)

    def test_a_trial_never_passes_even_with_every_step_it_asks_for(self) -> None:
        for kind in ("arm", "amd", "win"):
            relay = Relay()
            text = self.verdict(relay, "--trial", kind)
            self.assertEqual(len(relay.made), 1)
            self.assertIn("SSH start cleared scratch and kept the data hash passed", text)
            self.assertIn("Retire passed", text)

    def test_a_loosened_run_that_omits_a_whole_check_cannot_pass(self) -> None:
        with patch.object(self.program.Check, "change", lambda _self: None):
            relay = Relay()
            self.verdict(relay)
            self.assertFalse(any(step == "scratch-beside" for _, step, _ in relay.events))

    def test_omitting_one_observation_despite_a_success_message_fails(self) -> None:
        probe = self.program.Check.probe
        for omitted in ("kept", "empty", "plain", "hold"):

            def skip(machine: Any, stage: str, *, previous: str = "", skip_stage: str = omitted) -> str:
                if stage == skip_stage:
                    return "ok"
                return probe(machine, stage, previous=previous)

            with self.subTest(stage=omitted), patch.object(self.program.Check, "probe", skip):
                relay = Relay()
                self.verdict(relay)
                self.assertFalse(any(step == omitted for _, step, _ in relay.events))

    def test_only_the_unclaimed_gpu_probe_can_format(self) -> None:
        script = self.program.probes.script
        nonce = "a" * 32
        for system in ("arm", "amd", "gpu", "gpu2", "win"):
            stages = ["present"]
            if system in ("arm", "amd", "win"):
                stages.extend(["seed", "boot", "reboot", "empty", "kept"])
            if system == "gpu":
                stages.append("raw")
            if system in ("arm", "amd"):
                stages.extend(["absent", "plain", "hold", "busy", "diagnostic"])
            for stage in stages:
                body = script(system, stage, nonce)
                self.assertNotIn("Format-Volume", body)
                if system in ("arm", "amd"):
                    compile(body.split("\n", 1)[1].rsplit("\nPY", 1)[0], "probe", "exec")
            if system != "gpu":
                with self.assertRaises(ValueError):
                    script(system, "foreign", nonce)
        foreign = script("gpu", "foreign", nonce)
        self.assertIn(
            "The partition does not have the fast-scratch NTFS file system and label. It was left alone.", foreign
        )
        self.assertIn("$errorLine.Result -cne ($expected + [Environment]::NewLine)", foreign)
        self.assertEqual(foreign.count("New-Partition "), 1)
        for guard in ("Assert-ProofStore $now", "$now.PartitionStyle -ne 'RAW'", "Nonblank disk"):
            self.assertLess(foreign.index(guard), foreign.index("Initialize-Disk"))
        self.assertLess(foreign.index("Assert-ProofStore $target"), foreign.index("Format-Volume"))
        with self.assertRaises(ValueError):
            script("gpu", "foreign", "'")


if __name__ == "__main__":
    unittest.main()
