"""Tests for agentspace-agents (E0.03-T03-S01, card #0072; the named join, E1.09-T02-S02, card #0484).

RFC 2119 keywords; the capitals are load-bearing.

The suite drives the script as a subprocess and MUST NOT import it. The path comes from the
environment variable AGENTSPACE_AGENTS, defaulting to ../system/agentspace-agents relative to this
file. Standard library only, so it runs on the laptop and on the box alike.

Every expected figure is worked by hand from a small made-up fixture under fixtures/agents/, and
the hand calculation sits in a comment beside it. No real transcript or real record is used.
Nearest rank: value[ceil(p * N) - 1] over the sorted values. Intervals are 2 s.

The fixtures (the generator is not kept; each file is small enough to read):

division.jsonl, 9 samples at t = 0, 2, ..., 16 s after 01:00:00 -08:00 (09:00:00Z), 8 intervals
I1 = (0,2], I2 = (2,4], ..., I8 = (14,16]. One session, 1000-1, in /home/ubuntu/proj. Three
subagents under its main transcript, spans from their own files (seconds after 09:00:00Z):
    A = [3, 8]   file order 5, 3, <line with no timestamp>, 8, 6
    B = [4, 7]   starts exactly at the sample t = 4
    D = [13, 15]
Interval count n_cpu = 1 + #{start <= t[i] and end > t[i-1]}:
    I1 (0,2]    none                                         n_cpu 1
    I2 (2,4]    A (3 <= 4, 8 > 2), B (4 <= 4, 7 > 2)         n_cpu 3
    I3 (4,6]    A, B                                         n_cpu 3
    I4 (6,8]    A (8 > 6), B (7 > 6)                         n_cpu 3
    I5 (8,10]   A ends at 8 and 8 > 8 is false; none         n_cpu 1
    I6 (10,12]  none                                         n_cpu 1
    I7 (12,14]  D (13 <= 14, 15 > 12)                        n_cpu 2
    I8 (14,16]  D (13 <= 16, 15 > 14)                        n_cpu 2
Sample count n_pss = 1 + #{start <= t <= end}:
    t=0 1   t=2 1 (A starts at 3: not yet)   t=4 3 (A, B)   t=6 3 (A, B)   t=8 2 (A ends at 8: counts; B ended at 7)
    t=10 1   t=12 1   t=14 2 (D)   t=16 1 (D ended at 15)
Tools CPU cores per interval: 1.0, 3.0, 6.0, 1.5, 0.5, 2.0, 5.0, 3.0 (cumulative deltas 2, 6, 12, 3,
1, 4, 10, 6 s over 2 s). Tools PSS MiB per sample: 100, 200, 300, 400, 50, 600, 700, 800, 150.
Self CPU cores per interval: 0.1, 0.2, ..., 0.8. Self PSS MiB per sample: 10, 20, ..., 90.
Host CPU cores per interval (d_busy / d_total * 4 cpus, d_total = 8): 0.25, 0.5, ..., 2.0.
Host memory GiB per sample 1 .. 9.

stats.jsonl, 20 samples (19 intervals), one session, one main transcript, no subagents, so
per_agent equals main_alone equals the tools figures. Tools CPU cores per interval are a
permutation of 1..19, tools PSS MiB per sample a permutation of 10, 20, ..., 200.

join.jsonl, 11 samples (0 to 20 s), five sessions, against join-transcripts/, which holds the
candidates each session has to be told apart from.

tie.jsonl, 2 samples (0 and 2 s), one session, 3000-1; tie-transcripts/ holds its main transcript
(0 to 2 s) and three subagents, each [0.5, 1.5]. Tools CPU-s 10.0 then 10.84, tools PSS 1152 KiB.

hostt.jsonl, clamp.jsonl, gap.jsonl and noend.jsonl, one session each, 5000-1 in /home/ubuntu/edge,
all against edges-transcripts/: one main transcript, 0 to 60 s, no subagents, so per_agent and
main_alone are the tools figures undivided. Their series are given in each test.

subagents.jsonl, 6 samples (0 to 10 s), one session, 6000-1; subagents-transcripts/ holds its main
transcript (0 to 10 s) and two subagents, X = a0000000000000061 [1, 4] and Y = a0000000000000062
[3, 9]. The main transcript has two completion task-notifications for X and one for Y.

worktree.jsonl (E1.0-T01-S02, card #0292, issue #0282), 13 samples (0 to 120 s at 10 s) after
09:40:00 -05:00 (14:40:00Z), two sessions: 7001-1 always in /home/ubuntu/proj, and 7002-2, in
/home/ubuntu/proj until 10 s and in /home/ubuntu/proj/.claude/worktrees/lead from 20 s. The
transcripts are worktree-transcripts/: the checkout's aaaaaaaa-0282-... (-60 to 180 s, no subagents)
and the worktree's bbbbbbbb-0282-... (5 to 115 s) with nine subagents in three waves of three.

Those records are from agentspace-sample 1 or 2, so no line of theirs names a transcript and none is an
ended one. The eleven below are as agentspace-sample 3 writes them (D177 M1, M5), but where a line says
otherwise. Unless a test says so, a session's self CPU is 0.1 s and its tools CPU 2 s per 2 s (0.1 and 1.0
cores), its self PSS 10 MiB and its tools PSS 100 MiB. Times are seconds after the record's start, 01:00:00
-08:00 (09:00:00Z) on 2026-12-17; late.jsonl starts at 01:00:50.

visit.jsonl (card #0300), 7 samples (0 to 60 s at 10 s), two sessions, each naming its own transcript:
8001-1 in /home/ubuntu/proj, and 8002-2 in /home/ubuntu/proj/.claude/worktrees/lead. The checkout's
aaaaaaaa-0300-... (-30 to 90 s) also has a line in that worktree; the worktree's bbbbbbbb-0300-... (5 to
55 s) has three subagents, [10, 30], [20, 40] and [25, 35].

late.jsonl, 16 samples (0 to 30 s), two sessions in /home/ubuntu/late that name no transcript: 8101-1, live
from 0 to 8 s and ended from 10 to 24 s (8 lines), and 8102-2, live from 10 to 30 s. Transcripts:
aaaaaaaa-0298-... (0 to 8 s) with subagents A [3, 5], B [7, 12] and E [9, 11], and bbbbbbbb-0298-... (10 to
40 s) with C and D, both [11, 15]. 8101-1's figures are in the tests.

named.jsonl, 7 samples (0 to 12 s), nine sessions, in /home/ubuntu/named but for 8206-6. What each one's
lines name, in order, by the first character of the transcript's name:
    8201-1  a b b b c c a        8202-2  e d d e d e, then an ended line naming d (the sampler would name e)
    8203-3  3 3 3 3 3 0 0        8204-4  2 at all seven      8205-5  1 at all seven
    8206-6  nothing: each line's "ended" and "transcript_id" are ill-typed or left out
    8207-7  f at all seven       8208-8  a on the third line alone      8209-9  d, then e, then nothing
The transcripts in the session's cwd are f (0 to 12 s), 4 (0 to 11 s), which no line names, and 2, whose lines
have no time. Those in another cwd, /home/ubuntu/elsewhere, are a, b, c, d and e, each more than 55 minutes away
from the record, and 0 (0 to 12 s). 1 has no main file, only a subagent, [2, 6]. 3 has no file at all.

gone.jsonl, 8 samples (0 to 14 s), five sessions in /home/ubuntu/gone. What each one's lines name, in order:
    8501-1  8 8 8 8 b a a c      8502-2  8 8 8 8 7 7 7 d      8503-3  8 8 8 8 8 9 9 9
    8504-4  8 8 8 8 e f e f      8505-5  0 0 0 0 0 8 8 8
8 and 9 have no file, and 7's lines have no time. a, b, c, d, e, f and 0 are in /home/ubuntu/elsewhere, more than
an hour after the record, so no cwd or time would pick one. 1 (0 to 14 s) is in /home/ubuntu/gone, and no line
names it.

barred.jsonl, 8 samples (0 to 14 s), sixteen sessions in seven cwds, /home/ubuntu/bar1 to bar7, so no session is
matched to another cwd's transcript. Each session names the one transcript given at every line, or none; those two
in bar2 are in its worktree /home/ubuntu/bar2/.claude/worktrees/lead. Live, in seconds:
    bar1  8601-1 none 0 to 14, 8602-2 a 0 to 14, 8603-3 b 0 to 14      bar2  8604-4 c 0 to 14, 8605-5 none 0 to 14
    bar3  8606-6 none 0 to 6, 8607-7 e 8 to 14                         bar4  8608-8 f 0 to 6, 8609-9 none 8 to 14
    bar5  8610-10 none 0 to 6, 8611-11 0 6 to 14                       bar6  8612-12 1 0 to 6, 8613-13 9 6 to 14
    bar7  8614-14 2 0 to 2, 8615-15 2 10 to 14, 8616-16 none 4 to 12
The transcripts: a and b in bar1, c in bar2's worktree, e in bar3, f in bar4, 0 in bar5, 1 in bar6 and 2 in bar7,
each 0 to 14 s, and d, in bar2 itself, 1 to 13 s, which no line names. 9 has no file. a has one subagent, [4, 6], and f two,
[2, 4] and [9, 12].

shared.jsonl, 8 samples (0 to 14 s), seven sessions in /home/ubuntu/shared, three transcripts, each 0 to 14 s:
    a  8701-1 from 0 to 6 s, 8702-2 from 4 to 10 s, 8703-3 from 12 to 14 s
    b  8704-4 from 0 to 6 s, 8705-5 from 8 to 14 s
    c  8706-6 from 6 to 14 s, 8707-7 from 0 to 6 s
a has one subagent, [4, 5].

twice.jsonl, 5 samples (0 to 20 s at 5 s), seven sessions, each naming a file name that is in two folders,
-home-ubuntu-twiceA and -home-ubuntu-twiceB; their spans are in the tests. 8301-1, 8305-5 and 8307-7 are
in /home/ubuntu/twiceB, 8306-6 in its worktree /home/ubuntu/twiceB/.claude/worktrees/lead, and the other three in
/home/ubuntu/twiceC, which no transcript names.

again.jsonl, 8 samples (0 to 14 s), three sessions that name no transcript. 8401-1 is live at 0, 2 and 4 s in
/home/ubuntu/againA, ended at 6 and 8 s, and live again at 10, 12 and 14 s in /home/ubuntu/againB. 8402-2,
in againA, is live at 0 and 2 s, ended at 4, 6 and 8 s, and live at 10 and 12 s. 8403-3, in
/home/ubuntu/againC, is live throughout. Transcripts: againA's aaaaaaaa-0486-... (0 to 20 s) with one
subagent, [5, 9], againB's bbbbbbbb-0486-... (9 to 12 s) with one, [9, 9.5], and againC's cccccccc-0486-...
(0 to 14 s).

clear.jsonl, 11 samples (0 to 20 s), twelve sessions in six cwds, /home/ubuntu/clear1 to clear6. A session that
names two names the second after a /clear. Live from 0 to 20 s but where seconds are given:
    clear1  8801-1 a at 0 to 10 s, then b at 12 to 20 s      8802-2 none
    clear2  8803-3 c at 0 to 10 s, then d at 12 to 20 s      8804-4 none
    clear3  8805-5 0 at 0 s, then f at 2 to 20 s             8806-6 none, 12 to 20 s
    clear4  8807-7 1 at every line                           8808-8 none
    clear5  8809-9 2, 0 to 4 s      8810-10 2, 16 to 20 s    8811-11 none, 2 to 10 s
    clear6  8812-12 none
The transcripts, each in the cwd of those that name it but for f, which is in /home/ubuntu/elsewhere more than an
hour later: a and c (0 to 11 s), b and d (12 to 20 s), 0 and 2 (0 to 20 s), and 1 in two folders,
-home-ubuntu-clear4 (0 to 20 s) and -home-ubuntu-clear4-z (0 to 16 s). a is in -home-ubuntu-clear1-z, so the
folder's walk comes to b first. No line names e, in clear2 (2 to 6 s), or 3, in clear6, which has no main file,
only a subagent, [4, 8]. b has two subagents, [12, 20] and [14, 16], and d one, [14, 18].

whole.jsonl, 6 samples (0 to 10 s), four sessions: 8901-1 and 8902-2 in /home/ubuntu/whole1, 8903-3 and 8904-4 in
/home/ubuntu/whole2. Transcripts: b in whole1 and d in whole2, 0 to 10 s, and a and c in /home/ubuntu/elsewhere,
more than an hour after the record. 8901-1 names a's file name without its first 9 characters on five lines, and
b's on one. 8903-3 names c's in capitals on five lines, and d's on one. The other two name none.

bounds.jsonl, 21 samples (0 to 40 s), five sessions that name no transcript, 9001-1 to 9005-5, in /home/ubuntu/bound1
to bound5. Live from 0 to 20 s, but for 9003-3, 30 to 40 s, and 9005-5, live at 0, 2, 6, 8, 12 and 14 s and ended at
4 and 10 s. Transcripts: a in bound1 (19 to 29 s), b in bound2 (19.001 to 29 s), c (30 to 40 s), whose lines have no
cwd, d, e and f in bound4 (0, 1 and 1.001 to 20 s), and 0 in bound5 (0 to 14 s) with two subagents, [3, 5] and [9, 11].
"""
import datetime
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.environ.get("AGENTSPACE_AGENTS") or os.path.join(HERE, "..", "system", "agentspace-agents")
FIX = os.path.join(HERE, "fixtures", "agents")

DIVISOR_WORDS = ("the session's tool calls divided by its working agents: "
                 "its subagents running at that moment plus its main agent")


def rec(name):
    return os.path.join(FIX, name + ".jsonl")


def trans(name):
    return os.path.join(FIX, name + "-transcripts")


def run(*args):
    return subprocess.run([sys.executable, SCRIPT] + list(args), capture_output=True, text=True, timeout=60)


def summarize(name, *extra, folder=None, record=None):
    p = run(record or rec(name), folder or trans(name), "--json", *extra)
    assert p.returncode == 0, "exit %d, stderr %r" % (p.returncode, p.stderr)
    return json.loads(p.stdout)


def markdown(name, *extra):
    p = run(rec(name), trans(name), *extra)
    assert p.returncode == 0, "exit %d, stderr %r" % (p.returncode, p.stderr)
    return p.stdout


def md_notes(out):
    """Every line under ## Notes, the last section."""
    return out.split("## Notes\n\n", 1)[1].rstrip("\n").split("\n")


def parse_time(s):
    return datetime.datetime.fromisoformat(s.replace("Z", "+00:00"))


NOTES = {
    "skipped_lines": 0,
    "clamped": 0,
    "gaps": 0,
    "missing_end": False,
    "sessions_unjoined": [],
    "sessions_naming_none": [],
    "sessions_named_missing": [],
    "sessions_named_several": [],
    "sessions_barred": [],
    "transcripts_shared": [],
    "join_ties": [],
    "transcripts_unread": [],
    "transcripts_unjoined": [],
    "transcript_lines_malformed": 0,
    "transcript_lines_untimed": 0,
    "subagents_unread": [],
    "subagents_parent_missing": [],
    "subagents_resumed": [],
    "subagents_outside": 0,
    "ended_lines": 0,
}


def by_session(j):
    return dict((s["session"], s) for s in j["sessions"])


def md_table(out, heading):
    """The first table under a Markdown heading, as a list of {column header: cell}."""
    lines = out.split("\n")
    k = lines.index(heading)
    rows = []
    for line in lines[k + 1:]:
        s = line.strip()
        if s.startswith("#"):
            break
        if not s.startswith("|"):
            if rows:
                break
            continue
        cells = [c.strip() for c in s.strip("|").split("|")]
        if not all(re.fullmatch(r"-+", c) for c in cells):
            rows.append(cells)
    return [dict(zip(rows[0], r)) for r in rows[1:]]


def lowercase_starts(text):
    """Return the lines a human reads that start with a lowercase letter.

    Headings, bullets and plain lines are checked after their marker. A table is checked only in its
    header row, because a data row's first cell is a label (a folder name, a file name), which the
    capital rule leaves alone.
    """
    bad = []
    lines = text.split("\n")
    for k, line in enumerate(lines):
        s = line.strip()
        if not s:
            continue
        if s.startswith("|"):
            is_header = k + 1 < len(lines) and re.match(r"^\|[\s:|-]+\|$", lines[k + 1].strip())
            if not is_header:
                continue
            cells = [c.strip() for c in s.strip("|").split("|")]
        else:
            cells = [re.sub(r"^(#+\s+|[-*]\s+|\d+\.\s+)", "", s)]
        for c in cells:
            if c and c[0].isalpha() and c[0].islower():
                bad.append(line)
                break
    return bad


class Base(unittest.TestCase):
    def notes(self, j, **changed):
        """The notes object exactly: every key, each value the clean default unless named here."""
        want = dict(NOTES)
        for key in changed:
            self.assertIn(key, NOTES, "unknown notes key %r" % key)
        want.update(changed)
        self.assertEqual(j["notes"], want)

    def stat(self, d, peak, p95, p50, msg=""):
        self.assertIsNotNone(d, msg)
        self.assertEqual(sorted(d.keys()), ["p50", "p95", "peak"], msg)
        for key, want in (("peak", peak), ("p95", p95), ("p50", p50)):
            if want is None:
                self.assertIsNone(d[key], "%s %s" % (msg, key))
            else:
                self.assertIsNotNone(d[key], "%s %s" % (msg, key))
                self.assertAlmostEqual(d[key], want, places=6, msg="%s %s" % (msg, key))

    def pair(self, d, cpu, pss, msg=""):
        """Check a {cpu_cores, pss_mib} object against two (peak, p95, p50) tuples."""
        self.assertIsNotNone(d, msg)
        self.assertEqual(sorted(d.keys()), ["cpu_cores", "pss_mib"], msg)
        self.stat(d["cpu_cores"], *cpu, msg=msg + " cpu")
        self.stat(d["pss_mib"], *pss, msg=msg + " pss")

    def intervals(self, s, with_subagents, alone, msg=""):
        d = s["intervals"]
        self.assertEqual(sorted(d.values()), sorted([with_subagents, alone]), msg)
        names = [k for k in d if "alone" in k.lower() or "main" in k.lower()]
        if names:
            self.assertEqual(d[names[0]], alone, msg)


class Division(Base):
    """Requirement 1, 2, 3, 4, 5: the divisor, main_alone, the statistics, self and host, the span."""

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("division")
        cls.s = cls.j["sessions"][0]

    def test_run_header(self):
        r = self.j["run"]
        self.assertEqual(r["samples"], 9)
        self.assertAlmostEqual(r["interval_s"], 2.0)
        self.assertEqual(r["cpus"], 4)
        # sampler_cpu_s grows 0.02 per 2 s interval: 0.01 cores
        self.assertAlmostEqual(r["sampler_cores"], 0.01, places=6)

    def test_one_session_joined_to_its_transcript(self):
        self.assertEqual(len(self.j["sessions"]), 1)
        self.assertEqual(self.s["session"], "1000-1")
        self.assertEqual(self.s["cwd"], "/home/ubuntu/proj")
        self.assertEqual(self.s["transcript"], "11111111-aaaa-4000-8000-000000000001.jsonl")
        self.assertEqual(self.s["subagents"], 3)

    def test_per_agent_cpu_divides_by_working_agents(self):
        # Tools cores per interval over n_cpu (1, 3, 3, 3, 1, 1, 2, 2):
        #   I1 1.0/1 = 1.0, I2 3.0/3 = 1.0, I3 6.0/3 = 2.0, I4 1.5/3 = 0.5,
        #   I5 0.5/1 = 0.5, I6 2.0/1 = 2.0, I7 5.0/2 = 2.5, I8 3.0/2 = 1.5
        # sorted: 0.5 0.5 1.0 1.0 1.5 2.0 2.0 2.5 (N = 8)
        # peak 2.5; p95 = sorted[ceil(7.6) - 1] = 8th = 2.5; p50 = sorted[ceil(4) - 1] = 4th = 1.0
        self.stat(self.s["per_agent"]["cpu_cores"], 2.5, 2.5, 1.0, "per_agent cpu")

    def test_per_agent_pss_divides_by_working_agents_at_the_instant(self):
        # Tools MiB per sample over n_pss (1, 1, 3, 3, 2, 1, 1, 2, 1):
        #   t0 100/1 = 100, t2 200/1 = 200, t4 300/3 = 100, t6 400/3 = 133.333...,
        #   t8 50/2 = 25, t10 600/1 = 600, t12 700/1 = 700, t14 800/2 = 400, t16 150/1 = 150
        # sorted: 25 100 100 133.33 150 200 400 600 700 (N = 9)
        # peak 700; p95 = sorted[ceil(8.55) - 1] = 9th = 700; p50 = sorted[ceil(4.5) - 1] = 5th = 150
        self.stat(self.s["per_agent"]["pss_mib"], 700.0, 700.0, 150.0, "per_agent pss")

    def test_start_mid_interval_counts_for_cpu_not_for_the_earlier_sample(self):
        # A starts at 3, inside I2 = (2,4]. I2 divides by 3 (A and B), so its 3.0 cores become 1.0.
        # At the sample t = 2 A has not started: n_pss = 1 and 200 MiB stays 200.
        # If I2 ignored A it would divide by 2 and be 1.5; the sorted cpu values would then be
        # 0.5 0.5 1.0 1.5 1.5 2.0 2.0 2.5 with p50 = 4th = 1.5 instead of 1.0.
        self.assertAlmostEqual(self.s["per_agent"]["cpu_cores"]["p50"], 1.0, places=6)
        # If t = 2 wrongly counted A the 200 would be 100 and the sorted pss values would be
        # 25 100 100 100 133.33 150 ..., with p50 = 5th = 133.33 instead of 150.
        self.assertAlmostEqual(self.s["per_agent"]["pss_mib"]["p50"], 150.0, places=6)

    def test_end_exactly_at_a_sample_counts_there_not_in_the_next_interval(self):
        # A ends at t = 8. Sample t = 8: start 3 <= 8 <= 8, so n_pss = 2 and 500 MiB becomes 250.
        # Interval I5 = (8,10]: end 8 > 8 is false, so n_cpu = 1 and its 0.5 cores stay 0.5.
        # main_alone holds I5 undivided: cpu values {I1 1.0, I5 0.5, I6 2.0}.
        # Wrong the first way: if t = 8 did not count A, its 50 MiB would be undivided and join main_alone:
        # sorted 50 100 150 200 600 700 (N = 6), p50 = 3rd = 150 instead of 200 (checked below).
        # Wrong the second way: if I5 counted A, its interval would be n = 2 and the interval counts
        # would be 6 and 2, not 5 and 3.
        self.stat(self.s["main_alone"]["pss_mib"], 700.0, 700.0, 200.0, "main_alone pss")
        self.intervals(self.s, 5, 3)

    def test_main_alone_holds_exactly_the_n1_intervals_and_samples(self):
        # n_cpu = 1 intervals: I1, I5, I6, tools cores 1.0, 0.5, 2.0 undivided.
        # sorted 0.5 1.0 2.0 (N = 3): peak 2.0; p95 = sorted[ceil(2.85) - 1] = 3rd = 2.0;
        # p50 = sorted[ceil(1.5) - 1] = 2nd = 1.0
        self.stat(self.s["main_alone"]["cpu_cores"], 2.0, 2.0, 1.0, "main_alone cpu")
        # n_pss = 1 samples: t0 100, t2 200, t10 600, t12 700, t16 150 (note: not the same set as n_cpu = 1).
        # sorted 100 150 200 600 700 (N = 5): peak 700; p95 = 5th = 700; p50 = sorted[ceil(2.5) - 1] = 3rd = 200
        self.stat(self.s["main_alone"]["pss_mib"], 700.0, 700.0, 200.0, "main_alone pss")

    def test_interval_counts(self):
        # n_cpu >= 2: I2, I3, I4, I7, I8 = 5 intervals; n_cpu = 1: I1, I5, I6 = 3 intervals.
        self.intervals(self.s, 5, 3)

    def test_self_figures(self):
        # Self cpu: deltas 0.2 ... 1.6 s over 2 s = 0.1 ... 0.8 cores, N = 8:
        # peak 0.8; p95 = 8th = 0.8; p50 = 4th = 0.4
        self.stat(self.s["self"]["cpu_cores"], 0.8, 0.8, 0.4, "self cpu")
        # Self pss: 10, 20, ..., 90 MiB, N = 9: peak 90; p95 = 9th = 90; p50 = 5th = 50
        self.stat(self.s["self"]["pss_mib"], 90.0, 90.0, 50.0, "self pss")

    def test_host_figures(self):
        # Host cpu: d_busy 0.5, 1.0, ..., 4.0 over d_total 8.0 on 4 cpus = 0.25 ... 2.0 cores, N = 8:
        # peak 2.0; p95 = 8th = 2.0; p50 = 4th = 1.0
        self.stat(self.j["host"]["cpu_cores"], 2.0, 2.0, 1.0, "host cpu")
        # Host memory: 1 ... 9 GiB, N = 9: peak 9; p95 = 9th = 9; p50 = 5th = 5
        self.stat(self.j["host"]["mem_gib"], 9.0, 9.0, 5.0, "host mem")
        self.assertEqual(self.j["host"]["sessions_peak"], 1)

    def test_subagents_peak_and_when(self):
        # A [3,8] and B [4,7] overlap from 4 to 7: 2 at once, first reached at B's start t = 4 s,
        # 09:00:04Z. D [13,15] never overlaps another: 1. So the peak is 2.
        self.assertEqual(self.j["host"]["subagents_peak"], 2)
        self.assertEqual(parse_time(self.j["host"]["subagents_peak_at"]),
                         datetime.datetime(2026, 11, 18, 9, 0, 4, tzinfo=datetime.timezone.utc))
        self.assertEqual(self.s["subagents_peak"], 2)

    def test_span_is_min_and_max_timestamp_of_the_subagent_file(self):
        # A's lines are, in order, 5, 3, (no timestamp), 8, 6. First and last line would give [5, 6];
        # min and max give [3, 8]. The division numbers above only hold for [3, 8]: with [5, 6],
        # I2 would not divide by 3 and its 3.0 cores would stay 3.0 and be the peak instead of 2.5.
        self.assertAlmostEqual(self.s["per_agent"]["cpu_cores"]["peak"], 2.5, places=6)
        # The A line with no timestamp is passed over for time and counted in the notes (1 line); it is
        # valid JSON, so it is not malformed. Nothing else is noted: the record is clean and has its end line.
        self.notes(self.j, transcript_lines_untimed=1, sessions_naming_none=["1000-1"])


class Statistics(Base):
    """Requirement 3: nearest rank, never interpolation."""

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("stats")
        cls.s = cls.j["sessions"][0]

    def test_nearest_rank_cpu(self):
        # Tools cores are a permutation of 1..19, N = 19, no subagent: per_agent = main_alone = the values.
        # peak 19; p95 = sorted[ceil(18.05) - 1] = 19th = 19 (linear interpolation would give 18.1);
        # p50 = sorted[ceil(9.5) - 1] = 10th = 10
        for key in ("per_agent", "main_alone"):
            self.stat(self.s[key]["cpu_cores"], 19.0, 19.0, 10.0, key + " cpu")

    def test_nearest_rank_pss(self):
        # Tools MiB are 10, 20, ..., 200 in some order, N = 20, no subagent.
        # peak 200; p95 = sorted[ceil(19) - 1] = 19th = 190 (interpolation would give 190.5);
        # p50 = sorted[ceil(10) - 1] = 10th = 100 (interpolation would give 105)
        for key in ("per_agent", "main_alone"):
            self.stat(self.s[key]["pss_mib"], 200.0, 190.0, 100.0, key + " pss")

    def test_no_subagents(self):
        self.assertEqual(self.s["subagents"], 0)
        self.assertEqual(self.s["subagents_peak"], 0)
        self.assertEqual(self.j["host"]["subagents_peak"], 0)
        self.intervals(self.s, 0, 19)

    def test_clean_notes(self):
        # A clean record with its end line, one transcript, every line timed: nothing is noted but that
        # the record, from before agentspace-sample 3, names no transcript.
        self.notes(self.j, sessions_naming_none=["2000-1"])


class Join(Base):
    """Requirement 6: overlap plus the same checkout root, and the tie rules."""

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("join")
        cls.by = dict((s["session"], s) for s in cls.j["sessions"])

    def test_sessions_in_order_of_first_appearance(self):
        self.assertEqual([s["session"] for s in self.j["sessions"]],
                         ["1001-1", "1002-2", "1003-3", "1004-4", "1005-5"])

    def test_worktree_cwd_joins_its_checkouts_transcript(self):
        # 1001-1 starts in /home/ubuntu/projA/.claude/worktrees/w1; cut at /.claude/worktrees/ its root is
        # /home/ubuntu/projA, the root of transcript aaaaaaaa-1111-... (0 to 30 s, overlap 20 s).
        # The projB transcript spans the same time but has another root, so it is not a candidate.
        s = self.by["1001-1"]
        self.assertTrue(s["cwd"].endswith("/.claude/worktrees/w1"), s["cwd"])
        self.assertEqual(s["transcript"], "aaaaaaaa-1111-4000-8000-00000000000a.jsonl")

    def test_only_the_joined_transcripts_subagents_count(self):
        # Its one subagent runs [5, 11]. Intervals (4,6], (6,8], (8,10], (10,12] have n_cpu = 2: 4 of 10.
        # Samples t = 6, 8, 10 have n_pss = 2: 3 of 11. The orphan subagent under projO is not counted.
        s = self.by["1001-1"]
        self.assertEqual(s["subagents"], 1)
        self.assertEqual(s["subagents_peak"], 1)
        self.intervals(s, 4, 6)
        # per_agent cpu: four intervals at 1.0/2 = 0.5, six at 1.0: peak 1.0; p95 = sorted[ceil(9.5) - 1] =
        # 10th = 1.0; p50 = sorted[ceil(5) - 1] = 5th = 1.0 (sorted: 0.5 0.5 0.5 0.5 1.0 ...).
        # per_agent pss: three samples at 100/2 = 50, eight at 100: peak 100, p95 = 11th = 100,
        # p50 = sorted[ceil(5.5) - 1] = 6th = 100.
        self.pair(s["per_agent"], (1.0, 1.0, 1.0), (100.0, 100.0, 100.0), "1001-1 per_agent")
        # main_alone: six intervals at 1.0, eight samples at 100 MiB.
        self.pair(s["main_alone"], (1.0, 1.0, 1.0), (100.0, 100.0, 100.0), "1001-1 main_alone")

    def test_host_subagents_peak_counts_joined_sessions_only(self):
        self.assertEqual(self.j["host"]["subagents_peak"], 1)
        # SA [5, 11] is the only joined subagent. It starts at 5 s, between the samples at 4 and 6 s; the
        # peak is read at a sample (spec section 6: "the first sampled instant"), so the first time it is
        # seen is the sample at 6 s, 09:00:06Z. (In Division the start falls on a sample, so both readings agree.)
        self.assertEqual(parse_time(self.j["host"]["subagents_peak_at"]),
                         datetime.datetime(2026, 11, 18, 9, 0, 6, tzinfo=datetime.timezone.utc))
        self.assertEqual(self.j["host"]["sessions_peak"], 5)

    def test_no_candidate_is_unjoined_but_keeps_its_self_figures(self):
        # 1002-2 is in /home/ubuntu/projC. One projC transcript is 600 to 610 s (no overlap), the other
        # 19.5 to 40 s (overlap with 0 to 20 s is 0.5 s, under the 1 s minimum).
        s = self.by["1002-2"]
        self.assertIsNone(s["transcript"])
        self.assertIsNone(s["per_agent"])
        self.assertIsNone(s["main_alone"])
        # Self cpu 0.2 s per 2 s = 0.1 cores in all 10 intervals; self pss 10 MiB in all 11 samples.
        self.pair(s["self"], (0.1, 0.1, 0.1), (10.0, 10.0, 10.0), "1002-2 self")
        # Not pinned whether an unjoined session counts 0 or null subagents: either is accepted.
        self.assertIn(s["subagents"], (0, None))
        self.assertIn(s["subagents_peak"], (0, None))
        self.assertEqual(self.j["notes"]["sessions_unjoined"], ["1002-2"])

    def test_tie_broken_by_smaller_file_name(self):
        # 1003-3: two projT transcripts, both 0 to 20 s, the same root. Overlap 20 s each, one matching
        # root each: the smaller file name, aaaaaaaa-..., wins.
        s = self.by["1003-3"]
        self.assertEqual(s["transcript"], "aaaaaaaa-2222-4000-8000-0000000000a1.jsonl")
        self.assertIn({"session": "1003-3", "transcript": "aaaaaaaa-2222-4000-8000-0000000000a1.jsonl",
                       "tied_with": ["bbbbbbbb-2222-4000-8000-0000000000b2.jsonl"], "decided_by": "name"},
                      self.j["notes"]["join_ties"])

    def test_tie_broken_by_more_matching_roots(self):
        # 1004-4 is in projU, then projV. Two transcripts, 0 to 20 s each: aaaaaaaa-3333 has only projU
        # (1 matching root), bbbbbbbb-3333 has projU and projV (2). More roots beats the smaller name.
        s = self.by["1004-4"]
        self.assertEqual(s["transcript"], "bbbbbbbb-3333-4000-8000-0000000000b3.jsonl")

    def test_most_overlap_wins_over_the_file_name(self):
        # 1005-5: zzzzzzzz-4444 is 0 to 20 s (overlap 20 s), aaaaaaaa-4444 is 10 to 40 s (overlap 10 s).
        # Not a tie (10 s apart): the larger overlap wins, although its name sorts later.
        s = self.by["1005-5"]
        self.assertEqual(s["transcript"], "zzzzzzzz-4444-4000-8000-0000000000e4.jsonl")

    def test_joined_sessions_without_subagents_have_per_agent_equal_tools(self):
        # Tools: 2.0 s over 2 s = 1.0 core in all 10 intervals, 100 MiB in all 11 samples; n = 1 throughout.
        for sid in ("1003-3", "1004-4", "1005-5"):
            s = self.by[sid]
            self.pair(s["per_agent"], (1.0, 1.0, 1.0), (100.0, 100.0, 100.0), sid + " per_agent")
            self.pair(s["main_alone"], (1.0, 1.0, 1.0), (100.0, 100.0, 100.0), sid + " main_alone")
            self.pair(s["self"], (0.1, 0.1, 0.1), (10.0, 10.0, 10.0), sid + " self")
            self.intervals(s, 0, 10, sid)

    def test_orphan_subagent_is_noted(self):
        # projO holds a subagent file whose parent main transcript does not exist. It is named after its
        # lines' sessionId, 99999999-..., and stands as a transcript of its own, which no session joins.
        self.assertEqual(self.j["notes"]["subagents_parent_missing"],
                         ["99999999-9999-4000-8000-000000000009.jsonl/agent-a000000000000orph.jsonl"])

    def test_notes_exactly(self):
        # 1002-2 has no candidate. 1003-3 is a tie of overlap and roots broken by the name; 1004-4 a tie of
        # overlap broken by roots. 1005-5's two candidates are 10 s apart: no tie. Joined: aaaaaaaa-1111
        # (1001-1), aaaaaaaa-2222 (1003-3), bbbbbbbb-3333 (1004-4), zzzzzzzz-4444 (1005-5). The other seven
        # of the eleven transcripts (ten files and the orphan's stand-in) are joined to no session.
        self.notes(
            self.j,
            sessions_unjoined=["1002-2"],
            sessions_naming_none=["1001-1", "1002-2", "1003-3", "1004-4", "1005-5"],
            join_ties=[
                {"session": "1003-3", "transcript": "aaaaaaaa-2222-4000-8000-0000000000a1.jsonl",
                 "tied_with": ["bbbbbbbb-2222-4000-8000-0000000000b2.jsonl"], "decided_by": "name"},
                {"session": "1004-4", "transcript": "bbbbbbbb-3333-4000-8000-0000000000b3.jsonl",
                 "tied_with": ["aaaaaaaa-3333-4000-8000-0000000000a3.jsonl"], "decided_by": "roots"},
            ],
            transcripts_unjoined=[
                "99999999-9999-4000-8000-000000000009.jsonl",
                "aaaaaaaa-3333-4000-8000-0000000000a3.jsonl",
                "aaaaaaaa-4444-4000-8000-0000000000a4.jsonl",
                "bbbbbbbb-1111-4000-8000-00000000000b.jsonl",
                "bbbbbbbb-2222-4000-8000-0000000000b2.jsonl",
                "cccccccc-1111-4000-8000-00000000000c.jsonl",
                "cccccccc-2222-4000-8000-00000000000d.jsonl",
            ],
            subagents_parent_missing=["99999999-9999-4000-8000-000000000009.jsonl/agent-a000000000000orph.jsonl"],
        )


class JoinWorktree(Base):
    """Issue #0282: a worktree session joins its own transcript, which holds its subagents.

    7002-2 changes cwd from the checkout to the worktree at 20 s. Two transcripts share its checkout
    root: the checkout's aaaaaaaa-0282-... (-60 to 180 s, overlap 120 s, sorts first) and the worktree's
    bbbbbbbb-0282-... (5 to 115 s, overlap 110 s). Compared by checkout root alone they tie, and overlap
    alone picks the checkout's. The worktree transcript is the one that shares the session's
    worktree (/.claude/worktrees/lead), and it MUST win.

    Subagent spans in seconds after 14:40:00Z, three waves of three, never four at once:
        1 [20,35]  2 [22,38]  3 [25,40]   4 [45,55]  5 [47,58]  6 [50,65]   7 [70,85]  8 [72,88]  9 [75,95]
    Samples are at s = 0, 10, ..., 120, and the 12 intervals are (0,10], (10,20], ..., (110,120].
    """

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("worktree")
        cls.by = dict((s["session"], s) for s in cls.j["sessions"])

    def test_the_checkout_session_joins_the_checkout_transcript(self):
        # 7001-1 stays in /home/ubuntu/proj, which no worktree of the session's names.
        self.assertEqual(self.by["7001-1"]["transcript"], "aaaaaaaa-0282-4000-8000-000000000001.jsonl")

    def test_the_checkout_session_has_no_subagents(self):
        self.assertEqual(self.by["7001-1"]["subagents"], 0)

    def test_the_worktree_session_joins_the_worktree_transcript(self):
        # Its cwd is the checkout's at first and the worktree's from 20 s, so it names one worktree.
        self.assertEqual(self.by["7002-2"]["transcript"], "bbbbbbbb-0282-4000-8000-000000000002.jsonl")

    def test_the_worktree_session_counts_its_nine_subagents(self):
        self.assertEqual(self.by["7002-2"]["subagents"], 9)

    def test_the_worktree_session_subagents_peak_is_three(self):
        # The waves [20,40], [45,65] and [70,95] each hold three at once and never overlap one another.
        self.assertEqual(self.by["7002-2"]["subagents_peak"], 3)

    def test_host_subagents_peak_is_three(self):
        self.assertEqual(self.j["host"]["subagents_peak"], 3)

    def test_host_subagents_peak_is_first_seen_at_the_30_s_sample(self):
        # Subagent 3 starts at 25 s and makes the first three at once. The peak is read at a sample, so the
        # first time it is seen is s = 30, 14:40:30Z (09:40:30 -05:00 in the record).
        self.assertIsNotNone(self.j["host"]["subagents_peak_at"])
        self.assertEqual(parse_time(self.j["host"]["subagents_peak_at"]),
                         datetime.datetime(2026, 11, 29, 14, 40, 30, tzinfo=datetime.timezone.utc))

    def test_the_worktree_session_interval_counts(self):
        # n_cpu = 1 + #{start <= end of the interval and end > start of the interval}, per interval:
        #   (0,10] 1   (10,20] 2   (20,30] 4   (30,40] 4   (40,50] 4   (50,60] 4
        #   (60,70] 3  (70,80] 4   (80,90] 4   (90,100] 2  (100,110] 1 (110,120] 1
        # Nine intervals have n_cpu >= 2 and three have the main agent alone.
        self.intervals(self.by["7002-2"], 9, 3)

    def test_the_worktree_session_per_agent_cpu(self):
        # Tools cores are 10 s of CPU per 10 s = 1.0 in all 12 intervals, divided by 1, 2, 4, 4, 4, 4, 3, 4,
        # 4, 2, 1, 1: 1.0, 0.5, 0.25 x4, 0.333, 0.25 x2, 0.5, 1.0, 1.0.
        # sorted: 0.25 x6, 0.333, 0.5 x2, 1.0 x3 (N = 12): peak 1.0;
        # p95 = sorted[ceil(11.4) - 1] = 12th = 1.0; p50 = sorted[ceil(6) - 1] = 6th = 0.25
        self.stat(self.by["7002-2"]["per_agent"]["cpu_cores"], 1.0, 1.0, 0.25, "7002-2 per_agent cpu")

    def test_the_worktree_session_per_agent_pss(self):
        # Tools PSS is 100 MiB at all 13 samples. n_pss = 1 + #{start <= t <= end}, at s = 0, 10, ..., 120:
        #   1, 1, 2, 4, 2, 4, 2, 2, 4, 2, 1, 1, 1, so the figures are 100, 100, 50, 25, 50, 25, 50, 50, 25,
        #   50, 100, 100, 100. sorted: 25 x3, 50 x5, 100 x5 (N = 13): peak 100;
        #   p95 = sorted[ceil(12.35) - 1] = 13th = 100; p50 = sorted[ceil(6.5) - 1] = 7th = 50
        self.stat(self.by["7002-2"]["per_agent"]["pss_mib"], 100.0, 100.0, 50.0, "7002-2 per_agent pss")

    def test_notes_are_clean(self):
        # Both transcripts are joined, so nothing is unjoined, and no tie is left to break.
        self.notes(self.j, sessions_naming_none=["7001-1", "7002-2"])


class Tie(Base):
    """Markdown rounds a decimal tie up, judged on the decimal, not on the float's binary form."""

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("tie")
        cls.row = md_table(markdown("tie"), "### Per working agent")[0]

    def test_a_tie_stored_just_below_rounds_up(self):
        # Interval (0,2]: all three subagents run ([0.5, 1.5]: 0.5 <= 2 and 1.5 > 0), so n_cpu = 4.
        # Tools (10.84 - 10.0) CPU-s / 2 s / 4 = 0.84 / 8 = 0.105 cores, an exact tie at 2 places, the real
        # turn's per-agent peak in miniature. The float holds 0.10499999999999998, just below it, so
        # "%.2f" prints 0.10; half up on the decimal prints 0.11.
        value = self.j["sessions"][0]["per_agent"]["cpu_cores"]["peak"]
        self.assertAlmostEqual(value, 0.105, places=9)
        self.assertLess(value, 0.105)
        self.assertEqual("%.2f" % value, "0.10")
        self.assertEqual(self.row["CPU cores peak"], "0.11")
        self.assertEqual(self.row["CPU cores p95"], "0.11")
        self.assertEqual(self.row["CPU cores p50"], "0.11")

    def test_an_exact_binary_tie_rounds_up_not_to_even(self):
        # No subagent runs at t = 0 or 2 (they run [0.5, 1.5]), so n_pss = 1: 1152 KiB / 1024 = 1.125 MiB,
        # held exactly by a float. "%.2f" rounds that tie to even, 1.12; half up is 1.13.
        value = self.j["sessions"][0]["per_agent"]["pss_mib"]["peak"]
        self.assertEqual(value, 1.125)
        self.assertEqual("%.2f" % value, "1.12")
        self.assertEqual(self.row["PSS MiB peak"], "1.13")

    def test_json_keeps_the_raw_float(self):
        self.assertEqual(self.j["sessions"][0]["per_agent"]["cpu_cores"]["peak"], (10.84 - 10.0) / 2 / 4)


class Edges(Base):
    """The record's edge cases, each against edges-transcripts/ (one main transcript, no subagents)."""

    def edge(self, name):
        return summarize(name, folder=trans("edges"), record=rec(name))

    def test_session_rows_are_timed_by_their_host_line(self):
        # hostt: host lines at t = 0, 2, 4, 6 s; the session's lines say 0, 2, 5, 6 (the third is 1 s
        # after its host line). Tools CPU-s 100, 102, 104, 106; self CPU-s 10.0, 10.2, 10.4, 10.6.
        # By the host lines: three 2 s intervals, tools 1.0, 1.0, 1.0 cores, self 0.1, 0.1, 0.1.
        # By the session's own t the intervals would be 2, 3 and 1 s: tools 1.0, 0.667, 2.0 (peak 2.0,
        # p50 1.0) and self 0.1, 0.067, 0.2 (peak 0.2).
        j = self.edge("hostt")
        s = j["sessions"][0]
        self.assertEqual(s["transcript"], "55555555-aaaa-4000-8000-000000000005.jsonl")
        self.stat(s["per_agent"]["cpu_cores"], 1.0, 1.0, 1.0, "per_agent cpu")
        self.stat(s["main_alone"]["cpu_cores"], 1.0, 1.0, 1.0, "main_alone cpu")
        self.stat(s["self"]["cpu_cores"], 0.1, 0.1, 0.1, "self cpu")
        self.intervals(s, 0, 3)
        self.notes(j, sessions_naming_none=["5000-1"])

    def test_a_falling_counter_is_clamped_to_0_and_counted(self):
        # clamp: samples at 0, 2, 4 s; tools CPU-s 100, 99, 101. Interval 1 falls by 1: clamped to 0 cores,
        # and counted. Interval 2: 2 CPU-s / 2 s = 1.0. Sorted 0.0 1.0 (N = 2): peak 1.0; p95 =
        # sorted[ceil(1.9) - 1] = 2nd = 1.0; p50 = sorted[ceil(1.0) - 1] = 1st = 0.0. Unclamped, interval 1
        # would be -1 / 2 = -0.5 and p50 -0.5. Every other counter rises, so the count is exactly 1.
        j = self.edge("clamp")
        s = j["sessions"][0]
        self.stat(s["per_agent"]["cpu_cores"], 1.0, 1.0, 0.0, "per_agent cpu")
        self.stat(s["main_alone"]["cpu_cores"], 1.0, 1.0, 0.0, "main_alone cpu")
        self.intervals(s, 0, 2)
        self.notes(j, clamped=1, sessions_naming_none=["5000-1"])

    def test_an_interval_longer_than_three_is_skipped_and_counted(self):
        # gap: samples at 0, 2, 4, 10, 18, 20 s: intervals 2, 2, 6, 8, 2 s. The limit is 3 * 2 = 6 s: the
        # 6 s interval is not longer, so it is kept; the 8 s one is a gap, skipped once for the host and
        # once for the session: gaps = 2. Tools CPU-s 100, 102, 104, 116, 156, 158: kept intervals
        # 2/2 = 1.0, 2/2 = 1.0, 12/6 = 2.0, 2/2 = 1.0, sorted 1.0 1.0 1.0 2.0 (N = 4): peak 2.0; p95 =
        # sorted[ceil(3.8) - 1] = 4th = 2.0; p50 = sorted[ceil(2) - 1] = 2nd = 1.0. The gap's 40/8 = 5.0
        # would be the peak if kept; the 6 s interval's 2.0 would be lost if 6 s counted as a gap.
        j = self.edge("gap")
        s = j["sessions"][0]
        self.stat(s["per_agent"]["cpu_cores"], 2.0, 2.0, 1.0, "per_agent cpu")
        self.stat(s["main_alone"]["cpu_cores"], 2.0, 2.0, 1.0, "main_alone cpu")
        self.intervals(s, 0, 4)
        self.notes(j, gaps=2, sessions_naming_none=["5000-1"])

    def test_a_missing_end_line_is_noted(self):
        # noend: two samples and no end line. The figures are still read: tools 2 CPU-s / 2 s = 1.0.
        j = self.edge("noend")
        self.stat(j["sessions"][0]["per_agent"]["cpu_cores"], 1.0, 1.0, 1.0, "per_agent cpu")
        self.notes(j, missing_end=True, sessions_naming_none=["5000-1"])
        p = run(rec("noend"), trans("edges"))
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("- No end line: the record was summarized up to its last complete line.", p.stdout)


class Subagents(Base):
    """The subagent peak's closed end, and the resumed note."""

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("subagents")
        cls.s = cls.j["sessions"][0]

    def test_a_span_ending_exactly_on_a_sample_counts_at_it(self):
        # X [1, 4], Y [3, 9]; samples at 0, 2, ..., 10 s. Running at each, start <= t <= end:
        #   t=0 none 0   t=2 X 1   t=4 X (4 <= 4) and Y 2   t=6 Y 1   t=8 Y 1   t=10 none 0
        # The peak is 2, first at t = 4 s, 09:00:04Z, only because X's end at 4 counts there. With an
        # open end (t < end) t = 4 would hold Y alone and the peak would be 1, first at t = 2 s.
        self.assertEqual(self.j["host"]["subagents_peak"], 2)
        self.assertEqual(parse_time(self.j["host"]["subagents_peak_at"]),
                         datetime.datetime(2026, 11, 18, 9, 0, 4, tzinfo=datetime.timezone.utc))
        self.assertEqual(self.s["subagents"], 2)
        self.assertEqual(self.s["subagents_peak"], 2)
        # PSS: tools 100 MiB over n_pss 1, 2, 3, 2, 2, 1 = 100, 50, 33.33, 50, 50, 100; sorted
        # 33.33 50 50 50 100 100 (N = 6): peak 100; p95 = sorted[ceil(5.7) - 1] = 6th = 100;
        # p50 = sorted[ceil(3) - 1] = 3rd = 50.
        self.stat(self.s["per_agent"]["pss_mib"], 100.0, 100.0, 50.0, "per_agent pss")

    def test_two_completion_notices_for_one_task_note_it_resumed(self):
        # X has two completion task-notifications in the main transcript (at 2.005 and 4.005 s), Y one.
        # So X alone is noted, named <main transcript>/<its file>. Its span is not split: still [1, 4].
        self.notes(self.j, sessions_naming_none=["6000-1"], subagents_resumed=[
            "66666666-aaaa-4000-8000-000000000006.jsonl/agent-a0000000000000061.jsonl"])
        p = run(rec("subagents"), trans("subagents"))
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("Resumed, with more than one completion notice", p.stdout)


class NamedVisit(Base):
    """Card #0300: a checkout session whose transcript also visited the other session's worktree.

    Both transcripts share 8002-2's worktree, and the checkout's overlaps it by 60 s against the
    worktree's own 50 s, so cwd and time alone join 8002-2 to the checkout's. The record names its own.
    """

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("visit")
        cls.by = dict((s["session"], s) for s in cls.j["sessions"])

    def test_the_worktree_session_joins_the_transcript_its_lines_name(self):
        self.assertEqual(self.by["8002-2"]["transcript"], "bbbbbbbb-0300-4000-8000-000000000002.jsonl")

    def test_the_checkout_session_joins_the_transcript_its_lines_name(self):
        self.assertEqual(self.by["8001-1"]["transcript"], "aaaaaaaa-0300-4000-8000-000000000001.jsonl")
        self.assertEqual(self.by["8001-1"]["subagents"], 0)

    def test_the_worktree_session_keeps_its_subagents(self):
        # [10, 30], [20, 40] and [25, 35]. Running at s = 0, 10, ..., 60: 0, 1, 2, 3, 1, 0, 0, so the peak is 3
        # at 30 s, 09:00:30Z. Over (0,10], ..., (50,60]: 1, 2, 3, 2, 0, 0, so four intervals have one, two none.
        s = self.by["8002-2"]
        self.assertEqual(s["subagents"], 3)
        self.assertEqual(s["subagents_peak"], 3)
        self.intervals(s, 4, 2)
        self.assertEqual(self.j["host"]["subagents_peak"], 3)
        self.assertEqual(parse_time(self.j["host"]["subagents_peak_at"]),
                         datetime.datetime(2026, 12, 17, 9, 0, 30, tzinfo=datetime.timezone.utc))

    def test_nothing_is_noted(self):
        # Every session joined the one transcript its lines name, and none ended: "None." is true here.
        self.notes(self.j)
        self.assertEqual(md_notes(markdown("visit")), ["None."])


class EndedSession(Base):
    """D177 M8: a session's join and its figures come from its live lines alone.

    8101-1's live lines, 0 to 8 s: tools CPU-s 100, 104, 112, 114, 126 (2, 4, 1, 6 cores), tools PSS 100, 200,
    300, 400, 500 MiB, self CPU-s 10, 10.2, 10.6, 11.2, 12 (0.1 to 0.4 cores), self PSS 10 to 50 MiB. Its ended
    lines, 10 to 24 s: tools 20 CPU-s more each (10 cores) and 900 MiB, self CPU still 12 and self PSS 0.
    """

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("late")
        cls.by = dict((s["session"], s) for s in cls.j["sessions"])
        cls.s = cls.by["8101-1"]

    def test_it_joins_its_own_transcript_not_the_one_that_overlaps_its_ended_lines(self):
        # Live, 0 to 8 s: its own overlaps by 8 s, and the later session's, from 10 s, not at all. With the ended
        # lines, 0 to 24 s, its own would still overlap by 8 s and the later one by 14 s.
        self.assertEqual(self.s["transcript"], "aaaaaaaa-0298-4000-8000-000000000001.jsonl")
        self.assertEqual(self.by["8102-2"]["transcript"], "bbbbbbbb-0298-4000-8000-000000000002.jsonl")

    def test_only_subagents_of_its_live_span_count(self):
        # A [3, 5] and B [7, 12] overlap 0 to 8 s; E [9, 11] does not, and is noted as outside. Running at 0, 2,
        # ..., 8 s: none, none, A, none, B, so the peak is 1. At the ended line of 10 s B and E both run.
        self.assertEqual(self.s["subagents"], 2)
        self.assertEqual(self.s["subagents_peak"], 1)
        self.assertEqual(self.j["notes"]["subagents_outside"], 1)

    def test_per_agent(self):
        # n_cpu over (0,2] 1, (2,4] A 2, (4,6] A (5 > 4) 2, (6,8] B 2: 2/1, 4/2, 1/2, 6/2 = 2, 2, 0.5, 3 cores.
        # sorted 0.5 2 2 3 (N = 4): peak 3; p95 = sorted[ceil(3.8) - 1] = 4th = 3; p50 = 2nd = 2.
        # n_pss at 0, 2, 4, 6, 8 s: 1, 1, 2, 1, 2: 100, 200, 150, 400, 250 MiB. sorted 100 150 200 250 400 (N = 5):
        # peak 400; p95 = 5th = 400; p50 = 3rd = 200. The ended lines would add 10/3 cores and 900 MiB.
        self.pair(self.s["per_agent"], (3.0, 3.0, 2.0), (400.0, 400.0, 200.0), "per_agent")

    def test_main_alone(self):
        # The interval (0,2], 2 cores, and the samples at 0, 2 and 6 s: 100, 200, 400 MiB. On the ended lines after
        # 12 s the main agent would be alone too, at 10 cores and 900 MiB.
        self.pair(self.s["main_alone"], (2.0, 2.0, 2.0), (400.0, 400.0, 200.0), "main_alone")
        self.intervals(self.s, 3, 1)

    def test_self(self):
        # 0.1 0.2 0.3 0.4 cores (N = 4): p50 = 2nd = 0.2. 10 to 50 MiB (N = 5): p50 = 3rd = 30. Eight ended lines
        # at 0 cores and 0 MiB would make both 0.
        self.pair(self.s["self"], (0.4, 0.4, 0.2), (50.0, 50.0, 30.0), "self")

    def test_host_counts_live_sessions_and_their_subagents(self):
        # 8101-1 is live from 0 to 8 s and 8102-2 from 10 s on: never two at once, though both have a line from 10 to
        # 24 s. C and D [11, 15] run at 12 s, 09:01:02Z; B [7, 12] does too, but its session has ended.
        self.assertEqual(self.j["host"]["sessions_peak"], 1)
        self.assertEqual(self.j["host"]["subagents_peak"], 2)
        self.assertEqual(parse_time(self.j["host"]["subagents_peak_at"]),
                         datetime.datetime(2026, 12, 17, 9, 1, 2, tzinfo=datetime.timezone.utc))

    def test_host_figures_count_every_sample(self):
        # cpu_busy_s rises 1 a second and cpu_total_s 4, on 4 cpus: 1 core in each of the 15 intervals.
        self.assertEqual(self.j["run"]["samples"], 16)
        self.stat(self.j["host"]["cpu_cores"], 1.0, 1.0, 1.0, "host cpu")

    def test_seen_is_when_it_was_live(self):
        # 01:00:50 to 01:00:58 live; its last ended line is at 01:01:14.
        rows = md_table(markdown("late"), "## Sessions")
        self.assertEqual([r["Seen"] for r in rows], ["1:00am to 1:00am", "1:01am to 1:01am"])

    def test_notes_exactly(self):
        self.notes(self.j, sessions_naming_none=["8101-1", "8102-2"], subagents_outside=1, ended_lines=8)
        self.assertEqual(md_notes(markdown("late")), [
            "- Named no transcript in the record, so looked for by working directory and time: 8101-1, "
            "8102-2.",
            "- Left out 1 subagent of a joined transcript that ran outside its session's samples.",
            "- Left out 8 ended session lines: no agent of a session works after it ends.",
        ])


class NamedJoin(Base):
    """Which transcript a session's lines name, and what happens when it is not in the folder."""

    @staticmethod
    def t(first):
        return first * 8 + "-0484-4000-8000-000000000001.jsonl"

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("named")
        cls.by = dict((s["session"], s) for s in cls.j["sessions"])

    def test_the_one_most_lines_name_is_joined(self):
        # 8201-1 names a, b, b, b, c, c, a: b, neither the first nor the last named. It is two hours before the
        # record and in another cwd, which a named transcript is never judged by; f would win by cwd and time.
        self.assertEqual(self.by["8201-1"]["transcript"], self.t("b"))

    def test_on_an_equal_count_the_one_named_latest_is_joined(self):
        # 8202-2's live lines name e, d, d, e, d, e: three each, and e is the last named, though d first came after
        # e did. Its ended line names d, which would make d the one most lines name if ended lines counted.
        self.assertEqual(self.by["8202-2"]["transcript"], self.t("e"))
        # 8209-9 names d once, then e once: e is the last named and not the first.
        self.assertEqual(self.by["8209-9"]["transcript"], self.t("e"))

    def test_the_next_one_named_is_joined_when_the_first_is_missing(self):
        # 8203-3 names 3 five times, which has no file, and 0 twice, which is in the folder, in another cwd. Cwd and
        # time would pick 4.
        self.assertEqual(self.by["8203-3"]["transcript"], self.t("0"))

    def test_one_with_no_time_falls_to_cwd_and_time(self):
        # 8204-4 names 2 alone. f overlaps it by 12 s, and 8207-7, live at the same time, names f. 4 is left, by
        # 11 s.
        self.assertEqual(self.by["8207-7"]["transcript"], self.t("f"))
        self.assertEqual(self.by["8204-4"]["transcript"], self.t("4"))

    def test_an_unreadable_one_falls_to_cwd_and_time(self):
        # The same record and transcripts, with 2 a link to nothing, which the folder lists and nobody can open.
        with tempfile.TemporaryDirectory() as d:
            folder = os.path.join(d, "transcripts")
            shutil.copytree(trans("named"), folder)
            path = os.path.join(folder, "-home-ubuntu-named", self.t("2"))
            os.remove(path)
            try:
                os.symlink(os.path.join(d, "nothing"), path)
            except (OSError, NotImplementedError) as err:
                self.skipTest("This system makes no symbolic link: %s" % type(err).__name__)
            j = summarize("named", folder=folder)
        by = dict((s["session"], s) for s in j["sessions"])
        self.assertEqual(by["8204-4"]["transcript"], self.t("4"))
        self.assertEqual(j["notes"]["transcripts_unread"], [self.t("2")])
        self.assertIn({"session": "8204-4", "missing": [self.t("2")], "transcript": None},
                      j["notes"]["sessions_named_missing"])

    def test_the_stand_in_for_a_missing_main_file_is_in_the_folder(self):
        # 1 has no main file, but its subagent [2, 6] does. Running at 2, 4 and 6 s; over (0,2], (2,4], (4,6].
        s = self.by["8205-5"]
        self.assertEqual(s["transcript"], self.t("1"))
        self.assertEqual(s["subagents"], 1)
        self.assertEqual(s["subagents_peak"], 1)
        self.intervals(s, 3, 3)
        rows = dict((r["Session"], r) for r in md_table(markdown("named"), "## Sessions"))
        self.assertEqual(rows["named 8205-5"]["Transcript"], self.t("1") + " (missing; its subagents only)")

    def test_ill_typed_members_are_read_as_absent(self):
        # 8206-6's "ended": "true", 1, false, null, {} and "" are not JSON true, so all seven lines are live, and the
        # record's one ended line is 8202-2's. Its "transcript_id": 7, "", null, a list and true name nothing, and no
        # transcript is in its cwd.
        self.assertIn("8206-6", self.by)
        s = self.by["8206-6"]
        self.assertIsNone(s["transcript"])
        self.pair(s["self"], (0.1, 0.1, 0.1), (10.0, 10.0, 10.0), "8206-6 self")
        self.assertEqual(self.j["notes"]["ended_lines"], 1)
        self.assertEqual(self.j["notes"]["skipped_lines"], 0)
        self.assertEqual(self.j["host"]["sessions_peak"], 9)

    def test_one_line_is_enough_to_name_a_transcript(self):
        # 8208-8's third line names a, and its other six name none: those are no vote for anything.
        self.assertEqual(self.by["8208-8"]["transcript"], self.t("a"))

    def test_only_the_windows_lines_name(self):
        # Up to 0 s, 8201-1 has one line, naming a, and 8203-3 one, naming 3.
        j = summarize("named", "--to", "2026-12-17T01:00:00-08:00")
        by = dict((s["session"], s) for s in j["sessions"])
        self.assertEqual(by["8201-1"]["transcript"], self.t("a"))
        self.assertEqual(j["notes"]["sessions_named_several"], [])
        self.assertIn({"session": "8203-3", "missing": [self.t("3")], "transcript": None},
                      j["notes"]["sessions_named_missing"])

    def test_notes_exactly(self):
        # Joined: b, e, 0, 4, 1, f, a, e. The others of "several" go by lines, then by the latest named: 8201-1's a
        # and c have two lines each, and a is the later. 8202-2 (0 to 10 s) and 8209-9 (0 to 12 s) joined e, both by
        # name. 2's two lines have no time.
        orphan = self.t("1") + "/agent-a0484000000000001.jsonl"
        self.notes(
            self.j,
            sessions_unjoined=["8206-6"],
            sessions_naming_none=["8206-6"],
            sessions_named_missing=[
                {"session": "8203-3", "missing": [self.t("3")], "transcript": self.t("0")},
                {"session": "8204-4", "missing": [self.t("2")], "transcript": None},
            ],
            sessions_named_several=[
                {"session": "8201-1", "transcript": self.t("b"), "others": [self.t("a"), self.t("c")]},
                {"session": "8202-2", "transcript": self.t("e"), "others": [self.t("d")]},
                {"session": "8209-9", "transcript": self.t("e"), "others": [self.t("d")]},
            ],
            transcripts_shared=[{"transcript": self.t("e"), "sessions": ["8202-2", "8209-9"]}],
            transcripts_unread=[self.t("2")],
            transcripts_unjoined=[self.t("c"), self.t("d")],
            transcript_lines_untimed=2,
            subagents_parent_missing=[orphan],
            ended_lines=1,
        )

    def test_markdown_notes_exactly(self):
        several = ("- Named more than one transcript, so joined to the one named most, or latest on an equal count, of "
                   "those that can be used: session ")
        uncounted = ", whose subagents are not counted in the session."
        self.assertEqual(md_notes(markdown("named")), [
            "- Joined to no transcript, so given self figures only: 8206-6.",
            "- Named no transcript in the record, so looked for by working directory and time: 8206-6.",
            "- Named a transcript that is missing, unreadable or without a time, so joined to the one named most of "
            "the rest: session 8203-3 to %s, not %s." % (self.t("0"), self.t("3")),
            "- Every transcript named is missing, unreadable or without a time, so looked for by working directory and "
            "time: session 8204-4, which names %s." % self.t("2"),
            several + "8201-1 to %s, not %s, %s" % (self.t("b"), self.t("a"), self.t("c")) + uncounted,
            several + "8202-2 to %s, not %s" % (self.t("e"), self.t("d")) + uncounted,
            several + "8209-9 to %s, not %s" % (self.t("e"), self.t("d")) + uncounted,
            "- Joined by name to sessions live at the same time, so a subagent of it can be counted in more than one: "
            "%s to sessions 8202-2, 8209-9." % self.t("e"),
            "- Could not read, or found no time in, 1 transcript: %s." % self.t("2"),
            "- Joined to no session: 2 transcripts: %s, %s." % (self.t("c"), self.t("d")),
            "- Main transcript missing or unreadable, so read alone and joined by their own lines' sessionId and "
            "cwd: 1 subagent transcript: %s/agent-a0484000000000001.jsonl." % self.t("1"),
            "- Passed over 2 lines with no timestamp in the transcripts, for time only.",
            "- Left out 1 ended session line: no agent of a session works after it ends.",
        ])


class NamedGone(Base):
    """The transcript most lines name is not in the folder: the next one named that is there, else a guess."""

    @staticmethod
    def t(first):
        return first * 8 + "-0487-4000-8000-000000000001.jsonl"

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("gone")
        cls.by = by_session(cls.j)

    def test_the_most_named_of_those_there_is_joined(self):
        # 8 four times, b once, a twice, c once. 8 has no file. Of the rest a has the most lines, though b was named
        # before it and c after it.
        self.assertEqual(self.by["8501-1"]["transcript"], self.t("a"))

    def test_more_than_one_missing_is_passed_over(self):
        # 8 four times, then 7 three times, whose lines have no time, then d once.
        self.assertEqual(self.by["8502-2"]["transcript"], self.t("d"))

    def test_on_an_equal_count_the_one_there_named_latest_is_joined(self):
        # 8 four times, then e, f, e, f: two each, and f is the last named.
        self.assertEqual(self.by["8504-4"]["transcript"], self.t("f"))

    def test_only_when_none_named_is_there_is_it_a_guess(self):
        # 8 and 9 have no file. 1 is in its cwd and time, and no line names it.
        self.assertEqual(self.by["8503-3"]["transcript"], self.t("1"))

    def test_notes_exactly(self):
        # "missing" holds what ranks above the one joined, and "several" what ranks below it: 8501-1's c and b have a
        # line each, and c is the later. 8505-5 joined the one most of its lines name, 0, so 8, which is missing and
        # has fewer lines, is one of its others and no missing note.
        self.notes(
            self.j,
            sessions_named_missing=[
                {"session": "8501-1", "missing": [self.t("8")], "transcript": self.t("a")},
                {"session": "8502-2", "missing": [self.t("8"), self.t("7")], "transcript": self.t("d")},
                {"session": "8503-3", "missing": [self.t("8"), self.t("9")], "transcript": None},
                {"session": "8504-4", "missing": [self.t("8")], "transcript": self.t("f")},
            ],
            sessions_named_several=[
                {"session": "8501-1", "transcript": self.t("a"), "others": [self.t("c"), self.t("b")]},
                {"session": "8504-4", "transcript": self.t("f"), "others": [self.t("e")]},
                {"session": "8505-5", "transcript": self.t("0"), "others": [self.t("8")]},
            ],
            transcripts_unread=[self.t("7")],
            transcripts_unjoined=[self.t("b"), self.t("c"), self.t("e")],
            transcript_lines_untimed=2,
        )

    def test_markdown_gives_every_missing_one(self):
        notes = md_notes(markdown("gone"))
        self.assertIn("- Named a transcript that is missing, unreadable or without a time, so joined to the one named "
                      "most of the rest: session 8502-2 to %s, not %s, %s."
                      % (self.t("d"), self.t("8"), self.t("7")), notes)
        self.assertIn("- Every transcript named is missing, unreadable or without a time, so looked for by working "
                      "directory and time: session 8503-3, which names %s, %s." % (self.t("8"), self.t("9")), notes)


class Barred(Base):
    """A guess never takes a transcript that another session live at the same time names."""

    @staticmethod
    def t(first):
        return first * 8 + "-0488-4000-8000-000000000001.jsonl"

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("barred")
        cls.by = by_session(cls.j)

    def test_with_nothing_else_left_the_session_is_joined_to_none(self):
        # bar1 holds a and b, and 8602-2 and 8603-3 name them. 8601-1 has its self figures alone, over 7
        # intervals and 8 samples.
        s = self.by["8601-1"]
        for key in ("transcript", "subagents", "subagents_peak", "per_agent", "main_alone", "intervals"):
            self.assertIsNone(s[key], key)
        self.pair(s["self"], (0.1, 0.1, 0.1), (10.0, 10.0, 10.0), "8601-1 self")
        self.assertEqual(self.by["8602-2"]["transcript"], self.t("a"))
        self.assertEqual(self.by["8602-2"]["subagents"], 1)

    def test_a_subagent_is_counted_once_at_one_moment(self):
        # a's [4, 6] runs at 4 and 6 s, f's [2, 4] at 2 and 4 s and its [9, 12] at 10 and 12 s: two at 4 s, 09:00:04Z.
        # Had 8601-1 taken a as well, it would be three.
        self.assertEqual(self.j["host"]["subagents_peak"], 2)
        self.assertEqual(parse_time(self.j["host"]["subagents_peak_at"]),
                         datetime.datetime(2026, 12, 17, 9, 0, 4, tzinfo=datetime.timezone.utc))

    def test_another_candidate_is_taken(self):
        # 8605-5 is in bar2's worktree, where c was written, with 14 s of overlap. 8604-4 names c, so d is
        # taken, though it shares no worktree and overlaps by 12 s.
        self.assertEqual(self.by["8605-5"]["transcript"], self.t("d"))

    def test_a_transcript_of_a_session_at_another_time_is_taken(self):
        # 8606-6 was live before the session that names e, its last sample at 6 s and the other's first at 8 s, and
        # 8609-9 after the one that names f. Adjacent samples share no instant.
        self.assertEqual(self.by["8606-6"]["transcript"], self.t("e"))
        self.assertEqual(self.by["8607-7"]["transcript"], self.t("e"))
        self.assertEqual(self.by["8608-8"]["transcript"], self.t("f"))
        self.assertEqual(self.by["8609-9"]["transcript"], self.t("f"))
        # Each has the subagent of its own span: [2, 4] for 0 to 6 s, [9, 12] for 8 to 14 s.
        self.assertEqual(self.by["8608-8"]["subagents"], 1)
        self.assertEqual(self.by["8609-9"]["subagents"], 1)
        self.assertEqual(self.j["notes"]["subagents_outside"], 2)

    def test_one_shared_sample_bars_it(self):
        # bar5 and bar6: the two sessions share the sample at 6 s alone. The guess is the earlier in bar5 and the
        # later in bar6, where its lines name 9, which has no file.
        self.assertIsNone(self.by["8610-10"]["transcript"])
        self.assertIsNone(self.by["8613-13"]["transcript"])

    def test_one_session_of_several_that_name_it_is_enough(self):
        # 2 is 8614-14's, 0 to 2 s, and 8615-15's, 10 to 14 s. 8616-16, 4 to 12 s, shares an instant with the later alone.
        self.assertIsNone(self.by["8616-16"]["transcript"])

    def test_the_order_of_the_sessions_does_not_matter(self):
        # The same record with each sample's session lines reversed: the guess comes first in bar1 as it is, and last
        # here; in bar2 the other way round.
        with open(rec("barred")) as f:
            lines = f.read().splitlines()
        turned = []
        sample = []
        for line in lines:
            if json.loads(line)["kind"] == "session":
                sample.insert(0, line)
            else:
                turned += sample + [line]
                sample = []
        self.assertEqual(sorted(turned), sorted(lines))
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "turned.jsonl")
            with open(path, "w", newline="\n") as f:
                f.write("\n".join(turned) + "\n")
            j = summarize("barred", record=path)
        self.assertEqual([one["sessions"][0]["session"] for one in (self.j, j)], ["8601-1", "8614-14"])
        self.assertEqual(by_session(j), self.by)

    def test_notes_exactly(self):
        # Only the guesses left with none are barred ones: 8605-5 took another, and 8606-6 and 8609-9 the one named.
        self.notes(
            self.j,
            sessions_unjoined=["8601-1", "8610-10", "8616-16", "8613-13"],
            sessions_naming_none=["8601-1", "8605-5", "8606-6", "8610-10", "8616-16", "8609-9"],
            sessions_named_missing=[{"session": "8613-13", "missing": [self.t("9")], "transcript": None}],
            sessions_barred=[
                {"session": "8601-1", "transcripts": [self.t("a"), self.t("b")]},
                {"session": "8610-10", "transcripts": [self.t("0")]},
                {"session": "8616-16", "transcripts": [self.t("2")]},
                {"session": "8613-13", "transcripts": [self.t("1")]},
            ],
            subagents_outside=2,
        )

    def test_markdown_notes_exactly(self):
        barred = ("- Every match is a transcript that another session live at the same time names, so joined to none: "
                  "session ")
        self.assertEqual(md_notes(markdown("barred")), [
            "- Joined to no transcript, so given self figures only: 8601-1, 8610-10, 8616-16, 8613-13.",
            "- Named no transcript in the record, so looked for by working directory and time: 8601-1, 8605-5, "
            "8606-6, 8610-10, 8616-16, 8609-9.",
            "- Every transcript named is missing, unreadable or without a time, so looked for by working directory and "
            "time: session 8613-13, which names %s." % self.t("9"),
            barred + "8601-1, not %s, %s." % (self.t("a"), self.t("b")),
            barred + "8610-10, not %s." % self.t("0"),
            barred + "8616-16, not %s." % self.t("2"),
            barred + "8613-13, not %s." % self.t("1"),
            "- Left out 2 subagents of a joined transcript that ran outside its session's samples.",
        ])


class Shared(Base):
    """Sessions that name one transcript each keep it, and are noted when they are live at the same time."""

    @staticmethod
    def t(first):
        return first * 8 + "-0489-4000-8000-000000000001.jsonl"

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("shared")
        cls.by = by_session(cls.j)

    def test_each_keeps_it(self):
        self.assertEqual(dict((sid, s["transcript"][0]) for sid, s in self.by.items()), {
            "8701-1": "a", "8702-2": "a", "8703-3": "a", "8704-4": "b", "8705-5": "b", "8706-6": "c", "8707-7": "c"})

    def test_its_subagent_is_counted_in_each(self):
        # a's one subagent, [4, 5], is in 8701-1's span, 0 to 6 s, and in 8702-2's, 4 to 10 s, and not in 8703-3's. It
        # runs at 4 s in both, so the host's peak counts it twice.
        self.assertEqual([self.by[sid]["subagents"] for sid in ("8701-1", "8702-2", "8703-3")], [1, 1, 0])
        self.assertEqual(self.j["host"]["subagents_peak"], 2)

    def test_notes_exactly(self):
        # a: 8701-1 and 8702-2 share 4 to 6 s, and 8703-3, from 12 s, shares nothing with either. b: 6 s and 8 s share
        # nothing. c: one sample, at 6 s, and 8707-7 comes first in the record.
        self.notes(
            self.j,
            transcripts_shared=[
                {"transcript": self.t("a"), "sessions": ["8701-1", "8702-2"]},
                {"transcript": self.t("c"), "sessions": ["8707-7", "8706-6"]},
            ],
            subagents_outside=1,
        )

    def test_markdown_notes_exactly(self):
        shared = ("- Joined by name to sessions live at the same time, so a subagent of it can be counted in more than "
                  "one: ")
        self.assertEqual(md_notes(markdown("shared")), [
            shared + "%s to sessions 8701-1, 8702-2." % self.t("a"),
            shared + "%s to sessions 8707-7, 8706-6." % self.t("c"),
            "- Left out 1 subagent of a joined transcript that ran outside its session's samples.",
        ])


class Cleared(Base):
    """What a session names on any of its lines is its own, whether it joined it or not, and no guess takes it."""

    @staticmethod
    def t(first):
        return first * 8 + "-0490-4000-8000-000000000001.jsonl"

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("clear")
        cls.by = by_session(cls.j)

    def test_a_guess_does_not_take_the_one_named_after_a_clear(self):
        # 8801-1 names a at 6 samples and b at 5, so it joined a. 8802-2 is in the same cwd and live throughout. b,
        # which no session joined, overlaps it by 8 s and holds two subagents; 8801-1 names it, so 8802-2 has none.
        self.assertEqual(self.by["8801-1"]["transcript"], self.t("a"))
        self.assertEqual(self.by["8801-1"]["subagents"], 0)
        s = self.by["8802-2"]
        for key in ("transcript", "subagents", "subagents_peak", "per_agent", "main_alone", "intervals"):
            self.assertIsNone(s[key], key)
        self.pair(s["self"], (0.1, 0.1, 0.1), (10.0, 10.0, 10.0), "8802-2 self")

    def test_one_that_no_line_names_is_taken(self):
        # The same in clear2, with e there too: 4 s of overlap, against 11 s for c and 8 s for d, which 8803-3 names.
        self.assertEqual(self.by["8803-3"]["transcript"], self.t("c"))
        self.assertEqual(self.by["8804-4"]["transcript"], self.t("e"))

    def test_a_name_on_one_line_is_enough(self):
        # 8805-5 names 0 at 0 s alone, 12 s before 8806-6 is first live, and joined f. Their spans share 12 to 20 s.
        self.assertEqual(self.by["8805-5"]["transcript"], self.t("f"))
        self.assertIsNone(self.by["8806-6"]["transcript"])

    def test_both_files_of_one_name_are_barred(self):
        # 8807-7 joined the 1 of the greater overlap, 20 s. The other, of 16 s, has the same file name.
        self.assertEqual(self.by["8807-7"]["transcript"], "-home-ubuntu-clear4/" + self.t("1"))
        self.assertIsNone(self.by["8808-8"]["transcript"])

    def test_an_earlier_session_of_two_that_name_it_is_enough(self):
        # 2 is named by 8809-9, 0 to 4 s, and by 8810-10, 16 to 20 s. 8811-11, 2 to 10 s, shares an instant with the
        # earlier alone.
        self.assertIsNone(self.by["8811-11"]["transcript"])

    def test_a_guess_takes_the_stand_in_for_a_missing_main_file(self):
        # clear6 holds only a subagent of 3, [4, 8], with no main file. It runs at 4, 6 and 8 s; over (2,4], (4,6] and
        # (6,8].
        s = self.by["8812-12"]
        self.assertEqual(s["transcript"], self.t("3"))
        self.assertEqual(s["subagents"], 1)
        self.assertEqual(s["subagents_peak"], 1)
        self.intervals(s, 3, 7)

    def test_the_subagents_of_the_one_not_joined_are_counted_nowhere(self):
        # b's two run at 14 and 16 s, and d's at 14, 16 and 18 s. Only 3's is counted, first at 4 s, 09:00:04Z.
        self.assertEqual(self.j["host"]["subagents_peak"], 1)
        self.assertEqual(parse_time(self.j["host"]["subagents_peak_at"]),
                         datetime.datetime(2026, 12, 17, 9, 0, 4, tzinfo=datetime.timezone.utc))

    def test_notes_exactly(self):
        # Sessions are in the order they are first seen: 8811-11 at 2 s, 8806-6 at 12 s. A barred list is by name: a
        # before b, though the walk comes to b's folder first, and -clear4-z/ before -clear4/, since "-" sorts before
        # "/", though the walk comes to -clear4 first.
        twins = ["-home-ubuntu-clear4-z/" + self.t("1"), "-home-ubuntu-clear4/" + self.t("1")]
        self.notes(
            self.j,
            sessions_unjoined=["8802-2", "8808-8", "8811-11", "8806-6"],
            sessions_naming_none=["8802-2", "8804-4", "8808-8", "8812-12", "8811-11", "8806-6"],
            sessions_named_several=[
                {"session": "8801-1", "transcript": self.t("a"), "others": [self.t("b")]},
                {"session": "8803-3", "transcript": self.t("c"), "others": [self.t("d")]},
                {"session": "8805-5", "transcript": self.t("f"), "others": [self.t("0")]},
            ],
            sessions_barred=[
                {"session": "8802-2", "transcripts": [self.t("a"), self.t("b")]},
                {"session": "8808-8", "transcripts": twins},
                {"session": "8811-11", "transcripts": [self.t("2")]},
                {"session": "8806-6", "transcripts": [self.t("0")]},
            ],
            transcripts_unjoined=[twins[0], self.t("0"), self.t("b"), self.t("d")],
            subagents_parent_missing=[self.t("3") + "/agent-a0490000000000004.jsonl"],
        )

    def test_markdown_says_what_is_not_counted(self):
        notes = md_notes(markdown("clear"))
        self.assertIn("- Named more than one transcript, so joined to the one named most, or latest on an equal count, "
                      "of those that can be used: session 8801-1 to %s, not %s, whose subagents are not counted in the "
                      "session." % (self.t("a"), self.t("b")), notes)
        self.assertIn("- Every match is a transcript that another session live at the same time names, so joined to "
                      "none: session 8802-2, not %s, %s." % (self.t("a"), self.t("b")), notes)


class WholeName(Base):
    """A line names a file by the whole of its name, with its case, for the join and for the bar alike."""

    @staticmethod
    def t(first):
        return first * 8 + "-0491-4000-8000-%012d.jsonl" % (" abcd".index(first))

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("whole")
        cls.by = by_session(cls.j)

    def test_the_tail_of_a_name_is_another_name(self):
        # 8901-1's lines name the end of a's file name, and once the end of b's. Neither is a file, so it is guessed:
        # b, in its cwd. 8902-2 names none and takes b too, which no line names.
        self.assertEqual(self.by["8901-1"]["transcript"], self.t("b"))
        self.assertEqual(self.by["8902-2"]["transcript"], self.t("b"))

    def test_a_name_in_another_case_is_another_name(self):
        # 8903-3's name c's in capitals, and d's once.
        self.assertEqual(self.by["8903-3"]["transcript"], self.t("d"))
        self.assertEqual(self.by["8904-4"]["transcript"], self.t("d"))

    def test_notes_exactly(self):
        # Two guesses that share one transcript have no note of it.
        upper = [self.t(c).upper().replace(".JSONL", ".jsonl") for c in "cd"]
        self.notes(
            self.j,
            sessions_naming_none=["8902-2", "8904-4"],
            sessions_named_missing=[
                {"session": "8901-1", "missing": [self.t("a")[9:], self.t("b")[9:]], "transcript": None},
                {"session": "8903-3", "missing": upper, "transcript": None},
            ],
            transcripts_unjoined=[self.t("a"), self.t("c")],
        )


class Bounds(Base):
    """Where the rules by working directory and time turn, and a session that ends twice."""

    @staticmethod
    def t(first):
        return first * 8 + "-0492-4000-8000-000000000001.jsonl"

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("bounds")
        cls.by = by_session(cls.j)

    def test_an_overlap_of_exactly_1_second_is_enough(self):
        # a, from 19 s, overlaps 0 to 20 s by 1 s, and b, from 19.001 s, by 0.999 s.
        self.assertEqual(self.by["9001-1"]["transcript"], self.t("a"))
        self.assertIsNone(self.by["9002-2"]["transcript"])

    def test_a_transcript_with_no_cwd_is_a_candidate(self):
        self.assertEqual(self.by["9003-3"]["transcript"], self.t("c"))

    def test_every_ended_stretch_is_left_out(self):
        # 9005-5's tools CPU-s at 0, 2, ..., 14 s: 100, 102, 122, 142, 144, 164, 184, 186. (2,6] and (8,12] each have an
        # ended line inside, and would be 40 / 4 = 10 cores with a subagent running, [3, 5] or [9, 11]. Left: (0,2],
        # (6,8] and (12,14], at 1 core with the main agent alone.
        s = self.by["9005-5"]
        self.intervals(s, 0, 3)
        self.pair(s["per_agent"], (1.0, 1.0, 1.0), (100.0, 100.0, 100.0), "per_agent")
        self.pair(s["main_alone"], (1.0, 1.0, 1.0), (100.0, 100.0, 100.0), "main_alone")
        self.assertEqual(s["subagents"], 2)
        self.assertEqual(s["subagents_peak"], 0)

    def test_notes_exactly(self):
        # Both of 9005-5's ended lines are counted. 9004-4's d overlaps by 20 s, e by 19 s, a tie at exactly 1 second,
        # and f by 18.999 s, none.
        self.notes(
            self.j,
            sessions_unjoined=["9002-2"],
            sessions_naming_none=["9001-1", "9002-2", "9004-4", "9005-5", "9003-3"],
            join_ties=[{"session": "9004-4", "transcript": self.t("d"), "tied_with": [self.t("e")],
                        "decided_by": "overlap"}],
            transcripts_unjoined=[self.t("b"), self.t("e"), self.t("f")],
            ended_lines=2,
        )


class NamedTwice(Base):
    """A file name in two folders: the join's own rules choose between those two, else the overlap does."""

    A = "-home-ubuntu-twiceA/"
    B = "-home-ubuntu-twiceB/"

    @staticmethod
    def t(first):
        return first * 8 + "-0485-4000-8000-000000000001.jsonl"

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("twice")
        cls.by = dict((s["session"], s) for s in cls.j["sessions"])

    def test_the_joins_rules_choose_among_those_alone(self):
        # 8301-1 is in twiceB and names a. twiceB's a (4 to 20 s, overlap 16 s) is the one candidate by cwd; twiceA's
        # (0 to 20 s) overlaps more. f, in twiceB from 0 to 20 s, would win over both if it were let in.
        self.assertEqual(self.by["8301-1"]["transcript"], self.B + self.t("a"))

    def test_with_no_candidate_the_greatest_overlap_wins(self):
        # Neither folder's b is in twiceC: twiceA's is 0 to 5 s (5 s) and twiceB's 10 to 18 s (8 s).
        self.assertEqual(self.by["8302-2"]["transcript"], self.B + self.t("b"))

    def test_the_greatest_overlap_may_be_negative(self):
        # Both of c end before the record: twiceA's 20 s before it, twiceB's 3 s.
        self.assertEqual(self.by["8303-3"]["transcript"], self.B + self.t("c"))

    def test_with_no_candidate_and_equal_overlaps_the_smaller_name_wins(self):
        # d is 2 to 10 s in twiceA and 12 to 20 s in twiceB: 8 s each.
        self.assertEqual(self.by["8304-4"]["transcript"], self.A + self.t("d"))

    def test_a_tie_among_the_candidates(self):
        # Both of e were written in twiceB: 19.5 s and 20 s of overlap, within 1 second, so the greater wins.
        self.assertEqual(self.by["8305-5"]["transcript"], self.B + self.t("e"))

    def test_the_one_written_in_the_sessions_worktree_wins(self):
        # 8306-6 is in twiceB's worktree, where twiceB's 0 was written, 5 to 15 s: 10 s of overlap. twiceA's, 0 to 20 s,
        # was written in the checkout itself, so it is a candidate too, with 20 s.
        self.assertEqual(self.by["8306-6"]["transcript"], self.B + self.t("0"))

    def test_two_files_of_one_name_are_not_shared(self):
        # 8307-7 names 0 too, and is in the checkout, so twiceA's is its, by 20 s to 10 s. It is live with 8306-6, and
        # each has its own file, so the notes below say nothing of it.
        self.assertEqual(self.by["8307-7"]["transcript"], self.A + self.t("0"))

    def test_notes_exactly(self):
        self.notes(
            self.j,
            sessions_named_several=[
                {"session": "8301-1", "transcript": self.B + self.t("a"), "others": [self.t("f")]},
            ],
            join_ties=[
                {"session": "8304-4", "transcript": self.A + self.t("d"), "tied_with": [self.B + self.t("d")],
                 "decided_by": "name"},
                {"session": "8305-5", "transcript": self.B + self.t("e"), "tied_with": [self.A + self.t("e")],
                 "decided_by": "overlap"},
            ],
            transcripts_unjoined=[self.A + self.t("a"), self.A + self.t("b"), self.A + self.t("c"),
                                  self.A + self.t("e"), self.B + self.t("d"), self.t("f")],
        )


class LiveAgain(Base):
    """A session found again after ended lines, and windows over it.

    8401-1's tools CPU-s: 100, 102, 106 live; 110, 120 ended; 50, 56, 58 live again, its departed sum started
    again at 0. Its self CPU-s: 10, 10.2, 10.4; 10.4, 10.4; 10.8, 11, 11.2.
    """

    @classmethod
    def setUpClass(cls):
        cls.j = summarize("again")
        cls.by = dict((s["session"], s) for s in cls.j["sessions"])

    def test_the_interval_over_ended_lines_is_left_out(self):
        # 8401-1: (4,10] is 6 s, not longer than three intervals, so it would be kept, at 0 cores and clamped (50 -
        # 106), with the subagent [5, 9] in it. Left: (0,2] 1, (2,4] 2, (10,12] 3, (12,14] 1 core.
        # sorted 1 1 2 3 (N = 4): peak 3; p95 = 4th = 3; p50 = 2nd = 1. Self: 0.1 cores in all four; the interval
        # left out would be 0.4 / 6 = 0.067.
        s = self.by["8401-1"]
        self.intervals(s, 0, 4)
        self.stat(s["per_agent"]["cpu_cores"], 3.0, 3.0, 1.0, "per_agent cpu")
        self.pair(s["self"], (0.1, 0.1, 0.1), (10.0, 10.0, 10.0), "self")
        # 8402-2: (2,10] is 8 s, which would be a gap. Left: (0,2] and (10,12], at 0.1 cores.
        self.intervals(self.by["8402-2"], 0, 2)
        self.pair(self.by["8402-2"]["self"], (0.1, 0.1, 0.1), (10.0, 10.0, 10.0), "8402-2 self")

    def test_the_subagent_of_the_ended_stretch_runs_at_no_live_sample(self):
        # [5, 9] lies inside 0 to 14 s, so it is the session's, and runs at 6 and 8 s, both ended.
        self.assertEqual(self.by["8401-1"]["subagents"], 1)
        self.assertEqual(self.by["8401-1"]["subagents_peak"], 0)
        self.assertEqual(self.j["host"]["subagents_peak"], 0)
        self.assertEqual(self.j["host"]["sessions_peak"], 3)

    def test_notes_exactly(self):
        # No gap and nothing clamped. 8401-1 joins againA's (14 s of overlap, againB's 3 s).
        self.notes(self.j, sessions_naming_none=["8401-1", "8402-2", "8403-3"], ended_lines=5,
                   transcripts_unjoined=["bbbbbbbb-0486-4000-8000-000000000002.jsonl"])

    def test_a_window_of_ended_lines_alone_gives_no_row(self):
        # 6 to 8 s: 8401-1 and 8402-2 have two ended lines each and no live one. 8403-3 is live at both samples.
        j = summarize("again", "--from", "2026-12-17T01:00:06-08:00", "--to", "2026-12-17T01:00:08-08:00")
        self.assertEqual(j["run"]["samples"], 2)
        self.assertEqual([s["session"] for s in j["sessions"]], ["8403-3"])
        self.assertEqual(j["host"]["sessions_peak"], 1)
        self.notes(j, sessions_naming_none=["8403-3"], ended_lines=4,
                   transcripts_unjoined=["aaaaaaaa-0486-4000-8000-000000000001.jsonl",
                                         "bbbbbbbb-0486-4000-8000-000000000002.jsonl"])

    def test_a_window_that_starts_on_ended_lines_takes_the_live_cwd(self):
        # From 6 s, 8401-1's live lines, 10 to 14 s, are all in againB, whose transcript overlaps them by 2 s; the
        # ended ones before them are in againA, whose transcript overlaps by 4 s.
        j = summarize("again", "--from", "2026-12-17T01:00:06-08:00")
        s = dict((s["session"], s) for s in j["sessions"])["8401-1"]
        self.assertEqual(s["cwd"], "/home/ubuntu/againB")
        self.assertEqual(s["transcript"], "bbbbbbbb-0486-4000-8000-000000000002.jsonl")
        # That transcript's subagent, [9, 9.5], ended before the first live line, at 10 s.
        self.assertEqual(s["subagents"], 0)
        self.intervals(s, 0, 2)
        self.assertEqual(j["notes"]["ended_lines"], 4)


class Window(Base):
    """Requirement 7: --from and --to."""

    def test_from_to_keep_the_samples_inside_both_ends_included(self):
        # Window 09:00:04Z to 09:00:10Z, written with a +00:00 offset (the record is -08:00):
        # samples t = 4, 6, 8, 10 = 4 samples, intervals I3 (4,6], I4 (6,8], I5 (8,10].
        j = summarize("division", "--from", "2026-11-18T09:00:04+00:00", "--to", "2026-11-18T09:00:10+00:00")
        self.assertEqual(j["run"]["samples"], 4)
        s = j["sessions"][0]
        # n_cpu = 3, 3, 1: I3 6.0/3 = 2.0, I4 1.5/3 = 0.5, I5 0.5/1 = 0.5.
        # sorted 0.5 0.5 2.0: peak 2.0; p95 = 3rd = 2.0;
        # p50 = sorted[ceil(1.5) - 1] = 2nd = 0.5
        self.stat(s["per_agent"]["cpu_cores"], 2.0, 2.0, 0.5, "window per_agent cpu")
        # n_pss at t = 4, 6, 8, 10 = 3, 3, 2, 1: 300/3 = 100, 400/3 = 133.33, 50/2 = 25, 600/1 = 600.
        # sorted 25 100 133.33 600 (N = 4): peak 600; p95 = 4th = 600; p50 = sorted[ceil(2) - 1] = 2nd = 100
        self.stat(s["per_agent"]["pss_mib"], 600.0, 600.0, 100.0, "window per_agent pss")
        # main_alone: interval I5 only (0.5 cores), sample t = 10 only (600 MiB).
        self.pair(s["main_alone"], (0.5, 0.5, 0.5), (600.0, 600.0, 600.0), "window main_alone")
        self.intervals(s, 2, 1)
        # Spec rule 5: a subagent counts for a session whose (windowed) range it overlaps. The session now
        # runs 4 to 10 s: A [3,8] and B [4,7] overlap it, D [13,15] does not. So 2, and B still divides I3.
        self.assertEqual(s["subagents"], 2)

    def test_window_with_an_offset_that_is_not_the_records(self):
        # 01:00:04-08:00 is 09:00:04Z: the same window as above.
        j = summarize("division", "--from", "2026-11-18T01:00:04-08:00", "--to", "2026-11-18T01:00:10-08:00")
        self.assertEqual(j["run"]["samples"], 4)


class Errors(Base):
    def assertUsageError(self, p, msg=""):
        self.assertEqual(p.returncode, 2, "%s stdout %r stderr %r" % (msg, p.stdout, p.stderr))
        self.assertTrue(p.stderr.strip(), msg)
        self.assertEqual(p.stdout, "", msg)

    def test_missing_record(self):
        self.assertUsageError(run(os.path.join(FIX, "no-such.jsonl"), trans("division")), "missing record")
        self.assertUsageError(run(os.path.join(FIX, "no-such.jsonl"), trans("division"), "--json"), "missing record, json")

    def test_missing_folder(self):
        self.assertUsageError(run(rec("division"), os.path.join(FIX, "no-such-folder")), "missing folder")

    def test_from_without_offset(self):
        self.assertUsageError(run(rec("division"), trans("division"), "--from", "2026-11-18T09:00:04"),
                              "--from without an offset")
        self.assertUsageError(run(rec("division"), trans("division"), "--to", "2026-11-18T09:00:04"),
                              "--to without an offset")

    def test_option_without_value_and_bad_arguments(self):
        self.assertUsageError(run(rec("division"), trans("division"), "--from"), "--from without a value")
        self.assertUsageError(run(), "no arguments")
        self.assertUsageError(run(rec("division")), "no folder")
        self.assertUsageError(run(rec("division"), trans("division"), "--bogus"), "unknown option")

    def test_record_without_a_start_line(self):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "nostart.jsonl")
            with open(path, "w", newline="\n") as f:
                f.write('{"kind":"host","t":"2026-11-18T01:00:00.000-08:00"}\n')
            self.assertUsageError(run(path, trans("division")), "no start line")


class Malformed(Base):
    def test_malformed_record_lines_are_skipped_and_noted(self):
        # The stats record with two bad lines inserted (not JSON; JSON but not an object): the figures
        # are those of Statistics, and the notes count 2 skipped lines.
        with open(rec("stats"), newline="") as f:
            lines = f.read().split("\n")
        lines.insert(5, "this is not json")
        lines.insert(9, "[1, 2, 3]")
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "bad.jsonl")
            with open(path, "w", newline="\n") as f:
                f.write("\n".join(lines))
            j = summarize("stats", record=path)
        s = j["sessions"][0]
        self.stat(s["per_agent"]["cpu_cores"], 19.0, 19.0, 10.0, "per_agent cpu")
        self.stat(s["per_agent"]["pss_mib"], 200.0, 190.0, 100.0, "per_agent pss")
        self.notes(j, skipped_lines=2, sessions_naming_none=["2000-1"])


class Markdown(Base):
    """Requirement 8."""

    @classmethod
    def setUpClass(cls):
        cls.out = markdown("division")
        cls.join_out = markdown("join")

    def test_states_the_divisor_in_the_pinned_words(self):
        flat = " ".join(self.out.split()).lower()
        self.assertIn(DIVISOR_WORDS, flat)

    def test_names_the_transcript_and_the_unjoined_session(self):
        self.assertIn("11111111-aaaa-4000-8000-000000000001", self.out)
        self.assertRegex(self.join_out.lower(), r"\bnone\b|unjoined|no transcript|not joined")

    def test_figures_to_two_decimals(self):
        # per_agent cpu peak 2.5 and pss peak 700 print as 2.50 and 700.00.
        self.assertIn("2.50", self.out)
        self.assertIn("700.00", self.out)

    def test_time_is_h_mm_am_pm(self):
        # The record runs 1:00am to 1:00am, -08:00.
        self.assertRegex(self.out, r"\b1:00am\b")

    def test_not_json(self):
        with self.assertRaises(ValueError):
            json.loads(self.out)

    def test_the_capital_check_can_find_a_lowercase_start(self):
        # Prove the instrument before trusting a clean result: each known-bad text must be caught.
        self.assertEqual(lowercase_starts("- lowercase bullet"), ["- lowercase bullet"])
        self.assertEqual(lowercase_starts("## lowercase heading"), ["## lowercase heading"])
        self.assertEqual(lowercase_starts("lowercase line"), ["lowercase line"])
        self.assertEqual(len(lowercase_starts("| Good | bad header |\n| --- | --- |\n| row | x |")), 1)
        # And known-good text is not flagged: capitals, digits, a data row's label.
        self.assertEqual(lowercase_starts("- Fine\n## Fine\n49 tagged\n| Good | Fine |\n| --- | --- |\n| proj 1-1 | 2 |"), [])

    def test_every_line_a_human_reads_starts_with_a_capital(self):
        named = [(name, markdown(name)) for name in ("visit", "late", "named", "gone", "barred", "shared", "twice",
                                                    "again", "clear", "whole", "bounds")]
        for name, out in [("division", self.out), ("join", self.join_out)] + named:
            self.assertEqual(lowercase_starts(out), [], name)


if __name__ == "__main__":
    unittest.main()
