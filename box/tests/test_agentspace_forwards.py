"""Tests for box/system/agentspace-forwards, the program that ends a dead ssh session holding the
board's forwarded ports, and for install.sh's step that installs it (E1.13-T01-S02; D191 F1 to F6).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_forwards.py

Every expectation is written from the story's pins P1 to P7, never from the program's or the
script's code. AGENTSPACE_FORWARDS_PROGRAM and AGENTSPACE_INSTALL_SH name a copy to test in place of
../system/agentspace-forwards and ../system/install.sh, which is how a planted copy is tried. Each
"Plants:" comment names the planted copies its case catches. AGENTSPACE_FORWARDS_SYSTEM names a copy
of ../system for the text checks of the unit and the seams.

The safety rules, which the harness holds and no case may step around: the host's real sshd carries
the board and every session on it, so nothing here connects to, filters on or signals anything at
ports 22, 8811, 53147 or 53148.
- `launch` is the one place the program is started. It builds the program's environment from nothing,
  its PATH holding the case's stand-in folder alone, which holds `ss` or nothing. It refuses a real
  port in a seam, and it refuses a run without both port seams unless the stand-in lists no socket.
- Every port a case uses is one the case bound itself, on 127.0.0.1 port 0.
- Every PID the stand-in `ss` names is a child this file started, and the file signals no other.
- The default filter, which names the real ports, is checked only with a stand-in that prints
  nothing, so the program has no holder to act on.

The program runs as a subprocess. The stand-in `ss` prints whole lines in the real form, works out
each connection's lastrcv at each call, and records its arguments, the time, and which of the
session PIDs its parent holds a pidfd for. A "session" is a child of this file that records each
signal in a file and exits, or records it and stays. The 30, 55 and 90 seconds have no seam, so the
slow scenarios run at once, before the first case that needs them, in about 75 seconds. One scenario
needs longer, so there the program's own clock runs ten times as fast, and the stand-in's with it.

The install step runs as a subprocess under AGENTSPACE_INSTALL_ONLY=forwards and
AGENTSPACE_FORWARDS_ROOT, with a stand-in systemctl that records its calls. The cases skip as root.
"""

import itertools
import json
import os
import re
import shutil
import socket
import stat
import subprocess
import tempfile
import threading
import time
import unittest
from typing import Any

HERE = os.path.dirname(os.path.abspath(__file__))
SYSTEM = os.path.normpath(os.path.join(HERE, os.pardir, "system"))
PROGRAM = os.path.abspath(os.environ.get("AGENTSPACE_FORWARDS_PROGRAM", os.path.join(SYSTEM, "agentspace-forwards")))
SCRIPT = os.path.abspath(os.environ.get("AGENTSPACE_INSTALL_SH", os.path.join(SYSTEM, "install.sh")))
# The folder the text checks of the unit and the seams read; a planted copy of it is tried this way.
UNIT_SYSTEM = os.path.abspath(os.environ.get("AGENTSPACE_FORWARDS_SYSTEM", SYSTEM))
UNIT = "agentspace-forwards.service"

SSHD = "AGENTSPACE_FORWARDS_SSHD_PORT"
PORTS = "AGENTSPACE_FORWARDS_PORTS"
LOOK = "AGENTSPACE_FORWARDS_LOOK_SECONDS"
REAL_PORTS = {22, 8811, 53147, 53148}
AS_ROOT = os.geteuid() == 0

# The stand-in ss. It reads the case's state.json beside its folder, picks the phase for this call
# (by the call's number or by the time since the case began), records the call and prints the phase's
# sockets. The "after" phase takes over, for good, at the first call made while its parent holds a
# pidfd for one of the case's sessions: that call is the program's second read. It is kept beside the
# program's PATH, and what stands there as ss is one line that names it: the kernel has read that line
# whole before anything runs, so a case that removes ss never breaks one that is starting.
SS_LINE = "#!/usr/bin/env -S /usr/bin/python3 -I %s\n"
STANDIN_SS = r"""
import json, os, sys, time
top = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(top, "state.json")) as fh:
    state = json.load(fh)
calls = os.path.join(top, "calls")
try:
    with open(calls) as fh:
        number = sum(1 for _ in fh) + 1
except OSError:
    number = 1
held = []
parent = os.getppid()
try:
    for name in os.listdir("/proc/%d/fdinfo" % parent):
        try:
            with open("/proc/%d/fdinfo/%s" % (parent, name)) as fh:
                for line in fh:
                    if line.startswith("Pid:"):
                        held.append(int(line.split()[1]))
        except OSError:
            pass
except OSError:
    pass
now = time.monotonic()
flag = os.path.join(top, "flipped")
after = False
if state["after"] is not None and (os.path.exists(flag) or set(held) & set(state["sessions"])):
    open(flag, "w").close()
    phase, after = state["after"], True
else:
    phase = None
    for p in state["phases"]:
        if "call" in p:
            if number >= p["call"]:
                phase = p
        elif now - state["t0"] >= p.get("at", 0):
            phase = p
def exited(pid):
    try:
        with open("/proc/%d/stat" % pid) as fh:
            return fh.read().rsplit(")", 1)[1].split()[0] in "ZX"
    except OSError:
        return True
lines = []
silences = {}
for s in phase["sockets"]:
    # A process that has ended holds no socket, as with the real ss, unless the case keeps it.
    if state["drop_exited"] and any(exited(u[1]) for u in s["users"]):
        continue
    users = ""
    if s["users"]:
        users = "users:(" + ",".join('("%s",pid=%d,fd=%d)' % tuple(u) for u in s["users"]) + ")"
    info = "cubic cwnd:10"
    silence = s.get("silence")
    if silence is not None:
        kind = silence[0]
        if kind == "run":
            value = str(silence[1] + int((now - silence[2]) * 1000 * state["speed"]))
        elif kind == "fixed":
            value = str(silence[1])
        elif kind == "saw":
            value = str(int((now - silence[2]) * 1000) % silence[1])
        elif kind == "raw":
            value = silence[1]
        else:
            value = None
        received = "" if kind == "none" else " bytes_received:3682"
        last = "" if value is None else " lastrcv:%s" % value
        info = ("cubic wscale:10,10 rto:201 rtt:0.021/0.01 ato:40 mss:32768 pmtu:65535 rcvmss:1152 "
                "advmss:65483 cwnd:10 bytes_sent:3550 bytes_acked:3550%s segs_out:30 segs_in:40 "
                "data_segs_out:20 data_segs_in:20 send 131072000000bps lastsnd:1460%s lastack:1460 "
                "pacing_rate 262144000000bps delivery_rate 32768000000bps delivered:21 app_limited "
                "rcv_space:65495 rcv_ssthresh:65495 minrtt:0.004 snd_wnd:65536" % (received, last))
        if s["users"] and value is not None and value.isdigit():
            silences[str(s["users"][0][1])] = int(value)
    lines.append("%-6s %-6d %-6d %s %s %s %s" % (s["state"], 0, 128 if s["state"] == "LISTEN" else 0,
                                                 s["local"], s["peer"], users, info))
try:
    stdin = os.readlink("/proc/self/fd/0")
except OSError:
    stdin = "?"
record = {"n": number, "t": now, "argv": sys.argv[2:], "stdin": stdin, "held": held, "after": after,
          "mode": phase.get("mode", "ok"), "ms": silences}
with open(calls, "a") as fh:
    fh.write(json.dumps(record) + "\n")
if phase.get("mode") == "hang":
    time.sleep(30)
    sys.exit(0)
if phase.get("mode") == "short":
    lines.append("ESTAB  0      0")
sys.stdout.write("".join(line + "\n" for line in lines))
sys.stdout.flush()
if phase.get("mode") == "exit":
    sys.exit(phase["code"])
"""

# A session: records every signal it can, with the time, then exits 0, or stays.
SESSION = r"""
import os, signal, sys, time
record, ready, stay = sys.argv[1], sys.argv[2], sys.argv[3] == "stay"
def got(number, frame):
    with open(record, "a") as fh:
        fh.write("%s %.4f\n" % (signal.Signals(number).name, time.monotonic()))
    if not stay:
        os._exit(0)
for number in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT, signal.SIGQUIT, signal.SIGUSR1,
               signal.SIGUSR2):
    signal.signal(number, got)
open(ready, "w").close()
end = time.monotonic() + 150
while time.monotonic() < end:
    time.sleep(0.2)
"""

# Runs the program with a record of what it does: the programs it starts, the files it opens to
# write, changes or removes, the connections it makes and the signals it sends. Given call ordinals,
# it also raises an error of its own when the program starts its nth program, to reach the loop's
# catch-all. With each connection it gives the last time the program read from its own clock before
# it, and with each signal the time as it is sent, so a case can hold the 55 seconds exactly under any
# load: a time taken anywhere else for the probe is late by however long a process waited to run.
AUDIT = r"""
import json, os, runpy, signal, sys, time
log = os.open(sys.argv[1], os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
program, fail = sys.argv[2], json.loads(sys.argv[3])
sys.argv = [program]
started = 0
writing = os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND
def put(*row):
    os.write(log, (json.dumps(row) + "\n").encode())
class Planted(Exception):
    pass
clock, read = time.monotonic, [None]
def monotonic():
    read[0] = clock()
    return read[0]
time.monotonic = monotonic
def hook(event, args):
    global started
    if event == "subprocess.Popen":
        started += 1
        put(event, str(args[0]), [str(a) for a in args[1]])
        if started in fail:
            raise Planted()
    elif event in ("os.posix_spawn", "os.exec"):
        put("spawn", str(args[0]))
    elif event in ("os.system", "os.fork", "os.forkpty", "os.spawn"):
        put(event)
    elif event == "open":
        path, mode, flags = args
        if isinstance(flags, int) and flags & writing and str(path) != "/dev/null":
            put("write", str(path))
    elif event in ("os.remove", "os.rename", "os.mkdir", "os.chmod", "os.rmdir", "os.link",
                   "os.symlink", "os.truncate", "os.utime", "os.chown"):
        put("change", event)
    elif event in ("os.kill", "os.killpg"):
        put("signal", event)
    elif event == "socket.connect":
        put("connect", str(args[1][0]), args[1][1], read[0])
send = signal.pidfd_send_signal
def sent(fd, number, *rest):
    pid = None
    with open("/proc/self/fdinfo/%d" % fd) as fh:
        for line in fh:
            if line.startswith("Pid:"):
                pid = int(line.split()[1])
    put("pidfd_send_signal", pid, int(number), clock())
    return send(fd, number, *rest)
signal.pidfd_send_signal = sent
sys.addaudithook(hook)
runpy.run_path(program, run_name="__main__")
"""

# Runs the program with its own clock running faster: what it reads as the time, and how long it
# sleeps. Its limits on ss and on a probe stay real.
CLOCK = r"""
import runpy, socket, subprocess, sys, time
speed, program = int(sys.argv[1]), sys.argv[2]
sys.argv = [program]
real, rest = time.monotonic, time.sleep
start = real()
time.monotonic = lambda: start + (real() - start) * speed
time.sleep = lambda seconds: rest(seconds / speed)
runpy.run_path(program, run_name="__main__")
"""


def read_text(path):
    try:
        with open(path, errors="replace") as fh:
            return fh.read()
    except OSError:
        return ""


class Stand:
    """One case's folders: the stand-in's folder, which is the program's whole PATH, its state, and
    an empty home, temp folder and working directory for the program."""

    def __init__(self):
        self.root = tempfile.mkdtemp(prefix="forwards-test-")
        self.bin, self.home, self.tmp, self.cwd = (os.path.join(self.root, n) for n in ("bin", "home", "tmp", "cwd"))
        for d in (self.bin, self.home, self.tmp, self.cwd):
            os.mkdir(d)
        self.ss = os.path.join(self.bin, "ss")
        self.lock = threading.Lock()
        self.state: dict[str, Any] = {  # The stand-in's JSON
            "t0": time.monotonic(),
            "after": None,
            "sessions": [],
            "drop_exited": True,
            "speed": 1,
            "phases": [{"sockets": []}],
        }
        self.standin = os.path.join(self.root, "standin-ss.py")
        with open(self.standin, "w") as fh:
            fh.write(STANDIN_SS)
        self.add_ss()
        self.save()

    def add_ss(self):
        with open(self.ss + ".new", "w") as fh:
            fh.write(SS_LINE % self.standin)
        os.chmod(self.ss + ".new", 0o755)
        os.rename(self.ss + ".new", self.ss)

    def remove_ss(self):
        os.remove(self.ss)

    def save(self):
        with self.lock:
            path = os.path.join(self.root, "state.json")
            with open(path + ".new", "w") as fh:
                json.dump(self.state, fh)
            os.replace(path + ".new", path)

    def prints_nothing(self):
        phases = self.state["phases"] + ([self.state["after"]] if self.state["after"] else [])
        return all(not p["sockets"] and p.get("mode", "ok") == "ok" for p in phases)

    def calls(self):
        out = []
        for line in read_text(os.path.join(self.root, "calls")).split("\n"):
            if line.endswith("}"):
                out.append(json.loads(line))
        return out

    def remove(self):
        shutil.rmtree(self.root, ignore_errors=True)


def launch(stand, seams, args=(), audit=None, speed=1):
    """Starts the program. The one place it is started: see the safety rules at the top."""
    env = {"PATH": stand.bin, "LC_ALL": "C", "HOME": stand.home, "TMPDIR": stand.tmp}
    env.update(seams)
    for name, value in seams.items():
        if name != LOOK and any(int(t) in REAL_PORTS for t in re.findall(r"[0-9]+", value)):
            raise AssertionError("A real port in a seam: the program is not started")
    if (not seams.get(SSHD) or not seams.get(PORTS)) and not stand.prints_nothing():
        raise AssertionError("No port seams and a stand-in that lists sockets: the program is not started")
    if not set(os.listdir(stand.bin)) <= {"ss"}:
        raise AssertionError("Something but the stand-in ss on the program's PATH")
    if speed != 1:
        command = ["/usr/bin/python3", "-I", "-B", "-c", CLOCK, str(speed), PROGRAM]
    elif audit is None:
        command = ["/usr/bin/python3", "-I", PROGRAM] + list(args)
    else:
        log, fail = audit
        command = ["/usr/bin/python3", "-I", "-B", "-c", AUDIT, log, PROGRAM, json.dumps(fail)]
    # The program's own stdin is a pipe, so an ss that inherited it, not /dev/null, shows.
    with open(os.path.join(stand.root, "out"), "ab") as out, open(os.path.join(stand.root, "err"), "ab") as err:
        return subprocess.Popen(command, env=env, cwd=stand.cwd, stdin=subprocess.PIPE, stdout=out, stderr=err)


def stop(process):
    """Ends a child this file started."""
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(5)
    if process.stdin:
        process.stdin.close()


class Port:
    """A port this file bound, on 127.0.0.1, counting what connects to it. A connection that sends
    nothing and closes is a "probe"; one that sends C is the test's own "client"."""

    def __init__(self, mode="listen"):
        while True:
            self.sock = socket.socket()
            self.sock.bind(("127.0.0.1", 0))
            self.number = self.sock.getsockname()[1]
            if self.number not in REAL_PORTS:
                break
            self.sock.close()
        self.seen = []
        self.on_probe = None
        self.done = threading.Event()
        self.fillers = []
        self.threads = []
        if mode == "listen":
            self.sock.listen(64)
            self.sock.settimeout(0.1)
            self.spawn(self.accept)
        elif mode == "full":  # A queue already full, so that a further connection never completes.
            self.sock.listen(0)
            for _ in range(3):
                c = socket.socket()
                c.setblocking(False)
                c.connect_ex(("127.0.0.1", self.number))
                self.fillers.append(c)
            time.sleep(0.2)
        # Any other mode: bound and not listening, so a connection is refused.

    def spawn(self, target):
        t = threading.Thread(target=target, daemon=True)
        t.start()
        self.threads.append(t)

    def accept(self):
        while not self.done.is_set():
            try:
                conn, _ = self.sock.accept()
            except OSError:
                continue
            when = time.monotonic()
            conn.settimeout(1.0)
            data, closed = b"", False
            try:
                while True:
                    chunk = conn.recv(64)
                    if not chunk:
                        closed = True
                        break
                    data += chunk
            except ConnectionResetError:
                closed = True
            except OSError:
                pass
            conn.close()
            kind = "open" if not closed else "probe" if not data else "client" if data == b"C" else "other"
            self.seen.append((when, kind))
            if kind == "probe" and self.on_probe:
                self.on_probe()

    def client_each_second(self):
        def run():
            while not self.done.wait(1.0):
                try:
                    with socket.create_connection(("127.0.0.1", self.number), timeout=1) as c:
                        c.sendall(b"C")
                except OSError:
                    pass

        self.spawn(run)

    def of(self, kind):
        return [t for t, k in self.seen if k == kind]

    def close(self):
        self.done.set()
        for t in self.threads:
            t.join(5)
        for c in self.fillers:
            c.close()
        self.sock.close()


class Session:
    """A child of this file standing for an sshd-session."""

    def __init__(self, stand, name, stay=False):
        self.record = os.path.join(stand.root, "signals-" + name)
        ready = os.path.join(stand.root, "ready-" + name)
        self.process = subprocess.Popen(
            ["/usr/bin/python3", "-I", "-c", SESSION, self.record, ready, "stay" if stay else "exit"],
            env={"PATH": "/usr/bin:/bin"},
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        self.pid = self.process.pid
        end = time.monotonic() + 20
        while not os.path.exists(ready):
            if time.monotonic() > end:
                raise AssertionError("A session child did not start")
            time.sleep(0.02)

    def signals(self):
        return [(ln.split()[0], float(ln.split()[1])) for ln in read_text(self.record).split("\n") if ln]


# The lines of a stand-in's table.


def users(*pids, name="sshd-session"):
    return [[name, pid, 8 + i] for i, pid in enumerate(pids)]


def listen(port, holders, local=None):
    return {
        "state": "LISTEN",
        "local": local or "127.0.0.1:%d" % port,
        "peer": "[::]:*" if local and local.startswith("[") else "0.0.0.0:*",
        "users": holders,
    }


def estab(local_port, holders, silence, peer=51052, state="ESTAB", local=None):
    return {
        "state": state,
        "local": local or "127.0.0.1:%d" % local_port,
        "peer": "127.0.0.1:%d" % peer,
        "users": holders,
        "silence": silence,
    }


class Run:
    """One scenario: its stand, ports, sessions and program, and what it saw of them."""

    def __init__(self):
        self.stand = Stand()
        self.ports = []
        self.sessions = {}
        self.program = None
        self.t0 = None

    def port(self, mode="listen"):
        p = Port(mode)
        self.ports.append(p)
        return p

    def session(self, name="a", stay=False):
        s = Session(self.stand, name, stay)
        self.sessions[name] = s
        return s

    def begin(self):
        """Fixes the scenario's time zero, from which every silence is counted."""
        self.t0 = time.monotonic()
        self.stand.state["t0"] = self.t0
        return self.t0

    def table(self, *phases, after=None):
        self.stand.state["phases"] = [p if isinstance(p, dict) else {"sockets": p} for p in phases]
        if after is not None:
            self.stand.state["after"] = after if isinstance(after, dict) else {"sockets": after}
        self.stand.state["sessions"] = [s.pid for s in self.sessions.values()]
        self.stand.save()

    def start(self, sshd, ports, look="1", audit=None, seams=None, speed=1):
        if self.t0 is None:
            self.begin()
        if seams is None:
            seams = {SSHD: str(sshd.number), PORTS: " ".join(str(p.number) for p in ports), LOOK: look}
        self.sshd = sshd
        self.filter = "( sport = :%d or %s )" % (sshd.number, " or ".join("sport = :%d" % p.number for p in ports))
        self.program = launch(self.stand, seams, audit=audit, speed=speed)

    def sleep_until(self, seconds):
        time.sleep(max(0, self.t0 + seconds - time.monotonic()))

    def wait_calls(self, count, limit):
        while len(self.stand.calls()) < count and time.monotonic() < self.t0 + limit:
            time.sleep(0.05)

    def lines(self):
        return read_text(os.path.join(self.stand.root, "out")).split("\n")[:-1]

    def snapshot(self):
        """Everything the cases read, taken while the program still runs."""
        self.running = self.program.poll() is None  # pyright: ignore[reportOptionalMemberAccess]  # It was started
        self.out = self.lines()
        self.err = read_text(os.path.join(self.stand.root, "err"))
        self.calls = self.stand.calls()
        self.signals = {n: s.signals() for n, s in self.sessions.items()}
        self.codes = {n: s.process.poll() for n, s in self.sessions.items()}
        self.audit = [json.loads(ln) for ln in read_text(os.path.join(self.stand.root, "audit")).split("\n") if ln]
        self.left = [os.listdir(d) for d in (self.stand.home, self.stand.tmp, self.stand.cwd)]

    def close(self):
        if self.program is not None:
            stop(self.program)
        for s in self.sessions.values():
            stop(s.process)
        for p in self.ports:
            p.close()
        self.stand.remove()


# The scenarios. Each sets up one stand, runs the program for as long as its cases need, and takes a
# snapshot. None of them depends on what the program does, so a planted copy fails in a case's
# assertion and never here.

SCENARIOS = {}


def scenario(function):
    SCENARIOS[function.__name__] = function
    return function


def one_session(run, silence, holders=None, both=False, stay=False):
    """The common table: one session holding the first board port (both, if asked), its parent
    sharing its one connection."""
    sshd = run.port()
    board = [run.port(), run.port()]
    a = run.session("a", stay=stay)
    parent = run.session("parent")
    sockets = [listen(board[0].number, users(a.pid))]
    if both:
        sockets.append(listen(board[1].number, users(a.pid)))
    sockets.append(estab(sshd.number, users(a.pid, parent.pid), silence))
    return sshd, board, a, parent, sockets


@scenario
def dead(run):
    """Silent from 28 s, a client connecting to the port each second, its forwarded connections and
    a ::1 listener in ss's output."""
    t0 = run.begin()
    sshd, board, a, _parent, sockets = one_session(run, ["run", 28000, t0])
    held = users(a.pid)
    sockets += [
        listen(board[0].number, held, local="[::1]:%d" % board[0].number),
        estab(board[0].number, held, ["fixed", 120], peer=40010),
        estab(sshd.number, held, ["fixed", 3], peer=40012, state="CLOSE-WAIT"),
    ]
    run.table(sockets)
    board[0].client_each_second()
    run.start(sshd, board)
    run.sleep_until(66)
    run.snapshot()


@scenario
def between_looks(run):
    """Silent from 29 s with 5 s between looks: the looks fall at 29, 34 and so on to 89 and 94."""
    t0 = run.begin()
    sshd, board, _a, _parent, sockets = one_session(run, ["run", 29000, t0])
    run.table(sockets)
    run.start(sshd, board, look="5")
    run.sleep_until(67)
    run.snapshot()


@scenario
def first_seen(run):
    """Seen first at 100 s, with 4.5 s between looks: 55 s after the probe falls between looks."""
    t0 = run.begin()
    sshd, board, _a, _parent, sockets = one_session(run, ["run", 100000, t0])
    run.table(sockets)
    run.start(sshd, board[:1], look="4.5", audit=(os.path.join(run.stand.root, "audit"), []))
    run.sleep_until(60)
    run.snapshot()


@scenario
def failed_look_between(run):
    """Seen first at 100 s. The looks from 20 to 23 s fail, and those after them work."""
    t0 = run.begin()
    sshd, board, _a, _parent, sockets = one_session(run, ["run", 100000, t0])
    run.table(sockets, {"at": 20, "mode": "exit", "code": 1, "sockets": sockets}, {"at": 23, "sockets": sockets})
    run.start(sshd, board, audit=(os.path.join(run.stand.root, "audit"), []))
    run.sleep_until(60)
    run.snapshot()


def answering(run, start, seconds, stopped=None):
    """A session whose client answers a probe 0.3 s after it; one `stopped` from one time to another
    answers at the second time what came in between."""
    t0 = run.begin()
    sshd, board, _a, _parent, sockets = one_session(run, ["run", start, t0])
    run.table(sockets)

    def answer():
        if stopped and stopped[0] <= time.monotonic() - t0 < stopped[1]:
            run.missed += 1
            run.sleep_until(stopped[1])
        time.sleep(0.3)
        sockets[-1]["silence"] = ["run", 0, time.monotonic()]
        run.table(sockets)

    run.missed = 0
    board[0].on_probe = answer
    run.start(sshd, board, look="1")
    run.sleep_until(seconds)
    run.snapshot()


@scenario
def first_seen_answers(run):
    answering(run, 100000, 20)


@scenario
def streaming(run):
    """Output alone, from 29 s of silence on, for 70 s."""
    answering(run, 29000, 70)


@scenario
def stops_for_22(run):
    """Output alone. Its client stops when 69 s have passed since something last came, had nothing
    been probed, and is back at 91 s."""
    answering(run, 25000, 70, stopped=(44, 66))


@scenario
def stops_before_probe(run):
    """Output alone, and its client stops before any probe, at 38 s of silence, and is back at 90 s,
    52 s after the first probe."""
    answering(run, 38000, 60, stopped=(0, 52))


@scenario
def received_unseen(run):
    """First probed at 80 s, it receives. No look works from then until it has been silent for 90 s
    again. The program's clock runs ten times as fast, so 1 s here is 10 s to it."""
    run.stand.state["speed"] = 10
    t0 = run.begin()
    sshd, board, _a, _parent, sockets = one_session(run, ["run", 80000, t0])
    run.table({"call": 1, "sockets": sockets}, {"call": 2, "mode": "exit", "code": 1, "sockets": sockets})

    def answer():
        time.sleep(0.3)
        sockets[-1]["silence"] = ["run", 0, time.monotonic()]
        if run.again is None:
            run.again = time.monotonic() - t0 + 9.2
            run.table({"mode": "exit", "code": 1, "sockets": sockets}, {"at": run.again, "sockets": sockets})
        else:
            run.table(sockets)

    run.again = None
    board[0].on_probe = answer
    run.start(sshd, board, look="5", speed=10)
    while run.again is None and time.monotonic() < t0 + 20:
        time.sleep(0.05)
    run.sleep_until((run.again or 0) + 2)
    run.snapshot()


def steady(run, silence, seconds, look="0.5", **kind):
    sshd, board, _a, _parent, sockets = one_session(run, silence, **kind)
    run.table(sockets)
    run.board = board
    run.start(sshd, board, look=look)
    run.sleep_until(seconds)
    run.snapshot()


@scenario
def quiet(run):
    """Silence that never passes 15 s."""
    t0 = run.begin()
    steady(run, ["saw", 15000, t0 - 12], 17)


@scenario
def under_thirty(run):
    steady(run, ["fixed", 29999], 4)


@scenario
def at_thirty(run):
    steady(run, ["fixed", 30000], 4)


@scenario
def under_ninety(run):
    steady(run, ["fixed", 89999], 58, look="1")


@scenario
def both_probed(run):
    steady(run, ["fixed", 80000], 4, both=True)


@scenario
def both_ended(run):
    """Both ports held by one session, the parent named first on its connection."""
    sshd, board, a, parent, sockets = one_session(run, ["fixed", 95999], both=True)
    sockets[-1]["users"] = users(parent.pid, a.pid)
    run.table(sockets)
    run.board = board
    run.start(sshd, board)
    run.sleep_until(58)
    run.snapshot()


@scenario
def command_port_only(run):
    """The command port has a holder even when neither board port has one."""
    sshd, ports, holder, _parent, sockets = one_session(run, ["fixed", 100000])
    ports.append(run.port())
    sockets[0] = listen(ports[2].number, users(holder.pid))
    run.table(sockets)
    run.start(sshd, ports)
    run.sleep_until(58)
    run.snapshot()


@scenario
def second_port_only(run):
    sshd = run.port()
    board = [run.port(), run.port()]
    a = run.session("a")
    parent = run.session("parent")
    run.table([listen(board[1].number, users(a.pid)), estab(sshd.number, users(a.pid, parent.pid), ["fixed", 100000])])
    run.board = board
    run.start(sshd, board)
    run.sleep_until(58)
    run.snapshot()


@scenario
def one_of_two(run):
    """Two sessions, one port each: one silent, one live."""
    t0 = run.begin()
    sshd = run.port()
    board = [run.port(), run.port()]
    a, b, parent = run.session("a"), run.session("b"), run.session("parent")
    run.table(
        [
            listen(board[0].number, users(a.pid)),
            listen(board[1].number, users(b.pid)),
            estab(sshd.number, users(a.pid, parent.pid), ["run", 100000, t0], peer=51001),
            estab(sshd.number, users(b.pid, parent.pid), ["saw", 15000, t0], peer=51002),
        ]
    )
    run.board = board
    run.start(sshd, board)
    run.sleep_until(58)
    run.snapshot()


@scenario
def forgets(run):
    """Silent at 100 s and probed, then receiving, then silent at 100 s again. A probe made at the
    start would be 55 s old 8 s before one made for the second silence."""
    t0 = run.begin()
    sshd, board, _a, _parent, sockets = one_session(run, ["run", 100000, t0])
    run.table(sockets)
    run.start(sshd, board)
    run.sleep_until(5)
    sockets[-1]["silence"] = ["fixed", 0]
    run.table(sockets)
    run.sleep_until(8)
    run.again = time.monotonic()
    sockets[-1]["silence"] = ["run", 100000, run.again]
    run.table(sockets)
    run.sleep_until(67)
    run.snapshot()


@scenario
def new_connection(run):
    """The same PID, silent, but another connection from 8 s on."""
    t0 = run.begin()
    sshd, board, _a, _parent, sockets = one_session(run, ["run", 100000, t0])
    run.table(sockets)
    run.start(sshd, board)
    run.sleep_until(8)
    run.again = time.monotonic()
    sockets[-1]["peer"] = "127.0.0.1:52999"
    run.table(sockets)
    run.sleep_until(67)
    run.snapshot()


@scenario
def ignores(run):
    """A session that records SIGTERM and stays."""
    t0 = run.begin()
    sshd, board, _a, _parent, sockets = one_session(run, ["run", 100000, t0], stay=True)
    run.table(sockets)
    run.board = board
    run.start(sshd, board[:1])
    run.sleep_until(59)
    run.snapshot()


def second_read(run, change):
    """Silent from 100 s; the second read shows what `change` makes of the table."""
    t0 = run.begin()
    sshd, board, a, parent, sockets = one_session(run, ["run", 100000, t0])
    other = run.session("other")
    after = json.loads(json.dumps(sockets))
    after = change(after, a, parent, other, t0)
    run.table(sockets, after=after)
    run.board = board
    run.start(sshd, board[:1])
    run.sleep_until(59)
    run.snapshot()


@scenario
def second_other_pid(run):
    def change(after, a, parent, other, t0):
        after[0]["users"] = users(other.pid)
        after[1]["users"] = users(other.pid, parent.pid)
        return after

    second_read(run, change)


@scenario
def second_received(run):
    def change(after, a, parent, other, t0):
        after[1]["silence"] = ["fixed", 0]
        return after

    second_read(run, change)


@scenario
def second_under_ninety(run):
    def change(after, a, parent, other, t0):
        after[1]["silence"] = ["fixed", 89999]
        return after

    second_read(run, change)


@scenario
def second_other_name(run):
    def change(after, a, parent, other, t0):
        after[0]["users"] = users(a.pid, name="nginx")
        return after

    second_read(run, change)


@scenario
def second_other_peer(run):
    def change(after, a, parent, other, t0):
        after[1]["peer"] = "127.0.0.1:52999"
        return after

    second_read(run, change)


@scenario
def second_two_connections(run):
    def change(after, a, parent, other, t0):
        return after + [dict(after[1], peer="127.0.0.1:52999")]

    second_read(run, change)


@scenario
def second_listener_gone(run):
    def change(after, a, parent, other, t0):
        return after[1:]

    second_read(run, change)


@scenario
def second_unreadable(run):
    def change(after, a, parent, other, t0):
        return {"mode": "exit", "code": 1, "sockets": after}

    second_read(run, change)


@scenario
def pid_gone(run):
    """The session ends on its own while ss still names it, as between a read and a signal."""
    t0 = run.begin()
    sshd, board, a, _parent, sockets = one_session(run, ["run", 100000, t0])
    run.stand.state["drop_exited"] = False
    run.table(sockets)
    run.start(sshd, board[:1])
    run.sleep_until(5)
    stop(a.process)  # Ended and reaped, so the PID names nothing.
    run.sleep_until(59)
    run.snapshot()


def not_acted(run, make):
    """A port the program does not act on, silent for 100 s all the while."""
    sshd = run.port()
    board = [run.port(), run.port()]
    a, b, parent = run.session("a"), run.session("b"), run.session("parent")
    run.table(make(sshd.number, board[0].number, a.pid, b.pid, parent.pid))
    run.board = board
    run.start(sshd, board[:1])
    run.sleep_until(58)
    run.snapshot()


SILENT = ["fixed", 100000]


@scenario
def other_program(run):
    not_acted(
        run, lambda s, p, a, b, up: [listen(p, users(a, name="nginx")), estab(s, users(a, up, name="nginx"), SILENT)]
    )


@scenario
def strange_name(run):
    not_acted(
        run,
        lambda s, p, a, b, up: [
            listen(p, users(a, name="tmux: server")),
            estab(s, users(a, up, name="tmux: server"), SILENT),
        ],
    )


@scenario
def two_pids(run):
    not_acted(
        run,
        lambda s, p, a, b, up: [
            listen(p, users(a, b)),
            estab(s, users(a, up), SILENT),
            estab(s, users(b, up), SILENT, peer=51053),
        ],
    )


@scenario
def no_users(run):
    not_acted(run, lambda s, p, a, b, up: [listen(p, []), estab(s, users(a, up), SILENT)])


@scenario
def two_connections(run):
    not_acted(
        run,
        lambda s, p, a, b, up: [
            listen(p, users(a)),
            estab(s, users(a, up), SILENT),
            estab(s, users(a, up), SILENT, peer=51053),
        ],
    )


@scenario
def no_connection(run):
    # The connections that are there are not this PID's at the sshd port: another PID's, one at the
    # board port, and one in another state.
    not_acted(
        run,
        lambda s, p, a, b, up: [
            listen(p, users(a)),
            estab(s, users(b, up), SILENT),
            estab(p, users(a), SILENT, peer=40010),
            estab(s, users(a, up), SILENT, state="FIN-WAIT-1", peer=51054),
        ],
    )


@scenario
def silence_not_digits(run):
    not_acted(run, lambda s, p, a, b, up: [listen(p, users(a)), estab(s, users(a, up), ["raw", "12a4"])])


@scenario
def silence_nothing(run):
    not_acted(run, lambda s, p, a, b, up: [listen(p, users(a)), estab(s, users(a, up), ["none"])])


@scenario
def just_received(run):
    """No lastrcv beside bytes_received."""
    not_acted(run, lambda s, p, a, b, up: [listen(p, users(a)), estab(s, users(a, up), ["absent"])])


@scenario
def other_address(run):
    not_acted(
        run,
        lambda s, p, a, b, up: [
            listen(p, users(b, name="nginx"), local="0.0.0.0:%d" % p),
            listen(p, users(a), local="[::1]:%d" % p),
            listen(p, users(a), local="127.0.0.2:%d" % p),
            estab(s, users(a, up), SILENT),
        ],
    )


@scenario
def reasons(run):
    """One port's reason as it persists, goes, comes back and changes, by the call's number."""
    sshd = run.port()
    board = [run.port()]
    a, parent = run.session("a"), run.session("parent")
    held = [listen(board[0].number, users(a.pid, name="nginx"))]
    sound = [listen(board[0].number, users(a.pid)), estab(sshd.number, users(a.pid, parent.pid), ["fixed", 5])]
    two = sound + [dict(sound[1], peer="127.0.0.1:52999")]
    run.table(
        {"call": 1, "sockets": held},
        {"call": 5, "sockets": sound},
        {"call": 7, "sockets": held},
        {"call": 11, "sockets": two},
        {"call": 15, "sockets": sound},
    )
    run.board = board
    run.start(sshd, board, look="0.3")
    run.wait_calls(18, 20)
    run.snapshot()


def failing(run, make, until, seconds, look="0.3"):
    """A look that fails whole. `make` gives the phases from the sockets of a silent session, which a
    failed look MUST NOT act on."""
    sshd = run.port()
    board = [run.port()]
    a, parent = run.session("a"), run.session("parent")
    sockets = [listen(board[0].number, users(a.pid)), estab(sshd.number, users(a.pid, parent.pid), ["fixed", 100000])]
    run.table(*make(sockets))
    run.board = board
    run.start(sshd, board, look=look)
    run.wait_calls(until, seconds)
    time.sleep(0.2)
    run.snapshot()


@scenario
def ss_exits(run):
    bad = {"mode": "exit", "code": 1}
    worse = {"mode": "exit", "code": 2}
    failing(
        run,
        lambda s: [
            dict(bad, call=1, sockets=s),
            dict(worse, call=5, sockets=s),
            {"call": 9, "sockets": []},
            dict(worse, call=12, sockets=s),
        ],
        15,
        20,
    )


@scenario
def ss_exits_long(run):
    """The same failure for longer than the program waits before it ends a session."""
    sshd = run.port()
    board = [run.port()]
    a, parent = run.session("a"), run.session("parent")
    run.table(
        {
            "mode": "exit",
            "code": 1,
            "sockets": [
                listen(board[0].number, users(a.pid)),
                estab(sshd.number, users(a.pid, parent.pid), ["fixed", 100000]),
            ],
        }
    )
    run.board = board
    run.start(sshd, board, look="1")
    run.sleep_until(58)
    run.snapshot()


@scenario
def ss_short(run):
    failing(
        run,
        lambda s: [
            {"call": 1, "mode": "short", "sockets": s},
            {"call": 5, "sockets": []},
            {"call": 8, "mode": "short", "sockets": s},
        ],
        11,
        20,
    )


@scenario
def ss_missing(run):
    """No ss on PATH for 3 s, then one, then none again."""
    sshd = run.port()
    board = [run.port()]
    run.table([])
    run.stand.remove_ss()
    run.start(sshd, board, look="0.3")
    run.sleep_until(3)
    run.stand.add_ss()
    run.sleep_until(5)
    run.stand.remove_ss()
    run.sleep_until(7)
    run.snapshot()


@scenario
def ss_hangs(run):
    """Calls 1 and 2 hang, 3 and 4 answer, 5 hangs, 6 and on answer."""
    hang = {"mode": "hang"}
    failing(
        run,
        lambda s: [
            dict(hang, call=1, sockets=[]),
            {"call": 3, "sockets": []},
            dict(hang, call=5, sockets=[]),
            {"call": 6, "sockets": []},
        ],
        7,
        45,
    )


@scenario
def audited(run):
    """A dead session ended under the record of what the program does."""
    sshd, board, _a, _parent, sockets = one_session(run, ["fixed", 100000], both=True)
    run.table(sockets)
    run.board = board
    log = os.path.join(run.stand.root, "audit")
    run.start(sshd, board, audit=(log, []))
    run.sleep_until(58)
    run.snapshot()


@scenario
def catch_all(run):
    """The program's own start of ss raises an error nothing names, on its 1st to 3rd and 7th to 9th
    starts."""
    sshd = run.port()
    board = [run.port()]
    run.table([])
    run.board = board
    log = os.path.join(run.stand.root, "audit")
    run.start(sshd, board, look="0.3", audit=(log, [1, 2, 3, 7, 8, 9]))
    run.wait_calls(6, 25)
    time.sleep(0.2)
    run.snapshot()


@scenario
def probe_refused(run):
    sshd = run.port()
    board = [run.port("refuse")]
    a, parent = run.session("a"), run.session("parent")
    run.table([listen(board[0].number, users(a.pid)), estab(sshd.number, users(a.pid, parent.pid), ["fixed", 100000])])
    run.board = board
    run.start(sshd, board)
    run.sleep_until(58)
    run.snapshot()


@scenario
def probe_hangs(run):
    sshd = run.port()
    board = [run.port("full")]
    a, parent = run.session("a"), run.session("parent")
    with socket.socket() as c:
        c.settimeout(0.5)
        try:
            c.connect(("127.0.0.1", board[0].number))
            run.full = False
        except TimeoutError:
            run.full = True
    run.table([listen(board[0].number, users(a.pid)), estab(sshd.number, users(a.pid, parent.pid), ["fixed", 80000])])
    run.begin()
    run.start(sshd, board, look="0.5")
    run.sleep_until(9)
    run.snapshot()


def defaults(run, seams):
    """No seams: the stand-in prints nothing, so the program has nothing to act on. Before it, a run
    with the seams shows that the program takes its ss from PATH."""
    run.table([])
    own, port = run.port(), run.port()
    run.start(own, [port], look="0.3")
    run.wait_calls(1, 10)
    stop(run.program)
    run.proved = len(run.stand.calls())
    if run.proved:
        run.program = launch(run.stand, seams)
        run.t0 = time.monotonic()
        run.wait_calls(run.proved + 2, 9)
    run.snapshot()
    run.calls = run.calls[run.proved :]


@scenario
def seams_unset(run):
    defaults(run, {})


@scenario
def seams_empty(run):
    defaults(run, {SSHD: "", PORTS: "", LOOK: ""})


RESULTS = {}
NEEDED = set()


def needs(*names):
    """Names the scenarios a case reads, so that only the chosen cases' scenarios are run."""

    def mark(function):
        function.scenarios = names
        return function

    return mark


def load_tests(loader, tests, pattern):
    def walk(suite):
        for t in suite:
            if isinstance(t, unittest.TestSuite):
                walk(t)
            else:
                NEEDED.update(getattr(getattr(t, t._testMethodName, None), "scenarios", ()))

    walk(tests)
    return tests


def run_scenario(name):
    run = Run()
    try:
        SCENARIOS[name](run)
        RESULTS[name] = run
    except BaseException as error:  # Raised again by each case that reads it.
        RESULTS[name] = error
    finally:
        run.close()


def setUpModule():
    if AS_ROOT:
        return
    threads = [threading.Thread(target=run_scenario, args=(n,)) for n in sorted(NEEDED)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()


# The journal's lines, as P5 pins them.


def held_text(ports):
    return " and ".join("127.0.0.1:%d" % p.number for p in ports)


def ended(session, ports, seconds):
    return "Ended sshd-session %d: it held %s, and nothing had come from its client for %d seconds." % (
        session.pid,
        held_text(ports),
        seconds,
    )


def every(reason):
    return "Left every port: %s." % reason


class ProgramCase(unittest.TestCase):
    def setUp(self):
        if AS_ROOT:
            self.skipTest("MUST NOT run as root: the program could signal any process")

    def seen(self, name):
        result = RESULTS[name]
        if isinstance(result, BaseException):
            raise result
        self.assertTrue(result.running, "The program MUST still be running")
        self.assertEqual(result.err.count("Traceback"), 0, "The number of tracebacks")
        return result

    def signal_names(self, run, name="a"):
        return [s for s, _ in run.signals[name]]

    def assert_untouched(self, run, *names):
        for name in names or run.sessions:
            self.assertEqual(run.signals[name], [], "Signals to session %s" % name)
            self.assertIsNone(run.codes[name], "Session %s MUST still be running" % name)

    def probe_to_signal(self, run):
        """Seconds from the last time the program read before its first probe to its first signal."""
        probes = [r[3] for r in run.audit if r[0] == "connect"]
        signals = [r[3] for r in run.audit if r[0] == "pidfd_send_signal"]
        self.assertTrue(probes and signals, "A probe and a signal in the program's record")
        return signals[0] - probes[0]

    def assert_no_probe(self, run):
        self.assertEqual([len(p.seen) for p in run.ports], [0] * len(run.ports), "Connections to each port")

    def ended_once(self, run, name="a"):
        """The session got one SIGTERM and exited on it; returns when."""
        self.assertEqual(self.signal_names(run, name), ["SIGTERM"], "The signals to the session")
        self.assertEqual(run.codes[name], 0, "The session MUST have exited by its own handler")
        return run.signals[name][0][1]


class Ending(ProgramCase):
    @needs("dead")
    def test_a_dead_session_asked_every_second_is_ended_once_as_it_reaches_90_seconds(self):
        # Plants: F-END-60 (ends before 90 s), F-END-105 (ends late or not at all), F-SIGKILL (the
        # session dies without recording), F-TWO-CONN-ANY-PORT (the forwarded connections counted).
        run = self.seen("dead")
        self.assert_untouched(run, "parent")
        at = self.ended_once(run)
        silence = 28 + (at - run.t0)
        self.assertGreaterEqual(silence, 90.0, "Ended before 90 s of silence")
        self.assertLessEqual(silence, 91.0, "Ended more than 1 second after it was due")
        self.assertGreaterEqual(len(run.ports[1].of("client")), 50, "The client's connections")

    @needs("dead")
    def test_its_one_journal_line_is_exact_and_flushed(self):
        # Plants: F-NO-FLUSH, F-REPEAT, F-LINE (another wording or number).
        run = self.seen("dead")
        self.assertEqual(run.out, [ended(run.sessions["a"], run.ports[1:2], 90)])

    @needs("dead")
    def test_the_first_probe_came_55_seconds_or_more_before_the_end(self):
        # Plant: F-NO-PROBE-FIRST.
        run = self.seen("dead")
        at = self.ended_once(run)
        probes = run.ports[1].of("probe")
        self.assertGreaterEqual(len(probes), 1, "Probes")
        self.assertGreaterEqual(at - probes[0], 55.0, "Seconds from the first probe to the end")

    @needs("dead")
    def test_the_end_follows_a_second_read_made_with_the_pid_held_open(self):
        # Plants: F-NO-SECOND-READ, F-NO-PIDFD.
        run = self.seen("dead")
        at = self.ended_once(run)
        a = run.sessions["a"].pid
        before = [c for c in run.calls if c["t"] <= at]
        self.assertIn(a, before[-1]["held"], "A pidfd for the session at the last read before the signal")
        self.assertLess(before[-1]["t"] - before[-2]["t"], 0.9, "The second read follows the look at once")
        self.assertNotIn(a, before[-2]["held"], "No pidfd at the look itself")

    @needs("dead")
    def test_ss_is_run_with_exactly_the_pinned_arguments_and_no_input(self):
        # Plants: F-ARGS, F-STDIN.
        run = self.seen("dead")
        self.assertEqual({tuple(c["argv"]) for c in run.calls}, {("-HOtinap", run.filter)})
        self.assertEqual({c["stdin"] for c in run.calls}, {"/dev/null"})

    @needs("between_looks")
    def test_the_next_look_comes_early_when_90_seconds_of_silence_fall_due_before_it(self):
        # Plant: F-NO-SOONER (the end waits for the look at 94 s).
        run = self.seen("between_looks")
        at = self.ended_once(run)
        silence = 29 + (at - run.t0)
        self.assertGreaterEqual(silence, 90.0)
        self.assertLessEqual(silence, 91.0, "Ended more than 1 second after it was due")

    @needs("first_seen")
    def test_a_session_first_seen_at_100_seconds_is_probed_first_and_ended_55_seconds_later(self):
        # Plants: F-NO-PROBE-FIRST (ended at the first look), F-NO-SOONER (ended at 58.5 s), F-ANSWER-15.
        run = self.seen("first_seen")
        at = self.ended_once(run)
        self.assertGreaterEqual(len(run.ports[1].of("probe")), 1, "Probes")
        waited = self.probe_to_signal(run)
        self.assertGreaterEqual(waited, 55.0, "Ended under 55 s after the first probe")
        self.assertLessEqual(waited, 56.0, "Ended more than 1 second after it was due")
        self.assertEqual(run.out, [ended(run.sessions["a"], run.ports[1:2], 100 + int(at - run.t0))])

    @needs("failed_look_between")
    def test_looks_that_fail_do_not_start_the_55_seconds_again(self):
        # Plant: F-FAIL-RESTARTS (a failed look forgets the probe).
        run = self.seen("failed_look_between")
        at = self.ended_once(run)
        waited = self.probe_to_signal(run)
        self.assertGreaterEqual(waited, 55.0, "Ended under 55 s after the first probe")
        self.assertLessEqual(waited, 57.0, "Ended late")
        self.assertEqual(
            run.out, [every("ss exited 1"), ended(run.sessions["a"], run.ports[1:2], 100 + int(at - run.t0))]
        )

    @needs("first_seen_answers")
    def test_a_session_first_seen_at_100_seconds_that_answers_the_probe_is_never_ended(self):
        # Plant: F-NO-PROBE-FIRST.
        run = self.seen("first_seen_answers")
        self.assert_untouched(run)
        self.assertEqual(run.out, [])
        self.assertEqual(len(run.ports[1].of("probe")), 1, "One probe, then it has received")

    @needs("streaming")
    def test_a_live_session_that_only_receives_after_a_probe_is_never_ended(self):
        run = self.seen("streaming")
        self.assert_untouched(run)
        self.assertEqual(run.out, [])

    @needs("streaming")
    def test_a_live_session_that_only_streams_is_probed_about_every_30_seconds_not_at_every_look(self):
        # Plant: F-PROBE-BELOW-30.
        run = self.seen("streaming")
        probes = run.ports[1].of("probe")
        self.assertGreaterEqual(len(run.calls), 50, "Looks")
        self.assertEqual(len(probes), 3, "Probes, at about 30 s of silence each time")
        for gap in (b - a for a, b in itertools.pairwise(probes)):
            self.assertGreaterEqual(gap, 30.0, "Seconds between two probes")
            self.assertLessEqual(gap, 33.0, "Seconds between two probes")

    @needs("stops_for_22")
    def test_a_live_client_stopped_from_69_to_91_seconds_keeps_its_session(self):
        # Plant: F-RULE-70-15 (probed first at 70 s, and ended at 90 s).
        run = self.seen("stops_for_22")
        self.assert_untouched(run)
        self.assertEqual(run.out, [])
        self.assertGreaterEqual(len(run.ports[1].of("probe")), 2, "Probes")

    @needs("stops_before_probe")
    def test_a_live_client_back_52_seconds_after_its_first_probe_keeps_its_session(self):
        # Plants: F-RULE-70-15, F-ANSWER-15 (each ended as it reached 90 s).
        run = self.seen("stops_before_probe")
        self.assertGreaterEqual(run.missed, 1, "Probes made while the client was stopped")
        self.assertGreaterEqual(
            max(max(c["ms"].values(), default=0) for c in run.calls), 89000, "The longest silence a look saw"
        )
        self.assert_untouched(run)
        self.assertEqual(run.out, [])

    @needs("received_unseen")
    def test_a_session_that_received_after_its_first_probe_unseen_by_any_look_is_probed_again(self):
        # Plant: F-NO-RESET (the old probe counts, and the session is ended at the next look).
        run = self.seen("received_unseen")
        self.assertGreaterEqual(
            max(max(c["ms"].values(), default=0) for c in run.calls if c["mode"] == "ok"),
            90000,
            "The silence the first look that worked again saw",
        )
        self.assert_untouched(run)
        self.assertEqual(run.out, [every("ss exited 1")])
        self.assertGreaterEqual(len(run.ports[1].of("probe")), 2, "Probes, the second once a look works again")

    @needs("quiet")
    def test_a_live_quiet_session_is_never_probed_or_ended(self):
        # Plant: F-PROBE-BELOW-30.
        run = self.seen("quiet")
        self.assertGreaterEqual(len(run.calls), 20, "Looks")
        self.assert_untouched(run)
        self.assertEqual(run.out, [])
        self.assert_no_probe(run)

    @needs("both_ended")
    def test_both_ports_of_one_session_end_it_once_with_one_line_naming_both(self):
        # Plants: F-TWO-ENDS (each port judged on its own), F-ROUND-UP (96 for 95.999 s),
        # F-PARENT-PID.
        run = self.seen("both_ended")
        self.assert_untouched(run, "parent")
        self.ended_once(run)
        self.assertEqual(run.out, [ended(run.sessions["a"], run.ports[1:3], 95)])
        self.assertEqual(len(run.ports[2].seen), 0, "Connections to the second held port")

    @needs("command_port_only")
    def test_only_the_command_port_is_held(self):
        run = self.seen("command_port_only")
        self.assert_untouched(run, "parent")
        self.ended_once(run)
        self.assertEqual(run.out, [ended(run.sessions["a"], run.ports[3:4], 100)])
        self.assertTrue(all(not port.seen for port in run.ports[1:3]))
        self.assertGreaterEqual(len(run.ports[3].of("probe")), 1)

    @needs("second_port_only")
    def test_a_session_holding_the_second_port_alone_is_probed_there_and_ended(self):
        run = self.seen("second_port_only")
        self.ended_once(run)
        self.assertEqual(run.out, [ended(run.sessions["a"], run.ports[2:3], 100)])
        self.assertEqual(len(run.ports[1].seen), 0, "Connections to the port nothing holds")
        self.assertGreaterEqual(len(run.ports[2].of("probe")), 1)

    @needs("one_of_two")
    def test_of_two_sessions_only_the_dead_one_is_ended(self):
        # Plant: F-PARENT-PID.
        run = self.seen("one_of_two")
        self.assert_untouched(run, "b", "parent")
        at = self.ended_once(run)
        self.assertEqual(run.out, [ended(run.sessions["a"], run.ports[1:2], 100 + int(at - run.t0))])
        self.assertEqual(len(run.ports[2].seen), 0, "Connections to the live session's port")

    @needs("forgets")
    def test_a_probe_is_forgotten_once_the_silence_is_under_30_seconds(self):
        # Plant: F-NO-FORGET (the probe made at the start counts for the second silence).
        run = self.seen("forgets")
        at = self.ended_once(run)
        self.assertGreaterEqual(at - run.again, 55.0, "Seconds from the second silence's first look")
        self.assertLessEqual(at - run.again, 57.0)

    @needs("new_connection")
    def test_a_probe_counts_only_for_the_connection_it_was_made_for(self):
        # Plant: F-PROBE-PID-ONLY.
        run = self.seen("new_connection")
        at = self.ended_once(run)
        self.assertGreaterEqual(at - run.again, 55.0, "Seconds from the new connection")
        self.assertLessEqual(at - run.again, 57.0)

    @needs("ignores")
    def test_a_session_that_ignores_sigterm_is_signalled_again_with_the_second_line_once(self):
        # Plants: F-ONCE-ONLY (no second signal), F-REPEAT (the second line at every look),
        # F-SIGKILL.
        run = self.seen("ignores")
        names = self.signal_names(run)
        self.assertGreaterEqual(len(names), 3, "Signals")
        self.assertEqual(set(names), {"SIGTERM"})
        self.assertIsNone(run.codes["a"], "The session MUST NOT have been killed")
        port = run.ports[1]
        self.assertEqual(
            run.out,
            [
                ended(run.sessions["a"], [port], 100 + int(run.signals["a"][0][1] - run.t0)),
                "Left 127.0.0.1:%d: sshd-session %d still holds it after SIGTERM, which is sent again."
                % (port.number, run.sessions["a"].pid),
            ],
        )


class Probing(ProgramCase):
    def probes_per_look(self, run, port):
        """For each look but the last, the probes between it and the next."""
        probes = port.of("probe")
        times = [c["t"] for c in run.calls]
        return [sum(1 for t in probes if a <= t < b) for a, b in itertools.pairwise(times)]

    @needs("under_thirty")
    def test_at_29999_milliseconds_nothing_is_probed(self):
        # Plant: F-PROBE-BELOW-30.
        run = self.seen("under_thirty")
        self.assertGreaterEqual(len(run.calls), 4, "Looks")
        self.assert_no_probe(run)
        self.assertEqual(run.out, [])

    @needs("at_thirty")
    def test_at_30_seconds_there_is_one_probe_at_each_look(self):
        # Plant: F-NO-PROBE-30.
        run = self.seen("at_thirty")
        per_look = self.probes_per_look(run, run.ports[1])
        self.assertGreaterEqual(len(per_look), 4, "Looks")
        self.assertEqual(per_look, [1] * len(per_look), "Probes after each look")
        self.assertEqual({k for _, k in run.ports[1].seen}, {"probe"}, "A probe sends nothing and closes")
        self.assertEqual(len(run.ports[0].seen), 0, "Connections to the sshd port")
        self.assert_untouched(run)
        self.assertEqual(run.out, [])

    @needs("under_ninety")
    def test_at_89999_milliseconds_the_session_is_never_ended(self):
        # Plant: F-END-60.
        run = self.seen("under_ninety")
        self.assertGreaterEqual(len(run.ports[1].of("probe")), 45, "Probes")
        self.assert_untouched(run)
        self.assertEqual(run.out, [])

    @needs("both_probed")
    def test_two_ports_of_one_session_get_one_probe_a_look_on_the_first(self):
        # Plant: F-TWO-ENDS.
        run = self.seen("both_probed")
        per_look = self.probes_per_look(run, run.ports[1])
        self.assertGreaterEqual(len(per_look), 4, "Looks")
        self.assertEqual(per_look, [1] * len(per_look), "Probes on the first held port after each look")
        self.assertEqual(len(run.ports[2].seen), 0, "Connections to the second held port")

    @needs("probe_refused")
    def test_a_probe_that_is_refused_is_ignored(self):
        run = self.seen("probe_refused")
        self.ended_once(run)
        self.assertEqual(len(run.out), 1, "Lines")
        self.assertTrue(run.out[0].startswith("Ended sshd-session %d: " % run.sessions["a"].pid))

    @needs("probe_hangs")
    def test_a_probe_that_cannot_complete_is_given_up_within_1_second(self):
        # Plant: F-NO-PROBE-TIMEOUT.
        run = self.seen("probe_hangs")
        self.assertTrue(run.full, "The port's queue was full, so a connection does not complete")
        times = [c["t"] for c in run.calls]
        self.assertGreaterEqual(len(times), 4, "Looks")
        self.assertLess(max(b - a for a, b in itertools.pairwise(times)), 2.5, "The longest gap between looks")
        self.assertEqual(run.out, [])


class SecondRead(ProgramCase):
    def no_end(self, name, lines=()):
        run = self.seen(name)
        self.assert_untouched(run)
        self.assertTrue(any(c["after"] for c in run.calls), "The program read ss a second time")
        self.assertEqual(run.out, list(lines))

    @needs("second_other_pid")
    def test_a_pid_that_changed_is_not_signalled_nor_is_the_new_one(self):
        # Plant: F-NO-SECOND-READ.
        self.no_end("second_other_pid")

    @needs("second_received")
    def test_a_connection_that_has_received_again_is_not_signalled(self):
        # Plants: F-NO-SECOND-READ, F-SECOND-PID-ONLY.
        self.no_end("second_received")

    @needs("second_under_ninety")
    def test_a_silence_under_90_seconds_at_the_second_read_is_not_signalled(self):
        # Plant: F-SECOND-PID-ONLY.
        self.no_end("second_under_ninety")

    @needs("second_other_name")
    def test_a_holder_no_longer_named_sshd_session_is_not_signalled(self):
        # The next look finds the other name, so the port's own line follows.
        run = self.seen("second_other_name")
        self.assert_untouched(run)
        self.assertTrue(any(c["after"] for c in run.calls), "The program read ss a second time")
        self.assertEqual(
            run.out, ["Left 127.0.0.1:%d: it is held by nginx, not by one sshd-session." % run.ports[1].number]
        )

    @needs("second_other_peer")
    def test_another_connection_at_the_second_read_is_not_signalled(self):
        # Plant: F-SECOND-PID-ONLY.
        self.no_end("second_other_peer")

    @needs("second_two_connections")
    def test_two_connections_at_the_second_read_are_not_signalled(self):
        run = self.seen("second_two_connections")
        self.assert_untouched(run)
        self.assertTrue(any(c["after"] for c in run.calls), "The program read ss a second time")
        self.assertEqual(
            run.out,
            ["Left 127.0.0.1:%d: its sshd-session has 2 connections at the sshd port, not one." % run.ports[1].number],
        )

    @needs("second_listener_gone")
    def test_a_port_no_longer_listened_on_is_not_signalled(self):
        # Plant: F-SECOND-PID-ONLY.
        self.no_end("second_listener_gone")

    @needs("second_unreadable")
    def test_an_unreadable_second_read_signals_nothing_and_prints_one_line(self):
        # Plants: F-NO-SECOND-READ, F-REPEAT.
        self.no_end("second_unreadable", [every("ss exited 1")])

    @needs("pid_gone")
    def test_a_pid_that_is_gone_gives_no_line(self):
        # Plant: F-GONE-RAISES.
        run = self.seen("pid_gone")
        self.assertGreaterEqual(run.calls[-1]["t"] - run.t0, 17.0, "Still looking after the end fell due")
        self.assertEqual(run.out, [])
        self.assert_untouched(run, "parent")


class NotActedOn(ProgramCase):
    def left(self, name, text):
        run = self.seen(name)
        self.assertGreaterEqual(len(run.calls), 16, "Looks")
        self.assertEqual(run.out, ["Left 127.0.0.1:%d: %s" % (run.ports[1].number, text)])
        self.assert_untouched(run)
        self.assert_no_probe(run)

    @needs("other_program")
    def test_a_port_held_by_another_program(self):
        # Plants: F-NO-NAME-CHECK, F-REPEAT.
        self.left("other_program", "it is held by nginx, not by one sshd-session.")

    @needs("strange_name")
    def test_a_strange_character_in_the_name_is_shown_as_a_question_mark(self):
        # Plant: F-NAME-RAW.
        self.left("strange_name", "it is held by tmux??server, not by one sshd-session.")

    @needs("two_pids")
    def test_two_pids_on_one_listener(self):
        # Plant: F-TWO-PIDS-FIRST.
        self.left("two_pids", "it is held by sshd-session, not by one sshd-session.")

    @needs("no_users")
    def test_a_listener_with_no_users(self):
        # Plant: F-NO-USERS-SILENT.
        self.left("no_users", "who holds it could not be read.")

    @needs("two_connections")
    def test_two_connections_at_the_sshd_port(self):
        # Plant: F-NO-TWO-CONN.
        self.left("two_connections", "its sshd-session has 2 connections at the sshd port, not one.")

    @needs("no_connection")
    def test_no_connection_at_the_sshd_port(self):
        # Plants: F-ANY-STATE, F-ANY-CONN-PORT.
        self.left("no_connection", "its sshd-session has 0 connections at the sshd port, not one.")

    @needs("silence_not_digits")
    def test_a_lastrcv_that_is_not_digits(self):
        self.left("silence_not_digits", "how long its client has been silent could not be read.")

    @needs("silence_nothing")
    def test_no_bytes_received(self):
        # Plant: F-ABSENT-ZERO-ALWAYS.
        self.left("silence_nothing", "how long its client has been silent could not be read.")

    @needs("just_received")
    def test_no_lastrcv_beside_bytes_received_is_just_received(self):
        # Plants: F-ABSENT-UNREADABLE, F-ABSENT-ENDLESS.
        run = self.seen("just_received")
        self.assertGreaterEqual(len(run.calls), 16, "Looks")
        self.assertEqual(run.out, [])
        self.assert_untouched(run)
        self.assert_no_probe(run)

    @needs("other_address")
    def test_listeners_on_other_addresses_are_ignored(self):
        # Plant: F-ANY-ADDRESS.
        run = self.seen("other_address")
        self.assertGreaterEqual(len(run.calls), 16, "Looks")
        self.assertEqual(run.out, [])
        self.assert_untouched(run)
        self.assert_no_probe(run)

    @needs("reasons")
    def test_a_line_is_not_repeated_until_the_port_has_given_something_else(self):
        # Plants: F-REPEAT, F-ONCE-EVER (a line not printed again after a sound look).
        run = self.seen("reasons")
        port = run.ports[1].number
        held = "Left 127.0.0.1:%d: it is held by nginx, not by one sshd-session." % port
        self.assertEqual(
            run.out,
            [held, held, "Left 127.0.0.1:%d: its sshd-session has 2 connections at the sshd port, not one." % port],
        )


class FailedLooks(ProgramCase):
    def nothing_done(self, run):
        self.assert_untouched(run)
        self.assert_no_probe(run)

    @needs("ss_exits")
    def test_ss_exiting_nonzero_is_one_line_until_a_look_works_or_the_reason_changes(self):
        # Plants: F-SS-FAIL-NOBODY (no line), F-REPEAT-WHOLE, F-ONCE-EVER-WHOLE.
        run = self.seen("ss_exits")
        self.assertGreaterEqual(len(run.calls), 15, "Looks")
        self.assertEqual(run.out, [every("ss exited 1"), every("ss exited 2"), every("ss exited 2")])
        self.nothing_done(run)

    @needs("ss_exits_long")
    def test_a_failing_ss_that_names_a_silent_session_is_never_acted_on(self):
        # Plant: F-SS-FAIL-TRUSTED (the output of a failed ss read as a table).
        run = self.seen("ss_exits_long")
        self.assertEqual(run.out, [every("ss exited 1")])
        self.nothing_done(run)

    @needs("ss_short")
    def test_a_short_line_makes_the_whole_look_unreadable(self):
        # Plant: F-SHORT-SKIPPED.
        run = self.seen("ss_short")
        line = every("ss printed a line that could not be read")
        self.assertEqual(run.out, [line, line])
        # The calls from 8 on are short again, and calls 5 to 7 are empty: nothing to probe.
        self.nothing_done(run)

    @needs("ss_missing")
    def test_no_ss_is_one_line_each_time_it_goes(self):
        run = self.seen("ss_missing")
        line = every("ss could not be started")
        self.assertEqual(run.out, [line, line])
        self.assertGreaterEqual(len(run.calls), 3, "Looks while ss was there")

    @needs("ss_hangs")
    def test_ss_that_does_not_finish_is_given_up_after_10_seconds(self):
        # Plants: F-NO-SS-TIMEOUT, F-REPEAT.
        run = self.seen("ss_hangs")
        line = every("ss did not finish within 10 seconds")
        self.assertEqual(run.out, [line, line])
        times = [c["t"] for c in run.calls]
        self.assertGreaterEqual(len(times), 6, "Looks")
        for gap in (times[1] - times[0], times[2] - times[1], times[5] - times[4]):
            self.assertGreaterEqual(gap, 9.5, "A hung ss given up early")
            self.assertLessEqual(gap, 12.0, "A hung ss given up late")

    @needs("catch_all")
    def test_any_other_failure_is_one_line_and_the_loop_goes_on(self):
        # Plants: F-NO-CATCHALL (a traceback and an end), F-REPEAT.
        run = self.seen("catch_all")
        line = every("the look failed (Planted)")
        self.assertEqual(run.out, [line, line])
        self.assertGreaterEqual(len(run.calls), 6, "Looks that reached ss")


class Doings(ProgramCase):
    @needs("audited")
    def test_it_starts_nothing_but_ss_writes_no_file_and_only_signals_through_the_pidfd(self):
        # Plants: F-OS-KILL, F-SIGKILL, F-WRITES, F-STARTS.
        run = self.seen("audited")
        rows = run.audit
        a = run.sessions["a"].pid
        kinds = {r[0] for r in rows}
        self.assertLessEqual(
            kinds, {"subprocess.Popen", "spawn", "connect", "pidfd_send_signal"}, "The kinds of thing it did"
        )
        for r in rows:
            if r[0] in ("subprocess.Popen", "spawn"):
                self.assertEqual(os.path.basename(r[1]), "ss", "A program it started")
        self.assertEqual({tuple(r[2][1:]) for r in rows if r[0] == "subprocess.Popen"}, {("-HOtinap", run.filter)})
        self.assertEqual(
            {(r[1], r[2]) for r in rows if r[0] == "connect"},
            {("127.0.0.1", run.ports[1].number)},
            "Where it connected",
        )
        self.assertEqual([r[1:3] for r in rows if r[0] == "pidfd_send_signal"], [[a, 15]])
        self.assertEqual(run.left, [[], [], []], "Files in its home, temp folder and working folder")


class Seams(ProgramCase):
    def own_port(self):
        p = Port("refuse")
        self.addCleanup(p.close)
        return str(p.number)

    def empty_stand(self):
        stand = Stand()
        self.addCleanup(stand.remove)
        return stand

    def refused(self, seams, args=()):
        stand = self.empty_stand()
        process = launch(stand, seams, args=args)
        self.addCleanup(stop, process)
        try:
            code = process.wait(5)
        except subprocess.TimeoutExpired:
            code = None
        err = read_text(os.path.join(stand.root, "err")).split("\n")[:-1]
        out = read_text(os.path.join(stand.root, "out"))
        return code, err, out, len(stand.calls())

    def assert_refused(self, seams, label, args=()):
        code, err, out, calls = self.refused(seams, args)
        self.assertEqual((code, len(err), out, calls), (2, 1, "", 0), label)
        return err[0]

    def test_a_bad_seam_value_or_mix_exits_2_before_any_ss_with_one_line(self):
        # Plant: F-SEAMS (a bad value taken, or the real value used in its place).
        s, p, q = self.own_port(), self.own_port(), self.own_port()
        good = {SSHD: s, PORTS: p, LOOK: "1"}
        cases = [
            ("The sshd port alone", {SSHD: s}),
            ("The ports alone", {PORTS: p}),
            ("The look alone", {LOOK: "1"}),
            ("The ports empty", {SSHD: s, PORTS: ""}),
            ("The sshd port empty", {SSHD: "", PORTS: p}),
            ("The sshd port and the look", {SSHD: s, LOOK: "1"}),
            ("The ports and the look", {PORTS: p, LOOK: "1"}),
        ]
        for value in ("0", "65536", "123456", "abc", "-1", "+5", "1.5", " 1001", "1001 ", "1001 1002", "1_001"):
            cases.append(("The sshd port %r" % value, dict(good, **{SSHD: value})))
        for value in (
            "0",
            "65536",
            "1001 1002 1003 1004 1005",
            "%s %s" % (p, p),
            "%s  %s" % (p, q),
            " " + p,
            p + " ",
            "%s,%s" % (p, q),
            "1001\t1002",
            "abc",
            "-1",
            "123456",
        ):
            cases.append(("The ports %r" % value, dict(good, **{PORTS: value})))
        for value in ("0", "0.0", "6", "5.1", "-1", "abc", "1.", ".5", "1e0", " 1", "1 ", "inf", "nan", "+1"):
            cases.append(("The look %r" % value, dict(good, **{LOOK: value})))
        for label, seams in cases:
            line = self.assert_refused(seams, label)
            self.assertTrue(line.startswith("agentspace-forwards: ") and len(line) > 21, label)

    def test_any_argument_exits_2_with_one_line(self):
        # Plant: F-ARGUMENT.
        seams = {SSHD: self.own_port(), PORTS: self.own_port(), LOOK: "1"}
        for args in (["x"], ["--help"], [""], ["a", "b"]):
            self.assert_refused(seams, "Arguments %r" % (args,), args)

    def test_good_seam_values_at_their_edges_are_taken(self):
        s = self.own_port()
        four = [self.own_port() for _ in range(4)]
        for label, ports, look in [
            ("Four ports and a look of 5", four, "5"),
            ("Ports 1 and 65535, a look of 0.05", ["1", "65535"], "0.05"),
            ("No look seam", four[:1], None),
            ("A look of 5.0", four[:1], "5.0"),
        ]:
            stand = self.empty_stand()
            seams = {SSHD: s, PORTS: " ".join(ports)}
            if look is not None:
                seams[LOOK] = look
            process = launch(stand, seams)
            self.addCleanup(stop, process)
            end = time.monotonic() + 8
            while not stand.calls() and process.poll() is None and time.monotonic() < end:
                time.sleep(0.05)
            calls = stand.calls()
            self.assertIsNone(process.poll(), label)
            self.assertGreaterEqual(len(calls), 1, label)
            self.assertEqual(
                calls[0]["argv"],
                ["-HOtinap", "( sport = :%s or %s )" % (s, " or ".join("sport = :" + p for p in ports))],
                label,
            )
            stop(process)

    def defaults(self, name):
        run = self.seen(name)
        self.assertGreaterEqual(run.proved, 1, "The program takes its ss from PATH")
        self.assertGreaterEqual(len(run.calls), 2, "Looks with no seams")
        self.assertEqual(
            run.calls[0]["argv"], ["-HOtinap", "( sport = :22 or sport = :8811 or sport = :53147 or sport = :53148 )"]
        )
        gap = run.calls[1]["t"] - run.calls[0]["t"]
        self.assertGreaterEqual(gap, 4.8, "Seconds between looks")
        self.assertLessEqual(gap, 6.0, "Seconds between looks")
        self.assertEqual(run.out, [])

    @needs("seams_unset")
    def test_with_every_seam_unset_the_real_ports_and_5_seconds_are_used(self):
        # Plants: F-DEFAULTS, F-LOOK-4.
        self.defaults("seams_unset")

    @needs("seams_empty")
    def test_with_every_seam_empty_the_real_ports_and_5_seconds_are_used(self):
        self.defaults("seams_empty")


class Files(unittest.TestCase):
    """Text checks of the program, its unit and the files beside them."""

    def test_the_program_runs_under_the_isolated_system_python(self):
        with open(PROGRAM) as fh:
            self.assertEqual(fh.readline(), "#!/usr/bin/python3 -I\n")

    def test_the_unit_is_as_pinned(self):
        # Plant: U-UNIT.
        sections = {}
        with open(os.path.join(UNIT_SYSTEM, UNIT)) as fh:
            for line in (ln.strip() for ln in fh):
                if line.startswith("["):
                    current = sections.setdefault(line, [])
                elif line and not line.startswith("#"):
                    current.append(line)  # pyright: ignore[reportPossiblyUnboundVariable]  # A section is first
        self.assertEqual(sorted(sections), ["[Install]", "[Service]", "[Unit]"])
        self.assertEqual(
            sorted(sections["[Service]"]),
            sorted(["Type=simple", "ExecStart=/usr/local/sbin/agentspace-forwards", "Restart=always", "RestartSec=5"]),
        )
        self.assertEqual(sections["[Install]"], ["WantedBy=multi-user.target"])
        self.assertEqual(len(sections["[Unit]"]), 1, "Lines in [Unit]")
        self.assertTrue(sections["[Unit]"][0].startswith("Description=") and "D191" in sections["[Unit]"][0])

    def test_no_other_file_of_box_system_names_a_seam(self):
        # Plant: U-SEAM (a unit setting a seam).
        found, read = [], []
        for name in sorted(os.listdir(UNIT_SYSTEM)):
            path = os.path.join(UNIT_SYSTEM, name)
            if name in ("install.sh", "agentspace-forwards") or not os.path.isfile(path):
                continue
            read.append(name)
            found += [name for _ in re.findall("AGENTSPACE_FORWARDS_", read_text(path))]
        self.assertIn(UNIT, read)
        self.assertEqual(found, [])


# The install step (P7).

SYSTEMCTL = r"""#!/bin/bash
d=${0%/*}
{ printf '%s' "$1"; for a in "${@:2}"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/calls"
/usr/bin/readlink /proc/$$/fd/0 >> "$d/stdins"
verb=$1
quiet=0
for a in "$@"; do if [ "$a" = --quiet ]; then quiet=1; fi; done
if [ -e "$d/fail-$verb" ]; then echo "systemctl: the stand-in fails $verb" >&2; exit "$(< "$d/fail-$verb")"; fi
case "$verb" in
  daemon-reload) exit 0 ;;
  is-enabled)
    if [ -e "$d/enabled" ]; then [ "$quiet" = 1 ] || echo enabled; exit 0; fi
    [ "$quiet" = 1 ] || echo disabled
    exit 1 ;;
  is-active)
    # Its program ends soon after its start, which systemd says about 60 ms later on a host (#0672).
    if [ -e "$d/dies-soon" ] && [ -e "$d/started" ] && [ $(( $(/usr/bin/date +%s%N) - $(< "$d/started") )) -gt 300000000 ]; then
      [ "$quiet" = 1 ] || echo activating
      exit 3
    fi
    if [ -e "$d/active" ]; then [ "$quiet" = 1 ] || echo active; exit 0; fi
    # A program that has ended at once is started again in 5 seconds, by the unit's Restart=always.
    if [ -e "$d/crashes" ]; then [ "$quiet" = 1 ] || echo activating; exit 3; fi
    [ "$quiet" = 1 ] || echo inactive
    exit 3 ;;
  enable) [ -e "$d/enable-does-nothing" ] || : > "$d/enabled"; exit 0 ;;
  start | restart)
    /usr/bin/date +%s%N > "$d/started"
    if [ -e "$d/start-crashes" ]; then /usr/bin/rm -f "$d/active"; : > "$d/crashes"; else : > "$d/active"; fi
    exit 0 ;;
esac
exit 64
"""

LINE = "Installed: agentspace-forwards ends a dead session that holds the board's ports (%s)"
WARN_HEAD = "install.sh: warning: the check that frees a dead session's board ports is not as pinned: "
WARN_TAIL = "; the host is usable, and the next sync tries again"

RELOAD = ("daemon-reload",)
ENABLED_Q = ("is-enabled", "--quiet", UNIT)
ENABLE = ("enable", "--quiet", UNIT)
ACTIVE_Q = ("is-active", "--quiet", UNIT)
START = ("start", UNIT)
RESTART = ("restart", UNIT)
CHECK = [("is-enabled", UNIT), ("is-active", UNIT)]
FRESH = [RELOAD, ENABLED_Q, ENABLE, RESTART] + CHECK
THERE = [ENABLED_Q, ACTIVE_Q] + CHECK


class StepBase(unittest.TestCase):
    def setUp(self):
        if AS_ROOT:
            self.skipTest("MUST NOT run as root: a step that left the seam would reach the real /etc")
        self.root = tempfile.mkdtemp(prefix="forwards-step-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.system, self.froot, self.stubs, self.cwd, self.home, self.tmp = (
            os.path.join(self.root, n) for n in ("system", "froot", "stubs", "cwd", "home", "tmp")
        )
        for d in (self.system, self.froot, self.stubs, self.cwd, self.home, self.tmp):
            os.mkdir(d)
        self.warnings = os.path.join(self.root, "warnings", "install-warnings")
        self.script = os.path.join(self.system, "install.sh")
        shutil.copyfile(SCRIPT, self.script)
        for name in ("agentspace-forwards", UNIT):
            shutil.copyfile(os.path.join(SYSTEM, name), os.path.join(self.system, name))
        with open(os.path.join(self.stubs, "systemctl"), "w") as fh:
            fh.write(SYSTEMCTL)
        os.chmod(os.path.join(self.stubs, "systemctl"), 0o755)
        self.program = os.path.join(self.froot, "usr", "local", "sbin", "agentspace-forwards")
        self.unit = os.path.join(self.froot, "etc", "systemd", "system", UNIT)

    def run_step(self):
        env = {
            "PATH": self.stubs + ":/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_ONLY": "forwards",
            "AGENTSPACE_FORWARDS_ROOT": self.froot,
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
        }
        # The script's own stdin is a pipe, so a systemctl that inherited it, not /dev/null, shows.
        r = subprocess.run(
            ["bash", "-c", 'umask 077; exec bash "$0"', self.script],
            env=env,
            cwd=self.cwd,
            input=b"",
            capture_output=True,
            timeout=60,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def step(self, state):
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The seam's run MUST exit 0")
        self.assertEqual((out.splitlines(), err), ([LINE % state], ""))

    def calls(self):
        return [tuple(ln.split("\t")) for ln in read_text(os.path.join(self.stubs, "calls")).split("\n") if ln]

    def forget(self):
        path = os.path.join(self.stubs, "calls")
        if os.path.exists(path):
            os.remove(path)

    def flag(self, name, text="", on=True):
        path = os.path.join(self.stubs, name)
        if on:
            with open(path, "w") as fh:
                fh.write(text)
        else:
            os.remove(path)

    def files(self):
        return sorted(
            os.path.relpath(os.path.join(d, f), self.froot) for d, _, names in os.walk(self.froot) for f in names
        )

    def mark(self, path):
        """What a write of any kind would change, the time set far back first."""
        os.utime(path, (1000000000, 1000000000))
        return self.marked(path)

    def marked(self, path):
        st = os.stat(path)
        with open(path, "rb") as fh:
            return (st.st_ino, st.st_mtime_ns, stat.S_IMODE(st.st_mode), fh.read())

    def assert_as_staged(self):
        for name, path, mode in (("agentspace-forwards", self.program, 0o755), (UNIT, self.unit, 0o644)):
            with open(path, "rb") as fh, open(os.path.join(self.system, name), "rb") as staged:
                self.assertTrue(fh.read() == staged.read(), "%s's bytes" % name)
            self.assertEqual(stat.S_IMODE(os.stat(path).st_mode), mode, "%s's mode" % name)


class StepRuns(StepBase):
    def test_a_fresh_root_gets_both_files_and_every_call_in_order(self):
        # Plants: S-NO-RELOAD, S-NO-ENABLE, S-MODE, S-STDIN.
        self.step("installed")
        self.assertEqual(self.calls(), FRESH)
        self.assert_as_staged()
        self.assertEqual(self.files(), ["etc/systemd/system/" + UNIT, "usr/local/sbin/agentspace-forwards"])
        self.assertEqual(read_text(self.warnings), "")
        stdins = read_text(os.path.join(self.stubs, "stdins")).split()
        self.assertEqual(stdins, ["/dev/null"] * len(FRESH), "Each systemctl call's stdin")

    def test_a_second_run_writes_nothing_and_does_not_restart(self):
        # Plants: S-RESTART-ALWAYS, S-REWRITE.
        self.step("installed")
        before = (self.mark(self.program), self.mark(self.unit))
        self.forget()
        self.step("already there")
        self.assertEqual(self.calls(), THERE)
        self.assertEqual((self.marked(self.program), self.marked(self.unit)), before)

    def test_a_changed_program_alone_is_replaced_and_the_service_restarted(self):
        # Plant: S-NEVER-RESTART.
        self.step("installed")
        with open(self.program, "ab") as fh:
            fh.write(b"# An older one\n")
        unit, inode = self.mark(self.unit), os.stat(self.program).st_ino
        self.forget()
        self.step("installed")
        self.assertEqual(self.calls(), [ENABLED_Q, RESTART] + CHECK)
        self.assert_as_staged()
        self.assertEqual(self.marked(self.unit), unit, "The unit MUST NOT be rewritten")
        self.assertNotEqual(os.stat(self.program).st_ino, inode, "Replaced by a rename")
        self.assertEqual(len(self.files()), 2, "No file left beside them")

    def test_a_changed_unit_alone_is_written_reloaded_and_the_service_restarted(self):
        # Plants: S-NEVER-RESTART, S-NO-RELOAD.
        self.step("installed")
        with open(self.unit, "ab") as fh:
            fh.write(b"# An older one\n")
        program = self.mark(self.program)
        self.forget()
        self.step("installed")
        self.assertEqual(self.calls(), [RELOAD, ENABLED_Q, RESTART] + CHECK)
        self.assert_as_staged()
        self.assertEqual(self.marked(self.program), program, "The program MUST NOT be rewritten")

    def test_a_program_in_another_mode_is_replaced(self):
        # Plant: S-BYTES-ONLY.
        self.step("installed")
        for mode in (0o644, 0o700, 0o775, 0o4755):
            os.chmod(self.program, mode)
            self.forget()
            self.step("installed")
            self.assertEqual(self.calls(), [ENABLED_Q, RESTART] + CHECK, "Mode %o" % mode)
            self.assert_as_staged()

    def test_a_stopped_service_is_started_with_nothing_written(self):
        # Plant: S-NO-START.
        self.step("installed")
        before = (self.mark(self.program), self.mark(self.unit))
        self.flag("active", on=False)
        self.forget()
        self.step("started")
        self.assertEqual(self.calls(), [ENABLED_Q, ACTIVE_Q, START] + CHECK)
        self.assertEqual((self.marked(self.program), self.marked(self.unit)), before)

    def test_a_disabled_running_service_is_enabled_and_not_started(self):
        self.step("installed")
        self.flag("enabled", on=False)
        self.forget()
        self.step("already there")
        self.assertEqual(self.calls(), [ENABLED_Q, ENABLE, ACTIVE_Q] + CHECK)

    def test_a_disabled_stopped_service_is_enabled_and_started(self):
        # Plant: S-NO-START.
        self.step("installed")
        self.flag("enabled", on=False)
        self.flag("active", on=False)
        self.forget()
        self.step("started")
        self.assertEqual(self.calls(), [ENABLED_Q, ENABLE, ACTIVE_Q, START] + CHECK)


class StepFailures(StepBase):
    def fails(self, reason, calls):
        """One warning whose reason matches `reason`, exit 0, no Installed line, and the calls."""
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The step MUST NOT fail the script")
        self.assertNotIn("Installed:", out)
        self.assertEqual(out, "")
        lines = err.splitlines()
        self.assertEqual(len(lines), 1, "Lines on stderr")
        self.assertRegex(lines[0], "^" + re.escape(WARN_HEAD) + reason + re.escape(WARN_TAIL) + "$")
        self.assertEqual(read_text(self.warnings), lines[0] + "\n", "The warnings file holds the line")
        self.assertEqual(self.calls(), calls)
        self.assertEqual([f for f in self.files() if f.endswith(".agentspace-new")], [])

    def locked(self, path):
        folder = os.path.dirname(path)
        os.makedirs(folder)
        os.chmod(folder, 0o500)
        self.addCleanup(os.chmod, folder, 0o755)

    def test_a_unit_that_cannot_be_written(self):
        # Plants: S-FAILS-SCRIPT, S-NO-WARNINGS-FILE.
        self.locked(self.unit)
        self.fails(
            re.escape("/etc/systemd/system/%s could not be written (install exited " % UNIT) + r"[1-9][0-9]*\)", []
        )
        self.assertFalse(os.path.exists(self.program), "The step stops at its first failure")

    def test_a_reload_that_fails(self):
        # Plant: S-NO-STOP.
        self.flag("fail-daemon-reload", "7")
        self.fails(re.escape("systemctl daemon-reload exited 7"), [RELOAD])
        self.assertFalse(os.path.exists(self.program), "The step stops at its first failure")

    def test_a_program_that_cannot_be_written(self):
        self.locked(self.program)
        self.fails(
            re.escape("/usr/local/sbin/agentspace-forwards could not be written (install exited ") + r"[1-9][0-9]*\)",
            [RELOAD, ENABLED_Q, ENABLE],
        )

    def test_a_program_that_cannot_be_replaced(self):
        # Plant: S-LEAVES-NEW.
        os.makedirs(self.program)
        self.fails(
            re.escape("/usr/local/sbin/agentspace-forwards could not be replaced (mv exited ") + r"[1-9][0-9]*\)",
            [RELOAD, ENABLED_Q, ENABLE],
        )
        self.assertEqual(os.listdir(self.program), [], "Nothing moved into the folder there")

    def test_an_enable_that_fails(self):
        # Plant: S-FAILS-SCRIPT.
        self.flag("fail-enable", "4")
        self.fails(re.escape("systemctl enable %s exited 4" % UNIT), [RELOAD, ENABLED_Q, ENABLE])
        self.assertFalse(os.path.exists(self.program), "The step stops at its first failure")

    def test_after_an_enable_that_failed_the_next_run_does_the_rest_and_restarts(self):
        # Plant: S-ENABLE-LATE (the program written before the enable, so the next run finds it as
        # staged and leaves the old one running).
        self.step("installed")
        with open(self.program, "ab") as fh:
            fh.write(b"# An older one\n")
        old = self.mark(self.program)
        self.flag("enabled", on=False)
        self.flag("fail-enable", "4")
        self.forget()
        self.fails(re.escape("systemctl enable %s exited 4" % UNIT), [ENABLED_Q, ENABLE])
        self.assertTrue(self.marked(self.program) == old, "The old program MUST stay until the enable works")
        self.flag("fail-enable", on=False)
        self.forget()
        self.step("installed")
        self.assertEqual(self.calls(), [ENABLED_Q, ENABLE, RESTART] + CHECK)
        self.assert_as_staged()

    def test_a_restart_that_fails(self):
        self.flag("fail-restart", "5")
        self.fails(re.escape("systemctl restart %s exited 5" % UNIT), [RELOAD, ENABLED_Q, ENABLE, RESTART])

    def test_a_start_that_fails(self):
        self.step("installed")
        self.flag("active", on=False)
        self.flag("fail-start", "6")
        self.forget()
        self.fails(re.escape("systemctl start %s exited 6" % UNIT), [ENABLED_Q, ACTIVE_Q, START])

    def test_a_service_not_active_after_the_step(self):
        # Plant: S-NO-CHECK.
        self.flag("start-crashes")
        self.fails(
            re.escape("after the step, %s is 'enabled activating' where 'enabled active' was expected" % UNIT), FRESH
        )

    def test_a_program_that_ends_soon_after_its_start_is_said(self):
        # It is active for the first look and activating a moment later, as 5 of 5 were on a host.
        self.flag("dies-soon")
        reason = re.escape("after the step, %s is 'enabled activating' where 'enabled active' was expected" % UNIT)
        self.fails(reason, FRESH)
        self.forget()
        os.remove(self.warnings)
        self.fails(reason, [ENABLED_Q, ACTIVE_Q, START] + CHECK)

    def test_a_service_not_enabled_after_the_step(self):
        # Plant: S-NO-CHECK.
        self.flag("enable-does-nothing")
        self.fails(
            re.escape("after the step, %s is 'disabled active' where 'enabled active' was expected" % UNIT), FRESH
        )


class StepPlace(unittest.TestCase):
    """Where the step is called on the host's path."""

    def test_the_step_is_called_once_right_after_the_gh_step(self):
        # Plant: S-PLACE.
        with open(SCRIPT) as fh:
            lines = fh.read().split("\n")
        self.assertEqual(
            (lines.count("gh_step"), lines.count("forwards_step"), lines.count("install_environment")), (1, 1, 1)
        )
        after = [ln for ln in lines[lines.index("gh_step") + 1 :] if ln.strip() and not ln.startswith("#")]
        self.assertEqual(after[0], "forwards_step")

    def test_the_step_is_run_so_its_failure_never_fails_the_install(self):
        with open(SCRIPT) as fh:
            self.assertEqual(fh.read().count("\nforwards_step() { install_forwards || true; }\n"), 1)


if __name__ == "__main__":
    unittest.main()
