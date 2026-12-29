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
folder path, a Codex folder path and a folder of stub commands (ss, pgrep, systemctl, date) put first
on PATH. The real /run, /etc, /var/lib and /home are never read, and `systemctl poweroff` is only
ever a stub that records its arguments. A test MUST NOT print the values of the environment it
builds. Every run of the script sets AGENTSPACE_IDLE_CODEX to the throwaway Codex folder, so no case
MAY ever read the real ~/.codex.

**Codex's work is proof of life too (E1.14-T01-S03, card #0524; D197 L1 to L4).** The classes from
CodexRolloutsHoldTheHost on hold that rule: the rollout files under sessions and archived_sessions
(L1), the thread history (L2, its cases in ThreadHistoryIsProof alone), the line about rollout files
behind the thread history (L3) and nothing else (L4). CodexAndClaudeReads holds what the reads of both
agents share: a NUL byte, many times ahead and a starting folder that is a symlink (the architect's
second change to the story's rules, 2026-12-25). Every rollout line in them is made up.

The clock is fixed: setUp makes `date +%s` answer self.now, so every file time a case sets is exact
to the second and the 60-minute boundary can be shown at 3599 and 3600 seconds.

Every run of the script MUST exit 0, and every case MUST assert the line it expects, so a script that
crashes early cannot pass a case that only looks for the absence of a power-off.

The stubs:
- ss prints nothing, or, when the test asks for an SSH session, one line of it (no header, as
  with `ss -H`, and no state, as with `state established`; a header would read as a session to a script that tests for any output). That is
  its answer to the `sport = :22` form. Asked the `dport = :22` form (D78's seam, with `-p`), it
  prints the lines in its `ss-dport` file, each as `ss -Htnp` prints it, with a
  `users:(("ssm-session-wor",pid=<PID>,fd=<n>))` field, and nothing with no `ss-dport` file. So a
  listed worker holds no connection unless the test gives it one (D78).
- pgrep matches each non-option argument, as an extended regular expression, against the
  names of the "processes" the test lists in the stub folder's `procs` file, and prints one PID a
  line: the lines of the `workers` file when the match is the Session Manager worker and there is
  one, else 4242. `pgrep -P <PID>` prints the second field of each line of the `children` file
  whose first field is that PID, and fails when there is none.
- systemctl records its arguments to `calls`, answers `show --property=ActiveState --value` and `is-active` as systemd does
  for a oneshot unit, and does nothing else: a unit that `procs` holds is `activating`, which is-active ends with 3 for.
  A `unit-state` file holds another state; an empty one makes `show` fail.
- date (only in the cases that need it) fails for `date -d @<secs>`, or answers `date +%s` with the
  number in the stub folder's `now` file, and passes everything else to the real date.
"""

import os
import re
import shutil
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
  echo "0      0      198.51.100.5:22 192.0.2.7:51234"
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
        [ "$quiet" = 1 ] || echo activating
        exit 3
      fi
    done
    [ "$quiet" = 1 ] || echo inactive
    exit 3 ;;
  show)
    if [ "$*" != "show --property=ActiveState --value agentspace-patch.service" ]; then
      echo "systemctl: the stand-in does not know this show" >&2
      exit 2
    fi
    if [ -e "$d/unit-state" ]; then cat "$d/unit-state"; [ -s "$d/unit-state" ]; exit; fi
    if [ -s "$d/procs" ] && grep -Eq -- agentspace-patch "$d/procs"; then echo activating; else echo inactive; fi
    exit 0 ;;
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


def not_a_real_time(unix_seconds):
    """A time stamp in the form the check reads that is no real time: its seconds are 99. It sorts as text
    beside the times of its own minute, so it is not ahead of now when `unix_seconds` is not."""
    return iso(unix_seconds)[:17] + "99Z"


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
        self.codex = os.path.join(self.root, "codex")
        os.mkdir(self.state)
        os.mkdir(self.stubs)
        for name, body in (("ss", SS_STUB), ("pgrep", PGREP_STUB), ("systemctl", SYSTEMCTL_STUB)):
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
            fh.write('0 0 127.0.0.1:%d 127.0.0.1:22 users:(("%s",pid=%d,fd=9))\n' % (40000 + pid % 20000, comm, pid))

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
            fh.write(
                "#!/bin/bash\n"
                'd="$(dirname "$0")"\n'
                'case "$*" in *-d*) ;; *"+%%s") cat "$d/now"; exit 0 ;; esac\n'
                'exec "%s" "$@"\n' % real_date
            )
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
                body += '{"type":"assistant","timestamp":"%s","uuid":"u1"}\n' % iso(self.now - line_seconds_ago)
            text = body
        with open(path, "w") as fh:
            fh.write(text)
        t = self.now - file_seconds_ago
        os.utime(path, (t, t))
        return path

    def add_rollout(self, relative, line_seconds_ago=None, file_seconds_ago=0, folder="sessions", text=None):
        """A made-up rollout file under the Codex folder's sessions (or `folder`): one line holding a
        time stamp `line_seconds_ago` seconds before now (no time when it is None), or `text` as
        given, whose file was last modified `file_seconds_ago` seconds before now."""
        path = os.path.join(self.codex, folder, relative)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        if text is None:
            text = '{"type":"made_up_start","id":"made-up-thread"}\n'
            if line_seconds_ago is not None:
                text += '{"timestamp":"%s","type":"made_up_item","payload":{"id":"made-up-item"}}\n' % iso(
                    self.now - line_seconds_ago
                )
        with open(path, "w") as fh:
            fh.write(text)
        t = self.now - file_seconds_ago
        os.utime(path, (t, t))
        return path

    def add_codex_file(self, relative, seconds_ago=0, text="made up\n"):
        """A file under the Codex folder, last modified `seconds_ago` seconds before now (negative:
        after)."""
        path = os.path.join(self.codex, relative)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as fh:
            fh.write(text)
        t = self.now - seconds_ago
        os.utime(path, (t, t))
        return path

    def add_history(self, seconds_ago=0, name="thread_history_1.sqlite-wal"):
        """A thread history's write-ahead file directly in the Codex folder, not empty. Its content is
        never a time."""
        return self.add_codex_file(name, seconds_ago)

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
            "AGENTSPACE_IDLE_CODEX": self.codex,
        }
        env.update(extra_env or {})
        argv = [SCRIPT]
        if not os.access(SCRIPT, os.X_OK):
            argv = ["bash", SCRIPT]
        r = subprocess.run(
            argv,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            timeout=60,
            cwd=self.root,
        )
        self.assertEqual(r.returncode, 0, "The script MUST exit 0: " + r.stdout)
        return r.returncode, r.stdout

    def run_split(self, sigpipe_ignored=False):
        """One run, stdout and stderr apart, for the cases that count lines. With `sigpipe_ignored` the
        script starts with SIGPIPE ignored, as systemd starts it; a shell sets that and becomes the
        script, so this process keeps its own setting."""
        env = {
            "PATH": self.stubs + ":" + SAFE_PATH,
            "HOME": self.root,
            "LC_ALL": "C",
            "TZ": self.tz,
            "AGENTSPACE_IDLE_STATE": self.state,
            "AGENTSPACE_IDLE_CONF": self.conf,
            "AGENTSPACE_ALIVE_FILE": self.alive,
            "AGENTSPACE_IDLE_PROJECTS": self.projects,
            "AGENTSPACE_IDLE_CODEX": self.codex,
        }
        argv = [SCRIPT]
        if not os.access(SCRIPT, os.X_OK):
            argv = ["bash", SCRIPT]
        if sigpipe_ignored:
            argv = ["/bin/bash", "-c", "trap '' PIPE; exec \"$@\"", "bash"] + argv
        r = subprocess.run(
            argv,
            env=env,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=60,
            cwd=self.root,
        )
        self.assertEqual(r.returncode, 0, "The script MUST exit 0: " + r.stdout + r.stderr)
        return r.stdout, r.stderr

    def assertLine(self, out, prefix):
        """Assert that one line of the script's output starts with prefix."""
        self.assertTrue(
            any(ln.startswith(prefix) for ln in out.splitlines()), "Expected a line starting %r in: %s" % (prefix, out)
        )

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
        r = subprocess.run(
            ["date", "-d", "@%d" % secs, "+%-I:%M%P"], env=env, stdout=subprocess.PIPE, text=True, check=True
        )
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
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = "Past lease horizon %s plus 15 min with no session; powering off" % self.expected_clock(h)
        self.assertIn(want, out)

    def test_horizon_message_uses_the_grace_from_idle_conf(self):
        with open(self.conf, "w") as fh:
            fh.write(IDLE_CONF.replace("HORIZON_GRACE_MINUTES=15", "HORIZON_GRACE_MINUTES=7"))
        self.baseline()
        h = self.set_horizon(-12)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = "Past lease horizon %s plus 7 min with no session; powering off" % self.expected_clock(h)
        self.assertIn(want, out)

    def test_invalid_grace_falls_back_to_15_with_a_warning(self):
        with open(self.conf, "w") as fh:
            fh.write(IDLE_CONF.replace("HORIZON_GRACE_MINUTES=15", "HORIZON_GRACE_MINUTES=abc"))
        self.baseline()
        h = self.set_horizon(-1000)  # Long past, so the fallback grace is not the question.
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertIn("Invalid HORIZON_GRACE_MINUTES in %s; using 15" % self.conf, out)
        want = "Past lease horizon %s plus 15 min with no session; powering off" % self.expected_clock(h)
        self.assertIn(want, out)

    def test_horizon_time_falls_back_to_the_seconds_when_date_cannot_format_it(self):
        real_date = shutil.which("date", path=SAFE_PATH)
        self.assertTrue(real_date, "The real date MUST be found on the safe path")
        p = os.path.join(self.stubs, "date")
        with open(p, "w") as fh:
            fh.write(
                '#!/bin/bash\ncase "$1" in -d) case "$2" in @*) exit 1 ;; esac ;; esac\nexec "%s" "$@"\n' % real_date
            )
        os.chmod(p, 0o755)
        self.baseline()
        h = self.set_horizon(-25)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = "Past lease horizon @%d plus 15 min with no session; powering off" % h
        self.assertIn(want, out)

    def test_past_horizon_with_ssh_session_does_not(self):
        self.baseline()
        self.set_horizon(-25)
        self.set_ssh(True)
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_past_horizon_with_session_manager_session_does_not(self):
        self.baseline()
        self.set_horizon(-25)
        # A Session Manager session (D78): a worker that holds a connection to sshd.
        self.set_workers(4242)
        self.add_ss_dport(4242)
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_past_horizon_with_patch_running_does_not(self):
        # P9 (architect): a running patch run holds off the horizon power-off, as the proof stop's rule does (T8).
        self.baseline()
        self.set_horizon(-25)
        self.set_procs(PATCH_PROC)
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Active: Patching")

    def test_inside_the_grace_does_not(self):
        self.baseline()
        self.set_horizon(-5)  # Past the horizon, not past horizon plus 15.
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_horizon_in_the_future_does_not(self):
        self.baseline()
        self.set_horizon(30)
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_no_horizon_file_leaves_the_proof_stop_alone(self):
        _code, out = self.fresh_run()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_garbage_horizon_is_ignored(self):
        self.baseline()
        self.set_horizon_raw("not a number\n")
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_garbage_horizon_leaves_the_proof_stop_to_power_off(self):
        self.baseline()
        self.set_horizon_raw("not a number\n")
        self.set_last_active(70)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertLine(out, "No proof of life for 70 min (limit 60); powering off")
        self.assertNotIn("Past lease horizon", out)

    def test_empty_horizon_is_ignored(self):
        self.baseline()
        self.set_horizon_raw("")
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_unreadable_horizon_is_ignored(self):
        # A directory where the file belongs cannot be read as one, even by root.
        self.baseline()
        os.mkdir(os.path.join(self.state, "lease-horizon"))
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_a_horizon_in_the_future_does_not_stop_the_proof_stop(self):
        # A live horizon in the future leaves the proof stop alone.
        self.baseline()
        self.set_horizon(30)
        self.set_last_active(70)
        _code, out = self.run_check()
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
        _code, out = self.horizon_run("%d\r\n" % h)
        self.assertHorizonIgnored(out)

    def test_horizon_ending_in_a_bare_cr_is_not_a_usable_horizon(self):
        h = self.now - 25 * 60
        _code, out = self.horizon_run("%d\r" % h)
        self.assertHorizonIgnored(out)

    def test_horizon_ending_in_cr_leaves_the_proof_stop_to_power_off(self):
        # With a CR horizon ignored, the proof stop still stops a host with no proof, with its own line.
        self.baseline()
        self.set_horizon_raw("%d\r\n" % (self.now - 25 * 60))
        self.set_last_active(70)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertLine(out, "No proof of life for 70 min (limit 60); powering off")
        self.assertNotIn("Past lease horizon", out)

    def test_sixteen_digit_horizon_is_not_a_usable_horizon(self):
        # Sixteen digits (leading zeros make it a past time): the first line is 1 to 15 digits.
        _code, out = self.horizon_run("0000000000000001\n")
        self.assertHorizonIgnored(out)

    def test_fifteen_digit_horizon_is_a_usable_horizon(self):
        # The control for the 16-digit case: 15 digits is the longest horizon the check reads.
        _code, out = self.horizon_run("000000000000001\n")
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = "Past lease horizon %s plus 15 min with no session; powering off" % self.expected_clock(1)
        self.assertIn(want, out)

    def test_horizon_with_no_line_feed_is_a_usable_horizon(self):
        # The control for the CR cases: only the CR makes the line unusable, not a missing LF.
        h = self.now - 25 * 60
        _code, out = self.horizon_run("%d" % h)
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = "Past lease horizon %s plus 15 min with no session; powering off" % self.expected_clock(h)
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
        _code, out = self.run_check()
        return h, out

    def test_one_second_before_horizon_plus_grace_the_proof_stop_applies(self):
        _h, out = self.boundary_run(1)
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")
        self.assertNotIn("Past lease horizon", out)

    def test_at_horizon_plus_grace_the_horizon_rule_applies(self):
        h, out = self.boundary_run(0)
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = "Past lease horizon %s plus 15 min with no session; powering off" % self.expected_clock(h)
        self.assertIn(want, out)

    def test_one_second_after_horizon_plus_grace_the_horizon_rule_applies(self):
        h, out = self.boundary_run(-1)
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = "Past lease horizon %s plus 15 min with no session; powering off" % self.expected_clock(h)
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
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_unset_grace_16_minutes_past_horizon_powers_off_with_15(self):
        self.unset_grace()
        self.baseline()
        h = self.set_horizon(-16)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = "Past lease horizon %s plus 15 min with no session; powering off" % self.expected_clock(h)
        self.assertIn(want, out)
        self.assertNotIn("Invalid HORIZON_GRACE_MINUTES", out)

    def test_missing_settings_file_uses_the_default_grace_of_15(self):
        os.remove(self.conf)
        self.baseline()
        h = self.set_horizon(-16)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        want = "Past lease horizon %s plus 15 min with no session; powering off" % self.expected_clock(h)
        self.assertIn(want, out)

    def test_missing_settings_file_14_minutes_past_horizon_does_not_power_off(self):
        os.remove(self.conf)
        self.baseline()
        self.set_horizon(-14)
        _code, out = self.run_check()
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
        _code, out = self.past_horizon()
        self.assertHeldBySessionManager(out)

    def test_worker_running_a_shell_counts(self):
        self.set_workers(5102)
        self.add_child(5102, 5103)
        _code, out = self.past_horizon()
        self.assertHeldBySessionManager(out)

    def test_worker_with_neither_does_not_count_past_the_horizon(self):
        self.set_workers(5104)
        _code, out = self.past_horizon()
        self.assertPoweredOffByHorizon(out)
        self.assertIn("Past lease horizon", out)

    def test_worker_with_neither_does_not_hold_off_the_proof_stop(self):
        self.set_workers(5105)
        self.baseline()
        self.set_last_active(70)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertLine(out, "No proof of life for 70 min (limit 60); powering off")

    def test_worker_with_a_connection_no_longer_holds_off_the_proof_stop(self):
        self.set_workers(5106)
        self.add_ss_dport(5106)
        self.baseline()
        self.set_last_active(70)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertLine(out, "No proof of life for 70 min (limit 60); powering off")

    def test_connection_held_by_another_process_does_not_count_the_worker(self):
        self.set_workers(5107)
        self.add_ss_dport(5108, comm="nc")
        _code, out = self.past_horizon()
        self.assertPoweredOffByHorizon(out)

    def test_connection_of_a_longer_pid_does_not_count_a_shorter_worker_pid(self):
        # Worker 42 has no connection; another process, 4242, has one.
        self.set_workers(42)
        self.add_ss_dport(4242, comm="nc")
        _code, out = self.past_horizon()
        self.assertPoweredOffByHorizon(out)

    def test_child_of_another_process_does_not_count_the_worker(self):
        self.set_workers(5109)
        self.add_child(5110, 5111)
        _code, out = self.past_horizon()
        self.assertPoweredOffByHorizon(out)

    def test_every_worker_is_looked_at_not_only_the_first_for_a_connection(self):
        self.set_workers(5112, 5113)
        self.add_ss_dport(5113)
        _code, out = self.past_horizon()
        self.assertHeldBySessionManager(out)

    def test_every_worker_is_looked_at_not_only_the_first_for_a_shell(self):
        self.set_workers(5114, 5115)
        self.add_child(5115, 5116)
        _code, out = self.past_horizon()
        self.assertHeldBySessionManager(out)

    def test_two_bare_workers_do_not_count(self):
        self.set_workers(5117, 5118)
        _code, out = self.past_horizon()
        self.assertPoweredOffByHorizon(out)

    def test_ssh_session_still_counts_beside_a_bare_worker(self):
        self.set_workers(5119)
        self.set_ssh(True)
        _code, out = self.past_horizon()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_ssh_session_alone_still_counts_with_no_worker(self):
        self.set_ssh(True)
        _code, out = self.past_horizon()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(out, "Proof of life")

    def test_patch_run_still_holds_off_beside_a_bare_worker(self):
        self.set_workers(5120)
        self.set_procs(SSM_PROC, PATCH_PROC)
        _code, out = self.past_horizon()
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
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % minutes])

    def expect_held(self, minutes):
        _code, out = self.run_check()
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
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), [PROOF_OF % minutes])

    def off(self, minutes=120):
        _code, out = self.run_check()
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
        text = '{"type":"assistant","origin":{"kind":"peer"},"timestamp":"%s"}\n' % iso(self.now - 9 * MINUTE)
        self.add_transcript("p/s.jsonl", text=text)
        self.held(9)

    def test_the_latest_time_in_the_file_counts_whatever_its_place(self):
        text = '{"timestamp":"%s"}\n{"timestamp":"%s"}\n{"timestamp":"%s"}\n' % (
            iso(self.now - 30 * MINUTE),
            iso(self.now - 4 * MINUTE),
            iso(self.now - 50 * MINUTE),
        )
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
        text = (
            '{"timestamp":"yesterday"}\n'
            '{"timestamp":"%s"}\n'
            '{"timestamp":"2026-12-11 07:00:00Z"}\n'
            '{"timestamp":"2026-12-11T07:00:00+00:00"}\n'
            '{"timestamp": "%s"}\n'
            '{"timestamp":"%s"}\n'
            % (
                iso(self.now - 5 * MINUTE).replace("T", "t"),
                iso(self.now - 5 * MINUTE),
                not_a_real_time(self.now - 5 * MINUTE),
            )
        )
        self.add_transcript("p/s.jsonl", text=text)
        self.off()

    def test_a_time_more_than_5_minutes_in_the_future_does_not_hold(self):
        self.add_transcript("p/s.jsonl", line_seconds_ago=-(5 * MINUTE + 5))
        self.off()

    def test_a_time_2_minutes_in_the_future_counts_as_now(self):
        self.add_transcript("p/s.jsonl", line_seconds_ago=-(2 * MINUTE))
        self.held(0)

    def test_a_future_time_does_not_hide_an_older_valid_one(self):
        text = '{"timestamp":"%s"}\n{"timestamp":"%s"}\n' % (iso(self.now + 2 * HOUR), iso(self.now - 8 * MINUTE))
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
        _folder, path = self.outside_transcript()
        os.makedirs(os.path.join(self.projects, "p"))
        os.symlink(path, os.path.join(self.projects, "p", "link.jsonl"))
        out, err = self.run_split()
        self.assertEqual((out.splitlines(), err), ([POWERED_OFF % 120], ""))
        self.assertEqual(len(self.poweroffs()), 1)

    def test_a_symlinked_folder_under_the_projects_folder_is_not_followed(self):
        # Plant: L-FOLLOW (find -L).
        folder, _path = self.outside_transcript()
        os.mkdir(self.projects)
        os.symlink(folder, os.path.join(self.projects, "linked"))
        out, err = self.run_split()
        self.assertEqual((out.splitlines(), err), ([POWERED_OFF % 120], ""))
        self.assertEqual(len(self.poweroffs()), 1)

    def test_the_same_transcript_under_the_folder_holds_the_host(self):
        # The control for the two cases above: the file they link to is proof when it is in the folder.
        _folder, path = self.outside_transcript()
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
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), [PROOF_OF % 10])

    def test_a_stamp_61_minutes_old_with_no_other_proof_powers_off(self):
        self.set_alive(61 * MINUTE)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 61])

    def test_no_proof_file_is_no_proof_and_no_error(self):
        out, err = self.run_split()
        self.assertEqual((out.splitlines(), err), ([POWERED_OFF % 180], ""))

    def test_a_stamp_more_than_5_minutes_in_the_future_is_not_proof(self):
        self.set_alive(-(5 * MINUTE + 5))
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 180])

    def test_a_stamp_2_minutes_in_the_future_counts_as_now(self):
        self.set_alive(-(2 * MINUTE))
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), [PROOF_OF % 0])

    def test_a_folder_at_the_proof_files_path_is_no_proof(self):
        os.mkdir(self.alive)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 180])

    def test_the_content_of_the_proof_file_is_never_read(self):
        # A file full of the words of a transcript line is still only its time that counts.
        self.set_alive(2 * HOUR)
        with open(self.alive, "w") as fh:
            fh.write('{"timestamp":"%s"}\n' % iso(self.now - 5 * MINUTE))
        t = self.now - 2 * HOUR
        os.utime(self.alive, (t, t))
        _code, out = self.run_check()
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
        _code, out = self.at(0)
        self.assertEqual((self.poweroffs(), out.splitlines()), ([], [PROOF_OF % 0]))
        for minutes in (5, 30, 55):
            _code, out = self.at(minutes)
            self.assertEqual(
                (self.poweroffs(), out.splitlines()),
                ([], [PROOF_OF % minutes]),
                "%d minutes after this boot's first check" % minutes,
            )
        _code, out = self.at(60)
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 60])

    def test_a_fresh_boot_with_no_proof_file_and_no_projects_folder_is_not_stopped_before_60(self):
        # The boot unit failed and no session has run: the boot's start alone holds the host.
        self.first = self.now
        for minutes in (0, 5, 30, 55):
            _code, out = self.at(minutes)
            self.assertEqual((self.poweroffs(), out.splitlines()), ([], [PROOF_OF % minutes]))
        _code, out = self.at(60)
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
        _code, out = self.at(0)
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
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 120])

    def test_a_session_manager_session_does_not_hold_the_host(self):
        self.set_workers(6101)
        self.add_ss_dport(6101)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 120])

    def test_a_session_manager_shell_does_not_hold_the_host(self):
        self.set_workers(6102)
        self.add_child(6102, 6103)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 120])

    def test_a_patch_run_holds_the_host(self):
        self.set_procs(PATCH_PROC)
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), ["Active: Patching"])

    def test_a_patch_run_holds_the_host_beside_a_session(self):
        self.set_procs(PATCH_PROC)
        self.set_ssh(True)
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), ["Active: Patching"])

    def test_a_patch_run_holds_a_host_past_its_horizon_too(self):
        self.set_procs(PATCH_PROC)
        self.set_horizon(-120)
        _code, out = self.run_check()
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
            _code, out = self.run_check()
            self.assertEqual(out.splitlines(), [PROOF_OF % 59], value)
            self.assertEqual(self.poweroffs(), [], value)
            self.set_alive(3600)
            _code, out = self.run_check()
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
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertEqual(out.splitlines(), [PROOF_OF % 10])

    def test_no_session_and_fresh_proof_is_still_stopped_by_the_horizon(self):
        self.stale()
        self.set_alive(10 * MINUTE)
        h = self.set_horizon(-25)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(
            out.splitlines(),
            ["Past lease horizon %s plus 15 min with no session; powering off" % self.expected_clock(h)],
        )

    def test_a_session_past_the_horizon_with_old_proof_stops_at_the_proof_stop(self):
        self.stale()
        self.set_alive(2 * HOUR)
        self.set_horizon(-25)
        self.set_ssh(True)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)
        self.assertEqual(out.splitlines(), [POWERED_OFF % 120])


# D197 L3 (pin P5): the line a check prints on stderr when Codex's rollout files are behind its thread
# history.
BEHIND = "Codex's rollout files are behind its thread history"

# The two folders of rollout files (L1).
ROLLOUT_FOLDERS = ("sessions", "archived_sessions")

# Where Codex 0.180.0 keeps a day's rollout files, under sessions.
DAY = os.path.join("2026", "12", "25")


class CodexBase(IdleCheckBase):
    """A host with no proof but what a case adds: this boot started 3 hours ago and the proof file is
    2 hours old. held() and off() assert both streams apart, so a case also shows what was not
    printed."""

    def setUp(self):
        super().setUp()
        self.locked = []
        self.stale()
        self.set_alive(2 * HOUR)

    def check(self):
        self.clear_calls()
        out, err = self.run_split()
        return out.splitlines(), err.splitlines()

    def held(self, minutes, err=()):
        out, got = self.check()
        self.assertEqual(self.poweroffs(), [], (out, got))
        self.assertEqual((out, got), ([PROOF_OF % minutes], list(err)))

    def off(self, minutes=120, err=()):
        out, got = self.check()
        self.assertEqual(len(self.poweroffs()), 1, (out, got))
        self.assertEqual((out, got), ([POWERED_OFF % minutes], list(err)))

    def no_codex(self):
        """Remove the Codex folder, or whatever stands at its path, for the next tree of a case. A path
        an earlier tree locked and a failed assertion left locked is unlocked first."""
        for path in self.locked:
            self.unlock(path)
        self.locked = []
        if os.path.islink(self.codex) or os.path.isfile(self.codex):
            os.remove(self.codex)
        elif os.path.isdir(self.codex):
            shutil.rmtree(self.codex)

    def lock(self, path, mode=0):
        """Take a path's permissions away, and give them back before the tree is removed."""
        os.chmod(path, mode)
        self.locked.append(path)
        self.addCleanup(self.unlock, path)

    def unlock(self, path):
        """Give a locked path its permissions back, when it is still there."""
        if os.path.exists(path):
            os.chmod(path, 0o755)


class CodexRolloutsHoldTheHost(CodexBase):
    """L1 (pin P2): the rollout files under sessions and archived_sessions are read by the
    transcripts' rule. Plants: C-DEFAULT (the folder's default named wrong), C-NOREAD (the rollout
    files not read), C-NOARCHIVE (archived_sessions not read), C-DEPTH (only files directly in a
    folder read), C-WINDOW (files of any age read), C-NARROW (a window under 64 minutes), C-AHEAD (a
    time far ahead taken as proof), C-REFUSE (a time a little ahead refused), C-FOLLOW (a symlink
    below a starting folder followed)."""

    def test_the_default_codex_folder_is_the_host_users(self):
        # Pin P1. The script is read, not run: a run with the seam unset would read the real folder.
        # Plant: C-DEFAULT.
        with open(SCRIPT, encoding="utf-8") as fh:
            text = fh.read()
        self.assertTrue(
            "${AGENTSPACE_IDLE_CODEX:-/home/ubuntu/.codex}" in text,
            "The Codex folder MUST default to /home/ubuntu/.codex",
        )

    def test_a_sessions_rollout_file_alone_holds_the_host(self):
        # Plant: C-NOREAD.
        self.add_rollout(os.path.join(DAY, "rollout-made-up-1.jsonl"), line_seconds_ago=10 * MINUTE)
        self.held(10)

    def test_a_subagents_rollout_file_in_the_same_day_folder_holds_the_host(self):
        # A subagent has a file of its own beside its session's. Plants: C-NOREAD, C-DEPTH.
        self.add_rollout(os.path.join(DAY, "rollout-made-up-1.jsonl"), line_seconds_ago=70 * MINUTE)
        self.add_rollout(os.path.join(DAY, "rollout-made-up-2.jsonl"), line_seconds_ago=7 * MINUTE)
        self.held(7)

    def test_an_archived_rollout_file_alone_holds_the_host(self):
        # Plant: C-NOARCHIVE.
        self.add_rollout("rollout-made-up-3.jsonl", line_seconds_ago=8 * MINUTE, folder="archived_sessions")
        self.held(8)

    def test_the_newest_line_of_both_folders_and_claude_code_counts(self):
        # Plants: C-NOREAD, C-NOARCHIVE.
        self.add_transcript("p/s.jsonl", line_seconds_ago=40 * MINUTE)
        self.add_rollout(os.path.join(DAY, "rollout-made-up-1.jsonl"), line_seconds_ago=20 * MINUTE)
        self.add_rollout("rollout-made-up-3.jsonl", line_seconds_ago=6 * MINUTE, folder="archived_sessions")
        self.held(6)
        self.add_transcript("p/s.jsonl", line_seconds_ago=2 * MINUTE)
        self.held(2)

    def test_a_line_3599_seconds_old_holds_and_one_3600_old_does_not(self):
        # Plants: C-NOREAD, C-NOARCHIVE.
        for folder in ROLLOUT_FOLDERS:
            with self.subTest(folder=folder):
                self.no_codex()
                self.add_rollout("rollout-made-up-1.jsonl", line_seconds_ago=3599, folder=folder)
                self.held(59)
                self.add_rollout("rollout-made-up-1.jsonl", line_seconds_ago=3600, folder=folder)
                self.off(60)

    def test_a_file_not_modified_within_65_minutes_is_not_read(self):
        # Plant: C-WINDOW.
        for folder in ROLLOUT_FOLDERS:
            with self.subTest(folder=folder):
                self.no_codex()
                self.add_rollout(
                    "rollout-made-up-1.jsonl", line_seconds_ago=30 * MINUTE, file_seconds_ago=66 * MINUTE, folder=folder
                )
                self.off()

    def test_a_file_modified_64_minutes_ago_is_read(self):
        # The control for the case above. Plants: C-NARROW, C-NOARCHIVE.
        for folder in ROLLOUT_FOLDERS:
            with self.subTest(folder=folder):
                self.no_codex()
                self.add_rollout(
                    "rollout-made-up-1.jsonl", line_seconds_ago=30 * MINUTE, file_seconds_ago=64 * MINUTE, folder=folder
                )
                self.held(30)

    def test_a_time_2_minutes_in_the_future_counts_as_now(self):
        # Plant: C-REFUSE.
        self.add_rollout("rollout-made-up-1.jsonl", line_seconds_ago=-(2 * MINUTE))
        self.held(0)

    def test_a_time_300_seconds_in_the_future_counts_and_one_301_does_not(self):
        # Plant: C-AHEAD.
        self.add_rollout("rollout-made-up-1.jsonl", line_seconds_ago=-300)
        self.held(0)
        self.add_rollout("rollout-made-up-1.jsonl", line_seconds_ago=-301)
        self.off()

    def test_a_future_time_does_not_hide_an_older_valid_one(self):
        # Plant: C-AHEAD.
        text = '{"timestamp":"%s"}\n{"timestamp":"%s"}\n' % (iso(self.now + 2 * HOUR), iso(self.now - 8 * MINUTE))
        self.add_rollout("rollout-made-up-1.jsonl", text=text)
        self.held(8)

    def outside_rollout(self):
        """A folder outside the Codex folder holding a rollout file, its line 5 minutes old and its
        file written now: proof, were it in a rollout folder. Returns the folder and the file."""
        folder = os.path.join(self.root, "elsewhere")
        os.makedirs(folder, exist_ok=True)
        path = os.path.join(folder, "rollout-made-up-9.jsonl")
        with open(path, "w") as fh:
            fh.write('{"timestamp":"%s","type":"made_up_item"}\n' % iso(self.now - 5 * MINUTE))
        os.utime(path, (self.now, self.now))
        return folder, path

    def test_a_symlink_to_a_rollout_file_is_not_followed(self):
        # The check runs as root, and the folder is the host user's. Plant: C-FOLLOW.
        _outside, path = self.outside_rollout()
        for folder in ROLLOUT_FOLDERS:
            with self.subTest(folder=folder):
                self.no_codex()
                os.makedirs(os.path.join(self.codex, folder, DAY))
                os.symlink(path, os.path.join(self.codex, folder, DAY, "rollout-link.jsonl"))
                self.off()

    def test_a_symlinked_folder_under_a_rollout_folder_is_not_followed(self):
        # Plant: C-FOLLOW.
        outside, _path = self.outside_rollout()
        for folder in ROLLOUT_FOLDERS:
            with self.subTest(folder=folder):
                self.no_codex()
                os.makedirs(os.path.join(self.codex, folder))
                os.symlink(outside, os.path.join(self.codex, folder, "linked"))
                self.off()

    def test_the_same_rollout_file_in_the_folder_holds_the_host(self):
        # The control for the symlink cases above. Plant: C-NOREAD.
        _outside, path = self.outside_rollout()
        os.makedirs(os.path.join(self.codex, "sessions", DAY))
        shutil.copy2(path, os.path.join(self.codex, "sessions", DAY, "rollout-made-up-9.jsonl"))
        self.held(5)

    def test_a_folder_named_like_a_rollout_file_is_not_read_as_one(self):
        # Only a regular file is read, so a folder named *.jsonl is neither proof nor unreadable.
        # Plant: C-FOLLOW (-type f dropped).
        os.makedirs(os.path.join(self.codex, "sessions", "a-folder.jsonl"))
        self.off()


class AnIdleCodexDoesNotHold(CodexBase):
    """L4 (pin P6): an idle Codex writes its log, its model list and more for ever, and none of it is
    proof. Each file is in a tree of its own, written now, and holds a fresh time, so a check that
    reads it is caught by the file's name. The thread history's main file is one of them: Codex was
    seen to write it while idle (the idle watch of 2026-12-25). Plants: C-LOGS (logs_2.sqlite*
    counted), C-ANYSQLITE (any *.sqlite* counted), C-SHM (the thread history's -shm counted), C-HMAIN
    (the thread history's main file counted), C-ROOTJSONL (a *.jsonl directly in the Codex folder
    read), C-ALLFILES (any file under the rollout folders read)."""

    NOT_PROOF = (
        "logs_2.sqlite",
        "logs_2.sqlite-wal",
        "logs_2.sqlite-shm",
        "models_cache.json",
        "state_5.sqlite",
        "state_5.sqlite-wal",
        "history.jsonl",
        "rollout-outside-its-folders.jsonl",
        "thread_history_1.sqlite-shm",
        os.path.join("log", "codex-tui.log"),
        os.path.join("log", "codex-app-server.jsonl"),
        os.path.join("sessions", DAY, "rollout-made-up-1.json"),
        os.path.join("sessions", DAY, "rollout-made-up-1.jsonl.zst"),
        os.path.join("archived_sessions", "rollout-made-up-1.jsonl.bak"),
        "thread_history_1.sqlite",
        "thread_history_1.sqlite-journal",
    )

    def test_nothing_else_under_the_codex_folder_is_proof(self):
        # Plants: C-LOGS, C-ANYSQLITE, C-SHM, C-HMAIN, C-ROOTJSONL, C-ALLFILES, each caught by the
        # file's name.
        for relative in self.NOT_PROOF:
            with self.subTest(file=relative):
                self.no_codex()
                self.add_codex_file(relative, text='{"timestamp":"%s"}\n' % iso(self.now - 5 * MINUTE))
                self.off()

    def test_all_of_them_at_once_are_not_proof(self):
        # An idle Codex as it lies on a host, with its rollout folders and an old session. Plants:
        # C-LOGS, C-ANYSQLITE, C-SHM, C-HMAIN, C-ROOTJSONL, C-ALLFILES.
        for relative in self.NOT_PROOF:
            self.add_codex_file(relative, text='{"timestamp":"%s"}\n' % iso(self.now - 5 * MINUTE))
        self.add_rollout(
            os.path.join(DAY, "rollout-made-up-old.jsonl"), line_seconds_ago=2 * HOUR, file_seconds_ago=2 * HOUR
        )
        self.off()


class UnreadableCodex(CodexBase):
    """D122 (pin P2 and P4): a Codex folder or file that exists and cannot be read counts as proof
    now, with a `Proof unreadable:` line that names the folder and no file in it. Plants: C-UNREAD (an
    unreadable rollout folder or file read as no proof), C-UNREADCODEX (an unreadable Codex folder
    read as no proof), C-UPATH (a rollout file's name in the line)."""

    def setUp(self):
        super().setUp()
        if os.geteuid() == 0:
            self.skipTest("Root reads any folder and any file")

    def assertUnreadable(self, folder):
        out, err = self.check()
        self.assertEqual(self.poweroffs(), [], (out, err))
        self.assertEqual(out, [PROOF_OF % 0], err)
        self.assertEqual(len(err), 1, err)
        self.assertTrue(err[0].startswith("Proof unreadable: "), err)
        self.assertIn(folder, err[0])
        self.assertNotIn("rollout-secret", err[0])

    def test_a_rollout_folder_with_no_access_counts_as_proof_now(self):
        # Plant: C-UNREAD.
        for name in ROLLOUT_FOLDERS:
            with self.subTest(folder=name):
                self.no_codex()
                folder = os.path.join(self.codex, name)
                os.makedirs(folder)
                self.lock(folder)
                self.assertUnreadable(folder)
                os.chmod(folder, 0o755)

    def test_a_day_folder_that_cannot_be_listed_counts_as_proof_now(self):
        # Plant: C-UNREAD.
        for name in ROLLOUT_FOLDERS:
            with self.subTest(folder=name):
                self.no_codex()
                day = os.path.join(self.codex, name, DAY)
                os.makedirs(day)
                self.lock(day)
                self.assertUnreadable(os.path.join(self.codex, name))
                os.chmod(day, 0o755)

    def test_a_rollout_file_that_cannot_be_read_counts_as_proof_now(self):
        # Plants: C-UNREAD, C-UPATH.
        for name in ROLLOUT_FOLDERS:
            with self.subTest(folder=name):
                self.no_codex()
                path = self.add_rollout("rollout-secret.jsonl", line_seconds_ago=None, folder=name)
                self.lock(path)
                self.assertUnreadable(os.path.join(self.codex, name))

    def test_an_unreadable_file_too_old_to_be_read_is_not_a_read_that_failed(self):
        # The control: a file outside the window is not opened. Plant: C-WINDOW.
        path = self.add_rollout("rollout-secret.jsonl", line_seconds_ago=None, file_seconds_ago=66 * MINUTE)
        self.lock(path)
        self.off()

    def test_a_codex_folder_that_cannot_be_read_counts_as_proof_now(self):
        # No access at all, listing alone refused, and entering alone refused. Plant: C-UNREADCODEX.
        for mode in (0, 0o111, 0o444):
            with self.subTest(mode=oct(mode)):
                self.no_codex()
                os.makedirs(os.path.join(self.codex, "sessions"))
                self.lock(self.codex, mode)
                out, err = self.check()
                self.assertEqual(self.poweroffs(), [], (out, err))
                self.assertEqual(out, [PROOF_OF % 0], err)
                self.assertTrue(err, "A `Proof unreadable:` line MUST be printed")
                for line in err:
                    self.assertTrue(line.startswith("Proof unreadable: "), err)
                    self.assertIn(self.codex, line)
                os.chmod(self.codex, 0o755)

    def test_the_line_is_printed_on_every_check_that_counts_it(self):
        # Plant: C-UNREAD.
        folder = os.path.join(self.codex, "sessions")
        os.makedirs(folder)
        self.lock(folder)
        for check in (1, 2, 3):
            with self.subTest(check=check):
                self.assertUnreadable(folder)


class CodexUnknownForms(CodexBase):
    """A4 (pin P3): Codex is updated at every boot, so a form the check does not know proves nothing,
    prints nothing and never ends the check. Claude Code's transcript, 45 minutes old, still holds the
    host in each case, which shows the check ran to its end. Plants: C-NONFOLDER (something other than
    a folder counted as proof now), C-LOOSE (a time with a space or an offset read)."""

    def setUp(self):
        super().setUp()
        self.add_transcript("p/s.jsonl", line_seconds_ago=45 * MINUTE)

    def test_a_rollout_file_holding_only_unknown_forms_proves_nothing(self):
        # Each form is 5 minutes old, so a check that reads one of them says 5. Plant: C-LOOSE.
        t = self.now - 5 * MINUTE
        stamp = iso(t)
        forms = {
            "a space in place of T": '{"timestamp":"%s"}\n' % stamp.replace("T", " "),
            "an offset in place of Z": '{"timestamp":"%s"}\n' % (stamp[:-1] + "+00:00"),
            "an epoch number": '{"timestamp":%d}\n' % t,
            "an epoch in quotes": '{"timestamp":"%d"}\n' % t,
            "words": '{"timestamp":"five minutes ago"}\n',
            "a time that is none": '{"timestamp":"%s"}\n' % not_a_real_time(t),
            "another key": '{"time_stamp":"%s","ts":"%s"}\n' % (stamp, stamp),
            "no JSON at all": "\x00\x01 made up bytes \xff\n",
        }
        for label, text in forms.items():
            with self.subTest(form=label):
                self.no_codex()
                self.add_rollout(os.path.join(DAY, "rollout-made-up-1.jsonl"), text=text)
                self.held(45)

    def test_something_other_than_a_folder_at_a_rollout_folders_path_is_no_proof(self):
        # Plant: C-NONFOLDER.
        for name in ROLLOUT_FOLDERS:
            with self.subTest(folder=name):
                self.no_codex()
                self.add_codex_file(name, text='{"timestamp":"%s"}\n' % iso(self.now - 5 * MINUTE))
                self.held(45)

    def test_something_other_than_a_folder_at_the_codex_folders_path_is_no_proof(self):
        # Plant: C-NONFOLDER. Claude Code's own path keeps its rule: UnreadableProof.
        with open(self.codex, "w") as fh:
            fh.write('{"timestamp":"%s"}\n' % iso(self.now - 5 * MINUTE))
        self.held(45)

    def test_a_link_to_other_than_a_folder_at_a_codex_path_is_no_proof(self):
        # A dangling symlink, or one to a file, is what a non-folder is. Plant: C-NONFOLDER.
        file = os.path.join(self.root, "a-file")
        with open(file, "w") as fh:
            fh.write("made up\n")
        for label, target in (("dangling", os.path.join(self.root, "nothing-there")), ("a file", file)):
            for name in ("", "sessions", "archived_sessions"):
                with self.subTest(target=label, path=name or "the codex folder"):
                    self.no_codex()
                    path = os.path.join(self.codex, name) if name else self.codex
                    if name:
                        os.mkdir(self.codex)
                    os.symlink(target, path)
                    self.held(45)

    def test_a_history_time_before_1970_proves_nothing(self):
        # A time the check does not know as a number of seconds proves nothing and ends no check.
        # Plant: C-BADTIME (a file's time used before it is seen to be digits).
        path = self.add_history()
        os.utime(path, (-100, -100))
        self.held(45)


class NoCodexFolder(CodexBase):
    """Pin P7: with no Codex folder, both streams are what they were. Plant: C-MISSING (a missing
    folder counted as unreadable)."""

    def test_with_no_codex_folder_an_old_host_powers_off_as_before(self):
        # Plant: C-MISSING.
        self.assertFalse(os.path.lexists(self.codex))
        self.off()

    def test_with_no_codex_folder_claude_codes_work_holds_as_before(self):
        # Plant: C-MISSING.
        self.add_transcript("p/s.jsonl", line_seconds_ago=3 * MINUTE)
        self.held(3)

    def test_an_empty_codex_folder_says_nothing(self):
        # Plant: C-MISSING (its missing rollout folders counted).
        os.mkdir(self.codex)
        self.off()

    def test_empty_rollout_folders_say_nothing(self):
        # Plant: C-EMPTY (a folder with no rollout file counted as unreadable).
        for name in ROLLOUT_FOLDERS:
            os.makedirs(os.path.join(self.codex, name, DAY))
        self.off()


class CodexAndClaudeReads(CodexBase):
    """What the reads of Claude Code's transcripts and of Codex's rollout files share (the architect's
    second change to the story's rules, R1 to R3). A NUL byte does not hide a file's times; times more
    than 5 minutes ahead are dropped before the newest 50 are counted; and a starting folder
    (~/.claude/projects, ~/.codex, ~/.codex/sessions, ~/.codex/archived_sessions) may itself be a
    symlink to a folder, while no symlink below it is followed. Plants: C-TEXT (grep without -a),
    C-COUNT (the times ahead dropped after they are counted), C-NOH (find without -H), C-STARTCODEX,
    C-STARTFOLDER and C-STARTPROJECTS (a starting folder that is a symlink refused), C-FOLLOW (a
    symlink below one followed), C-NOTREAL (a time that is not a real one ends the check), C-BREAK (it
    ends the reading), C-ONE (the newest time alone looked at, not the newest 50), C-SORTERR (sort's
    stderr kept)."""

    SOURCES = ("projects",) + ROLLOUT_FOLDERS

    def folder_of(self, source):
        return self.projects if source == "projects" else os.path.join(self.codex, source)

    def put(self, source, name, text):
        """A file of `source` (Claude Code's projects folder or a rollout folder), written now."""
        if source == "projects":
            return self.add_transcript(os.path.join("p", name), text=text)
        return self.add_rollout(name, folder=source, text=text)

    def fresh_tree(self):
        self.no_codex()
        if os.path.islink(self.projects):
            os.remove(self.projects)
        else:
            shutil.rmtree(self.projects, ignore_errors=True)

    def line(self, seconds_ago):
        return '{"timestamp":"%s","type":"made_up_item"}\n' % iso(self.now - seconds_ago)

    def test_a_nul_byte_in_the_line_of_the_only_fresh_time_does_not_hide_it(self):
        # Plant: C-TEXT.
        stamp = iso(self.now - 5 * MINUTE)
        for source in self.SOURCES:
            for label, text in (
                ("before", '{"text":"a\x00b","timestamp":"%s"}\n' % stamp),
                ("after", '{"timestamp":"%s","text":"a\x00b"}\n' % stamp),
            ):
                with self.subTest(source=source, nul=label):
                    self.fresh_tree()
                    self.put(source, "made-up.jsonl", text)
                    self.held(5)

    def test_a_nul_byte_in_another_line_does_not_hide_the_fresh_time(self):
        # Plant: C-TEXT.
        for source in self.SOURCES:
            with self.subTest(source=source):
                self.fresh_tree()
                self.put(
                    source, "made-up.jsonl", self.line(70 * MINUTE) + '{"text":"\x00\x00"}\n' + self.line(5 * MINUTE)
                )
                self.held(5)

    def times_ahead(self):
        """51 different times, each more than 5 minutes ahead, so each sorts before a valid one."""
        return "".join(self.line(-(10 * MINUTE + i)) for i in range(51))

    def test_51_times_ahead_in_the_same_file_do_not_hide_a_valid_one(self):
        # Plant: C-COUNT.
        for source in self.SOURCES:
            with self.subTest(source=source):
                self.fresh_tree()
                self.put(source, "made-up.jsonl", self.line(8 * MINUTE) + self.times_ahead())
                self.held(8)

    def test_51_times_ahead_in_another_file_do_not_hide_a_valid_one(self):
        # Plant: C-COUNT.
        for source in self.SOURCES:
            with self.subTest(source=source):
                self.fresh_tree()
                self.put(source, "made-up-ahead.jsonl", self.times_ahead())
                self.put(source, "made-up.jsonl", self.line(8 * MINUTE))
                self.held(8)

    def test_a_time_that_is_not_real_does_not_hide_an_older_valid_one(self):
        # It is newer than the valid one, so it is looked at first. Plants: C-NOTREAL, C-BREAK, C-ONE.
        bad = '{"timestamp":"%s"}\n' % not_a_real_time(self.now - 5 * MINUTE)
        for source in self.SOURCES:
            with self.subTest(source=source):
                self.fresh_tree()
                self.put(source, "made-up.jsonl", self.line(8 * MINUTE) + bad)
                self.held(8)

    def test_many_different_seconds_print_nothing_on_stderr(self):
        # The loop stops reading at the first good time, far before the 400,000 bytes sort has to write,
        # which is more than a pipe holds. Plant: C-SORTERR.
        text = "".join(self.line(5 * MINUTE + i) for i in range(20000))
        for source in self.SOURCES:
            with self.subTest(source=source):
                self.fresh_tree()
                self.put(source, "made-up.jsonl", text)
                self.clear_calls()
                out, err = self.run_split(sigpipe_ignored=True)
                self.assertEqual(self.poweroffs(), [], (out, err))
                self.assertEqual((out, err), (PROOF_OF % 5 + "\n", ""))

    def link_in_place_of(self, path):
        """Move a starting folder away and put a symlink to it at its path."""
        real = os.path.join(self.root, "real-" + os.path.basename(path))
        shutil.rmtree(real, ignore_errors=True)
        os.rename(path, real)
        os.symlink(real, path)
        return real

    def test_a_starting_folder_that_is_a_symlink_is_read(self):
        # Plants: C-NOH, C-STARTFOLDER, C-STARTPROJECTS.
        for source in self.SOURCES:
            with self.subTest(source=source):
                self.fresh_tree()
                self.put(source, "made-up.jsonl", self.line(5 * MINUTE))
                self.link_in_place_of(self.folder_of(source))
                self.held(5)

    def test_a_codex_folder_that_is_a_symlink_is_read(self):
        # Plant: C-STARTCODEX.
        for source in ROLLOUT_FOLDERS:
            with self.subTest(source=source):
                self.fresh_tree()
                self.put(source, "made-up.jsonl", self.line(5 * MINUTE))
                self.link_in_place_of(self.codex)
                self.held(5)

    def test_a_symlink_below_a_starting_folder_that_is_one_is_not_followed(self):
        # The starting folder is followed and nothing under it: the file's link and the folder's link
        # both lead to a fresh time. Plant: C-FOLLOW.
        elsewhere = os.path.join(self.root, "elsewhere")
        os.makedirs(elsewhere)
        with open(os.path.join(elsewhere, "made-up.jsonl"), "w") as fh:
            fh.write(self.line(5 * MINUTE))
        for source in self.SOURCES:
            with self.subTest(source=source):
                self.fresh_tree()
                folder = self.folder_of(source)
                os.makedirs(folder)
                os.symlink(os.path.join(elsewhere, "made-up.jsonl"), os.path.join(folder, "link.jsonl"))
                os.symlink(elsewhere, os.path.join(folder, "linked"))
                self.link_in_place_of(folder)
                self.off()

    def test_a_starting_folder_linked_to_one_that_cannot_be_read_counts_as_proof_now(self):
        # Plant: C-STARTFOLDER (the link refused, so nothing is said).
        if os.geteuid() == 0:
            self.skipTest("Root reads any folder")
        for source in self.SOURCES:
            with self.subTest(source=source):
                self.fresh_tree()
                folder = self.folder_of(source)
                os.makedirs(folder)
                self.lock(self.link_in_place_of(folder))
                self.held(0, err=["Proof unreadable: %s cannot be read as a folder" % folder])

    def test_claude_codes_link_to_other_than_a_folder_keeps_its_rule(self):
        # Claude Code's path, unlike Codex's, counts a dangling link or a link to a file as proof now.
        # Plant: C-CLAUDERULE (such a link taken for a missing folder).
        file = os.path.join(self.root, "a-file")
        with open(file, "w") as fh:
            fh.write("made up\n")
        for label, target in (("dangling", os.path.join(self.root, "nothing-there")), ("a file", file)):
            with self.subTest(target=label):
                self.fresh_tree()
                os.symlink(target, self.projects)
                self.held(0, err=["Proof unreadable: %s cannot be read as a folder" % self.projects])


class ThreadHistoryIsProof(CodexBase):
    """L2 (pin P4, as the architect changed it after the idle watch of 2026-12-25): the newest
    modification time of a non-empty thread_history*.sqlite-wal, a regular file directly in the Codex
    folder, is proof, so a working session still proves life if Codex's rollout files move. The main
    file and the -shm are not read, and an empty -wal, which a program that only reads the database
    makes, is no proof. These cases are L2's alone: they read stdout, and take or leave L3's line on
    stderr, which BehindTheThreadHistory holds. Plants: C-NOHISTORY (the history not proof), C-HMAIN
    (the main file counted), C-HEMPTY (an empty -wal counted), C-ONENAME (thread_history_1 alone),
    C-HAHEAD (a time far ahead taken as proof), C-HREFUSE (a time a little ahead refused), C-HFOLLOW
    (a symlink read), C-HDEPTH (a subfolder searched)."""

    def proof(self, minutes):
        out, err = self.check()
        self.assertEqual(self.poweroffs(), [], (out, err))
        self.assertEqual(out, [PROOF_OF % minutes], err)
        self.assertEqual([ln for ln in err if ln != BEHIND], [])

    def no_proof(self, minutes=120):
        out, err = self.check()
        self.assertEqual(len(self.poweroffs()), 1, (out, err))
        self.assertEqual(out, [POWERED_OFF % minutes], err)
        self.assertEqual([ln for ln in err if ln != BEHIND], [])

    def test_a_wal_of_any_number_holds_the_host(self):
        # Plants: C-NOHISTORY, C-ONENAME.
        for name in ("thread_history_1.sqlite-wal", "thread_history_2.sqlite-wal", "thread_history_12.sqlite-wal"):
            with self.subTest(file=name):
                self.no_codex()
                self.add_history(10 * MINUTE, name)
                self.proof(10)

    def test_a_wal_of_one_byte_holds_the_host(self):
        # Not empty is enough. Plant: C-NOHISTORY.
        self.add_codex_file("thread_history_1.sqlite-wal", 10 * MINUTE, text="x")
        self.proof(10)

    def test_an_empty_wal_is_no_proof(self):
        # SQLite makes one when a program opens the database and only reads it. Plant: C-HEMPTY.
        self.add_codex_file("thread_history_1.sqlite-wal", 0, text="")
        self.no_proof()

    def test_the_main_file_and_the_shm_are_no_proof(self):
        # Codex was seen to write the main file while idle. Plant: C-HMAIN.
        for name in ("thread_history_1.sqlite", "thread_history_2.sqlite", "thread_history_1.sqlite-shm"):
            with self.subTest(file=name):
                self.no_codex()
                self.add_history(0, name)
                self.no_proof()

    def test_a_newer_main_file_does_not_move_an_older_wals_time(self):
        # Plant: C-HMAIN.
        self.add_history(40 * MINUTE)
        self.add_history(0, "thread_history_1.sqlite")
        self.proof(40)

    def test_3599_seconds_holds_and_3600_does_not(self):
        # Plant: C-NOHISTORY.
        self.add_history(3599)
        self.proof(59)
        self.add_history(3600)
        self.no_proof(60)

    def test_the_newest_history_file_counts(self):
        # Plants: C-NOHISTORY, C-ONENAME.
        self.add_history(50 * MINUTE, "thread_history_1.sqlite-wal")
        self.add_history(4 * MINUTE, "thread_history_2.sqlite-wal")
        self.proof(4)

    def test_a_history_300_seconds_ahead_counts_as_now_and_301_does_not(self):
        # Plants: C-HAHEAD, C-HREFUSE.
        self.add_history(-(2 * MINUTE))
        self.proof(0)
        self.add_history(-300)
        self.proof(0)
        self.add_history(-301)
        self.no_proof()

    def test_a_history_far_ahead_does_not_hide_an_older_valid_one(self):
        # Plant: C-HAHEAD.
        self.add_history(-2 * HOUR, "thread_history_1.sqlite-wal")
        self.add_history(8 * MINUTE, "thread_history_2.sqlite-wal")
        self.proof(8)

    def test_a_history_in_a_subfolder_is_no_proof(self):
        # Plant: C-HDEPTH.
        for folder in ("old", "sessions", "log"):
            with self.subTest(folder=folder):
                self.no_codex()
                self.add_history(name=os.path.join(folder, "thread_history_1.sqlite-wal"))
                self.no_proof()

    def test_a_symlink_is_no_proof_by_its_own_time_or_its_targets(self):
        # The link and the file it names are both written now. Plant: C-HFOLLOW.
        target = os.path.join(self.root, "elsewhere.sqlite-wal")
        with open(target, "w") as fh:
            fh.write("made up\n")
        os.utime(target, (self.now, self.now))
        os.mkdir(self.codex)
        link = os.path.join(self.codex, "thread_history_1.sqlite-wal")
        os.symlink(target, link)
        os.utime(link, (self.now, self.now), follow_symlinks=False)
        self.no_proof()

    def test_the_history_of_a_codex_folder_that_is_a_symlink_is_read(self):
        # The Codex folder's own path may be a symlink (R3). Plant: C-STARTCODEX (refused).
        real = os.path.join(self.root, "real-codex")
        os.makedirs(real)
        with open(os.path.join(real, "thread_history_1.sqlite-wal"), "w") as fh:
            fh.write("made up\n")
        t = self.now - 10 * MINUTE
        os.utime(os.path.join(real, "thread_history_1.sqlite-wal"), (t, t))
        os.symlink(real, self.codex)
        self.proof(10)

    def test_a_folder_named_like_the_history_is_no_proof(self):
        # Only a regular file is proof. Plant: C-HFOLLOW (the file type no longer asked).
        folder = os.path.join(self.codex, "thread_history_1.sqlite-wal")
        os.makedirs(folder)
        os.utime(folder, (self.now, self.now))
        self.no_proof()


class BehindTheThreadHistory(CodexBase):
    """L3 (pin P5): when the thread history, the time ThreadHistoryIsProof reads, is more than 600
    seconds newer than the newest rollout line, the check prints BEHIND once on stderr. It changes no
    proof and no exit code. The proof file is written now here, so the line on stdout is the same
    whether or not the history is proof; the one case that needs the history to be proof says so.
    Plants: C-NOLINE (the line never printed), C-599 and C-601 (600 moved by a second), C-NOFLOOR
    (with no rollout line in the window, the history compared with nothing), C-STDOUT (the line on
    stdout), C-TWICE (the line printed twice), C-ONCEBOOT (printed on one check a boot), C-LINEUNREAD
    (printed when a rollout folder or file could not be read), C-LSESSIONS (archived lines left out
    of the comparison), C-LPROOF (compared with the newest proof of any kind), C-LAHEAD (a history
    far ahead compared too), C-HCLAMP (a history a little ahead not brought back to now), C-LMAIN
    (the main file compared, so Codex's idle close of its database prints the line), C-LEMPTY (an
    empty -wal compared)."""

    def setUp(self):
        super().setUp()
        self.set_alive(0)

    def says(self):
        self.held(0, err=[BEHIND])

    def silent(self):
        self.held(0)

    def rollout(self, seconds_ago, folder="sessions", name="rollout-made-up-1.jsonl"):
        return self.add_rollout(name, line_seconds_ago=seconds_ago, folder=folder)

    def test_600_seconds_newer_says_nothing_and_601_says_it(self):
        # Plants: C-NOLINE, C-599, C-601.
        for folder in ROLLOUT_FOLDERS:
            with self.subTest(folder=folder):
                self.no_codex()
                self.rollout(1200, folder)
                self.add_history(600)
                self.silent()
                self.add_history(599)
                self.says()

    def test_each_history_file_is_compared(self):
        # Plant: C-NOLINE.
        for name in ("thread_history_1.sqlite-wal", "thread_history_2.sqlite-wal", "thread_history_12.sqlite-wal"):
            with self.subTest(file=name):
                self.no_codex()
                self.rollout(20 * MINUTE)
                self.add_history(MINUTE, name)
                self.says()

    def test_the_newest_history_file_is_the_one_compared(self):
        # Plant: C-NOLINE.
        self.rollout(20 * MINUTE)
        self.add_history(40 * MINUTE, "thread_history_1.sqlite-wal")
        self.add_history(MINUTE, "thread_history_2.sqlite-wal")
        self.says()

    def test_the_newest_rollout_line_of_both_folders_is_the_one_compared(self):
        # Plant: C-LSESSIONS (and its mirror, the sessions' lines left out).
        for new, old in (ROLLOUT_FOLDERS, ROLLOUT_FOLDERS[::-1]):
            with self.subTest(newer=new):
                self.no_codex()
                self.rollout(40 * MINUTE, old)
                self.rollout(5 * MINUTE, new, name="rollout-made-up-2.jsonl")
                self.add_history(0)
                self.silent()

    def test_claude_codes_work_and_the_proof_file_do_not_quiet_it(self):
        # The rollout files are compared, and nothing else that proves life. Plant: C-LPROOF.
        self.add_transcript("p/s.jsonl", line_seconds_ago=30)
        self.rollout(20 * MINUTE)
        self.add_history(MINUTE)
        self.says()

    def test_an_ordinary_working_session_says_nothing(self):
        # A session writes both as it works, the history a little later. Plant: C-NOMARGIN (the line
        # printed whenever the history is newer at all).
        self.rollout(30)
        self.add_history(0, "thread_history_1.sqlite-wal")
        self.add_history(5 * MINUTE, "thread_history_2.sqlite-wal")
        self.silent()

    def test_with_no_rollout_file_a_working_history_says_it(self):
        # Plant: C-NOLINE.
        self.add_history(0)
        self.says()

    def test_with_no_rollout_line_the_windows_edge_is_compared(self):
        # With no line in the window, the newest rollout line counts as 3900 seconds ago. Plants:
        # C-NOFLOOR, C-NOLINE.
        def none():
            pass

        def empty_folders():
            for name in ROLLOUT_FOLDERS:
                os.makedirs(os.path.join(self.codex, name, DAY))

        def old_files():
            for name in ROLLOUT_FOLDERS:
                self.add_rollout(
                    "rollout-made-up-1.jsonl", line_seconds_ago=66 * MINUTE, file_seconds_ago=66 * MINUTE, folder=name
                )

        for label, make in (
            ("no rollout folder", none),
            ("empty folders", empty_folders),
            ("files older than the window", old_files),
        ):
            with self.subTest(tree=label):
                self.no_codex()
                make()
                self.add_history(3300)
                self.silent()
                self.add_history(3299)
                self.says()

    def test_a_history_more_than_5_minutes_ahead_is_ignored(self):
        # Plant: C-LAHEAD.
        self.rollout(20 * MINUTE)
        self.add_history(-301)
        self.silent()
        self.add_history(-300)
        self.says()

    def test_a_history_a_little_ahead_is_compared_as_now(self):
        # 300 seconds ahead of now is 400 seconds newer than the line, not 700. Plant: C-HCLAMP.
        self.rollout(400)
        self.add_history(-300)
        self.silent()
        self.rollout(601)
        self.says()

    def test_a_history_far_ahead_does_not_hide_an_older_valid_one(self):
        # Plant: C-LAHEAD (the far time taken as the newest, then dropped with all the rest).
        self.rollout(20 * MINUTE)
        self.add_history(-2 * HOUR, "thread_history_1.sqlite-wal")
        self.add_history(MINUTE, "thread_history_2.sqlite-wal")
        self.says()

    def test_no_history_says_nothing(self):
        # A symlink, a subfolder's file, the main file, the -shm, an empty -wal and Codex's other
        # databases are no history. Plants: C-SHM, C-LOGS, C-ANYSQLITE, C-LMAIN, C-LEMPTY.
        self.rollout(20 * MINUTE)
        self.add_codex_file("thread_history_1.sqlite")
        self.add_codex_file("thread_history_1.sqlite-shm")
        self.add_codex_file("thread_history_2.sqlite-wal", text="")
        self.add_codex_file("logs_2.sqlite")
        self.add_codex_file("state_5.sqlite-wal")
        self.add_codex_file(os.path.join("old", "thread_history_1.sqlite-wal"))
        target = os.path.join(self.root, "elsewhere.sqlite-wal")
        with open(target, "w") as fh:
            fh.write("made up\n")
        os.utime(target, (self.now, self.now))
        os.symlink(target, os.path.join(self.codex, "thread_history_1.sqlite-wal"))
        self.silent()

    def test_codexs_idle_close_of_its_database_says_nothing(self):
        # Seen in the idle watch: some 20 minutes after the last turn the main file is written and the
        # -wal is gone. The main file is then 19 minutes newer than the newest rollout line, and it is
        # not the history. Plant: C-LMAIN.
        self.rollout(20 * MINUTE)
        self.add_history(MINUTE, "thread_history_1.sqlite")
        self.silent()

    def test_an_empty_wal_is_not_compared(self):
        # Plant: C-LEMPTY.
        self.rollout(20 * MINUTE)
        self.add_codex_file("thread_history_1.sqlite-wal", MINUTE, text="")
        self.silent()

    def test_it_is_printed_once_on_every_check_and_on_stderr_alone(self):
        # Two files in each folder and two history files, and still one line. Plants: C-TWICE,
        # C-ONCEBOOT, C-STDOUT.
        for name in ROLLOUT_FOLDERS:
            self.rollout(20 * MINUTE, name)
            self.rollout(30 * MINUTE, name, name="rollout-made-up-2.jsonl")
        self.add_history(MINUTE, "thread_history_1.sqlite-wal")
        self.add_history(MINUTE, "thread_history_2.sqlite-wal")
        for check in (1, 2, 3):
            with self.subTest(check=check):
                self.says()

    def test_an_unreadable_rollout_folder_or_file_prints_no_such_line(self):
        # What could not be read may hold the newer line. Plant: C-LINEUNREAD.
        if os.geteuid() == 0:
            self.skipTest("Root reads any folder and any file")
        for name in ROLLOUT_FOLDERS:
            other = ROLLOUT_FOLDERS[1 - ROLLOUT_FOLDERS.index(name)]
            for what in ("folder", "day folder", "file"):
                with self.subTest(folder=name, unreadable=what):
                    self.no_codex()
                    self.rollout(20 * MINUTE, other)
                    path = self.rollout(20 * MINUTE, name, name=os.path.join(DAY, "r.jsonl"))
                    if what == "folder":
                        path = os.path.join(self.codex, name)
                    elif what == "day folder":
                        path = os.path.dirname(path)
                    self.add_history(MINUTE)
                    self.lock(path)
                    out, err = self.check()
                    self.assertEqual(self.poweroffs(), [], (out, err))
                    self.assertEqual(out, [PROOF_OF % 0], err)
                    self.assertEqual(len(err), 1, err)
                    self.assertTrue(err[0].startswith("Proof unreadable: "), err)
                    os.chmod(path, 0o755)

    def test_unreadable_claude_code_folders_do_not_quiet_it(self):
        # Only the rollout files' own reads do. Plant: C-LINEUNREAD (any unreadable proof quiets it).
        with open(self.projects, "w") as fh:
            fh.write("not a folder\n")
        self.rollout(20 * MINUTE)
        self.add_history(MINUTE)
        out, err = self.check()
        self.assertEqual(out, [PROOF_OF % 0], err)
        self.assertEqual(
            sorted(err), sorted([BEHIND, "Proof unreadable: %s cannot be read as a folder" % self.projects])
        )

    def test_it_is_printed_on_a_check_that_powers_the_host_off(self):
        # A rollout file written lately whose newest line is 3 hours old, and a history 90 minutes
        # old: newer by far than the line, and too old to prove life. The proof file, 61 minutes old,
        # is the newest proof whether or not the history is one. Plant: C-LHELD (the line printed only
        # on a check that holds the host).
        self.set_alive(61 * MINUTE)
        self.add_rollout("rollout-made-up-1.jsonl", line_seconds_ago=3 * HOUR, file_seconds_ago=MINUTE)
        self.add_history(90 * MINUTE)
        self.off(61, err=[BEHIND])

    def test_unknown_forms_alone_beside_a_fresh_history_hold_the_host_and_say_it(self):
        # The day Codex's storage moves: its rollout files say nothing the check knows, and its
        # history is written as it works. This case alone needs the history to be proof (L2).
        # Plants: C-NOLINE, C-NOHISTORY.
        self.set_alive(2 * HOUR)
        self.add_transcript("p/s.jsonl", line_seconds_ago=45 * MINUTE)
        self.add_rollout(
            os.path.join(DAY, "rollout-made-up-1.jsonl"),
            text='{"timestamp":%d}\n{"timestamp":"a new form"}\n' % self.now,
        )
        self.add_history(MINUTE, "thread_history_1.sqlite-wal")
        self.held(1, err=[BEHIND])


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
        _code, out = self.run_check()
        return h, out


def add_grace_cases():
    for label, value in MALFORMED.items():

        def at_14(self, value=value):
            _h, out = self.check_with(value, 14)
            self.assertEqual(self.poweroffs(), [], out)
            self.assertLine(out, "Proof of life")

        def at_16(self, value=value):
            h, out = self.check_with(value, 16)
            self.assertEqual(len(self.poweroffs()), 1, out)
            self.assertIn("Invalid HORIZON_GRACE_MINUTES in %s; using 15" % self.conf, out)
            want = "Past lease horizon %s plus 15 min with no session; powering off" % self.expected_clock(h)
            self.assertIn(want, out)

        setattr(MalformedHorizonGrace, "test_%s_14_minutes_past_horizon_does_not_power_off" % label, at_14)
        setattr(MalformedHorizonGrace, "test_%s_16_minutes_past_horizon_powers_off_with_15" % label, at_16)


add_grace_cases()


# E1.0-T01-S03 (#0302; D127, part 3; pin 9 and R3's A1): the idle check reads nothing about memory
# or swap, so a host with a swap file on reads idle as before. Each word is matched whole, so a
# word that only contains one, such as "freed" or "freeze", is not a match.
MEMORY_WORDS = (r"/proc/swaps\b", r"/proc/meminfo\b", r"\bswapon\b", r"\bSwap\b", r"\bswappiness\b", r"\bfree\b")


def memory_words_in(text):
    """Each (pattern, line number) at which a line of `text` holds a whole memory or swap word."""
    found = []
    for number, line in enumerate(text.split("\n"), 1):
        for word in MEMORY_WORDS:
            if re.search(word, line):
                found.append((word, number))
    return found


class AReadThatFailsIsNoGuess(IdleCheckBase):
    """A list of the SSH sessions or a sort of the transcript times that fails MUST NOT read as none (D122; #0670)."""

    def break_program(self, name, code=2):
        p = os.path.join(self.stubs, name)
        with open(p, "w") as fh:
            fh.write("#!/bin/bash\nexit %d\n" % code)
        os.chmod(p, 0o755)

    def assertHeld(self, what):
        """Past the horizon, the host stays up, says why, and goes on to the proof of life."""
        self.baseline()
        self.set_horizon(-25)
        code, out = self.run_check()
        self.assertEqual((code, self.poweroffs()), (0, []), out)
        self.assertLine(out, "Sessions unreadable: " + what)
        self.assertLine(out, "Proof of life")

    def fail_when(self, name, word):
        """The stand-in as it is, but one that fails when an argument holds the word."""
        p = os.path.join(self.stubs, name)
        os.rename(p, p + "-sound")
        with open(p, "w") as fh:
            fh.write('#!/bin/bash\ncase " $* " in *"%s"*) exit 2 ;; esac\nexec "$0-sound" "$@"\n' % word)
        os.chmod(p, 0o755)

    def test_an_ss_that_fails_holds_the_horizon_stop_off(self):
        self.break_program("ss", 255)
        self.assertHeld("the SSH sessions could not be listed")

    def complain(self, word=" "):
        """The stand-in as it is, but one that says it could open nothing when an argument holds the word. It ends with 0 all
        the same, as the real ss does (#0672)."""
        p = os.path.join(self.stubs, "ss")
        os.rename(p, p + "-sound")
        with open(p, "w") as fh:
            fh.write(
                '#!/bin/bash\ncase " $* " in *"%s"*) echo "%s" >&2 ;; esac\nexec "$0-sound" "$@"\n'
                % (word, self.COMPLAINT)
            )
        os.chmod(p, 0o755)

    COMPLAINT = "Cannot open netlink socket: Operation not permitted"

    def test_an_ss_that_could_open_nothing_holds_the_horizon_stop_off(self):
        self.complain()
        self.assertHeld("the SSH sessions could not be listed")

    def test_an_ss_that_could_open_nothing_for_a_worker_holds_the_horizon_stop_off(self):
        self.set_procs(SSM_PROC)
        self.complain("dport")
        self.assertHeld("the Session Manager sessions could not be listed")

    def test_a_connection_that_ss_lists_beside_a_complaint_is_a_session(self):
        # ss finds it in /proc/net/tcp when netlink is refused. Its words still reach the journal.
        self.complain()
        with open(os.path.join(self.stubs, "ssh"), "w"):
            pass
        self.baseline()
        self.set_horizon(-25)
        code, out = self.run_check()
        self.assertEqual((code, self.poweroffs()), (0, []), out)
        self.assertNotIn("Sessions unreadable", out)
        self.assertLine(out, self.COMPLAINT)

    def test_a_pgrep_that_fails_holds_the_horizon_stop_off(self):
        self.break_program("pgrep")
        self.assertHeld("the Session Manager workers could not be listed")

    def test_an_ss_that_fails_for_a_worker_holds_the_horizon_stop_off(self):
        self.set_procs(SSM_PROC)
        self.fail_when("ss", "dport")
        self.assertHeld("the Session Manager sessions could not be listed")

    def test_a_pgrep_that_fails_for_a_workers_programs_holds_the_horizon_stop_off(self):
        self.set_procs(SSM_PROC)
        self.fail_when("pgrep", " -P ")
        self.assertHeld("a Session Manager worker's programs could not be listed")

    def test_a_stat_that_fails_on_the_proof_file_counts_as_proof_now(self):
        self.stale()
        self.set_alive(0)
        self.break_program("stat")
        code, out = self.run_check()
        self.assertEqual((code, self.poweroffs()), (0, []), out)
        self.assertLine(out, "Proof unreadable: the time of %s could not be read" % self.alive)
        self.assertLine(out, "Proof of life 0 min ago")

    def set_unit_state(self, state):
        with open(os.path.join(self.stubs, "unit-state"), "w") as fh:
            fh.write(state)

    def test_a_patch_unit_that_cannot_be_read_holds_both_stops_off(self):
        self.stale()
        self.set_horizon(-25)
        for state in ("", "\n", "a new word\n"):
            with self.subTest(state):
                self.set_unit_state(state)
                code, out = self.run_check()
                self.assertEqual((code, self.poweroffs()), (0, []), out)
                self.assertEqual(out.splitlines(), ["Patch run unreadable: the patch unit could not be read"])

    def test_each_state_of_the_patch_unit(self):
        self.stale()
        for state, holds in (
            ("activating", True),
            ("active", True),
            ("reloading", True),
            ("deactivating", True),
            ("inactive", False),
            ("failed", False),
        ):
            with self.subTest(state):
                before = len(self.poweroffs())
                self.set_unit_state(state + "\n")
                _code, out = self.run_check()
                self.assertEqual(len(self.poweroffs()) - before, 0 if holds else 1, out)

    def test_a_look_that_fails_does_not_hold_the_proof_stop_off(self):
        self.stale()
        self.break_program("ss", 255)
        _code, out = self.run_check()
        self.assertEqual(len(self.poweroffs()), 1, out)

    def test_a_sort_that_fails_counts_as_proof_now(self):
        self.stale()
        self.add_transcript("made-up/session.jsonl", line_seconds_ago=MINUTE)
        self.break_program("sort")
        _code, out = self.run_check()
        self.assertEqual(self.poweroffs(), [], out)
        self.assertLine(
            out, "Proof unreadable: the times of the transcripts under %s could not be sorted" % self.projects
        )
        self.assertLine(out, "Proof of life 0 min ago")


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
        self.assertEqual(
            {word: [w for w, _ in memory_words_in(line)] for word, line in planted.items()},
            {word: [word] for word in planted},
        )

    def test_the_scan_passes_planted_near_misses(self):
        # Proof of the scan: a line that only contains a word is not a match.
        near = [
            "# The descriptor was freed",
            "# Freeze the clock",
            "freely=1",
            "unfree",
            "freed",
            "cat /proc/swaps2",
            "cat /proc/meminfo2",
            "swapons",
            "Swapfile",
            "Swapping",
            "swappinesses",
            "# Freed memory is not read here",
        ]
        self.assertEqual([memory_words_in(line) for line in near], [[]] * len(near))


if __name__ == "__main__":
    unittest.main()
