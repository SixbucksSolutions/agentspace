"""Tests for agentspace-footprint (E0.03-T01-S02, card #0070).

RFC 2119 keywords; the capitals are load-bearing.

The suite drives the script as a subprocess and MUST NOT import it. The path comes from the
environment variable AGENTSPACE_FOOTPRINT, defaulting to ../system/agentspace-footprint relative
to this file. Standard library only, so it runs on the laptop and on the box alike.

Every expected figure is worked by hand from a small fixture in fixtures/ (or a record the case builds
and writes to a temporary folder), and the hand calculation sits in a comment beside it. Nearest rank:
value[ceil(p * N) - 1] over the sorted values. Intervals are 2 s unless a fixture says otherwise.

The version 4 cases (E1.14-T02-S02, card #0531) build their records, and hold versions 1 to 3 to the byte
against fixtures/readers-before-4.sha256.
"""

import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from decimal import ROUND_HALF_UP, Decimal
from typing import Any

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.environ.get("AGENTSPACE_FOOTPRINT") or os.path.join(HERE, "..", "system", "agentspace-footprint")
FIX = os.path.join(HERE, "fixtures")


def fx(name):
    return os.path.join(FIX, "footprint-" + name + ".jsonl")


def run(*args):
    return subprocess.run([sys.executable, SCRIPT] + list(args), capture_output=True, text=True, timeout=60)


def run_env(env, *args):
    return subprocess.run(
        [sys.executable, SCRIPT] + list(args), capture_output=True, text=True, timeout=60, env=dict(os.environ, **env)
    )


def summarize(name, *extra):
    p = run(fx(name), "--json", *extra)
    assert p.returncode == 0, "exit %d, stderr %r" % (p.returncode, p.stderr)
    return json.loads(p.stdout)


def markdown(name, *extra):
    p = run(fx(name), *extra)
    assert p.returncode == 0, "exit %d, stderr %r" % (p.returncode, p.stderr)
    return p.stdout


NO_SWAP_NOTE = "No swap figures: no sample read here holds the host's swap."


def note_lines(md):
    """The Markdown's note lines, each without its bullet."""
    return [l.strip().removeprefix("- ") for l in sections(md)["notes"].splitlines() if l.strip()]


class Base(unittest.TestCase):
    def stat(self, d, peak, p95, p50, msg=""):
        """Check a {peak, p95, p50} object; None means all three are null."""
        self.assertIsInstance(d, dict, msg)
        self.assertEqual(sorted(d.keys()), ["p50", "p95", "peak"], msg)
        for key, want in (("peak", peak), ("p95", p95), ("p50", p50)):
            if want is None:
                self.assertIsNone(d[key], "%s %s" % (msg, key))
            else:
                self.assertIsNotNone(d[key], "%s %s" % (msg, key))
                self.assertAlmostEqual(d[key], want, places=6, msg="%s %s" % (msg, key))

    def notes(self, j, skipped=0, clamped=0, gaps=0, missing_end=False):
        self.assertEqual(
            j["notes"], {"skipped_lines": skipped, "clamped": clamped, "gaps": gaps, "missing_end": missing_end}
        )


class TwoSessions(Base):
    """21 samples, 20 intervals of 2 s, 4 CPUs, two sessions in every sample.

    Each series is a permutation of 1..N scaled, so the sorted values are known:
    N = 20 intervals: peak is the 20th, p95 the 19th (ceil(19) = 19), p50 the 10th.
    N = 21 samples:   peak is the 21st, p95 the 20th (ceil(19.95) = 20), p50 the 11th (ceil(10.5)).
    """

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("two-sessions")

    def test_run_header(self):
        r = self.j["run"]
        self.assertEqual(r["run"], "two-sessions")
        self.assertEqual(r["start"], "2026-11-18T01:45:00.000-08:00")
        self.assertEqual(r["end"], "2026-11-18T01:45:40.000-08:00")  # 20 intervals of 2 s
        self.assertEqual(r["utc_offset"], "-08:00")
        self.assertEqual(r["samples"], 21)
        self.assertAlmostEqual(r["interval_s"], 2.0)
        self.assertEqual(r["cpus"], 4)
        # sampler_cpu_s grows 0.02 per sample: 0.4 s over 40 s = 0.01 cores
        self.assertAlmostEqual(r["sampler_overhead_cores"], 0.01, places=6)

    def test_top_level_keys(self):
        self.assertEqual(sorted(self.j.keys()), ["concurrency", "host", "notes", "run", "sessions"])

    def test_host(self):
        # cpu: d_busy = 0.2 * k (k a permutation of 1..20), d_total = 8.0 (4 cpus * 2 s)
        #   cores = 4 * 0.2k / 8 = 0.1k, so sorted 0.1 .. 2.0: peak 2.0, p95 = 19th = 1.9, p50 = 10th = 1.0
        self.stat(self.j["host"]["cpu_cores"], 2.0, 1.9, 1.0, "host cpu")
        # memory: mem_used = 0.5 GiB * q (q a permutation of 1..21), 21 samples
        #   peak 21 * 0.5 = 10.5, p95 = 20th = 10.0, p50 = 11th = 5.5
        self.stat(self.j["host"]["mem_used_gib"], 10.5, 10.0, 5.5, "host mem")

    def test_session_a(self):
        s = self.j["sessions"][0]
        self.assertEqual(s["session"], "12345-67890")
        self.assertEqual(s["cwd"], "/home/ubuntu/projA")
        self.assertEqual(s["label"], "projA 12345-67")  # last folder, first 8 chars of the session
        self.assertEqual(s["first_seen"], "2026-11-18T01:45:00.000-08:00")
        self.assertEqual(s["last_seen"], "2026-11-18T01:45:40.000-08:00")
        self.assertEqual(s["samples"], 21)
        # self cpu: d = 0.1 * k over 2 s = 0.05k cores: sorted 0.05 .. 1.0: peak 1.0, p95 0.95, p50 0.5
        self.stat(s["self"]["cpu_cores"], 1.0, 0.95, 0.5, "A self cpu")
        # self pss: 10 MiB * r, r in 1..21: peak 210, p95 = 20th = 200, p50 = 11th = 110
        self.stat(s["self"]["pss_mib"], 210.0, 200.0, 110.0, "A self pss")
        # tools cpu: d = 0.5 * k over 2 s = 0.25k cores: peak 5.0, p95 = 19th = 4.75, p50 = 10th = 2.5
        self.stat(s["tools"]["cpu_cores"], 5.0, 4.75, 2.5, "A tools cpu")
        # tools pss: 100 MiB * r, r in 1..21: peak 2100, p95 2000, p50 1100
        self.stat(s["tools"]["pss_mib"], 2100.0, 2000.0, 1100.0, "A tools pss")
        # procs = (j mod 9) + 1 over j = 0..20, so the peak is 9
        self.assertEqual(s["tools"]["procs"], {"peak": 9})

    def test_session_b(self):
        s = self.j["sessions"][1]
        self.assertEqual(s["session"], "22222-98765")
        self.assertEqual(s["label"], "projB 22222-98")
        self.assertEqual(s["samples"], 21)
        # self cpu: d = 0.04 * k over 2 s = 0.02k cores: peak 0.4, p95 = 19th = 0.38, p50 = 10th = 0.2
        self.stat(s["self"]["cpu_cores"], 0.4, 0.38, 0.2, "B self cpu")
        # self pss: 5 MiB * u, u in 1..21: peak 105, p95 100, p50 55
        self.stat(s["self"]["pss_mib"], 105.0, 100.0, 55.0, "B self pss")
        # tools cpu: d = 0.25 * k over 2 s = 0.125k cores: peak 2.5, p95 2.375, p50 1.25
        self.stat(s["tools"]["cpu_cores"], 2.5, 2.375, 1.25, "B tools cpu")
        # tools pss: 50 MiB * r, r in 1..21: peak 1050, p95 1000, p50 550
        self.stat(s["tools"]["pss_mib"], 1050.0, 1000.0, 550.0, "B tools pss")
        # procs = (j mod 4) + 1: peak 4
        self.assertEqual(s["tools"]["procs"], {"peak": 4})

    def test_concurrency(self):
        c = self.j["concurrency"]
        self.assertEqual(c["sessions_peak"], 2)
        # tools cpu sum at each of the 20 samples after the first: 0.25k + 0.125k = 0.375k
        #   peak 20 * 0.375 = 7.5, p95 = 19th = 7.125, p50 = 10th = 3.75
        self.stat(c["tools_cpu_cores"], 7.5, 7.125, 3.75, "concurrency cpu")
        # tools pss sum at each of 21 samples: (100 + 50) * r = 150r: peak 3150, p95 3000, p50 1650
        self.stat(c["tools_pss_mib"], 3150.0, 3000.0, 1650.0, "concurrency pss")

    def test_notes_clean(self):
        self.notes(self.j)

    def test_markdown_header_and_order(self):
        md = markdown("two-sessions")
        self.assertIn("two-sessions", md)
        # first and last host lines are 40 s apart, both in the 1:45 minute
        self.assertIn("1:45am to 1:45am (-08:00)", md)
        # sampler_cpu_s 0.4 over 40 s = 0.01 cores = 1.00% of one core, 4 places and 2 places
        self.assertIn("Sampler overhead: 0.0100 cores (1.00% of one core)", md)
        self.assertRegex(md, r"Interval: 2 seconds")
        pos = [md.index(h) for h in ("## Host", "## Sessions", "## Concurrency", "## Notes")]
        self.assertEqual(pos, sorted(pos))
        # No sampler 3 swap members in the record: the one note says so (D177, M7).
        self.assertEqual(note_lines(md), [NO_SWAP_NOTE])


class Lifecycle(Base):
    """11 samples, 2 CPUs, interval 2 s. Session alpha lives in all 11; beta appears at seq 4
    (8 samples, 7 intervals); gamma ends after seq 6 (6 samples, 5 intervals)."""

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("lifecycle")
        cls.by = {s["session"]: s for s in cls.j["sessions"]}

    def test_host_constant(self):
        # d_busy 2.0, d_total 4.0, 2 cpus: 2 * 2 / 4 = 1.0 core in every interval
        self.stat(self.j["host"]["cpu_cores"], 1.0, 1.0, 1.0)
        self.stat(self.j["host"]["mem_used_gib"], 1.0, 1.0, 1.0)  # 1048576 KiB = 1 GiB
        self.assertEqual(self.j["run"]["samples"], 11)

    def test_order_of_first_appearance(self):
        self.assertEqual(
            [s["session"] for s in self.j["sessions"]], ["6001-100000", "6003-300000", "6002-200000"]
        )  # gamma shows at seq 1, beta at seq 4

    def test_full_session(self):
        s = self.by["6001-100000"]
        self.assertEqual(s["label"], "alpha 6001-100")
        self.assertEqual(s["samples"], 11)
        self.stat(s["self"]["cpu_cores"], 0.1, 0.1, 0.1)  # 0.2 s over 2 s
        self.stat(s["tools"]["cpu_cores"], 1.0, 1.0, 1.0)  # 2.0 s over 2 s
        self.stat(s["self"]["pss_mib"], 40.0, 40.0, 40.0)
        self.stat(s["tools"]["pss_mib"], 100.0, 100.0, 100.0)
        self.assertEqual(s["tools"]["procs"], {"peak": 2})

    def test_appears_mid_run(self):
        s = self.by["6002-200000"]
        self.assertEqual(s["label"], "beta 6002-200")
        self.assertEqual(s["samples"], 8)  # seq 4 to 11
        self.assertEqual(s["first_seen"], "2026-11-18T02:00:06.000-08:00")  # seq 4 = 3 * 2 s
        self.assertEqual(s["last_seen"], "2026-11-18T02:00:20.000-08:00")  # seq 11 = 10 * 2 s
        self.stat(s["self"]["cpu_cores"], 0.3, 0.3, 0.3)  # 0.6 s over 2 s, 7 intervals
        self.stat(s["self"]["pss_mib"], 20.0, 20.0, 20.0)
        # tools cpu: 7 intervals at 0.5, 1.0 .. 3.5 cores: peak 3.5, p95 = ceil(6.65) = 7th = 3.5,
        #   p50 = ceil(3.5) = 4th = 2.0
        self.stat(s["tools"]["cpu_cores"], 3.5, 3.5, 2.0)
        # tools pss: 10 .. 80 MiB over its 8 samples: peak 80, p95 = ceil(7.6) = 8th = 80, p50 = 4th = 40
        self.stat(s["tools"]["pss_mib"], 80.0, 80.0, 40.0)
        self.assertEqual(s["tools"]["procs"], {"peak": 8})

    def test_ends_early(self):
        s = self.by["6003-300000"]
        self.assertEqual(s["label"], "gamma 6003-300")
        self.assertEqual(s["samples"], 6)  # seq 1 to 6
        self.assertEqual(s["first_seen"], "2026-11-18T02:00:00.000-08:00")
        self.assertEqual(s["last_seen"], "2026-11-18T02:00:10.000-08:00")  # seq 6 = 5 * 2 s
        self.stat(s["self"]["cpu_cores"], 0.2, 0.2, 0.2)  # 0.4 s over 2 s, 5 intervals
        self.stat(s["self"]["pss_mib"], 30.0, 30.0, 30.0)
        # tools cpu: 5 intervals at 0.2 .. 1.0 cores: peak 1.0, p95 = ceil(4.75) = 5th = 1.0, p50 = 3rd = 0.6
        self.stat(s["tools"]["cpu_cores"], 1.0, 1.0, 0.6)
        # tools pss: 100 .. 600 MiB over 6 samples: peak 600, p95 = ceil(5.7) = 6th = 600, p50 = 3rd = 300
        self.stat(s["tools"]["pss_mib"], 600.0, 600.0, 300.0)
        self.assertEqual(s["tools"]["procs"], {"peak": 3})

    def test_concurrency(self):
        c = self.j["concurrency"]
        self.assertEqual(c["sessions_peak"], 3)  # seq 4, 5 and 6 have all three
        # tools cpu summed over the sessions' intervals ending at seq 2 .. 11 (10 values):
        #   alpha 1.0 always; gamma 0.2(i-1) for i = 2..6, else 0; beta 0.5(i-4) for i = 5..11, else 0 (none at 4)
        #   i=2 1.2, 3 1.4, 4 1.6, 5 1+0.8+0.5 = 2.3, 6 1+1.0+1.0 = 3.0, 7 2.5, 8 3.0, 9 3.5, 10 4.0, 11 4.5
        #   sorted 1.2 1.4 1.6 2.3 2.5 3.0 3.0 3.5 4.0 4.5: peak 4.5, p95 = ceil(9.5) = 10th = 4.5, p50 = 5th = 2.5
        self.stat(c["tools_cpu_cores"], 4.5, 4.5, 2.5)
        # tools pss summed per sample (11): alpha 100; gamma 100*seq for seq <= 6; beta 10*(seq-3) for seq >= 4
        #   seq 1 200, 2 300, 3 400, 4 510, 5 620, 6 730, 7 140, 8 150, 9 160, 10 170, 11 180
        #   sorted 140 150 160 170 180 200 300 400 510 620 730: peak 730, p95 = ceil(10.45) = 11th = 730,
        #   p50 = ceil(5.5) = 6th = 200
        self.stat(c["tools_pss_mib"], 730.0, 730.0, 200.0)

    def test_notes_clean(self):
        self.notes(self.j)


class Anomalies(Base):
    """The clean fixture: 11 samples, 2 CPUs, one session.

    Host cpu: d_busy 1.0, d_total 4.0, 2 cpus = 0.5 cores every interval. Memory 0.5 GiB * seq.
    Tools cpu over interval i (seq i to i + 1) = 0.2 * i / 2 s = 0.1i cores. Tools pss 100 MiB * seq.
    """

    @classmethod
    def setUpClass(cls):
        cls.clean = summarize("clean")

    def test_clean_numbers(self):
        j = self.clean
        self.notes(j)
        self.stat(j["host"]["cpu_cores"], 0.5, 0.5, 0.5)
        # mem 0.5 .. 5.5 GiB, 11 samples: peak 5.5, p95 = ceil(10.45) = 11th = 5.5, p50 = 6th = 3.0
        self.stat(j["host"]["mem_used_gib"], 5.5, 5.5, 3.0)
        s = j["sessions"][0]
        self.assertEqual(s["label"], "proj 4242-100")
        self.stat(s["self"]["cpu_cores"], 0.1, 0.1, 0.1)  # 0.2 s over 2 s
        self.stat(s["self"]["pss_mib"], 10.0, 10.0, 10.0)
        # tools cpu 0.1 .. 1.0 over 10 intervals: peak 1.0, p95 = ceil(9.5) = 10th = 1.0, p50 = 5th = 0.5
        self.stat(s["tools"]["cpu_cores"], 1.0, 1.0, 0.5)
        # tools pss 100 .. 1100: peak 1100, p95 11th = 1100, p50 6th = 600
        self.stat(s["tools"]["pss_mib"], 1100.0, 1100.0, 600.0)
        self.assertEqual(s["tools"]["procs"], {"peak": 3})
        self.assertEqual(j["concurrency"]["sessions_peak"], 1)
        self.stat(j["concurrency"]["tools_cpu_cores"], 1.0, 1.0, 0.5)
        self.stat(j["concurrency"]["tools_pss_mib"], 1100.0, 1100.0, 600.0)

    def test_gap(self):
        # Seqs 6, 7 and 8 are missing: seq 5 to seq 9 is 8 s, more than 3 * 2 s = 6 s, so a gap.
        # The counters jump over it (host busy +12, self +10 s, tools +20 s) so a gap interval that
        # leaked into a figure would show: host 2 * 16 / 16 = 2.0 cores, tools (77.2 - 52.0) / 8 = 3.15.
        j = summarize("gap")
        self.notes(j, gaps=2)  # one for the host, one for the session
        self.assertEqual(j["run"]["samples"], 8)
        # host: six intervals (1-2, 2-3, 3-4, 4-5, 9-10, 10-11), each 0.5 cores
        self.stat(j["host"]["cpu_cores"], 0.5, 0.5, 0.5)
        # mem over 8 samples at 0.5 * seq: 0.5 1.0 1.5 2.0 2.5 4.5 5.0 5.5: peak 5.5, p95 = 8th, p50 = 4th = 2.0
        self.stat(j["host"]["mem_used_gib"], 5.5, 5.5, 2.0)
        s = j["sessions"][0]
        self.assertEqual(s["samples"], 8)
        self.stat(s["self"]["cpu_cores"], 0.1, 0.1, 0.1)
        # tools: intervals i = 1..4 (0.1 .. 0.4) and i = 9, 10 (0.9, 1.0): 0.1 0.2 0.3 0.4 0.9 1.0 (N = 6)
        #   peak 1.0, p95 = ceil(5.7) = 6th = 1.0, p50 = 3rd = 0.3
        self.stat(s["tools"]["cpu_cores"], 1.0, 1.0, 0.3)
        # tools pss 100 200 300 400 500 900 1000 1100: peak 1100, p95 = 8th = 1100, p50 = 4th = 400
        self.stat(s["tools"]["pss_mib"], 1100.0, 1100.0, 400.0)
        # concurrency cpu: samples after the first are 2, 3, 4, 5, 9, 10, 11 (N = 7): the gap sample adds 0
        #   0 0.1 0.2 0.3 0.4 0.9 1.0: peak 1.0, p95 = ceil(6.65) = 7th = 1.0, p50 = ceil(3.5) = 4th = 0.3
        self.stat(j["concurrency"]["tools_cpu_cores"], 1.0, 1.0, 0.3)
        self.stat(j["concurrency"]["tools_pss_mib"], 1100.0, 1100.0, 400.0)

    def test_gap_markdown_note(self):
        notes = sections(markdown("gap"))["notes"]
        # The count is asserted exactly from --json in test_gap (gaps = 2); here the same count must be
        # on the one note line that names gaps, as a whole word, beside the swap note every record
        # without swap members gets, and no other note appears.
        lines = [l for l in notes.splitlines() if l.strip() and NO_SWAP_NOTE not in l]
        self.assertEqual(len(lines), 1, lines)
        self.assertIn(NO_SWAP_NOTE, notes)
        self.assertRegex(lines[0], r"(?i)\b2\b.*\bgaps?\b|\bgaps?\b.*\b2\b")
        self.assertNotIn("No end line", notes)
        self.assertNotRegex(notes, r"(?i)skipped|clamp")

    def test_negative_difference(self):
        # At seq 6 host cpu_busy_s falls 104 -> 102 and the session's tools.cpu_s falls 52.0 -> 51.0.
        # Each is clamped to 0 and counted once: clamped = 2.
        j = summarize("negative")
        self.notes(j, clamped=2)
        # host: ten intervals, 0.5 cores except 5-6, which is 0.0: 0 and nine 0.5, so all three are 0.5
        self.stat(j["host"]["cpu_cores"], 0.5, 0.5, 0.5)
        # tools: 0.1 0.2 0.3 0.4 | 5-6 clamped to 0 | 6-7 (52.2 - 51.0) / 2 = 0.6, 0.7 0.8 0.9 1.0
        #   sorted 0 .1 .2 .3 .4 .6 .7 .8 .9 1.0 (N = 10): peak 1.0, p95 = 10th = 1.0, p50 = 5th = 0.4
        #   (dropping the clamped interval instead would give p50 = 0.6. A raw negative, 5-6 = (51.0 - 52.0) / 2 = -0.5,
        #   would still sort first and leave the 5th value at 0.4, so this full-record test cannot tell clamping from
        #   a raw negative: test_negative_difference_in_a_window below can.)
        s = j["sessions"][0]
        self.stat(s["tools"]["cpu_cores"], 1.0, 1.0, 0.4)
        self.stat(s["self"]["cpu_cores"], 0.1, 0.1, 0.1)
        self.stat(j["concurrency"]["tools_cpu_cores"], 1.0, 1.0, 0.4)
        # memory is unaffected
        self.stat(s["tools"]["pss_mib"], 1100.0, 1100.0, 600.0)
        self.stat(j["host"]["mem_used_gib"], 5.5, 5.5, 3.0)

    def test_negative_difference_in_a_window(self):
        # --from :08 and --to :12 keep seq 5 (:08), 6 (:10) and 7 (:12): two intervals each.
        # host: 5-6 busy 104 -> 102 is clamped to 0 (cores 0.0); 6-7 busy +1.0 over total +4.0: 2 * 1.0 / 4.0 = 0.5
        #   values 0.0 0.5 (N = 2): peak 0.5, p95 = ceil(1.9) = 2nd = 0.5, p50 = ceil(1.0) = 1st = 0.0
        #   (a raw negative, 2 * -2.0 / 4.0 = -1.0, would make the p50 -1.0)
        # tools: 5-6 52.0 -> 51.0 is clamped to 0; 6-7 (52.2 - 51.0) / 2 = 0.6: values 0.0 0.6: (0.6, 0.6, 0.0)
        #   (raw: -1.0 / 2 = -0.5, so p50 -0.5)
        # self: 20.8 -> 21.0 -> 21.2, 0.2 / 2 = 0.1 in both intervals
        j = summarize("negative", "--from", "2026-11-18T03:00:08-08:00", "--to", "2026-11-18T03:00:12-08:00")
        self.assertEqual(j["run"]["samples"], 3)
        self.notes(j, clamped=2)
        self.stat(j["host"]["cpu_cores"], 0.5, 0.5, 0.0, "host cpu")
        s = j["sessions"][0]
        self.stat(s["tools"]["cpu_cores"], 0.6, 0.6, 0.0, "tools cpu")
        self.stat(s["self"]["cpu_cores"], 0.1, 0.1, 0.1, "self cpu")
        # concurrency: the samples after the first are seq 6 (0) and seq 7 (0.6)
        self.stat(j["concurrency"]["tools_cpu_cores"], 0.6, 0.6, 0.0, "concurrency cpu")

    def test_sampler_cpu_falling_is_clamped_and_counted(self):
        # sampler_cpu_s runs 1.0, 1.1, 1.05, 1.2: the fall at sample 3 is one negative difference, clamped
        # and counted once. Nothing else is negative: host busy +0.5 over total +2.0 each, 2 cpus: 2 * 0.5 / 2.0 = 0.5.
        j = summarize("sampler-fall")
        self.notes(j, clamped=1)
        self.assertEqual(j["run"]["samples"], 4)
        self.stat(j["host"]["cpu_cores"], 0.5, 0.5, 0.5, "host cpu")
        self.assertEqual(j["sessions"], [])
        self.assertEqual(j["concurrency"]["sessions_peak"], 0)
        # The overhead is not pinned to one reading when a counter falls, but it MUST NOT be negative.
        self.assertGreaterEqual(j["run"]["sampler_overhead_cores"], 0.0)

    def test_malformed_lines(self):
        # Five junk lines are added to the clean record: not JSON, a JSON array, an unknown kind,
        # a session line without "tools", and a host line whose cpu_busy_s is a string.
        j = summarize("malformed")
        self.notes(j, skipped=5)
        self.assertEqual(without_notes(j), without_notes(self.clean))
        self.assertEqual(len(j["sessions"]), 1)  # the "ghost" session line was skipped

    def test_malformed_markdown_note(self):
        notes = sections(markdown("malformed"))["notes"]
        self.assertRegex(notes, r"Skipped 5 malformed lines?")

    def test_unknown_keys_change_nothing(self):
        # Unknown keys on every kind of line, inside self and tools too: same numbers, no note.
        j = summarize("unknown-key")
        self.notes(j)
        self.assertEqual(j, self.clean)
        self.assertEqual(note_lines(markdown("unknown-key")), [NO_SWAP_NOTE])

    def test_missing_end_line(self):
        p = run(fx("noend"), "--json")
        self.assertEqual(p.returncode, 0, p.stderr)
        j = json.loads(p.stdout)
        self.notes(j, missing_end=True)
        self.assertEqual(without_notes(j), without_notes(self.clean))

    def test_missing_end_truncated_last_line(self):
        # The end line was cut mid-write: one malformed line, and still no end line.
        p = run(fx("noend-truncated"), "--json")
        self.assertEqual(p.returncode, 0, p.stderr)
        j = json.loads(p.stdout)
        self.notes(j, skipped=1, missing_end=True)
        self.assertEqual(without_notes(j), without_notes(self.clean))

    def test_missing_end_markdown_note(self):
        notes = sections(markdown("noend"))["notes"]
        self.assertIn("No end line: the record was summarized up to its last complete line.", notes)
        self.assertNotIn("Skipped", notes)
        notes = sections(markdown("noend-truncated"))["notes"]
        self.assertIn("No end line: the record was summarized up to its last complete line.", notes)
        self.assertRegex(notes, r"Skipped 1 malformed line")

    def test_notes_lines_start_with_a_capital(self):
        for name in ("gap", "negative", "malformed", "noend", "noend-truncated", "ended"):
            lines = [l for l in sections(markdown(name))["notes"].splitlines() if l.strip()]
            self.assertTrue(lines, name)
            for l in lines:
                text = l.strip().lstrip("-*").strip()
                self.assertTrue(text[0].isupper(), "%s: %r" % (name, l))


class Window(Base):
    """--from and --to on the clean fixture. Seq s is at 03:00:00 + 2 * (s - 1) s, in -08:00."""

    def test_both_ends(self):
        # --from 03:00:03 and --to 03:00:15 keep seq 3 (:04) to seq 8 (:14); seq 2 (:02) and seq 9 (:16) are out.
        j = summarize("clean", "--from", "2026-11-18T03:00:03.000-08:00", "--to", "2026-11-18T03:00:15.000-08:00")
        self.assertEqual(j["run"]["samples"], 6)
        self.assertEqual(j["run"]["start"], "2026-11-18T03:00:04.000-08:00")
        self.assertEqual(j["run"]["end"], "2026-11-18T03:00:14.000-08:00")
        # mem 1.5 .. 4.0 GiB (6): peak 4.0, p95 = ceil(5.7) = 6th = 4.0, p50 = 3rd = 2.5
        self.stat(j["host"]["mem_used_gib"], 4.0, 4.0, 2.5)
        self.stat(j["host"]["cpu_cores"], 0.5, 0.5, 0.5)
        s = j["sessions"][0]
        self.assertEqual(s["samples"], 6)
        self.assertEqual(s["first_seen"], "2026-11-18T03:00:04.000-08:00")
        self.assertEqual(s["last_seen"], "2026-11-18T03:00:14.000-08:00")
        # tools cpu: intervals i = 3..7 = 0.3 .. 0.7 (N = 5): peak 0.7, p95 = 5th = 0.7, p50 = 3rd = 0.5
        self.stat(s["tools"]["cpu_cores"], 0.7, 0.7, 0.5)
        # tools pss 300 .. 800 (6): peak 800, p95 = 6th = 800, p50 = 3rd = 500
        self.stat(s["tools"]["pss_mib"], 800.0, 800.0, 500.0)
        self.stat(j["concurrency"]["tools_cpu_cores"], 0.7, 0.7, 0.5)
        self.stat(j["concurrency"]["tools_pss_mib"], 800.0, 800.0, 500.0)
        self.assertEqual(j["notes"]["skipped_lines"], 0)
        self.assertEqual(j["notes"]["gaps"], 0)
        self.assertEqual(j["notes"]["clamped"], 0)

    def test_ends_are_inclusive(self):
        # --from at seq 3's exact time and --to at seq 8's exact time keep the same six samples.
        j = summarize("clean", "--from", "2026-11-18T03:00:04.000-08:00", "--to", "2026-11-18T03:00:14.000-08:00")
        self.assertEqual(j["run"]["samples"], 6)
        self.stat(j["sessions"][0]["tools"]["cpu_cores"], 0.7, 0.7, 0.5)

    def test_from_only_in_another_offset(self):
        # 03:00:16-08:00 is 11:00:16+00:00. Keeps seq 9, 10, 11 (3 samples, 2 intervals).
        j = summarize("clean", "--from", "2026-11-18T11:00:16+00:00")
        self.assertEqual(j["run"]["samples"], 3)
        # mem 4.5 5.0 5.5: peak 5.5, p95 = ceil(2.85) = 3rd = 5.5, p50 = ceil(1.5) = 2nd = 5.0
        self.stat(j["host"]["mem_used_gib"], 5.5, 5.5, 5.0)
        # tools cpu i = 9, 10 = 0.9, 1.0: peak 1.0, p95 = 2nd = 1.0, p50 = 1st = 0.9
        self.stat(j["sessions"][0]["tools"]["cpu_cores"], 1.0, 1.0, 0.9)

    def test_to_only(self):
        # --to 03:00:06 keeps seq 1 (:00) to seq 4 (:06).
        j = summarize("clean", "--to", "2026-11-18T03:00:06.000-08:00")
        self.assertEqual(j["run"]["samples"], 4)
        # mem 0.5 1.0 1.5 2.0: peak 2.0, p95 = 4th = 2.0, p50 = 2nd = 1.0
        self.stat(j["host"]["mem_used_gib"], 2.0, 2.0, 1.0)
        # tools cpu i = 1, 2, 3 = 0.1 0.2 0.3: peak 0.3, p95 = ceil(2.85) = 3rd = 0.3, p50 = ceil(1.5) = 2nd = 0.2
        self.stat(j["sessions"][0]["tools"]["cpu_cores"], 0.3, 0.3, 0.2)
        self.assertEqual(j["sessions"][0]["samples"], 4)

    def test_window_in_markdown_span(self):
        md = markdown("clean", "--from", "2026-11-18T03:00:03.000-08:00", "--to", "2026-11-18T03:00:15.000-08:00")
        self.assertIn("3:00am to 3:00am (-08:00)", md)


class Spans(Base):
    def test_am_to_am(self):
        # first host line 01:45:00, last 03:10:00 (5100 s apart, under 3 * 3000 s, so not a gap)
        md = markdown("span-am")
        self.assertIn("1:45am to 3:10am (-08:00)", md)

    def test_noon_to_midnight_in_a_positive_offset(self):
        # 12:07 (noon hour) to the next day 12:05 after midnight, in +05:30
        md = markdown("span-pm")
        self.assertIn("12:07pm to 12:05am (+05:30)", md)

    def test_utc_offset_and_pm(self):
        md = markdown("span-utc")
        self.assertIn("5:30pm to 6:45pm (+00:00)", md)

    def test_json_keeps_the_record_times(self):
        j = summarize("span-pm")
        self.assertEqual(j["run"]["utc_offset"], "+05:30")
        self.assertEqual(j["run"]["start"], "2026-11-18T12:07:00.000+05:30")
        self.assertEqual(j["run"]["end"], "2026-11-19T00:05:00.000+05:30")
        self.assertEqual(j["sessions"], [])

    def test_no_leading_zero(self):
        md = markdown("span-am")
        self.assertNotRegex(md, r"\b0[1-9]:\d\d(am|pm)")


class Rounding(Base):
    """3 CPUs, interval 3 s, two samples. Session R1 in both, R2 only in the second."""

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("rounding")
        cls.md = markdown("rounding")

    def test_json_is_unrounded(self):
        # host: 3 cpus * d_busy 1.0 / d_total 9.0 (3 cpus * 3 s) = 0.333333
        self.stat(self.j["host"]["cpu_cores"], 1 / 3, 1 / 3, 1 / 3)
        self.assertNotEqual(self.j["host"]["cpu_cores"]["peak"], 0.33)
        # mem 1.5 GiB then 2.5 GiB (N = 2): peak 2.5, p95 = ceil(1.9) = 2nd = 2.5, p50 = ceil(1) = 1st = 1.5
        self.stat(self.j["host"]["mem_used_gib"], 2.5, 2.5, 1.5)
        self.assertAlmostEqual(self.j["run"]["sampler_overhead_cores"], 0.01, places=6)  # 0.03 s over 3 s

    def test_sessions(self):
        r1, r2 = self.j["sessions"]
        self.assertEqual(r1["label"], "rounder 7000-111")
        self.assertEqual(r2["label"], "single 7001-222")
        # R1 self: (52 - 50) / 3 = 0.666667; tools (71 - 70) / 3 = 0.333333
        self.stat(r1["self"]["cpu_cores"], 2 / 3, 2 / 3, 2 / 3)
        self.stat(r1["tools"]["cpu_cores"], 1 / 3, 1 / 3, 1 / 3)
        # self pss 3 then 4 MiB: peak 4, p95 = 2nd = 4, p50 = 1st = 3; tools pss 1.5 then 2.5 MiB
        self.stat(r1["self"]["pss_mib"], 4.0, 4.0, 3.0)
        self.stat(r1["tools"]["pss_mib"], 2.5, 2.5, 1.5)
        self.assertEqual(r1["tools"]["procs"], {"peak": 4})
        # R2 has one line, so no interval: its CPU figures are null, its PSS is the one sample
        self.stat(r2["self"]["cpu_cores"], None, None, None)
        self.stat(r2["tools"]["cpu_cores"], None, None, None)
        self.stat(r2["self"]["pss_mib"], 1.0, 1.0, 1.0)
        self.stat(r2["tools"]["pss_mib"], 0.5, 0.5, 0.5)
        self.assertEqual(r2["tools"]["procs"], {"peak": 1})
        self.assertEqual(r2["samples"], 1)

    def test_concurrency(self):
        c = self.j["concurrency"]
        self.assertEqual(c["sessions_peak"], 2)
        # cpu: one value (the second sample): R1 1/3 + R2 (no interval) 0
        self.stat(c["tools_cpu_cores"], 1 / 3, 1 / 3, 1 / 3)
        # pss: 1.5 then 2.5 + 0.5 = 3.0: peak 3.0, p95 = 2nd = 3.0, p50 = 1st = 1.5
        self.stat(c["tools_pss_mib"], 3.0, 3.0, 1.5)

    def test_markdown_rounds_to_two_places(self):
        sec = sections(self.md)
        self.assertIn("0.33", sec["host"])
        row = session_row(self.md, "rounder 7000-111")
        cells = numeric_cells(row)
        self.assertTrue(has_all(cells, [0.67, 0.33, 4.0, 2.5, 4]), cells)
        # sampler overhead: 0.03 s over 3 s = 0.01 cores = 1.00% of one core
        self.assertIn("Sampler overhead: 0.0100 cores (1.00% of one core)", self.md)

    def test_null_prints_as_dash(self):
        row = session_row(self.md, "single 7001-222")
        self.assertIn("-", [c.strip() for c in row])


class Tie(Base):
    """A decimal tie rounds up in the Markdown, judged on the decimal and not the float's binary form.

    footprint-tie: 4 CPUs, interval 2 s, two samples, one session, 8000-1 in /work/tie.
    """

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("tie")
        cls.row = table_dicts(sections(markdown("tie"))["sessions"])[0]

    def test_a_tie_stored_just_below_rounds_up(self):
        # Self cpu: (100.21 - 100.0) / 2 s = 0.105 cores, an exact tie at 2 places. The float holds
        # 0.10499999999999687, just below it, so "%.2f" prints 0.10. Half up on the decimal is 0.11.
        value = self.j["sessions"][0]["self"]["cpu_cores"]["peak"]
        self.assertAlmostEqual(value, 0.105, places=9)
        self.assertLess(value, 0.105)
        self.assertEqual("%.2f" % value, "0.10")
        for stat in ("peak", "p95", "p50"):
            self.assertEqual(self.row["Self CPU cores %s" % stat], "0.11", stat)

    def test_an_exact_binary_tie_rounds_up_not_to_even(self):
        # Tools pss: 1152 KiB / 1024 = 1.125 MiB, which a float holds exactly; "%.2f" rounds that tie to
        # even, 1.12. Half up is 1.13.
        value = self.j["sessions"][0]["tools"]["pss_mib"]["peak"]
        self.assertEqual(value, 1.125)
        self.assertEqual("%.2f" % value, "1.12")
        for stat in ("peak", "p95", "p50"):
            self.assertEqual(self.row["Tools PSS MiB %s" % stat], "1.13", stat)

    def test_json_keeps_the_raw_float(self):
        self.assertEqual(self.j["sessions"][0]["self"]["cpu_cores"]["peak"], (100.21 - 100.0) / 2)


class JsonMatchesMarkdown(Base):
    def check(self, name):
        j = summarize(name)
        md = markdown(name)
        sec = sections(md)
        h = j["host"]
        want = [h["cpu_cores"][k] for k in ("peak", "p95", "p50")] + [
            h["mem_used_gib"][k] for k in ("peak", "p95", "p50")
        ]
        self.assertIn("swap_used_gib", h)
        self.assertIn("swap_total_gib", h)
        want += [h["swap_used_gib"][k] for k in ("peak", "p95", "p50") if h["swap_used_gib"][k] is not None]
        if h["swap_total_gib"] is not None:
            want.append(h["swap_total_gib"])
        self.assertTrue(has_all(all_numeric(sec["host"]), want), (name, "host", want, all_numeric(sec["host"])))
        for s in j["sessions"]:
            self.assertIn(s["label"], md)
            row = session_row(md, s["label"])
            want = []
            for part in ("self", "tools"):
                for fig in ("cpu_cores", "pss_mib"):
                    want += [s[part][fig][k] for k in ("peak", "p95", "p50") if s[part][fig][k] is not None]
            want.append(s["tools"]["procs"]["peak"])
            self.assertTrue(has_all(numeric_cells(row), want), (name, s["label"], want, numeric_cells(row)))
        c = j["concurrency"]
        want = [c["sessions_peak"]]
        for fig in ("tools_cpu_cores", "tools_pss_mib"):
            want += [c[fig][k] for k in ("peak", "p95", "p50") if c[fig][k] is not None]
        self.assertTrue(
            has_all(all_numeric(sec["concurrency"]), want), (name, "concurrency", want, all_numeric(sec["concurrency"]))
        )

    def test_two_sessions(self):
        self.check("two-sessions")

    def test_lifecycle(self):
        self.check("lifecycle")

    def test_rounding(self):
        self.check("rounding")

    def test_swap(self):
        self.check("swap")

    def test_ended(self):
        self.check("ended")

    def test_json_parses_and_is_one_object(self):
        p = run(fx("clean"), "--json")
        self.assertEqual(p.returncode, 0)
        self.assertIsInstance(json.loads(p.stdout), dict)

    def test_markdown_is_not_json(self):
        out = run(fx("clean")).stdout
        self.assertIn("## Host", out)
        with self.assertRaises(ValueError):
            json.loads(out)


class Errors(Base):
    def assertUsageError(self, p, msg=""):
        self.assertEqual(p.returncode, 2, "%s stdout %r stderr %r" % (msg, p.stdout, p.stderr))
        self.assertTrue(p.stderr.strip(), msg)

    def test_missing_file(self):
        self.assertUsageError(run(os.path.join(FIX, "no-such-record.jsonl")), "missing file")
        self.assertUsageError(run(os.path.join(FIX, "no-such-record.jsonl"), "--json"), "missing file, json")

    def test_no_arguments(self):
        self.assertUsageError(run(), "no arguments")

    def test_unknown_option(self):
        self.assertUsageError(run(fx("clean"), "--bogus"), "unknown option")

    def test_two_files(self):
        self.assertUsageError(run(fx("clean"), fx("lifecycle")), "two files")

    def test_option_without_value(self):
        self.assertUsageError(run(fx("clean"), "--from"), "--from without a value")
        self.assertUsageError(run(fx("clean"), "--to"), "--to without a value")

    def test_from_without_offset(self):
        self.assertUsageError(run(fx("clean"), "--from", "2026-11-18T03:00:04"), "--from without an offset")
        self.assertUsageError(run(fx("clean"), "--to", "2026-11-18T03:00:04"), "--to without an offset")
        self.assertUsageError(
            run(fx("clean"), "--from", "2026-11-18T03:00:04.000", "--json"), "--from without an offset, json"
        )

    def test_unparseable_time(self):
        self.assertUsageError(run(fx("clean"), "--from", "yesterday-ish"), "unparseable --from")

    def test_no_start_line(self):
        self.assertUsageError(run(fx("nostart")), "record with no start line")

    def test_empty_record(self):
        import tempfile

        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "empty.jsonl")
            open(path, "w").close()
            self.assertUsageError(run(path), "empty file")

    def test_errors_print_nothing_on_stdout(self):
        self.assertEqual(run(os.path.join(FIX, "no-such-record.jsonl")).stdout, "")

    def test_record_without_end_line_exits_zero(self):
        self.assertEqual(run(fx("noend")).returncode, 0)
        self.assertEqual(run(fx("noend"), "--json").returncode, 0)
        self.assertEqual(run(fx("noend-truncated")).returncode, 0)


class Jitter(Base):
    """6 samples, 2 CPUs, interval_s 2.0, with d(t) of 2.5 s, exactly 6.000 s, 6.001 s, 2.0 s, 2.0 s.

    The gap limit is 3 * 2.0 = 6.0 s: an interval of exactly 6.000 s is kept, and 6.001 s is a gap.
    d(cpu_total_s) is never cpus * d(t), so a reader that assumed it would get the wrong cores.
    Session X (8001-500000) is in seq 1 to 4, session Y (8002-600000) in seq 5 and 6: two distinct
    sessions that never overlap.
    """

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("jitter")
        cls.md = markdown("jitter")

    def test_run(self):
        r = self.j["run"]
        self.assertEqual(r["samples"], 6)
        self.assertEqual(r["start"], "2026-11-18T04:00:00.000-08:00")
        self.assertEqual(r["end"], "2026-11-18T04:00:18.501-08:00")  # 2.5 + 6.0 + 6.001 + 2.0 + 2.0 = 18.501 s
        # sampler_cpu_s 0.0 .. 0.25 over 18.501 s
        self.assertAlmostEqual(r["sampler_overhead_cores"], 0.25 / 18.501, places=6)
        self.assertAlmostEqual(r["interval_s"], 2.0)

    def test_notes(self):
        # one gap for the host (seq 3 to 4, 6.001 s) and one for session X (the same two samples)
        self.notes(self.j, gaps=2)

    def test_host(self):
        # intervals: 1-2 busy +1.0 total +4.0: 2 * 1.0 / 4.0 = 0.5 (cpus * d(t) would be 5.0)
        #   2-3 (6.000 s, kept) busy +3.0 total +10.0: 2 * 3.0 / 10.0 = 0.6 (cpus * d(t) would be 12.0)
        #   3-4 (6.001 s) is a gap: it would be 2 * 50 / 12 = 8.33 if it leaked
        #   4-5 busy +1.5 total +3.0: 2 * 1.5 / 3.0 = 1.0
        #   5-6 busy +0.5 total +5.0: 2 * 0.5 / 5.0 = 0.2
        #   values 0.2 0.5 0.6 1.0 (N = 4): peak 1.0, p95 = ceil(3.8) = 4th = 1.0, p50 = ceil(2) = 2nd = 0.5
        self.stat(self.j["host"]["cpu_cores"], 1.0, 1.0, 0.5, "host cpu")
        # mem GiB 1 3 2 5 4 6 (N = 6): peak 6, p95 = ceil(5.7) = 6th = 6, p50 = ceil(3) = 3rd = 3
        self.stat(self.j["host"]["mem_used_gib"], 6.0, 6.0, 3.0, "host mem")

    def test_two_sessions_listed(self):
        sx, sy = self.j["sessions"]
        self.assertEqual((sx["session"], sy["session"]), ("8001-500000", "8002-600000"))
        self.assertEqual((sx["label"], sy["label"]), ("jitx 8001-500", "jity 8002-600"))
        self.assertEqual((sx["samples"], sy["samples"]), (4, 2))
        self.assertEqual(sx["first_seen"], "2026-11-18T04:00:00.000-08:00")
        self.assertEqual(sx["last_seen"], "2026-11-18T04:00:14.501-08:00")
        self.assertEqual(sy["first_seen"], "2026-11-18T04:00:16.501-08:00")
        self.assertEqual(sy["last_seen"], "2026-11-18T04:00:18.501-08:00")

    def test_session_x(self):
        s = self.j["sessions"][0]
        # self cpu_s 10.0 10.5 12.0 20.0: 1-2 0.5 / 2.5 = 0.2; 2-3 (6.000 s) 1.5 / 6.0 = 0.25;
        #   3-4 is a gap (8.0 / 6.001 = 1.33 if it leaked): values 0.2 0.25: peak 0.25, p95 = ceil(1.9) = 2nd = 0.25, p50 = 1st = 0.2
        self.stat(s["self"]["cpu_cores"], 0.25, 0.25, 0.2, "X self cpu")
        # tools cpu_s 20.0 21.0 24.0 40.0: 1-2 1.0 / 2.5 = 0.4; 2-3 3.0 / 6.0 = 0.5; 3-4 a gap (16 / 6.001 = 2.67)
        self.stat(s["tools"]["cpu_cores"], 0.5, 0.5, 0.4, "X tools cpu")
        # self pss 10 20 30 40 MiB (N = 4): peak 40, p95 = ceil(3.8) = 4th = 40, p50 = 2nd = 20
        self.stat(s["self"]["pss_mib"], 40.0, 40.0, 20.0, "X self pss")
        # tools pss 100 50 200 150 MiB: sorted 50 100 150 200: peak 200, p95 = 4th = 200, p50 = 2nd = 100
        self.stat(s["tools"]["pss_mib"], 200.0, 200.0, 100.0, "X tools pss")
        self.assertEqual(s["tools"]["procs"], {"peak": 3})  # procs 1 3 2 2

    def test_session_y(self):
        s = self.j["sessions"][1]
        # self cpu_s 5.0 -> 5.6 over 2.0 s: 0.6 / 2.0 = 0.3 (one interval); tools 7.0 -> 8.0: 1.0 / 2.0 = 0.5
        self.stat(s["self"]["cpu_cores"], 0.3, 0.3, 0.3, "Y self cpu")
        self.stat(s["tools"]["cpu_cores"], 0.5, 0.5, 0.5, "Y tools cpu")
        # self pss 5 then 7 MiB: peak 7, p95 = ceil(1.9) = 2nd = 7, p50 = 1st = 5; tools pss 20 then 30
        self.stat(s["self"]["pss_mib"], 7.0, 7.0, 5.0, "Y self pss")
        self.stat(s["tools"]["pss_mib"], 30.0, 30.0, 20.0, "Y tools pss")
        self.assertEqual(s["tools"]["procs"], {"peak": 4})  # procs 4 then 1

    def test_concurrency(self):
        c = self.j["concurrency"]
        # Two distinct sessions exist, but no sample holds more than one of them.
        self.assertEqual(c["sessions_peak"], 1)
        # tools cpu per sample after the first (5 values): seq 2 X 0.4; seq 3 X 0.5; seq 4 X is a gap, adds 0;
        #   seq 5 Y has its first line only, no interval, adds 0; seq 6 Y 0.5
        #   sorted 0 0 0.4 0.5 0.5: peak 0.5, p95 = ceil(4.75) = 5th = 0.5, p50 = ceil(2.5) = 3rd = 0.4
        self.stat(c["tools_cpu_cores"], 0.5, 0.5, 0.4, "concurrency cpu")
        # tools pss per sample (6): 100 50 200 150 (X) then 20 30 (Y): sorted 20 30 50 100 150 200
        #   peak 200, p95 = ceil(5.7) = 6th = 200, p50 = ceil(3) = 3rd = 50
        self.stat(c["tools_pss_mib"], 200.0, 200.0, 50.0, "concurrency pss")

    def test_markdown_header(self):
        # sampler overhead 0.25 / 18.501 = 0.013513 cores: 4 places 0.0135, as a percentage 1.35% (2 places)
        self.assertIn("Sampler overhead: 0.0135 cores (1.35% of one core)", self.md)
        self.assertRegex(self.md, r"Interval: 2 seconds")
        self.assertIn("4:00am to 4:00am (-08:00)", self.md)


class MarkdownColumns(Base):
    """Figures read from the Markdown by their column header, so a swap of p95 and p50 would fail.

    The two-sessions fixture gives every figure distinct peak, p95 and p50 values.
    """

    @classmethod
    def setUpClass(cls):
        cls.md = markdown("two-sessions")
        cls.sec = sections(cls.md)

    def check(self, row, wants):
        for pattern, want in wants:
            self.assertAlmostEqual(figure(row, pattern), want, places=6, msg=pattern)

    def test_host_columns(self):
        rows = table_dicts(self.sec["host"])
        self.assertEqual(len(rows), 1)
        # cpu: peak 2.0, p95 1.9, p50 1.0; memory GiB: peak 10.5, p95 10.0, p50 5.5
        self.check(
            rows[0],
            [
                (r"cpu.*peak", 2.0),
                (r"cpu.*p95", 1.9),
                (r"cpu.*p50", 1.0),
                (r"^memory.*peak", 10.5),
                (r"^memory.*p95", 10.0),
                (r"^memory.*p50", 5.5),
            ],
        )
        # The record holds no swap: its four swap cells are dashes.
        for column in ("Swap GiB peak", "Swap GiB p95", "Swap GiB p50", "Swap total GiB"):
            self.assertEqual(rows[0][column], "-", column)

    def test_session_columns(self):
        rows = [r for r in table_dicts(self.sec["sessions"]) if "projA 12345-67" in " ".join(r.values())]
        self.assertEqual(len(rows), 1)
        # A self cpu 1.0 / 0.95 / 0.5, self pss 210 / 200 / 110; tools cpu 5.0 / 4.75 / 2.5, tools pss 2100 / 2000 / 1100
        self.check(
            rows[0],
            [
                (r"(self|own).*cpu.*peak", 1.0),
                (r"(self|own).*cpu.*p95", 0.95),
                (r"(self|own).*cpu.*p50", 0.5),
                (r"(self|own).*(pss|mib).*peak", 210.0),
                (r"(self|own).*(pss|mib).*p95", 200.0),
                (r"(self|own).*(pss|mib).*p50", 110.0),
                (r"tools.*cpu.*peak", 5.0),
                (r"tools.*cpu.*p95", 4.75),
                (r"tools.*cpu.*p50", 2.5),
                (r"tools.*(pss|mib).*peak", 2100.0),
                (r"tools.*(pss|mib).*p95", 2000.0),
                (r"tools.*(pss|mib).*p50", 1100.0),
                (r"procs", 9.0),
            ],
        )

    def test_concurrency_columns(self):
        rows = table_dicts(self.sec["concurrency"])
        self.assertEqual(len(rows), 1)
        # sessions peak 2; tools cpu peak 7.5, p95 7.125 and p50 3.75; tools pss 3150 / 3000 / 1650.
        # 7.125 is an exact tie, and it rounds up to 7.13 ("%.2f" would print 7.12, to even).
        self.check(
            rows[0],
            [
                (r"sessions", 2.0),
                (r"cpu.*peak", 7.5),
                (r"cpu.*p95", 7.13),
                (r"cpu.*p50", 3.75),
                (r"(pss|mib).*peak", 3150.0),
                (r"(pss|mib).*p95", 3000.0),
                (r"(pss|mib).*p50", 1650.0),
            ],
        )


class NewBehaviour(Base):
    """The review's fixes: help text, a deep line, a null cwd, a BOM, the overhead line, the interval's
    singular, and a session line a few milliseconds after its host line."""

    def test_help_lines_start_with_a_capital(self):
        # COLUMNS is wide so argparse does not wrap, which would put description fragments on lines of their own.
        p = run_env({"COLUMNS": "200"}, "--help")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("Usage:", p.stdout)
        self.assertIn("Show this help and exit", p.stdout)
        for line in p.stdout.splitlines():
            if not line.strip():
                continue
            if not line[0].isspace():
                # a heading or a sentence: it starts with a capital
                self.assertTrue(line[0].isupper(), "Help line %r" % line)
            else:
                # a table row: the label (a flag or a name) may start with anything, each description after it must not
                parts = re.split(r"\s{2,}", line.strip())
                for part in parts[1:]:
                    self.assertTrue(part[0].isupper() or part[0].isdecimal(), "Help line %r, part %r" % (line, part))

    def test_deeply_nested_line_is_skipped(self):
        with open(fx("clean"), "rb") as f:
            clean = f.read().split(b"\n")
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "deep.jsonl")
            with open(path, "wb") as f:
                f.write(b"\n".join(clean[:3] + [b"[" * 200000] + clean[3:]))
            p = run(path, "--json")
        self.assertEqual(p.returncode, 0, p.stderr[-500:])
        self.assertNotIn("Traceback", p.stderr)
        j = json.loads(p.stdout)
        self.notes(j, skipped=1)
        self.assertEqual(without_notes(j), without_notes(summarize("clean")))

    def test_bom_record_reads(self):
        with open(fx("clean"), "rb") as f:
            data = f.read()
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "bom.jsonl")
            with open(path, "wb") as f:
                f.write(b"\xef\xbb\xbf" + data)
            p = run(path, "--json")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertEqual(json.loads(p.stdout), summarize("clean"))  # the start line is not hidden: nothing skipped

    def test_null_and_empty_cwd(self):
        # 3 samples 2 s apart, three sessions in each. tools cpu_s: A 10 11 13, B 20 20.4 20.8, C 30 30.2 30.6
        j = summarize("labels")
        self.notes(j)  # a null cwd is not malformed: nothing skipped
        a, b, c = j["sessions"]
        self.assertEqual(a["label"], "? 9001-700")  # null cwd: the folder is ?
        self.assertEqual(b["label"], "? 9002-800")  # empty cwd: also ?
        self.assertEqual(c["label"], "a|b 9003-900")
        self.assertEqual((a["samples"], b["samples"], c["samples"]), (3, 3, 3))
        # A: 1.0 / 2 = 0.5 then 2.0 / 2 = 1.0: (1.0, 1.0, 0.5). C: 0.2 / 2 = 0.1 then 0.4 / 2 = 0.2: (0.2, 0.2, 0.1)
        self.stat(a["tools"]["cpu_cores"], 1.0, 1.0, 0.5, "A tools cpu")
        self.stat(c["tools"]["cpu_cores"], 0.2, 0.2, 0.1, "C tools cpu")
        self.assertEqual(j["concurrency"]["sessions_peak"], 3)
        # concurrency cpu, seq 2: 0.5 + 0.2 + 0.1 = 0.8, seq 3: 1.0 + 0.2 + 0.2 = 1.4: (1.4, 1.4, 0.8)
        self.stat(j["concurrency"]["tools_cpu_cores"], 1.4, 1.4, 0.8)

    def test_pipe_in_label_is_escaped_in_markdown(self):
        md = markdown("labels")
        lines = [l for l in sections(md)["sessions"].splitlines() if l.strip().startswith("|")]
        header = lines[0]
        pipe = [l for l in lines if "9003-900" in l]
        self.assertEqual(len(pipe), 1)
        self.assertIn("a\\|b 9003-900", pipe[0])
        for l in lines:
            self.assertEqual(len(split_unescaped(l)), len(split_unescaped(header)), l)
        self.assertEqual(len([l for l in lines if "? 9001-700" in l]), 1)
        self.assertEqual(len([l for l in lines if "? 9002-800" in l]), 1)

    def test_interval_of_one_second_is_singular(self):
        md = markdown("sampler-fall")  # interval_s 1.0
        self.assertRegex(md, r"Interval: 1 second(?!s)")
        self.assertNotIn("1 seconds", md)

    def test_overhead_line_has_four_places_and_a_percentage(self):
        # two-sessions 0.0100 / 1.00%, jitter 0.0135 / 1.35%: the places differ, so neither is a fixed string
        self.assertIn("Sampler overhead: 0.0100 cores (1.00% of one core)", markdown("two-sessions"))
        self.assertIn("Sampler overhead: 0.0135 cores (1.35% of one core)", markdown("jitter"))

    def test_session_line_a_few_ms_after_its_host_line_is_kept_with_its_sample(self):
        # skew: host lines at :00 :02 :04, each session line 3 ms later. tools cpu_s 10 11 13, 2 cpus.
        # --to at seq 2's host time (:02.000) keeps seq 1 and 2, session lines included, though a session line's
        # own t is :02.003: samples 2, session samples 2, tools cpu (11 - 10) / 2.0 = 0.5, one interval.
        j = summarize("skew", "--to", "2026-11-18T07:00:02.000-08:00")
        self.assertEqual(j["run"]["samples"], 2)
        self.assertEqual(j["run"]["end"], "2026-11-18T07:00:02.000-08:00")
        s = j["sessions"][0]
        self.assertEqual(s["samples"], 2)
        self.stat(s["tools"]["cpu_cores"], 0.5, 0.5, 0.5, "tools cpu")
        self.stat(j["concurrency"]["tools_cpu_cores"], 0.5, 0.5, 0.5, "concurrency cpu")
        self.assertEqual(j["concurrency"]["sessions_peak"], 1)

    def test_session_line_inside_the_window_is_dropped_with_its_sample(self):
        # --from :02.001 drops seq 2's host line (:02.000), so its session line (:02.003, inside the window
        # by its own t) goes with it. Only seq 3 is kept: 1 sample, 1 session line, no interval.
        j = summarize("skew", "--from", "2026-11-18T07:00:02.001-08:00")
        self.assertEqual(j["run"]["samples"], 1)
        s = j["sessions"][0]
        self.assertEqual(s["samples"], 1)
        self.stat(s["tools"]["cpu_cores"], None, None, None)


def read_fixture(name):
    with open(os.path.join(FIX, name), encoding="utf-8") as fh:
        return fh.read()


class BackCompat(Base):
    """A record from before E1.0-T01-S01 reads exactly as it did, and the second format's new members
    change no figure (Plants: F-STRICT, F-NEWSTRICT).

    The expected outputs, fixtures/footprint-clean.expected.json and .md, were generated by
    agentspace-footprint at base commit 20025b4 over fixtures/footprint-clean.jsonl, and MUST NOT be
    regenerated with a later tool. They hold none of E1.09-T02-S01's members (the swap figures,
    ended_samples and the swap note), so each case takes exactly those out of the output, asserting their
    values as it does, before it compares. fixtures/footprint-sampler2.jsonl is the same record as the
    clean one with every member of agentspace-sample 2 added: the start line's test_seams, each host line's
    disk_free_bytes (null in the third), each session line's tools.departed_cpu_s and
    tools.orphan_procs, and an end line of reason disk-floor with free_bytes and floor_bytes.
    """

    def test_record_from_before_this_story_reads_unchanged_in_json(self):
        # Plant: F-STRICT (the tool requires a member the first format never wrote).
        # Plant: F-JSONINDENT (the JSON printed with an indent of 4).
        # Plant: F-JSONNEWLINE (the JSON printed with no final newline).
        p = run(fx("clean"), "--json")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertEqual(without_story_members_json(p.stdout), read_fixture("footprint-clean.expected.json"))

    def test_record_from_before_this_story_reads_unchanged_in_markdown(self):
        # Plant: F-STRICT (as above).
        # Plant: F-NOTEALWAYS (the early-end note printed for every end reason).
        p = run(fx("clean"))
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertEqual(without_story_members_md(p.stdout), read_fixture("footprint-clean.expected.md"))

    def test_new_members_change_no_figure(self):
        # Plant: F-NEWSTRICT (a host line whose disk_free_bytes is null is refused).
        j = summarize("sampler2")
        self.assertEqual(without_notes(j), without_notes(summarize("clean")))
        self.notes(j)

    def test_early_end_note_in_markdown(self):
        # Plant: F-NOTEOFF (the early-end note dropped). The end line's t is 03:00:20.050-08:00, and
        # the note reads it in the record's own offset, which is not this machine's.
        clean = read_fixture("footprint-clean.expected.md")
        self.assertTrue(clean.endswith("## Notes\n\nNone.\n"))
        want = clean[: -len("None.\n")] + "- The sampler ended early (disk-floor): its record stops at 3:00am.\n"
        self.assertEqual(without_story_members_md(markdown("sampler2")), want)


class WriteFailedRecord(Base):
    """A record whose sampler could not write (agentspace-sample 2, reason write-failed): six whole
    samples, then a host line cut mid-way, a newline, and the end line (E1.0-T01-S01, ruling A1).

    The cut line is the host line of seq 7, so the figures MUST be those of the clean record through
    seq 6, which is 03:00:10-08:00. The end line's t is 03:00:12.300-08:00.
    """

    def test_write_failed_record_reads_without_failing(self):
        # Plant: F-PARTIAL (the tool treats a malformed line as fatal).
        p = run(fx("write-failed"), "--json")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertNotIn("Traceback", p.stderr)
        self.assertIsInstance(json.loads(p.stdout), dict)

    def test_partial_line_is_counted_as_malformed(self):
        # Plant: F-PARTIAL (as above).
        self.notes(summarize("write-failed"), skipped=1)

    def test_figures_stop_at_the_last_whole_sample(self):
        # Plant: F-PARTIAL (as above).
        j = summarize("write-failed")
        self.assertEqual(j["run"]["samples"], 6)
        want = summarize("clean", "--to", "2026-11-18T03:00:10.000-08:00")
        self.assertEqual(without_notes(j), without_notes(want))

    def test_whole_lines_of_the_cut_sample_are_left_out(self):
        # Plant: F-CUTSAMPLE (the figures keep a whole line of the cut sample). The fixture
        # write-failed-session holds seq 7's host line whole and its session line cut, the end line
        # saying 6 samples, so the whole host line of seq 7 MUST be dropped and only the cut line
        # counted as malformed. Seq 7's memory is the record's peak, so a kept line changes a figure.
        j = summarize("write-failed-session")
        self.assertEqual(j["run"]["samples"], 6)
        want = summarize("clean", "--to", "2026-11-18T03:00:10.000-08:00")
        self.assertEqual(without_notes(j), without_notes(want))

    def test_only_the_cut_line_of_the_cut_sample_is_malformed(self):
        # Plant: F-CUTCOUNT (a whole line of the cut sample left out and counted as malformed).
        self.notes(summarize("write-failed-session"), skipped=1)

    def test_markdown_adds_the_early_end_note_beside_the_malformed_line(self):
        # Plant: F-PARTIAL (as above).
        # Plant: F-NOTEOFF (the early-end note dropped).
        notes = sections(markdown("write-failed"))["notes"]
        lines = sorted(l.strip()[2:] for l in notes.splitlines() if l.strip())
        self.assertEqual(
            lines,
            sorted(
                [
                    "Skipped 1 malformed line.",
                    NO_SWAP_NOTE,
                    "The sampler ended early (write-failed): its record stops at 3:00am.",
                ]
            ),
        )


# ---- E1.09-T02-S01 (#0483): swap and an ended session's lines (D177, M7)


def tm(seq):
    """Seq s of a built record is at 12:00:00 + 2 (s - 1) seconds, in -08:00: every interval is 2 s."""
    sec = 2 * (seq - 1)
    return "2026-12-17T12:%02d:%02d.000-08:00" % (sec // 60, sec % 60)


def b_start():
    return {"kind": "start", "t": tm(1), "run": "built", "interval_s": 2, "cpus": 2, "sampler": "agentspace-sample 3"}


def b_host(seq, swap=None, **members):
    """A host line: 2 CPUs, 1 GiB of memory, and swap as (total_kib, used_kib) when given."""
    obj = {
        "kind": "host",
        "t": tm(seq),
        "seq": seq,
        "cpu_busy_s": 100.0 + 2 * seq,
        "cpu_total_s": 1000.0 + 4 * seq,
        "mem_used_kib": 1048576,
        "sampler_cpu_s": 0.1 * seq,
    }
    if swap is not None:
        obj["swap_total_kib"], obj["swap_used_kib"] = swap
    obj.update(members)
    return obj


def b_session(seq, sid, self_cpu, tools_cpu, self_pss_kib=1024, tools_pss_kib=2048, procs=1, **members):
    """A session line in /work/built: 1 MiB of self PSS and 2 MiB of tools PSS unless given."""
    obj = {"kind": "session", "t": tm(seq), "seq": seq, "session": sid, "cwd": "/work/built"}
    obj.update(members)
    obj["self"] = {"cpu_s": self_cpu, "pss_kib": self_pss_kib}
    obj["tools"] = {"cpu_s": tools_cpu, "pss_kib": tools_pss_kib, "procs": procs}
    return obj


def built(lines, *extra):
    """Write a record, ended by a stop-file end line, to a temporary folder and return (the --json object,
    the Markdown)."""
    lines = lines + [{"kind": "end", "t": lines[-1]["t"], "reason": "stop-file"}]
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "built.jsonl")
        with open(path, "w") as f:
            f.writelines(json.dumps(obj) + "\n" for obj in lines)
        as_json, as_md = run(path, "--json", *extra), run(path, *extra)
    for p in (as_json, as_md):
        assert p.returncode == 0, "exit %d, stderr %r" % (p.returncode, p.stderr)
    return json.loads(as_json.stdout), as_md.stdout


def built_once(lines, *extra):
    """Write a record, ended by a stop-file end line, and run the program once: return its result, which the
    case checks itself. A record with NaN or Infinity in it is written as Python's json writes them."""
    lines = lines + [{"kind": "end", "t": lines[-1]["t"], "reason": "stop-file"}]
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "built.jsonl")
        with open(path, "w") as f:
            f.writelines(json.dumps(obj) + "\n" for obj in lines)
        return run(path, *extra)


def key_paths(value, prefix=""):
    """Every key path of a JSON value, a list's items merged under [], so two records compare by shape."""
    paths = set()
    if isinstance(value, dict):
        for key, item in value.items():
            paths.add(prefix + "." + key)
            paths |= key_paths(item, prefix + "." + key)
    elif isinstance(value, list):
        for item in value:
            paths |= key_paths(item, prefix + "[]")
    return paths


SWAP_COLUMNS = ("Swap GiB peak", "Swap GiB p95", "Swap GiB p50", "Swap total GiB")
SESSION_KEYS = ["label", "session", "cwd", "first_seen", "last_seen", "samples", "ended_samples", "self", "tools"]


class Swap(Base):
    """footprint-swap: 20 samples 2 s apart, 2 CPUs, one live session, and the host's swap in every sample.

    Swap used is 65536 KiB (1/16 GiB) times k, k a permutation of 1..20 (7 12 3 20 15 9 1 18 5 11 14 2 19 8
    16 4 13 6 17 10), so the sorted values are 0.0625 .. 1.25 GiB. The total is 2 GiB in samples 1 to 6, 4 GiB
    in 7 to 12 and 3 GiB in 13 to 20, so the first is 2, the last is 3 and the largest is 4.
    """

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("swap")
        cls.md = markdown("swap")

    def test_peak_p95_and_p50(self):
        # Plant: F-SWAPPEAK (the peak is taken as the p95).
        # Plant: F-SWAPUNIT (swap KiB divided by a million, not by 1048576).
        # N = 20: peak is the 20th = 20 / 16 = 1.25, p95 the 19th (ceil(19) = 19) = 19 / 16 = 1.1875, p50 the
        # 10th = 10 / 16 = 0.625
        self.stat(self.j["host"].get("swap_used_gib"), 1.25, 1.1875, 0.625, "swap used")

    def test_the_total_is_the_largest(self):
        # Plant: F-SWAPTOTALLAST (the last sample's total, 3 GiB).
        # Plant: F-SWAPTOTALFIRST (the first sample's total, 2 GiB).
        # 2097152 KiB = 2 GiB, 4194304 KiB = 4 GiB, 3145728 KiB = 3 GiB: the largest is 4
        self.assertEqual(self.j["host"].get("swap_total_gib", "absent"), 4.0)

    def test_host_keys_and_their_order(self):
        # Plant: F-KEYORDERHOST (the swap members placed before mem_used_gib).
        self.assertEqual(list(self.j["host"]), ["cpu_cores", "mem_used_gib", "swap_used_gib", "swap_total_gib"])

    def test_markdown_columns_by_header(self):
        # Plant: F-SWAPCOLUMNS (the p95 and p50 columns swapped).
        # 1.25, 1.1875 and 0.625 print as 1.25, 1.19 (1.1875 is above the tie 1.185) and 0.63 (0.625 is a tie,
        # and a tie rounds up); the total as 4.00
        row = table_dicts(sections(self.md)["host"])[0]
        self.assertEqual(list(row)[-4:], list(SWAP_COLUMNS))
        self.assertEqual([row[c] for c in SWAP_COLUMNS], ["1.25", "1.19", "0.63", "4.00"])

    def test_every_sample_holds_swap_so_no_swap_note(self):
        # Plant: F-NOTESWAPALWAYS (the no-swap note printed whenever there are samples).
        self.assertEqual(note_lines(self.md), ["None."])
        self.assertEqual(self.j["run"]["samples"], 20)


class NoSwap(Base):
    """A record whose host lines hold no swap members (a sampler 1 or 2 record): footprint-clean."""

    def test_nulls_in_the_json(self):
        # Plant: F-SWAPNULLZERO (no swap gives 0, not null).
        j = summarize("clean")
        self.stat(j["host"].get("swap_used_gib"), None, None, None, "swap used")
        self.assertIsNone(j["host"].get("swap_total_gib", "absent"))

    def test_dashes_and_one_note_in_the_markdown(self):
        # Plant: F-NOTENOSWAP (the no-swap note dropped).
        md = markdown("clean")
        row = table_dicts(sections(md)["host"])[0]
        self.assertEqual([row[c] for c in SWAP_COLUMNS], ["-", "-", "-", "-"])
        self.assertEqual(note_lines(md), [NO_SWAP_NOTE])
        self.assertEqual(note_lines(markdown("sampler2"))[:1], [NO_SWAP_NOTE])


class ZeroSwap(Base):
    """A host with no swap writes 0 and 0 (D177, M4): that is a figure, not a missing one."""

    @classmethod
    def setUpClass(cls):
        cls.j, cls.md = built([b_start()] + [b_host(i, swap=(0, 0)) for i in (1, 2, 3)])

    def test_zeros_in_the_json(self):
        # Plant: F-SWAPZERONULL (a total of 0 is taken as no swap).
        self.stat(self.j["host"].get("swap_used_gib"), 0.0, 0.0, 0.0, "swap used")
        self.assertEqual(self.j["host"].get("swap_total_gib", "absent"), 0.0)

    def test_zero_cells_and_no_note(self):
        # Plant: F-SWAPZERONULL (as above).
        # Plant: F-NOTESWAPALWAYS (as above).
        row = table_dicts(sections(self.md)["host"])[0]
        self.assertEqual([row[c] for c in SWAP_COLUMNS], ["0.00", "0.00", "0.00", "0.00"])
        self.assertEqual(note_lines(self.md), ["None."])


class SomeSamplesLackSwap(Base):
    """Swap used, in GiB, in the samples that hold it: 0.25 1.0 | 0.5 | 0.75, the total 2 GiB throughout.

    Four such samples (N = 4): peak 1.0, p95 = ceil(3.8) = 4th = 1.0, p50 = ceil(2) = 2nd = 0.5. A lacking
    sample read as 0 would make six values and a p50 of 0.25.
    """

    SWAPS = {1: (2097152, 262144), 2: (2097152, 1048576), 4: (2097152, 524288), 6: (2097152, 786432)}

    def record(self, seqs, partial=()):
        """Hosts 1..max(seqs): swap in the given seqs, only a total in the partial ones, none elsewhere."""
        lines: list[dict[str, Any]] = [b_start()]
        for i in range(1, max(seqs) + 1):
            if i in self.SWAPS and i in seqs:
                lines.append(b_host(i, swap=self.SWAPS[i]))
            elif i in partial:
                lines.append(b_host(i, swap_total_kib=2097152))
            else:
                lines.append(b_host(i))
        return lines

    def test_figures_come_from_the_samples_that_hold_swap(self):
        # Plant: F-SWAPMISSINGZERO (a sample with no swap counts as 0 used).
        # Six samples, 3 holds none and 5 only a total: the figures are those of 1, 2, 4 and 6.
        j, _md = built(self.record((1, 2, 4, 6), partial=(5,)))
        self.assertEqual(j["run"]["samples"], 6)
        self.stat(j["host"].get("swap_used_gib"), 1.0, 1.0, 0.5, "swap used")
        self.assertEqual(j["host"].get("swap_total_gib", "absent"), 2.0)

    def test_note_with_its_count_in_the_plural(self):
        # Plant: F-NOTESOME (the note dropped).
        # Plant: F-NOTESOMECOUNT (the count is that of the samples that hold swap).
        # Plant: F-NOTESOMEPLURAL (the verb is always "holds").
        _j, md = built(self.record((1, 2, 4, 6), partial=(5,)))
        self.assertEqual(note_lines(md), ["Left out 2 samples that hold no swap from the swap figures."])

    def test_note_with_its_count_in_the_singular(self):
        # Plant: F-NOTESOME (as above).
        # Plant: F-NOTESOMESINGULAR (the verb is always "hold").
        # Plant: F-NOTESOMECOUNT (as above).
        # Five samples, 3 holds none: 1, 2, 4 and 6 are four samples that hold it.
        lines = self.record((1, 2, 4, 6))
        lines = [l for l in lines if l.get("seq") != 5]
        _j, md = built(lines)
        self.assertEqual(note_lines(md), ["Left out 1 sample that holds no swap from the swap figures."])


class SwapMembersThatAreNotNumbers(Base):
    """A swap member that is a string, a bool or null counts as absent: the line is kept, not malformed.

    Sample 1 holds swap (1 GiB total, 0.5 GiB used). Sample 2's used is the string "262144", 3's is true,
    4's is null, and 5's total is false.
    """

    @classmethod
    def setUpClass(cls):
        lines = [
            b_start(),
            b_host(1, swap=(1048576, 524288)),
            b_host(2, swap_total_kib=1048576, swap_used_kib="262144"),
            b_host(3, swap_total_kib=1048576, swap_used_kib=True),
            b_host(4, swap_total_kib=1048576, swap_used_kib=None),
            b_host(5, swap_total_kib=False, swap_used_kib=786432),
        ]
        cls.j, cls.md = built(lines)

    def test_no_line_is_skipped(self):
        # Plant: F-BADSWAPMALFORMED (a bad swap member makes the host line malformed).
        self.assertEqual(self.j["run"]["samples"], 5)
        self.notes(self.j)

    def test_the_figures_are_those_of_the_one_good_sample(self):
        # Plant: F-SWAPLOOSE (a string or a bool is read as a number).
        self.stat(self.j["host"].get("swap_used_gib"), 0.5, 0.5, 0.5, "swap used")
        self.assertEqual(self.j["host"].get("swap_total_gib", "absent"), 1.0)

    def test_the_note_counts_them_as_lacking(self):
        # Plant: F-SWAPLOOSE (as above).
        self.assertEqual(note_lines(self.md), ["Left out 4 samples that hold no swap from the swap figures."])


class SwapMembersThatAreNotFinite(Base):
    """A swap member that is NaN or Infinity is a number that is not finite, and counts as absent.

    Python's json writes and reads both. Sample 1 holds swap (1 GiB total, 0.5 GiB used). Sample 2's used is
    NaN and sample 3's total is Infinity. The line is kept, not malformed.
    """

    LINES = [
        b_start(),
        b_host(1, swap=(1048576, 524288)),
        b_host(2, swap_total_kib=1048576, swap_used_kib=float("nan")),
        b_host(3, swap_total_kib=float("inf"), swap_used_kib=262144),
    ]

    def test_no_line_is_skipped(self):
        p = built_once(self.LINES, "--json")
        self.assertEqual(p.returncode, 0, p.stderr)
        j = json.loads(p.stdout)
        self.assertEqual(j["run"]["samples"], 3)
        self.notes(j)

    def test_the_figures_are_those_of_the_one_good_sample(self):
        # Plant: F-SWAPNONFINITE (a number that is not finite is taken).
        # Sample 1 alone: 524288 KiB used is 0.5 GiB (N = 1: peak, p95 and p50 are all 0.5) and 1048576 KiB
        # total is 1.0 GiB. Taken, NaN would be a used figure and Infinity the total.
        p = built_once(self.LINES, "--json")
        self.assertEqual(p.returncode, 0, p.stderr)
        j = json.loads(p.stdout)
        self.stat(j["host"].get("swap_used_gib"), 0.5, 0.5, 0.5, "swap used")
        self.assertEqual(j["host"].get("swap_total_gib", "absent"), 1.0)

    def test_the_note_counts_them_as_lacking(self):
        # Samples 2 and 3 lack swap: 3 samples, 1 that holds it.
        p = built_once(self.LINES)
        self.assertEqual(p.returncode, 0, "the Markdown run's exit code")
        self.assertEqual(note_lines(p.stdout), ["Left out 2 samples that hold no swap from the swap figures."])


class SwapMembersThatAreFloats(Base):
    """A swap member that is a float, as 1048576.0 is, is a number and counts.

    Sample 1: total 1048576.0 KiB, used 524288.0 KiB. Sample 2: total 2097152.0, used 1048576.0.
    """

    @classmethod
    def setUpClass(cls):
        lines = [b_start(), b_host(1, swap=(1048576.0, 524288.0)), b_host(2, swap=(2097152.0, 1048576.0))]
        cls.j, cls.md = built(lines)

    def test_the_figures(self):
        # Plant: F-SWAPINTONLY (only integers are taken).
        # Used is 524288 / 1048576 = 0.5 GiB and 1048576 / 1048576 = 1.0 GiB (N = 2): peak 1.0,
        # p95 = ceil(1.9) = 2nd = 1.0, p50 = ceil(1) = 1st = 0.5. The total is the larger, 2097152 KiB = 2.0 GiB.
        self.assertEqual(self.j["run"]["samples"], 2)
        self.stat(self.j["host"].get("swap_used_gib"), 1.0, 1.0, 0.5, "swap used")
        self.assertEqual(self.j["host"].get("swap_total_gib", "absent"), 2.0)

    def test_the_cells_and_no_note(self):
        # Plant: F-SWAPINTONLY (as above).
        row = table_dicts(sections(self.md)["host"])[0]
        self.assertEqual([row[c] for c in SWAP_COLUMNS], ["1.00", "1.00", "0.50", "2.00"])
        self.assertEqual(note_lines(self.md), ["None."])


class WindowWithNoSample(Base):
    def test_no_swap_note_and_exit_zero(self):
        # Plant: F-NOTEWINDOWEMPTY (the no-swap note printed with no sample to judge).
        # The swap record is in -05:00 and ends at 10:00:38; this window starts the next day.
        args = ("--from", "2026-12-18T00:00:00-05:00")
        j = summarize("swap", *args)
        self.assertEqual(j["run"]["samples"], 0)
        self.stat(j["host"].get("swap_used_gib"), None, None, None, "swap used")
        self.assertIsNone(j["host"].get("swap_total_gib", "absent"))
        md = markdown("swap", *args)
        self.assertEqual(note_lines(md), ["None."])
        row = table_dicts(sections(md)["host"])[0]
        self.assertEqual([row[c] for c in SWAP_COLUMNS], ["-", "-", "-", "-"])


class EndedSessions(Base):
    """footprint-ended: 10 samples 60 s apart (seq s at 3:00pm + (s - 1) minutes, -05:00), 4 CPUs, three sessions.

    proj 4242-100000 (A): live in seq 1 to 6, ended lines in 7, 8 and 9, none in 10. Its self.cpu_s is
    20 .. 25 while live and 27 on the ended lines, above the last live one as the sampler writes a later read.
    mid 6363-300000 (C): live in 1 and 2, ended in 3 and 4, live again in 5 and 6.
    other 5151-200000 (B): live in 3 and 4. Never ended.
    """

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("ended")
        cls.md = markdown("ended")
        cls.a, cls.c, cls.b = cls.j["sessions"]

    def test_sessions_in_the_order_of_their_first_line(self):
        self.assertEqual([s["label"] for s in self.j["sessions"]], ["proj 4242-100", "mid 6363-300", "other 5151-200"])

    def test_notes_keys_are_unchanged(self):
        self.notes(self.j)

    def test_session_keys_and_their_order(self):
        # Plant: F-KEYORDERSESSION (ended_samples placed before samples).
        for s in self.j["sessions"]:
            self.assertEqual(list(s), SESSION_KEYS)

    def test_self_cpu_from_live_lines_only(self):
        # Plant: F-ENDEDIGNORED (an ended line is read as a live one, as before this story).
        # Plant: F-ENDEDSELFCPU (every interval counts for the self figures, ended or not).
        # Plant: F-SELFLIVETOENDED (a live-to-ended interval counts).
        # A: the five live intervals are 1 s over 60 s = 1/60 cores. Counting the ended intervals too, the
        #   25 -> 27 s one is 2/60 and the two 27 -> 27 s ones 0: 0, 0, 1/60 x 5, 2/60 (N = 8). Its p50, the
        #   4th, is still 1/60, so only the peak and the p95 (the 8th, 2/60) change.
        self.stat(self.a["self"]["cpu_cores"], 1 / 60, 1 / 60, 1 / 60, "A self cpu")

    def test_self_cpu_after_a_session_is_found_again(self):
        # Plant: F-ENDEDSELFCPU (as above).
        # Plant: F-SELFENDEDTOLIVE (an ended-to-live interval counts).
        # C is live in 1, 2, 5, 6 with self.cpu_s 30 31 | 32 32 | 40 43: only 1 -> 2 (1/60) and 5 -> 6 (3/60 =
        #   0.05) are between two live lines that follow each other. 4 -> 5 would be 8/60, 2 -> 3 1/60.
        #   N = 2: peak 0.05, p95 = ceil(1.9) = 2nd = 0.05, p50 = 1st = 1/60
        self.stat(self.c["self"]["cpu_cores"], 0.05, 0.05, 1 / 60, "C self cpu")

    def test_self_pss_from_live_lines_only(self):
        # Plant: F-ENDEDSELFPSS (an ended line's 0 MiB counts).
        # A: 10 20 .. 60 MiB on its 6 live lines, and 0 on its 3 ended ones: peak 60, p95 = ceil(5.7) = 6th = 60,
        #   p50 = 3rd = 30 (with the ended 0s, N = 9: p50 = ceil(4.5) = 5th = 20)
        self.stat(self.a["self"]["pss_mib"], 60.0, 60.0, 30.0, "A self pss")
        # C: 5 6 7 8 MiB: peak 8, p95 = 4th = 8, p50 = 2nd = 6
        self.stat(self.c["self"]["pss_mib"], 8.0, 8.0, 6.0, "C self pss")

    def test_samples_are_the_live_lines(self):
        # Plant: F-ENDEDSAMPLES (samples counts every line).
        self.assertEqual((self.a["samples"], self.c["samples"], self.b["samples"]), (6, 4, 2))

    def test_ended_samples_are_the_ended_lines(self):
        # Plant: F-ENDEDCOUNT (ended_samples counts the live lines).
        # Plant: F-ENDEDIGNORED (as above).
        self.assertEqual(tuple(x.get("ended_samples", "absent") for x in (self.a, self.c, self.b)), (3, 2, 0))

    def test_the_times_seen_are_those_of_live_lines(self):
        # Plant: F-ENDEDSEEN (the times seen run to the ended lines).
        # A is live from 3:00pm (seq 1) to 3:05pm (seq 6), ended to 3:08pm; C is live to 3:05pm (seq 6)
        self.assertEqual(
            (self.a["first_seen"], self.a["last_seen"]),
            ("2026-12-17T15:00:00.000-05:00", "2026-12-17T15:05:00.000-05:00"),
        )
        self.assertEqual(
            (self.c["first_seen"], self.c["last_seen"]),
            ("2026-12-17T15:00:00.000-05:00", "2026-12-17T15:05:00.000-05:00"),
        )
        self.assertEqual(row_cell(self.md, "proj 4242-100", "Seen"), "3:00pm to 3:05pm")

    def test_sessions_peak_counts_live_lines(self):
        # Plant: F-ENDEDPEAK (an ended line counts for the sessions at once).
        # Live per sample: 2 2 2 2 2 2 0 0 0 0 (seq 3 and 4 hold A and B live, C ended; A is ended in 7 to 9):
        # peak 2. With ended lines counted seq 3 and 4 hold three.
        self.assertEqual(self.j["concurrency"]["sessions_peak"], 2)

    def test_tools_cpu_counts_every_line(self):
        # Plant: F-ENDEDTOOLSCPU (an interval with an ended line at either end is left out).
        # Plant: F-LIVETOENDED (the live-to-ended interval is left out).
        # A tools.cpu_s 100 106 112 118 124 130 | 148 154 166, 60 s apart: 6 6 6 6 6 | 18 6 12 s, so
        #   0.1 x 5, 0.3, 0.1, 0.2 cores (N = 8): sorted 0.1 x 6, 0.2, 0.3: peak 0.3, p95 = ceil(7.6) = 8th =
        #   0.3, p50 = 4th = 0.1. The live-to-ended 130 -> 148 is the peak.
        self.stat(self.a["tools"]["cpu_cores"], 0.3, 0.3, 0.1, "A tools cpu")
        # C tools.cpu_s 200 202 | 206 208 | 210 214: 2 4 2 2 4 s over 60 s (N = 5): sorted 1/30 x 3, 1/15 x 2:
        #   peak 1/15, p95 = 5th = 1/15, p50 = ceil(2.5) = 3rd = 1/30
        self.stat(self.c["tools"]["cpu_cores"], 1 / 15, 1 / 15, 1 / 30, "C tools cpu")

    def test_tools_pss_counts_every_line(self):
        # Plant: F-ENDEDTOOLSPSS (the tools PSS is that of the live lines).
        # A: 100 200 300 400 500 600 | 900 800 300 MiB (N = 9): sorted 100 200 300 300 400 500 600 800 900:
        #   peak 900, p95 = ceil(8.55) = 9th = 900, p50 = 5th = 400 (live only: 600, 600, 300)
        self.stat(self.a["tools"]["pss_mib"], 900.0, 900.0, 400.0, "A tools pss")
        # C: 50 60 | 70 80 | 90 100 (N = 6): peak 100, p95 = 6th = 100, p50 = 3rd = 70
        self.stat(self.c["tools"]["pss_mib"], 100.0, 100.0, 70.0, "C tools pss")

    def test_tools_procs_peak_counts_every_line(self):
        # Plant: F-ENDEDPROCS (the procs peak is that of the live lines).
        # A procs 2 3 4 3 2 2 | 6 5 2: the peak 6 is on an ended line (live only: 4)
        self.assertEqual(self.a["tools"]["procs"], {"peak": 6})
        self.assertEqual(self.c["tools"]["procs"], {"peak": 2})

    def test_concurrency_cpu_counts_every_line(self):
        # Plant: F-ENDEDCONCPU (the concurrency's tools CPU leaves the ended lines out).
        # Plant: F-LIVETOENDED (as above).
        # Per sample after the first (9), the sum of the sessions' tools cores over the interval ending there:
        #   seq 2 A 0.1 + C 1/30; 3 A 0.1 + C 1/15 (B has one line); 4 A 0.1 + C 1/30 + B 0.05;
        #   5 A 0.1 + C 1/30; 6 A 0.1 + C 1/15; 7 A 0.3; 8 A 0.1; 9 A 0.2; 10 none, 0
        #   = 0.1333 0.1667 0.1833 0.1333 0.1667 0.3 0.1 0.2 0: sorted 0 0.1 0.1333 0.1333 0.1667 0.1667
        #   0.1833 0.2 0.3 (N = 9): peak 0.3, p95 = ceil(8.55) = 9th = 0.3, p50 = 5th = 1/6
        self.stat(self.j["concurrency"]["tools_cpu_cores"], 0.3, 0.3, 1 / 6, "concurrency cpu")

    def test_concurrency_pss_counts_every_line(self):
        # Plant: F-ENDEDCONCPSS (the concurrency's tools PSS leaves the ended lines out).
        # Per sample (10), MiB: seq 1 A 100 + C 50 = 150; 2 200 + 60 = 260; 3 300 + 70 + B 20 = 390;
        #   4 400 + 80 + 30 = 510; 5 500 + 90 = 590; 6 600 + 100 = 700; 7 900; 8 800; 9 300; 10 0
        #   sorted 0 150 260 300 390 510 590 700 800 900: peak 900, p95 = ceil(9.5) = 10th = 900,
        #   p50 = 5th = 390
        self.stat(self.j["concurrency"]["tools_pss_mib"], 900.0, 900.0, 390.0, "concurrency pss")

    def test_markdown_row_of_a_session_that_ended(self):
        row = table_dicts(sections(self.md)["sessions"])[0]
        self.assertEqual((row["Session"], row["Samples"]), ("proj 4242-100", "6"))
        self.assertEqual(
            (row["Self PSS MiB peak"], row["Tools PSS MiB peak"], row["Tools procs peak"]), ("60.00", "900.00", "6")
        )


class OnlyEndedLinesInTheWindow(Base):
    """--from 3:07pm keeps seq 8, 9 and 10 of footprint-ended. A has ended lines in 8 and 9 and nothing else."""

    @classmethod
    def setUpClass(cls):
        cls.args = ("--from", "2026-12-17T15:07:00-05:00")
        cls.j = summarize("ended", *cls.args)
        cls.md = markdown("ended", *cls.args)

    def session(self):
        self.assertEqual([s["label"] for s in self.j["sessions"]], ["proj 4242-100"])
        return self.j["sessions"][0]

    def test_the_session_keeps_its_row(self):
        # Plant: F-ENDEDONLYDROP (a session with no live line in the window is dropped).
        self.assertEqual(self.j["run"]["samples"], 3)
        s = self.session()
        self.assertEqual((s["samples"], s.get("ended_samples", "absent")), (0, 2))
        self.assertIsNone(s["first_seen"])
        self.assertIsNone(s["last_seen"])

    def test_self_figures_are_null(self):
        # Plant: F-ENDEDSELFPSS (the ended lines' 0 MiB counts).
        # Plant: F-ENDEDSELFCPU (the interval between the two ended lines counts).
        s = self.session()
        self.stat(s["self"]["cpu_cores"], None, None, None, "self cpu")
        self.stat(s["self"]["pss_mib"], None, None, None, "self pss")

    def test_tools_figures_come_from_its_lines(self):
        # Plant: F-ENDEDTOOLSCPU (as in EndedSessions).
        # Plant: F-ENDEDTOOLSPSS (as in EndedSessions).
        # tools.cpu_s 154 -> 166 over 60 s = 0.2 cores, one interval; tools PSS 800 and 300 MiB (N = 2): peak
        #   800, p95 = ceil(1.9) = 2nd = 800, p50 = 1st = 300; procs 5 and 2
        s = self.session()
        self.stat(s["tools"]["cpu_cores"], 0.2, 0.2, 0.2, "tools cpu")
        self.stat(s["tools"]["pss_mib"], 800.0, 800.0, 300.0, "tools pss")
        self.assertEqual(s["tools"]["procs"], {"peak": 5})

    def test_concurrency(self):
        # Plant: F-ENDEDPEAK (an ended line counts at once).
        # No session is live in any kept sample. CPU after the first sample: seq 9 A 0.2, seq 10 none = 0
        #   (N = 2): peak 0.2, p95 = 2nd = 0.2, p50 = 1st = 0. PSS 800 300 0: peak 800, p95 = 3rd = 800, p50 = 300
        c = self.j["concurrency"]
        self.assertEqual(c["sessions_peak"], 0)
        self.stat(c["tools_cpu_cores"], 0.2, 0.2, 0.0, "concurrency cpu")
        self.stat(c["tools_pss_mib"], 800.0, 800.0, 300.0, "concurrency pss")

    def test_seen_is_a_dash_in_the_markdown(self):
        # Plant: F-SEENDASH (the Seen cell shows the time of the ended lines).
        self.assertEqual(row_cell(self.md, "proj 4242-100", "Seen"), "-")
        self.assertEqual(row_cell(self.md, "proj 4242-100", "Samples"), "0")


class EndedLinesFirstInTheWindow(Base):
    """--from 3:02pm keeps seq 3 to 10 of footprint-ended. mid 6363-300 (C) has its first lines of the window
    ended, at 3:02pm (seq 3) and 3:03pm (seq 4), and then live ones at 3:04pm (seq 5) and 3:05pm (seq 6)."""

    @classmethod
    def setUpClass(cls):
        args = ("--from", "2026-12-17T15:02:00-05:00")
        cls.j = summarize("ended", *args)
        cls.md = markdown("ended", *args)
        cls.c = next(s for s in cls.j["sessions"] if s["label"] == "mid 6363-300")

    def test_first_seen_is_the_first_live_line(self):
        # Plant: F-FIRSTSEENANY (first_seen is the time of the session's first line of either kind).
        self.assertEqual((self.c["samples"], self.c.get("ended_samples", "absent")), (2, 2))
        self.assertEqual(
            (self.c["first_seen"], self.c["last_seen"]),
            ("2026-12-17T15:04:00.000-05:00", "2026-12-17T15:05:00.000-05:00"),
        )

    def test_the_seen_cell_starts_at_the_first_live_line(self):
        # Plant: F-SEENSTARTANY (the Markdown's Seen starts at the session's first line of either kind).
        self.assertEqual(row_cell(self.md, "mid 6363-300", "Seen"), "3:04pm to 3:05pm")


class SessionOrder(Base):
    def test_a_session_keeps_its_place_by_its_first_line_of_either_kind(self):
        # Plant: F-ORDERLIVE (the order is that of the first live line).
        # X's first line is an ended one at seq 1 and its first live line is at seq 3; Y's first line is live at
        # seq 2. By first line of either kind X comes first (1 < 2), by first live line Y would (2 < 3).
        lines = [
            b_start(),
            b_host(1),
            b_session(1, "1000-1", 10, 100, ended=True),
            b_host(2),
            b_session(2, "2000-2", 10, 100),
            b_host(3),
            b_session(3, "1000-1", 12, 102),
            b_session(3, "2000-2", 11, 101),
            b_host(4),
            b_session(4, "1000-1", 13, 103),
            b_session(4, "2000-2", 12, 102),
        ]
        j, _md = built(lines)
        self.assertEqual([s["session"] for s in j["sessions"]], ["1000-1", "2000-2"])
        self.assertEqual([s["samples"] for s in j["sessions"]], [2, 3])


class EndedMember(Base):
    def test_only_exactly_true_is_ended(self):
        # Plant: F-ENDEDTRUTHY (any truthy value, 1 or "true", is ended).
        # One session, six lines, "ended" absent, false, 1, "true", null, then true. Self cpu_s 10 .. 14, then 30
        # on the ended line. The first five are live: 4 intervals of 1 s over 2 s = 0.5 cores, and the ended
        # line's interval counts for neither self figure: peak, p95 and p50 are all 0.5.
        lines = [b_start()] + [b_host(i) for i in range(1, 7)]
        members: list[dict[str, Any]] = [
            {},
            {"ended": False},
            {"ended": 1},
            {"ended": "true"},
            {"ended": None},
            {"ended": True},
        ]
        sessions = [b_session(i + 1, "3000-3", 10 + i if i < 5 else 30, 100 + i, **m) for i, m in enumerate(members)]
        lines = sorted(lines + sessions, key=lambda o: (o.get("seq", 0), o["kind"] == "session"))
        j, _md = built(lines)
        s = j["sessions"][0]
        self.assertEqual((s["samples"], s.get("ended_samples", "absent")), (5, 1))
        self.stat(s["self"]["cpu_cores"], 0.5, 0.5, 0.5, "self cpu")
        # tools.cpu_s 100 .. 105 over 2 s: five intervals of 0.5, the live-to-ended one included
        self.stat(s["tools"]["cpu_cores"], 0.5, 0.5, 0.5, "tools cpu")
        self.assertEqual(j["concurrency"]["sessions_peak"], 1)

    def test_a_falling_self_counter_across_an_ended_line_is_not_clamped(self):
        # Plant: F-ENDEDCLAMP (a self interval with an ended line at one end is still clamped and counted).
        # Plant: F-ENDEDTOLIVE (the ended-to-live tools interval left out of the session's figures).
        # Plant: F-ENDEDTOLIVECONC (the ended-to-live tools interval left out of the concurrency's).
        # Live seq 1 self 30, ended seq 2 self 5 (a fall), live seq 3 self 40: no live pair follows another, so
        # no self figure and nothing clamped. tools.cpu_s 100 101 104, 2 s apart: the live-to-ended interval is
        # 1 / 2 = 0.5 cores and the ended-to-live one 3 / 2 = 1.5 (N = 2): peak 1.5, p95 = ceil(1.9) = 2nd = 1.5,
        # p50 = 1st = 0.5. The session is alone, so the concurrency's tools CPU (seq 2 and 3) has the same two.
        lines = [
            b_start(),
            b_host(1),
            b_session(1, "4000-4", 30, 100),
            b_host(2),
            b_session(2, "4000-4", 5, 101, ended=True),
            b_host(3),
            b_session(3, "4000-4", 40, 104),
        ]
        j, _md = built(lines)
        self.notes(j)
        s = j["sessions"][0]
        self.assertEqual((s["samples"], s.get("ended_samples", "absent")), (2, 1))
        self.stat(s["self"]["cpu_cores"], None, None, None, "self cpu")
        self.stat(s["tools"]["cpu_cores"], 1.5, 1.5, 0.5, "tools cpu")
        self.stat(j["concurrency"]["tools_cpu_cores"], 1.5, 1.5, 0.5, "concurrency cpu")

    def test_a_falling_tools_counter_at_both_ends_of_an_ended_line_is_clamped_and_counted(self):
        # Plant: F-CLAMPLIVEENDED (a fall on a live-to-ended interval is set to 0 and not counted).
        # Plant: F-CLAMPENDEDLIVE (a fall on an ended-to-live interval is set to 0 and not counted).
        # One session, 2 s per seq: seq 1 live, tools 100; seq 2 ended, 98; seq 3 live, 96; seq 4 live, 98. Its
        # self counter rises throughout, 10 11 12 13, so nothing of the self figures is clamped.
        # Intervals: 1 -> 2 falls by 2 and 2 -> 3 falls by 2, each set to 0 and counted, 2 clamped; 3 -> 4 is
        #   2 / 2 s = 1.0 cores. Session tools CPU: 0, 0, 1.0 (N = 3): peak 1.0, p95 = ceil(2.85) = 3rd = 1.0,
        #   p50 = ceil(1.5) = 2nd = 0.
        # Self: only 3 -> 4 lies between two live lines that follow each other, 1 / 2 s = 0.5 cores.
        # The concurrency's tools CPU, seq 2 to 4 (N = 3): 0, 0, 1.0, so the same peak, p95 and p50.
        lines = [
            b_start(),
            b_host(1),
            b_session(1, "7000-7", 10, 100),
            b_host(2),
            b_session(2, "7000-7", 11, 98, ended=True),
            b_host(3),
            b_session(3, "7000-7", 12, 96),
            b_host(4),
            b_session(4, "7000-7", 13, 98),
        ]
        j, md = built(lines)
        self.notes(j, clamped=2)
        s = j["sessions"][0]
        self.assertEqual((s["samples"], s.get("ended_samples", "absent")), (3, 1))
        self.stat(s["self"]["cpu_cores"], 0.5, 0.5, 0.5, "self cpu")
        self.stat(s["tools"]["cpu_cores"], 1.0, 1.0, 0.0, "tools cpu")
        self.stat(j["concurrency"]["tools_cpu_cores"], 1.0, 1.0, 0.0, "concurrency cpu")
        self.assertIn("Clamped 2 negative differences to 0.", note_lines(md))

    def test_a_gap_between_a_live_line_and_an_ended_one_is_counted_once(self):
        # Plant: F-GAPTWICE (a gap that ends at an ended line is counted for the self figures too).
        # Live at seq 1, ended at seq 5 (8 s later, over the 6 s limit), ended at seq 6: the gap is one pair of
        # lines, so gaps = 1, and the 5 -> 6 interval, (121 - 120) / 2 s = 0.5 cores, is the only one.
        lines = [b_start()] + [b_host(i) for i in range(1, 7)]
        lines += [
            b_session(1, "5000-5", 10, 100),
            b_session(5, "5000-5", 11, 120, ended=True),
            b_session(6, "5000-5", 11, 121, ended=True),
        ]
        lines.sort(key=lambda o: (o.get("seq", 0), o["kind"] == "session"))
        j, md = built(lines)
        self.notes(j, gaps=1)
        self.stat(j["sessions"][0]["tools"]["cpu_cores"], 0.5, 0.5, 0.5, "tools cpu")
        self.assertIn("Left out 1 gap of more than three times the interval from the CPU figures.", note_lines(md))

    def test_gaps_and_a_falling_tools_counter_beside_ended_lines(self):
        # Plant: F-GAPENDEDENDED (an ended-to-ended gap is not counted).
        # Plant: F-GAPENDEDLIVE (an ended-to-live gap is not counted).
        # Plant: F-GAPENDEDUSED (a gap interval with an ended line at an end is used for the tools CPU anyway).
        # Plant: F-CLAMPENDEDQUIET (a falling tools counter at an ended line is set to 0 and not counted).
        # One session, 2 s per seq and a limit of 6 s, with a host line in every seq 1 to 12 and these lines:
        #   seq 1 live, tools 100; seq 2 ended, 102; seq 3 ended, 100 (a fall); seq 7 ended, 150 (8 s after
        #   seq 3); seq 11 live, 400 (8 s after seq 7); seq 12 live, 401.
        # Intervals: 1 -> 2 is 2 / 2 = 1.0 cores; 2 -> 3 falls by 2, so it is clamped to 0 and counted once;
        #   3 -> 7 is an ended-to-ended gap and 7 -> 11 an ended-to-live one, 2 gaps, neither counting for the
        #   tools CPU (used, they would be 50 / 8 and 250 / 8 cores); 11 -> 12 is 1 / 2 = 0.5.
        #   Session tools CPU: 1.0, 0, 0.5 (N = 3): peak 1.0, p95 = ceil(2.85) = 3rd = 1.0, p50 = 2nd = 0.5.
        # Self: only seq 11 -> 12 is between two live lines that follow each other, 1 / 2 = 0.5 cores, and the
        #   ended lines' self counters (5, 5, 5) fall from seq 1's 10 without being clamped.
        # The concurrency's tools CPU, seq 2 to 12 (N = 11): 1.0 at seq 2, 0 at 3, 0 at 4 to 11, 0.5 at 12:
        #   peak 1.0, p95 = ceil(10.45) = 11th = 1.0, p50 = ceil(5.5) = 6th = 0.
        lines = [b_start()] + [b_host(i) for i in range(1, 13)]
        lines += [
            b_session(1, "6000-6", 10, 100),
            b_session(2, "6000-6", 5, 102, ended=True),
            b_session(3, "6000-6", 5, 100, ended=True),
            b_session(7, "6000-6", 5, 150, ended=True),
            b_session(11, "6000-6", 12, 400),
            b_session(12, "6000-6", 13, 401),
        ]
        lines.sort(key=lambda o: (o.get("seq", 0), o["kind"] == "session"))
        j, md = built(lines)
        self.notes(j, clamped=1, gaps=2)
        s = j["sessions"][0]
        self.assertEqual((s["samples"], s.get("ended_samples", "absent")), (3, 3))
        self.stat(s["self"]["cpu_cores"], 0.5, 0.5, 0.5, "self cpu")
        self.stat(s["tools"]["cpu_cores"], 1.0, 1.0, 0.5, "tools cpu")
        self.stat(j["concurrency"]["tools_cpu_cores"], 1.0, 1.0, 0.0, "concurrency cpu")
        self.assertIn("Clamped 1 negative difference to 0.", note_lines(md))
        self.assertIn("Left out 2 gaps of more than three times the interval from the CPU figures.", note_lines(md))


class EndedWorkNote(Base):
    """One line names every session with ended lines in the window, in row order (D177, M7)."""

    A_NOTE = "Work went on after its session ended: proj 4242-100 (%s, last seen at 3:08pm)."

    def test_two_sessions_in_the_plural(self):
        # Plant: F-NOTEENDED (the note dropped).
        # Plant: F-NOTEENDEDCOUNT (the count is that of the live lines).
        # Plant: F-NOTEENDEDTIME (the time is that of the session's last live line).
        # Plant: F-NOTEENDEDLASTLINE (the time is that of the session's last line of either kind).
        # Plant: F-NOTEENDEDALL (a session that never ended is named too).
        # A has 3 ended lines, the last at seq 9 = 3:08pm. C has 2, the last at seq 4 = 3:03pm, and its last
        # line of all is a live one at 3:05pm. B never ended, and is not named.
        self.assertEqual(
            note_lines(markdown("ended")),
            [
                (
                    "Work went on after its session ended: proj 4242-100 (3 samples, last seen at 3:08pm); "
                    "mid 6363-300 (2 samples, last seen at 3:03pm)."
                ),
                NO_SWAP_NOTE,
            ],
        )

    def test_one_session_in_the_plural_and_in_the_singular(self):
        # Plant: F-NOTEENDEDCOUNT (as above).
        # Plant: F-NOTEENDEDSINGULAR (always "samples").
        # --from 3:07pm keeps A's ended lines of seq 8 and 9 (2 samples); --from 3:08pm only seq 9's (1 sample)
        self.assertEqual(
            note_lines(markdown("ended", "--from", "2026-12-17T15:07:00-05:00"))[0], self.A_NOTE % "2 samples"
        )
        self.assertEqual(
            note_lines(markdown("ended", "--from", "2026-12-17T15:08:00-05:00"))[0], self.A_NOTE % "1 sample"
        )

    def test_the_time_is_in_the_records_own_offset(self):
        # Plant: F-NOTEENDEDTIME (as above).
        # The record is in -05:00, and this machine's zone, here Tokyo, is not the one the note is in.
        p = run_env({"TZ": "Asia/Tokyo"}, fx("ended"))
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("last seen at 3:08pm", note_lines(p.stdout)[0])

    def test_no_note_when_no_session_ended(self):
        # Plant: F-NOTEENDEDALL (as above).
        for name in ("clean", "swap", "two-sessions"):
            self.assertNotIn("Work went on", markdown(name), name)

    def test_order_with_the_swap_note_and_the_early_end_note(self):
        # Plant: F-NOTEENDEDORDER (the ended-work note printed after the swap note).
        # The ended record with its end line made a disk-floor one at 3:09pm: the ended-work note, then the
        # swap note, then the early-end note.
        with open(fx("ended"), encoding="utf-8") as fh:
            lines = fh.read().splitlines()
        end = json.loads(lines[-1])
        end.update(reason="disk-floor", free_bytes=1, floor_bytes=134217728)
        lines[-1] = json.dumps(end)
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "early.jsonl")
            with open(path, "w") as f:
                f.write("\n".join(lines) + "\n")
            p = run(path)
        self.assertEqual(p.returncode, 0, p.stderr)
        got = note_lines(p.stdout)
        self.assertEqual(got[1:], [NO_SWAP_NOTE, "The sampler ended early (disk-floor): its record stops at 3:09pm."])
        self.assertTrue(got[0].startswith("Work went on after its session ended: "), got)


class OneShape(Base):
    def test_the_same_keys_for_a_record_from_1_2_and_3(self):
        # Plant: F-SHAPE (a member is left out when it has nothing to say: swap_total_gib when null).
        # clean is from agentspace-sample 1, sampler2 from 2, swap and ended from 3 (the second holds no swap,
        # the first no ended line)
        shapes = {name: key_paths(summarize(name)) for name in ("clean", "sampler2", "swap", "ended")}
        for name, paths in shapes.items():
            self.assertEqual(paths, shapes["clean"], name)
        self.assertIn(".host.swap_total_gib", shapes["clean"])
        self.assertIn(".sessions[].ended_samples", shapes["clean"])
        self.assertIn(".host.swap_used_gib.peak", shapes["clean"])


# ---- E1.14-T02-S02 (#0531): a record of agentspace-sample 4

MANIFEST = os.path.join(HERE, "fixtures", "readers-before-4.sha256")
SESSION_KEYS_4 = [
    "label",
    "session",
    "cwd",
    "agent",
    "shared",
    "first_seen",
    "last_seen",
    "samples",
    "ended_samples",
    "self",
    "tools",
]
CLAUDE_4, CODEX_4, SHARED_4 = "4100-100001", "4200-200002", "4300-300003"
LABELS_4 = ["built 4100-100", "built 4200-200", "Codex shared 4300-300"]


def four(sampler: object = "agentspace-sample 4"):
    """Four samples 2 s apart: a Claude Code session, a `codex exec` and Codex's shared session, whose cwd is ""
    and whose last line is an ended one. Each session's tools use 1, 2 and 3 cores."""
    lines: list[dict[str, Any]] = [dict(b_start(), sampler=sampler)]
    for seq in range(1, 5):
        lines.append(b_host(seq, swap=(1048576, 0)))
        lines.append(b_session(seq, CLAUDE_4, 1.0 + seq, 10.0 + 2 * seq, agent="claude"))
        lines.append(b_session(seq, CODEX_4, 1.0 + seq, 10.0 + 4 * seq, agent="codex"))
        more = {"ended": True} if seq == 4 else {}
        lines.append(b_session(seq, SHARED_4, 1.0 + seq, 10.0 + 6 * seq, agent="codex", shared=True, cwd="", **more))
    return lines


def unmarked(lines):
    """The same lines with no agent and no shared member."""
    return [{k: v for k, v in line.items() if k not in ("agent", "shared")} for line in lines]


class Version4(Base):
    """What a record from 4 adds: each row's agent and shared, the shared session's label and the Agent column."""

    @classmethod
    def setUpClass(cls):
        cls.j, cls.md = built(four())
        cls.old_j, cls.old_md = built(unmarked(four("agentspace-sample 3")))

    def test_the_new_members_and_their_place(self):
        for s in self.j["sessions"]:
            self.assertEqual(list(s), SESSION_KEYS_4, s["session"])
        self.assertEqual(
            [(s.get("agent"), s.get("shared")) for s in self.j["sessions"]],
            [("claude", False), ("codex", False), ("codex", True)],
        )

    def test_the_shared_sessions_label(self):
        self.assertEqual([s["label"] for s in self.j["sessions"]], LABELS_4)
        # The same lines from 3: the empty cwd still reads as "?".
        self.assertEqual(
            [s["label"] for s in self.old_j["sessions"]], ["built 4100-100", "built 4200-200", "? 4300-300"]
        )

    def test_the_agent_column(self):
        rows = table_dicts(sections(self.md)["sessions"])
        self.assertEqual(list(rows[0])[:4], ["Session", "Agent", "Seen", "Samples"])
        self.assertEqual(
            [(r["Session"], r.get("Agent")) for r in rows],
            list(zip(LABELS_4, ["Claude Code", "Codex", "Codex, shared"], strict=True)),
        )

    def test_the_label_is_the_one_in_the_notes_too(self):
        # One ended line, at seq 4, 12:00:06.
        self.assertIn(
            "Work went on after its session ended: Codex shared 4300-300 (1 sample, last seen at 12:00pm).",
            note_lines(self.md),
        )

    def test_nothing_else_changes_in_the_json(self):
        j = json.loads(json.dumps(self.j))
        for s, label in zip(j["sessions"], [s["label"] for s in self.old_j["sessions"]], strict=True):
            s.pop("agent", None)
            s.pop("shared", None)
            s["label"] = label
        self.assertEqual(j, self.old_j)
        # 2 s of tools CPU over each 2 s interval is 1 core, and so on: 1, 2 and 3.
        for s, cores in zip(self.j["sessions"], (1.0, 2.0, 3.0), strict=True):
            self.stat(s["tools"]["cpu_cores"], cores, cores, cores, s["session"])

    def test_nothing_else_changes_in_the_markdown(self):
        out = []
        in_sessions = False
        for line in self.md.split("\n"):
            if line.startswith("## "):
                in_sessions = line == "## Sessions"
            if in_sessions and line.startswith("|"):
                cells = line.split(" | ")
                del cells[1]
                line = " | ".join(cells)
            out.append(line.replace("Codex shared 4300-300", "? 4300-300"))
        self.assertEqual("\n".join(out), self.old_md)

    def test_a_record_from_4_with_no_codex(self):
        lines = [
            dict(b_start(), sampler="agentspace-sample 4"),
            b_host(1),
            b_session(1, CLAUDE_4, 1.0, 2.0, agent="claude"),
        ]
        j, md = built(lines)
        self.assertEqual(list(j["sessions"][0]), SESSION_KEYS_4)
        self.assertEqual(
            (j["sessions"][0]["agent"], j["sessions"][0]["shared"], j["sessions"][0]["label"]),
            ("claude", False, "built 4100-100"),
        )
        self.assertEqual(table_dicts(sections(md)["sessions"])[0]["Agent"], "Claude Code")

    def test_only_the_exact_values_mark_a_session(self):
        lines = [
            dict(b_start(), sampler="agentspace-sample 4"),
            b_host(1),
            b_session(1, "5100-100001", 1.0, 2.0, agent="Codex"),
            b_session(1, "5200-200002", 1.0, 2.0),
            b_session(1, "5300-300003", 1.0, 2.0, agent="codex", shared="true", cwd=""),
            b_session(1, "5400-400004", 1.0, 2.0, agent="codex", shared=1, cwd=""),
        ]
        j, _md = built(lines)
        self.assertEqual(
            [(s.get("agent"), s.get("shared")) for s in j["sessions"]],
            [("claude", False), ("claude", False), ("codex", False), ("codex", False)],
        )
        self.assertEqual([s["label"] for s in j["sessions"]][2:], ["? 5300-300", "? 5400-400"])

    def test_the_first_live_line_decides(self):
        lines = [
            dict(b_start(), sampler="agentspace-sample 4"),
            b_host(1),
            b_session(1, SHARED_4, 1.0, 2.0, cwd="", ended=True),
            b_host(2),
            b_session(2, SHARED_4, 1.0, 4.0, cwd="", agent="codex", shared=True),
            b_host(3),
            b_session(3, SHARED_4, 1.0, 6.0, cwd="", agent="claude"),
        ]
        j, _md = built(lines)
        s = j["sessions"][0]
        self.assertEqual((s.get("agent"), s.get("shared"), s["label"]), ("codex", True, "Codex shared 4300-300"))

    def test_a_later_sampler_is_read_as_4_and_another_string_is_not(self):
        for sampler, keys in (
            ("agentspace-sample 5", SESSION_KEYS_4),
            ("agentspace-sample 10", SESSION_KEYS_4),
            ("agentspace-sample 4x", SESSION_KEYS),
            ("agentspace-sample", SESSION_KEYS),
            (4, SESSION_KEYS),
            (None, SESSION_KEYS),
        ):
            j, _md = built(four(sampler))
            self.assertEqual(list(j["sessions"][0]), keys, repr(sampler))

    def test_the_members_of_an_older_record_are_not_read(self):
        j, md = built(four("agentspace-sample 3"))
        self.assertEqual((j, md), (self.old_j, self.old_md))

    def test_shared_on_a_line_that_is_not_codexs_marks_nothing(self):
        lines = [
            dict(b_start(), sampler="agentspace-sample 4"),
            b_host(1),
            b_session(1, "6100-600001", 1.0, 2.0, agent="claude", shared=True, cwd=""),
            b_session(1, "6200-600002", 1.0, 2.0, shared=True, cwd=""),
        ]
        j, md = built(lines)
        self.assertEqual(
            [(s.get("agent"), s.get("shared"), s["label"]) for s in j["sessions"]],
            [("claude", False, "? 6100-600"), ("claude", False, "? 6200-600")],
        )
        self.assertEqual([r["Agent"] for r in table_dicts(sections(md)["sessions"])], ["Claude Code", "Claude Code"])

    def test_04_is_version_4_and_03_is_not(self):
        for sampler, keys in (
            ("agentspace-sample 04", SESSION_KEYS_4),
            ("agentspace-sample 03", SESSION_KEYS),
            ("agentspace-sample 003", SESSION_KEYS),
        ):
            j, _md = built(four(sampler))
            self.assertEqual(list(j["sessions"][0]), keys, repr(sampler))


class Version4EndedLinesOnly(Base):
    """--from seq 3 keeps of each session below ended lines alone, at seq 3 and 4: Codex's shared one and a session
    of its own. Their live lines, at seq 1 and 2, are before the window. A Claude Code session is live throughout."""

    def test_the_rows_are_still_marked_and_the_shared_one_labeled(self):
        lines: list[dict[str, Any]] = [dict(b_start(), sampler="agentspace-sample 4")]
        for seq in range(1, 5):
            more = {"ended": True} if seq >= 3 else {}
            lines.append(b_host(seq))
            lines.append(b_session(seq, CLAUDE_4, 1.0 + seq, 10.0 + 2 * seq, agent="claude"))
            lines.append(b_session(seq, CODEX_4, 1.0 + seq, 10.0 + 4 * seq, agent="codex", **more))
            lines.append(
                b_session(seq, SHARED_4, 1.0 + seq, 10.0 + 6 * seq, agent="codex", shared=True, cwd="", **more)
            )
        j, md = built(lines, "--from", tm(3))
        rows = j["sessions"]
        self.assertEqual(
            [(s["label"], s.get("agent"), s.get("shared")) for s in rows],
            [
                ("built 4100-100", "claude", False),
                ("built 4200-200", "codex", False),
                ("Codex shared 4300-300", "codex", True),
            ],
        )
        self.assertEqual([(s["samples"], s["ended_samples"]) for s in rows], [(2, 0), (0, 2), (0, 2)])
        self.assertIsNone(rows[2]["first_seen"])
        self.assertEqual(row_cell(md, "Codex shared 4300-300", "Agent"), "Codex, shared")
        self.assertEqual(row_cell(md, "built 4200-200", "Agent"), "Codex")


class BeforeVersion4(unittest.TestCase):
    """Versions 1 to 3 to the byte: fixtures/readers-before-4.sha256 holds what main's readers printed for every
    fixture record of those versions, before either read version 4. It was made once, at main's 74453c5a, and MUST
    NOT be made again from a later program."""

    def test_every_older_record_reads_to_the_byte(self):
        with open(MANIFEST, encoding="utf-8") as f:
            runs = [line.split() for line in f if line.startswith("agentspace-footprint ")]
        self.assertEqual(len(runs), 90)  # 45 records, two formats
        differ = []
        for _program, form, record, _folder, code, out, err in runs:
            p = subprocess.run(
                [sys.executable, os.path.abspath(SCRIPT), record] + (["--json"] if form == "json" else []),
                capture_output=True,
                timeout=60,
                cwd=os.path.dirname(MANIFEST),
            )
            # Windows ends a line of stderr with \r\n.
            got = (str(p.returncode),) + tuple(
                hashlib.sha256(out_bytes.replace(b"\r\n", b"\n")).hexdigest() for out_bytes in (p.stdout, p.stderr)
            )
            what = [
                name for name, a, b in zip(("exit", "stdout", "stderr"), got, (code, out, err), strict=True) if a != b
            ]
            if what:
                differ.append("%s (%s): %s" % (record, form, ", ".join(what)))
        self.assertEqual(differ, [])


# ---- helpers for the Markdown, read loosely: sections by "## " heading, tables by "|" rows


def sections(md):
    out, name, buf = {}, None, []
    for line in md.splitlines():
        m = re.match(r"^##\s+(.*?)\s*$", line)
        if m:
            if name is not None:
                out[name] = "\n".join(buf)
            name, buf = m.group(1).lower(), []
        elif name is not None:
            buf.append(line)
    if name is not None:
        out[name] = "\n".join(buf)
    return out


def table_rows(text):
    rows = []
    for line in text.splitlines():
        s = line.strip()
        if not s.startswith("|"):
            continue
        cells = [c.strip() for c in s.strip("|").split("|")]
        if all(re.fullmatch(r":?-{2,}:?|", c) for c in cells):
            continue
        rows.append(cells)
    return rows


def session_row(md, label):
    for cells in table_rows(sections(md)["sessions"]):
        if label in " ".join(cells):
            return cells
    raise AssertionError("No Sessions row for %r in:\n%s" % (label, sections(md)["sessions"]))


NUM = re.compile(r"-?\d+(?:\.\d+)?")


def numeric_cells(cells):
    out = []
    for c in cells:
        t = c.strip().replace(",", "")
        if NUM.fullmatch(t):
            out.append(float(t))
    return out


def all_numeric(text):
    out = []
    for cells in table_rows(text):
        out += numeric_cells(cells)
    return out


def has_all(cells, want):
    """Every wanted figure, rounded half up to 2 places, is among the cells (each cell used once)."""
    pool = list(cells)
    for w in want:
        target = half_up(w)
        for i, c in enumerate(pool):
            if abs(c - target) < 1e-9:
                del pool[i]
                break
        else:
            return False
    return True


def half_up(value):
    """A figure as the Markdown prints it: 2 places, a decimal tie rounding up (not Python's round)."""
    exact = Decimal(repr(round(value, 9)))
    return float(exact.quantize(Decimal("0.01"), rounding=ROUND_HALF_UP))


def split_unescaped(line):
    """The cells of a table row, split on pipes that are not escaped as backslash-pipe."""
    return [c.strip() for c in re.split(r"(?<!\\)\|", line.strip())[1:-1]]


def table_dicts(text):
    """The first table of a section as a list of {column header: cell}, one per data row."""
    rows = [split_unescaped(l) for l in text.splitlines() if l.strip().startswith("|")]
    rows = [r for r in rows if not all(re.fullmatch(r":?-{2,}:?", c) for c in r)]
    return [dict(zip(rows[0], r, strict=True)) for r in rows[1:]]


def figure(row, pattern):
    """The number in the one cell whose column header matches the pattern."""
    keys = [k for k in row if re.search(pattern, k, re.I)]
    if len(keys) != 1:
        raise AssertionError("Pattern %r matches columns %r among %r" % (pattern, keys, list(row)))
    m = NUM.search(row[keys[0]].replace(",", ""))
    if not m:
        raise AssertionError("No number in %r (column %r)" % (row[keys[0]], keys[0]))
    return float(m.group(0))


def without_notes(j):
    return {k: v for k, v in j.items() if k != "notes"}


def row_cell(md, label, column):
    """The cell of the Sessions row whose Session cell is the label, under the column."""
    for row in table_dicts(sections(md)["sessions"]):
        if row["Session"] == label:
            return row[column]
    raise AssertionError("No Sessions row for %r" % label)


def without_story_members_json(text):
    """The JSON text with E1.09-T02-S01's members taken out, each asserted to be what a record without
    swap or ended lines gives, so it can be compared with a golden file that predates them."""
    j = json.loads(text)
    # The program's own layout, which the reprint below would hide: indent 2 and one final newline.
    assert text == json.dumps(j, indent=2) + "\n", "the JSON is not laid out as the program lays it out"
    for s in j["sessions"]:
        assert s.get("ended_samples", "absent") == 0, s
        del s["ended_samples"]
    assert j["host"].get("swap_used_gib") == {"peak": None, "p95": None, "p50": None}, j["host"]
    assert j["host"].get("swap_total_gib", "absent") is None, j["host"]
    del j["host"]["swap_used_gib"], j["host"]["swap_total_gib"]
    return json.dumps(j, indent=2) + "\n"


def without_story_members_md(md):
    """The Markdown with the four swap columns and the swap note taken out, each asserted to be what a
    record without swap gives: four dashes, and the note. A Notes section left empty reads None."""
    lines = md.split("\n")
    host = lines.index("## Host")
    want = [list(SWAP_COLUMNS), ["---"] * 4, ["-"] * 4]
    for offset, tail in zip((2, 3, 4), want, strict=True):
        cells = lines[host + offset][2:-2].split(" | ")
        assert cells[-4:] == tail, (offset, cells)
        lines[host + offset] = "| " + " | ".join(cells[:-4]) + " |"
    assert "- " + NO_SWAP_NOTE in lines
    lines.remove("- " + NO_SWAP_NOTE)
    notes = lines.index("## Notes")
    if not any(l.startswith("- ") for l in lines[notes:]):
        lines.insert(notes + 2, "None.")
    return "\n".join(lines)


if __name__ == "__main__":
    unittest.main()
