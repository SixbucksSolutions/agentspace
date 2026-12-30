# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Run with uv run scripts/test-fast-disk-times.py. The measurements are synthetic (#0708)."""

import json
import runpy
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.dont_write_bytecode = True
script = runpy.run_path(str(Path(__file__).parent / "live" / "fast-disk-times.py"))
report = script["report"]


def runs(system: str, disk: str, one: int = 100_000, four: int = 200_000) -> list[dict[str, object]]:
    side = "b" if disk in {"nvme", "other-ebs"} else "a"
    return [
        {
            "host": f"v0640-{system}-{host}{side}",
            "disk": disk,
            "ok": True,
            "alone": True,
            "cold1": one + offset,
            "change1": 500 if disk == "ebs" else 100,
            "cold4": four - offset,
            "change4": 750 if disk == "ebs" else 150,
        }
        for host, offset in enumerate((2, -1, 0, -2, 1), start=51)
    ]


class ReportTests(unittest.TestCase):
    def test_each_platform_and_cold_build_at_the_exact_cutoff(self):
        rows = [row for system in ("win", "amd", "arm") for row in runs(system, "ebs")]
        rows += runs("arm", "nvme", one=90_000)
        rows += runs("amd", "nvme", four=180_000)
        rows += runs("win", "nvme", one=90_001, four=180_001)
        table = report(rows[::-1])
        self.assertIn("F1 linux/arm64  Yes", table)
        self.assertIn("F1 linux/amd64  Yes", table)
        self.assertIn("F1 windows/amd64  No\n", table + "\n")
        self.assertEqual(table.count("F1 "), 3)
        self.assertEqual(table.count("<10.00%"), 2)

    def test_slower_medians_despite_outlier_changed_builds_and_fast_controls(self):
        rows = runs("arm", "nvme", 110_000, 220_000)
        rows[3]["cold1"] = 10
        rows[0]["cold4"] = 20
        rows += runs("arm", "ebs")
        for control in ("memory", "dirty", "fast-ebs", "other-ebs"):
            rows += runs("arm", control, 100, 200)
        table = report(rows)
        self.assertIn("F1 linux/arm64  No\n", table)
        self.assertEqual(table.count("Median"), 6)
        self.assertEqual(table.count("v0640-arm-"), 30)
        self.assertRegex(table, r"NVMe +Median +\| +110000 +\| +100 +\| +220000 +\| +150")
        self.assertRegex(table, r"NVMe +Time saved +\| +-10.00% +\| +\+80.00% +\| +-10.00% +\| +\+80.00%")

    def test_incomplete_or_contaminated_side_gets_no_verdict(self):
        for key, value in (
            ("ok", False),
            ("alone", False),
            ("ok", 1),
            ("cold4", True),
            ("change1", 0),
            ("cold1", None),
        ):
            with self.subTest(key=key, value=value):
                rows = runs("arm", "ebs") + runs("arm", "nvme", one=5_000)
                rows[-1]["change4"] = 123_456
                rows[-1][key] = value
                table = report(rows)
                self.assertIn("Incomplete (4/5)", table)
                self.assertIn("F1 linux/arm64  No verdict", table)
                self.assertNotIn("123456", table)
        self.assertEqual(report([]).count("No verdict"), 3)

    def test_adjacent_pairs_in_one_relay_batch(self):
        rows = runs("win", "ebs") + runs("win", "nvme", one=80_000)
        for row, suffix in zip(
            rows, ("51a", "52a", "52c", "52e", "52g", "51b", "52b", "52d", "52f", "52h"), strict=True
        ):
            row["host"] = "v0640-win-" + suffix
        self.assertIn("F1 windows/amd64  Yes", report(rows))
        rows[1]["host"] = "v0640-win-52f"
        with self.assertRaises(ValueError):
            report(rows)

    def test_revisions_must_match(self):
        rows = runs("arm", "ebs") + runs("arm", "nvme")
        rows[-1]["commit"] = "b" * 40
        with self.assertRaises(ValueError):
            report(rows)

    def test_memory_measures_only_one_build(self):
        rows = runs("amd", "memory")
        for row in rows:
            del row["cold4"], row["change4"]
        table = report(runs("amd", "ebs") + rows)
        self.assertRegex(table, r"MEMORY +Median +\| +100000 +\| +100\n")
        self.assertIn("F1 linux/amd64  No verdict", table)

    def test_relay_must_succeed_and_return_one_matching_row(self):
        commit = "a" * 40
        host = "v0640-arm-51a"
        row = runs("arm", "ebs")[0] | {"commit": commit}
        good = "Result " + json.dumps(row) + "\n"
        for code, output, valid in (
            (0, good, True),
            (1, good, False),
            (0, good * 2, False),
            (0, "Result {", False),
            (0, "Result null", False),
            (0, good.replace(host, "v0640-arm-52a"), False),
            (0, good.replace(commit, "b" * 40), False),
            (0, "Result " + json.dumps(row | {"alone": False}), False),
        ):
            with tempfile.TemporaryDirectory() as folder, patch("subprocess.run") as relay, patch("builtins.print"):
                out = Path(folder)
                relay.return_value = subprocess.CompletedProcess([], code, stdout=output)
                success = script["run_one"](out / "live" / "relay.py", out, out, host, "ebs", commit)
                saved = json.loads((out / f"{host}.json").read_bytes())
            self.assertIs(success, valid)
            self.assertEqual(saved.get("commit"), commit)
            self.assertEqual(saved.get("ok"), valid)
            if not valid:
                self.assertNotIn("cold1", saved)
                self.assertIn("Excluded (Failed)", report([saved, row | {"host": "v0640-arm-52a"}]))

    def test_an_incomplete_control_reports_survivors_and_has_no_vote(self):
        rows = runs("arm", "ebs") + runs("arm", "nvme") + runs("arm", "dirty", 1_000, 2_000)
        rows[-1]["ok"] = False
        table = report(rows)
        self.assertIn("DIRTY      Incomplete (4/5)", table)
        self.assertRegex(table, r"DIRTY +Median +\| +999.5 +\| +100.0 +\| +2000.5 +\| +150.0")
        self.assertIn("F1 linux/arm64  No\n", table)

    def test_neither_duplicate_counts(self):
        rows = runs("amd", "ebs") + runs("amd", "nvme")
        table = report([*rows, rows[0] | {"cold1": 1000}])
        self.assertIn("Duplicate", table)
        self.assertIn("Incomplete (4/5)", table)
        self.assertIn("F1 linux/amd64  No verdict", table)

    def test_rejects_wrong_hosts_and_disks_without_echoing_them(self):
        for host, disk in (("unexpected", "ebs"), ("v0640-win-51a", "memory"), ("v0640-amd-52b", "ebs")):
            with self.assertRaises(ValueError) as caught:
                report([{"host": host, "disk": disk}])
            self.assertNotIn(host, str(caught.exception))


if __name__ == "__main__":
    unittest.main()
