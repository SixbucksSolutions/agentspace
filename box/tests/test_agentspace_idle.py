"""Tests for box/system/agentspace-idle-check (E0.08-T01-S05, card #0172, D11 and D57; D137; E1.05-T01-S02, card #0431, D153 F11, F12, F14 and D156 T8, T9).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux (WSL is enough), from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_idle.py

The script is driven as a subprocess and MUST NOT be imported. Its path comes from the
AGENTSPACE_IDLE_CHECK environment variable, defaulting to ../system/agentspace-idle-check
relative to this file.

**The proof stop replaced D11's rule (D153 F14; D156 T8).** The host powers off when its newest
proof of life is 60 minutes old: the newest of the proof file's modification time, the newest
transcript line of any Claude Code session (any origin, subagents included), and this boot's start,
the time of the first check. The window is fixed; the check no longer reads IDLE_MINUTES or
BUSY_CPU_SECONDS, nor the CPU. An SSH or Session Manager session and CPU work no longer hold it off;
a patch run does. The classes of D11's rule, retired with it, are gone: D11Rule, CloudWatchAgentOnly,
ShippedLimit, DefaultLimit, MalformedIdleMinutes, LongIdleMinutes, MalformedBusyCpuSeconds and
LongBusyCpuSeconds (D137's 480 minutes, D138 B2's and #0355's and #0360's caps on the two settings).
The horizon's classes stay, with the proof stop where D11's rule was: a session still holds the
horizon stop off, and a patch run holds both.

Each test builds a throwaway tree: a state folder, an idle.conf, a proof file path, a projects
folder path and a folder of stub commands (ss, pgrep, systemctl, date) put first on PATH. The
real /run, /etc, /var/lib and /home are never read, and `systemctl poweroff` is only ever a stub that
records its arguments. A test MUST NOT print the values of the environment it builds.

The clock is fixed: setUp makes `date +%s` answer self.now, so every file time a case sets is exact
to the second and the 60-minute boundary can be shown at 3599 and 3600 seconds.

Every run of the script MUST exit 0, and every case MUST assert the line it expects, so a script that
crashes early cannot pass a case that only looks for the absence of a power-off.

The stubs:
- ss prints nothing, or, when the test asks for an SSH session, one ESTAB line (no header, as
  with `ss -H`; a header would read as a session to a script that tests for any output). That is
  its answer to the `sport = :22` form. Asked the `dport = :22` form (D78's seam, with `-p`), it
  prints the lines in its `ss-dport` file, each as `ss -Htnp` prints it, with a
  `users:(("ssm-session-wor",pid=<PID>,fd=<n>))` field, and nothing with no `ss-dport` file. So a
  listed worker holds no connection unless the test gives it one (D78).
- pgrep matches each non-option argument, as an extended regular expression, against the
  names of the "processes" the test lists in the stub folder's `procs` file, and prints one PID a
  line: the lines of the `workers` file when the match is the Session Manager worker and there is
  one, else 4242. `pgrep -P <PID>` prints the second field of each line of the `children` file
  whose first field is that PID, and fails when there is none.
- systemctl records its arguments to `calls`, answers `is-active` from `procs` and does nothing else.
- date (only in the cases that need it) fails for `date -d @<secs>`, or answers `date +%s` with the
  number in the stub folder's `now` file, and passes everything else to the real date.
"""

import os
import re
import shutil
import stat
import subprocess
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.environ.get(
    "AGENTSPACE_IDLE_CHECK",
    os.path.join(HERE, os.pardir, "system", "agentspace-idle-check"),
)

SSM_PROC = "ssm-session-worker"
PATCH_PROC = "/usr/local/sbin/agentspace-patch"

# What an idle.conf holds since D156 T8: the horizon's grace alone.
IDLE_CONF = """HORIZON_GRACE_MINUTES=15
"""

SS_STUB = r"""#!/bin/bash
d="$(dirname "$0")"
case "$*" in
  *dport*)
    if [ -e "$d/ss-dport" ]; then
      cat "$d/ss-dport"
    fi
    exit 0 ;;
esac
if [ -e "$d/ssh" ]; then
  echo "ESTAB 0 0 198.51.100.5:22 192.0.2.7:51234"
fi
exit 0
"""

PGREP_STUB = r"""#!/bin/bash
d="$(dirname "$0")"
parent=""
pats=()
while [ $# -gt 0 ]; do
  case "$1" in
    -P) parent="$2"; shift 2; continue ;;
    -P*) parent="${1#-P}" ;;
    -*) ;;
    *) pats+=("$1") ;;
  esac
  shift
done
if [ -n "$parent" ]; then
  [ -s "$d/children" ] || exit 1
  out="$(awk -v p="$parent" '$1 == p { print $2 }' "$d/children")"
  [ -n "$out" ] || exit 1
  echo "$out"
  exit 0
fi
found=0
ssm=0
for a in "${pats[@]}"; do
  if [ -s "$d/procs" ] && grep -Eq -- "$a" "$d/procs"; then
    found=1
    if grep -E -- "$a" "$d/procs" | grep -q 'ssm-session-worker'; then ssm=1; fi
  fi
done
if [ "$found" = 1 ]; then
  if [ "$ssm" = 1 ] && [ -s "$d/workers" ]; then cat "$d/workers"; else echo 4242; fi
  exit 0
fi
exit 1
"""

SYSTEMCTL_STUB = r"""#!/bin/bash
d="$(dirname "$0")"
echo "$*" >> "$d/calls"
case "$1" in
  is-active)
    shift
    quiet=0
    for a in "$@"; do
      case "$a" in --quiet | -q) quiet=1 ;; esac
    done
    for a in "$@"; do
      case "$a" in -*) continue ;; esac
      if [ -s "$d/procs" ] && grep -Eq -- "${a%.service}" "$d/procs"; then
        [ "$quiet" = 1 ] || echo active
        exit 0
      fi
    done
    [ "$quiet" = 1 ] || echo inactive
    exit 3 ;;
esac
exit 0
"""

SAFE_PATH = "/usr/local/bin:/usr/bin:/bin"

MINUTE = 60
HOUR = 3600


def iso(unix_seconds, fraction=".123"):
    """A transcript's time stamp, UTC, in the form the check reads: YYYY-MM-DDTHH:MM:SS, an optional
    fraction, then Z."""
    return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(unix_seconds)) + fraction + "Z"


class IdleCheckBase(unittest.TestCase):
    tz = "America/New_York"

    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="idle-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.state = os.path.join(self.root, "state")
        self.stubs = os.path.join(self.root, "stubs")
        self.conf = os.path.join(self.root, "idle.conf")
        self.alive = os.path.join(self.root, "alive")
        self.projects = os.path.join(self.root, "projects")
        os.mkdir(self.state)
        os.mkdir(self.stubs)
        for name, body in (("ss", SS_STUB), ("pgrep", PGREP_STUB),
                           ("systemctl", SYSTEMCTL_STUB)):
            p = os.path.join(self.stubs, name)
            with open(p, "w") as fh:
                fh.write(body)
            os.chmod(p, 0o755)
        with open(os.path.join(self.stubs, "procs"), "w"):
            pass
        with open(self.conf, "w") as fh:
            fh.write(IDLE_CONF)
        self.base_ran = False
        # The clock is fixed for the whole case; every helper below counts from it.
        self.now = int(time.time())
        self.set_clock(self.now)

    # Scenario helpers.
    def set_procs(self, *names):
        with open(os.path.join(self.stubs, "procs"), "w") as fh:
            fh.write("\n".join(names) + ("\n" if names else ""))

    def set_ssh(self, on):
        p = os.path.join(self.stubs, "ssh")
        if on:
            open(p, "w").close()
        elif os.path.exists(p):
            os.remove(p)

    def set_workers(self, *pids):
        """List Session Manager workers, one PID a line, as `pgrep -f` prints them (D78)."""
        procs = os.path.join(self.stubs, "procs")
        with open(procs) as fh:
            have = fh.read().split()
        if SSM_PROC not in have:
            with open(procs, "a") as fh:
                fh.write(SSM_PROC + "\n")
        with open(os.path.join(self.stubs, "workers"), "w") as fh:
            fh.write("".join("%d\n" % p for p in pids))

    def add_ss_dport(self, pid, comm="ssm-session-wor"):
        """One established connection to port 22, held by the process pid, as `ss -Htnp` prints it."""
        with open(os.path.join(self.stubs, "ss-dport"), "a") as fh:
            fh.write('0 0 127.0.0.1:%d 127.0.0.1:22 users:(("%s",pid=%d,fd=9))\n'
                     % (40000 + pid % 20000, comm, pid))

    def add_child(self, parent, child):
        with open(os.path.join(self.stubs, "children"), "a") as fh:
            fh.write("%d %d\n" % (parent, child))

    def set_clock(self, secs):
        """Answer `date +%s` with secs; every other use of date goes to the real one."""
        real_date = shutil.which("date", path=SAFE_PATH)
        self.assertTrue(real_date, "The real date MUST be found on the safe path")
        with open(os.path.join(self.stubs, "now"), "w") as fh:
            fh.write("%d\n" % secs)
        p = os.path.join(self.stubs, "date")
        with open(p, "w") as fh:
            fh.write("#!/bin/bash\n"
                     'd="$(dirname "$0")"\n'
                     'case "$*" in *-d*) ;; *"+%%s") cat "$d/now"; exit 0 ;; esac\n'
                     'exec "%s" "$@"\n' % real_date)
        os.chmod(p, 0o755)
        self.now = secs

    def set_last_active(self, minutes_ago):
        """Make this boot's start `minutes_ago` minutes before now, by its content and its mtime."""
        t = self.now - int(minutes_ago * 60)
        p = os.path.join(self.state, "last-active")
        with open(p, "w") as fh:
            fh.write("%d\n" % t)
        os.utime(p, (t, t))

    def set_boot_seconds_ago(self, seconds):
        t = self.now - seconds
        p = os.path.join(self.state, "last-active")
        with open(p, "w") as fh:
            fh.write("%d\n" % t)

    def set_alive(self, seconds_ago):
        """The proof file, empty, last modified `seconds_ago` seconds before now (negative: after)."""
        t = self.now - seconds_ago
        with open(self.alive, "w"):
            pass
        os.utime(self.alive, (t, t))

    def add_transcript(self, relative, line_seconds_ago=None, file_seconds_ago=0, text=None):
        """A *.jsonl under the projects folder: a few lines, the last holding a time stamp
        `line_seconds_ago` seconds before now (none when it is None), or `text` as given, whose file
        was last modified `file_seconds_ago` seconds before now."""
        path = os.path.join(self.projects, relative)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        if text is None:
            body = '{"type":"user","message":"hello"}\n'
            if line_seconds_ago is not None:
                body += ('{"type":"assistant","timestamp":"%s","uuid":"u1"}\n'
                         % iso(self.now - line_seconds_ago))
            text = body
        with open(path, "w") as fh:
            fh.write(text)
        t = self.now - file_seconds_ago
        os.utime(path, (t, t))
        return path

    def set_horizon(self, minutes_from_now):
        """Write lease-horizon, in Unix seconds and a line feed; return the seconds."""
        h = self.now + int(minutes_from_now * 60)
        with open(os.path.join(self.state, "lease-horizon"), "w") as fh:
            fh.write("%d\n" % h)
        return h

    def set_horizon_raw(self, text):
        with open(os.path.join(self.state, "lease-horizon"), "w") as fh:
            fh.write(text)

    def calls(self):
        p = os.path.join(self.stubs, "calls")
        if not os.path.exists(p):
            return []
        with open(p) as fh:
            return [ln.strip() for ln in fh if ln.strip()]

    def poweroffs(self):
        return [c for c in self.calls() if "poweroff" in c.split()]

    def clear_calls(self):
        p = os.path.join(self.stubs, "calls")
        if os.path.exists(p):
            os.remove(p)

    def run_check(self, extra_env=None):
        env = {
            "PATH": self.stubs + ":" + SAFE_PATH,
            "HOME": self.root,
            "LC_ALL": "C",
            "TZ": self.tz,
            "AGENTSPACE_IDLE_STATE": self.state,
            "AGENTSPACE_IDLE_CONF": self.conf,
            "AGENTSPACE_ALIVE_FILE": self.alive,
            "AGENTSPACE_IDLE_PROJECTS": self.projects,
        }
        env.update(extra_env or {})
        argv = [SCRIPT]
        if not os.access(SCRIPT, os.X_OK):
            argv = ["bash", SCRIPT]
        r = subprocess.run(argv, env=env, stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           text=True, timeout=60, cwd=self.root)
        self.assertEqual(r.returncode, 0, "The script MUST exit 0: " + r.stdout)
        return r.returncode, r.stdout

    def run_split(self):
        """One run, stdout and stderr apart, for the cases that count lines."""
        env = {
            "PATH": self.stubs + ":" + SAFE_PATH,
            "HOME": self.root,
            "LC_ALL": "C",
            "TZ": self.tz,
            "AGENTSPACE_IDLE_STATE": self.state,
            "AGENTSPACE_IDLE_CONF": self.conf,
            "AGENTSPACE_ALIVE_FILE": self.alive,
            "AGENTSPACE_IDLE_PROJECTS": self.projects,
        }
        argv = [SCRIPT]
        if not os.access(SCRIPT, os.X_OK):
            argv = ["bash", SCRIPT]
        r = subprocess.run(argv, env=env, stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                           text=True, timeout=60, cwd=self.root)
        self.assertEqual(r.returncode, 0, "The script MUST exit 0: " + r.stdout + r.stderr)
        return r.stdout, r.stderr

    def assertLine(self, out, prefix):
        """Assert that one line of the script's output starts with prefix."""
        self.assertTrue(any(ln.startswith(prefix) for ln in out.splitlines()),
                        "Expected a line starting %r in: %s" % (prefix, out))

    def baseline(self):
        """The first run, with no state: it starts this boot's window (the first check's time)."""
        self.clear_calls()
        code, out = self.run_check()
        self.assertEqual(code, 0, out)
        self.assertEqual(self.poweroffs(), [], "The baseline run MUST NOT power off: " + out)
        self.base_ran = True
        self.clear_calls()

    def expected_clock(self, secs):
        env = {"PATH": SAFE_PATH, "TZ": self.tz, "LC_ALL": "C"}
        r = subprocess.run(["date", "-d", "@%d" % secs, "+%-I:%M%P"], env=env,
                           stdout=subprocess.PIPE, text=True, check=True)
        return r.stdout.strip()

    def stale(self):
        """The state of a host with no proof at all but an old boot: this boot started 3 hours ago."""
        self.baseline()
        self.set_boot_seconds_ago(3 * HOUR)


class HorizonRule(IdleCheckBase):
    """D57: past horizon plus grace, with no session, power off whatever the proof of life says."""

    def fresh_run(self):
        self.baseline()
        return self.run_check()

    def test_past_horizon_plus_grace_no_session_powers_off(self):
        self.baseline()
        h = self.set_horizon(-25)  # Horizon 25 minutes ago; grace 15.
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = ("Past lease horizon %s plus 15 min with no session; powering off"
                % self.expected_clock(h))
        self.assertIn(want, out)

    def test_horizon_message_uses_the_grace_from_idle_conf(self):
        with open(self.conf, "w") as fh:
            fh.write(IDLE_CONF.replace("HORIZON_GRACE_MINUTES=15", "HORIZON_GRACE_MINUTES=7"))
        self.baseline()
        h = self.set_horizon(-12)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = ("Past lease horizon %s plus 7 min with no session; powering off"
                % self.expected_clock(h))
        self.assertIn(want, out)

    def test_invalid_grace_falls_back_to_15_with_a_warning(self):
        with open(self.conf, "w") as fh:
            fh.write(IDLE_CONF.replace("HORIZON_GRACE_MINUTES=15", "HORIZON_GRACE_MINUTES=abc"))
        self.baseline()
        h = self.set_horizon(-1000)  # Long past, so the fallback grace is not the question.
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertIn("Invalid HORIZON_GRACE_MINUTES in %s; using 15" % self.conf, out)
        want = ("Past lease horizon %s plus 15 min with no session; powering off"
                % self.expected_clock(h))
        self.assertIn(want, out)

    def test_horizon_time_falls_back_to_the_seconds_when_date_cannot_format_it(self):
        real_date = shutil.which("date", path=SAFE_PATH)
        self.assertTrue(real_date, "The real date MUST be found on the safe path")
        p = os.path.join(self.stubs, "date")
        with open(p, "w") as fh:
            fh.write("#!/bin/bash\n"
                     'case "$1" in -d) case "$2" in @*) exit 1 ;; esac ;; esac\n'
                     'exec "%s" "$@"\n' % real_date)
        os.chmod(p, 0o755)
        self.baseline()
        h = self.set_horizon(-25)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = "Past lease horizon @%d plus 15 min with no session; powering off" % h
        self.assertIn(want, out)

    def test_past_horizon_with_ssh_session_does_not(self):
        self.baseline()
        self.set_horizon(-25)
        self.set_ssh(True)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_past_horizon_with_session_manager_session_does_not(self):
        self.baseline()
        self.set_horizon(-25)
        # A Session Manager session (D78): a worker that holds a connection to sshd.
        self.set_workers(4242)
        self.add_ss_dport(4242)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_past_horizon_with_patch_running_does_not(self):
        # P9 (architect): a running patch run holds off the horizon power-off, as the proof stop's rule does (T8).
        self.baseline()
        self.set_horizon(-25)
        self.set_procs(PATCH_PROC)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Active: Patching")

    def test_inside_the_grace_does_not(self):
        self.baseline()
        self.set_horizon(-5)  # Past the horizon, not past horizon plus 15.
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_horizon_in_the_future_does_not(self):
        self.baseline()
        self.set_horizon(30)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_no_horizon_file_leaves_the_proof_stop_alone(self):
        code, out = self.fresh_run()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_garbage_horizon_is_ignored(self):
        self.baseline()
        self.set_horizon_raw("not a number\n")
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_garbage_horizon_leaves_the_proof_stop_to_power_off(self):
        self.baseline()
        self.set_horizon_raw("not a number\n")
        self.set_last_active(70)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertLine(out, "No proof of life for 70 min (limit 60); powering off")
        self.assertNotIn("Past lease horizon", out)

    def test_empty_horizon_is_ignored(self):
        self.baseline()
        self.set_horizon_raw("")
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_unreadable_horizon_is_ignored(self):
        # A directory where the file belongs cannot be read as one, even by root.
        self.baseline()
        os.mkdir(os.path.join(self.state, "lease-horizon"))
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_a_horizon_in_the_future_does_not_stop_the_proof_stop(self):
        # A live horizon in the future leaves the proof stop alone.
        self.baseline()
        self.set_horizon(30)
        self.set_last_active(70)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertLine(out, "No proof of life for 70 min (limit 60); powering off")
        self.assertNotIn("Past lease horizon", out)


class HorizonParsing(IdleCheckBase):
    """#0192: what counts as a horizon (operator.md: 1 to 15 decimal digits and nothing else).

    Each case lists a horizon that, were it used, is long past (so the horizon rule would power
    off, no session). An ignored one leaves the proof stop, which a fresh boot's proof keeps awake.
    """

    def horizon_run(self, text):
        self.baseline()
        self.set_horizon_raw(text)
        return self.run_check()

    def assertHorizonIgnored(self, out):
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")
        self.assertNotIn("Past lease horizon", out)

    def test_horizon_ending_in_cr_and_lf_is_not_a_usable_horizon(self):
        # Operator.md: a CR makes the first line no horizon, ignored without a word.
        h = self.now - 25 * 60
        code, out = self.horizon_run("%d\r\n" % h)
        self.assertHorizonIgnored(out)

    def test_horizon_ending_in_a_bare_cr_is_not_a_usable_horizon(self):
        h = self.now - 25 * 60
        code, out = self.horizon_run("%d\r" % h)
        self.assertHorizonIgnored(out)

    def test_horizon_ending_in_cr_leaves_the_proof_stop_to_power_off(self):
        # With a CR horizon ignored, the proof stop still stops a host with no proof, with its own line.
        self.baseline()
        self.set_horizon_raw("%d\r\n" % (self.now - 25 * 60))
        self.set_last_active(70)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertLine(out, "No proof of life for 70 min (limit 60); powering off")
        self.assertNotIn("Past lease horizon", out)

    def test_sixteen_digit_horizon_is_not_a_usable_horizon(self):
        # Sixteen digits (leading zeros make it a past time): the first line is 1 to 15 digits.
        code, out = self.horizon_run("0000000000000001\n")
        self.assertHorizonIgnored(out)

    def test_fifteen_digit_horizon_is_a_usable_horizon(self):
        # The control for the 16-digit case: 15 digits is the longest horizon the check reads.
        code, out = self.horizon_run("000000000000001\n")
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = ("Past lease horizon %s plus 15 min with no session; powering off"
                % self.expected_clock(1))
        self.assertIn(want, out)

    def test_horizon_with_no_line_feed_is_a_usable_horizon(self):
        # The control for the CR cases: only the CR makes the line unusable, not a missing LF.
        h = self.now - 25 * 60
        code, out = self.horizon_run("%d" % h)
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = ("Past lease horizon %s plus 15 min with no session; powering off"
                % self.expected_clock(h))
        self.assertIn(want, out)


class HorizonBoundary(IdleCheckBase):
    """#0192: one second before the horizon plus the grace the proof stop applies; at it, D57's does.

    The clock is fixed through a `date +%s` stand-in, so the boundary second is exact.
    """

    def boundary_run(self, seconds_to_bound):
        """Run with the horizon plus the 15 minutes' grace `seconds_to_bound` seconds ahead."""
        self.baseline()
        h = self.now + seconds_to_bound - 15 * 60
        self.set_horizon_raw("%d\n" % h)
        code, out = self.run_check()
        return h, out

    def test_one_second_before_horizon_plus_grace_the_proof_stop_applies(self):
        h, out = self.boundary_run(1)
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")
        self.assertNotIn("Past lease horizon", out)

    def test_at_horizon_plus_grace_the_horizon_rule_applies(self):
        h, out = self.boundary_run(0)
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = ("Past lease horizon %s plus 15 min with no session; powering off"
                % self.expected_clock(h))
        self.assertIn(want, out)

    def test_one_second_after_horizon_plus_grace_the_horizon_rule_applies(self):
        h, out = self.boundary_run(-1)
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = ("Past lease horizon %s plus 15 min with no session; powering off"
                % self.expected_clock(h))
        self.assertIn(want, out)


class DefaultGrace(IdleCheckBase):
    """#0192: with HORIZON_GRACE_MINUTES unset, or no settings file, the grace is 15 minutes."""

    def unset_grace(self):
        with open(self.conf, "w") as fh:
            fh.write("# Nothing set.\n")

    def test_unset_grace_14_minutes_past_horizon_does_not_power_off(self):
        self.unset_grace()
        self.baseline()
        self.set_horizon(-14)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_unset_grace_16_minutes_past_horizon_powers_off_with_15(self):
        self.unset_grace()
        self.baseline()
        h = self.set_horizon(-16)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = ("Past lease horizon %s plus 15 min with no session; powering off"
                % self.expected_clock(h))
        self.assertIn(want, out)
        self.assertNotIn("Invalid HORIZON_GRACE_MINUTES", out)

    def test_missing_settings_file_uses_the_default_grace_of_15(self):
        os.remove(self.conf)
        self.baseline()
        h = self.set_horizon(-16)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = ("Past lease horizon %s plus 15 min with no session; powering off"
                % self.expected_clock(h))
        self.assertIn(want, out)

    def test_missing_settings_file_14_minutes_past_horizon_does_not_power_off(self):
        os.remove(self.conf)
        self.baseline()
        self.set_horizon(-14)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")


class SessionManagerWorker(IdleCheckBase):
    """D78: a worker counts only while it holds an established connection to sshd or has a child.

    Every case is 25 minutes past the horizon (grace 15) so a session is the only
    thing between the host and the horizon power-off.
    """

    def past_horizon(self):
        self.baseline()
        self.set_horizon(-25)
        return self.run_check()

    def assertHeldBySessionManager(self, out):
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def assertPoweredOffByHorizon(self, out):
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertIn("with no session; powering off", out)
        self.assertNotIn("Active: Session Manager session open", out)

    def test_worker_with_an_established_sshd_connection_counts(self):
        self.set_workers(5101)
        self.add_ss_dport(5101)
        code, out = self.past_horizon()
        self.assertHeldBySessionManager(out)

    def test_worker_running_a_shell_counts(self):
        self.set_workers(5102)
        self.add_child(5102, 5103)
        code, out = self.past_horizon()
        self.assertHeldBySessionManager(out)

    def test_worker_with_neither_does_not_count_past_the_horizon(self):
        self.set_workers(5104)
        code, out = self.past_horizon()
        self.assertPoweredOffByHorizon(out)
        self.assertIn("Past lease horizon", out)

    def test_worker_with_neither_does_not_hold_off_the_proof_stop(self):
        self.set_workers(5105)
        self.baseline()
        self.set_last_active(70)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertLine(out, "No proof of life for 70 min (limit 60); powering off")

    def test_worker_with_a_connection_no_longer_holds_off_the_proof_stop(self):
        self.set_workers(5106)
        self.add_ss_dport(5106)
        self.baseline()
        self.set_last_active(70)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertLine(out, "No proof of life for 70 min (limit 60); powering off")

    def test_connection_held_by_another_process_does_not_count_the_worker(self):
        self.set_workers(5107)
        self.add_ss_dport(5108, comm="nc")
        code, out = self.past_horizon()
        self.assertPoweredOffByHorizon(out)

    def test_connection_of_a_longer_pid_does_not_count_a_shorter_worker_pid(self):
        # Worker 42 has no connection; another process, 4242, has one.
        self.set_workers(42)
        self.add_ss_dport(4242, comm="nc")
        code, out = self.past_horizon()
        self.assertPoweredOffByHorizon(out)

    def test_child_of_another_process_does_not_count_the_worker(self):
        self.set_workers(5109)
        self.add_child(5110, 5111)
        code, out = self.past_horizon()
        self.assertPoweredOffByHorizon(out)

    def test_every_worker_is_looked_at_not_only_the_first_for_a_connection(self):
        self.set_workers(5112, 5113)
        self.add_ss_dport(5113)
        code, out = self.past_horizon()
        self.assertHeldBySessionManager(out)

    def test_every_worker_is_looked_at_not_only_the_first_for_a_shell(self):
        self.set_workers(5114, 5115)
        self.add_child(5115, 5116)
        code, out = self.past_horizon()
        self.assertHeldBySessionManager(out)

    def test_two_bare_workers_do_not_count(self):
        self.set_workers(5117, 5118)
        code, out = self.past_horizon()
        self.assertPoweredOffByHorizon(out)

    def test_ssh_session_still_counts_beside_a_bare_worker(self):
        self.set_workers(5119)
        self.set_ssh(True)
        code, out = self.past_horizon()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_ssh_session_alone_still_counts_with_no_worker(self):
        self.set_ssh(True)
        code, out = self.past_horizon()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_patch_run_still_holds_off_beside_a_bare_worker(self):
        self.set_workers(5120)
        self.set_procs(SSM_PROC, PATCH_PROC)
        code, out = self.past_horizon()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Active: Patching")


POWERED_OFF = "No proof of life for %d min (limit 60); powering off"
PROOF_OF = "Proof of life %d min ago (limit 60)"


class ProofStopBoundary(IdleCheckBase):
    """D153 F14, D156 T8: the host powers off when its newest proof is 60 minutes old, at 3600 seconds
    and not at 3599, whichever of the three kinds of proof is the newest. Each case ages this boot's
    start to 3 hours first, so it is not the proof, and fixes the clock, so each second is exact.
    Plants: P-59 (the window 59 minutes), P-61 (61), P-OFF-BY-ONE (the comparison made strict)."""

    def expect_off(self, minutes):
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % minutes])

    def expect_held(self, minutes):
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), [PROOF_OF % minutes])

    def test_a_proof_file_3600_seconds_old_powers_off(self):
        self.stale()
        self.set_alive(3600)
        self.expect_off(60)

    def test_a_proof_file_3599_seconds_old_does_not(self):
        self.stale()
        self.set_alive(3599)
        self.expect_held(59)

    def test_a_proof_file_59_minutes_old_does_not(self):
        self.stale()
        self.set_alive(59 * MINUTE)
        self.expect_held(59)

    def test_a_proof_file_61_minutes_old_powers_off_and_says_61(self):
        self.stale()
        self.set_alive(61 * MINUTE)
        self.expect_off(61)

    def test_a_transcript_line_3600_seconds_old_powers_off(self):
        self.stale()
        self.add_transcript("proj/s1.jsonl", line_seconds_ago=3600)
        self.expect_off(60)

    def test_a_transcript_line_3599_seconds_old_does_not(self):
        self.stale()
        self.add_transcript("proj/s1.jsonl", line_seconds_ago=3599)
        self.expect_held(59)

    def test_this_boots_start_3600_seconds_ago_powers_off(self):
        self.baseline()
        self.set_boot_seconds_ago(3600)
        self.expect_off(60)

    def test_this_boots_start_3599_seconds_ago_does_not(self):
        self.baseline()
        self.set_boot_seconds_ago(3599)
        self.expect_held(59)

    def test_a_proof_stop_prints_exactly_one_line_on_stdout_and_nothing_on_stderr(self):
        self.stale()
        out, err = self.run_split()
        self.assertEqual((out.splitlines(), err), ([POWERED_OFF % 180], ""))


class ProofHeldByATranscript(IdleCheckBase):
    """F11: the newest transcript line of any session, any origin, a subagent's included, is proof.
    The proof file is 2 hours old and this boot started 3 hours ago in each case (self.stale()).
    Plants: T-DROPPED (the transcript read removed), T-ORIGIN (only a line with a human origin mark
    counted), T-SUBAGENT (a subagent's file skipped), T-FUTURE (a time in the future taken as proof),
    L-FOLLOW (a symlink under the folder followed)."""

    def setUp(self):
        super().setUp()
        self.stale()
        self.set_alive(2 * HOUR)

    def held(self, minutes):
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), [PROOF_OF % minutes])

    def off(self, minutes=120):
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % minutes])

    def test_a_line_10_minutes_old_holds_the_host(self):
        self.add_transcript("p/s.jsonl", line_seconds_ago=10 * MINUTE)
        self.held(10)

    def test_a_subagents_transcript_alone_holds_the_host(self):
        self.add_transcript("p/session-1/subagents/agent-a1.jsonl", line_seconds_ago=7 * MINUTE)
        self.held(7)

    def test_the_session_files_own_line_is_not_needed_when_a_subagents_is_newer(self):
        self.add_transcript("p/s.jsonl", line_seconds_ago=40 * MINUTE)
        self.add_transcript("p/s/subagents/agent-b.jsonl", line_seconds_ago=3 * MINUTE)
        self.held(3)

    def test_no_origin_mark_is_needed(self):
        # A line of any origin counts (F11); here none holds the human mark.
        text = ('{"type":"assistant","origin":{"kind":"peer"},"timestamp":"%s"}\n'
                % iso(self.now - 9 * MINUTE))
        self.add_transcript("p/s.jsonl", text=text)
        self.held(9)

    def test_the_latest_time_in_the_file_counts_whatever_its_place(self):
        text = ('{"timestamp":"%s"}\n{"timestamp":"%s"}\n{"timestamp":"%s"}\n'
                % (iso(self.now - 30 * MINUTE), iso(self.now - 4 * MINUTE), iso(self.now - 50 * MINUTE)))
        self.add_transcript("p/s.jsonl", text=text)
        self.held(4)

    def test_a_time_with_no_fraction_counts(self):
        text = '{"timestamp":"%s"}\n' % iso(self.now - 11 * MINUTE, fraction="")
        self.add_transcript("p/s.jsonl", text=text)
        self.held(11)

    def test_a_time_with_nine_fraction_digits_counts(self):
        text = '{"timestamp":"%s"}\n' % iso(self.now - 12 * MINUTE, fraction=".123456789")
        self.add_transcript("p/s.jsonl", text=text)
        self.held(12)

    def test_a_time_is_truncated_to_the_second(self):
        text = '{"timestamp":"%s"}\n' % iso(self.now - 3599, fraction=".999")
        self.add_transcript("p/s.jsonl", text=text)
        self.held(59)

    def test_a_last_line_with_no_line_feed_counts(self):
        text = '{"timestamp":"%s"}' % iso(self.now - 13 * MINUTE)
        self.add_transcript("p/s.jsonl", text=text)
        self.held(13)

    def test_a_file_with_no_timestamp_does_not_hold(self):
        self.add_transcript("p/s.jsonl", line_seconds_ago=None)
        self.off()

    def test_a_file_with_only_malformed_times_does_not_hold(self):
        text = ('{"timestamp":"yesterday"}\n'
                '{"timestamp":"%s"}\n'
                '{"timestamp":"2026-12-11 07:00:00Z"}\n'
                '{"timestamp":"2026-12-11T07:00:00+00:00"}\n'
                '{"timestamp": "%s"}\n'
                '{"timestamp":"2026-13-45T25:61:61Z"}\n'
                % (iso(self.now - 5 * MINUTE).replace("T", "t"), iso(self.now - 5 * MINUTE)))
        self.add_transcript("p/s.jsonl", text=text)
        self.off()

    def test_a_time_more_than_5_minutes_in_the_future_does_not_hold(self):
        self.add_transcript("p/s.jsonl", line_seconds_ago=-(5 * MINUTE + 5))
        self.off()

    def test_a_time_2_minutes_in_the_future_counts_as_now(self):
        self.add_transcript("p/s.jsonl", line_seconds_ago=-(2 * MINUTE))
        self.held(0)

    def test_a_future_time_does_not_hide_an_older_valid_one(self):
        text = ('{"timestamp":"%s"}\n{"timestamp":"%s"}\n'
                % (iso(self.now + 2 * HOUR), iso(self.now - 8 * MINUTE)))
        self.add_transcript("p/s.jsonl", text=text)
        self.held(8)

    def test_a_file_not_modified_within_65_minutes_is_not_read(self):
        # The file is 66 minutes old, though a line in it is 30 minutes old: it is not read.
        self.add_transcript("p/s.jsonl", line_seconds_ago=30 * MINUTE, file_seconds_ago=66 * MINUTE)
        self.off()

    def test_a_file_modified_64_minutes_ago_is_read(self):
        # The control for the case above: the same line, in a file 64 minutes old.
        self.add_transcript("p/s.jsonl", line_seconds_ago=30 * MINUTE, file_seconds_ago=64 * MINUTE)
        self.held(30)

    def test_a_file_that_is_not_jsonl_is_not_read(self):
        self.add_transcript("p/s.txt", line_seconds_ago=5 * MINUTE)
        self.add_transcript("p/s.jsonl.bak", line_seconds_ago=5 * MINUTE)
        self.off()

    def test_a_missing_projects_folder_is_no_proof_and_no_error(self):
        out, err = self.run_split()
        self.assertEqual((out.splitlines(), err), ([POWERED_OFF % 120], ""))
        self.assertEqual(len(self.poweroffs()), 1)

    def test_an_empty_projects_folder_is_no_proof_and_no_error(self):
        os.mkdir(self.projects)
        out, err = self.run_split()
        self.assertEqual((out.splitlines(), err), ([POWERED_OFF % 120], ""))

    def outside_transcript(self):
        """A transcript outside the projects folder, its line 5 minutes old and its file written now:
        proof, were it under the folder. Returns its folder and its path."""
        folder = os.path.join(self.root, "elsewhere")
        os.makedirs(folder, exist_ok=True)
        path = os.path.join(folder, "s.jsonl")
        with open(path, "w") as fh:
            fh.write('{"type":"assistant","timestamp":"%s","uuid":"u1"}\n' % iso(self.now - 5 * MINUTE))
        os.utime(path, (self.now, self.now))
        return folder, path

    def test_a_symlink_to_a_transcript_outside_the_folder_is_not_followed(self):
        # The check runs as root, and the folder is the host user's: a symlink under it MUST NOT lead
        # root to read a file elsewhere (reviewer of #0431, 2026-12-11). Plant: L-FOLLOW (find -L).
        folder, path = self.outside_transcript()
        os.makedirs(os.path.join(self.projects, "p"))
        os.symlink(path, os.path.join(self.projects, "p", "link.jsonl"))
        out, err = self.run_split()
        self.assertEqual((out.splitlines(), err), ([POWERED_OFF % 120], ""))
        self.assertEqual(len(self.poweroffs()), 1)

    def test_a_symlinked_folder_under_the_projects_folder_is_not_followed(self):
        # Plant: L-FOLLOW (find -L).
        folder, path = self.outside_transcript()
        os.mkdir(self.projects)
        os.symlink(folder, os.path.join(self.projects, "linked"))
        out, err = self.run_split()
        self.assertEqual((out.splitlines(), err), ([POWERED_OFF % 120], ""))
        self.assertEqual(len(self.poweroffs()), 1)

    def test_the_same_transcript_under_the_folder_holds_the_host(self):
        # The control for the two cases above: the file they link to is proof when it is in the folder.
        folder, path = self.outside_transcript()
        os.makedirs(os.path.join(self.projects, "p"))
        shutil.copy2(path, os.path.join(self.projects, "p", "s.jsonl"))
        self.held(5)


class ProofHeldByAStamp(IdleCheckBase):
    """F12: the proof file's modification time is proof. Plants: S-DROPPED (the proof file not read),
    S-FUTURE (a time in the future taken as proof)."""

    def setUp(self):
        super().setUp()
        self.stale()

    def test_a_stamp_10_minutes_old_holds_the_host(self):
        self.set_alive(10 * MINUTE)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), [PROOF_OF % 10])

    def test_a_stamp_61_minutes_old_with_no_other_proof_powers_off(self):
        self.set_alive(61 * MINUTE)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 61])

    def test_no_proof_file_is_no_proof_and_no_error(self):
        out, err = self.run_split()
        self.assertEqual((out.splitlines(), err), ([POWERED_OFF % 180], ""))

    def test_a_stamp_more_than_5_minutes_in_the_future_is_not_proof(self):
        self.set_alive(-(5 * MINUTE + 5))
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 180])

    def test_a_stamp_2_minutes_in_the_future_counts_as_now(self):
        self.set_alive(-(2 * MINUTE))
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), [PROOF_OF % 0])

    def test_a_folder_at_the_proof_files_path_is_no_proof(self):
        os.mkdir(self.alive)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 180])

    def test_the_content_of_the_proof_file_is_never_read(self):
        # A file full of the words of a transcript line is still only its time that counts.
        self.set_alive(2 * HOUR)
        with open(self.alive, "w") as fh:
            fh.write('{"timestamp":"%s"}\n' % iso(self.now - 5 * MINUTE))
        t = self.now - 2 * HOUR
        os.utime(self.alive, (t, t))
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 120])


class JustStarted(IdleCheckBase):
    """F11: a host just started is never stopped for want of proof, even with the boot unit failed
    (no proof file) and every other proof days old. The first check of a boot starts its window; the
    checks 5, 30 and 55 minutes after it do not power off, and the one at 60 does. This case is
    required (reviewers watch for it). Plants: B-DROPPED (this boot's start left out of the proof),
    B-EACH-RUN (the start made again at every check)."""

    def old_proofs(self):
        self.set_alive(3 * 24 * HOUR)
        self.add_transcript("p/s.jsonl", line_seconds_ago=3 * 24 * HOUR, file_seconds_ago=60 * MINUTE)
        # The transcript's own file is 60 minutes old, inside the read window, though its line is old.

    def at(self, minutes_after_first):
        self.set_clock(self.first + minutes_after_first * MINUTE)
        self.clear_calls()
        return self.run_check()

    def test_a_fresh_boot_is_not_stopped_before_60_minutes(self):
        self.old_proofs()
        self.first = self.now
        code, out = self.at(0)
        self.assertEqual((self.poweroffs(), out.splitlines()), ([], [PROOF_OF % 0]))
        for minutes in (5, 30, 55):
            code, out = self.at(minutes)
            self.assertEqual((self.poweroffs(), out.splitlines()), ([], [PROOF_OF % minutes]),
                             "%d minutes after this boot's first check" % minutes)
        code, out = self.at(60)
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 60])

    def test_a_fresh_boot_with_no_proof_file_and_no_projects_folder_is_not_stopped_before_60(self):
        # The boot unit failed and no session has run: the boot's start alone holds the host.
        self.first = self.now
        for minutes in (0, 5, 30, 55):
            code, out = self.at(minutes)
            self.assertEqual((self.poweroffs(), out.splitlines()), ([], [PROOF_OF % minutes]))
        code, out = self.at(60)
        self.assertEqual(len(self.poweroffs()), 1, out)

    def test_the_boots_start_is_the_first_check_and_is_not_made_again(self):
        self.first = self.now
        self.at(0)
        with open(os.path.join(self.state, "last-active")) as fh:
            self.assertEqual(fh.read().strip(), str(self.first))
        self.at(20)
        with open(os.path.join(self.state, "last-active")) as fh:
            self.assertEqual(fh.read().strip(), str(self.first))

    def test_a_malformed_record_is_made_again(self):
        with open(os.path.join(self.state, "last-active"), "w") as fh:
            fh.write("soon\n")
        self.first = self.now
        code, out = self.at(0)
        self.assertEqual((self.poweroffs(), out.splitlines()), ([], [PROOF_OF % 0]))
        with open(os.path.join(self.state, "last-active")) as fh:
            self.assertEqual(fh.read().strip(), str(self.first))


class NoLongerHeldBySessionsOrCpu(IdleCheckBase):
    """T8: an SSH session, a Session Manager session and CPU work no longer hold a host off. A patch
    run still does. The proof is 2 hours old and this boot started 3 hours ago. Plants: N-SSH, N-SSM
    (a session restored as a hold), N-PATCH (the patch hold removed)."""

    def setUp(self):
        super().setUp()
        self.stale()
        self.set_alive(2 * HOUR)

    def test_an_ssh_session_does_not_hold_the_host(self):
        self.set_ssh(True)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 120])

    def test_a_session_manager_session_does_not_hold_the_host(self):
        self.set_workers(6101)
        self.add_ss_dport(6101)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 120])

    def test_a_session_manager_shell_does_not_hold_the_host(self):
        self.set_workers(6102)
        self.add_child(6102, 6103)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 120])

    def test_a_patch_run_holds_the_host(self):
        self.set_procs(PATCH_PROC)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), ["Active: Patching"])

    def test_a_patch_run_holds_the_host_beside_a_session(self):
        self.set_procs(PATCH_PROC)
        self.set_ssh(True)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), ["Active: Patching"])

    def test_a_patch_run_holds_a_host_past_its_horizon_too(self):
        self.set_procs(PATCH_PROC)
        self.set_horizon(-120)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), ["Active: Patching"])

    def test_the_check_reads_no_cpu_counters(self):
        # The CPU reading is gone with D11's rule: the script names neither /proc/stat nor the
        # settings that went with it, and nothing but its horizon grace comes from idle.conf.
        with open(SCRIPT, encoding="utf-8") as fh:
            text = fh.read()
        code_lines = [ln for ln in text.split("\n") if not ln.lstrip().startswith("#")]
        code = "\n".join(code_lines)
        for word in ("/proc/stat", "PROC_STAT", "BUSY_CPU_SECONDS", "getconf", "IDLE_MINUTES"):
            self.assertNotIn(word, code)


class SettingsNoLongerRead(IdleCheckBase):
    """T8: the window is a fixed 60 minutes. IDLE_MINUTES and BUSY_CPU_SECONDS, which a host synced
    before this change still holds in idle.conf, are not read. Plant: W-READ (IDLE_MINUTES read)."""

    def test_an_old_idle_minutes_does_not_move_the_window_either_way(self):
        self.stale()
        for value in ("1", "480", "999999999999"):
            with open(self.conf, "w") as fh:
                fh.write("IDLE_MINUTES=%s\nBUSY_CPU_SECONDS=1\nHORIZON_GRACE_MINUTES=15\n" % value)
            self.set_alive(3599)
            code, out = self.run_check()
            self.assertEqual(out.splitlines(), [PROOF_OF % 59], value)
            self.assertEqual(self.poweroffs(), [], value)
            self.set_alive(3600)
            code, out = self.run_check()
            self.assertEqual(out.splitlines(), [POWERED_OFF % 60], value)
            self.assertEqual(len(self.poweroffs()), 1, value)
            self.clear_calls()

    def test_the_shipped_idle_conf_holds_the_grace_alone(self):
        with open(REPO_IDLE_CONF) as fh:
            lines = [ln.strip() for ln in fh if ln.strip() and not ln.lstrip().startswith("#")]
        self.assertEqual(lines, ["HORIZON_GRACE_MINUTES=15"])


class UnreadableProof(IdleCheckBase):
    """D122: the host MUST NOT stop on a guess. A projects folder that exists but cannot be read, or a
    read that fails, counts as proof now and prints `Proof unreadable: <what>` on stderr, naming no
    path but the folder's own. Plants: U-STOP (an unreadable folder read as no proof), U-PATH (a
    transcript's path in the line), U-ONCE (the line printed on the first check only)."""

    def setUp(self):
        super().setUp()
        self.stale()

    def test_a_file_where_the_projects_folder_belongs_counts_as_proof_now(self):
        with open(self.projects, "w") as fh:
            fh.write("not a folder\n")
        out, err = self.run_split()
        self.assertEqual(self.poweroffs(), [])
        self.assertEqual(out.splitlines(), [PROOF_OF % 0])
        self.assertEqual(err.splitlines(), ["Proof unreadable: %s cannot be read as a folder" % self.projects])

    def test_the_line_is_printed_on_every_check_that_counts_it(self):
        """The architect, D156 T-rulings, 2026-12-11: each check prints it, so a folder that stays
        unreadable cannot hold the host up unseen. Plant: U-ONCE (the line printed on the first check only)."""
        with open(self.projects, "w") as fh:
            fh.write("not a folder\n")
        want = ["Proof unreadable: %s cannot be read as a folder" % self.projects]
        for check in (1, 2, 3):
            out, err = self.run_split()
            self.assertEqual(self.poweroffs(), [], "Check %d" % check)
            self.assertEqual(out.splitlines(), [PROOF_OF % 0], "Check %d" % check)
            self.assertEqual(err.splitlines(), want, "Check %d" % check)

    def test_a_projects_folder_with_no_read_access_counts_as_proof_now(self):
        if os.geteuid() == 0:
            self.skipTest("Root reads any folder")
        os.mkdir(self.projects)
        os.chmod(self.projects, 0)
        self.addCleanup(os.chmod, self.projects, 0o755)
        out, err = self.run_split()
        self.assertEqual(self.poweroffs(), [])
        self.assertEqual(out.splitlines(), [PROOF_OF % 0])
        self.assertEqual(err.splitlines(), ["Proof unreadable: %s cannot be read as a folder" % self.projects])

    def test_a_folder_under_the_projects_folder_that_cannot_be_listed_counts_as_proof_now(self):
        if os.geteuid() == 0:
            self.skipTest("Root reads any folder")
        self.add_transcript("p/s.jsonl", line_seconds_ago=None)
        locked = os.path.join(self.projects, "locked")
        os.mkdir(locked)
        os.chmod(locked, 0)
        self.addCleanup(os.chmod, locked, 0o755)
        out, err = self.run_split()
        self.assertEqual(self.poweroffs(), [])
        self.assertEqual(out.splitlines(), [PROOF_OF % 0])
        self.assertEqual(len(err.splitlines()), 1, err)
        self.assertTrue(err.startswith("Proof unreadable: "), err)
        self.assertNotIn("s.jsonl", err)

    def test_a_transcript_that_cannot_be_read_counts_as_proof_now(self):
        if os.geteuid() == 0:
            self.skipTest("Root reads any file")
        path = self.add_transcript("p/secret-session.jsonl", line_seconds_ago=None)
        os.chmod(path, 0)
        self.addCleanup(os.chmod, path, 0o644)
        out, err = self.run_split()
        self.assertEqual(self.poweroffs(), [])
        self.assertEqual(out.splitlines(), [PROOF_OF % 0])
        self.assertEqual(len(err.splitlines()), 1, err)
        self.assertTrue(err.startswith("Proof unreadable: "), err)
        self.assertNotIn("secret-session", err)

    def test_a_readable_folder_prints_nothing_on_stderr(self):
        self.add_transcript("p/s.jsonl", line_seconds_ago=3 * MINUTE)
        out, err = self.run_split()
        self.assertEqual((out.splitlines(), err), ([PROOF_OF % 3], ""))


class SessionsStillHoldTheHorizon(IdleCheckBase):
    """T8 leaves the horizon stop as it was: a session holds it off, whatever the proof says; the
    host then falls to the proof stop. 25 minutes past the horizon (grace 15)."""

    def test_a_session_holds_the_horizon_and_the_proof_stop_then_reads_the_proof(self):
        self.stale()
        self.set_alive(10 * MINUTE)
        self.set_horizon(-25)
        self.set_ssh(True)
        code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), [PROOF_OF % 10])

    def test_no_session_and_fresh_proof_is_still_stopped_by_the_horizon(self):
        self.stale()
        self.set_alive(10 * MINUTE)
        h = self.set_horizon(-25)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(),
                         ["Past lease horizon %s plus 15 min with no session; powering off"
                          % self.expected_clock(h)])

    def test_a_session_past_the_horizon_with_old_proof_stops_at_the_proof_stop(self):
        self.stale()
        self.set_alive(2 * HOUR)
        self.set_horizon(-25)
        self.set_ssh(True)
        code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 120])


REPO_IDLE_CONF = os.path.join(HERE, os.pardir, "system", "idle.conf")


# D138, B2 (#0344): a value that is not all digits, for any of the three settings, is taken as
# missing, so the script's own default holds: 480, 6 and 15, as the Windows check does.
MALFORMED = {
    "empty": "",
    "text": "abc",
    "negative": "-5",
    "negative_one": "-1",
    "decimal": "1.5",
    "signed_positive": "+60",
    "digits_then_text": "60min",
    "padded": "' 60'",
}


def with_setting(name, value):
    """The test's idle.conf text with one setting's value replaced."""
    lines = []
    for line in IDLE_CONF.splitlines():
        lines.append("%s=%s" % (name, value) if line.startswith(name + "=") else line)
    return "\n".join(lines) + "\n"


class MalformedHorizonGrace(IdleCheckBase):
    """D138, B2: a malformed HORIZON_GRACE_MINUTES gives 15, with the existing warning, so 14
    minutes past the horizon does not power off and 16 does (plant: the check's fallback grace
    changed to 0)."""

    def check_with(self, value, minutes_past):
        with open(self.conf, "w") as fh:
            fh.write(with_setting("HORIZON_GRACE_MINUTES", value))
        self.baseline()
        h = self.set_horizon(-minutes_past)
        code, out = self.run_check()
        return h, out


def add_grace_cases():
    for label, value in MALFORMED.items():
        def at_14(self, value=value):
            h, out = self.check_with(value, 14)
            self.assertEqual(self.poweroffs(), [], out)
            self.assertLine(out, "Proof of life")

        def at_16(self, value=value):
            h, out = self.check_with(value, 16)
            self.assertEqual(len(self.poweroffs()), 1, out)
            self.assertIn("Invalid HORIZON_GRACE_MINUTES in %s; using 15" % self.conf, out)
            want = ("Past lease horizon %s plus 15 min with no session; powering off"
                    % self.expected_clock(h))
            self.assertIn(want, out)

        setattr(MalformedHorizonGrace, "test_%s_14_minutes_past_horizon_does_not_power_off" % label,
                at_14)
        setattr(MalformedHorizonGrace, "test_%s_16_minutes_past_horizon_powers_off_with_15" % label,
                at_16)


add_grace_cases()


# E1.0-T01-S03 (#0302; D127, part 3; pin 9 and R3's A1): the idle check reads nothing about memory
# or swap, so a host with a swap file on reads idle as before. Each word is matched whole, so a
# word that only contains one, such as "freed" or "freeze", is not a match.
MEMORY_WORDS = (r"/proc/swaps\b", r"/proc/meminfo\b", r"\bswapon\b", r"\bSwap\b",
                r"\bswappiness\b", r"\bfree\b")


def memory_words_in(text):
    """Each (pattern, line number) at which a line of `text` holds a whole memory or swap word."""
    found = []
    for number, line in enumerate(text.split("\n"), 1):
        for word in MEMORY_WORDS:
            if re.search(word, line):
                found.append((word, number))
    return found


class NoMemoryOrSwap(unittest.TestCase):
    """The idle check names none of /proc/swaps, /proc/meminfo, swapon, Swap, swappiness or free."""

    def test_the_idle_check_names_no_memory_or_swap_word(self):
        # Plant: S-IDLE (the check made to read memory or swap, `free -m` added to it).
        with open(SCRIPT, encoding="utf-8") as fh:
            text = fh.read()
        self.assertEqual(memory_words_in(text), [])

    def test_the_scan_finds_a_planted_line_for_each_word(self):
        # Proof of the scan: each planted line is found by the word it holds.
        planted = {
            r"/proc/swaps\b": "swaps=$(cat /proc/swaps)",
            r"/proc/meminfo\b": "awk '/^MemAvailable/ {print $2}' /proc/meminfo",
            r"\bswapon\b": "swapon --show --noheadings",
            r"\bSwap\b": "grep -c Swap /var/log/x",
            r"\bswappiness\b": "sysctl -n vm.swappiness",
            r"\bfree\b": "free -m | head -n 2",
        }
        self.assertEqual({word: [w for w, _ in memory_words_in(line)]
                          for word, line in planted.items()},
                         {word: [word] for word in planted})

    def test_the_scan_passes_planted_near_misses(self):
        # Proof of the scan: a line that only contains a word is not a match.
        near = ["# The descriptor was freed", "# Freeze the clock", "freely=1", "unfree", "freed",
                "cat /proc/swaps2", "cat /proc/meminfo2", "swapons", "Swapfile", "Swapping",
                "swappinesses", "# Freed memory is not read here"]
        self.assertEqual([memory_words_in(line) for line in near], [[]] * len(near))


if __name__ == "__main__":
    unittest.main()
