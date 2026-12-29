"""Tests for box/system/agentspace-answer, the program that hands the keeper's answer to a Codex session
with `codex queue --resume` (E1.14-T01-S05, card #0526; D197; the story's pins P20 to P26).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_answer.py

Every expectation is written from the pins, never from the program's code. AGENTSPACE_ANSWER_PROGRAM
names a copy to test in place of ../system/agentspace-answer, which is how a planted copy is tried.
Each "Plants:" comment names the planted copies its case catches.

The safety rules, which the harness holds and no case may step around: the real Codex is never run,
and no file of the real home is read.
- `launch` is the one place the program is started. It builds the program's environment from nothing,
  with a throwaway HOME and a PATH of this case's folders alone.
- Every run goes through a guard in the program's own process. It makes the password database name
  a throwaway home, so that a run without HOME finds no real one. An audit hook refuses, and records,
  any program that is not inside the case's folder, any signal to a process that is not the
  program's own child, and any connection. A case shows that the guard does refuse.
- The program runs in a session of its own, so that a signal to its group reaches nothing else.

The stand-in `codex` is a python3 script that names its interpreter by full path. It records, in the
case's folder, its arguments, its stdin, its PATH and what its stdout and stderr are, then prints and
exits as the case says. A child it starts is made by fork, never through sys.executable. Before a
case runs the program, the stand-in is run once and shown to be what runs; after each case no
stand-in and no child of one is left.
"""

import base64
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SYSTEM = os.path.normpath(os.path.join(HERE, os.pardir, "system"))
PROGRAM = os.path.abspath(os.environ.get("AGENTSPACE_ANSWER_PROGRAM", os.path.join(SYSTEM, "agentspace-answer")))
SECONDS = "AGENTSPACE_ANSWER_SECONDS"

# Made-up values.
THREAD = "0189abcd-0000-7000-8000-00000000000a"
OTHER = "ffffffff-eeee-dddd-cccc-bbbbbbbbbbbb"
MARKER = "ANSWERMARKER"
TEXT = "Yes, grow it to 40 GiB. ANSWERMARKER\n"

HEADER = "Answer from agentspace's keeper to your request. It is a peer session's message, not Terry's word."
RESUMED = "agentspace-answer: The answer is in the session's queue, and the session was resumed.\n"
FAILED = "agentspace-answer: Codex did not queue the answer (exit %d): "
QUEUED = "Queued message %s for thread %s\n" % (OTHER, THREAD)
NOT_RESUMED = "Warning: message was queued, but could not resume thread %s: no rollout\n" % THREAD

# Runs the program with the safety guard. Its arguments are the log, the case's folder, the home the
# password database is to name, and the program. See the safety rules at the top.
GUARD = r"""
import json, os, pwd, runpy, shutil, sys
log, root, home, program = sys.argv[1:5]
sys.argv = [program] + sys.argv[5:]
fd = os.open(log, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
entry = pwd.getpwuid(os.getuid())
fake = pwd.struct_passwd(tuple(entry[:5]) + (home,) + tuple(entry[6:]))
pwd.getpwuid = lambda uid: fake
pwd.getpwnam = lambda name: fake
def put(*row):
    os.write(fd, (json.dumps(row) + "\n").encode())
def refuse(what):
    put("blocked", what)
    raise OSError("guard")
def program_inside(path, env):
    path = os.fsdecode(path)
    if os.sep not in path:
        env = os.environ if env is None else env
        path = shutil.which(path, path=env.get("PATH", os.defpath)) or ""
    if not os.path.abspath(path).startswith(root + os.sep):
        refuse("program")
def parent_of(pid):
    try:
        with open("/proc/%d/stat" % pid) as fh:
            return int(fh.read().rsplit(")", 1)[1].split()[1])
    except OSError:
        return None
def signal_to(kind, pid):
    put("signal", kind, pid)
    if pid != os.getpid() and (pid <= 1 or parent_of(pid) not in (os.getpid(), None)):
        refuse("signal")
def hook(event, args):
    if event == "subprocess.Popen":
        put("popen", [os.fsdecode(a) for a in args[1]] if not isinstance(args[1], str) else args[1])
        program_inside(args[0], args[3])
    elif event in ("os.posix_spawn", "os.exec"):
        program_inside(args[0], args[2])
    elif event in ("os.system", "os.fork", "os.forkpty", "os.spawn"):
        refuse("another way to start a process")
    elif event in ("socket.connect", "socket.getaddrinfo"):
        refuse("a connection")
    elif event == "os.kill":
        signal_to(event, args[0])
    elif event == "os.killpg":
        put("signal", event, args[0])
        if args[0] != os.getpgrp() and parent_of(args[0]) != os.getpid():
            refuse("signal")
    elif event == "signal.pidfd_send_signal":
        with open("/proc/self/fdinfo/%d" % args[0]) as fh:
            for line in fh:
                if line.startswith("Pid:"):
                    signal_to(event, int(line.split()[1]))
sys.addaudithook(hook)
for closed in json.loads(os.environ.pop("GUARD_CLOSES", "[]")):
    os.close(closed)
    name = ("stdin", "stdout", "stderr")[closed]
    setattr(sys, name, None)
    setattr(sys, "__%s__" % name, None)
runpy.run_path(program, run_name="__main__")
"""

# The stand-in codex. TAG names which one it is, and BOX is the case's folder of records.
STANDIN = r"""#!/usr/bin/python3 -I
import base64, json, os, signal, stat, sys, time
TAG, BOX = @TAG@, @BOX@
if sys.argv[1:] == ["--standin-check"]:
    print("stand-in", TAG, sys.version_info[0])
    sys.exit(0)
try:
    with open(os.path.join(BOX, "conf.json")) as fh:
        conf = json.load(fh)
except OSError:
    conf = {}
def pid_file(name, pid):
    with open(os.path.join(BOX, "pids"), "a") as fh:
        fh.write("%s %d\n" % (name, pid))
pid_file("codex", os.getpid())
def kind(fd):
    s = os.fstat(fd)
    return {"regular": stat.S_ISREG(s.st_mode), "links": s.st_nlink, "fifo": stat.S_ISFIFO(s.st_mode),
            "file": [s.st_dev, s.st_ino]}
info = {"tag": TAG, "stdin": os.readlink("/proc/self/fd/0"), "stdin_bytes": 0, "out": kind(1), "err": kind(2),
        "path": os.environ.get("PATH"), "home": os.environ.get("HOME"),
        "codex_home": os.environ.get("CODEX_HOME"), "argc": len(sys.argv) - 1}
if info["stdin"] == "/dev/null":
    info["stdin_bytes"] = len(sys.stdin.buffer.read(65536))
with open(os.path.join(BOX, "argv"), "wb") as fh:
    for a in sys.argv[1:]:
        fh.write(os.fsencode(a) + b"\0")
with open(os.path.join(BOX, "info.json"), "w") as fh:
    json.dump(info, fh)
with open(os.path.join(BOX, "runs"), "a") as fh:
    fh.write(TAG + "\n")
def child(name, keep):
    pid = os.fork()
    if pid == 0:
        os.close(0)
        if not keep:
            os.close(1)
            os.close(2)
        time.sleep(40)
        os._exit(0)
    pid_file(name, pid)
if conf.get("holder"):
    child("holder", True)
if conf.get("bystander"):
    child("bystander", False)
if conf.get("ignore_term"):
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGHUP, signal.SIG_IGN)
for name, stream in (("stdout", sys.stdout), ("stderr", sys.stderr)):
    stream.buffer.write(base64.b64decode(conf.get(name, "")))
    stream.flush()
time.sleep(conf.get("sleep", 0))
if conf.get("signal"):
    os.kill(os.getpid(), conf["signal"])
    time.sleep(10)
sys.exit(conf.get("code", 0))
"""


def running(pid):
    try:
        with open("/proc/%d/stat" % pid) as fh:
            return fh.read().rsplit(")", 1)[1].split()[0] not in "ZX"
    except OSError:
        return False


class Result:
    def __init__(self, code, out, err, elapsed, events):
        self.code, self.out, self.err, self.elapsed, self.events = code, out, err, elapsed, events

    def named(self, kind):
        return [e[1:] for e in self.events if e[0] == kind]


class Base(unittest.TestCase):
    """One case's folders, its stand-ins and `launch`."""

    fnm = True  # A stand-in at the fnm path of the throwaway HOME.

    def setUp(self):
        self.root = os.path.realpath(tempfile.mkdtemp(prefix="answer-test-"))
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.addCleanup(self.none_left)
        self.home, self.pwhome, self.tmp, self.work, self.box, self.p1, self.p2 = (
            os.path.join(self.root, n) for n in ("home dir", "pwhome", "tmp", "work", "box", "p1", "p2")
        )
        for d in (self.home, self.pwhome, self.tmp, self.work, self.box, self.p1, self.p2):
            os.mkdir(d)
        self.in_work = []  # What a case itself puts into the working folder.
        self.path = [self.p1, self.p2]
        self.runs = 0
        self.conf()  # A stand-in that queues the answer, until a case says otherwise.
        if self.fnm:
            self.fnm_codex(self.home, "fnm")

    def none_left(self):
        """Ends every child of a stand-in by the PID it recorded, and no stand-in may be running."""
        left = []
        for name, pid in self.pids():
            if running(pid):
                if name == "codex":
                    left.append(name)
                os.kill(pid, signal.SIGKILL)
                end = time.monotonic() + 5
                while running(pid) and time.monotonic() < end:
                    time.sleep(0.02)
        self.assertEqual(len(left), 0, "A stand-in codex was left running")

    def write_standin(self, path, tag, mode=0o755):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as fh:
            fh.write(STANDIN.replace("@TAG@", repr(tag)).replace("@BOX@", repr(self.box)))
        os.chmod(path, mode)
        if mode & 0o100:  # Shown to be what runs, under python3, before the program runs it.
            r = subprocess.run([path, "--standin-check"], env={}, stdout=subprocess.PIPE, timeout=30)
            self.assertEqual(r.stdout.decode(), "stand-in %s 3\n" % tag)

    def fnm_codex(self, home, tag, mode=0o755):
        """Places a stand-in as fnm places codex: aliases/default is a link to the version's folder,
        and bin/codex a link to the package's script. Returns the folder of the alias path."""
        base = os.path.join(home, ".local", "share", "fnm")
        installation = os.path.join(base, "node-versions", "v24.0.0", "installation")
        script = os.path.join(installation, "lib", "node_modules", "@openai", "codex", "bin", "codex.js")
        self.write_standin(script, tag, mode)
        os.mkdir(os.path.join(installation, "bin"))
        os.symlink("../lib/node_modules/@openai/codex/bin/codex.js", os.path.join(installation, "bin", "codex"))
        os.mkdir(os.path.join(base, "aliases"))
        os.symlink(installation, os.path.join(base, "aliases", "default"))
        return os.path.join(base, "aliases", "default", "bin")

    def conf(self, stdout=QUEUED, stderr="", **more):
        def coded(value):
            raw = value if isinstance(value, bytes) else value.encode("utf-8")
            return base64.b64encode(raw).decode()

        with open(os.path.join(self.box, "conf.json"), "w") as fh:
            json.dump(dict(more, stdout=coded(stdout), stderr=coded(stderr)), fh)

    def forget(self):
        for name in ("argv", "info.json", "runs", "conf.json"):
            path = os.path.join(self.box, name)
            if os.path.exists(path):
                os.remove(path)
        self.conf()

    def environment(self, extra=None):
        env = {"HOME": self.home, "PATH": ":".join(self.path), "TMPDIR": self.tmp}
        for name, value in (extra or {}).items():
            if value is None:
                env.pop(name, None)
            else:
                env[name] = value
        return env

    def launch(self, args, env):
        """Starts the program. The one place it is started: see the safety rules at the top."""
        for value in (env.get("HOME", ""), env.get("PATH", "")):
            for part in value.split(":"):  # A part that is not absolute is read in the working folder.
                if part and not os.path.abspath(os.path.join(self.work, part)).startswith(self.root + os.sep):
                    raise AssertionError("HOME and PATH MUST be inside the case's folder")
        self.runs += 1
        log = os.path.join(self.root, "log%d" % self.runs)
        command = [sys.executable, "-I", "-B", "-c", GUARD, log, self.root, self.pwhome, PROGRAM]
        process = subprocess.Popen(
            command + list(args),
            env=env,
            cwd=self.work,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
        )
        process.log = log  # pyright: ignore[reportAttributeAccessIssue]  # The case reads it back from the process
        return process

    def finish(self, process, stdin, began):
        try:
            out, err = process.communicate(stdin, timeout=25)
        except subprocess.TimeoutExpired:
            process.kill()
            for _, pid in self.pids():
                if running(pid):
                    os.kill(pid, signal.SIGKILL)
            process.communicate()
            self.fail("The program did not end inside 25 seconds")
        elapsed = time.monotonic() - began
        events = []
        if os.path.exists(process.log):
            with open(process.log) as fh:
                events = [json.loads(line) for line in fh]
        result = Result(
            process.returncode, out.decode("utf-8", "replace"), err.decode("utf-8", "replace"), elapsed, events
        )
        for stream, text in (("stdout", result.out), ("stderr", result.err)):
            self.assertFalse("Traceback" in text, "A traceback on %s" % stream)
            self.assertFalse(THREAD in text.lower(), "The thread on %s" % stream)
            self.assertFalse(MARKER in text, "The answer's text on %s" % stream)
        self.assertEqual(result.named("blocked"), [], "What the guard refused")
        self.assertEqual(os.listdir(self.tmp), [], "A file left in the temporary folder")
        self.assertEqual(os.listdir(self.work), self.in_work, "A file left in the working folder")
        return result

    def answer(self, text: str | bytes = TEXT, args=(THREAD,), env=None):
        data = text if isinstance(text, bytes) else text.encode("utf-8")
        began = time.monotonic()
        return self.finish(self.launch(args, self.environment(env)), data, began)

    # What the stand-ins recorded.

    def ran(self):
        path = os.path.join(self.box, "runs")
        if not os.path.exists(path):
            return []
        with open(path) as fh:
            return fh.read().split()

    def pids(self):
        path = os.path.join(self.box, "pids")
        if not os.path.exists(path):
            return []
        with open(path) as fh:
            return [(line.split()[0], int(line.split()[1])) for line in fh]

    def args(self):
        with open(os.path.join(self.box, "argv"), "rb") as fh:
            return fh.read().split(b"\0")[:-1]

    def info(self):
        with open(os.path.join(self.box, "info.json")) as fh:
            return json.load(fh)

    def assert_success(self, r, tag="fnm"):
        self.assertEqual((r.code, r.out, r.err), (0, RESUMED, ""))
        self.assertEqual(self.ran(), [tag], "The one stand-in that ran, once")

    def assert_line(self, r, code):
        self.assertEqual(r.code, code, "The exit code")
        self.assertEqual(r.out, "", "Nothing on stdout")
        self.assertTrue(
            r.err.endswith("\n") and r.err.count("\n") == 1, "One line on stderr, not %d" % r.err.count("\n")
        )
        self.assertTrue(r.err.startswith("agentspace-answer: "), "The line names the program")


class Harness(Base):
    def test_the_guard_refuses_a_program_outside_the_case_and_names_the_false_home(self):
        # Proves the guard itself.
        probe = os.path.join(self.root, "probe.py")
        with open(probe, "w") as fh:
            fh.write(
                "import os, pwd, signal, subprocess\n"
                "print(os.path.basename(pwd.getpwuid(os.getuid()).pw_dir))\n"
                "print(os.path.basename(os.path.expanduser('~')))\n"
                "for go in (lambda: subprocess.run(['/bin/true']),\n"
                "           lambda: subprocess.run('true', shell=True),\n"
                "           lambda: os.system('true'),\n"
                "           lambda: os.kill(1, 0)):\n"
                "    try:\n        go()\n    except OSError as e:\n        print(e)\n"
            )
        log = os.path.join(self.root, "probe.log")
        r = subprocess.run(
            [sys.executable, "-I", "-B", "-c", GUARD, log, self.root, self.pwhome, probe],
            env={},
            capture_output=True,
            timeout=30,
        )
        self.assertEqual(r.stdout.decode().split(), ["pwhome", "pwhome", "guard", "guard", "guard", "guard"])


class Source(unittest.TestCase):
    """What is read from the program's text."""

    def setUp(self):
        with open(PROGRAM, encoding="utf-8") as fh:
            self.text = fh.read()

    def test_the_shebang_runs_python_isolated(self):
        self.assertEqual(self.text.split("\n", 1)[0], "#!/usr/bin/python3 -I")

    def test_no_seam_but_the_one(self):
        # P26. Plants: another environment seam, such as one that names the codex to run.
        self.assertEqual(sorted(set(re.findall(r"AGENTSPACE_[A-Z_]+", self.text))), [SECONDS])


class Usage(Base):
    """P20."""

    def test_help_alone_exits_0(self):
        for arg in ("-h", "--help"):
            with self.subTest(arg):
                r = self.answer(b"", args=[arg])
                self.assertEqual((r.code, r.err), (0, ""))
                self.assertTrue("agentspace-answer" in r.out, "The usage names the program")
                self.assertEqual(self.ran(), [])

    def test_anything_but_one_uuid_is_usage_exit_2_and_the_value_is_not_echoed(self):
        # Plants: a name passed to codex, a check that lets a newline through, help found inside a
        # value, a second argument ignored, and the value put in the message.
        cases = [
            [],
            ["VALUEMARKER-session"],
            [""],
            ["--helpVALUEMARKER"],
            ["-hVALUEMARKER"],
            ["VALUEMARKER --help"],
            ["--last"],
            [THREAD + "\n"],
            [" " + THREAD],
            [THREAD + " "],
            [THREAD + "0"],
            ["0" + THREAD],
            ["{%s}" % THREAD],
            ["urn:uuid:" + THREAD],
            [THREAD.replace("-", "")],
            [THREAD.replace("a", "g")],
            [THREAD, "VALUEMARKER"],
            [THREAD, "--help"],
            ["--help", THREAD],
            ["--thread", THREAD],
            [THREAD, THREAD],
            [OTHER.replace("-", "_")],
        ]
        for number, args in enumerate(cases):
            with self.subTest(number=number):
                self.forget()
                r = self.answer(args=args)
                self.assertEqual((r.code, r.out), (2, ""))
                self.assertTrue("agentspace-answer" in r.err, "The usage names the program")
                self.assertFalse("VALUEMARKER" in r.err, "The value is echoed")
                self.assertEqual(self.ran(), [], "Codex MUST NOT run")

    def test_an_upper_case_thread_is_lowercased(self):
        r = self.answer(args=[THREAD.upper()])
        self.assert_success(r)
        self.assertTrue(self.args()[2] == THREAD.encode(), "The thread codex got")


class Stdin(Base):
    """P21."""

    def refused(self, text):
        self.forget()
        r = self.answer(text)
        self.assert_line(r, 1)
        self.assertTrue("nothing was queued" in r.err, "It says nothing was queued")
        self.assertEqual(self.ran(), [], "Codex MUST NOT run")

    def test_what_is_refused(self):
        # Plants: each check left out, the limit off by one, a lenient decode, and a NUL left to
        # the call, which fails.
        cases = {
            "empty": b"",
            "spaces": b"   ",
            "blank lines": b" \n\t\r\n",
            "16385 bytes": b"a" * 16385,
            "16385 bytes of 2": "é".encode() * 8192 + b"a",
            "not utf-8": b"\xff\xfe " + MARKER.encode(),
            "half a character": MARKER.encode() + b" \xc3",
            "a surrogate": b"\xed\xa0\x80",
            "a nul": MARKER.encode() + b"\x00 after",
            "a nul alone": b"\x00",
            "a nul at the end": b"yes\x00",
        }
        for name, text in cases.items():
            with self.subTest(name):
                self.refused(text)

    def test_16384_bytes_are_accepted(self):
        for text in ("a" * 16384, "é" * 8192):
            with self.subTest(length=len(text)):
                self.forget()
                self.assert_success(self.answer(text))
                self.assertEqual(len(self.args()[-1]), len("--message=%s\n\n" % HEADER) + 16384)

    def test_a_long_input_is_not_read_whole(self):
        process = self.launch([THREAD], self.environment())
        began, total, wrote = time.monotonic(), 64 * 1024 * 1024, 0
        try:
            while wrote < total:
                wrote += os.write(process.stdin.fileno(), b"a" * 65536)  # pyright: ignore[reportOptionalMemberAccess]  # Piped
        except BrokenPipeError:
            pass
        try:
            process.stdin.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        except BrokenPipeError:
            pass
        process.stdin = None
        r = self.finish(process, None, began)
        self.assert_line(r, 1)
        self.assertLess(wrote, 8 * 1024 * 1024, "Bytes the program let in")
        self.assertEqual(self.ran(), [])


class Which(Base):
    """P22."""

    fnm = False

    def first_of_path(self, folder):
        first = self.info()["path"].split(":")[0]
        self.assertTrue(first in (folder, os.path.realpath(folder)), "The child's PATH begins with codex's folder")

    def test_fnm_wins_over_path_and_its_folder_comes_first(self):
        # Plants: PATH looked at first, the folder of the link's target put on PATH (node is beside
        # the link, not beside the script), the folder put last, and PATH replaced.
        folder = self.fnm_codex(self.home, "fnm")
        self.write_standin(os.path.join(self.p1, "codex"), "p1")
        self.assert_success(self.answer(), "fnm")
        self.first_of_path(folder)
        self.assertEqual(self.info()["path"].split(":")[1:], self.path, "The rest of PATH, after it")

    def test_path_s_first_codex_when_fnm_has_none(self):
        self.write_standin(os.path.join(self.p1, "codex"), "p1")
        self.write_standin(os.path.join(self.p2, "codex"), "p2")
        self.assert_success(self.answer(), "p1")
        self.first_of_path(self.p1)

    def test_a_later_folder_of_path(self):
        self.write_standin(os.path.join(self.p2, "codex"), "p2")
        self.assert_success(self.answer(), "p2")
        self.first_of_path(self.p2)

    def test_an_fnm_codex_that_is_not_executable_is_passed_over(self):
        # Plants: a test for existence in place of one for being executable.
        self.fnm_codex(self.home, "fnm", mode=0o644)
        self.write_standin(os.path.join(self.p1, "codex"), "p1")
        self.assert_success(self.answer(), "p1")

    def test_a_codex_on_path_that_is_not_executable_is_passed_over(self):
        self.write_standin(os.path.join(self.p1, "codex"), "p1", mode=0o644)
        self.write_standin(os.path.join(self.p2, "codex"), "p2")
        self.assert_success(self.answer(), "p2")

    def test_no_codex_at_all(self):
        for name, env in (("a PATH without it", {}), ("an empty PATH", {"PATH": ""})):
            with self.subTest(name):
                r = self.answer(env=env)
                self.assert_line(r, 1)
                self.assertTrue("not found" in r.err and "Codex" in r.err, "It says Codex was not found")

    def test_only_absolute_folders_of_path_are_searched(self):
        # M2. Plants: a codex run from the working folder, through an empty part of PATH or ".", or
        # from a folder beside it.
        self.write_standin(os.path.join(self.work, "codex"), "work")
        self.write_standin(os.path.join(self.p1, "codex"), "p1")
        self.in_work = ["codex"]
        for path in ("", ":", ".", "../p1", ":.:../p1:"):
            with self.subTest(path=path):
                self.forget()
                r = self.answer(env={"PATH": path})
                self.assert_line(r, 1)
                self.assertTrue("not found" in r.err and "Codex" in r.err, "It says Codex was not found")
                self.assertEqual(self.ran(), [])
        self.write_standin(os.path.join(self.p2, "codex"), "p2")
        self.forget()
        self.assert_success(self.answer(env={"PATH": ":.:../p1:" + self.p2}), "p2")

    def test_no_path_still_finds_fnm(self):
        folder = self.fnm_codex(self.home, "fnm")
        self.assert_success(self.answer(env={"PATH": None}), "fnm")
        self.first_of_path(folder)

    def test_home_unset_or_empty_is_the_login_user_s_home(self):
        # M2, too: codex gets that home. Plants: HOME read without a fallback, an empty HOME taken as a
        # folder, and codex run without a HOME.
        folder = self.fnm_codex(self.pwhome, "pw")
        self.write_standin(os.path.join(self.p1, "codex"), "p1")
        for value in (None, ""):
            with self.subTest(unset=value is None):
                self.forget()
                self.assert_success(self.answer(env={"HOME": value}), "pw")
                self.assertTrue(self.info()["home"] == self.pwhome, "The HOME codex got")
                self.first_of_path(folder)

    def test_home_wins_over_the_login_user_s_home(self):
        self.fnm_codex(self.pwhome, "pw")
        self.fnm_codex(self.home, "fnm")
        self.assert_success(self.answer(), "fnm")

    def test_the_rest_of_the_environment_reaches_codex(self):
        # Plants: a child environment built from nothing, which loses Codex's own settings.
        self.fnm_codex(self.home, "fnm")
        self.assert_success(self.answer(env={"CODEX_HOME": os.path.join(self.root, "codex-home")}))
        info = self.info()
        self.assertTrue(info["home"] == self.home, "HOME")
        self.assertTrue(info["codex_home"] == os.path.join(self.root, "codex-home"), "CODEX_HOME")


class Call(Base):
    """P23 and P24."""

    def message(self, text):
        return b"--message=" + (HEADER + "\n\n" + text).encode("utf-8")

    def test_the_arguments_are_exactly_these(self):
        # Plants: another order, --message and its value as two arguments, --resume left out.
        r = self.answer()
        self.assert_success(r)
        self.assertEqual(self.info()["argc"], 5)
        got = self.args()
        self.assertEqual(got[:2] + got[3:4], [b"queue", b"--thread", b"--resume"])
        self.assertTrue(got[2] == THREAD.encode(), "The thread")
        self.assertTrue(got[4] == self.message(TEXT), "The message")

    def test_the_text_arrives_unchanged(self):
        # Plants: a shell, the text stripped, newlines translated, and a value that begins with a
        # dash taken for an option.
        cases = {
            "leading dash": "--help\n",
            "a dash alone": "-",
            "a shell's characters": "$(touch PWNED) `touch PWNED` ; touch PWNED & | > PWNED $HOME *\n",
            "quotes": "\"double\" 'single' \\back\\slash\n",
            "newlines": "\n\none\n\ntwo\n\n\n",
            "no newline": "one line",
            "carriage returns": "a\r\nb\rc\r\n",
            "unicode": "Grüße, 東京 🚀\n",
            "space around": "  indented  ",
            "byte order mark": "\ufeffafter a mark",
            "control": "a\x01b\x1bc\x7fd\n",
        }
        for name, text in cases.items():
            with self.subTest(name):
                self.forget()
                r = self.answer(text)
                self.assert_success(r)
                self.assertEqual(self.info()["argc"], 5)
                self.assertTrue(self.args()[4] == self.message(text), "The message differs")

    def test_a_posix_locale_changes_nothing(self):
        # Plants: the locale's encoding used for stdin or for the argument.
        text = "Grüße, 東京 🚀\n"
        for name in ("C", "POSIX"):
            with self.subTest(name):
                self.forget()
                self.assert_success(self.answer(text, env={"LC_ALL": name}))
                self.assertTrue(self.args()[4] == self.message(text), "The message differs")

    def test_one_process_with_no_shell(self):
        r = self.answer()
        self.assert_success(r)
        self.assertEqual(len(r.named("popen")), 1, "Processes the program started")

    def test_stdin_is_dev_null_and_the_streams_are_unnamed_files(self):
        # Plants: codex given the program's stdin, pipes for its output, a named temporary file
        # that stays, and its output inherited.
        self.assert_success(self.answer())
        info = self.info()
        self.assertEqual((info["stdin"], info["stdin_bytes"]), ("/dev/null", 0))
        for name in ("out", "err"):
            self.assertFalse(info[name]["fifo"], "std%s is a pipe" % name)
            self.assertTrue(info[name]["regular"], "std%s is not a file" % name)
            self.assertEqual(info[name]["links"], 0, "The number of names of the file behind std%s" % name)

    def test_closed_streams(self):
        # Plants: a sys.stdout of None written to. Codex's own three streams are what they always are.
        for closed, code in (([1], 0), ([1, 2], 0), ([0], 1), ([0, 1, 2], 1)):
            with self.subTest(closed=closed):
                self.forget()
                r = self.answer(env={"GUARD_CLOSES": json.dumps(closed)})
                self.assertEqual((r.code, r.out), (code, ""))
                self.assertEqual(r.err.count("\n"), 1 if closed == [0] else 0, "Lines on stderr")
                self.assertEqual(self.ran(), [] if code else ["fnm"])
                if not code:
                    info = self.info()
                    self.assertEqual((info["stdin"], info["out"]["links"], info["err"]["links"]), ("/dev/null", 0, 0))


class Outcomes(Base):
    """P25."""

    def run_codex(self, **conf):
        self.forget()
        self.conf(**conf)
        r = self.answer()
        self.assertEqual(self.ran(), ["fnm"], "Codex ran once")
        return r

    def test_queued_and_resumed_on_either_stream(self):
        for name, conf in (
            ("stdout", {}),
            ("stderr", {"stdout": "", "stderr": QUEUED}),
            ("after other lines", {"stdout": "one\n" + QUEUED + "three\n", "stderr": "note\n"}),
        ):
            with self.subTest(name):
                r = self.run_codex(**conf)
                self.assertEqual((r.code, r.out, r.err), (0, RESUMED, ""))

    def test_words_that_are_not_codex_s_warning_leave_it_resumed(self):
        # M4. Plants: "could not resume" matched anywhere, and any warning taken for that one.
        cases = {
            "in a line of the answer": {"stderr": "The host could not resume its work\n"},
            "a warning inside a line": {"stdout": QUEUED + "It said: Warning: could not resume\n"},
            "another warning": {"stderr": "Warning: a new version is out\n"},
            "on two lines": {"stderr": "Warning: a new version is out\nIt could not resume\n"},
        }
        for name, conf in cases.items():
            with self.subTest(name):
                r = self.run_codex(**conf)
                self.assertEqual((r.code, r.out, r.err), (0, RESUMED, ""))

    def assert_not_resumed(self, r):
        self.assert_line(r, 3)
        self.assertTrue("queued" in r.err and "not resumed" in r.err, "Queued, and not resumed")
        self.assertTrue("next" in r.err and "opened" in r.err, "Read when the session is next opened")

    def test_queued_but_not_resumed_is_exit_3(self):
        # Plants: exit 0 beside the warning, the warning matched in one case alone, or on one
        # stream alone.
        cases = {
            "warning on stderr": {"stderr": NOT_RESUMED},
            "warning on stdout": {"stdout": QUEUED + NOT_RESUMED},
            "another case": {"stderr": "WARNING: Could Not Resume thread\n"},
            "before the queued line": {"stdout": NOT_RESUMED + QUEUED, "stderr": ""},
        }
        for name, conf in cases.items():
            with self.subTest(name):
                r = self.run_codex(**conf)
                self.assert_not_resumed(r)
                self.assertFalse("not understood" in r.err, "Codex's answer was understood")

    def test_exit_0_without_the_queued_line_is_exit_3_and_not_understood(self):
        # Plants: any exit of 0 taken as success, and Codex's words matched anywhere (M4).
        cases = {
            "nothing": {"stdout": ""},
            "something else": {"stdout": "Done. SOMETHINGELSE\n"},
            "the warning alone": {"stdout": "", "stderr": NOT_RESUMED},
            "another word": {"stdout": "queued messag\n"},
            "the words inside a line": {"stdout": "The answer said: Queued message 1\n"},
        }
        for name, conf in cases.items():
            with self.subTest(name):
                r = self.run_codex(**conf)
                self.assert_line(r, 3)
                self.assertTrue("not understood" in r.err, "Codex's answer was not understood")

    def test_exit_3_carries_codex_s_last_line(self):
        for stdout, stderr in (("", "first\nDETAILLINE\n\n"), ("first\nDETAILLINE\n", "")):
            with self.subTest(from_stderr=bool(stderr)):
                r = self.run_codex(stdout=stdout, stderr=stderr)
                self.assert_line(r, 3)
                self.assertTrue("DETAILLINE" in r.err, "Codex's last line")
                self.assertFalse("first" in r.err, "Its last line alone")

    def test_a_failure_is_exit_1_with_codex_s_exit_and_last_line(self):
        # Plants: another exit code passed on, and the first line or stdout preferred.
        cases = [
            (1, "", "error: no such thread\n", "error: no such thread"),
            (2, "It is not " + QUEUED, "first\nlast of stderr\n\n\n", "last of stderr"),
            (101, "first\nlast of stdout\n\n", "", "last of stdout"),
            (3, "out line\n", "err line\n", "err line"),
            (1, "", "no newline at the end", "no newline at the end"),
        ]
        for code, stdout, stderr, detail in cases:
            with self.subTest(code=code, detail=detail):
                r = self.run_codex(stdout=stdout, stderr=stderr, code=code)
                self.assert_line(r, 1)
                self.assertEqual(r.err, FAILED % code + detail + "\n")

    def test_a_failure_after_the_queued_line_may_have_queued_it(self):
        # Plants: "Queued message" trusted over the exit code, and a failure that says it was not
        # queued, after which the keeper would send the answer twice.
        for stdout, stderr in ((QUEUED, "DETAILLINE\n"), ("", QUEUED + "DETAILLINE\n")):
            with self.subTest(on_stderr=not stdout):
                r = self.run_codex(stdout=stdout, stderr=stderr, code=2)
                self.assert_line(r, 1)
                self.assertTrue("exit 2" in r.err and "may have been queued" in r.err, "It may be queued")
                self.assertFalse("did not queue" in r.err, "It does not say it was not queued")
                self.assertTrue(r.err.endswith(": DETAILLINE\n"), "Codex's last line")

    def test_a_failure_with_no_output_is_still_one_line(self):
        r = self.run_codex(stdout="", code=7)
        self.assert_line(r, 1)
        self.assertTrue(r.err.startswith((FAILED % 7).rstrip(": ")), "The exit code is in it")

    def test_a_signal_says_so(self):
        for number in (signal.SIGKILL, signal.SIGTERM, signal.SIGSEGV):
            with self.subTest(signal=int(number)):
                r = self.run_codex(signal=int(number))
                self.assert_line(r, 1)
                self.assertTrue("signal %d," % number in r.err, "It names the signal")
                self.assertTrue("may have been queued" in r.err, "It may be queued")

    def test_a_codex_that_cannot_be_started(self):
        # Plants: the OSError left to a traceback.
        with open(os.path.join(self.p1, "codex"), "w") as fh:
            fh.write("#!%s\n" % os.path.join(self.root, "no-such-interpreter"))
        os.chmod(os.path.join(self.p1, "codex"), 0o755)
        r = self.answer(env={"HOME": self.pwhome})
        self.assert_line(r, 1)
        self.assertTrue(r.err.startswith("agentspace-answer: Codex did not queue the answer"), "The head")


class Detail(Base):
    """P25's <detail>."""

    def detail(self, stderr, code=1):
        self.forget()
        self.conf(stdout="", stderr=stderr, code=code)
        r = self.answer()
        self.assert_line(r, 1)
        head = FAILED % code
        self.assertTrue(r.err.startswith(head), "The head of the line")
        return r.err[len(head) : -1]

    def test_every_uuid_is_replaced(self):
        # Plants: UUIDs not masked, the first alone masked, and lower case alone.
        line = "no thread %s (%s) or %s\n" % (THREAD, OTHER.upper(), OTHER)
        self.assertEqual(self.detail(line), "no thread <id> (<id>) or <id>")
        self.assertEqual(self.detail("id=%s%s.\n" % (OTHER, OTHER)), "id=<id><id>.")

    def test_control_characters_become_spaces(self):
        # Plants: an escape sequence that reaches the terminal.
        self.assertEqual(self.detail("a\x1b[31mb\x07c\x00d\x7fe\tf\x08g\u009bh\n"), "a [31mb c d e f g h")

    def test_it_is_cut_at_200_characters(self):
        self.assertEqual(self.detail("x" * 500 + "\n"), "x" * 200)
        self.assertEqual(self.detail("é" * 500 + "\n"), "é" * 200)
        self.assertEqual(self.detail("y" * 200 + "\n"), "y" * 200)

    def test_a_uuid_across_the_cut_does_not_leak(self):
        # Plants: the cut made before the UUIDs are replaced.
        for lead in (180, 195):
            with self.subTest(lead=lead):
                got = self.detail("x" * lead + OTHER + " tail\n")
                self.assertFalse(OTHER[:13] in got, "A part of a UUID")
                self.assertLessEqual(len(got), 200)

    def test_output_that_is_not_utf_8(self):
        got = self.detail(b"bad \xff\xfe bytes\n")
        self.assertTrue(got.startswith("bad ") and got.endswith(" bytes"))

    def test_a_great_deal_of_output(self):
        got = self.detail(("z" * 99 + "\n") * 50000 + "the end\n")
        self.assertEqual(got, "the end")


class Waiting(Base):
    """P23's wait."""

    def test_a_child_that_holds_the_streams_does_not_hold_the_program(self):
        # Plants: pipes in place of files, and a wait for the whole group.
        self.conf(holder=True)
        r = self.answer()
        self.assert_success(r)
        holders = [pid for name, pid in self.pids() if name == "holder"]
        self.assertEqual(len(holders), 1)
        self.assertTrue(running(holders[0]), "The holder is still there: the program left it alone")
        self.assertLess(r.elapsed, 10, "Seconds")

    def assert_may_have_been_queued(self, r):
        self.assert_line(r, 1)
        self.assertTrue("may have been queued" in r.err, "It may have been queued")
        codex = [pid for name, pid in self.pids() if name == "codex"]
        self.assertEqual(len(codex), 1)
        self.assertFalse(running(codex[0]), "The program ends the codex it started")
        for signalled in r.named("signal"):
            self.assertEqual(signalled[1], codex[0], "A signal to anything but codex")

    def test_a_codex_that_never_ends_is_ended_and_only_it(self):
        # Plants: no time limit, codex left running, and its whole group ended.
        self.conf(sleep=60, bystander=True)
        r = self.answer(env={SECONDS: "1"})
        self.assert_may_have_been_queued(r)
        self.assertLess(r.elapsed, 8, "Seconds, with a limit of 1")
        self.assertGreater(r.elapsed, 0.95, "Seconds, with a limit of 1")
        others = [pid for name, pid in self.pids() if name == "bystander"]
        self.assertTrue(running(others[0]), "Codex's own child is not the program's to end")

    def test_a_codex_that_ignores_sigterm_is_still_ended(self):
        # Plants: a polite signal and a wait for ever.
        self.conf(sleep=60, ignore_term=True)
        r = self.answer(env={SECONDS: "1"})
        self.assert_may_have_been_queued(r)
        self.assertLess(r.elapsed, 15, "Seconds, with a limit of 1")

    def test_the_smallest_limit(self):
        self.conf(sleep=60)
        r = self.answer(env={SECONDS: "0.05"})
        self.assert_line(r, 1)
        self.assertTrue("may have been queued" in r.err)
        self.assertLess(r.elapsed, 8, "Seconds")

    def test_the_limit_without_the_seam_is_longer_than_a_slow_codex(self):
        # Plants: a short limit built in. The limit is 60 seconds, which no case waits out.
        self.conf(sleep=4)
        r = self.answer()
        self.assert_success(r)


if __name__ == "__main__":
    unittest.main()
