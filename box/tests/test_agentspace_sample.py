"""Tests for box/system/agentspace-sample (E0.03-T01-S01, card #0069, D33).

RFC 2119 keywords; the capitals are load-bearing.

Run on the box (Linux, /proc): python3 -m unittest -v test_agentspace_sample

The script is driven as a subprocess and MUST NOT be imported, except by the in-process
cases, which load it by importlib's SourceFileLoader: class InProcessAttribution (the
architect's ruling R5) calls Sampler.attribute over synthetic readings, with read_stat and
claude_pid_of replaced and no /proc read; class InProcessLoop calls Sampler.loop on a clock of
its own; class InProcessLoad checks that loading the script writes nothing; and class
TestStartAfterTheEnd calls cmd_start, whose detached sampler it starts, and holds, itself. The
cases of #0528 load it too, to call codex_kind, codex_thread_of, scan and, over synthetic readings,
Sampler.sample. The
script's path comes from the AGENTSPACE_SAMPLE environment variable, defaulting to
../system/agentspace-sample relative to this file. Every test sets HOME to its own temp
directory, so the sampler's state (~/agentspace-samples/) never touches another sampler on the
box.
"""

import builtins
import contextlib
import errno
import functools
import importlib.machinery
import importlib.util
import io
import itertools
import json
import os
import re
import resource
import shlex
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest
import uuid
from datetime import datetime
from typing import Any
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.environ.get(
    "AGENTSPACE_SAMPLE",
    os.path.join(HERE, os.pardir, "system", "agentspace-sample"),
)

T_RE = re.compile(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}(Z|[+-]\d\d:\d\d)$")
CLOCK_RE = re.compile(r"\b\d{1,2}:\d\d(am|pm)\b")

# The test seams of agentspace-sample 2, read only from the sampler's own environment (pin 4).
SEAM_FREE = "AGENTSPACE_SAMPLE_TEST_FREE"
SEAM_FAIL = "AGENTSPACE_SAMPLE_TEST_FAIL_WRITE"
SEAM_LOG = "AGENTSPACE_SAMPLE_TEST_LOG"
SEAMS = (SEAM_FREE, SEAM_FAIL, SEAM_LOG)

FLOOR_BYTES = 134217728
ROOM_BYTES = 10 * 1024**3  # A free-space reading far above the floor.
DATAGRAM_RE = re.compile(r"^<(\d+)>agentspace-sample\[(\d+)\]: (.*)$", re.S)

# The stub tree's root. It spawns a child per command file and reaps finished ones,
# so their CPU lands in its cutime/cstime.
ROOT_CODE = r"""
import json, os, subprocess, sys, time
d = sys.argv[2]
seen = set()
kids = []
while True:
    for f in sorted(os.listdir(d)):
        if f.endswith(".json") and f not in seen:
            seen.add(f)
            with open(os.path.join(d, f)) as fh:
                spec = json.load(fh)
            env = dict(os.environ, **spec["env"]) if spec.get("env") else None
            kids.append(subprocess.Popen(
                spec.get("argv") or [sys.executable, "-c", spec["code"]] + spec["args"], env=env))
    kids = [k for k in kids if k.poll() is None]
    time.sleep(0.1)
"""

MEM_CODE = r"""
import sys, time
b = bytearray(512 * 1024 * 1024)
for i in range(0, len(b), 4096):
    b[i] = 1
open(sys.argv[1], "w").write("ready")
time.sleep(600)
"""

NEST_CODE = r"""
import subprocess, sys, time
subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"])
open(sys.argv[1], "w").write("ready")
time.sleep(600)
"""


# Runs inside the stub tree: starts one shell with the command it is given, waits for the shell to
# end, then writes its own PID to its marker and ends. Its arguments are the marker, the command, and
# "1" when the shell MUST lead a new session. The shell's command decides which of its children
# outlive it.
LAUNCH_CODE = r"""
import os, subprocess, sys
marker, cmd, new_session = sys.argv[1], sys.argv[2], sys.argv[3] == "1"
subprocess.Popen(["sh", "-c", cmd], start_new_session=new_session).wait()
open(marker, "w").write(str(os.getpid()))
"""

# The metered burner (D177 M9): a process that says how much CPU it has used, so a case never asks how
# much time has passed. A script file, so its command line never carries the stub's match token.
# Arguments: the base path of its files, and a comma separated mode. It writes <base>.pid, then burns,
# writing its own process_time to <base>.cpu about every 0.05 s of CPU, until <base>.stop exists. It
# then writes <base>.cpu a last time and <base>.held, and sleeps, using next to nothing, until
# <base>.end exists, or until its folder is gone, so that a failed case never leaves one behind.
# "setsid" makes it lead its own session. "fork" makes it burn nothing itself: it waits until its parent
# has gone, then runs a burner on <base>.child in a session of that child's own, so only its parent
# links the child to it, and then waits for its own <base>.end.
BURNER_SCRIPT = r"""
import os, subprocess, sys, time
base, modes = sys.argv[1], sys.argv[2].split(",")

def write(suffix, text):
    with open(base + suffix + ".new", "w") as f:
        f.write(text)
    os.replace(base + suffix + ".new", base + suffix)

if "setsid" in modes:
    os.setsid()
parent0 = os.getppid()
write(".pid", str(os.getpid()))
if "fork" in modes:
    while os.getppid() == parent0:
        time.sleep(0.05)
    subprocess.Popen([sys.executable, sys.argv[0], base + ".child", "plain"],
                     start_new_session=True).wait()
else:
    while not os.path.exists(base + ".stop"):
        used = time.process_time()
        write(".cpu", "%.6f" % used)
        while time.process_time() < used + 0.05:
            pass
    write(".cpu", "%.6f" % time.process_time())
write(".held", "")
while os.path.isdir(os.path.dirname(base)) and not os.path.exists(base + ".end"):
    time.sleep(0.05)
"""

# The limit on any wait: far past what a loaded host needs, so that it only ever catches a hang. A case
# MUST NOT expect an amount of anything by a moment (D177 M9): it waits for what it needs.
HANG_S = 180

# What a burner's own count and the sampler's may differ by, in seconds of CPU. Below: /proc cuts user
# and system time to a hundredth each. Above: the burner's unwritten last step, and the CPU of the
# interpreters and shells that started it, which are the session's too.
CPU_UNDER_S = 0.05
CPU_OVER_S = 0.3

# The CPU a case has a burner use before it reads a sample: more than CPU_OVER_S, so that a count of
# none of it, or of all of it twice, is never mistaken for one within the limits above.
BURN_S = 3.0

# The interval of a case that runs stop on a live sampler and checks what it says. Stop itself gives up
# after 3 intervals, the product's own limit, so a short one is a limit a loaded host can reach. The
# sampler looks for its stop file twice a second whatever its interval is, so this costs no time.
STOP_INTERVAL = "30"

# The interval of a case whose sampler fails at its second sample. Start exits 1, and prints no PID, for a
# sampler that has already failed when it looks (class TestStartAfterTheEnd), so the failure MUST come
# well after start has looked.
FAIL_INTERVAL = "3"


class Journal:
    """The test's stand-in for /dev/log: an AF_UNIX datagram socket the sampler's journal lines go to
    through AGENTSPACE_SAMPLE_TEST_LOG."""

    def __init__(self, tmp):
        self.path = os.path.join(tmp, "log.sock")
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
        self.sock.bind(self.path)
        self.sock.setblocking(False)
        self.raw = []

    def drain(self):
        while True:
            try:
                self.raw.append(self.sock.recv(65536))
            except BlockingIOError:
                return

    def messages(self):
        """Every datagram so far as (priority, pid, text); None for one that is not a syslog line."""
        self.drain()
        out = []
        for data in self.raw:
            m = DATAGRAM_RE.match(data.decode("utf-8", "replace"))
            out.append((int(m.group(1)), int(m.group(2)), m.group(3)) if m else None)
        return out

    def joined(self):
        self.drain()
        return b"\n".join(self.raw)

    def close(self):
        try:
            self.sock.close()
        except OSError:
            pass


def limit_file_size():
    """The preexec function of the real write failure: no file may grow past 2048 bytes."""
    resource.setrlimit(resource.RLIMIT_FSIZE, (2048, 2048))


def sample_count(n):
    return "%d sample%s" % (n, "" if n == 1 else "s")


def clock_text(dt):
    """A time as the sampler prints it: h:mm and am or pm, in this machine's zone."""
    dt = dt.astimezone()
    return "%d:%02d%s" % (dt.hour % 12 or 12, dt.minute, "am" if dt.hour < 12 else "pm")


def wait_for(fn, timeout, step=0.2) -> Any:  # Any: fn()'s own value, or None
    """Return fn()'s first truthy value, or None after timeout seconds."""
    end = time.monotonic() + timeout
    while True:
        v = fn()
        if v:
            return v
        if time.monotonic() >= end:
            return None
        time.sleep(step)


def parse_t(s):
    return datetime.fromisoformat(s)


def tree_report(what, proc, err):
    """How a tree's root stands, and the end of what the tree wrote on stderr. The root's children
    inherit that file, so it holds a launching shell's and a burner's stderr too. A program of a tree
    MUST NOT write on stderr anything read from an environment, since this prints it."""
    code = proc.poll()
    state = "was still running" if code is None else "had ended with %d" % code
    try:
        with open(err, "rb") as f:
            text = f.read()[-3000:].decode("utf-8", "replace").strip()
    except OSError:
        text = ""
    return "%s %s. Its tree's stderr: %s" % (what, state, "\n" + text if text else "none")


class Burner:
    """The test's handle on one metered burner (BURNER_SCRIPT), by the base path of its files."""

    def __init__(self, base, launch_marker=None):
        self.base = base
        self.launch_marker = launch_marker  # What LAUNCH_CODE writes once the shell has ended.

    def pid(self):
        """Its PID, or None before it has written one."""
        try:
            with open(self.base + ".pid") as f:
                return int(f.read())
        except OSError:
            return None

    def used(self):
        """The CPU seconds it last said it had used; 0.0 before it has said anything."""
        try:
            with open(self.base + ".cpu") as f:
                return float(f.read())
        except OSError:
            return 0.0

    def child(self):
        """The burner that a "fork" burner starts."""
        return Burner(self.base + ".child")

    def tell(self, word):
        with open(self.base + word, "w"):
            pass

    def hold(self):
        """Has it stop burning and stay alive. Returns the CPU seconds it used in all."""
        self.tell(".stop")
        if not wait_for(lambda: os.path.exists(self.base + ".held"), HANG_S):
            raise AssertionError("The burner did not stop burning within %s s" % HANG_S)
        return self.used()

    def end(self):
        """Has it end, once it holds."""
        self.tell(".end")


class Stub:
    """A python3 process tree whose root's command line carries a unique token."""

    def __init__(self, tmp):
        self.token = "stubroot-%s" % uuid.uuid4().hex[:12]
        self.match = re.escape(self.token)
        self.cmd_dir = os.path.join(tmp, "cmds-" + self.token)
        self.cwd = os.path.join(tmp, "cwd-" + self.token)
        os.makedirs(self.cmd_dir)
        os.makedirs(self.cwd)
        self.err = os.path.join(tmp, "err-" + self.token)
        self.n = 0
        # A test run inside an agent's session inherits that session's CLAUDE_PID or CODEX_THREAD_ID,
        # which MUST NOT reach the stub tree: only a case that plants one sets it.
        env = {k: v for k, v in os.environ.items() if k not in ("CLAUDE_PID", "CODEX_THREAD_ID")}
        with open(self.err, "wb") as err:
            self.root = subprocess.Popen(
                [sys.executable, "-c", ROOT_CODE, self.token, self.cmd_dir],
                cwd=self.cwd,
                start_new_session=True,
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=err,
            )

    def _spawn(self, code, args, env=None):
        marker = os.path.join(self.cmd_dir, "marker-%d" % (self.n + 1))
        spec = {"code": code, "args": [marker] + [str(a) for a in args]}
        if env:
            spec["env"] = env
        self._order(spec)
        return marker

    def spawn_argv(self, argv):
        """Ask the root to start a child running this command line. Nothing is returned: the child
        writes what it has to say itself."""
        self._order({"argv": argv})

    def _order(self, spec):
        self.n += 1
        tmpname = os.path.join(self.cmd_dir, "c%03d.tmp" % self.n)
        with open(tmpname, "w") as f:
            json.dump(spec, f)
        os.rename(tmpname, os.path.join(self.cmd_dir, "c%03d.json" % self.n))

    def spawn(self, code, *args):
        """Ask the root to start a child running code. Returns the marker path the
        child writes when it is done or ready."""
        return self._spawn(code, args)

    def spawn_env(self, code, env, *args):
        """Like spawn, with these variables added to the child's environment."""
        return self._spawn(code, args, env)

    def spawn_matching(self, code):
        """Like spawn, but the child's command line also carries the token."""
        return self._spawn(code, [self.token])

    def kill(self):
        try:
            os.killpg(self.root.pid, signal.SIGKILL)
        except OSError:
            pass
        try:
            self.root.wait(timeout=HANG_S)
        except Exception:  # noqa: S110  # The clean-up goes on, and the case's result stands
            pass


class SampleTestBase(unittest.TestCase):
    def setUp(self):
        self.assertTrue(os.path.exists(SCRIPT), "Script not found: %s" % SCRIPT)
        self.tmp = tempfile.mkdtemp(prefix="asample-test-")
        self.home = os.path.join(self.tmp, "home")
        os.makedirs(self.home)
        self.env = {k: v for k, v in os.environ.items() if k not in SEAMS}
        self.env["HOME"] = self.home
        self.runs = []
        self.pids = []
        self.stubs = []
        self.standins = []  # (name, process, stderr file) of each stand-in the test started.
        self.journals = []

    def tearDown(self):
        for run in self.runs:
            try:
                self.sample("stop", run)
            except Exception:  # noqa: S110  # A stop that fails MUST NOT end the clean-up
                pass
        for pid in self.pids:
            # A process that leads its own group takes its children with it.
            for kill in (os.killpg, os.kill):
                try:
                    kill(pid, signal.SIGKILL)
                except OSError:
                    pass
        for stub in self.stubs:
            stub.kill()
        for journal in self.journals:
            journal.close()
        shutil.rmtree(self.tmp, ignore_errors=True)

    # --- driving the script -------------------------------------------------

    def sample(self, *args, timeout=HANG_S, env=None, preexec_fn=None):
        """Run the script; returns (returncode, stdout, stderr). Output goes via
        files so a sampler that kept a pipe open could not hang the test."""
        out = os.path.join(self.tmp, "o-%s" % uuid.uuid4().hex)
        err = os.path.join(self.tmp, "e-%s" % uuid.uuid4().hex)
        with open(out, "w") as fo, open(err, "w") as fe:
            p = subprocess.run(
                [sys.executable, SCRIPT] + [str(a) for a in args],
                stdin=subprocess.DEVNULL,
                stdout=fo,
                stderr=fe,
                env=self.env if env is None else env,
                timeout=timeout,
                preexec_fn=preexec_fn,
            )
        with open(out) as f:
            so = f.read()
        with open(err) as f:
            se = f.read()
        return p.returncode, so, se

    def start(self, run, *opts, preexec_fn=None):
        self.runs.append(run)
        rc, so, se = self.sample("start", run, *opts, preexec_fn=preexec_fn)
        self.assertEqual(rc, 0, "start %s: rc=%s out=%r err=%r" % (run, rc, so, se))
        pid = self.pid_from(so, run)
        self.pids.append(pid)
        return pid, so

    def pid_from(self, out, run):
        """The sampler's PID, as start printed it. The sampler MAY have ended since: one that fails its
        second sample can be gone before a loaded host gets here."""
        m = re.search(r"\bPID (\d+)\b", out)
        self.assertIsNotNone(m, "start printed no PID: %r" % out)
        pid = int(m.group(1))  # pyright: ignore[reportOptionalMemberAccess]  # The line above asserted a match
        try:
            with open("/proc/%d/cmdline" % pid, "rb") as f:
                cl = f.read().replace(b"\0", b" ").decode(errors="replace")
        except OSError:
            cl = ""
        if cl:
            self.assertIn("agentspace-sample", cl, "start printed another process's PID, %d" % pid)
        return pid

    def record_path(self, run):
        return os.path.join(self.home, "agentspace-samples", run + ".jsonl")

    def records(self, run, strict=False):
        try:
            with open(self.record_path(run)) as f:
                data = f.read()
        except OSError:
            return []
        parts = data.split("\n")
        tail = parts.pop()  # Text after the last newline
        out = [json.loads(line) for line in parts if line.strip()]
        if tail.strip():
            if strict:
                out.append(json.loads(tail))
            else:
                try:
                    out.append(json.loads(tail))
                except ValueError:
                    pass
        return out

    def sessions(self, run):
        return [r for r in self.records(run) if r.get("kind") == "session"]

    def last_seq(self, run):
        seqs = [r["seq"] for r in self.records(run) if r.get("kind") == "host"]
        return max(seqs) if seqs else 0

    def wait_session(self, run, pred=lambda s: True, timeout=HANG_S):
        def look():
            for s in self.sessions(run):
                if pred(s):
                    return s
            return None

        got = wait_for(look, timeout)
        self.assertIsNotNone(got, "No matching session line within %ss" % timeout)
        return got

    def wait_fresh_session(self, run, pred=lambda s: True, timeout=HANG_S):
        """Waits for the first session line that pred accepts of a sample whose scan began after this
        call. The next sample's scan can have begun already; the one after it has not."""
        seq = self.last_seq(run) + 2
        return self.wait_session(run, lambda s: s["seq"] >= seq and pred(s), timeout=timeout)

    def wait_end(self, run, timeout=HANG_S):
        def look():
            recs = self.records(run)
            if recs and recs[-1].get("kind") == "end":
                return recs[-1]
            return None

        got = wait_for(look, timeout)
        self.assertIsNotNone(got, "No end line within %ss" % timeout)
        return got

    def end_run(self, run, pid):
        """Has the sampler end by its stop file, and waits for its end line and its exit. What stop says
        is not looked at: it gives up after 3 intervals."""
        self.sample("stop", run)
        self.wait_end(run)
        self.wait_gone(pid)

    def make_stub(self):
        stub = Stub(self.tmp)
        self.stubs.append(stub)
        return stub

    # --- burners: CPU that a process itself has said it used (D177 M9) -------------

    def burner_base(self, name):
        """The base path of a burner's files, and its script, written once for the test."""
        script = os.path.join(self.tmp, "burner.py")
        if not os.path.exists(script):
            with open(script, "w") as f:
                f.write(BURNER_SCRIPT)
        return script, os.path.join(self.tmp, "burner-" + name)

    def spawn_burner(self, stub, name):
        """Has the stub's root start a burner as its own child, which it reaps once it ends."""
        script, base = self.burner_base(name)
        stub.spawn_argv([sys.executable, script, base, "plain"])
        return self.burner_started(Burner(base))

    def burner_started(self, burner):
        """Waits for the burner's PID, and has tearDown kill it. Returns the burner."""
        pid = wait_for(burner.pid, HANG_S)
        if pid is None:
            self.fail("\n".join(["The burner never wrote its PID"] + self.why_no_burner(burner)))
        self.pids.append(pid)
        return burner

    def why_no_burner(self, burner):
        """What is known of the trees that could have started a burner, one text each."""
        said = []
        if burner.launch_marker:
            ended = os.path.exists(burner.launch_marker)
            said.append("The launching shell had %s." % ("ended" if ended else "not ended"))
        said += [tree_report("The stub root", s.root, s.err) for s in self.stubs]
        said += [tree_report("The stand-in %s" % name, proc, err) for name, proc, err in self.standins]
        return said

    def wait_sample_after_cpu(self, run, burner, seconds, pred=lambda s: True, timeout=HANG_S):
        """Waits until the burner says it has used `seconds` of CPU, then for the first session line
        that pred accepts of a sample whose scan began after that. Returns (line, low, high): the line,
        and the CPU the burner had said it used before that scan began and after the line was read. The
        sampler read an amount between them, however slow the host; assert_cpu_counted compares it."""
        self.assertTrue(
            wait_for(lambda: burner.used() >= seconds, timeout),
            "The burner used %.2f s of CPU, not %.2f s, within %s s" % (burner.used(), seconds, timeout),
        )
        low = burner.used()
        line = self.wait_fresh_session(run, pred, timeout)
        return line, low, burner.used()

    def assert_cpu_counted(self, rise, low, high):
        """A rise of tools.cpu_s holds a burner's CPU once: no less than it had used before the sample,
        and no more than it had used after it and what starting it cost."""
        self.assertGreaterEqual(
            rise, low - CPU_UNDER_S, "tools.cpu_s rose by %.2f s, and the burner had used %.2f s" % (rise, low)
        )
        self.assertLessEqual(
            rise, high + CPU_OVER_S, "tools.cpu_s rose by %.2f s, and the burner had used only %.2f s" % (rise, high)
        )

    def assert_capitals(self, text):
        for line in text.splitlines():
            if line.strip():
                self.assertFalse(line[0].islower(), "Line starts lowercase: %r" % line)

    # --- faults: seams, the journal, a record that may end in a cut line ---------

    def seam_env(self, **seams):
        """From now on every call of the script carries these seams in its environment."""
        self.env = dict(self.env, **seams)

    def open_journal(self):
        journal = Journal(self.tmp)
        self.journals.append(journal)
        return journal

    def free_file(self, value):
        """Creates the file the free-space seam reads, and returns its path."""
        path = os.path.join(self.tmp, "free")
        self.set_free(value, path)
        return path

    def set_free(self, value, path=None):
        path = path or os.path.join(self.tmp, "free")
        new = path + ".new"
        with open(new, "w") as f:
            f.write(str(value))
        os.replace(new, path)

    def open_for_reader(self, fifo):
        """Opens a FIFO for writing once a reader has it open, and returns the descriptor."""

        def look():
            try:
                return [os.open(fifo, os.O_WRONLY | os.O_NONBLOCK)]
            except OSError as e:
                if e.errno != errno.ENXIO:  # ENXIO: no reader yet.
                    raise
                return None

        got = wait_for(look, HANG_S)
        self.assertIsNotNone(got, "Nothing opened the FIFO within %s s" % HANG_S)
        return got[0]

    @contextlib.contextmanager
    def held_between_samples(self, run):
        """Holds the sampler between two samples, so that what a case does meanwhile falls between them
        on any host, with no guess at how long it takes. Gives the seq of the last sample taken.

        The sampler reads its free space at the top of each sample, before anything else of it. Its
        seam's file (free_file, set before start) is replaced by a FIFO: once the sampler has that open,
        the sample before is written and the next has read nothing, and it waits for this test."""
        path = self.env[SEAM_FREE]
        os.mkfifo(path + ".fifo")
        os.replace(path + ".fifo", path)
        fd = None
        try:
            fd = self.open_for_reader(path)
            yield self.last_seq(run)
        finally:
            self.set_free(ROOM_BYTES, path)
            if fd is not None:
                try:
                    os.write(fd, b"%d\n" % ROOM_BYTES)
                except BrokenPipeError:
                    pass  # The sampler is gone: what the case goes on to wait for says so.
                finally:
                    os.close(fd)

    def gone(self, pid):
        try:
            with open("/proc/%d/stat" % pid, "rb") as f:
                return f.read().rsplit(b")", 1)[1].split()[0] == b"Z"
        except OSError:
            return True

    def wait_gone(self, pid, timeout=HANG_S):
        self.assertTrue(wait_for(lambda: self.gone(pid), timeout), "The sampler was still running after %s s" % timeout)

    def wait_reaped(self, pid):
        """Waits until the process has ended and its parent has reaped it."""
        self.assertTrue(
            wait_for(lambda: not os.path.exists("/proc/%d" % pid), HANG_S),
            "A process that was to end was still there after %s s" % HANG_S,
        )

    def wait_ended_before(self, run, pid, seq):
        """Waits for the sampler to end. One that runs on is caught by its sample `seq`, which it MUST
        NOT take, and never by a time."""

        def seqs():
            return [r["seq"] for r in self.raw_lines(run) if r is not None and "seq" in r]

        self.assertTrue(
            wait_for(lambda: self.gone(pid) or seq in seqs(), HANG_S),
            "The sampler neither ended nor took sample %d within %s s" % (seq, HANG_S),
        )
        self.assertNotIn(seq, seqs(), "The sampler ran on, and took sample %d" % seq)
        self.wait_gone(pid)

    def raw_lines(self, run) -> list[Any]:  # Any: each line's JSON, or None for a cut one
        """The record's lines as parsed objects, with None for a line that is not JSON."""
        try:
            with open(self.record_path(run)) as f:
                data = f.read()
        except OSError:
            return []
        out = []
        for line in data.split("\n"):
            if not line.strip():
                continue
            try:
                out.append(json.loads(line))
            except ValueError:
                out.append(None)
        return out

    def record_ends_with_newline(self, run):
        with open(self.record_path(run)) as f:
            return f.read().endswith("\n")

    def end_of(self, run) -> Any:  # Any: the end line, a JSON object as read
        """The end line of a record whose sampler has exited, which no wait can change. The record may
        hold a cut line."""
        lines = self.raw_lines(run)
        self.assertTrue(
            lines and lines[-1] is not None and lines[-1].get("kind") == "end",
            "The sampler exited, and its record has no end line",
        )
        return lines[-1]

    def whole_samples(self, run):
        """How many samples the record holds whole, counted by their session lines (one session)."""
        return len([r for r in self.raw_lines(run) if r is not None and r.get("kind") == "session"])

    def run_to_floor(self, run, journal=None):
        """Starts a sampler with room, drops the free space under the floor after its second
        sample, and waits for it to end. Returns its PID and its end line."""
        stub = self.make_stub()
        seams = {SEAM_FREE: self.free_file(ROOM_BYTES)}
        if journal is not None:
            seams[SEAM_LOG] = journal.path
        self.seam_env(**seams)
        pid, _ = self.start(run, "--interval", "1", "--match", stub.match)
        self.wait_session(run, lambda s: s["seq"] >= 2)
        self.set_free(FLOOR_BYTES - 1)
        # The next sample can have read its free space before the drop; the one after it has not.
        self.wait_ended_before(run, pid, self.last_seq(run) + 2)
        return pid, self.end_of(run)

    def start_refused(self, run, stub, **seams):
        """A start whose sampler is expected to exit before its start line: (rc, stdout, stderr)."""
        env = dict(self.env, **seams)
        self.runs.append(run)
        rc, so, se = self.sample("start", run, "--interval", "1", "--match", stub.match, env=env)
        if rc == 0:
            # A sampler that started when it MUST NOT have: tearDown still ends it.
            try:
                self.pids.append(self.pid_from(so, run))
            except AssertionError:
                pass
        return rc, so, se

    # --- orphans: processes that outlive the shell that started them ----------------

    def launch_burner(self, stub, name, modes, tail, new_session, env=None):
        """Has the stub tree start `sh -c "<burner> & <tail>"`, so the burner is an orphan once the
        shell has run tail and ended. new_session has the shell lead a session of its own."""
        script, base = self.burner_base(name)
        cmd = "%s %s %s %s & %s" % (
            shlex.quote(sys.executable),
            shlex.quote(script),
            shlex.quote(base),
            shlex.quote(modes),
            tail,
        )
        marker = stub.spawn_env(LAUNCH_CODE, env or {}, cmd, "1" if new_session else "0")
        return self.burner_started(Burner(base, marker))

    def wait_tail(self, name):
        """A tail for launch_burner that has the shell wait on a FIFO, and the FIFO's path: the shell ends
        when the case calls release_tail, and never after a time. It uses no CPU while it waits."""
        path = os.path.join(self.tmp, "release-" + name)
        os.mkfifo(path)
        return "read _ < %s; exit 0" % shlex.quote(path), path

    def release_tail(self, path):
        """Has the shell that waits on this FIFO end."""
        os.close(self.open_for_reader(path))

    def wait_orphaned(self, burner):
        """Waits until the shell that launched the burner has ended, and the process that ran the shell
        has ended and been reaped: nothing of the launch is left in the stub tree."""

        def launcher():
            try:
                with open(burner.launch_marker) as f:
                    return int(f.read())
            except (OSError, ValueError):
                return None

        pid = wait_for(launcher, HANG_S)
        self.assertIsNotNone(pid, "The launching shell did not end within %s s" % HANG_S)
        self.wait_reaped(pid)

    def wait_samples_after(self, run, count, timeout=HANG_S):
        seq = self.last_seq(run)
        self.assertTrue(
            wait_for(lambda: self.last_seq(run) >= seq + count, timeout),
            "Fewer than %d more samples within %s s" % (count, timeout),
        )


class TestMeasurement(SampleTestBase):
    def test_cpu_burn_counts_in_tools_not_self(self):
        # Plant: S-REAPEDONLY (a live process's own CPU left out of tools.cpu_s, so a child counts only
        # once it is reaped).
        # Plant: S-DOUBLE (an ended process's CPU added to the departed sum with no credit against its
        # parent's reaped CPU).
        # Plant: S-SCALE (tools.cpu_s a fifth too high).
        stub = self.make_stub()
        self.start("cpu", "--interval", "1", "--match", stub.match)
        base = self.wait_session("cpu")
        burner = self.spawn_burner(stub, "cpu")
        # Samples taken while the child is alive: tools.cpu_s MUST already count its CPU, not only
        # the CPU of reaped children (cutime + cstime).
        mid, low, high = self.wait_sample_after_cpu("cpu", burner, BURN_S)
        self.assertEqual(mid["tools"]["procs"], 1)
        self.assert_cpu_counted(mid["tools"]["cpu_s"] - base["tools"]["cpu_s"], low, high)
        used = burner.hold()
        burner.end()
        # The sample MUST begin after the reap. One whose scan the reap falls in can hold the child's CPU
        # as of the sample before, and puts it right at the next (ruling R4's window).
        self.wait_reaped(burner.pid())
        final = self.wait_fresh_session("cpu")
        self.assertEqual(final["tools"]["procs"], 0)
        self.assert_cpu_counted(final["tools"]["cpu_s"] - base["tools"]["cpu_s"], used, used)
        d_self = final["self"]["cpu_s"] - base["self"]["cpu_s"]
        self.assertLess(d_self, used / 2, "self.cpu_s took %.2f s of the child's CPU" % d_self)

    def test_touched_memory_shows_in_tools_pss(self):
        stub = self.make_stub()
        self.start("mem", "--interval", "1", "--match", stub.match)
        self.wait_session("mem")
        marker = stub.spawn(MEM_CODE)
        self.assertTrue(wait_for(lambda: os.path.exists(marker), HANG_S), "Memory child never became ready")
        s = self.wait_fresh_session("mem")
        self.assertGreaterEqual(s["tools"]["pss_kib"], 486 * 1024)
        self.assertGreaterEqual(s["tools"]["rss_kib"], 486 * 1024)
        self.assertLess(s["tools"]["pss_kib"], 700 * 1024, "Memory looks counted more than once")
        self.assertLess(s["self"]["pss_kib"], 100 * 1024, "The child's memory leaked into self")
        self.assertEqual(s["tools"]["procs"], 1)

    def test_short_build_between_samples_is_counted_next_sample(self):
        # Plant: S-SHORTLOST (tools.cpu_s made of the processes a sample saw, with the session's own
        # reaped CPU left out, so a child that no sample saw is lost).
        stub = self.make_stub()
        self.seam_env(**{SEAM_FREE: self.free_file(ROOM_BYTES)})
        self.start("short", "--interval", "1", "--match", stub.match)
        self.wait_session("short")
        with self.held_between_samples("short") as seq:
            before = datetime.now().astimezone()
            burner = self.spawn_burner(stub, "short")
            self.assertTrue(
                wait_for(lambda: burner.used() >= BURN_S, HANG_S), "The burner did not use %s s of CPU" % BURN_S
            )
            used = burner.hold()
            burner.end()
            self.wait_reaped(burner.pid())
            after = datetime.now().astimezone()
        s1 = self.wait_session("short", lambda s: s["seq"] == seq)
        s2 = self.wait_session("short", lambda s: s["seq"] == seq + 1)
        # A sample's time is read before its scan (0.1 s for a step of the clock). So no sample saw the
        # child.
        self.assertLessEqual(
            (parse_t(s1["t"]) - before).total_seconds(), 0.1, "A sample began after the child was started"
        )
        self.assertGreaterEqual(
            (parse_t(s2["t"]) - after).total_seconds(), -0.1, "The next sample began before the child had ended"
        )
        self.assertEqual([s1["tools"]["procs"], s2["tools"]["procs"]], [0, 0])
        self.assert_cpu_counted(s2["tools"]["cpu_s"] - s1["tools"]["cpu_s"], used, used)

    def test_session_mentioning_sampler_is_recorded(self):
        # With a custom --match, a session whose command line also names agentspace-sample
        # (R6) is still a session; only the sampler's own invocations are excluded.
        stub = self.make_stub()
        stub.root.kill()
        stub.root.wait(timeout=HANG_S)
        # No regex metacharacters, so the match text appears literally in the command line.
        token = "stubroot%s" % uuid.uuid4().hex[:12]
        with open(stub.err, "ab") as err:
            root = subprocess.Popen(
                [sys.executable, "-c", ROOT_CODE, token, stub.cmd_dir, "agentspace-sample"],
                cwd=stub.cwd,
                start_new_session=True,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=err,
            )
        stub.root = root
        self.start("mention", "--interval", "1", "--match", token)
        s = self.wait_session("mention")
        self.assertTrue(s["session"].startswith("%d-" % root.pid))

    def test_matching_process_inside_tree_is_not_a_second_session(self):
        stub = self.make_stub()
        self.start("nest", "--interval", "1", "--match", stub.match)
        self.wait_session("nest")
        marker = stub.spawn_matching(NEST_CODE)
        self.assertTrue(wait_for(lambda: os.path.exists(marker), HANG_S), "The nested process never became ready")
        self.wait_fresh_session("nest")
        by_seq = {}
        for r in self.records("nest"):
            if r["kind"] == "session":
                by_seq.setdefault(r["seq"], []).append(r)
        self.assertTrue(by_seq)
        for seq, lines in by_seq.items():
            self.assertEqual(len(lines), 1, "Sample %d has %d session lines" % (seq, len(lines)))
            self.assertTrue(lines[0]["session"].startswith("%d-" % stub.root.pid))
        late = by_seq[max(by_seq)][0]
        # The inner matching process and its own child, both descendants of the outer session.
        self.assertEqual(late["tools"]["procs"], 2)
        self.assertEqual(os.path.realpath(late["cwd"]), os.path.realpath(stub.cwd))


class TestLifecycle(SampleTestBase):
    def test_second_start_refused_while_one_runs(self):
        stub = self.make_stub()
        self.start("one", "--interval", "1", "--match", stub.match)
        rc, so, se = self.sample("start", "two", "--interval", "1", "--match", stub.match)
        self.assertEqual(rc, 2, "Second start: out=%r err=%r" % (so, se))
        self.assertFalse(os.path.exists(self.record_path("two")))
        rc, so, se = self.sample("start", "one", "--interval", "1", "--match", stub.match)
        self.assertEqual(rc, 2, "Start on the existing, running record")

    def test_start_on_existing_record_refused_after_end(self):
        stub = self.make_stub()
        pid, _ = self.start("again", "--interval", "1", "--match", stub.match)
        self.wait_session("again")
        # Its exit, and not only its end line: a start beside a live sampler is refused for that alone.
        self.end_run("again", pid)
        with open(self.record_path("again")) as f:
            before = f.read()
        rc, _so, _se = self.sample("start", "again", "--match", stub.match)
        self.assertEqual(rc, 2)
        with open(self.record_path("again")) as f:
            self.assertEqual(f.read(), before)
        # With no sampler running, another run name starts fine.
        pid, _ = self.start("another", "--interval", "1", "--match", stub.match)
        self.wait_session("another")
        self.end_run("another", pid)

    def test_stop_writes_stop_file_end_line(self):
        stub = self.make_stub()
        pid, _ = self.start("stopme", "--interval", STOP_INTERVAL, "--match", stub.match)
        self.wait_session("stopme")
        rc, so, se = self.sample("stop", "stopme")
        self.assertEqual(rc, 0, "stop: out=%r err=%r" % (so, se))
        self.assertIn("stop-file", so)
        self.assert_capitals(so)
        end = self.wait_end("stopme")
        self.assertEqual(end["reason"], "stop-file")
        self.wait_gone(pid)
        # Stop on a run whose sampler already ended: the reason again, exit 0.
        rc, so, se = self.sample("stop", "stopme")
        self.assertEqual(rc, 0)
        self.assertIn("stop-file", so)

    def test_stop_on_unknown_run_exits_2(self):
        rc, _so, _se = self.sample("stop", "nosuchrun")
        self.assertEqual(rc, 2)

    def test_short_for_ends_with_deadline_by_itself(self):
        # Plant: S-DEADLINEOFF (the loop's deadline check removed, so the alarm ends the run).
        # Plant: S-LATEDEADLINE (the loop's deadline 30 s after the one the start line names).
        # Plant: S-EARLYDEADLINE (the loop's deadline at a sixth of the run).
        stub = self.make_stub()
        pid, _ = self.start("short-for", "--interval", "1", "--for", "6s", "--match", stub.match)
        end = self.wait_end("short-for")
        self.assertEqual(end["reason"], "deadline")
        self.wait_gone(pid)
        recs = self.records("short-for", strict=True)
        # The sampler's alarm ends a run whose loop missed its deadline, with the same reason. No limit on
        # the time tells the two apart on a paused host, and the count of samples does: 6 s hold 6.
        late = (parse_t(end["t"]) - parse_t(recs[0]["deadline"])).total_seconds()
        self.assertGreaterEqual(late, -0.1, "The run ended %.1f s before its deadline" % -late)
        self.assertLessEqual(end["samples"], 6, "The loop sampled on past its deadline")
        self.assertEqual([r["kind"] for r in recs if r["kind"] in ("start", "end")], ["start", "end"])
        self.assertEqual(end["samples"], len([r for r in recs if r["kind"] == "host"]))
        self.assertTrue(self.record_ends_with_newline("short-for"))
        rc, so, _se = self.sample("stop", "short-for")
        self.assertEqual(rc, 0)
        self.assertIn("deadline", so)

    def test_sigterm_and_sigint_write_signal_end_line(self):
        for name, sig in (("sigterm", signal.SIGTERM), ("sigint", signal.SIGINT)):
            with self.subTest(sig=name):
                # One sampler at a time, so each subtest gets a fresh HOME.
                self.home = os.path.join(self.tmp, "home-" + name)
                os.makedirs(self.home)
                self.env = dict(os.environ, HOME=self.home)
                stub = self.make_stub()
                pid, _ = self.start(name, "--interval", "1", "--match", stub.match)
                self.wait_session(name)
                os.kill(pid, sig)
                end = self.wait_end(name)
                self.assertEqual(end["reason"], "signal")
                self.wait_gone(pid)

    def test_status_running_and_after_end(self):
        rc, so, _se = self.sample("status")
        self.assertEqual(rc, 0)
        self.assertIn("No sampler is running.", so)
        stub = self.make_stub()
        pid, _ = self.start("stat", "--interval", STOP_INTERVAL, "--match", stub.match)
        self.wait_session("stat")
        rc, so, _se = self.sample("status")
        self.assertEqual(rc, 0)
        self.assertIn("stat", so)
        self.assertIn(str(pid), so)
        self.assertNotIn("No sampler is running.", so)
        self.assertRegex(so, CLOCK_RE, "Deadline is not shown as h:mm am or pm")
        self.assert_capitals(so)
        self.sample("stop", "stat")
        rc, so, _se = self.sample("status")
        self.assertEqual(rc, 0)
        self.assertIn("No sampler is running.", so)


class TestArguments(SampleTestBase):
    def assert_refused(self, *args):
        rc, so, se = self.sample(*args)
        self.assertEqual(rc, 2, "Args %r: rc=%s out=%r err=%r" % (args, rc, so, se))
        self.assertFalse(os.path.exists(self.record_path("bad")))
        self.assert_capitals(se)

    def test_bad_arguments_exit_2(self):
        self.assert_refused()
        self.assert_refused("bogus")
        self.assert_refused("start")
        self.assert_refused("stop")
        self.assert_refused("start", "Bad_Name")
        self.assert_refused("start", "-bad")
        self.assert_refused("start", "a" * 65)
        self.assert_refused("start", "bad", "--interval", "0.4")
        self.assert_refused("start", "bad", "--interval", "61")
        self.assert_refused("start", "bad", "--interval", "abc")
        self.assert_refused("start", "bad", "--for", "13h")
        self.assert_refused("start", "bad", "--for", "soon")
        self.assert_refused("start", "bad", "--nonsense")

    def test_defaults_and_limits_accepted(self):
        pid, so = self.start("defaults")
        self.assertIn("defaults.jsonl", so)
        self.assert_capitals(so)
        start = self.records("defaults")[0]
        self.assertEqual(start["interval_s"], 2)
        self.assertTrue(isinstance(start["match"], str) and start["match"])
        span = (parse_t(start["deadline"]) - parse_t(start["t"])).total_seconds()
        self.assertAlmostEqual(span, 8 * 3600, delta=5)
        self.end_run("defaults", pid)  # The next start is refused while this sampler lives.
        # The edges: 0.5 s and 12h are accepted.
        self.start("edges", "--interval", "0.5", "--for", "12h")
        rec = self.records("edges")[0]
        self.assertEqual(rec["interval_s"], 0.5)
        span = (parse_t(rec["deadline"]) - parse_t(rec["t"])).total_seconds()
        self.assertAlmostEqual(span, 12 * 3600, delta=5)
        self.sample("stop", "edges")

    def test_default_match_takes_cli_and_desktop_app_sessions_only(self):
        # The default is read from a run's start line, since the script MUST NOT be imported.
        self.start("dmatch")
        default = re.compile(self.records("dmatch")[0]["match"])
        self.sample("stop", "dmatch")
        sessions = [
            "claude",
            "claude -p hello",
            "/home/ubuntu/.local/bin/claude --resume",
            # A desktop-app session over SSH (E0.03-T02-S01).
            "/home/ubuntu/.claude/remote/ccd-cli/2.1.325-697a82e23a44 --output-format stream-json",
        ]
        others = [
            "/bin/bash -c source /home/ubuntu/.claude/shell-snapshots/snapshot-bash-1.sh && ls",
            "grep claude",
            "bash -c claude -p hi",
            "/usr/bin/python3 /usr/local/bin/agentspace-sample _sample",
            "/home/ubuntu/.claude/remote/srv/87375cc7/server --serve --socket /home/ubuntu/.claude/remote/run/a/rpc.sock",
            "/home/ubuntu/.claude/remote/srv/87375cc7/server --bridge --socket x",
            "/home/ubuntu/.claude/remote/ccd-cli/",
            "/home/ubuntu/.claude/remote/ccd-cli/2.1.325-697a82e23a44/helper --x",
        ]
        for argv in sessions:
            self.assertIsNotNone(default.search(argv), "Missed a session: %r" % argv)
        for argv in others:
            self.assertIsNone(default.search(argv), "Matched a non-session: %r" % argv)


class TestRecordFormat(SampleTestBase):
    def test_record_parses_and_matches_format(self):
        # Plant: S-INTERVALHALF (the loop samples at half the interval).
        stub = self.make_stub()
        pid, _ = self.start("fmt", "--interval", "1", "--for", "1h", "--match", stub.match)
        self.wait_session("fmt", lambda s: s["seq"] >= 8)
        self.end_run("fmt", pid)
        recs = self.records("fmt", strict=True)
        # Every raw line parses as JSON, and the last ends with a newline.
        with open(self.record_path("fmt")) as f:
            raw = f.read()
        self.assertTrue(raw.endswith("\n"))
        for line in raw.splitlines():
            json.loads(line)

        for r in recs:
            self.assertRegex(r["t"], T_RE)

        start = recs[0]
        self.assertEqual(start["kind"], "start")
        for k in ("t", "run", "interval_s", "deadline", "match", "cpus", "mem_total_kib", "sampler"):
            self.assertIn(k, start)
        self.assertEqual(start["run"], "fmt")
        self.assertEqual(start["interval_s"], 1)
        self.assertEqual(start["match"], stub.match)
        self.assertIsInstance(start["cpus"], int)
        self.assertGreaterEqual(start["cpus"], 1)
        self.assertIsInstance(start["mem_total_kib"], int)
        self.assertGreater(start["mem_total_kib"], 0)
        self.assertTrue(start["sampler"].startswith("agentspace-sample "))
        self.assertRegex(start["deadline"], T_RE)
        span = (parse_t(start["deadline"]) - parse_t(start["t"])).total_seconds()
        self.assertAlmostEqual(span, 3600, delta=2)

        end = recs[-1]
        self.assertEqual(end["kind"], "end")
        self.assertEqual(end["reason"], "stop-file")
        self.assertEqual(sum(1 for r in recs if r["kind"] == "start"), 1)
        self.assertEqual(sum(1 for r in recs if r["kind"] == "end"), 1)

        body = recs[1:-1]
        hosts = [r for r in body if r["kind"] == "host"]
        sessions = [r for r in body if r["kind"] == "session"]
        self.assertEqual(len(hosts) + len(sessions), len(body), "Unknown line kind")
        self.assertGreaterEqual(len(hosts), 8)
        # Hosts count from 1 with no gaps, and each sample's host line comes first.
        self.assertEqual([h["seq"] for h in hosts], list(range(1, len(hosts) + 1)))
        self.assertEqual(end["samples"], len(hosts))
        current = 0
        for r in body:
            if r["kind"] == "host":
                current = r["seq"]
            else:
                self.assertEqual(r["seq"], current, "Session line outside its sample")

        prev = None
        for h in hosts:
            for k in ("cpu_busy_s", "cpu_total_s", "mem_used_kib", "load1", "sampler_cpu_s"):
                self.assertIn(k, h)
            self.assertIsInstance(h["cpu_busy_s"], (int, float))
            self.assertIsInstance(h["cpu_total_s"], (int, float))
            self.assertIsInstance(h["mem_used_kib"], int)
            self.assertIsInstance(h["load1"], (int, float))
            self.assertIsInstance(h["sampler_cpu_s"], (int, float))
            self.assertLessEqual(h["cpu_busy_s"], h["cpu_total_s"])
            self.assertGreater(h["mem_used_kib"], 0)
            self.assertLessEqual(h["mem_used_kib"], start["mem_total_kib"])
            if prev:
                self.assertGreaterEqual(h["cpu_total_s"], prev["cpu_total_s"])
                self.assertGreaterEqual(h["sampler_cpu_s"], prev["sampler_cpu_s"])
                self.assertGreater(parse_t(h["t"]), parse_t(prev["t"]))
            prev = h
        # Load makes a sample late, and the gap after a late one short, so no gap says what the interval is.
        # What holds on any host: a sample is never early. Sample k comes at least k - 1 intervals after the
        # start, less 0.1 s for a step of the clock. InProcessLoop catches an interval that is too long.
        times = [(parse_t(h["t"]) - parse_t(start["t"])).total_seconds() for h in hosts]
        for k, at in enumerate(times):
            self.assertGreaterEqual(at, k - 0.1, "Sample %d came %.2f s after the start" % (k + 1, at))

        # The sampler's own cost is counted, and tiny: 8 samples, however many more the case waited through.
        self.assertLess(hosts[7]["sampler_cpu_s"], 3.0)

        # The stub root is the only session in every sample. The sampler's own
        # command line carries the match too, and MUST NOT be counted.
        self.assertEqual(len(sessions), len(hosts))
        for s in sessions:
            for k in ("session", "cwd", "self", "tools"):
                self.assertIn(k, s)
            self.assertRegex(s["session"], r"^\d+-\d+$")
            self.assertTrue(s["session"].startswith("%d-" % stub.root.pid))
            self.assertIsInstance(s["cwd"], str)
            self.assertEqual(os.path.realpath(s["cwd"]), os.path.realpath(stub.cwd))
            self.assertEqual({"cpu_s", "pss_kib", "rss_kib"} - set(s["self"]), set())
            self.assertEqual({"cpu_s", "pss_kib", "rss_kib", "procs"} - set(s["tools"]), set())
            self.assertIsInstance(s["self"]["cpu_s"], (int, float))
            self.assertIsInstance(s["self"]["pss_kib"], int)
            self.assertIsInstance(s["self"]["rss_kib"], int)
            self.assertIsInstance(s["tools"]["cpu_s"], (int, float))
            self.assertIsInstance(s["tools"]["pss_kib"], int)
            self.assertIsInstance(s["tools"]["rss_kib"], int)
            self.assertIsInstance(s["tools"]["procs"], int)
            self.assertGreater(s["self"]["pss_kib"], 0)
            self.assertGreater(s["self"]["rss_kib"], 0)
            self.assertEqual(s["tools"]["procs"], 0)
        self.assertEqual(len({s["session"] for s in sessions}), 1)

    def test_dead_session_gets_no_session_line(self):
        stub = self.make_stub()
        self.start("gone", "--interval", "1", "--match", stub.match)
        self.wait_session("gone")
        os.killpg(stub.root.pid, signal.SIGKILL)
        stub.root.wait(timeout=HANG_S)
        seq = self.last_seq("gone")
        self.wait_samples_after("gone", 3)
        recs = self.records("gone")
        self.assertTrue([r for r in recs if r["kind"] == "host" and r["seq"] >= seq + 2])
        late = [r for r in recs if r["kind"] == "session" and r["seq"] >= seq + 2]
        self.assertEqual(late, [], "A dead session still has session lines")


class TestJournal(SampleTestBase):
    """Every failure of the sampler is said once in the journal (E1.0-T01-S01, pin 1).

    RFC 2119 keywords; the capitals are load-bearing. A line the sampler sends to the journal MUST
    be one syslog datagram, `<priority>agentspace-sample[<pid>]: <text>`, to the socket the
    AGENTSPACE_SAMPLE_TEST_LOG seam names. The write failures are planted with
    AGENTSPACE_SAMPLE_TEST_FAIL_WRITE, and a real one with a 2048 byte file size limit; the floor is
    planted with AGENTSPACE_SAMPLE_TEST_FREE. No test fills a real filesystem.
    """

    ENOSPC = os.strerror(errno.ENOSPC)

    def run_failing(self, run, k):
        """Starts a sampler whose K-th record write fails, and waits for it to end."""
        journal = self.open_journal()
        stub = self.make_stub()
        self.seam_env(**{SEAM_FAIL: str(k), SEAM_LOG: journal.path})
        pid, _ = self.start(run, "--interval", FAIL_INTERVAL, "--match", stub.match)
        self.wait_ended_before(run, pid, k)  # Write k is sample k - 1.
        return pid, journal

    def test_failed_write_is_said_in_the_journal(self):
        # Plant: S-JOURNAL (the journal send is a no-op).
        pid, journal = self.run_failing("jwrite", 3)
        text = (
            "Run jwrite: a write to its record failed after 1 sample: %s (ENOSPC). "
            "The sampler ends with reason write-failed." % self.ENOSPC
        )
        self.assertEqual(journal.messages(), [(11, pid, text)])

    def test_floor_is_said_in_the_journal(self):
        # Plant: S-JOURNAL (as above).
        # Plant: S-FLOOROFF (the floor check removed).
        journal = self.open_journal()
        pid, _end = self.run_to_floor("jfloor", journal)
        hosts = [r for r in self.records("jfloor") if r["kind"] == "host"]
        text = (
            "Run jfloor: the record's disk has 127 MiB free, under the floor of 128 MiB. "
            "The sampler ends with reason disk-floor after %s. "
            "Start a new run once the disk has room." % sample_count(len(hosts))
        )
        self.assertEqual(journal.messages(), [(12, pid, text)])

    def test_file_size_limit_is_said_in_the_journal(self):
        # Plant: S-JOURNAL (as above).
        # Plant: S-SIGXFSZ (SIGXFSZ set back to its default action, which ends the sampler before
        # it says anything).
        journal = self.open_journal()
        stub = self.make_stub()
        self.seam_env(**{SEAM_LOG: journal.path})
        pid, _ = self.start("jlimit", "--interval", "1", "--match", stub.match, preexec_fn=limit_file_size)
        self.wait_gone(pid)
        strerror = os.strerror(errno.EFBIG)
        first = (
            "Run jlimit: a write to its record failed after %s: %s (EFBIG). "
            "The sampler ends with reason write-failed." % (sample_count(self.whole_samples("jlimit")), strerror)
        )
        second = (
            "Run jlimit: its end line could not be written either: %s (EFBIG). The record has no end line." % strerror
        )
        self.assertEqual(journal.messages(), [(11, pid, first), (11, pid, second)])

    def test_start_line_write_failure_is_said_in_the_journal(self):
        # Plant: S-JOURNAL (as above).
        journal = self.open_journal()
        stub = self.make_stub()
        rc, so, se = self.start_refused("jstart", stub, **{SEAM_FAIL: "1", SEAM_LOG: journal.path})
        self.assertEqual(rc, 1, "start: out=%r err=%r" % (so, se))
        messages = journal.messages()
        self.assertEqual(len(messages), 1, "Datagrams: %r" % (messages,))
        priority, pid, text = messages[0]
        self.assertEqual(
            (priority, text),
            (
                11,
                "Run jstart: the sampler could not write its files before its start line: %s (ENOSPC). "
                "The sampler did not start." % self.ENOSPC,
            ),
        )
        self.assertGreater(pid, 1)

    def test_start_under_the_floor_is_said_in_the_journal(self):
        # Plant: S-JOURNAL (as above).
        # Plant: S-FLOOROFF (the floor check removed).
        journal = self.open_journal()
        stub = self.make_stub()
        rc, so, se = self.start_refused(
            "jnostart", stub, **{SEAM_FREE: self.free_file(100 * 1048576), SEAM_LOG: journal.path}
        )
        self.assertEqual(rc, 1, "start: out=%r err=%r" % (so, se))
        messages = journal.messages()
        self.assertEqual(len(messages), 1, "Datagrams: %r" % (messages,))
        priority, pid, text = messages[0]
        self.assertEqual(
            (priority, text),
            (
                12,
                (
                    "Run jnostart: the record's disk has 100 MiB free, under the floor of 128 MiB. "
                    "The sampler did not start."
                ),
            ),
        )
        self.assertGreater(pid, 1)


class TestStartRefusals(SampleTestBase):
    """Start says on its stderr why the sampler did not start (pin 1)."""

    def test_start_line_write_failure_is_said_on_start_stderr(self):
        # Plant: S-STARTERR (exit status 5 given start's generic message).
        stub = self.make_stub()
        rc, so, se = self.start_refused("sstart", stub, **{SEAM_FAIL: "1"})
        want = (
            "The sampler could not write the record %s, so it did not start; "
            "the journal says why (journalctl -t agentspace-sample).\n" % self.record_path("sstart")
        )
        self.assertEqual((rc, so, se), (1, "", want))

    def test_start_under_the_floor_is_refused_on_stderr(self):
        # Plant: S-STARTERR (exit status 6 given start's generic message).
        # Plant: S-FLOOROFF (the floor check removed, so the sampler starts).
        stub = self.make_stub()
        rc, so, se = self.start_refused("sfloor", stub, **{SEAM_FREE: self.free_file(0)})
        want = (
            "The record's disk has under 128 MiB free, the sampler's floor, so it did not "
            "start; the journal says how much (journalctl -t agentspace-sample).\n"
        )
        self.assertEqual((rc, so, se), (1, "", want))

    def test_start_under_the_floor_creates_no_record(self):
        # Plant: S-STARTFLOORLATE (the floor checked after the record is created).
        stub = self.make_stub()
        rc, so, se = self.start_refused("snorecord", stub, **{SEAM_FREE: self.free_file(FLOOR_BYTES - 1)})
        self.assertEqual(rc, 1, "start: out=%r err=%r" % (so, se))
        self.assertFalse(os.path.exists(self.record_path("snorecord")))


# Stands in for the detached sampler where the real one cannot be made to end in the way a case needs.
# Its argument is a JSON object. "lines", when there are any, are written as the record, after a marker
# that names this process, as the sampler orders them. It then waits for the file "until", when one is
# named, or until the samples folder is gone, and ends with the exit status "code", or by the signal
# "signal".
STANDIN_CODE = r"""
import json, os, signal, sys, time
config, spec = json.loads(os.environ["AGENTSPACE_SAMPLE_CONFIG"]), json.loads(sys.argv[1])
folder = config["folder"]
if spec.get("lines"):
    with open(os.path.join(folder, "sampler.json"), "w") as f:
        json.dump({"pid": os.getpid(), "start_ticks": 0, "run": config["run"]}, f)
    with open(os.path.join(folder, config["run"] + ".jsonl"), "w") as f:
        f.write("".join(json.dumps(line) + "\n" for line in spec["lines"]))
while spec.get("until") and os.path.isdir(folder) and not os.path.exists(spec["until"]):
    time.sleep(0.02)
if spec.get("signal"):
    os.kill(os.getpid(), spec["signal"])
os._exit(spec.get("code", 0))
"""

# Runs the sampler, loaded from its first argument, with each record write raising an error that is no
# OSError. No seam gives one between the marker and the start line.
BROKEN_WRITE_CODE = r"""
import importlib.machinery, importlib.util, sys
sys.dont_write_bytecode = True
loader = importlib.machinery.SourceFileLoader("agentspace_sample_broken", sys.argv[1])
module = importlib.util.module_from_spec(importlib.util.spec_from_loader(loader.name, loader))
loader.exec_module(module)
def put(self, data):
    raise ValueError("This stand-in's write")
module.Sampler.put = put
sys.exit(module.cmd_internal())
"""


class TestStartAfterTheEnd(SampleTestBase):
    """What start says of a sampler that has already ended when start looks (D180, #0485).

    RFC 2119 keywords; the capitals are load-bearing. Start MUST NOT say that its own sampler did not
    start once that one wrote its start line, and MUST NOT say "Started", nor exit 0, when it has ended
    early. A run that ended as asked is no failure, and a record MUST NOT be taken for this start's own
    when it is another's.

    Start looks once it has started its sampler, so each case runs cmd_start in process with a stand-in
    for subprocess, whose Popen starts the real sampler and returns when the case has done with it. The
    product has no seam for this (N7). Every sampler runs under the case's own HOME, sends its journal
    lines to no journal, matches no session, and is reaped by tearDown. Each count of samples a case
    expects is the record's own whole host lines."""

    NO_SESSION = "^no-session-of-this-case$"
    JOURNAL = "; the journal may say why (journalctl -t agentspace-sample)"

    def setUp(self):
        super().setUp()
        self.children = []
        self.now = datetime.now().astimezone()
        self.seam_env(**{SEAM_LOG: os.path.join(self.tmp, "no-journal")})

    def tearDown(self):
        for child in self.children:
            if child.poll() is None:
                child.kill()
                child.wait()
        super().tearDown()

    # --- holding start --------------------------------------------------------------

    def launch(self, argv, **kwargs):
        child = subprocess.Popen(argv, **kwargs)
        self.children.append(child)
        return child

    def wait_exit(self, child):
        try:
            child.wait(HANG_S)
        except subprocess.TimeoutExpired:
            self.fail("The sampler was still running after %s s" % HANG_S)

    def wait_start_line(self, run):
        self.assertTrue(wait_for(lambda: self.records(run), HANG_S, step=0.01), "No start line within %s s" % HANG_S)

    def call_start(self, run, popen, *opts, first_line=None, marker_pid=None, sleep=time.sleep):
        """Calls cmd_start with popen in place of subprocess.Popen: (exit code, stdout, stderr).

        first_line and marker_pid, when given, each stand in for the module's own, which is its first
        argument, and sleep stands in for the module's time.sleep. The module is this call's own copy:
        what it prints of today's date is the case's, so that midnight does not pass in between, and its
        wait for a start line only catches a hang."""
        module = load_sampler_module()
        module.time = types.SimpleNamespace(monotonic=time.monotonic, sleep=sleep)
        module.subprocess = types.SimpleNamespace(Popen=popen, DEVNULL=subprocess.DEVNULL)
        module.START_WAIT_S = HANG_S
        module.now_local = lambda: self.now
        for name, hook in (("first_line", first_line), ("marker_pid", marker_pid)):
            if hook is not None:
                setattr(module, name, functools.partial(hook, getattr(module, name)))
        out, err = io.StringIO(), io.StringIO()
        with (
            mock.patch.dict(os.environ, self.env, clear=True),
            contextlib.redirect_stdout(out),
            contextlib.redirect_stderr(err),
        ):
            rc = module.cmd_start([run, "--interval", "0.5", "--for", "1h", "--match", self.NO_SESSION, *opts])
        return rc, out.getvalue(), err.getvalue()

    def start_after(self, run, *opts, act=None, preexec_fn=None):
        """Start, whose sampler has exited before start looks. act, when given, is called with the
        sampler once its start line is there. Returns the sampler and what start gave."""

        def popen(argv, **kwargs):
            child = self.launch(argv, preexec_fn=preexec_fn, **kwargs)
            if act is not None:
                self.wait_start_line(run)
                act(child)
            self.wait_exit(child)
            return child

        got = self.call_start(run, popen, *opts)
        return self.children[-1], got

    def start_standin(self, run, **spec):
        """As start_after, with STANDIN_CODE in the sampler's place."""

        def popen(argv, **kwargs):
            child = self.launch([argv[0], "-c", STANDIN_CODE, json.dumps(spec)], **kwargs)
            self.wait_exit(child)
            return child

        got = self.call_start(run, popen)
        return self.children[-1], got

    def start_raced(self, run, *opts, act=None):
        """Start, whose sampler writes its whole record and exits just after the first read that start
        makes, of the record or of the marker: start is given what it read before. The sampler is held
        before it creates either, by a FIFO as its free-space file, until that read is done. act is as in
        start_after."""
        fifo = os.path.join(self.tmp, "free")
        os.mkfifo(fifo)
        self.seam_env(**{SEAM_FREE: fifo})
        reads = []

        def read(real, path):
            got = real(path)
            reads.append(got)
            if len(reads) == 1:
                fd = self.open_for_reader(fifo)
                try:
                    self.set_free(ROOM_BYTES, fifo)
                    os.write(fd, b"%d\n" % ROOM_BYTES)
                finally:
                    os.close(fd)
                if act is not None:
                    self.wait_start_line(run)
                    act(self.children[-1])
                self.wait_exit(self.children[-1])
            return got

        got = self.call_start(run, self.launch, *opts, first_line=read, marker_pid=read)
        self.assertIsNone(reads[0], "The first read came after the sampler's first write")
        return self.children[-1], got

    def kill_after_end_line(self, run, child, **end):
        """Leaves what a kill that follows the end line leaves: the sampler is stopped, the end line is
        written for it, and it is killed, so that its marker stays."""
        child.send_signal(signal.SIGSTOP)

        def stopped():
            with open("/proc/%d/stat" % child.pid, "rb") as f:
                return f.read().rsplit(b")", 1)[1].split()[0] == b"T"

        self.assertTrue(wait_for(stopped, HANG_S, step=0.01), "The sampler was not stopped")
        with open(self.record_path(run), "a") as f:
            f.write(json.dumps(dict({"kind": "end", "samples": self.host_lines(run)}, **end)) + "\n")
        child.kill()

    def set_error(self, _child=None):
        """Makes the sampler's next reading of its free space raise: int() refuses 5,000 digits with a
        ValueError, outside the reading's own try."""
        self.set_free("9" * 5000)

    # --- what start is to say -------------------------------------------------------

    def host_lines(self, run):
        return len([r for r in self.raw_lines(run) if r is not None and r.get("kind") == "host"])

    def error_file(self, run):
        return os.path.join(self.home, "agentspace-samples", run + ".error")

    def started(self, run, child):
        """What start gives for a sampler that runs, or ended as asked."""
        deadline = parse_t(self.raw_lines(run)[0]["deadline"]).astimezone()
        day = " tomorrow" if deadline.date() != self.now.date() else ""
        return (
            0,
            "Started sampler PID %d for run %s.\nRecord: %s\n"
            "Samples every 0.5 seconds. Runs until %s%s.\n"
            % (child.pid, run, self.record_path(run), clock_text(deadline), day),
            "",
        )

    def ended_early(self, run, reason, samples=None, at=True):
        """What start gives for a sampler that ended early with an end line, by what the record holds."""
        when = ""
        if at:
            when = ": the sampler ended early, at %s" % clock_text(parse_t(self.end_of(run)["t"]))
        return (
            1,
            "",
            "The sampler for run %s started and then ended: %s, after %s.\n"
            "The record %s is partial%s.\n"
            % (
                run,
                reason,
                sample_count(self.host_lines(run) if samples is None else samples),
                self.record_path(run),
                when,
            ),
        )

    def ended_without_end_line(self, run, why):
        return (
            1,
            "",
            "The sampler for run %s started and then ended without writing its end line%s.\n"
            "The record %s is partial.\n" % (run, why, self.record_path(run)),
        )

    def killed(self, run, name):
        return (
            1,
            "",
            "The sampler for run %s started and was then killed by %s, without writing its "
            "end line.\nThe record %s is partial.\n" % (run, name, self.record_path(run)),
        )

    def exited_before(self, status, see=""):
        return (1, "", "The sampler exited with status %d before it wrote its start line%s.\n" % (status, see))

    # --- started, and ended early ---------------------------------------------------

    def test_a_failed_write_is_said_as_started_and_ended(self):
        # Plant: S-WRITEFAILED5 (a failed write after the start line exits 5, as it did).
        # Plant: S-COUNT (the count of samples taken as one more).
        # Plant: S-PLURAL (the word always "samples").
        for k, samples in ((2, 0), (3, 1), (4, 2)):  # Write k is sample k - 1.
            with self.subTest(samples=samples):
                run = "write%d" % samples
                self.seam_env(**{SEAM_FAIL: str(k)})
                child, got = self.start_after(run)
                self.assertEqual(got, self.ended_early(run, "write-failed", samples))
                self.assertEqual(self.host_lines(run), samples)
                self.assertEqual(child.returncode, 7)

    def test_a_failed_write_with_no_end_line_names_the_journal(self):
        # Plant: S-WRITEFAILED5 (as above).
        # Plant: S-NOWHY (the words for an ended sampler with no end line name no journal and no file).
        child, got = self.start_after("limit", preexec_fn=limit_file_size)
        self.assertEqual(got, self.ended_without_end_line("limit", self.JOURNAL))
        self.assertFalse(os.path.exists(self.error_file("limit")))
        self.assertEqual(child.returncode, 7)

    def test_the_floor_is_said_as_started_and_ended(self):
        # Plant: S-FLOOR0 (the floor after the start line exits 0, as it did).
        # Plant: S-NOTIME (the end line's time left out of the words on the record).
        self.seam_env(**{SEAM_FREE: self.free_file(ROOM_BYTES)})
        child, got = self.start_after("floor", act=lambda child: self.set_free(FLOOR_BYTES - 1))
        self.assertEqual(got, self.ended_early("floor", "disk-floor"))
        self.assertEqual(child.returncode, 7)

    def test_an_unexpected_error_is_said_as_started_and_ended_and_names_its_file(self):
        # Plant: S-ERROR1 (an unexpected error after the start line exits 1, as it did).
        # Plant: S-NOWHY (as above).
        self.seam_env(**{SEAM_FREE: self.free_file(ROOM_BYTES)})
        child, got = self.start_after("error", act=self.set_error)
        self.assertEqual(got, self.ended_without_end_line("error", "; see " + self.error_file("error")))
        with open(self.error_file("error")) as f:
            self.assertIn("\nValueError: ", f.read())
        self.assertEqual(child.returncode, 7)

    def test_a_kill_is_said_as_started_and_killed(self):
        # Plant: S-KILLSTARTED (a killed sampler whose marker names it is said to run, as it was).
        # Plant: S-KILLJOURNAL (the words for a kill send the reader to the journal).
        child, got = self.start_after("kill", act=lambda child: child.kill())
        self.assertEqual(got, self.killed("kill", "SIGKILL"))
        self.assertEqual(child.returncode, -signal.SIGKILL)

    def test_a_kill_by_a_signal_with_no_name_gives_its_number(self):
        # Plant: S-SIGNALNUMBER (a signal with no name said as an unknown signal).
        child, got = self.start_after("kill40", act=lambda child: child.send_signal(40))
        self.assertEqual(got, self.killed("kill40", "signal 40"))
        self.assertEqual(child.returncode, -40)

    def test_a_kill_after_an_early_end_line_gives_the_lines_reason(self):
        # Plant: S-KILLSTARTED (as above).
        # Plant: S-KILLFIRST (a kill is said as one whatever the end line says).
        for reason in ("write-failed", "disk-floor"):
            with self.subTest(reason=reason):
                run = "early-" + reason
                child, got = self.start_after(
                    run, act=lambda child: self.kill_after_end_line(run, child, reason=reason, t=self.now.isoformat())
                )
                self.assertEqual(got, self.ended_early(run, reason))
                self.assertEqual(child.returncode, -signal.SIGKILL)

    def test_an_end_line_with_no_readable_time_gives_no_time(self):
        # Plant: S-UNKNOWNTIME (a time that cannot be read said as an unknown time).
        for name, end in (("missing", {}), ("garbled", {"t": "not a time"}), ("number", {"t": 5})):
            with self.subTest(time=name):
                run = "time-" + name
                _child, got = self.start_after(
                    run, act=lambda child: self.kill_after_end_line(run, child, reason="write-failed", **end)
                )
                self.assertEqual(got, self.ended_early(run, "write-failed", at=False))

    def test_another_exit_code_is_said_as_started_and_ended_when_the_marker_names_the_sampler(self):
        # Plant: S-OTHERCODE (any exit code but 7, with the marker naming the sampler, said to run).
        start = {"kind": "start", "deadline": self.now.isoformat()}
        child, got = self.start_standin("code1", lines=[start], code=1)
        self.assertEqual(got, self.ended_without_end_line("code1", self.JOURNAL))
        self.assertEqual(child.returncode, 1)

    def test_another_exit_code_after_an_early_end_line_gives_the_lines_reason(self):
        # Plant: S-OTHERCODE (as above).
        # Plant: S-NOSAMPLES (an end line that has no "samples" counted as 1).
        start = {"kind": "start", "deadline": self.now.isoformat()}
        end = {"kind": "end", "t": self.now.isoformat(), "reason": "disk-floor"}
        child, got = self.start_standin("code1end", lines=[start, end], code=1)
        self.assertEqual(got, self.ended_early("code1end", "disk-floor", 0))
        self.assertEqual(child.returncode, 1)

    def test_exit_code_7_is_an_early_end_when_the_record_is_gone(self):
        # Plant: S-SEVENBYRECORD (code 7 counts only with a start line in the record).
        self.seam_env(**{SEAM_FREE: self.free_file(ROOM_BYTES)})

        def delete_record(_child):
            os.unlink(self.record_path("deleted"))
            self.set_free(FLOOR_BYTES - 1)

        child, got = self.start_after("deleted", act=delete_record)
        self.assertEqual(got, self.ended_without_end_line("deleted", self.JOURNAL))
        self.assertEqual(child.returncode, 7)

    def test_exit_code_7_is_an_early_end_whatever_the_end_line_says(self):
        # Plant: S-SEVENBYREASON (code 7 with an end line that is not early said to run).
        _child, got = self.start_standin(
            "asked7",
            code=7,
            lines=[
                {"kind": "start", "deadline": self.now.isoformat()},
                {"kind": "end", "t": self.now.isoformat(), "reason": "deadline", "samples": 0},
            ],
        )
        self.assertEqual(got, self.ended_early("asked7", "deadline"))

    # --- the pass that has the exit code --------------------------------------------

    def test_a_short_run_that_ends_between_starts_two_readings_is_said_as_started(self):
        # Plant: S-READFIRST (the record read before the exit code, as it was).
        child, got = self.start_raced("raced", "--for", "1s")
        self.assertEqual(got, self.started("raced", child))
        self.assertEqual((self.end_of("raced")["reason"], child.returncode), ("deadline", 0))

    def test_a_kill_between_starts_two_readings_is_said_as_started_and_killed(self):
        # Plant: S-READFIRST (as above).
        # Plant: S-MARKERFIRST (the marker read before the exit code, and the record after it).
        child, got = self.start_raced("racedkill", act=lambda child: child.kill())
        self.assertEqual(got, self.killed("racedkill", "SIGKILL"))
        self.assertEqual(child.returncode, -signal.SIGKILL)

    def test_a_failed_write_between_starts_two_readings_is_said_as_started_and_ended(self):
        # Plant: S-SEVENSTALE (the record read before the exit code, and code 7 counted only with a start
        # line in what was read). The order alone does not fail this case: code 7 needs no start line.
        self.seam_env(**{SEAM_FAIL: "3"})
        child, got = self.start_raced("racedwrite")
        self.assertEqual(got, self.ended_early("racedwrite", "write-failed"))
        self.assertEqual(child.returncode, 7)

    # --- started, and running or ended as asked --------------------------------------

    def test_a_live_sampler_is_said_as_started_and_runs_on(self):
        # Plant: S-LIVEEARLY (a sampler with no exit code yet taken for one that has ended).
        got = self.call_start("live", self.launch)
        child = self.children[-1]
        self.assertIsNone(child.poll(), "The sampler had ended when start returned")
        self.assertEqual(got, self.started("live", child))

    def test_start_does_not_wait_once_it_sees_the_start_line(self):
        # Plant: S-LATESLEEP (start sleeps once more after it has seen a live sampler's start line).
        def popen(argv, **kwargs):
            child = self.launch(argv, **kwargs)
            self.wait_start_line("nowait")
            return child

        got = self.call_start(
            "nowait",
            popen,
            sleep=lambda _s: self.fail("Start slept, with a live sampler's start line there when it first looked"),
        )
        child = self.children[-1]
        self.assertIsNone(child.poll(), "The sampler had ended when start returned")
        self.assertEqual(got, self.started("nowait", child))

    def test_a_run_that_ended_as_asked_is_said_as_started(self):
        # Plant: S-ZEROMARKER (a sampler that exited 0 is start's own only by the marker, which it has
        # removed).
        def stop(_child):
            with open(os.path.join(self.home, "agentspace-samples", "stop-file.stop"), "w"):
                pass

        for reason, opts, act in (
            ("deadline", ["--for", "1s"], None),
            ("stop-file", [], stop),
            ("signal", [], lambda child: child.terminate()),
        ):
            with self.subTest(reason=reason):
                child, got = self.start_after(reason, *opts, act=act)
                self.assertEqual(got, self.started(reason, child))
                self.assertEqual((self.end_of(reason)["reason"], child.returncode), (reason, 0))

    def test_a_sampler_killed_after_it_ended_as_asked_is_said_as_started(self):
        # Plant: S-KILLFIRST (as above).
        for reason in ("deadline", "stop-file", "signal"):
            with self.subTest(reason=reason):
                run = "killed-" + reason
                child, got = self.start_after(
                    run, act=lambda child: self.kill_after_end_line(run, child, reason=reason, t=self.now.isoformat())
                )
                self.assertEqual(got, self.started(run, child))
                self.assertEqual(child.returncode, -signal.SIGKILL)

    def test_another_exit_code_after_an_end_as_asked_is_said_as_started(self):
        # Plant: S-ASKEDFAILED (an exit code other than 0 is an early end whatever the end line says).
        child, got = self.start_standin(
            "asked1",
            code=1,
            lines=[
                {"kind": "start", "deadline": self.now.isoformat()},
                {"kind": "end", "t": self.now.isoformat(), "reason": "deadline", "samples": 0},
            ],
        )
        self.assertEqual(got, self.started("asked1", child))
        self.assertEqual(child.returncode, 1)

    # --- did not start --------------------------------------------------------------

    def test_a_failed_write_of_the_start_line_is_said_as_not_started(self):
        # Plant: S-START7 (a start line that could not be written exits 7).
        self.seam_env(**{SEAM_FAIL: "1"})
        child, got = self.start_after("first")
        self.assertEqual(
            got,
            (
                1,
                "",
                "The sampler could not write the record %s, so it did not start; "
                "the journal says why (journalctl -t agentspace-sample).\n" % self.record_path("first"),
            ),
        )
        self.assertEqual(child.returncode, 5)

    def test_the_floor_at_start_is_said_as_not_started(self):
        # Plant: S-STARTFLOOR7 (a floor found before the start line exits 7).
        self.seam_env(**{SEAM_FREE: self.free_file(FLOOR_BYTES - 1)})
        child, got = self.start_after("underfloor")
        self.assertEqual(
            got,
            (
                1,
                "",
                (
                    "The record's disk has under 128 MiB free, the sampler's floor, so "
                    "it did not start; the journal says how much "
                    "(journalctl -t agentspace-sample).\n"
                ),
            ),
        )
        self.assertEqual(child.returncode, 6)

    def test_an_unexpected_error_before_the_start_line_is_said_as_not_started(self):
        # Plant: S-STARTERROR7 (an unexpected error in setup() exits 7).
        # The error is raised inside setup(), which reads the free space before it creates the record.
        self.seam_env(**{SEAM_FREE: self.free_file(ROOM_BYTES)})
        self.set_error()
        child, got = self.start_after("errorfirst")
        self.assertEqual(got, self.exited_before(1, "; see " + self.error_file("errorfirst")))
        self.assertEqual(child.returncode, 1)

    def test_an_unexpected_error_between_setup_and_the_start_line_is_said_as_not_started(self):
        # Plant: S-CRASH7 (an unexpected error exits 7 from the end of setup() on).
        # read_meminfo raises: setup() is done, and the marker is not written yet.
        path = os.path.join(self.tmp, "meminfo")
        with open(path, "w") as f:
            f.write("MemTotal: junk kB\n")
        self.seam_env(**{SEAM_MEMINFO: path})
        child, got = self.start_after("errormem")
        self.assertEqual(got, self.exited_before(1, "; see " + self.error_file("errormem")))
        self.assertEqual(child.returncode, 1)

    def test_an_unexpected_error_in_the_start_lines_write_is_said_as_not_started(self):
        # Plant: S-CRASH7 (as above).
        # Plant: S-CRASHMARKER (an unexpected error exits 7 from just before the marker is written).
        def launch(argv, **kwargs):
            return self.launch_to_exit([argv[0], "-c", BROKEN_WRITE_CODE, argv[1]], **kwargs)

        got = self.call_start("errorline", launch)
        self.assertEqual(got, self.exited_before(1, "; see " + self.error_file("errorline")))
        self.assertEqual(self.children[-1].returncode, 1)

    def test_a_lock_that_cannot_be_opened_is_said_as_not_started(self):
        # Plant: S-SETUPWRITE7 (an OSError in setup() exits 7).
        # A folder cannot be opened for writing, by root either.
        os.makedirs(os.path.join(self.home, "agentspace-samples", "sampler.lock"))
        child, got = self.start_after("nolock")
        self.assertEqual(
            got,
            (
                1,
                "",
                "The sampler could not write the record %s, so it did not start; "
                "the journal says why (journalctl -t agentspace-sample).\n" % self.record_path("nolock"),
            ),
        )
        self.assertEqual(child.returncode, 5)

    def test_a_record_with_no_start_line_is_said_as_not_started_whatever_the_marker_names(self):
        # Plant: S-NOKIND (any first line of the record taken for a start line).
        child, got = self.start_standin("nokind", lines=[{"kind": "host", "seq": 1}], code=1)
        self.assertEqual(got, self.exited_before(1))
        self.assertEqual(child.returncode, 1)

    def test_an_exit_0_with_no_start_line_is_said_as_not_started(self):
        # Plant: S-NORECORD (an exit status 0 or a kill taken as started with no start line).
        child, got = self.start_standin("nothing", code=0)
        self.assertEqual((child.returncode, got), (0, self.exited_before(0)))

    def test_a_kill_before_the_start_line_is_said_as_not_started(self):
        # Plant: S-NORECORD (as above).
        child, got = self.start_standin("killedfirst", signal=signal.SIGKILL)
        self.assertEqual((child.returncode, got), (-9, self.exited_before(-9)))

    def test_codes_3_to_6_are_said_as_not_started_whatever_the_marker_names(self):
        # Plant: S-REFUSALLAST (codes 3 to 6 looked at only when no start line is start's own).
        start = {"kind": "start", "deadline": self.now.isoformat()}
        for code, rc, want in (
            (3, 2, "A sampler is already running. One sampler runs at a time.\n"),
            (4, 2, "The record %s already exists; choose another run name.\n"),
            (
                5,
                1,
                (
                    "The sampler could not write the record %s, so it did not start; the journal says "
                    "why (journalctl -t agentspace-sample).\n"
                ),
            ),
            (
                6,
                1,
                (
                    "The record's disk has under 128 MiB free, the sampler's floor, so it did not "
                    "start; the journal says how much (journalctl -t agentspace-sample).\n"
                ),
            ),
        ):
            with self.subTest(code=code):
                run = "refused%d" % code
                _child, got = self.start_standin(run, lines=[start], code=code)
                self.assertEqual(got, (rc, "", want.replace("%s", self.record_path(run))))

    # --- another start's record -----------------------------------------------------

    def start_beside(self, run, launch, *opts, after=None, first_line=None):
        """Start, which finds another start's record of the same run, made once start had looked for
        one. after is called with the other sampler, and launch gives start's own. Returns the other
        sampler, start's own, and what start gave."""

        def popen(argv, **kwargs):
            other = self.launch(argv, **kwargs)
            self.wait_start_line(run)
            if after is not None:
                after(other)
            return launch(argv, **kwargs)

        got = self.call_start(run, popen, *opts, first_line=first_line)
        return self.children[0], self.children[1], got

    def launch_to_exit(self, argv, **kwargs):
        child = self.launch(argv, **kwargs)
        self.wait_exit(child)
        return child

    def test_a_live_samplers_record_is_not_taken_for_starts_own(self):
        # Plant: S-OWNBYRECORD (any start line in the record taken for start's own).
        other, child, got = self.start_beside("twice", self.launch_to_exit)
        self.assertEqual(
            got, (2, "", "A sampler is already running: run twice, PID %d. One sampler runs at a time.\n" % other.pid)
        )
        self.assertEqual(child.returncode, 3)
        self.assertIsNone(other.poll(), "The other sampler had ended")

    def test_a_live_samplers_record_is_not_taken_for_starts_own_while_its_own_starts(self):
        # Plant: S-OWNBYRECORD (as above).
        looked = os.path.join(self.tmp, "looked")
        reads = []

        def launch(argv, **kwargs):
            return self.launch([argv[0], "-c", STANDIN_CODE, json.dumps({"until": looked, "code": 3})], **kwargs)

        def first_line(real, path):
            reads.append(real(path))
            if len(reads) == 2:  # One pass has seen the other's record beside a live sampler of its own.
                with open(looked, "w"):
                    pass
            return reads[-1]

        other, _child, got = self.start_beside("starting", launch, first_line=first_line)
        self.assertEqual(
            got,
            (2, "", "A sampler is already running: run starting, PID %d. One sampler runs at a time.\n" % other.pid),
        )
        self.assertEqual(reads[0]["kind"], "start")

    def test_a_kill_beside_another_samplers_record_is_said_as_not_started(self):
        # Plant: S-OWNBYRECORD (as above).
        def launch(argv, **kwargs):
            return self.launch_to_exit([argv[0], "-c", STANDIN_CODE, json.dumps({"signal": signal.SIGKILL})], **kwargs)

        _other, child, got = self.start_beside("killedbeside", launch)
        self.assertEqual((child.returncode, got), (-9, self.exited_before(-9)))

    def test_an_ended_samplers_record_is_not_taken_for_starts_own(self):
        # Plant: S-OWNBYRECORD (as above).
        _other, child, got = self.start_beside("taken", self.launch_to_exit, "--for", "1s", after=self.wait_exit)
        self.assertEqual(
            got, (2, "", "The record %s already exists; choose another run name.\n" % self.record_path("taken"))
        )
        self.assertEqual(child.returncode, 4)

    # --- the watchdog ---------------------------------------------------------------

    def watchdog_code(self, run, fail_write):
        """The status the watchdog ends the sampler with, and the end line it leaves: it is called past
        its time on a sampler whose main thread has written nothing since its start line."""
        folder = os.path.join(self.home, "agentspace-samples")
        os.makedirs(folder, exist_ok=True)
        module = load_sampler_module()
        with mock.patch.dict(os.environ, self.env, clear=True):
            sampler = module.Sampler(
                {
                    "run": run,
                    "interval_s": 1,
                    "for_s": 1,
                    "match": self.NO_SESSION,
                    "folder": folder,
                    "starter_pid": 0,
                    "starter_ticks": 0,
                }
            )
        sampler.fd = os.open(self.record_path(run), os.O_WRONLY | os.O_CREAT | os.O_APPEND)
        self.addCleanup(os.close, sampler.fd)
        sampler.fail_write = fail_write
        with mock.patch.object(module.os, "_exit") as ended:
            sampler.watchdog(0)
        self.assertEqual(ended.call_count, 1)
        return ended.call_args.args[0], self.end_of(run)["reason"]

    def test_the_watchdog_exits_7_when_its_end_line_cannot_be_written(self):
        # Plant: S-WATCHDOG5 (the watchdog exits 5 for it, as it did).
        self.assertEqual(self.watchdog_code("dogfailed", 1), (7, "write-failed"))

    def test_the_watchdog_exits_0_with_its_end_line_written(self):
        # Plant: S-WATCHDOGSEVEN (the watchdog exits 7 whatever it wrote).
        self.assertEqual(self.watchdog_code("dogwrote", None), (0, "deadline"))


class TestStartWait(SampleTestBase):
    """Start waits START_WAIT_S, 15 seconds (D141, A2, #0354), for the detached sampler's start line,
    then sends it SIGTERM and exits 1 with its message. The wait is the product's own and no seam, so
    the case waits it out.

    The sampler that never writes a start line is the real one, held where it reads the free-space
    seam (AGENTSPACE_SAMPLE_TEST_FREE) before it creates its record: the seam names a FIFO with no
    writer, and the sampler blocks opening it, with its lock held and no start line written. It gets
    its free space only when the test writes to the FIFO afterwards, and the end line it then writes
    shows the SIGTERM it was sent. No sampler code or seam is added for it."""

    def sampler_pid(self):
        """The PID of this test's detached sampler (`_sample`), found by its command line and its HOME."""
        want = [os.path.abspath(SCRIPT), "_sample"]
        for name in os.listdir("/proc"):
            if not name.isdigit():
                continue
            try:
                with open("/proc/%s/cmdline" % name, "rb") as f:
                    argv = f.read().decode(errors="replace").split("\0")
                with open("/proc/%s/environ" % name, "rb") as f:
                    environ = f.read().decode(errors="replace").split("\0")
            except OSError:
                continue
            if argv[1:3] == want and "HOME=" + self.home in environ:
                return int(name)
        return None

    def test_a_sampler_with_no_start_line_is_sent_sigterm_and_start_exits_1(self):
        # Plant: S-WAIT-HALF (START_WAIT_S set to 0.5, so start gives up before 15 seconds).
        # Plant: S-NOTERM (the SIGTERM after the wait removed, so the sampler runs on).
        stub = self.make_stub()
        fifo = os.path.join(self.tmp, "free.fifo")
        os.mkfifo(fifo)
        self.runs.append("nostart")
        began = time.monotonic()
        rc, so, se = self.sample(
            "start", "nostart", "--interval", "1", "--match", stub.match, env=dict(self.env, **{SEAM_FREE: fifo})
        )
        waited = time.monotonic() - began
        pid = self.sampler_pid()
        if pid is not None:
            self.pids.append(pid)
        self.assertEqual((rc, so), (1, ""), "start: err=%r" % se)
        self.assertEqual(se, "The sampler wrote no start line within 15 seconds; it was sent SIGTERM.\n")
        # There is no bound above but the hang limit on the call: load alone can make a start long.
        self.assertGreaterEqual(waited, 15, "Start gave up after %.1f s" % waited)
        self.assertIsNotNone(pid, "The sampler was not found running")
        self.assertFalse(os.path.exists(self.record_path("nostart")))
        # Give the held sampler its free space: it writes its start line, finds the SIGTERM it was
        # sent, and ends its run with reason signal before its first sample. A plain file takes the
        # FIFO's place first, so a sampler that was sent nothing goes on to a sample and is caught by it.
        fd = self.open_for_reader(fifo)
        try:
            self.set_free(ROOM_BYTES, fifo)
            os.write(fd, b"%d\n" % ROOM_BYTES)
        finally:
            os.close(fd)
        self.assertTrue(
            wait_for(lambda: len(self.records("nostart")) >= 2, HANG_S),
            "The sampler wrote nothing after its start line within %s s" % HANG_S,
        )
        end = self.records("nostart")[1]
        self.assertEqual((end["kind"], end.get("reason")), ("end", "signal"), "The sampler was not sent SIGTERM")
        self.wait_gone(pid)


class TestWriteFailure(SampleTestBase):
    """A failed write ends the sampler with a last line that says so (pin 2).

    RFC 2119 keywords; the capitals are load-bearing. Its K-th write fails after half its bytes
    (the seam), so the record holds one cut line, and the end line MUST follow on a line of its own.
    """

    def run_failing(self, run, k=3):
        stub = self.make_stub()
        self.seam_env(**{SEAM_FAIL: str(k)})
        pid, _ = self.start(run, "--interval", FAIL_INTERVAL, "--match", stub.match)
        self.wait_ended_before(run, pid, k)  # Write k is sample k - 1.
        return pid

    def test_failed_write_ends_with_a_write_failed_end_line(self):
        # Plant: S-NOEND (no end line attempted after a failed write).
        self.run_failing("wend")
        lines = self.raw_lines("wend")
        end = lines[-1]
        self.assertIsNotNone(end, "The last line is cut")
        self.assertEqual(
            {k: end.get(k) for k in ("kind", "reason", "samples", "error")},
            {"kind": "end", "reason": "write-failed", "samples": 1, "error": "ENOSPC"},
        )
        self.assertRegex(end["t"], T_RE)
        self.assertTrue(self.record_ends_with_newline("wend"))

    def test_cut_line_is_the_only_one_and_sits_before_the_end_line(self):
        # Plant: S-NOEND (as above).
        # Plant: S-NOJOIN (the end line written with no newline before it, so it joins the cut line).
        self.run_failing("wcut")
        lines = self.raw_lines("wcut")
        cut = [i for i, r in enumerate(lines) if r is None]
        self.assertEqual(cut, [len(lines) - 2], "Cut lines at %r of %d" % (cut, len(lines)))

    def test_whole_samples_before_the_failure_are_kept(self):
        # Plant: none. A control: no fault of the failure path is known to lose the whole samples.
        self.run_failing("wkept")
        lines = [r for r in self.raw_lines("wkept") if r is not None]
        self.assertEqual([r["kind"] for r in lines[:3]], ["start", "host", "session"])
        self.assertEqual([r["seq"] for r in lines[1:3]], [1, 1])

    def test_failed_write_ends_the_sampler(self):
        # Plant: S-KEEPGOING (the failure swallowed, so the sampler runs on).
        pid = self.run_failing("wgone")
        self.assertTrue(self.gone(pid))

    def test_status_after_a_failed_write_says_no_sampler_is_running(self):
        # Plant: S-KEEPGOING (as above).
        self.run_failing("wstatus")
        rc, so, se = self.sample("status")
        self.assertEqual((rc, so, se), (0, "No sampler is running.\n", ""))

    def test_stop_after_a_failed_write_says_the_record_is_partial(self):
        # Plant: S-STOPNOTE (stop says nothing of a partial record).
        # Plant: S-NOEND (as above).
        self.run_failing("wstop")
        end = self.end_of("wstop")
        rc, so, se = self.sample("stop", "wstop")
        self.assertEqual((rc, se), (0, ""))
        lines = so.splitlines()
        self.assertEqual(len(lines), 2, "Stop printed %d lines" % len(lines))
        self.assertRegex(
            lines[0],
            r"^The sampler for run wstop had already ended: write-failed, "
            r"after 1 samples?\.$",
        )
        self.assertEqual(
            lines[1], "The record is partial: the sampler ended early, at %s." % clock_text(parse_t(end["t"]))
        )

    def test_file_size_limit_leaves_no_end_line_and_stop_points_at_the_journal(self):
        # Plant: S-STOPJOURNAL (stop's message for a record with no end line left as it was).
        stub = self.make_stub()
        pid, _ = self.start("wlimit", "--interval", "1", "--match", stub.match, preexec_fn=limit_file_size)
        self.wait_gone(pid)
        lines = self.raw_lines("wlimit")
        self.assertFalse([r for r in lines if r is not None and r.get("kind") == "end"])
        rc, so, se = self.sample("stop", "wlimit")
        want = (
            "The sampler for run wlimit is not running, and its record has no end line; "
            "the journal may say why (journalctl -t agentspace-sample).\n"
        )
        self.assertEqual((rc, so, se), (1, "", want))


class TestDiskFloor(SampleTestBase):
    """The disk floor of 128 MiB, 134217728 bytes (pin 3), planted with the free-space seam.

    RFC 2119 keywords; the capitals are load-bearing. A sampler MUST end when the free space is
    strictly under the floor, and MUST NOT write a sample taken under it.
    """

    def test_floor_ends_with_a_disk_floor_end_line(self):
        # Plant: S-FLOOROFF (the floor check removed).
        _pid, end = self.run_to_floor("floor")
        hosts = [r for r in self.records("floor", strict=True) if r["kind"] == "host"]
        self.assertEqual(
            {k: end.get(k) for k in ("kind", "reason", "samples", "free_bytes", "floor_bytes")},
            {
                "kind": "end",
                "reason": "disk-floor",
                "samples": len(hosts),
                "free_bytes": FLOOR_BYTES - 1,
                "floor_bytes": FLOOR_BYTES,
            },
        )

    def test_floor_ends_the_sampler(self):
        # Plant: S-FLOOROFF (as above).
        pid, _end = self.run_to_floor("floorgone")
        self.assertTrue(self.gone(pid))

    def test_no_sample_is_written_under_the_floor(self):
        # Plant: S-FLOORLATE (the floor checked after the sample is written).
        # Plant: S-FLOOROFF (as above).
        _pid, end = self.run_to_floor("floorlate")
        hosts = [r for r in self.records("floorlate", strict=True) if r["kind"] == "host"]
        self.assertGreaterEqual(len(hosts), 2)
        self.assertEqual(len(hosts), end["samples"])
        under = [h["seq"] for h in hosts if h["disk_free_bytes"] < FLOOR_BYTES]
        self.assertEqual(under, [], "Samples written under the floor: %r" % (under,))

    def test_free_exactly_at_the_floor_keeps_sampling(self):
        # Plant: S-FLOORLE (the floor compared with <= in place of <).
        stub = self.make_stub()
        self.seam_env(**{SEAM_FREE: self.free_file(FLOOR_BYTES)})
        pid, _ = self.start("atfloor", "--interval", "1", "--match", stub.match)
        wait_for(lambda: self.last_seq("atfloor") >= 4 or self.gone(pid), HANG_S)
        self.assertFalse(self.gone(pid), "The sampler ended at exactly the floor")
        self.assertGreaterEqual(self.last_seq("atfloor"), 4)
        self.assertEqual([r for r in self.records("atfloor") if r["kind"] == "end"], [])

    def test_an_unreadable_free_reading_is_not_under_the_floor(self):
        # Plant: S-UNKNOWNFLOOR (a reading that cannot be read taken as zero bytes free).
        stub = self.make_stub()
        path = os.path.join(self.tmp, "free-garbage")
        with open(path, "w") as f:
            f.write("not a number")
        self.seam_env(**{SEAM_FREE: path})
        pid, _ = self.start("unknown", "--interval", "1", "--match", stub.match)
        wait_for(lambda: self.last_seq("unknown") >= 3 or self.gone(pid), HANG_S)
        self.assertFalse(self.gone(pid), "The sampler ended on a reading it could not read")
        self.assertGreaterEqual(self.last_seq("unknown"), 3)
        self.assertEqual([r for r in self.records("unknown") if r["kind"] == "end"], [])

    def test_stop_after_a_floor_end_says_the_record_is_partial(self):
        # Plant: S-STOPNOTE (stop says nothing of a partial record).
        _pid, end = self.run_to_floor("floorstop")
        rc, so, se = self.sample("stop", "floorstop")
        self.assertEqual((rc, se), (0, ""))
        lines = so.splitlines()
        self.assertEqual(len(lines), 2, "Stop printed %d lines" % len(lines))
        self.assertRegex(
            lines[0],
            r"^The sampler for run floorstop had already ended: disk-floor, "
            r"after \d+ samples?\.$",
        )
        self.assertEqual(
            lines[1], "The record is partial: the sampler ended early, at %s." % clock_text(parse_t(end["t"]))
        )

    def test_stop_after_a_clean_end_says_nothing_of_a_partial_record(self):
        # Plant: S-STOPNOTEALWAYS (the partial-record line printed after every end).
        stub = self.make_stub()
        pid, _ = self.start("cleanstop", "--interval", "1", "--for", "3s", "--match", stub.match)
        self.wait_end("cleanstop")
        self.wait_gone(pid)
        rc, so, se = self.sample("stop", "cleanstop")
        self.assertEqual((rc, se), (0, ""))
        self.assertEqual(len(so.splitlines()), 1, "Stop printed %d lines" % len(so.splitlines()))
        self.assertNotIn("partial", so)


class TestSeamsAndNewMembers(SampleTestBase):
    """The second format's additive members (pin 8) and the seams that plant them (pin 4)."""

    def test_record_under_a_seam_names_it(self):
        # Plant: S-SEAMMUTE (test_seams never written).
        stub = self.make_stub()
        journal = self.open_journal()
        self.seam_env(**{SEAM_FREE: self.free_file(ROOM_BYTES), SEAM_LOG: journal.path})
        self.start("seamed", "--interval", "1", "--match", stub.match)
        self.wait_session("seamed")
        start = self.records("seamed")[0]
        self.assertEqual(start["kind"], "start")
        self.assertEqual(start.get("test_seams"), sorted([SEAM_FREE, SEAM_LOG]))

    def test_record_without_seams_names_none(self):
        # Plant: S-SEAMALWAYS (test_seams written, empty, when no seam is set).
        stub = self.make_stub()
        self.start("unseamed", "--interval", "1", "--match", stub.match)
        self.wait_session("unseamed")
        self.assertNotIn("test_seams", self.records("unseamed")[0])

    def test_host_line_carries_the_free_bytes(self):
        # Plant: S-FREEFIELD (disk_free_bytes not taken from the reading the floor check uses).
        stub = self.make_stub()
        self.seam_env(**{SEAM_FREE: self.free_file(ROOM_BYTES)})
        self.start("freefield", "--interval", "1", "--match", stub.match)
        self.wait_session("freefield", lambda s: s["seq"] >= 3)
        hosts = [r for r in self.records("freefield") if r["kind"] == "host"]
        self.assertGreaterEqual(len(hosts), 2)
        self.assertEqual([h["disk_free_bytes"] for h in hosts], [ROOM_BYTES] * len(hosts))

    def test_host_line_free_bytes_without_a_seam_is_a_real_reading(self):
        # Plant: S-FREENULL (disk_free_bytes null on every host line).
        stub = self.make_stub()
        self.start("freereal", "--interval", "1", "--match", stub.match)
        self.wait_session("freereal", lambda s: s["seq"] >= 2)
        hosts = [r for r in self.records("freereal") if r["kind"] == "host"]
        self.assertGreaterEqual(len(hosts), 2)
        total = os.statvfs(self.home).f_blocks * os.statvfs(self.home).f_frsize
        for h in hosts:
            self.assertIsInstance(h["disk_free_bytes"], int)
            self.assertGreater(h["disk_free_bytes"], 0)
            self.assertLessEqual(h["disk_free_bytes"], total)

    def test_sampler_names_the_fourth_format(self):
        # Plant: S-VERSION (the version left at agentspace-sample 3).
        stub = self.make_stub()
        self.start("version", "--interval", "1", "--match", stub.match)
        self.wait_session("version")
        self.assertEqual(self.records("version")[0]["sampler"], "agentspace-sample 4")
        rc, so, se = self.sample("--version")
        self.assertEqual((rc, so, se), (0, "agentspace-sample 4\n", ""))


class Harness(SampleTestBase):
    """A test case's machinery with no test of its own, for a scenario that several cases read."""

    def noop(self):
        pass


class ScenarioBase(unittest.TestCase):
    """A scenario is played once for its class, and each case reads what it left (E1.0-T01-S01).

    RFC 2119 keywords; the capitals are load-bearing. play() MUST NOT let a failed scenario end the
    class with one error: it stores the failure, and every case of the class then fails by its own
    name. A case MUST NOT print, log or format the environment of any process it started, or any
    value held in one (AGENTS.md, "Terry's real files in a review"); it reports by name or count.
    """

    run_name: str  # Each scenario's own
    base: Any  # Any: the line a scenario starts from, as read

    failure = None

    @classmethod
    def setUpClass(cls):
        cls.h = Harness("noop")
        cls.h.setUp()
        cls.addClassCleanup(cls.h.doCleanups)  # They wait for the stand-ins; it runs after tearDown, which ends them
        cls.addClassCleanup(cls.h.tearDown)
        try:
            cls.play(cls.h)
        except Exception as e:
            cls.failure = "The scenario failed: %s: %s" % (type(e).__name__, e)

    @classmethod
    def play(cls, h):
        raise NotImplementedError

    def setUp(self):
        if self.failure:
            self.fail(self.failure)

    @classmethod
    def start_with_stub(cls, h, run):
        stub = h.make_stub()
        h.seam_env(**{SEAM_FREE: h.free_file(ROOM_BYTES)})  # For held_between_samples.
        h.start(run, "--interval", "1", "--match", stub.match)
        return stub, h.wait_session(run)

    @classmethod
    def play_fast_orphan(cls, h, stub, new_session, env=None):
        """Plays a burning orphan from its launch to its end, over a running sampler. The shell that
        launches it ends while the sampler is held, so no sample can see the orphan as a descendant.
        Samples fall while it burns, while it holds and after it has ended, so the last one holds all
        the CPU it used."""
        run = cls.run_name
        with h.held_between_samples(run) as cls.seq_before:
            burner = h.launch_burner(stub, "o", "plain", "exit 0", new_session, env)
            h.wait_orphaned(burner)
        h.wait_sample_after_cpu(run, burner, BURN_S)
        cls.used = burner.hold()
        h.wait_fresh_session(run)
        burner.end()
        h.wait_reaped(burner.pid())
        cls.seq_ended = h.last_seq(run) + 1  # The last sample whose scan can have begun before its end.
        h.wait_samples_after(run, 3)

    def rise(self, line):
        return line["tools"]["cpu_s"] - self.base["tools"]["cpu_s"]


class LineageScenario(ScenarioBase):
    """The stub root leads its session. A shell it runs ends at once, leaving a burning orphan in the
    root's session, with no CLAUDE_PID, that no sample saw as a descendant."""

    run_name = "lineage"

    @classmethod
    def play(cls, h):
        stub, cls.base = cls.start_with_stub(h, cls.run_name)
        cls.play_fast_orphan(h, stub, False)
        cls.lines = h.sessions(cls.run_name)

    def test_fast_orphan_of_a_session_leader_stub_is_counted(self):
        # Plant: S-LINEAGEOFF (tier C, the session lineage, removed).
        self.h.assert_cpu_counted(self.rise(self.lines[-1]), self.used, self.used)


class ClaudePidScenario(ScenarioBase):
    """A shell that leads a new session ends at once, leaving a burning orphan whose session leader is
    gone and whose environment holds CLAUDE_PID, the stub root's PID, and a canary variable. The
    sampler runs on until 3 samples after the orphan has ended, and its journal socket is bound, so
    every place a byte of the orphan's environment could go is read."""

    run_name = "claudepid"
    canary_name = "AGENTSPACE_TEST_CANARY"

    @classmethod
    def play(cls, h):
        journal = h.open_journal()
        h.seam_env(**{SEAM_LOG: journal.path, SEAM_FREE: h.free_file(ROOM_BYTES)})
        stub = h.make_stub()
        h.runs.append(cls.run_name)
        rc, start_out, start_err = h.sample("start", cls.run_name, "--interval", "1", "--match", stub.match)
        h.assertEqual(rc, 0, "start: rc=%s" % rc)
        pid = h.pid_from(start_out, cls.run_name)
        h.pids.append(pid)
        cls.base = h.wait_session(cls.run_name)
        canary = uuid.uuid4().hex
        env = {"CLAUDE_PID": str(stub.root.pid), cls.canary_name: canary}
        cls.play_fast_orphan(h, stub, True, env)
        h.wait_session(cls.run_name, lambda s: s["seq"] >= 10)
        rc, stop_out, stop_err = h.sample("stop", cls.run_name)
        h.wait_gone(pid)  # Stop gives up after 3 intervals, and the files below MUST be the last ones.
        cls.lines = h.sessions(cls.run_name)
        cls.counted = any(s["tools"].get("orphan_procs", 0) >= 1 for s in cls.lines)

        # Every place the orphan's environment could reach, by the name of the place. The canary's
        # value is compared and never kept in a message.
        surfaces = {
            "start stdout": start_out.encode(),
            "start stderr": start_err.encode(),
            "stop stdout": stop_out.encode(),
            "stop stderr": stop_err.encode(),
            "journal": journal.joined(),
        }
        folder = os.path.join(h.home, "agentspace-samples")
        for name in sorted(os.listdir(folder)):
            kind = (
                "record"
                if name.endswith(".jsonl")
                else "error file"
                if name.endswith(".error")
                else "marker"
                if name == "sampler.json"
                else "other file"
            )
            with open(os.path.join(folder, name), "rb") as f:
                surfaces[kind] = surfaces.get(kind, b"") + f.read()
        needle = canary.encode()
        cls.leaks = sorted(name for name, data in surfaces.items() if needle in data)
        cls.surface_count = len(surfaces)

    def test_fast_orphan_carrying_claude_pid_is_counted(self):
        # Plant: S-CLAUDEPIDOFF (tier D, the CLAUDE_PID match, removed).
        self.h.assert_cpu_counted(self.rise(self.lines[-1]), self.used, self.used)

    def test_tools_cpu_never_drops_when_an_orphan_ends(self):
        # Plant: S-DEPARTEDOFF (no departed sum: an ended orphan's CPU leaves tools.cpu_s).
        values = [s["tools"]["cpu_s"] for s in self.lines]
        self.assertGreaterEqual(len(values), 10)
        seqs = [s["seq"] for s in self.lines]
        self.assertLessEqual(seqs[0], self.seq_before, "No sample came before the orphan")
        self.assertGreater(seqs[-1], self.seq_ended, "No sample came after the orphan had ended")
        drops = [i for i, (a, b) in enumerate(itertools.pairwise(values)) if b < a]
        self.assertEqual(drops, [], "tools.cpu_s fell after sample lines %r" % (drops,))

    def test_ended_orphans_cpu_is_kept_in_departed(self):
        # Plant: S-DEPARTEDOFF (as above).
        departed = self.lines[-1]["tools"]["departed_cpu_s"]
        self.assertGreaterEqual(
            departed, self.used - CPU_UNDER_S, "The ended orphan had used %.2f s of CPU" % self.used
        )
        self.assertLessEqual(
            departed, self.used + CPU_OVER_S, "The ended orphan had used only %.2f s of CPU" % self.used
        )

    def test_session_lines_carry_the_departed_and_orphan_members(self):
        # Plant: S-NOMEMBERS (departed_cpu_s and orphan_procs left off the session line).
        for s in self.lines:
            self.assertEqual({"departed_cpu_s", "orphan_procs"} - set(s["tools"]), set())
            self.assertIsInstance(s["tools"]["departed_cpu_s"], (int, float))
            self.assertIsInstance(s["tools"]["orphan_procs"], int)

    def test_orphan_environment_never_reaches_any_output(self):
        # Plant: S-ENVLEAK (the orphan's environment written into the record).
        # Plant: S-CLAUDEPIDOFF (the orphan is never counted, so its environment was never read and
        # the case proves nothing).
        self.assertTrue(self.counted, "The orphan was never counted, so its environment was not read")
        self.assertGreaterEqual(self.surface_count, 6)
        self.assertEqual(self.leaks, [], "The canary reached: %s" % ", ".join(self.leaks))


class SeenOrphanScenario(ScenarioBase):
    """A shell runs a burning orphan that leads its own session, with no CLAUDE_PID, and ends only once a
    sample has seen the orphan as a descendant."""

    run_name = "seen"

    @classmethod
    def play(cls, h):
        stub, cls.base = cls.start_with_stub(h, cls.run_name)
        tail, release = h.wait_tail("o")
        burner = h.launch_burner(stub, "o", "setsid", tail, False)
        cls.first = h.wait_fresh_session(cls.run_name)
        h.release_tail(release)
        h.wait_orphaned(burner)
        cls.line = h.wait_fresh_session(cls.run_name)
        cls.alive = not h.gone(burner.pid())

    def test_seen_orphan_is_counted_after_reparenting(self):
        # Plant: S-STICKYOFF (the live tree alone: attributed processes forgotten at each sample,
        # and tier C off).
        # The launching process, its shell and the orphan.
        self.assertEqual(self.first["tools"]["procs"], 3)
        self.assertEqual(self.first["tools"]["orphan_procs"], 0)
        self.assertTrue(self.alive, "The orphan ended before the sample was read")
        self.assertEqual(self.line["tools"]["orphan_procs"], 1, "The orphan was not counted after its shell ended")


class OrphansChildScenario(ScenarioBase):
    """As the seen orphan, but it burns nothing itself: after its shell ends it starts a burning child in
    a session of that child's own. Only the child's parent links it to the session."""

    run_name = "orphanchild"

    @classmethod
    def play(cls, h):
        stub, _ = cls.start_with_stub(h, cls.run_name)
        tail, release = h.wait_tail("o")
        burner = h.launch_burner(stub, "o", "setsid,fork", tail, False)
        # The base is a sample that has seen the orphan, so what launching it cost is in it.
        cls.base = h.wait_fresh_session(cls.run_name)
        h.release_tail(release)
        child = h.burner_started(burner.child())
        cls.mid, cls.low, cls.high = h.wait_sample_after_cpu(cls.run_name, child, BURN_S)
        cls.child_alive = not h.gone(child.pid())

    def test_orphans_child_is_counted(self):
        # Plant: S-STICKYOFF (the live tree alone: attributed processes forgotten at each sample,
        # and tier C off).
        # Plant: S-STICKYDESC (attributed processes kept, but not their descendants).
        self.assertTrue(self.child_alive, "The burning child ended before the sample")
        self.h.assert_cpu_counted(self.rise(self.mid), self.low, self.high)


class NoLineageScenario(ScenarioBase):
    """A shell that leads a new session ends at once, leaving a burning orphan with no CLAUDE_PID, no
    attributed ancestor and no attributed session. Its environment holds a decoy variable whose name
    only ends in CLAUDE_PID, set to the stub root's PID. The sampler is held until the shell and the
    process that ran it are gone: either is the session's own while it lives, and a sample of the
    orphan beneath them would make it the session's for good. The sampler then reads 4 samples while
    the orphan burns."""

    run_name = "nolineage"

    @classmethod
    def play(cls, h):
        stub, cls.base = cls.start_with_stub(h, cls.run_name)
        decoy = {"NOT_CLAUDE_PID": str(stub.root.pid)}
        with h.held_between_samples(cls.run_name) as seq:
            burner = h.launch_burner(stub, "o", "plain", "exit 0", True, decoy)
            h.wait_orphaned(burner)
        h.wait_session(cls.run_name, lambda s: s["seq"] >= seq + 4)
        cls.alive = not h.gone(burner.pid())
        cls.lines = [s for s in h.sessions(cls.run_name) if s["seq"] > seq]

    def test_fast_orphan_without_lineage_is_not_counted(self):
        # Plant: S-OVERCLAIM (every unattributed process that started after a session is claimed).
        # Plant: S-ENVSUBSTR (the decoy variable read as CLAUDE_PID).
        self.assertTrue(self.alive, "The orphan ended before the samples were read")
        self.assertGreaterEqual(len(self.lines), 4)
        self.assertEqual([s["tools"]["orphan_procs"] for s in self.lines], [0] * len(self.lines))

    def test_a_variable_that_only_ends_in_claude_pid_names_no_session(self):
        # Plant: S-ENVSUBSTR (CLAUDE_PID= found anywhere in the environment, not at a variable's start).
        # Plant: S-OVERCLAIM (as above: it fails this case too, since both plants count the decoy's orphan).
        self.assertTrue(self.alive, "The orphan ended before the samples were read")
        self.assertEqual(max(s["tools"]["procs"] for s in self.lines), 0)


class ReapedChildScenario(ScenarioBase):
    """A burning child of the stub root, which reaps it, so its CPU moves into the root's cutime and
    cstime. Samples fall while it burns, while it holds and after it is reaped."""

    run_name = "reaped"

    @classmethod
    def play(cls, h):
        stub, cls.base = cls.start_with_stub(h, cls.run_name)
        burner = h.spawn_burner(stub, "r")
        h.wait_sample_after_cpu(cls.run_name, burner, BURN_S)
        cls.used = burner.hold()
        h.wait_fresh_session(cls.run_name)
        burner.end()
        h.wait_reaped(burner.pid())
        h.wait_samples_after(cls.run_name, 3)
        h.wait_session(cls.run_name, lambda s: s["seq"] >= 8)
        cls.lines = h.sessions(cls.run_name)

    def test_reaped_childs_cpu_is_counted_once(self):
        # Plant: S-DOUBLE (an ended process's CPU added to the departed sum with no credit against
        # its parent's reaped CPU), and the existing test_cpu_burn_counts_in_tools_not_self.
        self.h.assert_cpu_counted(self.rise(self.lines[-1]), self.used, self.used)

    def test_reaped_child_leaves_nothing_in_departed(self):
        # Plant: S-DOUBLE (as above: the matched amount left in the departed sum, so a child
        # reaped by a counted parent stays in departed_cpu_s as well as in its parent's term). The
        # last line is 3 samples after the reap, past the one-sample window of ruling R4.
        self.assertEqual(self.lines[-1]["tools"]["departed_cpu_s"], 0.0)

    def test_tools_cpu_never_drops_when_a_counted_parent_reaps_a_child(self):
        # Plant: none. This is the case for ruling R4's remaining one-sample window: it asserts
        # tools.cpu_s, never departed_cpu_s. The window is a race of microseconds between two stat
        # reads, which no test can plant, so the case holds the invariant and names no plant.
        values = [s["tools"]["cpu_s"] for s in self.lines]
        self.assertGreaterEqual(len(values), 8)
        drops = [i for i, (a, b) in enumerate(itertools.pairwise(values)) if b < a]
        self.assertEqual(drops, [], "tools.cpu_s fell after sample lines %r" % (drops,))


def load_sampler_module(path=SCRIPT) -> Any:  # Any: the sampler loaded as a module, whose names no type knows
    """Loads the script as a module of its own, under a name that is not __main__, so main never
    runs. Each call returns a fresh module, so a stand-in set on one never reaches another. It MUST
    write nothing beside the script: SourceFileLoader would put bytecode in a __pycache__ there (M10)."""
    loader = importlib.machinery.SourceFileLoader("agentspace_sample_in_process", path)
    spec = importlib.util.spec_from_loader(loader.name, loader)
    module = importlib.util.module_from_spec(spec)  # pyright: ignore[reportArgumentType]  # A None fails the load here
    with mock.patch.object(sys, "dont_write_bytecode", True):
        loader.exec_module(module)
    return module


class InProcessLoad(unittest.TestCase):
    """Loading the sampler in process writes nothing beside it (D177 M10)."""

    def test_loading_the_sampler_writes_nothing_beside_it(self):
        # Plant: S-BYTECODE (this file's loader with bytecode caching left on).
        folder = tempfile.mkdtemp(prefix="asample-load-")
        self.addCleanup(shutil.rmtree, folder, ignore_errors=True)
        script = os.path.join(folder, "agentspace-sample")
        shutil.copyfile(SCRIPT, script)
        # The caller's own settings, python3 -B among them, MUST NOT hide what the loader writes.
        with mock.patch.object(sys, "dont_write_bytecode", False), mock.patch.object(sys, "pycache_prefix", None):
            module = load_sampler_module(script)
        self.assertEqual(module.SCRIPT_PATH, os.path.abspath(script))
        self.assertEqual(sorted(os.listdir(folder)), ["agentspace-sample"])


class InProcessLoop(unittest.TestCase):
    """Sampler.loop on a clock of the test's own, which only the loop's sleeps move. So when a sample falls
    due is exact, and no host is too slow for it (D177 M9)."""

    def test_the_loop_samples_at_the_interval_until_the_deadline(self):
        # Plant: S-INTERVAL2 (the loop samples at twice the interval).
        # Plant: S-INTERVALHALF (the loop samples at half the interval).
        # Plant: S-DEADLINEOFF (the loop's deadline check removed).
        module = load_sampler_module()
        sampler = module.Sampler(
            {
                "run": "inloop",
                "interval_s": 1,
                "for_s": 6,
                "match": "claude",
                "folder": "/nonexistent-in-process",
                "starter_pid": 0,
                "starter_ticks": 0,
            }
        )
        now, taken = [1000.0], []

        def sleep(seconds):
            now[0] += seconds
            self.assertLess(now[0], 1060, "The loop ran on past its deadline")

        clock = mock.Mock(spec=["monotonic", "sleep"])
        clock.monotonic = lambda: now[0]
        clock.sleep = sleep
        sampler.sample = lambda seq, free: taken.append((seq, now[0] - 1000))
        with mock.patch.object(module, "time", clock):
            self.assertEqual(sampler.loop(1000.0, 1006.0), "deadline")
        self.assertEqual(taken, [(1, 0), (2, 1), (3, 2), (4, 3), (5, 4), (6, 5)])


def stat(ppid, start, sid, utime=0, stime=0, cutime=0, cstime=0, state=b"S"):
    """One synthetic /proc/<pid>/stat reading, in the order read_stat returns it: (ppid, utime,
    stime, cutime, cstime, starttime, state, sid)."""
    return (ppid, utime, stime, cutime, cstime, start, state, sid)


class InProcessAttribution(unittest.TestCase):
    """Cases for Sampler.attribute, played in process over synthetic readings (the architect's
    ruling R5).

    RFC 2119 keywords; the capitals are load-bearing. A case MUST NOT start a process, read /proc
    or read an environment: each reading is a fixed tuple, and the only functions replaced are the
    module's read_stat, which answers the re-check after the scan, and claude_pid_of. A case MUST
    NOT print, log or format an environment value; none exists here. The session is PID 100,
    started at 1000 ticks, and the sampler's own PID is set to 0 so no synthetic PID is its own.
    """

    SESSION = 100
    SESSION_START = 1000

    def setUp(self):
        self.module = load_sampler_module()
        self.sampler = self.module.Sampler(
            {
                "run": "inproc",
                "interval_s": 1,
                "for_s": 60,
                "match": "claude",
                "folder": "/nonexistent-in-process",
                "starter_pid": 0,
                "starter_ticks": 0,
            }
        )
        self.sampler.pid = 0
        self.seq = 0
        self.after_scan = {}
        self.named = {}
        for name, stand_in in (("read_stat", self.read_stat), ("claude_pid_of", self.claude_pid_of)):
            patcher = mock.patch.object(self.module, name, stand_in)
            patcher.start()
            self.addCleanup(patcher.stop)

    def read_stat(self, pid):
        """The re-check's reading: what a process looks like after the scan, or gone."""
        if pid not in self.after_scan:
            raise FileNotFoundError(pid)
        return self.after_scan[pid]

    def claude_pid_of(self, pid):
        """The CLAUDE_PID an orphan carries, as a PID, or None."""
        return self.named.get(pid)

    def step(self, procs, reaped=()):
        """One sample's attribution over procs ({pid: stat}), as sample() sets it up. A PID in
        reaped is read by the scan and gone by the re-check. Returns tools.cpu_s in ticks, from
        the session line's own sum: the departed sum, the session's cutime and cstime, and each
        other counted process's raw ticks."""
        self.seq += 1
        children = {}
        for pid in sorted(procs):
            children.setdefault(procs[pid][0], []).append(pid)
        pid_key = {pid: (pid, st[5]) for pid, st in procs.items()}
        self.sampler.live = set(pid_key.values())
        self.after_scan = {pid: st for pid, st in procs.items() if pid not in reaped}
        session = pid_key[self.SESSION]
        self.sampler.attribute(self.seq, procs, children, pid_key, [session])
        state = self.sampler.sessions_state[session]
        own = procs[self.SESSION]
        return (
            state.departed
            + own[3]
            + own[4]
            + sum(ks.raw for key, ks in self.sampler.keys.items() if ks.session == session and key != session)
        )

    def session(self, **kw):
        return stat(1, self.SESSION_START, self.SESSION, **kw)

    def test_a_child_reaped_during_the_scan_is_counted_once(self):
        # Plant: S-RECHECK (the re-check after the scan removed: a counted process the scan read
        # alive but its parent reaped before the parent's own read is then counted live, and its
        # CPU is in its parent's cutime too). The child C (PID 200) is read first, alive at 450
        # ticks, and its parent P (PID 300) after the reap, holding C's 500. The series is
        # 310, 510, 510, 510: never falling, and C's CPU once. Without the re-check it is 960.
        p = lambda cut, c=None: {
            100: self.session(),
            300: stat(100, 3000, 100, utime=10, cutime=cut),
            **({} if c is None else {200: stat(300, 2000, 100, utime=c)}),
        }
        series = [
            self.step(p(0, 300)),
            self.step(p(500, 450), reaped=(200,)),
            self.step(p(500)),
            self.step(p(500)),
        ]
        self.assertEqual(series, [310, 510, 510, 510])

    def test_a_pending_entry_never_matches_an_absorbed_entry_of_an_earlier_sample(self):
        # Plant: S-MATCHORDER (a pending entry allowed to match an absorbed entry of an earlier
        # sample). The session's cutime rises by 500 at sample 2, from a child never counted. At
        # sample 3 its counted child E (400 ticks) is gone and nothing was reaped, so the 500
        # absorbed a sample ago MUST NOT pay off E's 400. The series is 400, 900, 900; with the
        # plant it is 400, 900, 500, a fall.
        e = {200: stat(100, 3000, 100, utime=400)}
        series = [
            self.step({100: self.session(), **e}),
            self.step({100: self.session(cutime=500), **e}),
            self.step({100: self.session(cutime=500)}),
        ]
        self.assertEqual(series, [400, 900, 900])

    def test_a_pid_seen_again_with_a_later_start_time_is_not_the_old_owners(self):
        # Plant: S-PIDREUSE-KEY (the start time dropped from an owned key's liveness test in tier
        # B, so a PID that comes back with a later start time is still the old owner's and its
        # descendants are claimed). The session's child C is PID 200, started at 2000 with 300
        # ticks. At sample 2 PID 200 is another process, started at 5000, outside the session,
        # with a child of 9000 ticks. Only C's 300 is the session's.
        first = {100: self.session(), 200: stat(100, 2000, 100, utime=300)}
        second = {
            100: self.session(),
            200: stat(1, 5000, 200, utime=50),
            210: stat(200, 5100, 200, utime=9000),
        }
        self.step(first)
        self.assertEqual(self.step(second), 300)

    def test_tier_c_refuses_an_orphan_that_started_before_the_leader_it_names(self):
        # Plant: S-PIDREUSE-START-C (tier C's start-time comparison removed). Both orphans carry
        # the session's ID, 100, a leader that started at 1000. The one that started at 1500 is
        # the session's (40 ticks); the one that started at 900 belongs to an earlier holder of
        # PID 100 (7000 ticks) and MUST NOT be counted.
        procs = {
            100: self.session(),
            400: stat(1, 1500, 100, utime=40),
            410: stat(1, 900, 100, utime=7000),
        }
        self.assertEqual(self.step(procs), 40)

    def test_tier_d_refuses_an_orphan_that_started_before_the_process_it_names(self):
        # Plant: S-PIDREUSE-START-D (tier D's start-time comparison removed). Both orphans' CLAUDE_PID
        # names the session's child K (PID 200, started at 2000, 100 ticks). The one that started
        # at 2500 is the session's (40 ticks); the one that started at 1500, after the session
        # but before K, names a K that is not the process it saw (7000 ticks) and MUST NOT be
        # counted.
        self.named = {500: 200, 600: 200}
        procs = {
            100: self.session(),
            200: stat(100, 2000, 100, utime=100),
            500: stat(1, 1500, 500, utime=7000),
            600: stat(1, 2500, 600, utime=40),
        }
        self.assertEqual(self.step(procs), 140)


# ---------------------------------------------------------------------------------------------
# E1.09-T01-S01 (#0480): what an ended session leaves in the record, the host's swap and the
# transcript each session names (D177, M1 to M5). The cases of this block follow the rulings, never
# what the sampler happens to do.

SEAM_MEMINFO = "AGENTSPACE_SAMPLE_TEST_MEMINFO"

# Made-up ids, obviously so.
ID_ONE = "11111111-2222-4333-8444-555555555555"
ID_TWO = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee"


def start_ticks_of(pid):
    """The start time, in ticks, of a live process: field 22 of its /proc/<pid>/stat."""
    with open("/proc/%d/stat" % pid, "rb") as f:
        data = f.read()
    return int(data[data.rindex(b")") + 2 :].split()[19])


class EndedOrphanScenario(ScenarioBase):
    """A stub session is seen with a burner in its tools, and ends: its root is killed while the
    burner, an orphan in a session of its own by then, burns on. The burner then holds, which fixes
    its CPU, and last it ends. Every amount a case expects is one the burner said it had used (M9)."""

    run_name = "endedorphan"
    first_ended: Any = ()  # Any: the ended lines play() saw

    @classmethod
    def play(cls, h):
        run = cls.run_name
        stub, cls.base = cls.start_with_stub(h, run)
        # The shell ends only once a sample has seen the burner as a descendant: nothing else links
        # the two.
        tail, release = h.wait_tail("ended")
        burner = h.launch_burner(stub, "ended", "setsid", tail, False)
        h.wait_fresh_session(run, lambda s: s["tools"]["procs"] == 3)
        h.release_tail(release)
        h.wait_orphaned(burner)
        cls.live = h.wait_sample_after_cpu(run, burner, 1.0)

        stub.kill()
        cls.survived = not h.gone(burner.pid())
        seq = h.last_seq(run)
        wait_for(lambda: h.last_seq(run) >= seq + 3, HANG_S)
        cls.first_ended = [s for s in h.sessions(run) if s.get("ended")]
        if not cls.first_ended:
            return  # Each case says so by its own assertion.

        is_ended = lambda s: s.get("ended") is True
        cls.burning = h.wait_sample_after_cpu(run, burner, burner.used() + BURN_S, is_ended)
        used = burner.hold()
        cls.held = h.wait_sample_after_cpu(run, burner, used, is_ended)
        burner.end()
        cls.exited = wait_for(lambda: h.gone(burner.pid()), HANG_S)
        # The sample after the next one began once the burner had gone.
        seq = h.last_seq(run)
        wait_for(lambda: h.last_seq(run) >= seq + 4, HANG_S)
        cls.samples_after = h.last_seq(run) - seq
        cls.lines = h.sessions(run)
        cls.after_exit = [s for s in cls.lines if s["seq"] >= seq + 2]

    def setUp(self):
        super().setUp()
        self.assertTrue(self.survived, "The orphan ended with its session")
        self.assertTrue(
            self.first_ended,
            "No session line counts the orphan, 3 samples after the session's root was killed while it burned",
        )

    def test_a_session_that_ends_keeps_its_lines_while_its_orphan_burns(self):
        # Plant: S-ENDEDOFF (an ended session is dropped at once, as before v1.09).
        # Plant: S-ENDEDFLAG (the ended lines carry no "ended" member).
        live = [s for s in self.lines if "ended" not in s][-1]
        for s in self.first_ended:
            self.assertIs(s["ended"], True)
            self.assertEqual(s["session"], live["session"])
            self.assertEqual(s["cwd"], live["cwd"])
            self.assertEqual(s["self"], {"cpu_s": live["self"]["cpu_s"], "pss_kib": 0, "rss_kib": 0})
            self.assertEqual((s["tools"]["procs"], s["tools"]["orphan_procs"]), (1, 1))
            self.assertGreater(s["tools"]["pss_kib"], 0)

    def test_ended_lines_count_the_orphans_work(self):
        # Plant: S-ENDEDFROZEN (an ended session's tools stay as they were at its end: the held
        # processes are no longer read).
        # Plant: S-ENDEDDOUBLE (an ended session's held processes counted twice).
        self.assertEqual(self.live[0]["tools"]["orphan_procs"], 1, "Not counted while it was live")
        for line, low, high in (self.live, self.burning, self.held):
            self.h.assert_cpu_counted(self.rise(line), low, high)
        self.assertGreater(self.burning[0]["tools"]["cpu_s"], self.live[0]["tools"]["cpu_s"] + BURN_S / 2)

    def test_tools_cpu_never_falls_across_the_end(self):
        # Plant: S-ENDEDFROMZERO (an ended session's tools.cpu_s counts what its processes used since
        # it ended only).
        values = [s["tools"]["cpu_s"] for s in self.lines]
        drops = [i for i, (a, b) in enumerate(itertools.pairwise(values)) if b < a]
        self.assertEqual(drops, [], "tools.cpu_s fell after session lines %r" % (drops,))

    def test_no_line_once_the_orphan_has_ended(self):
        # Plant: S-KEEPEMPTY (an ended session that holds nothing alive keeps its line).
        self.assertTrue(self.exited, "The orphan did not end")
        self.assertGreaterEqual(self.samples_after, 4)
        self.assertEqual(self.after_exit, [], "A session had lines after its orphan ended")

    def test_a_live_line_has_no_ended_member(self):
        # Plant: S-ENDEDALWAYS (every session line carries "ended", false while it is alive).
        first = self.first_ended[0]["seq"]
        live = [s for s in self.lines if s["seq"] < first]
        self.assertGreaterEqual(len(live), 3)
        for s in live:
            self.assertNotIn("ended", s)


class EndedBase(unittest.TestCase):
    """Cases over the whole of Sampler.sample, played in process over synthetic readings.

    RFC 2119 keywords; the capitals are load-bearing. As InProcessAttribution, a case MUST NOT start
    a process, read an environment or print a value of one. Each sample is one call of Sampler.sample
    over the readings the case names, so sessions() and attribute() run together as they do on a
    host: only scan, the host's own readings, write_sample, read_stat (the re-check), claude_pid_of,
    read_mem, readlink of a session's cwd and transcript_id_of are replaced. The session is PID 100,
    started at 1000 ticks, and the sampler's own PID is 0. HOME is a throwaway folder.
    """

    SESSION = 100
    KEY = "100-1000"

    def setUp(self):
        self.module = load_sampler_module()
        self.sampler = self.module.Sampler(
            {
                "run": "inproc",
                "interval_s": 1,
                "for_s": 60,
                "match": "claude",
                "folder": "/nonexistent-in-process",
                "starter_pid": 0,
                "starter_ticks": 0,
            }
        )
        self.sampler.pid = 0
        self.seq = 0
        self.after_scan = {}
        self.named = {}
        self.cwds = {}
        self.transcripts = {}
        self.present = {}
        self.written = []
        self.sampler.write_sample = self.written.append
        home = tempfile.mkdtemp(prefix="asample-inproc-")
        self.addCleanup(shutil.rmtree, home, True)
        real_readlink = os.readlink

        def readlink(path, *args, **kwargs):
            m = re.fullmatch(r"/proc/(\d+)/cwd", str(path))
            if m is None:
                return real_readlink(path, *args, **kwargs)
            pid = int(m.group(1))
            if pid in self.present and self.present[pid][6] != b"Z":
                return self.cwds.get(pid, "/made-up/cwd-%d" % pid)
            raise FileNotFoundError(path)

        patches: list[tuple[Any, str, Any, dict[str, Any]]] = [  # Any: what is patched, its stand-in and how
            (self.module, "read_stat", self.read_stat, {}),
            (self.module, "claude_pid_of", lambda pid: self.named.get(pid), {}),
            (self.module, "read_mem", lambda pid: (pid * 3, pid * 2), {}),
            (self.module, "read_host_cpu", lambda: (1.0, 2.0), {}),
            (self.module, "read_meminfo", lambda *a, **k: {b"MemTotal": 1000, b"MemAvailable": 500}, {}),
            (self.module, "read_load1", lambda: 0.0, {}),
            (self.module, "transcript_id_of", lambda pid, start: self.transcripts.get(pid), {"create": True}),
            (os, "readlink", readlink, {}),
        ]
        for target, name, stand_in, extra in patches:
            patcher = mock.patch.object(target, name, stand_in, **extra)
            patcher.start()
            self.addCleanup(patcher.stop)
        patcher = mock.patch.dict(os.environ, {"HOME": home})
        patcher.start()
        self.addCleanup(patcher.stop)
        self.cwds = {self.SESSION: "/made-up/cwd"}

    def read_stat(self, pid):
        """The re-check's reading: what a process looks like after the scan, or gone."""
        if pid not in self.after_scan:
            raise FileNotFoundError(pid)
        return self.after_scan[pid]

    def play(self, procs, matching=(100,), reaped=()):
        """One sample over procs ({pid: stat}); the processes of `matching` that are not zombies
        match the sampler's regex, as a scan finds them. A PID in reaped is read by the scan and gone
        by the re-check. Returns the sample's session lines, in the order written."""
        self.seq += 1
        children = {}
        for pid in sorted(procs):
            children.setdefault(procs[pid][0], []).append(pid)
        match = {pid for pid in matching if pid in procs and procs[pid][6] != b"Z"}
        self.present = procs
        self.after_scan = {pid: st for pid, st in procs.items() if pid not in reaped}
        self.sampler.scan = lambda: (procs, children, match)
        del self.written[:]
        self.sampler.sample(self.seq, 10**12)
        lines = [json.loads(text) for data in self.written for text in data.decode().splitlines()]
        return [line for line in lines if line["kind"] == "session"]

    def ticks(self, line):
        return round(line["tools"]["cpu_s"] * self.module.CLK_TCK)

    def by_session(self, lines):
        return {line["session"]: line for line in lines}

    def only(self, lines):
        """The one session line of a sample."""
        self.assertEqual(len(lines), 1, "Lines: %r" % ([(l["session"], l.get("ended")) for l in lines],))
        return lines[0]

    def session(self, **kw):
        return stat(1, 1000, 100, **kw)

    def tool(self, utime, ppid=100, pid_start=2000, sid=100, **kw):
        """A child of the session, or of PID 1 once its parent has ended."""
        return stat(ppid, pid_start, sid, utime=utime, **kw)

    def assert_nothing_of(self, key=(100, 1000)):
        self.assertNotIn(key, self.sampler.sessions_state)
        self.assertEqual([k for k, ks in self.sampler.keys.items() if ks.session == key], [])


class EndedLifetime(EndedBase):
    """M1: an ended session has a line while one of its processes is alive, and none after."""

    def test_nothing_is_left_when_the_session_and_all_its_tools_are_gone(self):
        # Plant: S-KEEPEMPTY (an ended session that holds nothing alive keeps its line).
        self.play({100: self.session(), 200: self.tool(300)})
        self.assertEqual(self.play({}), [])
        self.assertEqual(self.sampler.sessions_state, {})
        self.assertEqual(self.sampler.keys, {})

    def test_an_ended_session_has_a_line_until_its_last_process_ends(self):
        # Plant: S-KEEPEMPTY (as above).
        # Plant: S-ENDEDOFF (as above).
        self.play({100: self.session(), 200: self.tool(300)})
        for utime in (310, 320):
            line = self.only(self.play({200: self.tool(utime, ppid=1)}))
            self.assertIs(line.get("ended"), True)
            self.assertEqual(line["session"], self.KEY)
        self.assertEqual(self.play({}), [])
        self.assert_nothing_of()

    def test_a_zombie_session_alone_has_no_line(self):
        # Plant: S-ZOMBIEHOLDS (a zombie session's own process counted as a process it holds).
        self.play({100: self.session(), 200: self.tool(300)})
        self.assertEqual(self.play({100: self.session(state=b"Z")}), [])
        self.assert_nothing_of()

    def test_a_zombie_session_with_a_live_tool_keeps_an_ended_line(self):
        # Plant: S-ZOMBIELIVE (a zombie session dropped though a process it holds is alive).
        self.play({100: self.session(), 200: self.tool(300)})
        line = self.only(self.play({100: self.session(state=b"Z"), 200: self.tool(310, ppid=1)}))
        self.assertIs(line.get("ended"), True)
        self.assertEqual(self.play({100: self.session(state=b"Z")}), [])
        self.assert_nothing_of()

    def test_tools_cpu_never_falls_across_the_end(self):
        # Plant: S-CUTLOST (the session's own cutime and cstime leave the sum when it ends).
        # Plant: S-ENDEDFALL (an ended session's tools.cpu_s counts only the processes alive, so the
        # CPU of one that ended leaves it).
        # Plant: S-SELFINTOOLS (the session's own utime and stime enter the sum when it ends).
        # The session's own cutime and cstime, 130 ticks, are in its tools before and after its end;
        # its utime and stime, 70, never are.
        s = self.session(utime=50, stime=20, cutime=100, cstime=30)
        series = [
            self.ticks(self.only(self.play({100: s, 200: self.tool(300)}))),
            self.ticks(self.only(self.play({100: s, 200: self.tool(310)}))),
        ]
        for utime in (320, 330):
            line = self.only(self.play({200: self.tool(utime, ppid=1)}))
            self.assertIs(line.get("ended"), True)
            series.append(self.ticks(line))
        self.assertEqual(series, [430, 440, 450, 460])
        self.assertEqual(self.play({}), [])

    def test_a_child_reaped_by_the_session_just_before_it_ended_is_counted_once(self):
        # Plant: S-REAPDOUBLE (the CPU of a child the session reaped just before it ended counted
        # both in the session's cutime and as departed).
        # J (PID 210) used 200 ticks, then 210, then 215 when the session reaped it as it ended.
        s = lambda cutime, **kw: self.session(utime=50, stime=20, cutime=cutime, cstime=30, **kw)
        j = lambda utime: stat(100, 2100, 100, utime=utime)
        first = self.ticks(self.only(self.play({100: s(100), 200: self.tool(300), 210: j(200)})))
        second = self.ticks(self.only(self.play({100: s(100), 200: self.tool(310), 210: j(210)})))
        self.assertEqual((first, second), (630, 650))
        third = self.ticks(self.only(self.play({100: s(315, state=b"Z"), 200: self.tool(320, ppid=1)})))
        # The 215 ticks are counted once: in the session's cutime, or as the 210 seen last, with the
        # 5 ticks the session's cutime may add. Counted twice they would be 875.
        self.assertIn(third, (660, 665))
        fourth = self.ticks(self.only(self.play({100: s(315, state=b"Z"), 200: self.tool(330, ppid=1)})))
        self.assertEqual(fourth - third, 10)
        self.assertEqual(self.play({100: s(315, state=b"Z")}), [])

    def test_a_session_found_again_loses_ended_and_its_sum_neither_falls_nor_doubles(self):
        # Plant: S-REFOUNDKEEPS (a session found again keeps its "ended" member).
        # Plant: S-REFOUNDDOUBLE (the session's own cutime and cstime counted again when it is
        # found again).
        # The session stops matching the sampler's regex at the second sample, and matches again.
        s = self.session(utime=50, stime=20, cutime=100, cstime=30)
        lines = [
            self.only(self.play({100: s, 200: self.tool(300)})),
            self.only(self.play({100: s, 200: self.tool(310)}, matching=())),
            self.only(self.play({100: s, 200: self.tool(320)})),
            self.only(self.play({100: s, 200: self.tool(330)})),
        ]
        self.assertEqual([self.ticks(line) for line in lines], [430, 440, 450, 460])
        self.assertEqual([line.get("ended") for line in lines], [None, True, None, None])

    def test_ended_lines_follow_the_live_lines(self):
        # Plant: S-ENDEDFIRST (an ended line written before the live lines of its sample).
        other = stat(1, 1500, 300, utime=10)
        self.play({100: self.session(), 200: self.tool(300), 300: other}, matching=(100, 300))
        lines = self.play({200: self.tool(310, ppid=1), 300: other}, matching=(300,))
        self.assertEqual(
            [(line["session"], line.get("ended")) for line in lines], [("300-1500", None), (self.KEY, True)]
        )

    def test_a_session_found_under_another_live_sessions_work_gets_no_ended_line(self):
        # Plant: S-NESTEDENDED (a session that is alive and matching but is found under another
        # live session is treated as ended).
        # B (PID 500) is a session of its own at the first sample, and at the second the child of a
        # process of A's, where the outer session claims it with its child BC.
        a = self.session()
        w = lambda: stat(100, 2000, 100, utime=100)
        first = self.play(
            {100: a, 200: w(), 500: stat(1, 1500, 500, utime=90), 510: stat(500, 1600, 500, utime=40)},
            matching=(100, 500),
        )
        self.assertEqual({line["session"]: self.ticks(line) for line in first}, {self.KEY: 100, "500-1500": 40})
        for utime in (95, 100):
            line = self.only(
                self.play(
                    {
                        100: a,
                        200: w(),
                        500: stat(200, 1500, 500, utime=utime),
                        510: stat(500, 1600, 500, utime=utime - 50),
                    },
                    matching=(100, 500),
                )
            )
            self.assertNotIn("ended", line)
            self.assertEqual(line["session"], self.KEY)
            self.assertEqual(line["tools"]["procs"], 3)
            self.assertEqual(self.ticks(line), 100 + utime + (utime - 50))
        self.assertNotIn((500, 1500), self.sampler.sessions_state)

    def test_a_held_zombie_keeps_no_line(self):
        # Plant: S-HELDZOMBIE (a held process that is a zombie keeps the ended session's line).
        self.play({100: self.session(), 200: self.tool(300)})
        self.assertEqual(self.play({200: self.tool(300, ppid=1, state=b"Z")}), [])
        self.assert_nothing_of()

    def test_a_claude_that_ended_goes_back_to_the_session_around_it_before_that_one_is_dropped(self):
        # Plant: S-DROPORDER (the session that started first dropped first).
        # Plant: S-DROPQUIET (a process that goes back does not keep the session around it).
        # S (PID 100) runs N, a claude, and K. S stops matching, and N is a session. Then K ends and N
        # stops matching too. N still runs and is S's child, so it is S's work again: 60 ticks, what N
        # used as a session of its own left out, beside K's 300.
        n = lambda utime: stat(100, 3000, 300, utime=utime)
        self.play({100: self.session(), 200: self.tool(300), 300: n(60)}, matching=(100, 300))
        by = self.by_session(self.play({100: self.session(), 200: self.tool(300), 300: n(80)}, matching=(300,)))
        self.assertEqual(sorted(by), [self.KEY, "300-3000"])
        for utime, expected in ((90, 360), (95, 365)):
            line = self.only(self.play({100: self.session(cutime=300), 300: n(utime)}, matching=()))
            self.assertEqual((line["session"], self.ticks(line)), (self.KEY, expected))


class EndedTiers(EndedBase):
    """M2: the tiers run for an ended session, so work found only after the end is counted."""

    def test_an_orphan_first_seen_at_the_sample_that_finds_the_session_gone_is_counted_by_lineage(self):
        # Plant: S-DROPFIRST (an ended session that holds nothing is dropped before the tiers run).
        # Plant: S-LINEAGEENDED (the lineages of an ended session ignored).
        self.assertEqual(self.ticks(self.only(self.play({100: self.session()}))), 0)
        orphan = lambda utime: stat(1, 1500, 100, utime=utime)
        line = self.only(self.play({400: orphan(40)}, matching=()))
        self.assertEqual((line["session"], line.get("ended"), self.ticks(line)), (self.KEY, True, 40))
        self.assertEqual((line["tools"]["procs"], line["tools"]["orphan_procs"]), (1, 1))
        self.assertEqual(self.ticks(self.only(self.play({400: orphan(55)}, matching=()))), 55)
        self.assertEqual(self.play({}, matching=()), [])

    def test_an_orphan_first_seen_at_the_sample_that_finds_the_session_gone_is_counted_by_claude_pid(self):
        # Plant: S-DROPFIRST (as above).
        # Plant: S-DLIVEONLY (tier D runs only while a live session exists).
        self.play({100: self.session()})
        self.named = {500: 100}
        orphan = lambda utime: stat(1, 1500, 500, utime=utime)
        line = self.only(self.play({500: orphan(40)}, matching=()))
        self.assertEqual((line["session"], line.get("ended"), self.ticks(line)), (self.KEY, True, 40))
        self.assertEqual(self.ticks(self.only(self.play({500: orphan(55)}, matching=()))), 55)
        self.assertEqual(self.play({}, matching=()), [])

    def test_an_orphan_found_several_samples_after_the_end_is_counted(self):
        # Plant: S-LATEFOUND (an ended session claims nothing at a sample after the one that found
        # it ended).
        # Plant: S-DLIVEONLY (as above).
        # The session's tool K keeps it held. O1 names it in CLAUDE_PID, O2 is in its lineage.
        self.named = {500: 100}
        o1 = lambda utime: stat(1, 3000, 500, utime=utime)
        o2 = lambda utime: stat(1, 3100, 100, utime=utime)
        self.play({100: self.session(), 200: self.tool(300)})
        series = []
        for utime in (305, 310):
            series.append(self.ticks(self.only(self.play({200: self.tool(utime, ppid=1)}, matching=()))))
        line = self.only(self.play({200: self.tool(315, ppid=1), 500: o1(40), 600: o2(25)}, matching=()))
        series.append(self.ticks(line))
        self.assertEqual(line["tools"]["procs"], 3)
        series.append(
            self.ticks(self.only(self.play({200: self.tool(320, ppid=1), 500: o1(45), 600: o2(30)}, matching=())))
        )
        self.assertEqual(series, [305, 310, 380, 395])
        self.assertEqual(self.play({}, matching=()), [])

    def test_a_claude_pid_naming_the_ended_session_is_accepted_and_one_older_than_it_refused(self):
        # Plant: S-DNOSTART (an ended session named by CLAUDE_PID takes an orphan that started
        # before it did).
        # Plant: S-DNOENDED (a CLAUDE_PID that no live process has names nobody).
        # T, a session that started at 500, keeps the earliest start low enough for both orphans'
        # environments to be read, so only the comparison with the ended session's start refuses.
        self.named = {500: 100, 510: 100}
        t = stat(1, 500, 700, utime=1)
        self.play({100: self.session(), 200: self.tool(300), 700: t}, matching=(100, 700))
        lines = self.play(
            {
                200: self.tool(305, ppid=1),
                700: t,
                500: stat(1, 1500, 500, utime=40),
                510: stat(1, 900, 510, utime=7000),
            },
            matching=(700,),
        )
        by = self.by_session(lines)
        self.assertEqual(sorted(by), [self.KEY, "700-500"])
        self.assertEqual(self.ticks(by[self.KEY]), 305 + 40)
        self.assertEqual(by[self.KEY]["tools"]["procs"], 2)

    def test_of_two_ended_sessions_with_one_pid_the_one_that_started_last_takes_the_orphan(self):
        # Plant: S-DFIRSTENDED (of several ended sessions with the PID, the first found, not the one
        # that started last).
        # Plant: S-DNOSTART (as above).
        # PID 100 is S1 at 1000, then, once S1 ended, another process, S2, started at 5000.
        s2 = stat(1, 5000, 100, utime=1)
        k1 = lambda utime: self.tool(utime, ppid=1)
        k2 = lambda utime: stat(1, 5100, 100, utime=utime)
        self.named = {500: 100, 510: 100}
        self.play({100: self.session(), 200: self.tool(300)})
        self.play({200: k1(310)}, matching=())
        lines = self.by_session(self.play({100: s2, 200: k1(320), 300: stat(100, 5100, 100, utime=50)}))
        self.assertEqual(
            {k: (v.get("ended"), self.ticks(v)) for k, v in lines.items()},
            {"100-5000": (None, 50), self.KEY: (True, 320)},
        )
        self.play({200: k1(330), 300: k2(60)}, matching=())
        # O_A started at 6000, after both sessions, and belongs to the later. O_B started at 3000,
        # after S1 and before S2, and can belong to S1 alone.
        lines = self.by_session(
            self.play(
                {200: k1(340), 300: k2(70), 500: stat(1, 6000, 500, utime=40), 510: stat(1, 3000, 510, utime=25)},
                matching=(),
            )
        )
        self.assertEqual({k: self.ticks(v) for k, v in lines.items()}, {self.KEY: 340 + 25, "100-5000": 70 + 40})

    def test_a_claude_pid_whose_pid_a_live_unrelated_process_has_names_nobody(self):
        # Plant: S-DREUSE (an ended session named by its PID though a live process now has that PID).
        self.named = {500: 100}
        self.play({100: self.session(), 200: self.tool(300)})
        line = self.only(
            self.play(
                {200: self.tool(305, ppid=1), 100: stat(1, 5000, 77, utime=5), 500: stat(1, 6000, 500, utime=40)},
                matching=(),
            )
        )
        self.assertEqual((line["session"], self.ticks(line)), (self.KEY, 305))
        self.assertEqual(line["tools"]["procs"], 1)

    def test_an_older_ended_session_is_named_beside_a_younger_live_one(self):
        # Plant: S-EARLIESTLIVE (only a process no older than the first live session has its
        # CLAUDE_PID read). As when a session is started again and its orphans are found late.
        self.named = {500: 100}
        younger = stat(1, 4000, 700)
        self.play({100: self.session(), 200: self.tool(300), 700: younger}, matching=(100, 700))
        by = self.by_session(
            self.play({200: self.tool(300, ppid=1), 700: younger, 500: stat(1, 3000, 500, utime=40)}, matching=(700,))
        )
        self.assertEqual(self.ticks(by[self.KEY]), 340)


class EndedNesting(EndedBase):
    """M3: a claude that an ended session holds becomes a session of its own, with its descendants."""

    def s1(self):
        """The session S, its wrapper W, a nested claude N (PID 300, in a session of its own) and N's
        child NC. N is under S's work, so it is no session."""
        return self.play(
            {
                100: self.session(utime=10),
                200: stat(100, 2000, 100, utime=100),
                300: stat(200, 3000, 300, utime=200),
                310: stat(300, 3100, 300, utime=50),
            },
            matching=(100, 300),
        )

    def at_end(self, w, n, nc, wrapper_cutime=0, session=None):
        """The sample at which S is gone, or the processes `session` says: W is held by PID 1 (or by
        S), N and NC are alive unless their utime is None."""
        procs: dict[int, Any] = {
            200: stat(1 if session is None else 100, 2000, 100, utime=w, cutime=wrapper_cutime)
        }  # Any: a stat
        if session is not None:
            procs[100] = session
        if n is not None:
            procs[300] = stat(200, 3000, 300, utime=n)
            procs[310] = stat(300, 3100, 300, utime=nc)
        return procs

    def test_a_nested_claude_held_by_an_ended_session_becomes_its_own_session(self):
        # Plant: S-NESTEDHELD (a matching process an ended session holds stays under it).
        # Plant: S-NESTEDDEPART (what the nested session had used is left out of the ended sum).
        self.assertEqual([self.ticks(line) for line in self.s1()], [350])
        by = self.by_session(self.play(self.at_end(105, 205, 55), matching=(300,)))
        self.assertEqual(sorted(by), [self.KEY, "300-3000"])
        self.assertEqual(self.ticks(by["300-3000"]), 55)
        self.assertEqual(by["300-3000"]["tools"]["procs"], 1)
        self.assertNotIn("ended", by["300-3000"])
        # What N and NC had used by the last sample, 250 ticks, stays in the ended sum once, beside
        # W's 105.
        self.assertEqual(self.ticks(by[self.KEY]), 250 + 105)
        self.assertIs(by[self.KEY].get("ended"), True)

    def test_its_later_cpu_stays_out_of_the_ended_sum_when_a_wrapper_reaps_it(self):
        # Plant: S-NESTEDREAP (the CPU of a nested session its wrapper reaps counted in the ended
        # session's sum).
        # Plant: S-NESTEDFALL (the nested session's ticks taken off the ended sum when it ends).
        # N, which used 215 ticks by the last sample, and NC, 70, end; W reaps N, and W's cutime
        # rises by what N used in all, 305. Of it, 285 was seen and 20 came after the last sample.
        self.s1()
        series = [350]
        by = self.by_session(self.play(self.at_end(105, 205, 55), matching=(300,)))
        series.append(self.ticks(by[self.KEY]))
        by = self.by_session(self.play(self.at_end(110, 215, 70), matching=(300,)))
        series.append(self.ticks(by[self.KEY]))
        self.assertEqual(series, [350, 355, 360])
        self.assertEqual(self.ticks(by["300-3000"]), 70)
        lines = self.play(self.at_end(120, None, None, wrapper_cutime=305), matching=())
        line = self.only(lines)
        self.assertEqual(line["session"], self.KEY)
        # W's 120 is the ended session's own work. N's later CPU stays out, but for the 20 ticks
        # between its last sample and its end, which no sample saw.
        self.assertGreaterEqual(self.ticks(line), 360, "The ended session's sum fell")
        self.assertLessEqual(self.ticks(line), 250 + 120 + 20, "N's later CPU is in the ended sum")

    def test_a_session_that_no_longer_matches_holds_no_nested_claude_back(self):
        # Plant: S-OWNEDLIVE (a session that is alive but no longer matches still holds the claude
        # under it back from being a session).
        self.s1()
        by = self.by_session(self.play(self.at_end(105, 205, 55, session=self.session(utime=10)), matching=(300,)))
        self.assertEqual(sorted(by), [self.KEY, "300-3000"])
        self.assertEqual(self.ticks(by["300-3000"]), 55)
        self.assertIs(by[self.KEY].get("ended"), True)
        self.assertEqual(self.ticks(by[self.KEY]), 250 + 105)

    def nested_alone(self):
        """S, its wrapper W (10 ticks) and W's child N, a claude (PID 300), which had used 50 ticks when
        S ended and N became a session, and has used 250 by this sample."""
        self.play(
            {100: self.session(), 200: stat(100, 2000, 200, utime=10), 300: stat(200, 3000, 300, utime=50)},
            matching=(100, 300),
        )
        by = self.by_session(
            self.play({200: stat(1, 2000, 200, utime=10), 300: stat(200, 3000, 300, utime=250)}, matching=(300,))
        )
        self.assertEqual(self.ticks(by[self.KEY]), 60)

    def test_its_cpu_stays_out_when_a_sample_sees_it_as_a_zombie_first(self):
        # Plant: S-NOREHOME (what is left of a dropped session is forgotten, so no one owes it).
        self.nested_alone()
        zombie = {200: stat(1, 2000, 200, utime=10), 300: stat(200, 3000, 300, utime=250, state=b"Z")}
        after = {200: stat(1, 2000, 200, utime=10, cutime=250)}
        series = [self.ticks(self.only(self.play(procs, matching=(300,)))) for procs in (zombie, zombie, after, after)]
        self.assertEqual(series, [60, 60, 60, 60])

    def test_its_cpu_stays_out_when_its_reaper_is_reaped_in_turn(self):
        # Plant: S-FOREIGNLOST (a process that ends passes on its own CPU, not the foreign CPU it
        # had reaped).
        # W2 (PID 190) runs W, which runs N. W reaps N's 250 ticks, and at the next sample W2 reaps W.
        w2 = lambda ppid, cutime=0: stat(ppid, 1900, 190, utime=1, cutime=cutime)
        w = lambda cutime=0: stat(190, 2000, 200, utime=10, cutime=cutime)
        n = lambda utime: stat(200, 3000, 300, utime=utime)
        self.play({100: self.session(), 190: w2(100), 200: w(), 300: n(50)}, matching=(100, 300))
        series = [
            self.ticks(self.by_session(self.play(procs, matching=(300,)))[self.KEY])
            for procs in (
                {190: w2(1), 200: w(), 300: n(250)},
                {190: w2(1), 200: w(250)},
                {190: w2(1, 260)},
                {190: w2(1, 260)},
            )
        ]
        self.assertEqual(series, [61, 61, 61, 61])

    def test_its_cpu_stays_out_when_it_is_reaped_during_the_scan(self):
        # Plant: S-REAPEDLOST (a session's process reaped during the scan is owed by no one).
        # W has the higher PID here, so the scan reads N first, and then W with N already in its
        # cutime.
        w = lambda ppid, cutime=0: stat(ppid, 2000, 400, utime=10, cutime=cutime)
        n = lambda utime: stat(400, 3000, 300, utime=utime)
        self.play({100: self.session(), 400: w(100), 300: n(50)}, matching=(100, 300))
        series = [
            self.ticks(self.by_session(self.play(procs, matching=(300,), reaped=reaped))[self.KEY])
            for procs, reaped in (
                ({400: w(1), 300: n(250)}, ()),
                ({400: w(1, 250), 300: n(250)}, (300,)),
                ({400: w(1, 250)}, ()),
            )
        ]
        self.assertEqual(series, [60, 60, 60])

    def test_its_own_session_id_goes_with_it(self):
        # Plant: S-LINEAGEKEPT (the ended session still claims by the session ID of a nested one that
        # left it).
        # K (PID 310) is N's child. N ends, and an orphan that N's session ID alone names is found.
        self.nested_alone()
        w, k = stat(1, 2000, 200, utime=10), lambda ppid: stat(ppid, 3100, 300, utime=5)
        self.play({200: w, 300: stat(200, 3000, 300, utime=250), 310: k(300)}, matching=(300,))
        by = self.by_session(self.play({200: w, 310: k(1), 320: stat(1, 3200, 300, utime=40)}, matching=()))
        self.assertEqual(self.ticks(by["300-3000"]), 45)

    def test_what_it_had_used_is_counted_once_when_the_outer_session_matches_again(self):
        # Plant: S-HANDEDOFF (what a nested session left in the sum stays there when it comes back).
        # S stops matching for one sample, and N and NC are a session for it. Then they are S's again.
        s = self.session(utime=10)
        series = [self.ticks(self.only(self.s1()))]
        by = self.by_session(self.play(self.at_end(105, 205, 55, session=s), matching=(300,)))
        series.append(self.ticks(by[self.KEY]))
        series.append(self.ticks(self.only(self.play(self.at_end(110, 215, 70, session=s), matching=(100, 300)))))
        self.assertEqual(series, [350, 355, 110 + 215 + 70])


class ReapedReaper(EndedBase):
    """A reaper that ends before any sample read in its cutime what it reaped: the debt is its heir's.
    A defect of the sampler before v1.09, which the nested session's discount (M3) rests on."""

    def test_a_child_whose_reaper_ends_before_the_next_sample_is_counted_once(self):
        # Plant: S-DEBTLOST (what an ended process still owed is dropped with it).
        # C (PID 210) is read by the second scan and then reaped by P (PID 200), whose stat was read
        # before. P ends, and the session reaps it, so the session's cutime takes up P's 10 ticks and
        # C's 237 at once. With the debt lost, the 237 are in the sum twice, 484.
        p = stat(100, 2000, 100, utime=10)
        c = stat(200, 2100, 100, utime=237)
        series = [
            self.ticks(self.only(lines))
            for lines in (
                self.play({100: self.session(), 200: p, 210: c}),
                self.play({100: self.session(), 200: p, 210: c}, reaped=(210,)),
                self.play({100: self.session(cutime=247)}),
                self.play({100: self.session(cutime=247)}),
            )
        ]
        self.assertEqual(series, [247, 247, 247, 247])

    def test_a_nested_session_whose_reaper_ends_before_the_next_sample_stays_out_of_the_ended_sum(self):
        # Plant: S-DEBTLOST (as above).
        # The session has ended and holds W2 (PID 200) and its child W (PID 210). W's child N (PID
        # 300), which had used 50 ticks, is a session of its own from then on and uses 400 in all. W
        # reaps N after its own stat was read, and ends. W2 reaps W, and takes up 5 + 400 at once.
        w2 = lambda ppid, cutime=0: stat(ppid, 2000, 200, utime=20, cutime=cutime)
        w = stat(200, 2100, 200, utime=5)
        n = lambda utime: stat(210, 3000, 300, utime=utime)
        self.play({100: self.session(), 200: w2(100), 210: w, 300: n(50)}, matching=(100, 300))
        series = []
        for procs, reaped in (
            ({200: w2(1), 210: w, 300: n(300)}, ()),
            ({200: w2(1), 210: w, 300: n(400)}, ()),
            ({200: w2(1), 210: w, 300: n(400)}, (300,)),
            ({200: w2(1, cutime=405)}, ()),
            ({200: w2(1, cutime=405)}, ()),
        ):
            by = self.by_session(self.play(procs, matching=(300,), reaped=reaped))
            series.append(self.ticks(by[self.KEY]))
        # W2's 20, W's 5 and the 50 N had used while the session held it. With the debt lost the last
        # two are 475.
        self.assertEqual(series, [75, 75, 75, 75, 75])

    def test_a_debt_that_lapsed_is_not_passed_on(self):
        # Plant: S-DEBTSTALE (a debt that can no longer be matched passed on all the same).
        # B runs A, and A runs C (500 ticks). A and C end in one interval, and PID 1 reaps C, so B owes
        # 500 that it never takes up, for two samples. Two samples on, the session reaps B, which had
        # reaped 600 ticks no sample saw. None of the 600 is owed by then.
        b = stat(100, 2000, 100)
        series = [
            self.ticks(self.only(self.play(procs)))
            for procs in (
                {100: self.session(), 200: b, 300: stat(200, 3000, 100), 400: stat(300, 4000, 100, utime=500)},
                {100: self.session(), 200: b},
                {100: self.session(), 200: b},
                {100: self.session(cutime=600)},
                {100: self.session(cutime=600)},
            )
        ]
        self.assertEqual(series, [500, 500, 500, 1100, 1100])


class EndedLine(EndedBase):
    """M1 and M5: the shape of an ended line, and the transcript it carries."""

    def live_then_ended(self, transcripts=(ID_ONE, ID_TWO)):
        """Two samples of the live session, then the sample at which it is gone. Returns the last
        live line and the ended line."""
        self.cwds = {100: "/made-up/a"}
        self.transcripts = {100: transcripts[0]}
        self.play({100: self.session(utime=50, stime=20, cutime=100, cstime=30), 200: self.tool(300)})
        self.cwds = {100: "/made-up/b"}
        self.transcripts = {100: transcripts[1]}
        live = self.only(self.play({100: self.session(utime=55, stime=20, cutime=100, cstime=30), 200: self.tool(310)}))
        # Nothing of a session that is gone can be read again, and what a stand-in answers now MUST
        # not reach its line.
        self.cwds = {100: "/made-up/c"}
        self.transcripts = {100: ID_ONE}
        ended = self.only(self.play({200: self.tool(320, ppid=1)}))
        return live, ended

    def test_the_ended_line_has_the_whole_shape(self):
        # Plant: S-ENDEDCWD (the ended line's cwd empty in place of the last one read).
        # Plant: S-ENDEDMEM (the ended line reads self's memory again, from whatever has the PID).
        # Plant: S-ENDEDSELFCPU (the ended line's self.cpu_s 0).
        # Plant: S-ENDEDTOOLS (an ended line's tools members fewer than a live line's).
        live, ended = self.live_then_ended()
        self.assertEqual(set(ended), set(live) | {"ended"})
        self.assertNotIn("ended", live)
        self.assertIs(ended.get("ended"), True)
        self.assertEqual((ended["kind"], ended["seq"], ended["session"]), ("session", 3, self.KEY))
        self.assertRegex(ended["t"], T_RE)
        self.assertEqual(ended["cwd"], "/made-up/b")
        self.assertEqual(ended["self"], {"cpu_s": 0.75, "pss_kib": 0, "rss_kib": 0})
        self.assertEqual(live["self"], {"cpu_s": 0.75, "pss_kib": 300, "rss_kib": 200})
        self.assertEqual(set(ended["tools"]), set(live["tools"]))
        tools = ended["tools"]
        # K, PID 200: 320 ticks, and the session's own cutime and cstime, 130.
        self.assertEqual(tools["cpu_s"], 4.5)
        self.assertEqual((tools["pss_kib"], tools["rss_kib"], tools["procs"]), (600, 400, 1))
        self.assertEqual(tools["orphan_procs"], 1)
        self.assertIsInstance(tools["departed_cpu_s"], (int, float))
        self.assertGreaterEqual(tools["departed_cpu_s"], 0)

    def test_an_ended_line_carries_the_last_transcript_read(self):
        # Plant: S-ENDEDNOTRANSCRIPT (the ended line leaves the transcript out).
        # Plant: S-ENDEDFIRSTTRANSCRIPT (the ended line carries the first one read).
        live, ended = self.live_then_ended()
        self.assertEqual(live["transcript_id"], ID_TWO)
        self.assertEqual(ended.get("transcript_id"), ID_TWO)

    def test_an_ended_line_has_no_transcript_when_none_was_read(self):
        # Plant: S-ENDEDNULL (an ended line carries a null transcript_id when none was read).
        live, ended = self.live_then_ended(transcripts=(None, None))
        self.assertNotIn("transcript_id", live)
        self.assertNotIn("transcript_id", ended)
        self.assertEqual(set(ended), set(live) | {"ended"})

    def test_a_live_line_follows_the_transcript_its_session_names(self):
        # Plant: S-TRANSCRIPTONCE (the transcript read at the first sample only).
        # Plant: S-TRANSCRIPTSTICKY (a transcript that can no longer be read kept on the line).
        s = self.session()
        seen = []
        for named in (ID_ONE, ID_TWO, None):
            self.transcripts = {100: named}
            seen.append(self.only(self.play({100: s})).get("transcript_id"))
        self.assertEqual(seen, [ID_ONE, ID_TWO, None])

    def test_a_process_that_reused_the_sessions_pid_is_not_taken_for_it(self):
        # Plant: S-ORPHANREUSE (a held process counted inside the ended session's tree because
        # its parent has the session's PID, though a process that started later has it).
        # K, held by the ended session, is now the child of PID 100, which another process has.
        self.play({100: self.session(), 200: self.tool(300)})
        line = self.only(self.play({100: stat(1, 5000, 77, utime=5), 200: self.tool(310, ppid=100)}, matching=()))
        self.assertIs(line.get("ended"), True)
        self.assertEqual(self.ticks(line), 310)
        self.assertEqual(line["tools"]["orphan_procs"], 1)

    def test_a_process_in_the_ended_sessions_live_tree_is_not_an_orphan(self):
        # Plant: S-ORPHANALL (every process an ended session holds counted as an orphan).
        # The session no longer matches but runs, with K its child.
        self.play({100: self.session(), 200: self.tool(300)})
        line = self.only(self.play({100: self.session(), 200: self.tool(310)}, matching=()))
        self.assertIs(line.get("ended"), True)
        self.assertEqual((line["tools"]["procs"], line["tools"]["orphan_procs"]), (1, 0))

    def test_an_ended_line_keeps_the_last_transcript_when_the_last_live_read_failed(self):
        # Plant: S-TRANSCRIPTCLEARED (a live read that fails clears the one kept for the end).
        live, ended = self.live_then_ended(transcripts=(ID_ONE, None))
        self.assertNotIn("transcript_id", live)
        self.assertEqual(ended.get("transcript_id"), ID_ONE)


class SwapMeasurement(SampleTestBase):
    """M4: the host line carries the swap, from the same read of /proc/meminfo as the memory, and a
    fourth seam names a file read in its place."""

    MEMINFO = (
        ("MemTotal", 8000000),
        ("MemFree", 1000000),
        ("MemAvailable", 6000000),
        ("SwapTotal", 4194304),
        ("SwapFree", 3145728),
    )

    def setUp(self):
        super().setUp()
        self.env.pop(SEAM_MEMINFO, None)

    def meminfo(self, **changes):
        """Creates the stand-in for /proc/meminfo, with the members the call changes; None drops one."""
        values: dict[str, int | None] = dict(self.MEMINFO)
        values.update(changes)
        path = os.path.join(self.tmp, "meminfo")
        with open(path, "w") as f:
            for name, value in values.items():
                if value is not None:
                    f.write("%s:%16d kB\n" % (name, value))
        return path

    def first_host(self, run, **changes):
        stub = self.make_stub()
        self.seam_env(**{SEAM_MEMINFO: self.meminfo(**changes)})
        self.start(run, "--interval", "1", "--match", stub.match)
        self.wait_session(run)
        return next(r for r in self.records(run) if r["kind"] == "host")

    def test_the_host_line_carries_the_swap_and_the_memory_of_the_same_file(self):
        # Plant: S-SWAPREAL (the swap read from /proc/meminfo, not from the seam's file).
        # Plant: S-SWAPFREE (swap_used_kib the free swap, not the swap in use).
        # Plant: S-SWAPSTALE (swap_used_kib the total, as if none were free).
        host = self.first_host("swapused")
        self.assertEqual((host.get("swap_total_kib"), host.get("swap_used_kib")), (4194304, 1048576))
        self.assertEqual(host["mem_used_kib"], 2000000)

    def test_a_host_with_no_swap_writes_zero_and_zero(self):
        # Plant: S-SWAPNONE (a host with no swap leaves both members out).
        host = self.first_host("swapnone", SwapTotal=0, SwapFree=0)
        self.assertEqual((host.get("swap_total_kib"), host.get("swap_used_kib")), (0, 0))

    def test_all_the_swap_in_use_is_the_total(self):
        # Plant: S-SWAPFREE (as above).
        host = self.first_host("swapfull", SwapFree=0)
        self.assertEqual((host.get("swap_total_kib"), host.get("swap_used_kib")), (4194304, 4194304))

    def test_both_members_are_left_out_when_swap_total_is_missing(self):
        # Plant: S-SWAPHALF (the members written as 0 when a line is missing).
        host = self.first_host("noswaptotal", SwapTotal=None)
        self.assertNotIn("swap_total_kib", host)
        self.assertNotIn("swap_used_kib", host)
        self.assertEqual(host["mem_used_kib"], 2000000)

    def test_both_members_are_left_out_when_swap_free_is_missing(self):
        # Plant: S-SWAPHALF (as above).
        # Plant: S-SWAPTOTALONLY (swap_total_kib written alone when SwapFree is missing).
        host = self.first_host("noswapfree", SwapFree=None)
        self.assertNotIn("swap_total_kib", host)
        self.assertNotIn("swap_used_kib", host)
        self.assertEqual(host["mem_used_kib"], 2000000)

    def test_the_start_line_names_the_seam(self):
        # Plant: S-SEAMUNNAMED (the meminfo seam left out of the seams the start line names).
        self.first_host("swapseam")
        start = self.records("swapseam")[0]
        self.assertEqual(start.get("test_seams"), [SEAM_MEMINFO])

    def test_without_the_seam_the_host_line_has_a_real_reading(self):
        # Plant: S-SWAPNEVER (the swap members never written).
        stub = self.make_stub()
        self.start("swapreal", "--interval", "1", "--match", stub.match)
        self.wait_session("swapreal")
        self.assertNotIn("test_seams", self.records("swapreal")[0])
        host = next(r for r in self.records("swapreal") if r["kind"] == "host")
        self.assertIsInstance(host.get("swap_total_kib"), int)
        self.assertIsInstance(host.get("swap_used_kib"), int)
        self.assertGreaterEqual(host.get("swap_used_kib"), 0)
        self.assertLessEqual(host.get("swap_used_kib"), host.get("swap_total_kib"))


class TranscriptIdOf(unittest.TestCase):
    """M5: transcript_id_of(pid, start_ticks) over ~/.claude/sessions/<PID>.json, in a throwaway HOME.

    RFC 2119 keywords; the capitals are load-bearing. It MUST give the file's sessionId when the
    file's pid and procStart are the process's own and the id is a whole UUID, and None otherwise,
    without raising, blocking or reading any other file. Every id here is made up.
    """

    PID = 4242
    START = 987654

    def setUp(self):
        self.module = load_sampler_module()
        self.home = tempfile.mkdtemp(prefix="asample-transcript-")
        self.addCleanup(shutil.rmtree, self.home, True)
        patcher = mock.patch.dict(os.environ, {"HOME": self.home})
        patcher.start()
        self.addCleanup(patcher.stop)
        self.folder = os.path.join(self.home, ".claude", "sessions")
        os.makedirs(self.folder)

    def path(self, pid=None):
        return os.path.join(self.folder, "%d.json" % (pid or self.PID))

    def put(self, text, pid=None, mode="w"):
        with open(self.path(pid), mode) as f:
            f.write(text)

    def put_members(self, **changes):
        members = {"pid": self.PID, "procStart": str(self.START), "sessionId": ID_ONE}
        members.update(changes)
        self.put(json.dumps(members))

    def ask(self, pid=None, start=None):
        try:
            return self.module.transcript_id_of(pid or self.PID, start or self.START)
        except BaseException as exc:
            self.fail("It raised %s, and MUST give None" % type(exc).__name__)

    def test_a_file_that_names_the_process_gives_its_session_id(self):
        # Plant: S-TRANSCRIPTNONE (transcript_id_of gives None whatever the file holds).
        self.put_members()
        self.assertEqual(self.ask(), ID_ONE)

    def test_a_process_start_that_is_an_int_is_accepted(self):
        # Plant: S-STARTSTRONLY (procStart accepted as a string alone).
        self.put_members(procStart=self.START)
        self.assertEqual(self.ask(), ID_ONE)

    def test_a_stale_file_whose_process_start_differs_gives_none(self):
        # Plant: S-NOSTARTCHECK (procStart not compared with the process's start time).
        self.put_members(procStart=str(self.START - 1))
        self.assertIsNone(self.ask())
        self.put_members(procStart=self.START + 1)
        self.assertIsNone(self.ask())
        self.put_members(procStart="not a number")
        self.assertIsNone(self.ask())

    def test_a_file_that_names_another_pid_gives_none(self):
        # Plant: S-NOPIDCHECK (the pid inside the file not compared with the process's).
        self.put_members(pid=self.PID + 1)
        self.assertIsNone(self.ask())
        self.put_members(pid=str(self.PID))
        self.assertIsNone(self.ask())

    def test_a_pid_that_is_a_bool_gives_none(self):
        # Plant: S-PIDBOOL (a true accepted as the pid 1).
        self.put(json.dumps({"pid": True, "procStart": str(self.START), "sessionId": ID_ONE}), pid=1)
        self.assertIsNone(self.module.transcript_id_of(1, self.START))

    def test_a_file_that_is_not_the_expected_json_gives_none(self):
        # Plant: S-JSONRAISES (a file that is not JSON raises in place of giving None).
        for text in (
            "",
            "{",
            '{"pid": 4242, "procStart": "987654", "sessionId": "%s"' % ID_ONE,
            "[]",
            '"%s"' % ID_ONE,
            "null",
        ):
            with self.subTest(text=text[:20]):
                self.put(text)
                self.assertIsNone(self.ask())
        self.put(b"\xff\xfe\x00 not text", mode="wb")
        self.assertIsNone(self.ask())

    def test_no_file_gives_none(self):
        # Plant: S-OSERRORRAISES (a file that is missing, or cannot be opened or read, raises).
        self.assertIsNone(self.ask())
        # A file of another process is not this one's.
        self.put(json.dumps({"pid": self.PID + 1, "procStart": str(self.START), "sessionId": ID_ONE}), pid=self.PID + 1)
        self.assertIsNone(self.ask())

    def test_a_session_id_that_is_not_a_whole_uuid_gives_none(self):
        # Plant: S-UUIDPARTIAL (the id matched from its start, so text after a UUID is accepted).
        # Plant: S-UUIDDOLLAR (the id matched with $, so a newline after a UUID is accepted).
        # Plant: S-UUIDANY (any string accepted as the id).
        for value in (
            "not-a-uuid",
            "",
            "1111111-2222-4333-8444-555555555555",
            "11111111-2222-4333-8444-5555555555555",
            "11111111222243338444555555555555",
            "11111111-2222-4333-8444-55555555555g",
            ID_ONE + "x",
            ID_ONE + "\n",
            ID_ONE + " ",
            ID_ONE + "-" + ID_TWO,
            " " + ID_ONE,
            "x" + ID_ONE,
            12345,
            None,
            [ID_ONE],
            {"id": ID_ONE},
            True,
        ):
            with self.subTest(value=str(value)[:48]):
                self.put_members(sessionId=value)
                self.assertIsNone(self.ask())
        self.put(json.dumps({"pid": self.PID, "procStart": str(self.START)}))
        self.assertIsNone(self.ask())

    def test_a_file_over_64_kib_gives_none_and_one_of_64_kib_is_read(self):
        # Plant: S-NOSIZELIMIT (no limit on the size of the file read).
        # Plant: S-SIZETOOSMALL (a file of exactly 64 KiB refused).
        def padded(size):
            text = json.dumps({"pid": self.PID, "procStart": str(self.START), "sessionId": ID_ONE, "pad": ""})
            filler = "x" * (size - len(text))
            return text.replace('"pad": ""', '"pad": "%s"' % filler)

        for size, want in ((60000, ID_ONE), (65536, ID_ONE), (65537, None), (200000, None)):
            with self.subTest(size=size):
                self.put(padded(size))
                self.assertEqual(os.path.getsize(self.path()), size)
                self.assertEqual(self.ask(), want)

    def test_a_folder_in_its_place_gives_none(self):
        # Plant: S-NOTREGULAR (the file's kind not checked, and a failed read raises).
        os.mkdir(self.path())
        self.assertIsNone(self.ask())

    def test_a_file_that_cannot_be_read_gives_none(self):
        # Plant: S-OSERRORRAISES (as above).
        if os.geteuid() == 0:
            self.skipTest("Root reads any file")
        self.put_members()
        os.chmod(self.path(), 0)
        self.assertIsNone(self.ask())

    def test_a_fifo_in_its_place_does_not_block(self):
        # Plant: S-FIFOBLOCKS (the file opened without O_NONBLOCK, so a FIFO with no writer blocks).
        os.mkfifo(self.path())
        result = []
        thread = threading.Thread(target=lambda: result.append(self.ask()), daemon=True)

        def release():
            # A writer's open frees a thread blocked in the reader's, so none outlives the case.
            try:
                os.close(os.open(self.path(), os.O_RDWR | os.O_NONBLOCK))
            except OSError:
                pass

        self.addCleanup(release)
        thread.start()
        thread.join(30)
        self.assertFalse(thread.is_alive(), "The read of a FIFO did not return in 30 s")
        self.assertEqual(result, [None])

    def test_it_opens_the_one_file_and_lists_nothing(self):
        # Plant: S-LISTFOLDER (the sessions folder listed to find the file).
        # Plant: S-OPENOTHER (another process's file of the folder opened as well).
        self.put_members()
        self.put(json.dumps({"pid": self.PID + 1, "procStart": str(self.START), "sessionId": ID_TWO}), pid=self.PID + 1)
        opened, listed = [], []
        real_open, real_os_open = builtins.open, os.open
        real_listdir, real_scandir = os.listdir, os.scandir

        def note(into, real):
            def wrapper(path, *args, **kwargs):
                if isinstance(path, (str, bytes, os.PathLike)) and str(os.fsdecode(path)).startswith(self.home):
                    into.append(os.fsdecode(path))
                return real(path, *args, **kwargs)

            return wrapper

        with (
            mock.patch.object(builtins, "open", note(opened, real_open)),
            mock.patch.object(os, "open", note(opened, real_os_open)),
            mock.patch.object(os, "listdir", note(listed, real_listdir)),
            mock.patch.object(os, "scandir", note(listed, real_scandir)),
        ):
            self.assertEqual(self.ask(), ID_ONE)
        self.assertEqual(sorted(set(opened)), [self.path()])
        self.assertEqual(listed, [])


class TranscriptScenario(ScenarioBase):
    """Three stub sessions, each with a file in ~/.claude/sessions of the throwaway HOME, named with
    the stub root's real PID and start time. A names its session's id and has another member that
    holds a marker. B's sessionId is a UUID followed by the marker, and C's file is cut short after
    the marker. The sampler runs until every session has 4 lines, with its journal socket bound, so
    every place a byte of a file could go is read."""

    run_name = "transcripts"

    @classmethod
    def play(cls, h):
        run = cls.run_name
        journal = h.open_journal()
        h.seam_env(**{SEAM_LOG: journal.path})
        stubs = [h.make_stub() for _ in range(3)]
        cls.marker = uuid.uuid4().hex
        folder = os.path.join(h.home, ".claude", "sessions")
        os.makedirs(folder)
        cls.names = []
        for stub, kind in zip(stubs, "ABC", strict=True):
            pid = stub.root.pid
            start = start_ticks_of(pid)
            cls.names.append("%d-%d" % (pid, start))
            head = '{"pid": %d, "procStart": "%d", ' % (pid, start)
            text = {
                "A": head + '"sessionId": "%s", "note": "%s"}' % (ID_ONE, cls.marker),
                "B": head + '"sessionId": "%s-%s"}' % (ID_ONE, cls.marker),
                "C": head + '"sessionId": "%s", "note": "%s' % (ID_ONE, cls.marker),
            }[kind]
            with open(os.path.join(folder, "%d.json" % pid), "w") as f:
                f.write(text)
        h.runs.append(run)
        rc, start_out, start_err = h.sample(
            "start", run, "--interval", "1", "--match", "|".join(stub.match for stub in stubs)
        )
        h.assertEqual(rc, 0, "start: rc=%s" % rc)
        h.pids.append(h.pid_from(start_out, run))
        enough = wait_for(
            lambda: all(len([s for s in h.sessions(run) if s["session"] == name]) >= 4 for name in cls.names), HANG_S
        )
        cls.enough = enough
        rc, stop_out, stop_err = h.sample("stop", run)
        cls.lines = {name: [s for s in h.sessions(run) if s["session"] == name] for name in cls.names}

        surfaces = {
            "start stdout": start_out.encode(),
            "start stderr": start_err.encode(),
            "stop stdout": stop_out.encode(),
            "stop stderr": stop_err.encode(),
            "journal": journal.joined(),
        }
        samples = os.path.join(h.home, "agentspace-samples")
        for name in sorted(os.listdir(samples)):
            kind = (
                "record"
                if name.endswith(".jsonl")
                else "error file"
                if name.endswith(".error")
                else "marker"
                if name == "sampler.json"
                else "other file"
            )
            with open(os.path.join(samples, name), "rb") as f:
                surfaces[kind] = surfaces.get(kind, b"") + f.read()
        needle = cls.marker.encode()
        cls.leaks = sorted(name for name, data in surfaces.items() if needle in data)
        cls.surface_count = len(surfaces)

    def test_a_file_that_names_the_session_gives_every_line_its_transcript(self):
        # Plant: S-TRANSCRIPTNOTWRITTEN (the transcript read and never put on a line).
        self.assertTrue(self.enough, "Not every session had 4 lines")
        lines = self.lines[self.names[0]]
        self.assertEqual([s.get("transcript_id") for s in lines], [ID_ONE] * len(lines))

    def test_a_session_id_with_text_after_the_uuid_is_left_off_its_lines(self):
        # Plant: S-UUIDPARTIAL (the id matched from its start; see TranscriptIdOf).
        self.assertTrue(self.enough, "Not every session had 4 lines")
        for s in self.lines[self.names[1]]:
            self.assertNotIn("transcript_id", s)

    def test_a_cut_file_is_left_off_its_lines_and_the_session_is_still_sampled(self):
        # Plant: S-JSONRAISES (a file that is not JSON raises, so the sampler ends).
        self.assertTrue(self.enough, "Not every session had 4 lines")
        lines = self.lines[self.names[2]]
        for s in lines:
            self.assertNotIn("transcript_id", s)

    def test_nothing_else_of_a_file_reaches_any_output(self):
        # Plant: S-TRANSCRIPTLEAK (the file's other members written into the record).
        # Plant: S-TRANSCRIPTERR (the text of a file that could not be read put in the .error file
        # and the journal).
        self.assertGreaterEqual(self.surface_count, 6)
        self.assertEqual(self.leaks, [], "The marker reached: %s" % ", ".join(self.leaks))
        # The file was read, so that nothing reaching an output is a result and not a file unread.
        self.assertEqual([s.get("transcript_id") for s in self.lines[self.names[0]][:1]], [ID_ONE])


# ---------------------------------------------------------------------------------------------
# E1.14-T01-S07 (#0528): the sampler counts Codex beside Claude Code (D197, M1, M3 and M4;
# docs/footprint.md, "The record from agentspace-sample 4"). The cases of this block follow the
# document and the story's pins, never what the sampler happens to do.

# Where a case's stand-in agents and their burners run from: the interpreter by its full path, never
# sys.executable, which a process started under the name codex or claude would take from that name.
STANDIN_PYTHON = "/usr/bin/python3"

# DEFAULT_MATCH as agentspace-sample 3 had it, byte for byte.
VERSION_3_MATCH = r"^(?:\S*/)?(?:claude|ccd-cli/[^/\s]+)(?:\s|$)"

# The options of codex that take the next argument as their value.
CODEX_VALUE_OPTIONS = (
    "-c",
    "--config",
    "--enable",
    "--disable",
    "--remote",
    "--remote-auth-token-env",
    "--env",
    "-i",
    "--image",
    "-m",
    "--model",
    "--local-provider",
    "-p",
    "--profile",
    "-s",
    "--sandbox",
    "-C",
    "--cd",
    "--add-dir",
    "-a",
    "--ask-for-approval",
    "--listen",
)
# The ones that make an interactive codex run with no background program.
CODEX_ALONE_OPTIONS = ("-c", "--config", "--enable", "--disable", "-p", "--profile")

CODEX_SHORT_WORDS = (
    "login",
    "logout",
    "mcp",
    "plugin",
    "remote-control",
    "completion",
    "update",
    "doctor",
    "sandbox",
    "debug",
    "queue",
    "archive",
    "delete",
    "unarchive",
    "migrate-rollouts",
    "migrate-nfs-db",
    "features",
    "help",
)


class CodexKind(unittest.TestCase):
    """codex_kind over the NUL-separated strings of a command line: which Codex process is which."""

    def setUp(self):
        self.module = load_sampler_module()

    def assert_kind(self, kind, *command_lines):
        """Each command line, given without its program name, is of this kind."""
        for args in command_lines:
            with self.subTest(args=args):
                self.assertEqual(self.module.codex_kind(["codex"] + list(args)), kind)

    def test_exec_review_and_exec_server_are_sessions_of_their_own(self):
        # Plant: S-KINDEXEC (exec, e, review and exec-server read as prompts, so as terminals).
        self.assert_kind(
            "own",
            ["exec", "do the thing"],
            ["e", "do it"],
            ["exec", "--json", "x"],
            ["exec", "resume", "--last"],
            ["review"],
            ["exec-server"],
        )

    def test_an_app_server_on_stdio_or_listening_on_nothing_is_own(self):
        # Plant: S-KINDSTDIO (every app-server is the background program).
        self.assert_kind(
            "own",
            ["app-server"],
            ["app-server", "--listen", "stdio://"],
            ["app-server", "--listen=stdio://"],
            ["app-server", "--listen", "off"],
            ["app-server", "--listen=off"],
            ["-c", "a=1", "app-server"],
        )

    def test_an_app_server_with_any_other_listen_is_the_background_program(self):
        # Plant: S-KINDLISTENEQ (--listen=<address> not read, so that app-server is a session of its
        # own).
        self.assert_kind(
            "background",
            ["app-server", "--listen", "unix://"],
            ["app-server", "--listen=unix://"],
            ["app-server", "--listen", "unix:///made/up.sock"],
            ["app-server", "--listen=ws://127.0.0.1:1"],
            ["app-server", "--listen", "ws://127.0.0.1:1"],
            ["-c", "a=1", "app-server", "--listen", "unix://"],
        )

    def test_the_updater_is_the_background_program(self):
        # Plant: S-KINDUPDATER (the updater read as a short command, as other daemon words are).
        self.assert_kind("background", ["app-server", "daemon", "pid-update-loop"])

    def test_every_other_app_server_command_is_short(self):
        # Plant: S-KINDSERVERWORD (a word after app-server read as no word, so app-server daemon
        # start is a session of its own).
        self.assert_kind(
            "short",
            ["app-server", "daemon", "start"],
            ["app-server", "daemon", "stop"],
            ["app-server", "daemon", "version"],
            ["app-server", "daemon"],
            ["app-server", "proxy"],
            ["app-server", "generate-json-schema"],
        )

    def test_the_short_command_words(self):
        # Plant: S-KINDSHORT (the short command words read as prompts, so as terminals).
        self.assert_kind("short", *[[word] for word in CODEX_SHORT_WORDS])
        self.assert_kind(
            "short",
            ["sandbox", "-P", "agentspace", "--", "ls"],
            ["-c", "a=1", "login"],
            ["features", "list", "--enable", "x"],
            ["queue", "add something"],
        )

    def test_help_and_version_are_short_whatever_the_command_word(self):
        # Plant: S-KINDHELP (--help and --version looked at only when there is no command word).
        self.assert_kind(
            "short",
            ["-h"],
            ["--help"],
            ["-V"],
            ["--version"],
            ["exec", "--help"],
            ["exec", "-h"],
            ["resume", "--help"],
            ["fork", "-V"],
            ["app-server", "--help"],
            ["app-server", "--listen", "unix://", "--version"],
            ["a prompt", "--help"],
            ["-c", "a=1", "--version"],
        )

    def test_every_other_interactive_one_is_a_terminal(self):
        # Plant: S-KINDANYWORD (any argument that is a command word decides, not the first one).
        self.assert_kind(
            "terminal",
            [],
            ["resume"],
            ["resume", "--last"],
            ["fork"],
            ["agents"],
            ["fix the bug"],
            ["resume", "exec"],
            ["fork", "login"],
            ["--search", "a prompt"],
            ["a prompt", "review"],
        )

    def test_a_prompt_that_reads_exec_the_plan_is_one_argument(self):
        # Plant: S-KINDSPLIT (the arguments split on spaces, so a prompt's first word is the command
        # word).
        self.assert_kind("terminal", ["exec the plan"], ["login to the site and check"])

    def test_what_follows_a_double_dash_is_a_prompt(self):
        # Plant: S-KINDDASHDASH (-- does not end the options).
        self.assert_kind(
            "terminal",
            ["--", "exec"],
            ["--", "login"],
            ["--", "--help"],
            ["--", "--version"],
            ["--", "-c"],
            ["--", "--no-daemon"],
            ["resume", "--", "-c", "a=1"],
            ["-m", "x", "--", "sandbox"],
        )

    def test_the_value_of_an_option_is_not_the_command_word(self):
        # Plant: S-KINDVALUES (an option's value taken for the command word).
        for option in CODEX_VALUE_OPTIONS:
            usual = "own" if option in CODEX_ALONE_OPTIONS else "terminal"
            with self.subTest(option=option):
                self.assertEqual(self.module.codex_kind(["codex", option, "login"]), usual)
                self.assertEqual(self.module.codex_kind(["codex", option, "v", "login"]), "short")
                self.assertEqual(self.module.codex_kind(["codex", option, "v", "exec", "x"]), "own")

    def test_a_name_and_value_in_one_argument_takes_no_other(self):
        # Plant: S-KINDEQSKIP (--name=value takes the next argument as a value too).
        self.assert_kind("short", ["--model=gpt", "login"], ["--cd=/made-up", "sandbox"])
        self.assert_kind("own", ["--model=gpt", "exec", "x"], ["--sandbox=read-only", "review"])
        self.assert_kind("background", ["app-server", "--listen=unix://", "--model=gpt"])

    def test_c_with_its_value_joined_on_is_c(self):
        # Plant: S-KINDGLUE (-cX not read as -c).
        self.assert_kind("own", ["-cmodel=x"], ["-cmodel=x", "resume"], ["resume", "-cfoo=1"])
        self.assert_kind("short", ["-cmodel=x", "login"])

    def test_a_terminal_with_an_option_that_runs_alone_is_own(self):
        # Plant: S-KINDALONE (those options looked for only before the command word).
        self.assert_kind(
            "own",
            ["-c", "a=1"],
            ["--config", "a=1"],
            ["--config=a=1"],
            ["--enable", "x"],
            ["--enable=x"],
            ["--disable", "x"],
            ["--disable=x"],
            ["--no-daemon"],
            ["resume", "--last", "-c", "a=1"],
            ["fix it", "--no-daemon"],
            ["fork", "--enable", "x"],
            ["--no-daemon", "resume"],
            ["agents", "--config", "a=1"],
        )

    def test_a_terminal_with_usual_options_is_not_alone(self):
        # Plant: S-KINDALLOPTS (any option makes a terminal run alone).
        self.assert_kind(
            "terminal",
            ["-m", "gpt"],
            ["--sandbox", "workspace-write"],
            ["-m", "fast", "resume"],
            ["--search"],
            ["resume", "--last"],
            ["-C", "/made-up", "-a", "never", "a prompt"],
            ["--remote", "unix://", "fork"],
        )

    def test_a_profile_or_a_strict_config_makes_a_terminal_run_alone(self):
        # Plant: S-KINDPROFILE (-p and --profile taken for options of an ordinary terminal).
        # Plant: S-KINDSTRICT (--strict-config taken for one too).
        self.assert_kind("own", ["-p", "fast"], ["-pfast"], ["--profile", "fast", "resume"], ["--profile=fast"])
        self.assert_kind("own", ["--strict-config"], ["resume", "--strict-config"])

    def test_remote_control_is_own_only_in_the_foreground(self):
        # Plant: S-KINDREMOTE (remote-control is a short command whatever its options).
        self.assert_kind("own", ["remote-control", "--no-daemon"], ["--no-daemon", "remote-control"])
        self.assert_kind(
            "short",
            ["remote-control"],
            ["remote-control", "start"],
            ["remote-control", "--no-daemon", "--help"],
            ["remote-control", "--no-daemon", "-h"],
        )

    def test_exec_server_is_own_wherever_it_listens(self):
        # Plant: S-KINDEXECSERVER (an exec-server with a --listen is a background program).
        self.assert_kind(
            "own", ["exec-server"], ["exec-server", "--listen", "ws://127.0.0.1:1"], ["exec-server", "--listen=unix://"]
        )

    def test_the_value_of_an_app_servers_own_option_is_no_word_of_it(self):
        # Plant: S-KINDSERVERVALUES (those values taken for words, so a server for a short command).
        for option in self.module.CODEX_SERVER_VALUE_OPTIONS:
            with self.subTest(option=option):
                self.assertEqual(
                    self.module.codex_kind(["codex", "app-server", option, "v", "--listen", "unix://"]), "background"
                )
                self.assertEqual(self.module.codex_kind(["codex", "app-server", option, "v"]), "own")

    def test_the_hidden_commands_are_short(self):
        # Plant: S-KINDHIDDEN (a command --help does not list taken for a prompt).
        self.assert_kind("short", ["execpolicy", "check"], ["responses-api-proxy"])

    def test_the_program_name_is_the_last_part_of_the_first_argument(self):
        # Plant: S-KINDPATH (only a first argument of exactly "codex" is Codex).
        for program in (
            "codex",
            "/usr/local/bin/codex",
            "/made-up/.codex/packages/standalone/current/codex",
            "./codex",
        ):
            with self.subTest(program=program):
                self.assertEqual(self.module.codex_kind([program, "exec", "x"]), "own")
                self.assertEqual(self.module.codex_kind([program]), "terminal")

    def test_other_programs_are_not_codex(self):
        # Plant: S-KINDPREFIX (a program whose name only starts with codex, or a shell or node line
        # that names it, taken for Codex).
        for argv in (
            ["codex-linux-sandbox", "exec"],
            ["/made-up/codex-code-mode-host"],
            ["/made-up/codex-linux-sandbox", "--sandbox-policy-cwd", "/made-up"],
            ["node", "/made-up/codex.js", "exec"],
            ["bash", "-c", "codex exec"],
            ["claude"],
            ["/made-up/codex/bin"],
            ["mycodex", "exec"],
            ["codex.js"],
        ):
            with self.subTest(argv=argv):
                self.assertIsNone(self.module.codex_kind(argv))


class CodexBase(EndedBase):
    """As EndedBase, with Codex processes among the readings.

    RFC 2119 keywords; the capitals are load-bearing. play() also takes the Codex kinds, which its
    stand-in for scan sets as Sampler.codex, as scan() does. The sampler's own readers of an
    environment run, over a made-up /proc/<pid>/environ for every PID: CLAUDE_PID from self.named,
    CODEX_THREAD_ID for the PIDs of self.threads, nothing at all for those of self.empty, and no read
    for those of self.unreadable. Every open of one, and every call of codex_thread_of and of
    transcript_id_of, is noted. A case MUST NOT start a process or read this host's /proc.
    """

    THREAD = "11111111-2222-4333-8444-555555555555"

    def setUp(self):
        real_load, loaded = load_sampler_module, {}

        def load(*args):
            module = real_load(*args)
            for name in ("claude_pid_of", "codex_thread_of"):
                loaded[name] = getattr(module, name, None)
            return module

        with mock.patch.dict(globals(), {"load_sampler_module": load}):
            super().setUp()
        self.threads, self.empty, self.unreadable = set(), set(), set()
        self.environ_opens = []
        self.thread_reads = []
        self.transcript_reads = []
        folder = tempfile.mkdtemp(prefix="asample-environ-")
        self.addCleanup(shutil.rmtree, folder, True)
        real_open, real_os_open = builtins.open, os.open
        environ = re.compile(r"/proc/(\d+)/environ")

        def moved(path):
            m = environ.fullmatch(path) if isinstance(path, str) else None
            if m is None:
                return path
            pid = int(m.group(1))
            self.environ_opens.append(pid)
            if pid in self.unreadable:
                raise PermissionError(errno.EACCES, "Permission denied")
            data = b""
            if pid not in self.empty:
                data = b"OTHER=x\0"
                if pid in self.named:
                    data += b"CLAUDE_PID=%d\0" % self.named[pid]
                if pid in self.threads:
                    data += b"CODEX_THREAD_ID=%s\0" % self.THREAD.encode()
            made = os.path.join(folder, "%d" % pid)
            with real_open(made, "wb") as f:
                f.write(data)
            return made

        def codex_thread_of(pid):
            self.thread_reads.append(pid)
            return loaded["codex_thread_of"](pid)

        def transcript_id_of(pid, start):
            self.transcript_reads.append(pid)
            return self.transcripts.get(pid)

        for target, name, stand_in in (
            (self.module, "claude_pid_of", loaded["claude_pid_of"]),
            (self.module, "codex_thread_of", codex_thread_of),
            (self.module, "transcript_id_of", transcript_id_of),
            (builtins, "open", lambda p, *a, **k: real_open(moved(p), *a, **k)),
            (io, "open", lambda p, *a, **k: real_open(moved(p), *a, **k)),
            (os, "open", lambda p, *a, **k: real_os_open(moved(p), *a, **k)),
        ):
            patcher = mock.patch.object(target, name, stand_in, create=True)
            patcher.start()
            self.addCleanup(patcher.stop)

    def play(self, procs, matching=(), codex=None, reaped=()):  # pyright: ignore[reportIncompatibleMethodOverride]  # Its cases use its own names
        """One sample over procs ({pid: stat}). `matching` holds Claude Code's matching processes and
        `codex` ({pid: kind}) Codex's, which match too; a zombie is neither. Returns the sample's
        session lines, in the order written."""
        self.seq += 1
        children = {}
        for pid in sorted(procs):
            children.setdefault(procs[pid][0], []).append(pid)
        alive = {pid for pid in procs if procs[pid][6] != b"Z"}
        kinds = {pid: kind for pid, kind in (codex or {}).items() if pid in alive}
        match = (set(matching) & alive) | set(kinds)
        self.present = procs
        self.after_scan = {pid: st for pid, st in procs.items() if pid not in reaped}

        def scan():
            self.sampler.codex = dict(kinds)
            return procs, children, set(match)

        self.sampler.scan = scan
        del self.written[:]
        self.sampler.sample(self.seq, 10**12)
        lines = [json.loads(text) for data in self.written for text in data.decode().splitlines()]
        return [line for line in lines if line["kind"] == "session"]

    def self_ticks(self, line):
        return round(line["self"]["cpu_s"] * self.module.CLK_TCK)

    def departed(self, line):
        return round(line["tools"]["departed_cpu_s"] * self.module.CLK_TCK)

    def shared(self, lines):
        """The one line of the shared session."""
        found = [line for line in lines if line.get("shared") is True]
        self.assertEqual(len(found), 1, "Sessions, agents and shared: %r" % (self.summary(lines),))
        return found[0]

    def summary(self, lines):
        return [(line["session"], line.get("agent"), line.get("shared")) for line in lines]

    def names(self, lines):
        return [line["session"] for line in lines]

    def total(self, line):
        """A line's self and tools together, in ticks."""
        return self.self_ticks(line) + self.ticks(line)


class CodexOwnSession(CodexBase):
    """A codex that is a session of its own, as a claude process is."""

    def procs(self, tool=300):
        return {100: self.session(utime=50), 200: self.tool(tool)}

    def test_it_is_a_session_of_its_own_with_agent_codex_and_no_shared(self):
        # Plant: S-AGENTCLAUDE (every line's agent is "claude").
        # Plant: S-OWNSHARED (a codex exec counted in the shared session).
        line = self.only(self.play(self.procs(), codex={100: "own"}))
        self.assertEqual((line["session"], line.get("agent")), (self.KEY, "codex"))
        self.assertNotIn("shared", line)
        self.assertEqual(line["cwd"], "/made-up/cwd")
        self.assertEqual((self.self_ticks(line), self.ticks(line), line["tools"]["procs"]), (50, 300, 1))

    def test_agent_is_written_right_after_session(self):
        # Plant: S-AGENTLAST (agent written at the end of the line).
        line = self.only(self.play(self.procs(), codex={100: "own"}))
        keys = list(line)
        self.assertEqual(keys[keys.index("session") :][:2], ["session", "agent"])

    def test_a_claude_line_says_claude_and_has_no_shared(self):
        # Plant: S-AGENTCODEXONLY (agent written on Codex's lines alone).
        line = self.only(self.play(self.procs(), matching=(100,)))
        self.assertEqual(line.get("agent"), "claude")
        self.assertNotIn("shared", line)

    def test_its_ended_lines_go_on_while_an_orphan_does(self):
        # Plant: S-AGENTENDED (an ended line carries no agent).
        self.play(self.procs(), codex={100: "own"})
        for utime in (310, 320):
            line = self.only(self.play({200: self.tool(utime, ppid=1)}))
            self.assertEqual((line["session"], line.get("agent"), line.get("ended")), (self.KEY, "codex", True))
            self.assertNotIn("shared", line)
            self.assertEqual(line["cwd"], "/made-up/cwd")
            self.assertEqual((self.self_ticks(line), self.ticks(line)), (50, utime))
        self.assertEqual(self.play({}), [])

    def test_no_transcript_is_read_for_a_codex_session(self):
        # Plant: S-CODEXTRANSCRIPT (transcript_id_of called, and its answer written, for a Codex
        # session).
        self.transcripts = {100: ID_ONE}
        line = self.only(self.play(self.procs(), codex={100: "own"}))
        self.assertNotIn("transcript_id", line)
        self.assertEqual(self.transcript_reads, [])


class CodexSharedSession(CodexBase):
    """The terminals, the background program and its updater are one session for the whole host.

    A terminal is PID 100 (started at 1000), the background program PID 300 (at 1100) and the updater
    PID 400 (at 1200), each in a session ID of its own, unless a case says otherwise.
    """

    KINDS = {100: "terminal", 300: "background", 400: "background"}

    def term(self, **kw):
        return stat(1, 1000, 100, **kw)

    def bg(self, **kw):
        return stat(1, 1100, 300, **kw)

    def upd(self, **kw):
        return stat(1, 1200, 400, **kw)

    def command(self, utime, ppid=300, start=2000, sid=500, **kw):
        return stat(ppid, start, sid, utime=utime, **kw)

    def test_terminal_background_and_updater_are_one_line(self):
        # Plant: S-SHAREDSPLIT (each terminal and background program a session of its own).
        line = self.only(self.play({100: self.term(), 300: self.bg(), 400: self.upd()}, codex=self.KINDS))
        self.assertEqual((line["session"], line.get("agent")), (self.KEY, "codex"))
        self.assertIs(line.get("shared"), True)
        self.assertEqual(line["tools"]["procs"], 0)
        keys = list(line)
        self.assertEqual(keys[keys.index("session") :][:3], ["session", "agent", "shared"])

    def test_two_terminals_are_one_session(self):
        # Plant: S-TERMSPLIT (each terminal a session of its own, the background program one more).
        line = self.only(
            self.play(
                {100: self.term(utime=5), 150: stat(1, 1050, 150, utime=7)}, codex={100: "terminal", 150: "terminal"}
            )
        )
        self.assertIs(line.get("shared"), True)
        self.assertEqual((line["session"], self.self_ticks(line)), (self.KEY, 12))

    def test_its_working_folder_is_empty_and_it_has_no_transcript(self):
        # Plant: S-SHAREDCWD (the working folder of the first process written).
        self.cwds = {100: "/made-up/a", 300: "/made-up/b", 400: "/made-up/c"}
        self.transcripts = {100: ID_ONE, 300: ID_TWO}
        line = self.only(self.play({100: self.term(), 300: self.bg(), 400: self.upd()}, codex=self.KINDS))
        self.assertEqual(line["cwd"], "")
        self.assertNotIn("transcript_id", line)
        self.assertEqual(self.transcript_reads, [])

    def test_the_session_is_named_for_the_process_that_started_first(self):
        # Plant: S-SHAREDKEYPID (named for the lowest PID, not the earliest start).
        line = self.only(
            self.play({100: stat(1, 1500, 100), 300: stat(1, 900, 300)}, codex={100: "terminal", 300: "background"})
        )
        self.assertEqual(line["session"], "300-900")

    def test_of_two_that_started_together_the_lower_pid_names_it(self):
        # Plant: S-SHAREDTIE (the higher PID of two that started together).
        line = self.only(
            self.play({300: stat(1, 1000, 300), 100: self.term()}, codex={100: "terminal", 300: "background"})
        )
        self.assertEqual(line["session"], self.KEY)

    def test_self_is_their_sum_and_tools_is_the_rest(self):
        # Plant: S-SHAREDSELFONE (self is the first process's alone, and the others are tools).
        # Plant: S-SHAREDTREE (the live tree taken from the first process alone, so a command under
        # the background program is counted as an orphan).
        # Plant: S-SHAREDCLAIM (live descendants claimed under the first process alone).
        procs = {
            100: self.term(utime=200, stime=10, cutime=3),
            300: self.bg(utime=30, cstime=5),
            400: self.upd(stime=7),
            500: self.command(40),
            # A helper program under the terminal, which does not match.
            600: stat(100, 2100, 100, utime=11),
        }
        line = self.only(self.play(procs, codex=self.KINDS))
        self.assertEqual(self.self_ticks(line), 210 + 30 + 7)
        self.assertEqual(self.ticks(line), 3 + 5 + 40 + 11)
        self.assertEqual((line["tools"]["procs"], line["tools"]["orphan_procs"]), (2, 0))
        # The stand-in for a process's memory answers PID * 3 and PID * 2.
        self.assertEqual((line["self"]["pss_kib"], line["self"]["rss_kib"]), (800 * 3, 800 * 2))
        self.assertEqual((line["tools"]["pss_kib"], line["tools"]["rss_kib"]), (1100 * 3, 1100 * 2))

    def quit_of(self, first):
        """A terminal and the background program it started, then the terminal gone and the program
        under PID 1. `first` says which of the two started first. Returns the two lines."""
        start = {100: 1000, 300: 1100} if first == 100 else {100: 1100, 300: 1000}
        term = stat(1, start[100], 100, utime=200, cutime=40)
        bg = lambda ppid, utime: stat(ppid, start[300], 300, utime=utime, cutime=5)
        before = self.only(
            self.play({100: term, 300: bg(100, 30), 500: self.command(300)}, codex={100: "terminal", 300: "background"})
        )
        after = self.only(self.play({300: bg(1, 35), 500: self.command(310)}, codex={300: "background"}))
        return before, after

    def assert_quit(self, first):
        before, after = self.quit_of(first)
        self.assertEqual(before["session"], "%d-1000" % first)
        self.assertEqual(after["session"], before["session"])
        self.assertIs(after.get("shared"), True)
        self.assertNotIn("ended", after)
        self.assertEqual((self.self_ticks(before), self.ticks(before)), (230, 345))
        self.assertEqual((self.self_ticks(after), self.ticks(after)), (235, 355))

    def test_the_terminal_that_named_the_session_quits_and_it_is_still_live(self):
        # Plant: S-SHAREDKEYLIVE (the session is live only while the process that names it is).
        # Plant: S-SELFFALLS (the CPU of a process of the session that ends is not kept in self).
        # Plant: S-ROOTSELFTOOLS (the own CPU of one that ends moved into tools).
        # Plant: S-ROOTCUTLOST (what one that ends had reaped is dropped).
        self.assert_quit(100)

    def test_a_terminal_that_did_not_name_the_session_quits(self):
        # Plant: S-SELFFALLS (as above).
        self.assert_quit(300)

    def test_a_process_of_the_session_that_no_longer_matches_stays_in_self(self):
        # Plant: S-ROOTUNMATCHED (one that no longer matches is counted in tools).
        term = self.term(utime=200)
        self.play({100: term, 300: self.bg(utime=30)}, codex={100: "terminal", 300: "background"})
        line = self.only(self.play({100: term, 300: self.bg(utime=30)}, codex={300: "background"}))
        self.assertNotIn("ended", line)
        self.assertEqual((self.self_ticks(line), self.ticks(line), line["tools"]["procs"]), (230, 0, 0))

    def test_a_process_of_the_session_that_is_a_zombie_stays_in_self(self):
        # Plant: S-ROOTZOMBIE (a zombie process of the session is counted in tools).
        self.play({100: self.term(utime=200), 300: self.bg(utime=30)}, codex={100: "terminal", 300: "background"})
        line = self.only(
            self.play({100: self.term(utime=200, state=b"Z"), 300: self.bg(utime=30)}, codex={300: "background"})
        )
        self.assertNotIn("ended", line)
        self.assertEqual((self.self_ticks(line), self.ticks(line), line["tools"]["procs"]), (230, 0, 0))

    def test_the_background_program_alone_with_nothing_running_is_live(self):
        # Plant: S-NEEDSTERMINAL (the session is live only while a terminal is).
        self.play({100: self.term(), 300: self.bg()}, codex={100: "terminal", 300: "background"})
        for _ in range(3):
            line = self.only(self.play({300: self.bg()}, codex={300: "background"}))
            self.assertEqual((line["session"], line.get("ended"), line["tools"]["procs"]), (self.KEY, None, 0))
            self.assertIs(line.get("shared"), True)

    def left_with_a_command(self):
        """The session with a terminal and the background program, then the program alone with a
        command, then only the command. Returns the last live line and the first ended one."""
        self.play(
            {100: self.term(utime=200), 300: self.bg(utime=30), 500: self.command(40)},
            codex={100: "terminal", 300: "background"},
        )
        live = self.only(self.play({300: self.bg(utime=32), 500: self.command(45)}, codex={300: "background"}))
        ended = self.only(self.play({500: self.command(50, ppid=1)}))
        return live, ended

    def test_it_has_ended_when_none_is_left_and_its_lines_go_on_with_its_work(self):
        # Plant: S-SHAREDENDEDMEMBERS (an ended line of the shared session lacks shared).
        live, ended = self.left_with_a_command()
        self.assertEqual((ended["session"], ended.get("agent"), ended.get("ended")), (self.KEY, "codex", True))
        self.assertIs(ended.get("shared"), True)
        self.assertEqual(ended["cwd"], "")
        self.assertEqual((self.self_ticks(live), self.self_ticks(ended)), (232, 232))
        self.assertEqual((self.ticks(live), self.ticks(ended)), (45, 50))
        self.assertEqual(self.play({}), [])

    def test_a_new_terminal_while_it_has_ended_makes_it_live_again(self):
        # Plant: S-NOREFIND (a new terminal while the session is ended starts another one).
        self.left_with_a_command()
        lines = self.play({500: self.command(55, ppid=1), 700: stat(1, 5000, 700, utime=9)}, codex={700: "terminal"})
        line = self.only(lines)
        self.assertEqual((line["session"], line.get("ended")), (self.KEY, None))
        self.assertIs(line.get("shared"), True)
        self.assertEqual((self.self_ticks(line), self.ticks(line)), (241, 55))

    def test_a_new_terminal_after_it_is_gone_starts_another_session(self):
        # Plant: S-SHAREDFOREVER (the shared session's name is kept after the session is gone).
        self.left_with_a_command()
        self.assertEqual(self.play({}), [])
        line = self.only(self.play({700: stat(1, 5000, 700, utime=9)}, codex={700: "terminal"}))
        self.assertEqual(line["session"], "700-5000")
        self.assertIs(line.get("shared"), True)
        self.assertEqual((self.self_ticks(line), self.ticks(line)), (9, 0))

    def test_it_is_ended_when_no_process_of_it_both_lives_and_matches(self):
        # Plant: S-UNMATCHEDLIVE (live while any process of the session exists, matching or not).
        self.play({100: self.term(), 500: stat(100, 2000, 100, utime=5)}, codex={100: "terminal"})
        line = self.only(self.play({100: self.term(), 500: stat(100, 2000, 100, utime=5)}))
        self.assertEqual((line["session"], line.get("ended")), (self.KEY, True))

    # --- one of the session's own processes reaped by another -------------------

    def test_the_updater_reaped_by_the_background_program_is_not_counted_twice(self):
        # Plant: S-REAPEDROOTTOOLS (what a process of the session reaps of another stays in tools,
        # though self holds it).
        codex = {300: "background", 400: "background"}
        self.play({300: self.bg(utime=100), 400: stat(300, 1200, 300, utime=50, cutime=7)}, codex=codex)
        for _ in range(3):
            # The updater had used 57 ticks at the last sample, and 10 more that no sample saw.
            line = self.only(self.play({300: self.bg(utime=100, cutime=67)}, codex={300: "background"}))
            self.assertEqual((self.self_ticks(line), self.ticks(line)), (150, 17))

    def test_the_background_program_reaped_by_a_terminal_is_not_counted_twice(self):
        # Plant: S-REAPEDROOTTOOLS (as above).
        self.play(
            {100: self.term(utime=200), 300: stat(100, 1100, 300, utime=30, cutime=5), 500: self.command(40)},
            codex={100: "terminal", 300: "background"},
        )
        for _ in range(3):
            line = self.only(
                self.play(
                    {100: self.term(utime=200, cutime=35), 500: self.command(40, ppid=1)}, codex={100: "terminal"}
                )
            )
            self.assertEqual((self.self_ticks(line), self.ticks(line)), (230, 45))

    def test_a_command_reaped_by_a_process_that_does_not_name_the_session_is_counted_once(self):
        # Plant: S-NOTKEYROOT (only the process that names the session counts its own times in
        # self, so another's are in no figure).
        codex = {100: "terminal", 300: "background"}
        self.play({100: self.term(utime=200), 300: self.bg(utime=30), 500: self.command(40)}, codex=codex)
        for _ in range(3):
            line = self.only(self.play({100: self.term(utime=200), 300: self.bg(utime=30, cutime=45)}, codex=codex))
            self.assertEqual((self.self_ticks(line), self.ticks(line)), (230, 45))

    def reaped_during_the_scan(self, background_start):
        """The background program is read by the scan and reaped by the terminal before the terminal
        is read. Returns (self, tools) at the three samples."""
        bg = stat(400, background_start, 300, utime=30)
        term = lambda cutime=0: stat(1, 1000, 100, utime=200, cutime=cutime)
        codex = {400: "terminal", 300: "background"}
        series = [
            self.only(self.play({300: bg, 400: term()}, codex=codex)),
            self.only(self.play({300: bg, 400: term(30)}, codex=codex, reaped=(300,))),
            self.only(self.play({400: term(30)}, codex={400: "terminal"})),
        ]
        return [(self.self_ticks(line), self.ticks(line)) for line in series]

    def test_one_reaped_during_the_scan_is_counted_once(self):
        # Plant: S-ROOTRECHECK (a process of the session that the re-check finds gone is counted in
        # its own times and in its reaper's too).
        self.assertEqual([sum(pair) for pair in self.reaped_during_the_scan(1100)], [230] * 3)

    def test_the_one_that_names_it_reaped_during_the_scan_is_counted_once(self):
        # Plant: S-ROOTRECHECK (as above).
        self.assertEqual([sum(pair) for pair in self.reaped_during_the_scan(900)], [230] * 3)


class CodexBesideClaude(CodexBase):
    """Claude Code and Codex at once, and one inside the other."""

    def test_each_process_is_counted_in_one_session_alone(self):
        # Plant: S-SHAREDGREEDY (the shared session's tools count every counted process).
        # Plant: S-SHAREDLAST (the shared session's line written after the others).
        procs = {
            100: self.session(utime=10),
            200: self.tool(100),
            300: stat(1, 1100, 300, utime=20),
            310: stat(300, 2100, 310, utime=200),
            400: stat(1, 1200, 400, utime=30),
            410: stat(400, 2200, 400, utime=400),
            500: stat(1, 1300, 500, utime=40),
            510: stat(500, 2300, 500, utime=800),
        }
        codex = {300: "background", 400: "terminal", 500: "own"}
        for _ in range(2):
            lines = self.play(procs, matching=(100,), codex=codex)
            self.assertEqual(
                self.summary(lines),
                [(self.KEY, "claude", None), ("300-1100", "codex", True), ("500-1300", "codex", None)],
            )
            self.assertEqual(
                [(self.self_ticks(l), self.ticks(l), l["tools"]["procs"]) for l in lines],
                [(10, 100, 1), (50, 600, 2), (40, 800, 1)],
            )

    def test_a_codex_exec_that_claude_runs_is_claudes_tool(self):
        # Plant: S-NESTEDCODEX (a codex exec is a session of its own whatever runs it).
        procs = {
            100: self.session(),
            200: self.tool(1),
            300: stat(200, 3000, 100, utime=20),
            400: stat(300, 4000, 100, utime=300),
        }
        for _ in range(2):
            line = self.only(self.play(procs, matching=(100,), codex={300: "own"}))
            self.assertEqual((line["session"], line.get("agent")), (self.KEY, "claude"))
            self.assertEqual((line["tools"]["procs"], self.ticks(line)), (3, 321))

    def test_a_claude_that_a_codex_command_runs_is_codexs_tool(self):
        # Plant: S-CLAUDEUNDERCODEX (a claude under a Codex session is a session of its own).
        procs = {
            100: self.session(),
            200: self.tool(1),
            300: stat(200, 3000, 100, utime=20),
            400: stat(300, 4000, 100, utime=300),
        }
        for _ in range(2):
            line = self.only(self.play(procs, matching=(300,), codex={100: "own"}))
            self.assertEqual((line["session"], line.get("agent")), (self.KEY, "codex"))
            self.assertEqual((line["tools"]["procs"], self.ticks(line)), (3, 321))

    def test_a_claude_that_a_command_of_the_background_program_runs_is_the_shared_sessions(self):
        # Plant: S-CLAUDEUNDERCODEX (as above).
        procs = {
            100: self.session(),
            300: stat(1, 1100, 300),
            500: stat(300, 2000, 500, utime=1),
            600: stat(500, 3000, 500, utime=20),
        }
        for _ in range(2):
            line = self.only(self.play(procs, matching=(600,), codex={100: "terminal", 300: "background"}))
            self.assertIs(line.get("shared"), True)
            self.assertEqual((line["tools"]["procs"], self.ticks(line)), (2, 21))

    def test_one_that_a_command_already_counted_runs_is_the_shared_sessions_too(self):
        # Plant: S-UNDERHELD (whatever a command that the shared session holds starts is a session of
        # its own).
        program, command = stat(1, 1100, 300), stat(300, 2000, 500, utime=1)
        inner = stat(500, 3000, 500, utime=20)
        for matching, codex in (((600,), {}), ((), {600: "own"})):
            with self.subTest(codex=bool(codex)):
                self.setUp()
                self.play({300: program}, codex={300: "background"})
                self.play({300: program, 500: command}, codex={300: "background"})
                for _ in range(2):
                    line = self.only(
                        self.play(
                            {300: program, 500: command, 600: inner},
                            matching=matching,
                            codex={300: "background", **codex},
                        )
                    )
                    self.assertIs(line.get("shared"), True)
                    self.assertEqual((line["tools"]["procs"], self.ticks(line)), (2, 21))

    def test_a_codex_terminal_under_claude_has_no_line_of_its_own(self):
        # Plant: S-TERMINALROOT (a terminal is the shared session's own wherever it runs).
        procs = {100: self.session(), 200: self.tool(1), 300: stat(200, 3000, 100, utime=20)}
        for _ in range(2):
            line = self.only(self.play(procs, matching=(100,), codex={300: "terminal"}))
            self.assertEqual((line["session"], line.get("agent")), (self.KEY, "claude"))
            self.assertEqual((line["tools"]["procs"], self.ticks(line)), (2, 21))

    def test_the_background_program_that_such_a_terminal_starts_is_the_shared_sessions(self):
        # Plant: S-BGOUTERMOST (the background program follows the outermost rule, so under Claude
        # it is Claude's tool).
        procs = {
            100: self.session(),
            200: self.tool(1),
            300: stat(200, 3000, 100, utime=20),
            500: stat(300, 3100, 500, utime=70),
            600: stat(500, 4000, 500, utime=8),
        }
        for _ in range(2):
            lines = self.play(procs, matching=(100,), codex={300: "terminal", 500: "background"})
            self.assertEqual(self.summary(lines), [(self.KEY, "claude", None), ("500-3100", "codex", True)])
            self.assertEqual(
                [(self.self_ticks(l), self.ticks(l), l["tools"]["procs"]) for l in lines], [(0, 21, 2), (70, 8, 1)]
            )

    def first_counted_as_claudes(self):
        """Claude runs a shell, whose child (PID 500) is not yet the background program, and has a
        command of its own. Returns Claude's line."""
        return self.only(
            self.play(
                {
                    100: self.session(utime=10),
                    200: self.tool(1),
                    500: stat(200, 3100, 500, utime=70),
                    600: stat(500, 4000, 500, utime=20),
                },
                matching=(100,),
            )
        )

    def test_a_background_program_an_earlier_sample_counted_in_claude_is_taken_from_it(self):
        # Plant: S-BGKEPT (a background program that a session holds stays that session's).
        self.assertEqual(self.ticks(self.first_counted_as_claudes()), 91)
        for _ in range(2):
            lines = self.play(
                {
                    100: self.session(utime=10),
                    200: self.tool(1),
                    500: stat(1, 3100, 500, utime=80),
                    600: stat(500, 4000, 500, utime=25),
                },
                matching=(100,),
                codex={500: "background"},
            )
            self.assertEqual(self.summary(lines), [(self.KEY, "claude", None), ("500-3100", "codex", True)])
            claude, shared = lines
            # What the two had used when last counted as Claude's stays in its departed sum.
            self.assertEqual((self.ticks(claude), self.departed(claude), claude["tools"]["procs"]), (91, 90, 1))
            self.assertEqual((self.self_ticks(shared), self.ticks(shared), shared["tools"]["procs"]), (80, 25, 1))

    def test_it_is_taken_from_an_ended_session_too(self):
        # Plant: S-BGKEPT (as above).
        self.first_counted_as_claudes()
        lines = self.play(
            {200: self.tool(1, ppid=1), 500: stat(1, 3100, 500, utime=80), 600: stat(500, 4000, 500, utime=25)},
            codex={500: "background"},
        )
        self.assertEqual(self.summary(lines), [("500-3100", "codex", True), (self.KEY, "claude", None)])
        shared, claude = lines
        self.assertIs(claude.get("ended"), True)
        self.assertEqual((self.ticks(claude), claude["tools"]["procs"]), (91, 1))
        self.assertEqual((self.self_ticks(shared), self.ticks(shared)), (80, 25))

    def test_one_the_shared_session_held_as_a_tool_becomes_its_own_process(self):
        # Plant: S-BGSTAYSTOOL (a background program first seen as the session's tool stays one).
        # A sample between the program's fork and its exec sees a child that does not match.
        first = self.only(
            self.play({100: stat(1, 1000, 100, utime=5), 500: stat(100, 1100, 100, utime=40)}, codex={100: "terminal"})
        )
        self.assertEqual((self.self_ticks(first), self.ticks(first)), (5, 40))
        line = self.only(
            self.play(
                {100: stat(1, 1000, 100, utime=5), 500: stat(100, 1100, 100, utime=50)},
                codex={100: "terminal", 500: "background"},
            )
        )
        self.assertEqual(line["tools"]["procs"], 0)
        # What it had used as a tool stays in the departed sum, and its own times are self's from
        # here on.
        self.assertEqual((self.ticks(line), self.departed(line)), (40, 40))
        self.assertEqual(self.self_ticks(line), 5 + 10)

    # --- into a shared session that has lines already ----------------------------

    def taken_while_held(self, cut=0):
        """The shared session has a terminal (PID 900). Claude's shell holds what is not yet the
        background program (PID 500, 70 ticks) and its child (PID 600, 20 ticks); then it is, with 10
        and 5 ticks more. Returns Claude's line and the shared session's at that sample."""
        term = stat(1, 1100, 900, utime=5)
        claude, shell = self.session(utime=10), self.tool(1)
        first = self.play(
            {
                100: claude,
                200: shell,
                500: stat(200, 3100, 500, utime=70, cutime=cut),
                600: stat(500, 4000, 500, utime=20),
                900: term,
            },
            matching=(100,),
            codex={900: "terminal"},
        )
        self.assertEqual([self.total(line) for line in first], [101 + cut, 5])
        return self.play(
            {
                100: claude,
                200: shell,
                500: stat(1, 3100, 500, utime=80, cutime=cut),
                600: stat(500, 4000, 500, utime=25),
                900: term,
            },
            matching=(100,),
            codex={500: "background", 900: "terminal"},
        )

    def test_a_process_taken_into_it_counts_there_from_then_on(self):
        # Plant: S-TAKENROOTWHOLE (the time of its own that one had used before is in self too).
        # Plant: S-TAKENTOOLWHOLE (what its child had used before is in tools too).
        # Plant: S-TAKENWHOLE (all that was taken is counted from its start).
        claude, shared = self.taken_while_held()
        self.assertEqual((claude["session"], self.total(claude), self.departed(claude)), (self.KEY, 101, 90))
        self.assertIs(shared.get("shared"), True)
        self.assertEqual((self.self_ticks(shared), self.ticks(shared)), (5 + 10, 5))

    def test_what_such_a_process_had_reaped_before_stays_where_it_was(self):
        # Plant: S-TAKENWHOLE (as above).
        claude, shared = self.taken_while_held(cut=30)
        self.assertEqual((self.total(claude), self.self_ticks(shared), self.ticks(shared)), (131, 15, 5))

    def test_what_such_a_process_still_owed_is_not_taken_from_the_shared_sessions_work(self):
        # Plant: S-TAKENDEBT (a child that ended before the program was taken, and that it reaps
        # after, is subtracted from what the shared session's ended processes used).
        term, shell = stat(1, 1100, 900), self.tool(0)
        program = lambda ppid, **kw: stat(ppid, 3100, 500, **kw)
        done = stat(900, 1500, 900, utime=60)
        self.play(
            {
                100: self.session(),
                200: shell,
                500: program(200),
                600: stat(500, 4000, 500, utime=40),
                900: term,
                910: done,
            },
            matching=(100,),
            codex={900: "terminal"},
        )
        self.play(
            {100: self.session(), 200: shell, 500: program(200), 900: term, 910: done},
            matching=(100,),
            codex={900: "terminal"},
        )
        for _ in range(2):
            claude, shared = self.play(
                {100: self.session(), 200: shell, 500: program(1, cutime=40), 900: term},
                matching=(100,),
                codex={500: "background", 900: "terminal"},
            )
            self.assertEqual((self.total(claude), self.total(shared)), (40, 60))
            self.assertEqual((self.departed(claude), self.departed(shared)), (40, 60))

    def test_one_reaped_by_a_process_first_counted_then_is_counted_once(self):
        # Plant: S-NEWREAPER (a process at its first sample here takes nothing off what it reaped).
        # The shell a terminal ran under reaps it and becomes a terminal itself.
        self.play(
            {300: stat(1, 1100, 300), 600: stat(1, 900, 600), 700: stat(600, 1200, 600, utime=200)},
            codex={300: "background", 700: "terminal"},
        )
        for _ in range(2):
            line = self.only(
                self.play(
                    {300: stat(1, 1100, 300), 600: stat(1, 900, 600, cutime=200)},
                    codex={300: "background", 600: "terminal"},
                )
            )
            self.assertEqual((self.self_ticks(line), self.ticks(line)), (200, 0))

    # --- a session's process that runs something else ----------------------------

    def test_a_session_whose_process_becomes_a_terminal_is_the_shared_one_under_the_same_name(self):
        # Plant: S-BECOMESHARED (it keeps the agent and the working folder that it had).
        self.play({100: self.session(utime=50), 200: self.tool(30)}, matching=(100,))
        line = self.only(self.play({100: self.session(utime=60), 200: self.tool(35)}, codex={100: "terminal"}))
        self.assertEqual(
            (line["session"], line.get("agent"), line.get("shared"), line["cwd"]), (self.KEY, "codex", True, "")
        )
        self.assertEqual((self.self_ticks(line), self.ticks(line)), (60, 35))

    def test_a_session_whose_process_runs_the_other_agent_says_so(self):
        # Plant: S-AGENTKEPT (a session keeps the agent that it started with).
        procs = {100: self.session()}
        self.assertEqual(self.only(self.play(procs, matching=(100,))).get("agent"), "claude")
        self.assertEqual(self.only(self.play(procs, codex={100: "own"})).get("agent"), "codex")
        self.assertEqual(self.only(self.play(procs, matching=(100,))).get("agent"), "claude")

    # --- a session under what the shared session left ----------------------------

    def test_a_session_under_what_the_shared_session_left_stays_one_when_that_is_live_again(self):
        # Plant: S-BACKUNDERSHARED (it goes back into the shared session, which then counts all of
        # its work a second time).
        command = lambda ppid: stat(ppid, 1200, 500)
        inner = lambda utime: stat(500, 1300, 500, utime=utime)
        program = stat(1, 1100, 300)
        self.play({300: program, 500: command(300), 600: inner(0)}, codex={300: "background", 600: "own"})
        for utime in (100, 900):
            lines = self.play({500: command(1), 600: inner(utime)}, codex={600: "own"})
            self.assertEqual({line["session"]: self.total(line) for line in lines}, {"300-1100": 0, "600-1300": utime})
        for _ in range(2):
            lines = self.play(
                {500: command(1), 600: inner(900), 700: stat(1, 5000, 700)}, codex={600: "own", 700: "terminal"}
            )
            self.assertEqual({line["session"]: self.total(line) for line in lines}, {"300-1100": 0, "600-1300": 900})


class OrphanReadings(CodexBase):
    """The processes of the orphan cases, with no case of its own.

    In these cases E is a codex exec (PID 100, started at 1000), F another (PID 800, at 1200), C a
    claude (PID 700, at 900), B the background program (PID 300, at 1100), and O an orphan under PID 1
    (PID 500, at 2000, 40 ticks).
    """

    E, F, C, B = "100-1000", "800-1200", "700-900", "300-1100"

    def e(self, **kw):
        return stat(1, 1000, 100, **kw)

    def f(self, **kw):
        return stat(1, 1200, 800, **kw)

    def c(self, **kw):
        return stat(1, 900, 700, **kw)

    def b(self, **kw):
        return stat(1, 1100, 300, **kw)

    def o(self, start=2000, utime=40):
        return stat(1, start, 500, utime=utime)

    def tools_by(self, lines):
        return {line["session"]: self.ticks(line) for line in lines}

    def inner(self, ppid=710):
        """Claude's shell (PID 710) and the codex it runs (PID 720)."""
        return {710: stat(700, 1500, 700), 720: stat(ppid, 1600, 700)}


class CodexOrphans(OrphanReadings):
    """Tier D: an orphan is given to a session by its CLAUDE_PID and by whether it has a
    CODEX_THREAD_ID."""

    # --- CODEX_THREAD_ID alone --------------------------------------------------

    def test_a_thread_id_alone_with_one_codex_session_is_that_sessions(self):
        # Plant: S-THREADOFF (a CODEX_THREAD_ID gives an orphan to nobody).
        self.threads = {500}
        codex = {100: "own"}
        for _ in range(2):
            lines = self.play({100: self.e(), 500: self.o(), 700: self.c()}, matching=(700,), codex=codex)
            self.assertEqual(self.tools_by(lines), {self.E: 40, self.C: 0})

    def test_the_one_codex_session_may_have_ended(self):
        # Plant: S-THREADLIVEONLY (only a live Codex session takes an orphan by its thread).
        self.play({100: self.e(), 200: self.tool(10)}, codex={100: "own"})
        self.threads = {500}
        line = self.only(self.play({200: self.tool(10, ppid=1), 500: self.o()}))
        self.assertEqual((line["session"], line.get("ended"), self.ticks(line)), (self.E, True, 50))

    def test_it_may_be_the_shared_session(self):
        # Plant: S-THREADOWNONLY (only an exec takes an orphan by its thread).
        self.threads = {500}
        line = self.only(self.play({300: self.b(), 500: self.o()}, codex={300: "background"}))
        self.assertEqual((line["session"], self.ticks(line)), (self.B, 40))

    def test_with_two_codex_sessions_it_is_nobodys(self):
        # Plant: S-GUESS (of several Codex sessions, one is taken to own the orphan).
        self.threads = {500}
        codex = {100: "own", 800: "own"}
        for _ in range(3):
            lines = self.play({100: self.e(), 500: self.o(), 800: self.f()}, codex=codex)
            self.assertEqual(self.tools_by(lines), {self.E: 0, self.F: 0})

    def test_it_stays_nobodys_once_only_one_is_left(self):
        # Plant: S-REFUSEFORGET (a refused orphan is looked at again at the next sample).
        self.threads = {500}
        self.play({100: self.e(), 500: self.o(), 800: self.f()}, codex={100: "own", 800: "own"})
        for _ in range(3):
            line = self.only(self.play({100: self.e(), 500: self.o()}, codex={100: "own"}))
            self.assertEqual((line["session"], self.ticks(line)), (self.E, 0))

    def test_the_refusal_is_the_processs_not_its_pids(self):
        # Plant: S-REFUSEDPID (the refusal kept by PID, so a later process of that PID has it).
        self.threads = {500}
        self.play({100: self.e(), 500: self.o(), 800: self.f()}, codex={100: "own", 800: "own"})
        self.play({100: self.e()}, codex={100: "own"})
        line = self.only(self.play({100: self.e(), 500: self.o(start=3000)}, codex={100: "own"}))
        self.assertEqual(self.ticks(line), 40)

    def test_a_refused_orphan_is_still_taken_by_the_process_tree(self):
        # Plant: S-REFUSEDNEVER (a refused process is never claimed, also as a live descendant).
        self.threads = {500}
        codex = {100: "own", 800: "own"}
        lines = self.play({100: self.e(), 200: self.tool(1), 500: self.o(), 800: self.f()}, codex=codex)
        self.assertEqual(self.tools_by(lines), {self.E: 1, self.F: 0})
        # Its new parent is E's tool, as under a subreaper.
        lines = self.play(
            {100: self.e(), 200: self.tool(1), 500: stat(200, 2000, 500, utime=40), 800: self.f()}, codex=codex
        )
        self.assertEqual(self.tools_by(lines), {self.E: 41, self.F: 0})

    def test_a_session_that_started_after_it_is_no_candidate(self):
        # Plant: S-THREADNOSTART (a Codex session that started after the orphan counted as one it
        # could be).
        self.threads = {500}
        codex = {100: "own", 800: "own"}
        lines = self.play({100: self.e(), 500: self.o(start=1100), 800: self.f()}, codex=codex)
        self.assertEqual(self.tools_by(lines), {self.E: 40, self.F: 0})

    def test_an_orphan_older_than_the_only_codex_session_is_nobodys(self):
        # Plant: S-THREADNOSTART (as above).
        self.threads = {500}
        lines = self.play({100: self.e(), 500: self.o(start=950), 700: self.c()}, matching=(700,), codex={100: "own"})
        self.assertEqual(self.tools_by(lines), {self.E: 0, self.C: 0})

    def test_with_no_candidate_it_is_looked_at_again(self):
        # Plant: S-NONEREFUSED (an orphan that no session could own is refused for good).
        self.threads = {500}
        orphan = self.o(start=1100)
        lines = self.play({500: orphan, 700: self.c(), 800: self.f()}, matching=(700,), codex={800: "own"})
        self.assertEqual(self.tools_by(lines), {self.C: 0, self.F: 0})
        # E, which started before the orphan, matches from this sample on.
        lines = self.play(
            {100: self.e(), 500: orphan, 700: self.c(), 800: self.f()}, matching=(700,), codex={100: "own", 800: "own"}
        )
        self.assertEqual(self.tools_by(lines), {self.C: 0, self.E: 40, self.F: 0})

    def test_a_claude_pid_that_names_nobody_leaves_it_to_the_thread(self):
        # Plant: S-NOBODYNOTHREAD (an orphan with any CLAUDE_PID is never given by its thread).
        self.threads = {500}
        self.named = {500: 999}
        line = self.only(self.play({100: self.e(), 500: self.o()}, codex={100: "own"}))
        self.assertEqual(self.ticks(line), 40)

    # --- CLAUDE_PID that names a Codex session ----------------------------------

    def test_a_claude_pid_that_names_a_codex_sessions_process_decides_as_before(self):
        # Plant: S-NAMEDCODEX (a CLAUDE_PID that names a process a Codex session holds is passed
        # over, so with two Codex sessions the orphan is refused).
        self.threads = {500}
        self.named = {500: 200}
        lines = self.play(
            {100: self.e(), 200: self.tool(10, pid_start=1500), 500: self.o(), 800: self.f()},
            codex={100: "own", 800: "own"},
        )
        self.assertEqual(self.tools_by(lines), {self.E: 50, self.F: 0})

    def test_a_claude_pid_never_names_a_codex_session_that_ended(self):
        # Plant: S-ENDEDCODEXNAMED (an ended Codex session named by a CLAUDE_PID).
        self.play({100: self.e(), 200: self.tool(10)}, codex={100: "own"})
        self.named = {500: 100}
        line = self.only(self.play({200: self.tool(10, ppid=1), 500: self.o()}))
        self.assertEqual((line.get("ended"), self.ticks(line)), (True, 10))

    # --- both, and CLAUDE_PID names a Claude Code session -----------------------

    def both(self, carried=True, thread=True, extra=None, extra_codex=None, orphan=2000):
        """C, B and the orphan O, which names C. With `carried`, B's CLAUDE_PID is C's too."""
        self.named = {500: 700}
        if carried:
            self.named[300] = 700
        self.threads = {500} if thread else set()
        procs = {300: self.b(), 500: self.o(start=orphan), 700: self.c()}
        procs.update(extra or {})
        codex = {300: "background"}
        codex.update(extra_codex or {})
        return self.tools_by(self.play(procs, matching=(700,), codex=codex))

    def test_it_is_claudes_when_no_background_program_has_that_claude_pid(self):
        # Plant: S-BOTHTOCODEX (an orphan with a CODEX_THREAD_ID is Codex's whatever the background
        # program carries).
        self.assertEqual(self.both(carried=False), {self.C: 40, self.B: 0})

    def test_it_is_the_shared_sessions_when_the_background_program_has_that_claude_pid(self):
        # Plant: S-BOTHTOCLAUDE (CLAUDE_PID decides alone, as in version 3).
        self.assertEqual(self.both(), {self.C: 0, self.B: 40})

    def test_with_no_thread_id_it_is_claudes(self):
        # Plant: S-NOTHREADNEEDED (the background program's CLAUDE_PID decides without a thread).
        self.assertEqual(self.both(thread=False), {self.C: 40, self.B: 0})

    def test_one_older_than_the_shared_session_is_claudes(self):
        # Plant: S-CARRIERNOSTART (the shared session takes an orphan that started before it).
        self.assertEqual(self.both(orphan=1050), {self.C: 40, self.B: 0})

    def test_a_terminals_claude_pid_is_not_a_background_programs(self):
        # Plant: S-TERMINALPIDS (a terminal's CLAUDE_PID kept beside the background programs').
        self.named = {500: 700, 300: 700}
        self.threads = {500}
        lines = self.play({300: self.b(), 500: self.o(), 700: self.c()}, matching=(700,), codex={300: "terminal"})
        self.assertEqual(self.tools_by(lines), {self.C: 40, self.B: 0})

    def test_the_claude_pid_is_kept_when_the_background_program_ends(self):
        # Plant: S-PIDSDROPPED (the CLAUDE_PID of a background program forgotten when it ends).
        self.named = {300: 700}
        codex = {100: "terminal", 300: "background"}
        term = stat(1, 1000, 100)
        self.play({100: term, 300: self.b(), 700: self.c()}, matching=(700,), codex=codex)
        self.play({100: term, 700: self.c()}, matching=(700,), codex={100: "terminal"})
        self.named[500] = 700
        self.threads = {500}
        lines = self.play({100: term, 500: self.o(), 700: self.c()}, matching=(700,), codex={100: "terminal"})
        self.assertEqual(self.tools_by(lines), {self.C: 0, self.E: 40})

    def test_the_shared_session_takes_it_when_it_has_ended(self):
        # Plant: S-BOTHLIVEONLY (only a live shared session takes it).
        command = stat(300, 1500, 600, utime=5)
        self.named = {300: 700}
        self.play({300: self.b(), 600: command, 700: self.c()}, matching=(700,), codex={300: "background"})
        self.named[500] = 700
        self.threads = {500}
        lines = self.play({500: self.o(), 600: stat(1, 1500, 600, utime=5), 700: self.c()}, matching=(700,))
        self.assertEqual(self.tools_by(lines), {self.C: 0, self.B: 45})

    def test_a_claude_session_that_has_ended_is_named_as_a_live_one_is(self):
        # Plant: S-BOTHENDEDCLAUDE (the thread is not looked at for an ended Claude Code session).
        self.named = {300: 700}
        self.play(
            {300: self.b(), 700: self.c(), 710: stat(700, 1500, 700, utime=3)},
            matching=(700,),
            codex={300: "background"},
        )
        self.named[500] = 700
        self.threads = {500}
        lines = self.play({300: self.b(), 500: self.o(), 710: stat(1, 1500, 700, utime=3)}, codex={300: "background"})
        self.assertEqual(self.tools_by(lines), {self.C: 3, self.B: 40})

    # --- another Codex inside that Claude Code session ----------------------------

    def test_it_is_nobodys_while_another_codex_runs_inside_that_claude_session(self):
        # Plant: S-NOOWNCHECK (a codex exec inside the Claude Code session not looked at).
        self.assertEqual(self.both(extra=self.inner(), extra_codex={720: "own"}), {self.C: 0, self.B: 0})
        for _ in range(3):
            self.assertEqual(self.both(), {self.C: 0, self.B: 0})

    def test_it_is_nobodys_when_one_ran_there_at_the_sample_before(self):
        # Plant: S-OWNNOWONLY (only the Codex processes of this sample are looked at).
        self.named = {300: 700}
        procs = {300: self.b(), 700: self.c()}
        procs.update(self.inner())
        self.play(procs, matching=(700,), codex={300: "background", 720: "own"})
        self.assertEqual(self.both(), {self.C: 0, self.B: 0})

    def test_one_that_ran_there_two_samples_before_does_not_count(self):
        # Plant: S-OWNEVER (a codex exec that ever ran inside the Claude Code session counts).
        self.named = {300: 700}
        procs = {300: self.b(), 700: self.c()}
        procs.update(self.inner())
        self.play(procs, matching=(700,), codex={300: "background", 720: "own"})
        self.play({300: self.b(), 700: self.c()}, matching=(700,), codex={300: "background"})
        self.assertEqual(self.both(), {self.C: 0, self.B: 40})

    def test_a_terminal_inside_that_claude_session_is_not_another_codex(self):
        # Plant: S-TERMINALCOUNTS (a terminal inside the Claude Code session counts as another
        # Codex).
        self.assertEqual(self.both(extra=self.inner(), extra_codex={720: "terminal"}), {self.C: 0, self.B: 40})

    def test_a_codex_that_claude_did_not_run_is_not_inside_it(self):
        # Plant: S-ANYOWN (any codex exec on the host counts as one inside the session).
        by = self.both(extra={800: self.f()}, extra_codex={800: "own"})
        self.assertEqual(by, {self.C: 0, self.B: 40, self.F: 0})

    # --- what is under a refused orphan -------------------------------------------

    def test_what_a_refused_orphan_starts_is_nobodys_too(self):
        # Plant: S-REFUSEDCHILD (a child of a refused orphan judged by its own environment alone).
        # Plant: S-REFUSEDPARENTONLY (only the child itself, and not what is further below).
        self.threads = {450, 500, 600}
        self.play({100: self.e(), 500: self.o(), 800: self.f()}, codex={100: "own", 800: "own"})
        self.play({100: self.e(), 500: self.o()}, codex={100: "own"})
        for _ in range(2):
            line = self.only(
                self.play(
                    {
                        100: self.e(),
                        500: self.o(),
                        600: stat(500, 3000, 600, utime=7),
                        450: stat(600, 3100, 450, utime=9),
                    },
                    codex={100: "own"},
                )
            )
            self.assertEqual((line["session"], self.ticks(line)), (self.E, 0))
        # Also once the orphan and its child are gone.
        line = self.only(self.play({100: self.e(), 450: stat(1, 3100, 450, utime=9)}, codex={100: "own"}))
        self.assertEqual(self.ticks(line), 0)

    # --- what is read of an environment -----------------------------------------

    def test_an_orphan_whose_claude_pid_could_not_be_read_is_nobodys(self):
        # Plant: S-ORPHANUNREAD (a CLAUDE_PID that could not be read counts as none, so the thread
        # alone decides).
        # Plant: S-UNREADASKED (it is read again at the next sample, when the Codex sessions that count
        # can be others).
        self.named, self.threads = {500: 700}, {500}
        procs = {100: self.e(), 500: self.o(), 700: self.c()}
        for unread in ({500}, set(), set()):
            self.unreadable = unread
            lines = self.play(procs, matching=(700,), codex={100: "own"})
            self.assertEqual(self.tools_by(lines), {self.E: 0, self.C: 0})
        self.assertEqual(self.environ_opens.count(500), 1)

    def test_nor_is_it_given_to_a_codex_seen_only_after_that(self):
        # Plant: S-ORPHANUNREAD (as above).
        # The process that becomes the codex exec is older than the orphan.
        self.named, self.threads = {500: 700}, {500}
        procs = {100: self.e(), 500: self.o(), 700: self.c()}
        self.unreadable = {500}
        self.play(procs, matching=(700,))
        self.unreadable = set()
        for _ in range(2):
            lines = self.play(procs, matching=(700,), codex={100: "own"})
            self.assertEqual(self.tools_by(lines), {self.E: 0, self.C: 0})

    def test_an_orphan_whose_thread_could_not_be_read_is_nobodys(self):
        # Plant: S-THREADUNREAD (a thread that could not be read counts as none).
        # Plant: S-THREADASKED (it is read again at the next sample).
        self.named = {300: 700, 500: 700}
        self.threads = {500}
        with mock.patch.object(self.module, "codex_thread_of", lambda pid: self.module.UNREAD):
            self.play({300: self.b(), 500: self.o(), 700: self.c()}, matching=(700,), codex={300: "background"})
        for _ in range(2):
            lines = self.play({300: self.b(), 500: self.o(), 700: self.c()}, matching=(700,), codex={300: "background"})
            self.assertEqual(self.tools_by(lines), {self.B: 0, self.C: 0})

    def test_no_thread_is_read_while_no_codex_session_is_held(self):
        # Plant: S-THREADALWAYS (the thread read of every process whose CLAUDE_PID is read).
        self.named = {600: 700}
        for _ in range(2):
            self.play({500: self.o(), 600: stat(1, 2000, 600), 700: self.c()}, matching=(700,))
        self.assertEqual(self.thread_reads, [])

    def test_no_thread_is_read_where_claude_pid_alone_decides(self):
        # Plant: S-THREADALWAYS (as above).
        # O names C, which no background program carries; P names a process of E's.
        self.named = {500: 700, 600: 200}
        lines = self.play(
            {100: self.e(), 200: self.tool(1, pid_start=1500), 500: self.o(), 600: stat(1, 2000, 600), 700: self.c()},
            matching=(700,),
            codex={100: "own"},
        )
        self.assertEqual(self.tools_by(lines), {self.E: 1, self.C: 40})
        self.assertEqual(self.thread_reads, [])

    def test_a_thread_is_read_once_a_process_and_only_of_one_tier_d_may_read(self):
        # Plant: S-THREADTWICE (the thread read again at each sample).
        # Plant: S-THREADOWNED (the thread read of a process tier D does not read).
        self.threads = set()
        for _ in range(3):
            self.play(
                {
                    100: self.e(),
                    200: self.tool(1),
                    500: self.o(),
                    600: self.o(start=500),
                    610: stat(1, 2000, 610, state=b"Z"),
                },
                codex={100: "own"},
            )
        self.assertEqual(self.thread_reads, [500])


class CodexCarriers(OrphanReadings):
    """Tier D, an orphan with a CODEX_THREAD_ID whose CLAUDE_PID names a Claude Code session: the Codex
    sessions that carry that CLAUDE_PID, and those whose own could not be read (the pins' change of
    step 1).

    Here O names C. E, where a case says it carries, is an own session outside C.
    """

    def judged(self, carriers=(), procs=None, codex=None):
        """One sample of C, O, E and `procs`, with those of `carriers` carrying C's PID."""
        self.named[500] = 700
        for pid in carriers:
            self.named[pid] = 700
        self.threads = {500}
        readings = {100: self.e(), 500: self.o(), 700: self.c()}
        readings.update(procs or {})
        kinds = {100: "own"}
        kinds.update(codex or {})
        return self.tools_by(self.play(readings, matching=(700,), codex=kinds))

    def test_an_own_session_that_carries_it_takes_the_orphan(self):
        # Plant: S-OWNNOTCARRIER (the CLAUDE_PID of a session that runs alone not read).
        for _ in range(2):
            self.assertEqual(self.judged(carriers=(100,)), {self.E: 40, self.C: 0})

    def test_with_two_carriers_it_is_nobodys_also_once_one_is_left(self):
        # Plant: S-TWOCARRIERS (of several sessions that carry it, one is taken).
        both = self.judged(carriers=(100, 300), procs={300: self.b()}, codex={300: "background"})
        self.assertEqual(both, {self.E: 0, self.B: 0, self.C: 0})
        for _ in range(3):
            self.assertEqual(self.judged(), {self.E: 0, self.C: 0})

    def test_a_carrier_and_a_codex_inside_that_claude_session_leave_it_nobodys(self):
        # Plant: S-NOOWNCHECK (a codex exec inside the Claude Code session not looked at).
        got = self.judged(carriers=(100,), procs=self.inner(), codex={720: "own"})
        self.assertEqual(got, {self.E: 0, self.C: 0})

    def test_an_environment_that_cannot_be_read_leaves_it_nobodys(self):
        # Plant: S-UNKNOWNASNONE (an environment that cannot be read counts as holding no
        # CLAUDE_PID).
        self.unreadable = {100}
        for _ in range(3):
            self.assertEqual(self.judged(), {self.E: 0, self.C: 0})

    def test_an_environment_that_comes_back_empty_is_unknown_too(self):
        # Plant: S-EMPTYASNONE (an empty environment counts as holding no CLAUDE_PID).
        self.empty = {100}
        for _ in range(3):
            self.assertEqual(self.judged(), {self.E: 0, self.C: 0})

    def test_a_carrier_beside_an_unknown_takes_nothing(self):
        # Plant: S-UNKNOWNPASSED (one carrier takes it whatever could not be read).
        self.unreadable = {800}
        got = self.judged(carriers=(100,), procs={800: self.f()}, codex={800: "own"})
        self.assertEqual(got, {self.E: 0, self.F: 0, self.C: 0})

    def test_an_unknown_stays_one_once_its_process_is_gone(self):
        # Plant: S-UNKNOWNDROPPED (what could not be read is forgotten when the process ends).
        self.unreadable = {300}
        term = stat(1, 1000, 100)
        self.play(
            {100: term, 300: self.b(), 700: self.c()}, matching=(700,), codex={100: "terminal", 300: "background"}
        )
        self.play({100: term, 700: self.c()}, matching=(700,), codex={100: "terminal"})
        self.named = {500: 700}
        self.threads = {500}
        lines = self.play({100: term, 500: self.o(), 700: self.c()}, matching=(700,), codex={100: "terminal"})
        self.assertEqual(self.tools_by(lines), {self.E: 0, self.C: 0})

    def test_a_read_that_failed_is_tried_again(self):
        # Plant: S-NORETRY (a CLAUDE_PID that could not be read is not asked for again).
        self.unreadable = {100}
        self.play({100: self.e(), 700: self.c()}, matching=(700,), codex={100: "own"})
        self.unreadable = set()
        self.assertEqual(self.judged(carriers=(100,)), {self.E: 40, self.C: 0})

    def test_a_read_that_found_none_is_not_made_again(self):
        # Plant: S-REREAD (the CLAUDE_PID of a session's own process read at every sample).
        reads = []
        for _ in range(3):
            self.play({100: self.e(), 700: self.c()}, matching=(700,), codex={100: "own"})
            reads.append(self.environ_opens.count(100))
        self.assertGreater(reads[0], 0, "It was not read")
        self.assertEqual(reads, [reads[0]] * 3)

    def test_a_terminals_environment_is_not_read(self):
        # Plant: S-TERMINALPIDS (a terminal's CLAUDE_PID kept beside the background programs').
        self.unreadable = {300}
        self.named = {500: 700}
        self.threads = {500}
        lines = self.play({300: self.b(), 500: self.o(), 700: self.c()}, matching=(700,), codex={300: "terminal"})
        self.assertEqual(self.tools_by(lines), {self.C: 40, self.B: 0})
        self.assertNotIn(300, self.environ_opens)

    def later(self, carriers=(), unreadable=()):
        """A codex exec that started after the orphan, beside E."""
        self.unreadable = set(unreadable)
        return self.judged(carriers=carriers, procs={800: stat(1, 2500, 800)}, codex={800: "own"})

    def test_a_session_that_started_after_the_orphan_is_no_carrier(self):
        # Plant: S-CARRIERNOSTART (a session that started after the orphan counted as a carrier, or
        # as an unknown).
        self.assertEqual(self.later(carriers=(800,)), {self.E: 0, "800-2500": 0, self.C: 40})

    def test_a_session_that_started_after_the_orphan_is_no_unknown(self):
        # Plant: S-CARRIERNOSTART (as above).
        self.assertEqual(self.later(unreadable=(800,)), {self.E: 0, "800-2500": 0, self.C: 40})

    def test_a_process_of_it_that_started_after_the_orphan_carries_nothing(self):
        # Plant: S-CARRIERSESSIONSTART (the start of the session looked at, and not of the process that
        # carries it).
        self.named = {300: 700, 500: 700}
        self.threads = {500}
        lines = self.play(
            {100: stat(1, 950, 100), 300: stat(1, 2500, 300), 500: self.o(), 700: self.c()},
            matching=(700,),
            codex={100: "terminal", 300: "background"},
        )
        self.assertEqual(self.tools_by(lines), {"100-950": 0, self.C: 40})

    def test_nor_is_such_a_process_an_unknown(self):
        # Plant: S-CARRIERSESSIONSTART (as above).
        self.named, self.unreadable = {500: 700}, {300}
        self.threads = {500}
        lines = self.play(
            {100: stat(1, 950, 100), 300: stat(1, 2500, 300), 500: self.o(), 700: self.c()},
            matching=(700,),
            codex={100: "terminal", 300: "background"},
        )
        self.assertEqual(self.tools_by(lines), {"100-950": 0, self.C: 40})

    def test_beside_a_carrier_such_a_process_is_no_unknown_either(self):
        # Plant: S-UNKNOWNANYSTART (a process of the carrier's that started after the orphan, and whose
        # own could not be read, makes the orphan nobody's).
        self.named, self.unreadable = {300: 700, 500: 700}, {400}
        self.threads = {500}
        lines = self.play(
            {300: self.b(), 400: stat(1, 2500, 400), 500: self.o(), 700: self.c()},
            matching=(700,),
            codex={300: "background", 400: "background"},
        )
        self.assertEqual(self.tools_by(lines), {self.B: 40, self.C: 0})

    def test_an_ended_session_that_carries_it_and_has_work_left_takes_it(self):
        # Plant: S-CARRIERLIVEONLY (only a live Codex session takes an orphan it carries).
        self.named = {100: 700}
        self.play({100: self.e(), 200: self.tool(10), 700: self.c()}, matching=(700,), codex={100: "own"})
        self.named[500] = 700
        self.threads = {500}
        lines = self.play({200: self.tool(10, ppid=1), 500: self.o(), 700: self.c()}, matching=(700,))
        self.assertEqual(self.tools_by(lines), {self.E: 50, self.C: 0})

    def test_what_a_session_leaves_is_judged_at_the_sample_that_finds_it_ended(self):
        # Plant: S-CARRIERDROPPED (an ended Codex session with nothing left forgotten before the
        # orphans are looked at).
        self.named = {100: 700}
        self.play({100: self.e(), 700: self.c()}, matching=(700,), codex={100: "own"})
        self.named[500] = 700
        self.threads = {500}
        lines = self.play({500: self.o(), 700: self.c()}, matching=(700,))
        self.assertEqual(self.tools_by(lines), {self.E: 40, self.C: 0})


NO_CODEX_V3 = r"""[
[{"kind": "session", "seq": 1, "session": "100-1000", "cwd": "/made-up/a", "self": {"cpu_s": 0.7,
    "pss_kib": 300, "rss_kib": 200}, "tools": {"cpu_s": 6.9, "pss_kib": 2130, "rss_kib": 1420,
    "procs": 3, "departed_cpu_s": 0.0, "orphan_procs": 0},
    "transcript_id": "11111111-2222-4333-8444-555555555555"},
 {"kind": "session", "seq": 1, "session": "500-1200", "cwd": "/made-up/b", "self": {"cpu_s": 0.11,
    "pss_kib": 1500, "rss_kib": 1000}, "tools": {"cpu_s": 0.05, "pss_kib": 1530, "rss_kib": 1020,
    "procs": 1, "departed_cpu_s": 0.0, "orphan_procs": 0}}],
[{"kind": "session", "seq": 2, "session": "100-1000", "cwd": "/made-up/a", "self": {"cpu_s": 0.7,
    "pss_kib": 300, "rss_kib": 200}, "tools": {"cpu_s": 7.75, "pss_kib": 3900, "rss_kib": 2600,
    "procs": 3, "departed_cpu_s": 0.0, "orphan_procs": 1},
    "transcript_id": "11111111-2222-4333-8444-555555555555"},
 {"kind": "session", "seq": 2, "session": "500-1200", "cwd": "/made-up/b", "self": {"cpu_s": 0.13,
    "pss_kib": 1500, "rss_kib": 1000}, "tools": {"cpu_s": 0.09, "pss_kib": 1530, "rss_kib": 1020,
    "procs": 1, "departed_cpu_s": 0.0, "orphan_procs": 0}}],
[{"kind": "session", "seq": 3, "session": "300-3000", "cwd": "/made-up/n", "self": {"cpu_s": 0.9,
    "pss_kib": 900, "rss_kib": 600}, "tools": {"cpu_s": 0.0, "pss_kib": 0, "rss_kib": 0,
    "procs": 0, "departed_cpu_s": 0.0, "orphan_procs": 0}},
 {"kind": "session", "seq": 3, "session": "500-1200", "cwd": "/made-up/b", "self": {"cpu_s": 0.15,
    "pss_kib": 1500, "rss_kib": 1000}, "tools": {"cpu_s": 0.09, "pss_kib": 0, "rss_kib": 0,
    "procs": 0, "departed_cpu_s": 0.09, "orphan_procs": 0}},
 {"kind": "session", "seq": 3, "session": "100-1000", "cwd": "/made-up/a", "ended": true,
    "self": {"cpu_s": 0.7, "pss_kib": 0, "rss_kib": 0}, "tools": {"cpu_s": 8.0, "pss_kib": 3000,
    "rss_kib": 2000, "procs": 2, "departed_cpu_s": 4.25, "orphan_procs": 2},
    "transcript_id": "11111111-2222-4333-8444-555555555555"}],
[{"kind": "session", "seq": 4, "session": "300-3000", "cwd": "/made-up/n", "self": {"cpu_s": 0.95,
    "pss_kib": 900, "rss_kib": 600}, "tools": {"cpu_s": 0.0, "pss_kib": 0, "rss_kib": 0,
    "procs": 0, "departed_cpu_s": 0.0, "orphan_procs": 0}},
 {"kind": "session", "seq": 4, "session": "500-1200", "cwd": "/made-up/b", "self": {"cpu_s": 0.17,
    "pss_kib": 1500, "rss_kib": 1000}, "tools": {"cpu_s": 0.09, "pss_kib": 0, "rss_kib": 0,
    "procs": 0, "departed_cpu_s": 0.09, "orphan_procs": 0}},
 {"kind": "session", "seq": 4, "session": "100-1000", "cwd": "/made-up/a", "ended": true,
    "self": {"cpu_s": 0.7, "pss_kib": 0, "rss_kib": 0}, "tools": {"cpu_s": 8.15, "pss_kib": 3000,
    "rss_kib": 2000, "procs": 2, "departed_cpu_s": 4.25, "orphan_procs": 2},
    "transcript_id": "11111111-2222-4333-8444-555555555555"}],
[{"kind": "session", "seq": 5, "session": "300-3000", "cwd": "/made-up/n", "self": {"cpu_s": 0.99,
    "pss_kib": 900, "rss_kib": 600}, "tools": {"cpu_s": 0.0, "pss_kib": 0, "rss_kib": 0,
    "procs": 0, "departed_cpu_s": 0.0, "orphan_procs": 0}},
 {"kind": "session", "seq": 5, "session": "500-1200", "cwd": "/made-up/b", "self": {"cpu_s": 0.19,
    "pss_kib": 1500, "rss_kib": 1000}, "tools": {"cpu_s": 0.09, "pss_kib": 0, "rss_kib": 0,
    "procs": 0, "departed_cpu_s": 0.09, "orphan_procs": 0}}],
[{"kind": "session", "seq": 6, "session": "500-1200", "cwd": "/made-up/b", "self": {"cpu_s": 0.21,
    "pss_kib": 1500, "rss_kib": 1000}, "tools": {"cpu_s": 0.09, "pss_kib": 0, "rss_kib": 0,
    "procs": 0, "departed_cpu_s": 0.09, "orphan_procs": 0}}]
]"""


class NoCodexHost(CodexBase):
    """A host with no Codex: its session lines are version 3's, plus "agent" alone.

    The expected lines were made by agentspace-sample 3 itself over these samples, "t" left out.
    """

    def samples(self):
        """(procs, matching, {pid: CLAUDE_PID}, {pid: transcript}) a sample: a session with a tool and
        a claude under it, a second session, a reaped child, an orphan that names the first, its end,
        the nested claude as a session, and its end."""
        s = lambda cutime=100: stat(1, 1000, 100, utime=50, stime=20, cutime=cutime, cstime=30)
        other = lambda utime: stat(1, 1200, 500, utime=utime, stime=1)
        child = lambda utime: stat(500, 1250, 500, utime=utime)
        nested = lambda ppid, utime: stat(ppid, 3000, 300, utime=utime)
        orphan = lambda utime: stat(1, 2500, 800, utime=utime)
        ids = {100: ID_ONE}
        return [
            (
                {
                    100: s(),
                    200: stat(100, 2000, 100, utime=300),
                    210: stat(100, 2100, 100, utime=200),
                    300: nested(200, 60),
                    500: other(10),
                    510: child(5),
                },
                (100, 300, 500),
                {},
                ids,
            ),
            (
                {
                    100: s(315),
                    200: stat(100, 2000, 100, utime=310),
                    300: nested(200, 80),
                    500: other(12),
                    510: child(9),
                    800: orphan(40),
                },
                (100, 300, 500),
                {800: 100},
                ids,
            ),
            (
                {200: stat(1, 2000, 100, utime=320), 300: nested(200, 90), 500: other(14), 800: orphan(55)},
                (300, 500),
                {800: 100},
                ids,
            ),
            (
                {200: stat(1, 2000, 100, utime=330), 300: nested(200, 95), 500: other(16), 800: orphan(60)},
                (300, 500),
                {800: 100},
                ids,
            ),
            ({300: nested(1, 99), 500: other(18)}, (300, 500), {}, ids),
            ({500: other(20)}, (500,), {}, ids),
        ]

    def test_its_session_lines_are_version_3s_with_agent_alone_added(self):
        # Plant: S-SHAREDFALSE (every line carries "shared": false).
        # Plant: S-CLAUDECHANGED (a Claude Code session's tools no longer hold what its own process
        # had reaped).
        got = []
        for procs, matching, named, transcripts in self.samples():
            self.named, self.transcripts = named, transcripts
            self.cwds = {100: "/made-up/a", 300: "/made-up/n", 500: "/made-up/b"}
            lines = self.play(procs, matching=matching)
            for line in lines:
                self.assertEqual(line.pop("agent", None), "claude")
                del line["t"]
            got.append(lines)
        expected = json.loads(NO_CODEX_V3)
        self.assertEqual(got, expected)
        self.assertEqual(
            [[list(line) for line in lines] for lines in got], [[list(line) for line in lines] for lines in expected]
        )
        self.assertEqual(self.thread_reads, [])

    def test_the_default_match_is_version_3s(self):
        # Plant: S-MATCHCHANGED (codex added to the default --match).
        self.assertEqual(self.module.DEFAULT_MATCH, VERSION_3_MATCH)
        self.assertEqual(self.module.parse_start(["run"])["match"], VERSION_3_MATCH)


class CodexScan(unittest.TestCase):
    """What scan() matches and calls Codex's, over a stand-in for the process readings.

    RFC 2119 keywords; the capitals are load-bearing. No process of this host is read: the listing of
    /proc and every file under a /proc/<pid> are the case's own.
    """

    CLAUDE, EXEC, SERVER, TERMINAL, SANDBOX, VERSION_ONE = 4001, 4002, 4003, 4004, 4005, 4006
    RESUME, HELPER, SHELL, NODE, PROMPT = 4007, 4008, 4009, 4010, 4011
    TABLE = {
        CLAUDE: ["/made-up/bin/claude"],
        EXEC: ["/made-up/bin/codex", "exec", "do it"],
        SERVER: ["/made-up/bin/codex", "app-server", "--listen", "unix://"],
        TERMINAL: ["codex"],
        SANDBOX: ["codex", "sandbox", "-P", "agentspace", "--", "ls"],
        VERSION_ONE: ["codex", "--version"],
        RESUME: ["codex", "resume", "--last"],
        HELPER: ["/made-up/bin/codex-code-mode-host"],
        SHELL: ["bash", "-c", "codex exec x"],
        NODE: ["node", "/made-up/codex.js", "exec"],
        PROMPT: ["codex", "exec the plan"],
    }

    def setUp(self):
        self.module = load_sampler_module()
        self.folder = tempfile.mkdtemp(prefix="asample-scan-")
        self.addCleanup(shutil.rmtree, self.folder, True)
        self.table = {}
        self.opened = []
        real_open, real_os_open = builtins.open, os.open
        real_listdir = os.listdir
        stand_in = re.compile(r"/proc/(\d+)(/.*)?")

        def moved(path):
            m = stand_in.fullmatch(path) if isinstance(path, str) else None
            if m is None:
                return path
            if m.group(2) == "/cmdline":
                self.opened.append(int(m.group(1)))
            return self.folder + path

        def listdir(path="."):
            if path == "/proc":
                return [str(pid) for pid in self.table] + ["meminfo", "self"]
            return real_listdir(moved(path))

        for target, name, stand in (
            (builtins, "open", lambda p, *a, **k: real_open(moved(p), *a, **k)),
            (io, "open", lambda p, *a, **k: real_open(moved(p), *a, **k)),
            (os, "open", lambda p, *a, **k: real_os_open(moved(p), *a, **k)),
            (os, "listdir", listdir),
        ):
            patcher = mock.patch.object(target, name, stand)
            patcher.start()
            self.addCleanup(patcher.stop)

    def put(self, table):
        """Writes the readings of these processes, each a child of PID 1."""
        self.table = dict(table)
        shutil.rmtree(os.path.join(self.folder, "proc"), ignore_errors=True)
        for pid, argv in table.items():
            folder = "%s/proc/%d" % (self.folder, pid)
            os.makedirs(folder)
            fields = ["S", "1", str(pid), str(pid)] + ["0"] * 15 + [str(1000 + pid)] + ["0"] * 25
            with open(folder + "/stat", "w") as f:
                f.write("%d (made up) %s\n" % (pid, " ".join(fields)))
            with open(folder + "/cmdline", "wb") as f:
                f.write(b"".join(arg.encode() + b"\0" for arg in argv))

    def scan(self, match=VERSION_3_MATCH):
        """scan() of a sampler with this --match: the matching PIDs, and Sampler.codex."""
        sampler = self.module.Sampler(
            {
                "run": "scan",
                "interval_s": 1,
                "for_s": 60,
                "match": match,
                "folder": "/nonexistent-in-process",
                "starter_pid": 0,
                "starter_ticks": 0,
            }
        )
        sampler.pid = 0
        del self.opened[:]
        procs, _, matching = sampler.scan()
        self.assertEqual(sorted(procs), sorted(self.table))
        return matching, sampler.codex, sampler

    def test_the_default_match_takes_the_three_kinds_and_claude(self):
        # Plant: S-SCANNOCODEX (under the default --match no Codex process matches).
        # Plant: S-SCANSHORT (a short command matches under the default --match).
        self.put(self.TABLE)
        matching, codex, _ = self.scan()
        kinds = {
            self.EXEC: "own",
            self.SERVER: "background",
            self.TERMINAL: "terminal",
            self.RESUME: "terminal",
            self.PROMPT: "terminal",
        }
        self.assertEqual(matching, set(kinds) | {self.CLAUDE})
        self.assertEqual(codex, kinds)

    def test_a_short_command_alone_matches_nothing(self):
        # Plant: S-SCANSHORT (as above).
        self.put({self.SANDBOX: self.TABLE[self.SANDBOX], self.VERSION_ONE: self.TABLE[self.VERSION_ONE]})
        matching, codex, _ = self.scan()
        self.assertEqual((matching, codex), (set(), {}))

    def test_a_match_of_the_users_own_takes_only_what_it_matches(self):
        # Plant: S-SCANBESIDE (Codex matched beside a --match of the user's own).
        self.put(self.TABLE)
        matching, codex, _ = self.scan(r"claude|resume --last")
        self.assertEqual(matching, {self.CLAUDE, self.RESUME})
        self.assertEqual(codex, {self.RESUME: "terminal"})

    def test_a_short_command_that_the_users_match_takes_is_a_session_of_its_own(self):
        # Plant: S-SCANSHORTCLAUDE (a short command the user's --match takes is Claude Code's).
        self.put(self.TABLE)
        matching, codex, _ = self.scan(r"codex (sandbox|--version)")
        self.assertEqual(matching, {self.SANDBOX, self.VERSION_ONE})
        self.assertEqual(codex, {self.SANDBOX: "own", self.VERSION_ONE: "own"})

    def test_a_command_line_is_read_once(self):
        # Plant: S-CMDLINETWICE (the command line read again for its arguments).
        self.put(self.TABLE)
        self.scan()
        self.assertEqual(sorted(self.opened), sorted(self.table))

    def test_the_codex_processes_are_those_of_the_last_scan(self):
        # Plant: S-CODEXSTALE (Sampler.codex not emptied between scans, so a PID that another
        # process now has stays Codex's).
        self.put({self.EXEC: self.TABLE[self.EXEC]})
        matching, codex, sampler = self.scan()
        self.assertEqual(codex, {self.EXEC: "own"})
        self.put({self.EXEC: self.TABLE[self.CLAUDE]})
        matching = sampler.scan()[2]
        self.assertEqual((matching, sampler.codex), ({self.EXEC}, {}))


class CodexThreadOf(unittest.TestCase):
    """codex_thread_of over the environment of a real child of the case's own, made up whole.

    RFC 2119 keywords; the capitals are load-bearing. A case reports by name, and never prints a value.
    """

    def setUp(self):
        self.module = load_sampler_module()
        self.made_up = str(uuid.uuid4())

    def ask(self, env):
        """What codex_thread_of says of a process started with exactly this environment."""
        child = subprocess.Popen(
            [STANDIN_PYTHON, "-c", "import sys; print(1, flush=True); sys.stdin.read()"],
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        try:
            # Popen can return before the child's environment is there to read, and a read of none
            # would pass every case that expects no thread.
            self.assertEqual(child.stdout.readline(), b"1\n", "The child did not run")  # pyright: ignore[reportOptionalMemberAccess]  # It was started with pipes
            return self.module.codex_thread_of(child.pid)
        finally:
            child.stdin.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with pipes
            child.stdout.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with pipes
            child.kill()
            child.wait()

    def test_a_uuid_is_a_thread_wherever_the_variable_is(self):
        # Plant: S-THREADFIRSTONLY (the variable found only at the start of the environment).
        # Plant: S-THREADNOTFIRST (the variable found only after another).
        with self.subTest(place="first"):
            self.assertIs(self.ask({"CODEX_THREAD_ID": self.made_up, "OTHER": "x"}), True)
        with self.subTest(place="later"):
            self.assertIs(self.ask({"OTHER": "x", "CODEX_THREAD_ID": self.made_up}), True)

    def test_a_value_that_is_not_a_whole_uuid_is_no_thread(self):
        # Plant: S-THREADANY (any value of the variable counts).
        # Plant: S-THREADPREFIX (the value matched from its start alone).
        for name, value in (
            ("Not a UUID", "not-a-uuid"),
            ("Empty", ""),
            ("Short", self.made_up[:-1]),
            ("Text after", self.made_up + "x"),
            ("Newline after", self.made_up + "\n"),
            ("Text before", "x" + self.made_up),
            ("No dashes", self.made_up.replace("-", "")),
        ):
            with self.subTest(value=name):
                self.assertIs(self.ask({"CODEX_THREAD_ID": value}), False)

    def test_a_name_that_only_ends_in_codex_thread_id_is_no_thread(self):
        # Plant: S-THREADSUBSTR (the name found anywhere, not at a variable's start).
        self.assertIs(self.ask({"OTHER": "x", "NOT_CODEX_THREAD_ID": self.made_up}), False)

    def test_no_variable_is_no_thread(self):
        # Plant: S-THREADTRUE (every process has a thread).
        self.assertIs(self.ask({"OTHER": self.made_up}), False)

    def test_a_process_that_is_gone_is_not_known(self):
        # Plant: S-THREADRAISES (an environment that cannot be read raises).
        child = subprocess.Popen([STANDIN_PYTHON, "-c", "pass"], env={})
        child.wait()
        try:
            said = self.module.codex_thread_of(child.pid)
        except BaseException as exc:
            self.fail("It raised %s, and MUST give UNREAD" % type(exc).__name__)
        self.assertTrue(said is self.module.UNREAD, "An environment that is gone was given an answer")

    def long(self, before, name, value):
        """An environment with `name` after this many bytes, which no one variable may hold."""
        env = {}
        while before > 0:
            size = min(before, 50000)
            if 0 < before - size < 10:
                size -= 10
            key = "F%d" % len(env)
            env[key] = "x" * (size - len(key) - 2)
            before -= size
        env[name] = value
        return env

    def test_what_lies_past_the_part_that_is_read_is_not_known(self):
        # Plant: S-PASTBOUND (a variable past the bound counts as not there).
        most = self.module.ENVIRON_MAX
        self.assertIs(self.ask(self.long(most - 200, "CODEX_THREAD_ID", self.made_up)), True)
        for past in (0, 5000):
            said = self.ask(self.long(most + past, "CODEX_THREAD_ID", self.made_up))
            self.assertTrue(said is self.module.UNREAD, "%d bytes past the bound" % past)

    def test_a_value_the_bound_cuts_is_not_known(self):
        # Plant: S-CUTVALUE (a CLAUDE_PID cut short by the bound taken for a whole one).
        ask, self.module.codex_thread_of = self.ask, self.module.claude_pid_of
        most, name = self.module.ENVIRON_MAX, len("CLAUDE_PID=")
        self.assertEqual(ask(self.long(most - name - 5, "CLAUDE_PID", "1234")), 1234)
        for digits in (1, 3):
            said = ask(self.long(most - name - digits, "CLAUDE_PID", "1234"))
            self.assertTrue(said is self.module.UNREAD, "%d digits read" % digits)


# A stand-in for an agent's process, whose program name is set by the case. It runs what its orders
# folder says, reaps what ends, and ends when told. STANDIN_NAME names its files, and STANDIN_OWN_CPU
# is what it first burns itself.
STANDIN_AGENT_CODE = r"""
import json, os, subprocess, time
orders = os.environ["STANDIN_ORDERS"]
name = os.environ["STANDIN_NAME"]
own = float(os.environ.pop("STANDIN_OWN_CPU", "0"))
while time.process_time() < own:
    pass
with open(os.path.join(orders, name + ".new"), "w") as f:
    f.write(str(os.getpid()))
os.replace(os.path.join(orders, name + ".new"), os.path.join(orders, name + ".pid"))
seen = set()
kids = []
while os.path.isdir(orders) and not os.path.exists(os.path.join(orders, name + ".quit")):
    for entry in sorted(os.listdir(orders)):
        if entry.startswith(name + ".order.") and entry not in seen:
            seen.add(entry)
            with open(os.path.join(orders, entry)) as f:
                spec = json.load(f)
            env = dict(os.environ, **spec["env"])
            kids.append(subprocess.Popen(
                spec["argv"], executable=spec.get("executable"), cwd=spec.get("cwd"), env=env,
                start_new_session=spec.get("new_session", False)))
    kids = [k for k in kids if k.poll() is None]
    time.sleep(0.05)
os._exit(0)
"""


class Agents:
    """The stand-ins of one scenario. Each runs STANDIN_PYTHON under a program name in a folder of the
    case's own that carries a token, which the sampler's --match takes."""

    def __init__(self, h):
        self.h = h
        self.token = "standin-%s" % uuid.uuid4().hex[:12]
        self.match = re.escape(self.token)
        self.folder = os.path.join(h.tmp, self.token)
        self.orders = os.path.join(h.tmp, "orders-" + uuid.uuid4().hex[:8])
        os.makedirs(self.folder)
        os.makedirs(self.orders)
        # The command word is argv[1], so the script of that name is what the interpreter runs.
        for word in ("exec", "resume", "app-server", "run"):
            with open(os.path.join(self.folder, word), "w") as f:
                f.write(STANDIN_AGENT_CODE)
        self.procs = {}  # The test's own children, by name.
        self.exes = {}
        self.pids = {}
        self.count = 0
        # A test run inside an agent's session inherits its variables, which MUST NOT reach a
        # stand-in: only a case that plants one sets it.
        self.env = {k: v for k, v in os.environ.items() if k not in ("CLAUDE_PID", "CODEX_THREAD_ID")}

    def spec(self, name, program, args, own_cpu=0.0) -> dict[str, Any]:  # Any: what Popen takes
        """What starts a stand-in: its command line, its interpreter and its environment."""
        return {
            "argv": [os.path.join(self.folder, program)] + list(args),
            "executable": STANDIN_PYTHON,
            "cwd": self.folder,
            "env": {"STANDIN_ORDERS": self.orders, "STANDIN_NAME": name, "STANDIN_OWN_CPU": str(own_cpu)},
        }

    def start(self, name, program, args, own_cpu=0.0):
        """Starts a stand-in as the test's own child, leading its own session."""
        spec = self.spec(name, program, args, own_cpu)
        errors = os.path.join(self.h.tmp, "err-%s-%s" % (self.token, name))
        with open(errors, "wb") as err:
            proc = subprocess.Popen(
                spec["argv"],
                executable=spec["executable"],
                cwd=spec["cwd"],
                env=dict(self.env, **spec["env"]),
                start_new_session=True,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=err,
            )
        self.h.standins.append((name, proc, errors))
        self.h.addCleanup(proc.wait)
        self.h.pids.append(proc.pid)
        self.procs[name] = proc
        return self.started(name)

    def started(self, name):
        """Waits for a stand-in's PID, notes its interpreter, and has tearDown kill it."""
        path = os.path.join(self.orders, name + ".pid")

        def read():
            try:
                with open(path) as f:
                    return int(f.read())
            except (OSError, ValueError):
                return None

        pid = wait_for(read, HANG_S)
        self.h.assertIsNotNone(pid, "The stand-in %s did not start" % name)
        self.h.pids.append(pid)
        self.pids[name] = pid
        self.exes[name] = os.path.basename(os.readlink("/proc/%d/exe" % pid))
        return pid

    def order(self, name, spec):
        """Asks a stand-in to start a process. The order is written under a name that does not begin
        as an order's does, so that the stand-in never reads one that is not whole."""
        self.count += 1
        order = "%s.order.%03d" % (name, self.count)
        unfinished = os.path.join(self.orders, "new." + order)
        with open(unfinished, "w") as f:
            json.dump(dict(spec, env=spec.get("env", {})), f)
        os.replace(unfinished, os.path.join(self.orders, order))

    def burner(self, name, tag):
        """Has a stand-in start a metered burner as its own child."""
        script, base = self.h.burner_base(tag)
        self.order(name, {"argv": [STANDIN_PYTHON, script, base, "plain"]})
        return self.h.burner_started(Burner(base))

    def spawn_env(self, name, code, env, *args):
        """As Stub.spawn_env: has a stand-in run code, and returns the marker path it writes."""
        marker = os.path.join(self.orders, "marker-%d" % (self.count + 1))
        self.order(name, {"argv": [STANDIN_PYTHON, "-c", code, marker] + [str(a) for a in args], "env": env})
        return marker

    def quit(self, name):
        with open(os.path.join(self.orders, name + ".quit"), "w"):
            pass

    def left(self):
        """The names of the stand-ins still running."""
        return sorted(name for name, pid in self.pids.items() if not self.h.gone(pid))


class CodexScenario(ScenarioBase):
    """A codex exec stand-in, and a terminal, the background program it starts and a claude stand-in at
    once, under a running sampler, with a burner under each. The burners then hold, and the terminal
    quits while its burner lives on."""

    run_name = "codex"
    TERMINAL_CPU = 0.6

    @classmethod
    def play(cls, h):
        run = cls.run_name
        agents = Agents(h)
        agents.start("exec", "codex", ["exec"])
        agents.start("terminal", "codex", ["resume"], own_cpu=cls.TERMINAL_CPU)
        server = agents.spec("server", "codex", ["app-server", "--listen", "unix://"])
        agents.order("terminal", dict(server, new_session=True))
        agents.started("server")
        agents.start("claude", "claude", ["run"])
        burners = {name: agents.burner(name, name) for name in ("exec", "terminal", "server", "claude")}
        cls.exes = dict(agents.exes)
        cls.pids = dict(agents.pids)
        cls.ticks = {name: start_ticks_of(pid) for name, pid in agents.pids.items()}
        h.start(run, "--interval", "1", "--for", "10m", "--match", agents.match)
        for burner in burners.values():
            h.assertTrue(wait_for(lambda: burner.used() >= 1.0, HANG_S), "A burner did not burn")
        cls.used = {name: burner.hold() for name, burner in burners.items()}
        cls.before = cls.sample_of(h, run)
        agents.quit("terminal")
        agents.procs["terminal"].wait(timeout=HANG_S)
        cls.after = cls.sample_of(h, run)
        for name in ("exec", "server", "claude"):
            agents.quit(name)
        for burner in burners.values():
            burner.end()
        cls.all_gone = wait_for(lambda: not agents.left() and all(h.gone(b.pid()) for b in burners.values()), HANG_S)

    @classmethod
    def sample_of(cls, h, run):
        """The session lines of one sample whose scan began after this call."""
        seq = h.wait_fresh_session(run)["seq"]
        h.wait_session(run, lambda s: s["seq"] > seq)  # So the sample before is written whole.
        return [s for s in h.sessions(run) if s["seq"] == seq]

    def setUp(self):
        super().setUp()
        self.assertEqual(
            {name: exe.startswith("python3") for name, exe in self.exes.items()},
            dict.fromkeys(("exec", "terminal", "server", "claude"), True),
        )

    def lines_of(self, lines):
        """The sample's lines as (exec, shared, claude)."""
        kinds = [(s.get("agent"), s.get("shared")) for s in lines]
        self.assertEqual(sorted(kinds, key=str), sorted([("codex", None), ("codex", True), ("claude", None)], key=str))
        by = dict(zip(kinds, lines, strict=True))
        return by[("codex", None)], by[("codex", True)], by[("claude", None)]

    def name_of(self, name):
        return "%d-%d" % (self.pids[name], self.ticks[name])

    def test_there_are_three_sessions_each_with_its_own_burner(self):
        # Plant: S-AGENTCLAUDE (every line's agent is "claude").
        # Plant: S-SHAREDSPLIT (the terminal and the background program two sessions).
        exec_line, shared, claude = self.lines_of(self.before)
        self.assertEqual(exec_line["session"], self.name_of("exec"))
        self.assertEqual(shared["session"], self.name_of("terminal"))
        self.assertEqual(claude["session"], self.name_of("claude"))
        self.assertEqual((shared["cwd"], exec_line["cwd"] != ""), ("", True))
        for line, used in (
            (exec_line, self.used["exec"]),
            (claude, self.used["claude"]),
            (shared, self.used["terminal"] + self.used["server"]),
        ):
            self.h.assert_cpu_counted(line["tools"]["cpu_s"], used, used)
        self.assertGreaterEqual(shared["self"]["cpu_s"], self.TERMINAL_CPU - CPU_UNDER_S)
        self.assertTrue(self.all_gone, "A stand-in or a burner was still running")

    def test_the_terminal_quits_and_the_shared_session_goes_on(self):
        # Plant: S-SHAREDKEYLIVE (the session is live only while the process that names it is).
        # Plant: S-SELFFALLS (the CPU of a process of the session that ends is not kept in self).
        _, before, _ = self.lines_of(self.before)
        exec_line, after, claude = self.lines_of(self.after)
        self.assertEqual(after["session"], before["session"])
        self.assertNotIn("ended", after)
        self.assertGreaterEqual(after["self"]["cpu_s"], before["self"]["cpu_s"])
        self.assertGreaterEqual(after["tools"]["cpu_s"], before["tools"]["cpu_s"])
        used = self.used["terminal"] + self.used["server"]
        self.h.assert_cpu_counted(after["tools"]["cpu_s"], used, used)
        self.assertGreaterEqual(after["tools"]["orphan_procs"], 1)
        self.h.assert_cpu_counted(exec_line["tools"]["cpu_s"], self.used["exec"], self.used["exec"])
        self.h.assert_cpu_counted(claude["tools"]["cpu_s"], self.used["claude"], self.used["claude"])


class CodexThreadScenario(ScenarioBase):
    """A codex exec stand-in runs a shell that leads a new session and ends at once, leaving a burning
    orphan whose environment holds a made-up CODEX_THREAD_ID and a canary. As ClaudePidScenario, the
    sampler runs on past the orphan's end with its journal socket bound, so every place a byte of that
    environment could go is read."""

    run_name = "codexthread"
    canary_name = "AGENTSPACE_TEST_CANARY"

    @classmethod
    def play(cls, h):
        run = cls.run_name
        journal = h.open_journal()
        h.seam_env(**{SEAM_LOG: journal.path, SEAM_FREE: h.free_file(ROOM_BYTES)})
        agents = Agents(h)
        agents.start("exec", "codex", ["exec"])
        cls.exe = agents.exes["exec"]
        h.runs.append(run)
        rc, start_out, start_err = h.sample("start", run, "--interval", "1", "--for", "10m", "--match", agents.match)
        h.assertEqual(rc, 0, "start: rc=%s" % rc)
        pid = h.pid_from(start_out, run)
        h.pids.append(pid)
        cls.base = h.wait_session(run)
        thread, canary = str(uuid.uuid4()), uuid.uuid4().hex
        env = {"CODEX_THREAD_ID": thread, cls.canary_name: canary}
        stub = types.SimpleNamespace(spawn_env=lambda code, extra, *args: agents.spawn_env("exec", code, extra, *args))
        cls.play_fast_orphan(h, stub, True, env)
        h.wait_session(run, lambda s: s["seq"] >= 10)
        rc, stop_out, stop_err = h.sample("stop", run)
        h.wait_gone(pid)
        cls.lines = h.sessions(run)
        cls.counted = any(s["tools"].get("orphan_procs", 0) >= 1 for s in cls.lines)
        surfaces = {
            "start stdout": start_out.encode(),
            "start stderr": start_err.encode(),
            "stop stdout": stop_out.encode(),
            "stop stderr": stop_err.encode(),
            "journal": journal.joined(),
        }
        folder = os.path.join(h.home, "agentspace-samples")
        for name in sorted(os.listdir(folder)):
            kind = (
                "record"
                if name.endswith(".jsonl")
                else "error file"
                if name.endswith(".error")
                else "marker"
                if name == "sampler.json"
                else "other file"
            )
            with open(os.path.join(folder, name), "rb") as f:
                surfaces[kind] = surfaces.get(kind, b"") + f.read()
        cls.leaks = sorted(
            "%s in %s" % (what, place)
            for what, needle in (("the thread ID", thread), ("the canary", canary))
            for place, data in surfaces.items()
            if needle.encode() in data
        )
        cls.surface_count = len(surfaces)
        agents.quit("exec")
        cls.all_gone = wait_for(lambda: not agents.left(), HANG_S)

    def setUp(self):
        super().setUp()
        self.assertTrue(self.exe.startswith("python3"), "The stand-in's interpreter is not python3")

    def test_fast_orphan_carrying_a_thread_id_is_counted_in_the_codex_session(self):
        # Plant: S-THREADOFF (a CODEX_THREAD_ID gives an orphan to nobody).
        # No upper bound: with this --match the stand-in is the only Codex session the sampler sees, so
        # another Codex's orphan on the host is given to it too. That it is counted once is shown in
        # process.
        self.assertEqual(self.lines[-1].get("agent"), "codex")
        self.h.assert_cpu_counted(self.rise(self.lines[-1]), self.used, float("inf"))

    def test_neither_value_of_the_orphans_environment_reaches_any_output(self):
        # Plant: S-THREADLEAK (the orphan's environment written into the record).
        # Plant: S-THREADOFF (the orphan is never counted, and the case proves nothing).
        self.assertTrue(self.counted, "The orphan was never counted, so its environment was not read")
        self.assertGreaterEqual(self.surface_count, 6)
        self.assertEqual(self.leaks, [], "Reached an output: %s" % ", ".join(self.leaks))
        self.assertTrue(self.all_gone, "A stand-in was still running")


class StandInOrders(SampleTestBase):
    """The stand-ins' orders, which a test writes while a stand-in reads their folder."""

    def test_a_stand_in_does_not_read_an_order_before_it_is_whole(self):
        # A writer that loses the CPU inside an order MUST NOT end the stand-in: every case that waits
        # for its burner would then say only that the burner never wrote its PID (#0539).
        agents = Agents(self)
        agents.start("exec", "codex", ["exec"])
        proc = agents.procs["exec"]
        real_dump = json.dump

        def slow_dump(*args, **kwargs):
            time.sleep(0.5)  # The stand-in looks for orders every 0.05 s.
            real_dump(*args, **kwargs)

        with mock.patch.object(json, "dump", slow_dump):
            marker = agents.spawn_env("exec", "import sys; open(sys.argv[1], 'w').write('ready')", {})
        self.assertTrue(
            wait_for(lambda: os.path.exists(marker) or proc.poll() is not None, HANG_S),
            "The stand-in neither ran the order nor ended within %s s" % HANG_S,
        )
        self.assertIsNone(proc.poll(), tree_report("The stand-in exec", proc, self.standins[0][2]))
        agents.quit("exec")
        self.assertTrue(wait_for(lambda: not agents.left(), HANG_S), "A stand-in was still running")


if __name__ == "__main__":
    unittest.main()
