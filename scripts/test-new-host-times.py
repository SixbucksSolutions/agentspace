#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of scripts/live/new-host-times.py (#0651).

  uv run scripts/test-new-host-times.py                 Runs every test
  python3 -I scripts/test-new-host-times.py             The same
  python3 -I scripts/test-new-host-times.py <test> ...  Runs those tests, by name

RFC 2119 keywords; the capitals are load-bearing. Linux alone, on agentspace's EC2 host. The program is started as a
process. Stand-ins play ssh, git, cargo, aws, GitHub's archive and the built `agentspace` and `agentspace-operator`; on
the "host" side they play git, cargo and agentspace-touch. No test MAY reach a network, a real host, a real AWS or the real
agentspace programs. Every path is below one throwaway folder per test, under TMPDIR when that is not under /tmp, else under
the checkout's target folder. HOME and USERPROFILE are in that folder, and the laptop's "real" files there are made up.

A stand-in names its interpreter by its full path, holds a shared lock while it lives, and ends when the program that
started it has ended. Each test ends what it started through the Popen object that started it, and then shows that no
stand-in is left by taking the lock alone. No process is ended by its number.

NEW_HOSTS_TEST_PROGRAM names another new-host-times.py, to show that a test fails on a loosened copy. The tests named
test_loosened_* make such copies themselves, and fail when a loosened copy passes.
"""

import concurrent.futures
import datetime
import fcntl
import hashlib
import importlib.util
import json
import os
import secrets
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import uuid
import zipfile
from typing import Any

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
LIVE = os.path.join(HERE, "live")
PROGRAM = os.environ.get("NEW_HOSTS_TEST_PROGRAM") or os.path.join(LIVE, "new-host-times.py")
FLEET = ("windows-fleet.py", "windows-fleet-run.py")
PYTHON = "/usr/bin/python3"
_SNAP = "/snap/powershell/current/opt/powershell/pwsh"
PWSH = _SNAP if os.path.exists(_SNAP) else shutil.which("pwsh")
CARD = "0651"
NEW, OLD, UNPUSHED = "a" * 40, "b" * 40, "c" * 40
SOURCE = "ec2-stand-in"
TOKEN = "made-up-" + secrets.token_hex(12)
# Made up, in the shapes AWS documents.
IDS = (
    "123456789012",
    "i-0123456789abcdef0",
    "vpc-0abc1234def567890",
    "arn:aws:iam::123456789012:role/made-up",
    "AKIAABCDEFGHIJKLMNOP",
    "0f8fad5b-d9cb-469f-a165-70867728950e",
    "ip-10-1-2-3",
    "203.0.113.7",
    TOKEN,
)
SAID_IDS = f"account {IDS[0]} {IDS[1]} {IDS[2]} {IDS[3]} {IDS[4]} {IDS[5]} {IDS[6]} at {IDS[7]} token={TOKEN}"

COMMON = r'''#!/usr/bin/python3 -I
import base64, datetime, fcntl, json, os, re, subprocess, sys, time

S = os.environ["STANDIN"]
NAME = os.path.basename(sys.argv[0])
ARGS = sys.argv[1:]
BORN = os.getppid()


def p(*parts):
    return os.path.join(S, *parts)


ALIVE = open(p("alive.lock"), "a")
fcntl.flock(ALIVE, fcntl.LOCK_SH)


def note(file, **record):
    with open(p("lock"), "a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        record.update(program=NAME, t=time.monotonic())
        with open(p(file), "a", encoding="utf-8") as handle:
            handle.write(json.dumps(record) + "\n")


def config():
    try:
        with open(p("config.json"), encoding="utf-8") as handle:
            return json.load(handle)
    except FileNotFoundError:
        return {}


def over():
    return os.getppid() != BORN or os.path.exists(p("stop")) or not os.path.isdir(S)


def pause(seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if over():
            sys.exit(99)
        time.sleep(0.02)


def wait_file(name, seconds=60):
    end = time.monotonic() + seconds
    while not os.path.exists(p(name)):
        if over() or time.monotonic() > end:
            sys.exit(99)
        time.sleep(0.02)


def follow(child, data=None):
    """Waits for a child, and ends it when this stand-in's own starter has ended."""
    if data is not None:
        try:
            child.stdin.write(data)
            child.stdin.close()
        except OSError:
            pass
    while child.poll() is None:
        if over():
            child.kill()
            child.wait()
            os._exit(255)
        time.sleep(0.02)
    return child.returncode
'''

SSH = (
    COMMON
    + r"""
alias, command = ARGS[-2], ARGS[-1]
if alias == "ec2-stand-in":
    sys.exit(follow(subprocess.Popen(["/bin/sh", "-c", "exec " + command], env=dict(os.environ, PATH=config()["feed_path"]))))
parts = alias.split(".")
name = parts[1]
conf = config()
kind = "probe" if command in ("exit 0", "echo ok") else command.split()[0]
note("calls.jsonl", args=[alias, kind], host=name, userprofile=os.environ.get("USERPROFILE"))
if kind == "probe":
    pause(conf.get("probe_seconds", 0))
    sys.exit(conf.get("probe_exit", 0))
data = sys.stdin.buffer.read()
count = len([x for x in os.listdir(p("scripts"))])
with open(p("scripts", "%03d-%s.txt" % (count, name)), "wb") as handle:
    handle.write(data)
note("calls.jsonl", args=["script-came", "whole" if data.rstrip(b"\n").endswith(b"\n#fleet-end") else "cut"], host=name)
if name in conf.get("hold_script", []):
    wait_file("go")
home = p("host", name)
os.makedirs(home, exist_ok=True)
env = {"HOME": home, "PATH": p("hostbin") + ":/usr/bin:/bin", "TMPDIR": home, "STANDIN": S, "LANG": "C.UTF-8"}
if command.startswith("bash -c "):
    sys.exit(follow(subprocess.Popen(["/bin/sh", "-c", command], stdin=subprocess.PIPE, env=env, cwd=home), data))
shell, blob = command.split()[0], command.split()[-1]
if shell == "C:/Progra~1/PowerShell/7/pwsh.exe":
    shell = "pwsh"
elif shell == "pwsh":
    raise AssertionError("A provisioned host needs the full path before its first restart")
with open(p("boot-%s.ps1" % shell), "w", encoding="utf-8") as handle:
    handle.write(base64.b64decode(blob).decode("utf-16-le"))
if shell == "powershell":  # The boot itself runs, with the PowerShell that is here in the place of 5.1.
    boot = base64.b64decode(blob).decode("utf-16-le").replace('"$PSHOME\\powershell.exe"', "'" + config()["pwsh"] + "'")
    argv = [config()["pwsh"], "-NoProfile", "-NonInteractive", "-EncodedCommand",
            base64.b64encode(boot.encode("utf-16-le")).decode()]
    # sshd's own shell on a bare host answers 1 for every exit but 0.
    sys.exit(min(1, follow(subprocess.Popen(argv, stdin=subprocess.PIPE, env=env, cwd=home), data)))
with open(os.path.join(home, "script.ps1"), "wb") as handle:
    handle.write(data)
sys.exit(follow(subprocess.Popen([config()["pwsh"], "-NoProfile", "-NonInteractive", "-File",
                                  os.path.join(home, "script.ps1")], env=env, cwd=home)))
"""
)

GIT = (
    COMMON
    + r"""
known = ["a" * 40, "b" * 40, "c" * 40]
command = ARGS[2]
if command == "fetch":
    sys.exit(0)
if command == "rev-parse":
    at = ARGS[-1].split("^")[0]
    if at not in known:
        sys.exit(1)
    print(at)
elif command == "branch":
    if ARGS[-1] != "c" * 40:
        print("  origin/main")
else:
    sys.exit(97)
"""
)

# git, cargo and agentspace-touch as the "host" has them.
HOST_GIT = (
    COMMON
    + r"""
note("host.jsonl", args=ARGS)
if "git_fail" in config():
    print("fatal: " + config()["git_fail"], file=sys.stderr)
    sys.exit(128)
if "clone" in ARGS:
    os.makedirs(ARGS[-1])
"""
)

HOST_CARGO = (
    COMMON
    + r"""
note("host.jsonl", args=ARGS, cwd=os.path.basename(os.getcwd()), under=os.environ.get("UNDER_TOUCH", ""))
pause(config().get("cargo_seconds", 0.2))
if "cargo_fail" in config():
    print("error: " + config()["cargo_fail"], file=sys.stderr)
    sys.exit(101)
"""
)

HOST_TOUCH = (
    COMMON
    + r"""
words = ARGS[1:] if ARGS[:1] == ["--"] else ARGS
note("host.jsonl", args=words)
sys.exit(follow(subprocess.Popen(words, env=dict(os.environ, UNDER_TOUCH="yes"))))
"""
)

CARGO = (
    COMMON
    + r"""
import shutil
with open("marker.txt") as handle:
    sha = handle.read().strip()
note("calls.jsonl", args=ARGS, commit=sha, nice=os.nice(0))
if config().get("slow_build") == sha:
    wait_file("go-build")
if config().get("build_fail") == sha:
    print("error: could not compile " + config().get("said", ""), file=sys.stderr)
    sys.exit(101)
os.makedirs("target/dist")
for program in ("agentspace", "agentspace-operator", "agentspace-ssh-proxy"):
    shutil.copy(p("prog"), "target/dist/" + program)
with open("target/dist/commit.txt", "w") as handle:
    handle.write(sha)
if config().get("cargo_link"):
    os.symlink(config()["cargo_link"], "target/linked")
"""
)

AWS = (
    COMMON
    + r"""
stack = ARGS[ARGS.index("--stack-name") + 1]
note("calls.jsonl", args=ARGS[:2], userprofile=os.environ.get("USERPROFILE"))
made_up = config().get("event", "i-0123456789abcdef0")
print(json.dumps({"StackEvents": [
    {"Timestamp": "2026-12-28T19:14:49.000000+00:00", "LogicalResourceId": stack, "ResourceStatus": "CREATE_IN_PROGRESS"},
    {"Timestamp": "2026-12-28T19:14:59.000000+00:00", "LogicalResourceId": made_up, "ResourceStatus": "CREATE_COMPLETE"}]}))
"""
)

# Stands for a program that MUST NOT be started.
STUB = (
    COMMON
    + r"""
note("calls.jsonl", args=ARGS)
sys.exit(97)
"""
)

# The built `agentspace` and `agentspace-operator`.
PROG = (
    COMMON
    + r"""
import pathlib
H = pathlib.Path(os.environ["USERPROFILE"])
A = H / ".agentspace"
A.mkdir(exist_ok=True)
with open(os.path.join(os.path.dirname(os.path.abspath(sys.argv[0])), "commit.txt")) as handle:
    COMMIT = handle.read()
conf = config()
me = H.name

# What `lease create --help` says, by the CLI's age: a row for --for and one for --label, a row for --label alone, or neither.
HELP = {
    "for": "Usage: agentspace lease create --project <name>\n                               [--for <project>] [--label <text>]\n\n"
           "  --for <project>       The project the lease's host is for.\n  --label <text>        What the lease is for.\n"
           "  --ttl <duration>      How long.\n",
    "label": "Usage: agentspace lease create --project <name>\n                               [--label <text>]\n\n"
             "  --label <text>        What the lease is for.\n  --ttl <duration>      How long.\n",
    "old": "Usage: agentspace lease create --project <name>\n\n  --ttl <duration>      How long.\n",
}
HELP["host"] = HELP["for"] + "  --host <name>         The required hostname.\n  --ephemeral-local-nvme\n"
HELP["scratch"] = HELP["for"] + "  --fast-scratch\n"
kind = conf.get("help", {}).get(COMMIT[:1], "for")
modern = kind == "host"
nvme = "--ephemeral-local-nvme" if modern else "--fast-scratch"
if NAME == "agentspace" and ARGS == ["lease", "list", "--help"]:
    print("  --project <name>" + ("\n  --all" if modern else ""))
    sys.exit(0)
if NAME == "agentspace" and ARGS == ["lease", "create", "--help"]:
    # Not in calls.jsonl, whose lease creates are the leases that were asked for.
    note("helps.jsonl", args=ARGS, commit=COMMIT, host=me)
    if me[-1] in conf.get("slow_help", []):
        pause(conf.get("help_seconds", 3))
    if kind == "fail":
        print("agentspace: made to fail by the test", file=sys.stderr)
        sys.exit(1)
    sys.stdout.write(HELP[kind])
    sys.exit(0)
note("calls.jsonl", args=ARGS, commit=COMMIT, host=me, userprofile=str(H), home=os.environ.get("HOME"),
     ssh_dir=os.environ.get("AGENTSPACE_SSH_DIR"),
     names=sorted(k for k in os.environ if k.startswith(("AGENTSPACE_", "NEW_HOSTS_", "WINDOWS_FLEET_"))))


def read(name, default):
    try:
        return json.loads((A / name).read_text())
    except FileNotFoundError:
        return default


def held():
    leases = read("leases.json", {"leases": []})["leases"]
    if any("for" in x for x in leases) and kind not in ("for", "scratch", "host"):
        # As a program does that was built before #0664 (docs/state.md, What `for` adds), whatever it is asked to do.
        print(json.dumps({"code": "internal", "message": "The lease records could not be read: the state file is not valid."}),
              file=sys.stderr)
        sys.exit(1)
    return leases


def write(name, value):
    (A / name).write_text(json.dumps(value))


def fail(words):
    print(json.dumps({"error": {"message": words}}), file=sys.stderr)
    sys.exit(1)


def option(word):
    return ARGS[ARGS.index(word) + 1]


def stack_of(platform):
    if modern and read("hostname.json", None):
        return me + "." + platform.replace("/", "-") + "." + read("hostname.json", "")
    return me if platform == "linux/arm64" else me + "." + platform.replace("/", "-")


def record(platform):
    entry = {"project": me, "stack": "agentspace-" + stack_of(platform), "region": "us-east-2", "platform": platform}
    if read("hostname.json", None):
        entry["host"] = read("hostname.json", "")
    write("hosts.json", {"hosts": [entry]})


def log(platform, steps):
    folder = A / "hosts" / stack_of(platform)
    folder.mkdir(parents=True, exist_ok=True)
    at = datetime.datetime.now(datetime.UTC)
    with open(folder / "provision.log", "a") as handle:
        for seconds, words in steps:
            at += datetime.timedelta(seconds=seconds)
            handle.write(at.strftime("%Y-%m-%dT%H:%M:%SZ ") + words + "\n")


def steps():
    plain = [[0, "run begun"], [175, "deploy done type=m9g.xlarge"], [6, "start done"], [80, "sync done"],
             [30, "bootstrap done"], [1, "run done"]]
    found = [list(x) for x in conf.get("log", {}).get(COMMIT[:1], plain)]
    for entry in found:
        entry[0] += conf.get("slow", {}).get(COMMIT[:1], {}).get(entry[1], 0)
    return found


def named(key):
    return me in conf.get(key, []) or me[-1] in conf.get(key, [])


if NAME == "agentspace-operator":
    if ARGS[0] == "ca":
        if named("slow_ca"):
            pause(1.0)
        if named("fail_ca"):
            print("agentspace: The CA failed. " + conf.get("said", ""), file=sys.stderr)
            sys.exit(1)
        (A / "ca").mkdir(exist_ok=True)
    elif ARGS[0] == "sync":
        if named("fail_sync") or not any(x["state"] == "ready" for x in held()):
            fail("Sync failed. " + conf.get("said", ""))
        for line in conf.get("sync_warnings", []):
            print("install.ps1: warning: " + line, file=sys.stderr)
    elif ARGS[0] == "down":
        write("down.json", True)
    elif ARGS[0] == "status":
        leases = [] if read("down.json", False) else held()
        state = "running" if any(x["state"] in ("ready", "pending") for x in leases) else "stopped"
        polls = read("polls.json", 0)
        if state == "stopped" and leases and polls < conf.get("stop_polls", 0):
            state = "stopping"
            write("polls.json", polls + 1)
        print("Instance  i\nState     " + state, file=sys.stderr)
    elif ARGS[0] == "disk":
        disks = read("disks.json", [])
        name = ARGS[ARGS.index("-Remove") + 1]
        platform = option("-Platform")
        if option("-Confirm") != stack_of(platform) + ":" + name or ("-DiscardWork" in ARGS) != platform.startswith("linux/"):
            sys.exit(1)
        if any(x["state"] == "ready" for x in held()) or conf.get("holds_disk") and not os.path.exists(p("let-go")):
            open(p("let-go"), "w").close()
            print("agentspace: The host did not let go of disk " + name + ", so it was not removed.", file=sys.stderr)
            sys.exit(1)
        write("disks.json", [d for d in disks if d != name])
    elif ARGS[0] == "retire":
        if read("disks.json", []):
            print("agentspace: Host still has disks, so it is not retired.", file=sys.stderr)
            sys.exit(1)
        if not (H / ".aws" / "config").is_file():
            print("agentspace: No sign-in.", file=sys.stderr)
            sys.exit(1)
        if read("leases.json", None) is None:
            print("agentspace: The lease state file cannot be read: the file does not exist.", file=sys.stderr)
            sys.exit(1)
        if named("run_under_way") and not os.path.exists(p("run-ended")):
            print("agentspace: A provisioning run or deploy for '" + me + "' is already running; nothing was removed.",
                  file=sys.stderr)
            sys.exit(1)
        if named("fail_retire"):
            print("agentspace: AWS refused it. " + conf.get("said", ""), file=sys.stderr)
            sys.exit(1)
        write("hosts.json", {"hosts": []})
    elif ARGS[0] == "provision":
        answered = [subprocess.run([os.environ[v], "x"]).returncode for v in ("AGENTSPACE_SSH_CMD", "AGENTSPACE_SCP_CMD")]
        note("calls.jsonl", args=["no-ssh-answered"] + answered, host=me)
        state = os.environ.get("AGENTSPACE_STATE_DIR", "")
        note("calls.jsonl", args=["state-folder", state, os.path.isdir(state) and os.listdir(state)], host=me)
        platform = option("-Platform")
        record(platform)
        mode = conf.get("bare", "good")
        bare_steps = {"good": [[0, "run begun"], [175, "deploy done"], [60, "start done"], [3, "sync failed reason=ssh"]],
                      "nostart": [[0, "run begun"], [3, "deploy failed reason=made-up"]],
                      "past": [[0, "run begun"], [9, "start done"], [9, "sync done"], [9, "bootstrap done"],
                               [9, "resync failed"]],
                      "past_setup": [[0, "run begun"], [9, "start done"], [9, "setup begun"],
                                     [9, "setup part name=install seconds=4"], [0, "setup failed reason=ssh"]]}
        log(platform, bare_steps.get(mode, bare_steps["good"]))
        sys.exit(0 if mode == "exit0" else 1)
    else:
        sys.exit(97)
elif ARGS[:2] == ["project", "create"]:
    write("projects.json", [ARGS[2]])
    print("{}")
elif ARGS[:2] == ["lease", "list"]:
    assert modern == ("--all" in ARGS)
    print(json.dumps({"leases": held()}))
elif ARGS[:2] == ["lease", "release"]:
    leases = held()
    for x in leases:
        x["state"] = "released"
    write("leases.json", {"version": 0, "leases": leases})
    write("polls.json", 0)
    print("{}")
elif ARGS[:2] == ["lease", "get"]:
    leases = held()
    leases[-1]["state"] = "pending" if conf.get("stay_pending") else "ready"
    write("leases.json", {"version": 0, "leases": leases})
    print(json.dumps(leases[-1]))
elif ARGS[:2] == ["lease", "create"]:
    if modern != ("--host" in ARGS) or option("--project") != me:
        fail("Wrong project or missing hostname")
    if modern and option("--host") not in ("architect", "architect-amd64", "gpu-desktop"):
        write("hostname.json", option("--host"))
    pause(conf.get("lease_seconds", 0))
    if named("sleep_lease"):
        wait_file("go-lease")
    platform = option("--platform")
    if named("fail_lease"):
        print(json.dumps({"id": "0", "state": "unsatisfiable",
                          "reasons": [{"message": "No capacity. " + conf.get("said", "")}]}))
        sys.exit(0)
    if nvme in ARGS and any(x["state"] == "ready" for x in held()):
        print(json.dumps({"state":"unsatisfiable", "fast_scratch":True, "reasons":[{"code":conf.get("reason","no_capacity")}]}))
        sys.exit(0)
    record(platform)
    write("disks.json", [ARGS[n + 1].split(":")[0] for n, x in enumerate(ARGS) if x == "--disk"])
    log(platform, steps())
    leases = held()
    leases.append({"id": str(len(leases)), "state": "pending" if conf.get("pending_first") else "ready",
                   "project": me, "platform": platform}
                  | ({"fast_scratch":True} if nvme in ARGS and not conf.get("omit_fast") else {})
                  | ({"for": option("--for")} if "--for" in ARGS else {})
                  | ({"host": option("--host")} if modern else {}))
    write("leases.json", {"version": 0, "leases": leases})
    print(json.dumps(leases[-1]))
else:
    sys.exit(97)
"""
)


def base_folder():
    base = os.environ.get("TMPDIR", "")
    if not base or os.path.realpath(base).startswith("/tmp"):
        base = os.path.join(REPO, "target", "new-host-times-test")
    os.makedirs(base, exist_ok=True)
    return os.path.realpath(base)


def snapshot(folder, times=False):
    """Every entry below a folder by name, with its kind and its content's hash, and no link followed."""
    found = {}
    for root, folders, files in os.walk(folder):
        for name in folders + files:
            path = os.path.join(root, name)
            key = os.path.relpath(path, folder)
            if os.path.islink(path):
                found[key] = ("link", os.readlink(path))
            elif os.path.isdir(path):
                found[key] = ("folder",)
            else:
                with open(path, "rb") as handle:
                    found[key] = ("file", hashlib.sha256(handle.read()).hexdigest())
                if times:
                    found[key] += (os.stat(path).st_mtime_ns,)
    return found


class Lab(unittest.TestCase):
    PAUSE = "1"
    program = ""

    def path(self, *parts):
        return os.path.join(self.lab, *parts)

    def write(self, name, text, mode=None):
        path = self.path(name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        if mode:
            os.chmod(path, mode)
        return path

    def read(self, path):
        with open(path, encoding="utf-8", errors="replace") as handle:
            return handle.read()

    def setUp(self):
        self.lab = tempfile.mkdtemp(prefix="new-hosts-", dir=base_folder())
        self.addCleanup(shutil.rmtree, self.lab, True)
        self.started, self.sequence = [], 0
        self.addCleanup(self.end_all)  # Runs before the folder goes.
        for folder in ("stand/scripts", "stand/host", "stand/hostbin", "bin", "tmp", "ec2", "spool", "zip"):
            os.makedirs(self.path(folder))
        for name, text in (
            ("ssh", SSH),
            ("git", GIT),
            ("cargo", CARGO),
            ("aws", AWS),
            ("scp", STUB),
            ("powershell", STUB),
            ("pwsh", STUB),
        ):
            self.write("bin/" + name, text, 0o700)
        for name, text in (("git", HOST_GIT), ("cargo", HOST_CARGO), ("agentspace-touch", HOST_TOUCH)):
            self.write("stand/hostbin/" + name, text, 0o700)
        self.write("stand/prog", PROG, 0o700)
        self.write("stand/alive.lock", "")
        self.settings = {"feed_path": self.path("bin") + ":/usr/bin:/bin", "pwsh": PWSH, "said": SAID_IDS}
        self.conf()
        self.make_real_home()
        for sha in (NEW, OLD):
            with zipfile.ZipFile(self.path("zip", sha + ".zip"), "w") as archive:
                archive.writestr("agentspace-%s/marker.txt" % sha, sha)
                archive.writestr("agentspace-%s/crates/x/src/lib.rs" % sha, "// made up\n")
        self.work = self.path("work")
        self.program = self.program or self.standing_copy(PROGRAM)

    def standing_copy(self, program):
        """The program as it is when it is the checkout's, else a copy of it with the two files that it loads beside it."""
        if os.path.abspath(program) == os.path.join(LIVE, "new-host-times.py"):
            return os.path.abspath(program)
        os.makedirs(self.path("named"))
        for name in FLEET:
            shutil.copy(os.path.join(LIVE, name), self.path("named", name))
        shutil.copy(program, self.path("named", "new-host-times.py"))
        return self.path("named", "new-host-times.py")

    def imported(self):
        """The program in this process, for what no job can bring about."""
        spec = importlib.util.spec_from_file_location("timer", self.program)
        assert spec and spec.loader
        timer = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(timer)
        return timer

    def make_real_home(self):
        self.write("real/.aws/config", "[default]\nregion = us-east-2\n")
        self.write("real/.aws/login/cache/made-up.json", '{"made": "up"}\n')
        self.write("real/go/pkg/mod/example.org/m@v1/go.mod", "module example.org/m\n")
        self.write("real/.ssh/config", "# Mine\nInclude agentspace.d/*\n\nHost made-up\n  User x\n")
        self.write("real/.ssh/id_ed25519.pub", "made-up key\n")
        self.write("real/.claude/CLAUDE.md", "# Made up\n")
        for name in ("hosts.json", "projects.json", "leases.json", "regions.json", "stack-parameters.json"):
            self.write("real/.agentspace/" + name, '{"made": "up: %s"}\n' % name)

    def conf(self, **more):
        self.settings.update(more)
        self.write("stand/config.new", json.dumps(self.settings))
        os.replace(self.path("stand/config.new"), self.path("stand/config.json"))

    def env(self, **more):
        env = {
            "PATH": self.path("bin") + ":/usr/bin:/bin",
            "HOME": self.path("real"),
            "USERPROFILE": self.path("real"),
            "TMPDIR": self.path("tmp"),
            "LANG": "C.UTF-8",
            "STANDIN": self.path("stand"),
            "WINDOWS_FLEET_SSH": self.path("bin/ssh"),
            "NEW_HOSTS_CARGO": self.path("bin/cargo"),
            "NEW_HOSTS_AWS": self.path("bin/aws"),
            "NEW_HOSTS_ARCHIVE": "file://" + self.path("zip") + "/",
            "NEW_HOSTS_PAUSE": self.PAUSE,
            "NEW_HOSTS_FREE": "1000000",
            # A laptop's own, which no host's program may get.
            "AGENTSPACE_STATE_DIR": self.path("never"),
            "AGENTSPACE_AWS_CMD": self.path("never/aws"),
        }
        env.update(more)
        return env

    # -- Programs that are started

    def start(self, argv, env, name) -> Any:  # Any: the Popen with its `log`
        self.sequence += 1
        out = self.path("%s-%d.log" % (name, self.sequence))
        with open(out, "wb") as handle:
            process: Any = subprocess.Popen(  # Any: a Popen that carries its log's path too
                argv, stdin=subprocess.DEVNULL, stdout=handle, stderr=subprocess.STDOUT, env=env, cwd=self.lab
            )
        self.started.append(process)
        process.log = out
        return process

    def stop(self, process):
        if process.poll() is None:
            process.terminate()
        try:
            process.wait(20)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()

    def end_all(self):
        for process in self.started:
            self.stop(process)
        stubs = [c["program"] for c in self.lines() if c["program"] in ("scp", "powershell", "pwsh")]
        self.assertEqual(stubs, [], "A program was started that no work of this kind needs")
        self.write("stand/stop", "")
        with open(self.path("stand/alive.lock"), "a") as lock:
            end = time.monotonic() + 30
            while True:
                try:
                    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    return
                except BlockingIOError:
                    if time.monotonic() > end:
                        self.fail("A stand-in was left running")
                    time.sleep(0.05)

    def run_program(self, argv, env, text=None, seconds=90):
        done = subprocess.run(
            argv,
            input=text if text is not None else "",
            capture_output=True,
            encoding="utf-8",
            errors="replace",
            env=env,
            cwd=self.lab,
            timeout=seconds,
        )
        return done.returncode, done.stdout + done.stderr

    def until(self, words, condition, seconds=60):
        end = time.monotonic() + seconds
        while True:
            found = condition()
            if found:
                return found
            if time.monotonic() > end:
                self.fail("It did not come to this: " + words)
            time.sleep(0.05)

    def relay_argv(self, *more, program=None):
        program = program or self.program
        feed = "%s -I %s --spool %s feed" % (PYTHON, program, self.path("spool"))
        return [PYTHON, "-I", program, "relay", "--from", SOURCE, "--work", self.work, "--feed-command", feed, *more]

    def relay(self, *more, **env):
        for name in ("status.json",):
            if os.path.exists(self.path("spool", name)):
                os.remove(self.path("spool", name))
        process = self.start(self.relay_argv(*more), self.env(**env), "relay")
        self.until(
            "the relay's feed serves the spool",
            lambda: os.path.exists(self.path("spool/status.json")) or process.poll() is not None,
        )
        self.assertIsNone(process.poll(), self.read(process.log))
        return process

    def ec2(self, *args, text=None):
        env = self.env(HOME=self.path("ec2"), USERPROFILE=self.path("ec2"))
        return self.run_program([PYTHON, "-I", self.program, "--spool", self.path("spool"), *args], env, text=text)

    def make(self, *more, systems="arm", code=0, commit=NEW):
        got, said = self.ec2("make", "--card", CARD, "--system", systems, "--commit", commit, *more)
        self.assertEqual(got, code, said)
        return said

    def job(self, act, **members):
        """A job as the feed MAY bring it, with none of the EC2 side's own checks."""
        name = "t-%s" % uuid.uuid4().hex[:12]
        document = dict(members, id=name, host=act, lane=name, act=act)
        self.write("spool/%s.new" % name, json.dumps(document))
        os.makedirs(self.path("spool/jobs"), exist_ok=True)
        os.replace(self.path("spool/%s.new" % name), self.path("spool/jobs", name + ".json"))
        out = self.path("spool/out", name + ".json")
        self.until("an answer to " + act, lambda: os.path.exists(out), 60)
        answer = json.loads(self.read(out))
        return answer["exit"], self.read(self.path("spool/out", name + ".txt"))

    # -- What happened

    def lines(self, name="calls.jsonl"):
        path = self.path("stand", name)
        return [json.loads(x) for x in self.read(path).splitlines()] if os.path.exists(path) else []

    def calls(self, *words, host=None, program=None):
        return [
            c
            for c in self.lines()
            if (host is None or c.get("host") == host)
            and (program is None or c["program"] == program)
            and c["args"][: len(words)] == list(words)
        ]

    def started_since(self, mark):
        """The programs that matter which were started after the first `mark` lines: all but git's looks."""
        return [(c["program"], c["args"][:2]) for c in self.lines()[mark:]]

    def hosts(self):
        with open(os.path.join(self.work, "hosts.json"), encoding="utf-8") as handle:
            return json.load(handle)["hosts"]

    def backdate(self, *names, hours=5):
        hosts = self.hosts()
        for name in names:
            then = datetime.datetime.now().astimezone() - datetime.timedelta(hours=hours)
            hosts[name]["made"] = then.isoformat(timespec="seconds")
        with open(os.path.join(self.work, "hosts.new"), "w", encoding="utf-8") as handle:
            json.dump({"hosts": hosts}, handle)
        os.replace(os.path.join(self.work, "hosts.new"), os.path.join(self.work, "hosts.json"))

    def home(self, name):
        return os.path.join(self.work, "h", name)

    def retired(self, *names):
        return all(self.hosts()[n]["state"] == "retired" for n in names)


ARM = "v%s-arm-01a" % CARD
ARM_B = "v%s-arm-01b" % CARD


class Refusals(Lab):
    """Each on the laptop's side, since the feed MAY hold anything."""

    def refused(self, mark, got, *words):
        code, text = got
        self.assertEqual(code, 2, text)
        self.assertIn("Refused:", text)
        for word in words:
            self.assertIn(word, text)
        self.assertEqual(self.started_since(mark), [], "A refusal started a program")

    def test_a_project_that_is_not_its_own_is_refused_for_every_work(self):
        self.relay()
        self.make()
        self.assertEqual(self.ec2("retire", ARM)[0], 0)
        self.make()
        mark = len(self.lines())
        for name in (
            "agentspace",
            "xpired",
            "v%s-arm-07a" % CARD,
            ARM,
            "v0651-arm-02a/../../x",
            "../x",
            "",
            None,
            7,
            ["a"],
        ):
            self.refused(mark, self.job("script", name=name, script=""))
            for act in ("size", "restart", "update", "sync", "first-work", "retire"):
                if (act, name) != ("retire", ARM):
                    self.refused(mark, self.job(act, hosts=[name], size="l", commit=NEW))
        self.assertEqual(self.job("retire", hosts=[ARM])[0], 0, "It is retired already")
        self.assertEqual(self.started_since(mark), [])
        for hosts in (None, [], "v%s-arm-02a" % CARD, ["v%s-arm-02a" % CARD] * 2, [None]):
            self.refused(mark, self.job("retire", hosts=hosts))
        self.refused(mark, self.job("run-a-shell"), "No such work")
        self.assertEqual(sorted(os.listdir(os.path.join(self.work, "h"))), [ARM, "v%s-arm-02a" % CARD])
        self.assertEqual(sorted(os.listdir(os.path.join(self.work, "locks"))), [ARM, "v%s-arm-02a" % CARD])

    def test_more_hosts_than_most_and_more_gpu_hosts_than_most_gpu_are_refused(self):
        self.relay("--most", "3", "--most-gpu", "1")
        four = dict(card=CARD, systems=["arm", "amd"], commits=[NEW, NEW])
        self.make()  # Builds NEW, and is one host.
        mark = len(self.lines())
        self.refused(mark, self.job("make", **four), "at most 3")
        self.refused(mark, self.job("make", card=CARD, systems=["gpu"], commits=[NEW, NEW]), "1 of them with a GPU")
        self.assertEqual(list(self.hosts()), [ARM])
        two = dict(card=CARD, systems=["amd"], commits=[NEW, NEW])
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            answers = list(pool.map(lambda _: self.job("make", **two), range(2)))
        self.assertEqual(sorted(code for code, _ in answers), [0, 2], answers)
        self.assertEqual(len(self.hosts()), 3)
        self.assertEqual(self.job("make", card=CARD, systems=["arm"], commits=[NEW])[0], 2, "A fourth host was made")

    def test_a_second_relays_hosts_begin_at_its_first_number_and_go_on_from_there(self):
        self.relay("--first", "51")
        for number in ("51", "52"):
            code, said = self.job("make", card=CARD, systems=["arm"], commits=[NEW])
            self.assertEqual(code, 0, said)
            self.assertIn(f"v{CARD}-arm-{number}a", self.hosts())
        self.assertEqual(len(self.hosts()), 2)

    def test_a_host_past_4_hours_can_only_be_retired(self):
        self.relay()
        self.make()
        self.backdate(ARM)
        mark = len(self.lines())
        self.refused(mark, self.job("script", name=ARM, script=""), "older than 4 hours")
        for act in ("size", "restart", "update", "sync", "first-work"):
            self.refused(mark, self.job(act, hosts=[ARM], size="l", commit=NEW), "older than 4 hours")
        code, said = self.ec2("retire", ARM)
        self.assertEqual(code, 0, said)

    def test_a_commit_that_is_not_whole_or_not_on_a_branch_of_origin_is_refused(self):
        self.relay()
        mark = len(self.lines())
        for commits, words in (
            ([NEW[:12]], "whole"),
            (["main"], "whole"),
            ([NEW, None], "whole"),
            ([], "whole"),
            (NEW, "whole"),
            ([NEW] * 13, "whole"),
            ([UNPUSHED], "not pushed"),
            (["d" * 40], "no commit"),
        ):
            self.refused(mark, self.job("make", card=CARD, systems=["arm"], commits=commits), words)
        self.assertFalse(os.path.exists(os.path.join(self.work, "h")))
        code, said = self.ec2("make", "--card", CARD, "--system", "arm", "--commit", UNPUSHED)
        self.assertEqual(code, 2, said)
        self.assertIn("not pushed", said)

    def test_a_bad_size_system_card_or_bare_host_is_refused(self):
        self.relay()
        mark = len(self.lines())
        good = dict(card=CARD, systems=["arm"], commits=[NEW])
        for change, words in (
            (dict(size="3xl"), "A size is one of"),
            (dict(size=["m"]), "A size is one of"),
            (dict(systems=["sparc"]), "A system is one of"),
            (dict(systems="arm"), "A system is one of"),
            (dict(systems=[["arm"]]), "A system is one of"),
            (dict(systems=["arm", "arm"]), "A system"),
            (dict(systems=[]), "A system"),
            (dict(card="651"), "A card"),
            (dict(card=651), "A card"),
            (dict(card="06511"), "A card"),
            (dict(bare=True), "A bare host"),
            (dict(systems=["gpu"], bare=True), "A bare host"),
            (dict(systems=["win"], bare=True, size="xl"), "A bare host"),
            (dict(disks=["D:32"]), "A disk is"),
            (dict(disks=["proof:32"]), "A disk is"),
            (dict(disks=["made-up:31"]), "A disk is"),
            (dict(disks=["made-up:513"]), "A disk is"),
            (dict(disks="made-up:32"), "A disk is"),
            (dict(disks=["a-b:32 --x"]), "A disk is"),
            (dict(disks=["made-up:32"] * 5), "A disk is"),
            (dict(disks=[7]), "A disk is"),
            (dict(systems=["win"], bare=True, first_work=True), "A bare host"),
        ):
            self.refused(mark, self.job("make", **dict(good, **change)), words)
        self.refused(mark, self.job("size", hosts=[ARM], size=None), "A size is one of")

    def test_one_work_at_a_time_on_a_host_over_every_run(self):
        self.relay()
        self.make()
        self.conf(hold_script=[ARM])
        script = self.start(
            [PYTHON, "-I", self.program, "--spool", self.path("spool"), "script", ARM],
            self.env(HOME=self.path("ec2")),
            "script",
        )
        self.until("the script runs", lambda: self.calls("script-came"))
        mark = len(self.lines())
        self.refused(mark, self.job("restart", hosts=[ARM]), "at work already")
        self.refused(mark, self.job("sync", hosts=[ARM], commit=NEW), "at work already")
        code, said = self.job("retire", hosts=[ARM])
        self.assertEqual((code, "at work already" in said), (1, True), said)
        self.refused(mark, self.job("script", name=ARM, script=""), "at work already")
        code, said = self.run_program(
            [PYTHON, "-I", self.program, "here", "retire", ARM, "--work", self.work], self.env()
        )
        self.assertEqual(code, 1, said)
        self.assertIn("in another run of this program", said)
        self.assertEqual(self.started_since(mark), [])
        self.write("stand/go", "")
        script.wait(30)
        self.assertEqual(self.ec2("retire", ARM)[0], 0)

    def test_a_retire_of_all_ends_every_host_but_the_one_at_work(self):
        self.relay()
        self.make("--against", OLD)
        self.conf(hold_script=[ARM])
        script = self.start(
            [PYTHON, "-I", self.program, "--spool", self.path("spool"), "script", ARM],
            self.env(HOME=self.path("ec2")),
            "script",
        )
        self.until("the script runs", lambda: self.calls("script-came"))
        code, said = self.run_program(
            [PYTHON, "-I", self.program, "here", "retire", "--all", "--work", self.work], self.env()
        )
        self.assertEqual(code, 1, said)
        self.assertEqual((self.retired(ARM), self.retired(ARM_B)), (False, True))
        self.write("stand/go", "")
        script.wait(30)

    def test_a_host_retired_while_a_work_waited_for_it_is_not_worked_on(self):
        """In this process, since no job can be made to come at that very moment."""
        timer = self.imported()
        hosts = timer.Hosts(self.path("own"))
        name = hosts.reserve([(CARD, "arm", "a", NEW, "m", False, [])])[0]
        seen = hosts.one(name)
        self.assertEqual(seen["state"], "making")
        hosts.change(name, state="retired")
        with self.assertRaises(timer.Refused):
            with hosts.taken(name, "a test"):
                self.fail("A retired host was taken")
        self.assertEqual(hosts.busy, {})

    def test_less_free_space_than_the_laptop_must_keep_builds_nothing(self):
        self.relay(NEW_HOSTS_FREE=str(10**18))
        mark = len(self.lines())
        self.refused(mark, self.job("make", card=CARD, systems=["arm"], commits=[NEW]), "GB free")
        self.assertEqual(os.listdir(os.path.join(self.work, "b", NEW[:12])), [])
        self.assertFalse(os.path.exists(os.path.join(self.work, "h")))

    def test_without_the_include_line_at_the_top_the_relay_does_not_start(self):
        for text in (
            "Host made-up\n  User x\n",
            "Host made-up\n  Include agentspace.d/*\n",
            "# Include agentspace.d/*\n",
            None,
        ):
            if text is None:
                os.remove(self.path("real/.ssh/config"))
            else:
                self.write("real/.ssh/config", text)
            code, said = self.run_program(self.relay_argv(), self.env(), seconds=30)
            self.assertEqual(code, 2, said)
            self.assertIn("Include agentspace.d", said)
        self.assertEqual(self.lines(), [])

    def test_a_changed_ssh_configuration_stops_all_work_but_status_and_retire(self):
        self.relay()
        self.make()
        with open(self.path("real/.ssh/config"), "a") as handle:
            handle.write("Host other\n")
        mark = len(self.lines())
        for act, members in (
            ("make", dict(card=CARD, systems=["arm"], commits=[NEW])),
            ("restart", dict(hosts=[ARM])),
            ("sync", dict(hosts=[ARM], commit=OLD)),
            ("size", dict(hosts=[ARM], size="l")),
            ("script", dict(name=ARM, script="")),
            ("first-work", dict(hosts=[ARM])),
        ):
            code, text = self.job(act, **members)
            self.assertEqual(code, -2, text)
            self.assertIn("ssh configuration has changed", text)
        self.assertEqual(self.started_since(mark), [])
        self.assertEqual(self.job("status")[0], 0)
        self.assertEqual(self.ec2("retire", ARM)[0], 0)

    def test_a_cut_or_foreign_hosts_file_is_refused(self):
        entry = {
            "project": ARM,
            "system": "arm",
            "platform": "linux/arm64",
            "commit": NEW,
            "size": "m",
            "bare": False,
            "state": "made",
            "made": "2026-12-28T12:00:00+00:00",
        }
        bad = ["{", "[]", '{"hosts": []}']
        for change in (
            dict(project="agentspace"),
            dict(platform="linux/amd64"),
            dict(commit="main"),
            dict(state="ready"),
            dict(size="huge"),
            dict(made="today"),
            dict(system="amd"),
            dict(bare="no"),
        ):
            bad.append(json.dumps({"hosts": {ARM: dict(entry, **change)}}))
        bad.append(json.dumps({"hosts": {"agentspace": dict(entry, project="agentspace")}}))
        bad += [
            json.dumps({"hosts": {ARM: dict(entry, disks=d)}}) for d in (["D:32"], ["made-up:32 --x"], ["made-up"], [7])
        ]
        os.makedirs(self.work)
        for text in bad:
            self.write("work/hosts.json", text)
            for argv in (
                self.relay_argv(),
                [PYTHON, "-I", self.program, "here", "retire", "--all", "--work", self.work],
            ):
                code, said = self.run_program(argv, self.env(), seconds=30)
                self.assertEqual(code, 2, text + "\n" + said)
                self.assertIn("hosts' file", said)
        self.assertEqual(self.lines(), [])
        os.remove(self.path("work/hosts.json"))
        self.relay()
        self.write("work/hosts.json", "{")
        self.refused(0, self.job("retire", hosts=[ARM]), "hosts' file")


class Links(Lab):
    """The made-up real `.aws` and `go` folders, the homes, and the two functions that take something away."""

    def check_links(self):
        """What is wrong after make, a make that failed, retire and a second retire. An empty list is a pass."""
        wrong = []
        before = {n: snapshot(self.path("real", n)) for n in (".aws", "go")}
        relay = self.relay()
        self.conf(fail_lease=["b"])
        self.ec2("make", "--card", CARD, "--system", "arm", "--commit", NEW, "--against", OLD)
        for name in (ARM, ARM_B):
            for link in (".aws", "go"):
                if not os.path.islink(os.path.join(self.home(name), link)):
                    wrong.append("%s of %s is no link" % (link, name))
        code, said = self.ec2("retire", ARM, ARM_B)
        if code != 0:
            wrong.append("Retire failed: " + said)
        ended = len(self.calls("retire", program="agentspace-operator"))
        if self.ec2("retire", ARM)[0] != 0 or len(self.calls("retire", program="agentspace-operator")) != ended:
            wrong.append("A second retire did something")
        self.stop(relay)
        for name, was in before.items():
            now = snapshot(self.path("real", name)) if os.path.isdir(self.path("real", name)) else {}
            if now != was:
                wrong.append("The real %s changed" % name)
        for name in (ARM, ARM_B):
            if not os.path.isfile(os.path.join(self.home(name), ".agentspace", "projects.json")):
                wrong.append("The home of %s was deleted" % name)
            if any(os.path.lexists(os.path.join(self.home(name), link)) for link in (".aws", "go")):
                wrong.append("A link of %s is left" % name)
        return wrong

    def check_drop(self):
        """What is wrong with drop_link and drop_tree, called on made-up folders. An empty list is a pass."""
        code = (
            "import importlib.util, json, os, sys\n"
            "sys.dont_write_bytecode = True\n"
            "spec = importlib.util.spec_from_file_location('p', sys.argv[1]); p = importlib.util.module_from_spec(spec)\n"
            "spec.loader.exec_module(p)\n"
            "at = sys.argv[2]\n"
            "def put(name, text='x'):\n"
            "    path = os.path.join(at, name); os.makedirs(os.path.dirname(path), exist_ok=True); open(path, 'w').write(text)\n"
            "def j(name): return os.path.join(at, name)\n"
            "def raises(what, call):\n"
            "    try: call()\n"
            "    except p.Trouble: return\n"
            "    except Exception as e: wrong.append(what + ': ' + type(e).__name__); return\n"
            "    wrong.append(what + ' did not raise')\n"
            "def there(*names):\n"
            "    for n in names:\n"
            "        if not os.path.lexists(j(n)): wrong.append(n + ' is gone')\n"
            "wrong = []\n"
            "put('folder/kept'); put('file'); put('real/kept'); put('home/.keep')\n"
            "raises('drop_link on a folder', lambda: p.drop_link(j('folder')))\n"
            "raises('drop_link on a file', lambda: p.drop_link(j('file')))\n"
            "there('folder/kept', 'file')\n"
            "os.symlink(j('real'), j('home/link'))\n"
            "p.drop_link(j('home/link')); p.drop_link(j('home/none'))\n"
            "there('real/kept', 'home/.keep')\n"
            "if os.path.lexists(j('home/link')): wrong.append('The link is left')\n"
            "put('b/s/a/b'); put('b/s/z'); os.symlink(j('real'), j('b/s/a/link'))\n"
            "raises('drop_tree with a link deep inside', lambda: p.drop_tree(j('b/s'), j('b')))\n"
            "there('b/s/a/b', 'b/s/z', 'b/s/a/link', 'real/kept')\n"
            "os.symlink(j('real'), j('b/to-real'))\n"
            "raises('drop_tree of a link', lambda: p.drop_tree(j('b/to-real'), j('b')))\n"
            "os.makedirs(j('b/in'))\n"
            "raises('drop_tree outside its folder', lambda: p.drop_tree(j('folder'), j('b')))\n"
            "raises('drop_tree of its folder itself', lambda: p.drop_tree(j('b'), j('b')))\n"
            "raises('drop_tree by a way out', lambda: p.drop_tree(j('b/in/../../folder'), j('b')))\n"
            "there('folder/kept', 'real/kept', 'b/s/z')\n"
            "os.remove(j('b/s/a/link')); p.drop_tree(j('b/s'), j('b'))\n"
            "if os.path.exists(j('b/s')): wrong.append('A good tree is left')\n"
            "print(json.dumps(wrong))\n"
        )
        at = tempfile.mkdtemp(prefix="drop-", dir=self.lab)
        got, said = self.run_program([PYTHON, "-I", "-c", code, self.program, at], self.env())
        if got != 0:
            return ["It ended with %d: %s" % (got, said[-600:])]
        return json.loads(said.splitlines()[-1])

    def test_links_leave_the_real_folders_as_they_were(self):
        self.assertEqual(self.check_links(), [])

    def test_drop_link_and_drop_tree_touch_nothing_else(self):
        self.assertEqual(self.check_drop(), [])

    def test_something_that_is_no_link_at_a_links_place_is_left_alone(self):
        self.relay()
        self.make(systems="arm,amd")
        amd = "v%s-amd-01a" % CARD
        os.remove(os.path.join(self.home(ARM), ".aws"))
        self.write("work/h/%s/.aws/config" % ARM, "[default]\n")
        os.remove(os.path.join(self.home(amd), "go"))
        self.write("work/h/%s/go" % amd, "a file\n")
        code, said = self.ec2("retire", ARM, amd)
        self.assertEqual(code, 1, said)
        self.assertEqual(said.count("Something that is no link"), 2, said)
        self.assertEqual(self.read(os.path.join(self.home(ARM), ".aws", "config")), "[default]\n")
        self.assertEqual(self.read(os.path.join(self.home(amd), "go")), "a file\n")
        self.assertFalse(self.retired(ARM) or self.retired(amd))

    def test_a_link_among_a_builds_sources_leaves_them_all(self):
        self.write("outside/kept", "x")
        self.conf(cargo_link=self.path("outside"))
        relay = self.relay()
        self.make()
        sources = os.path.join(self.work, "b", NEW[:12], "s")
        self.assertIn("sources are left there", self.read(relay.log))
        self.assertTrue(os.path.isfile(os.path.join(sources, "marker.txt")))
        self.assertTrue(os.path.islink(os.path.join(sources, "target", "linked")))
        self.assertEqual(os.listdir(self.path("outside")), ["kept"])
        # A build that was not whole, with such a link in what it left: nothing of it goes.
        os.remove(os.path.join(self.work, "b", NEW[:12], "whole"))
        code, said = self.ec2("make", "--card", CARD, "--system", "arm", "--commit", NEW)
        self.assertEqual(code, 1, said)
        self.assertIn("hold a link", said)
        self.assertTrue(os.path.islink(os.path.join(sources, "target", "linked")))
        self.assertEqual(os.listdir(self.path("outside")), ["kept"])

    def loosened(self, old, new, check):
        """A copy of the program with one thing loosened MUST fail the check."""
        text = self.read(os.path.join(LIVE, "new-host-times.py"))
        self.assertEqual(text.count(old), 1, "The line to loosen is not there once: " + old)
        os.makedirs(self.path("loose"))
        for name in FLEET:
            shutil.copy(os.path.join(LIVE, name), self.path("loose", name))
        self.program = self.write("loose/new-host-times.py", text.replace(old, new))
        wrong = check()
        self.assertTrue(wrong, "The loosened copy passed the check")
        print("Loosened in %s, and caught by: %s" % (self._testMethodName, "; ".join(w[:90] for w in wrong[:3])))

    def test_loosened_drop_link_that_follows_the_link(self):
        self.loosened("        os.unlink(link)\n", "        shutil.rmtree(os.path.realpath(link))\n", self.check_links)

    def test_loosened_drop_link_that_takes_whatever_is_there(self):
        refusal = 'Trouble("Something that is no link is at a link\'s place in its home, and was left alone")'
        self.loosened(
            "        raise %s\n" % refusal,
            "        return shutil.rmtree(link) if os.path.isdir(link) else os.unlink(link)\n",
            self.check_drop,
        )

    def test_loosened_drop_tree_with_no_link_check(self):
        self.loosened(
            "        if any(is_link(os.path.join(root, d)) for d in folders):",
            "        if False and any(is_link(os.path.join(root, d)) for d in folders):",
            self.check_drop,
        )

    def test_loosened_drop_tree_with_no_check_of_where_it_is(self):
        self.loosened(
            "if is_link(folder) or inside.resolve() not in folder.resolve().parents:",
            "if is_link(folder):",
            self.check_drop,
        )

    def test_loosened_retire_that_deletes_the_home(self):
        self.loosened(
            '        self.hosts.change(self.name, state="retired")\n',
            '        self.hosts.change(self.name, state="retired")\n        shutil.rmtree(self.home)\n',
            self.check_links,
        )


class RealHome(Lab):
    PAUSE = "0.1"
    REAL = (".agentspace", ".ssh", ".claude")

    def check_real_files(self):
        """What is wrong after every kind of work: the real files, and what each host's program was given."""
        wrong = []
        before = {n: snapshot(self.path("real", n), times=True) for n in self.REAL}
        relay = self.relay()
        self.conf(pending_first=True)
        self.ec2("make", "--card", CARD, "--system", "arm", "--commit", NEW, "--first-work")
        for args in (
            ("size", ARM, "--size", "l"),
            ("restart", ARM),
            ("update", ARM, "--commit", OLD),
            ("sync", ARM, "--commit", NEW),
            ("retire", ARM),
        ):
            code, said = self.ec2(*args)
            if code != 0:
                wrong.append("%s: %s" % (args[0], said[-300:]))
        self.stop(relay)
        for name, was in before.items():
            if snapshot(self.path("real", name), times=True) != was:
                wrong.append("The real %s was written" % name)
        calls = [c for c in self.lines() if c["program"] in ("agentspace", "agentspace-operator")]
        if not calls:
            wrong.append("No program of a host was started")
        for call in calls:
            got = (call["userprofile"], call["home"], call["ssh_dir"], call["names"])
            expected = (self.home(ARM), self.home(ARM), self.path("real/.ssh"), ["AGENTSPACE_SSH_DIR"])
            if got != expected:
                wrong.append("%s %s was given %s" % (call["program"], call["args"][:2], got))
                break
        for call in self.calls("cloudformation", program="aws") + [
            c for c in self.lines() if c["program"] == "ssh" and "userprofile" in c
        ]:
            if call["userprofile"] != self.home(ARM):
                wrong.append("%s was given another home" % call["program"])
                break
        return wrong

    def test_the_laptops_own_files_are_never_written_and_each_host_has_its_home(self):
        self.assertEqual(self.check_real_files(), [])

    def test_loosened_no_home_of_its_own(self):
        text = self.read(os.path.join(LIVE, "new-host-times.py"))
        old = 'self.env |= {"USERPROFILE": str(self.home), '
        self.assertEqual(text.count(old), 1)
        os.makedirs(self.path("loose"))
        for name in FLEET:
            shutil.copy(os.path.join(LIVE, name), self.path("loose", name))
        self.program = self.write("loose/new-host-times.py", text.replace(old, "self.env |= {"))
        wrong = self.check_real_files()
        self.assertIn("The real .agentspace was written", wrong)
        print("Loosened in %s, and caught by: %s" % (self._testMethodName, "; ".join(w[:90] for w in wrong[:3])))


class Rehearsal(Lab):
    win = f"v{CARD}-win-01a"
    warning = "This host has PowerShell 7.7.1 until its next start, which puts 7.7.0 in its place"

    def test_sync_leaves_the_lease_and_uses_the_new_programs_from_then_on(self):
        self.relay()
        self.make("--disk", "D:32", systems="win", commit=OLD)
        self.conf(sync_warnings=[self.warning])
        code, text = self.ec2("sync", self.win, "--commit", NEW)
        self.assertEqual(code, 0)
        self.assertIn(self.warning, text)
        self.assertEqual(len(self.calls("lease", "create")), 1)
        self.assertFalse(self.calls("lease", "release"))
        self.assertEqual(self.hosts()[self.win]["commit"], NEW)
        sync = self.calls("sync")
        self.assertEqual([c["commit"] for c in sync], [NEW])
        self.assertEqual([c["args"] for c in sync], [["sync", "-Host", self.win, "-Platform", "windows/amd64"]])
        self.assertEqual(self.ec2("restart", self.win)[0], 0)
        create = self.calls("lease", "create")[-1]
        self.assertEqual(create["commit"], NEW)
        self.assertIn("D:32", create["args"])
        self.assertEqual(self.ec2("retire", self.win)[0], 0)
        self.assertTrue(self.retired(self.win))

    def test_failed_sync_keeps_the_old_programs_and_forwards_no_operator_output(self):
        self.relay()
        self.make(systems="win", commit=OLD)
        self.conf(fail_sync=["a"], said="Private message")
        code, text = self.ec2("sync", self.win, "--commit", NEW)
        self.assertEqual(code, 1)
        self.assertNotIn("Private message", text)
        self.assertEqual(self.hosts()[self.win]["commit"], OLD)
        self.assertFalse(self.calls("lease", "release"))
        self.conf(fail_sync=[], sync_warnings=[self.warning, "Private message", self.warning])
        code, text = self.job("sync", hosts=[self.win], commit=NEW)
        self.assertEqual(code, 0)
        self.assertNotIn("Private message", text)
        row = json.loads(text.removeprefix("NEW-HOSTS "))["rows"][0]
        self.assertTrue(row["warnings"] == [self.warning, "Other warning", self.warning])

    def test_sync_cannot_wake_a_stopped_host(self):
        self.relay()
        self.make(systems="win", commit=OLD)
        self.write("work/h/" + self.win + "/.agentspace/leases.json", '{"version":0,"leases":[]}')
        code, _ = self.ec2("sync", self.win, "--commit", NEW)
        self.assertEqual(code, 1)
        self.assertFalse(self.calls("sync"))
        self.assertEqual(self.hosts()[self.win]["commit"], OLD)

    def test_no_other_rehearsal_is_touched_even_when_the_make_answer_is_lost(self):
        self.relay()
        for mark in ("a", "b"):
            code, _ = self.job("rehearse-make", card=CARD, systems=["win"], commits=[NEW], rehearsal=mark * 32)
            self.assertEqual(code, 0)
        other = f"v{CARD}-win-02a"
        for act, fields in (
            ("script", {"name": other, "script": ""}),
            ("sync", {"hosts": [other], "commit": OLD}),
            ("restart", {"hosts": [other]}),
        ):
            self.assertEqual(self.job(act, rehearsal="a" * 32, **fields)[0], 2)
        self.assertEqual(self.job("retire", rehearsal="", hosts=[])[0], 2)
        self.assertEqual(self.job("retire", rehearsal="a" * 32, hosts=[])[0], 0)
        self.assertTrue(self.retired(self.win))
        self.assertFalse(self.retired(other))
        self.assertEqual(self.job("retire", rehearsal="a" * 32, hosts=[other])[0], 0)
        self.assertFalse(self.retired(other))
        self.assertEqual(self.job("retire", rehearsal="b" * 32, hosts=[other])[0], 0)
        self.assertTrue(self.retired(other))

    def test_fast_scratch_is_requested_per_lease_and_blocks_an_old_update(self):
        self.conf(help={"a": "scratch"})
        self.relay()
        self.make("--ephemeral-local-nvme", "--disk", "scratch-proof:32")
        for act in ("update", "sync"):
            self.assertEqual(self.ec2(act, ARM, "--commit", OLD)[0], 1)
        self.assertFalse(self.calls("lease", "release"))
        for extra in ((), ("--ephemeral-local-nvme",)):
            self.assertEqual(self.ec2("size", ARM, "--size", "xl", *extra)[0], 0)
        calls = [c["args"] for c in self.calls("lease", "create")]
        self.assertEqual(["--fast-scratch" in args for args in calls], [True, False, True])
        self.assertTrue(all("scratch-proof:32" in args for args in calls))
        self.conf(omit_fast=True)
        self.make("--ephemeral-local-nvme", code=1)
        self.make("--ephemeral-local-nvme", "--bare", systems="win", code=2)

    def test_the_held_lease_and_connection_jobs_require_their_own_rehearsal(self):
        self.conf(help={"a": "scratch"})
        self.relay()
        batch = "a" * 32
        for prefix, name in (("", ARM), ("scratch-", f"v{CARD}-arm-02a")):
            act = prefix + "rehearse-make"
            self.assertEqual(self.job(act, card=CARD, systems=["arm"], commits=[NEW], rehearsal=batch)[0], 0)
            job = "scratch-down" if prefix else "scratch-beside"
            self.assertEqual(self.job(job, hosts=[name])[0], 2)
            self.assertEqual(self.job(job, hosts=[name], rehearsal="b" * 32)[0], 2)
            self.assertEqual(self.job(job, hosts=[name], rehearsal=batch)[0], 0)
        self.assertEqual(len(self.calls("down")), 1)
        self.assertFalse(self.calls("lease", "release"))
        self.conf(reason="unsupported_size")
        self.assertEqual(self.job("scratch-beside", hosts=[ARM], rehearsal=batch)[0], 1)
        self.assertEqual(self.job("scratch-down", hosts=[ARM], rehearsal=batch)[0], 1)
        self.assertEqual(self.job("retire", rehearsal=batch)[0], 0)

    def test_a_mixed_pair_waits_for_both_stops_then_asks_only_the_first_for_scratch(self):
        self.conf(help={"a": "host"})
        self.relay()
        batch = "d" * 32
        for act in ("scratch-rehearse-make", "rehearse-make"):
            self.assertEqual(self.job(act, card=CARD, systems=["arm"], commits=[NEW], rehearsal=batch)[0], 0)
        plain = f"v{CARD}-arm-02a"
        args = {"size": "xl", "hosts": [ARM, plain], "pair": True}
        self.assertEqual(self.job("scratch-size", **args)[0], 2)
        self.assertEqual(self.job("scratch-size", rehearsal="c" * 32, **args)[0], 2)
        self.assertEqual(self.job("scratch-size", rehearsal=batch, hosts=[ARM], size="xl", pair=True)[0], 2)
        mark = len(self.lines())
        code, answer = self.job("scratch-size", rehearsal=batch, **args)
        self.assertEqual(code, 0)
        rows = json.loads(answer.removeprefix("NEW-HOSTS "))["rows"]
        self.assertEqual([r.get("fast_scratch") for r in rows], [True, None])
        calls = self.lines()[mark:]
        first = next(i for i, c in enumerate(calls) if c["args"][:2] == ["lease", "create"])
        self.assertEqual({c["host"] for c in calls[:first] if c["args"][0] == "status"}, {ARM, plain})
        self.assertEqual(self.job("retire", rehearsal=batch)[0], 0)

    def test_the_probe_reads_both_profiles_the_settings_and_both_data_files(self):
        # Real pwsh, replacing only the Windows folders and the Windows boot event. No file of the interpreter is read.
        timer = self.imported()
        os.makedirs(self.path("ps", "7"))
        os.makedirs(self.path("data"))
        scripts = []
        for mode, seed in (("write", timer.SEED_FILES), ("read", "")):
            script = timer.PROBE.replace("@CHECK@", timer.CHECK_FILES.replace("@SEED@", seed))
            script = script.replace("$PSHOME", "(Join-Path $PWD 'ps/7')").replace("D:\\", "./data/")
            script = script.replace("(Get-WinEvent -FilterHashtable $boot -MaxEvents 1).RecordId", "7")
            self.assertNotIn("$pshome", script.lower())
            self.assertNotIn("d:\\", script.lower())
            scripts.append(self.write(mode + ".ps1", script))
        env = self.env(POWERSHELL_TELEMETRY_OPTOUT="1")
        pwsh = [PWSH, "-NoProfile", "-NonInteractive", "-File"]
        checker = os.path.join(HERE, "check-alias-names.ps1")
        self.assertEqual(self.run_program([*pwsh, checker, *scripts], env)[0], 0)

        def read(script):
            code, output = self.run_program([*pwsh, script], env)
            self.assertEqual(code, 0)
            return json.loads(output.strip().removeprefix("REHEARSAL "))

        before = read(scripts[0])
        self.assertEqual(before, read(scripts[1]))
        self.assertFalse(before["old"])
        for key, changed in (
            ("profile", "ps/7/profile.ps1"),
            ("profile", "ps/7/Microsoft.PowerShell_profile.ps1"),
            ("settings", "ps/7/powershell.config.json"),
            ("data", "data/rehearsal-a.bin"),
            ("data", "data/rehearsal-b.bin"),
        ):
            self.assertTrue(os.path.getsize(self.path(changed)) > 0)
            self.write(changed, "Changed")
            after = read(scripts[1])
            self.assertEqual([k for k in before if before[k] != after[k]], [key])
            before = after
        os.makedirs(self.path("ps", "agentspace-old"))
        self.assertTrue(read(scripts[1])["old"])


class Timing(Lab):
    PAUSE = "0.1"

    def test_a_pair_starts_at_one_moment_and_a_slow_step_is_named(self):
        self.relay()
        self.conf(slow_ca=["b"], slow={"a": {"sync done": 60}})
        said = self.make("--against", OLD)
        creates = {c["host"]: c for c in self.calls("lease", "create")}
        self.assertEqual({n: c["commit"] for n, c in creates.items()}, {ARM: NEW, ARM_B: OLD})
        self.assertLess(abs(creates[ARM]["t"] - creates[ARM_B]["t"]), 0.6, "One host was 1 s later to its start")
        self.assertIn("| `sync done` | 140 | 80 |", said)
        self.assertIn("| `start done` | 6 | 6 |", said)
        slower = [x for x in said.splitlines() if x.startswith("Slower:")]
        self.assertEqual(slower, ["Slower: %s, `sync done`, 140 s against 80 s of %s" % (ARM, ARM_B)], said)
        self.assertEqual(len(os.listdir(self.path("spool/times"))), 2)
        self.assertEqual(
            [c["args"] for c in self.lines() if c["program"] == "cargo"], [["xtask", "dist", "--release"]] * 2
        )
        self.assertEqual(
            os.listdir(os.path.join(self.work, "b", NEW[:12])).count("s"), 0, "The build's sources are left"
        )

    def test_parts_of_a_step_are_told_by_their_own_seconds(self):
        def parts(bootstrap):
            return [
                [0, "run begun"],
                [6, "start done"],
                [1, "setup begun"],
                [60, "setup part name=install seconds=4"],
                [0, "setup part name=bootstrap seconds=%d" % bootstrap],
                [0, "setup warning reason=made-up"],
                [2, "setup done"],
                [1, "run done"],
            ]

        self.relay()
        self.conf(log={"a": parts(52), "b": parts(12)})
        said = self.make("--against", OLD)
        self.assertIn("| `setup part install` | 4 | 4 |", said)
        self.assertIn("| `setup part bootstrap` | 52 | 12 |", said)
        self.assertIn("| `setup warning` | 60 | 60 |", said)
        self.assertIn("| `setup done` | 2 | 2 |", said)
        self.assertEqual(
            [x for x in said.splitlines() if x.startswith("Slower:")],
            ["Slower: %s, `setup part bootstrap`, 52 s against 12 s of %s" % (ARM, ARM_B)],
            said,
        )

    def test_size_restart_and_update_wait_for_the_stop_and_times_prints_them(self):
        self.relay()
        self.conf(stop_polls=3)
        self.make()
        for args, commit, size in (
            (("size", ARM, "--size", "l"), NEW, "l"),
            (("restart", ARM), NEW, "l"),
            (("update", ARM, "--commit", OLD), OLD, "l"),
        ):
            mark = len(self.lines())
            code, said = self.ec2(*args)
            self.assertEqual(code, 0, said)
            self.assertIn("| Stop, before the start |", said)
            calls = [c for c in self.lines()[mark:] if c["program"] in ("agentspace", "agentspace-operator")]
            words = [" ".join(c["args"][:2]) if c["program"] == "agentspace" else c["args"][0] for c in calls]
            create = words.index("lease create")
            self.assertEqual(words[:create].count("status"), 4, words)  # Three times stopping, then stopped.
            self.assertLess(words.index("lease release"), words.index("status"), words)
            self.assertEqual(calls[create]["commit"], commit)
            self.assertEqual(calls[create]["args"][calls[create]["args"].index("--size") + 1], size)
        code, said = self.ec2("times", ARM)
        self.assertEqual(code, 0, said)
        head = said.splitlines()[0]
        for column in ("(aaaaaaaa, m, make)", "(aaaaaaaa, l, size)", "(aaaaaaaa, l, restart)", "(bbbbbbbb, l, update)"):
            self.assertIn(column, head)
        self.assertNotIn("Slower:", said, "A host was set beside itself")
        self.assertEqual(self.ec2("times", "v%s-arm-09a" % CARD)[0], 2)

    def test_the_time_to_ready_ends_before_the_first_ssh(self):
        self.relay()
        self.conf(probe_seconds=3)
        self.make()
        name = next(n for n in os.listdir(self.path("spool/times")) if n.startswith(ARM))
        row = json.loads(self.read(self.path("spool/times", name)))
        self.assertLess(row["ready_s"], 3)
        self.assertGreaterEqual(row["answer_s"], 3)

    def test_a_data_disk_is_asked_for_at_each_start_and_goes_with_the_host(self):
        self.relay()
        self.make("--disk", "size-change-proof:32", "--disk", "D:64", systems="arm,win")
        win = "v%s-win-01a" % CARD
        self.assertEqual(self.ec2("size", ARM, win, "--size", "2xl")[0], 0)
        for host, disk in ((ARM, "size-change-proof:32"), (win, "D:64")):
            asked = [c["args"] for c in self.calls("lease", "create", host=host)]
            self.assertEqual([[a[n + 1] for n, x in enumerate(a) if x == "--disk"] for a in asked], [[disk]] * 2)
        code, said = self.ec2("retire", ARM, win)
        self.assertEqual(code, 0, said)
        self.assertEqual(len(self.calls("disk")), 2)
        for host in (ARM, win):
            self.assertEqual(self.read(os.path.join(self.home(host), ".agentspace/disks.json")), "[]")

    def test_a_disk_goes_when_its_host_has_stopped_and_a_host_that_holds_it_is_asked_again(self):
        self.PAUSE = "0.02"  # pyright: ignore[reportConstantRedefinition]  # This test's own pause
        self.relay()
        self.make("--disk", "made-up-name:32")
        self.conf(stop_polls=3, holds_disk=True)
        self.assertEqual(self.ec2("retire", ARM)[0], 0)
        order = [c["args"][0] for c in self.calls(host=ARM, program="agentspace-operator")]
        self.assertEqual(order[order.index("status") :], ["status"] * 4 + ["disk", "disk", "retire"])

    def test_a_host_whose_own_part_has_ended_is_free_while_its_twin_is_still_made(self):
        self.relay()
        self.conf(sleep_lease=["b"])
        make = self.start(
            [
                PYTHON,
                "-I",
                self.program,
                "--spool",
                self.path("spool"),
                "make",
                "--card",
                CARD,
                "--system",
                "arm",
                "--commit",
                NEW,
                "--against",
                OLD,
            ],
            self.env(HOME=self.path("ec2")),
            "make",
        )
        self.until(
            "the first one is made",
            lambda: (
                os.path.exists(os.path.join(self.work, "hosts.json"))
                and self.hosts().get(ARM, {}).get("state") == "made"
            ),
        )
        self.until("it is given back", lambda: "at work" not in self.ec2("script", ARM, text="echo free\n")[1])
        self.assertIn("at work already", self.ec2("script", ARM_B, text="echo free\n")[1])
        self.assertEqual(self.ec2("retire", ARM)[0], 0)
        self.assertIsNone(make.poll(), "The other one was not under way any more")
        self.write("stand/go-lease", "")
        self.assertEqual(make.wait(30), 0, self.read(make.log))
        self.assertEqual((self.retired(ARM), self.hosts()[ARM_B]["state"]), (True, "made"))

    def test_a_retire_goes_on_past_one_that_is_retired_already(self):
        self.relay()
        self.make("--against", OLD)
        self.assertEqual(self.ec2("retire", ARM)[0], 0)
        self.assertEqual(self.ec2("retire", ARM, ARM_B)[0], 0)
        self.assertTrue(self.retired(ARM, ARM_B))
        self.assertEqual(len(self.calls("retire", program="agentspace-operator")), 2)

    def test_a_wait_for_a_run_under_way_has_an_end(self):
        timer = self.imported()
        timer.READY_SECONDS, timer.PAUSE, tries = 0.5, 0.01, []  # pyright: ignore[reportAttributeAccessIssue]  # For this test alone

        def busy(*args, **more):
            tries.append(args)
            raise timer.Trouble("agentspace: A run is already running")

        host = timer.Host.__new__(timer.Host)
        host.operator = busy
        began = time.monotonic()
        with self.assertRaises(timer.Trouble):
            host.patiently("retire")
        self.assertGreater(len(tries), 1)
        self.assertLess(time.monotonic() - began, 10)

    def test_a_relay_that_is_ended_by_hand_names_the_hosts_that_are_left(self):
        relay = subprocess.Popen(
            self.relay_argv(),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            env=self.env(),
            cwd=self.lab,
            text=True,
            preexec_fn=lambda: signal.signal(signal.SIGINT, signal.SIG_DFL),
        )
        self.started.append(relay)
        self.make()
        relay.send_signal(signal.SIGINT)
        said = relay.communicate(timeout=30)[0]
        self.assertEqual(relay.returncode, 0, said)
        self.assertIn("Hosts that are there, and cost until they are retired:\n%s  aaaaaaaa" % ARM, said)

    def test_a_step_that_says_its_own_seconds_is_told_by_them(self):
        self.relay()
        self.conf(
            log={
                "a": [
                    [0, "run begun"],
                    [9, "deploy done type=m9g.xlarge seconds=8"],
                    [5, "sync done seconds=77 reason=x"],
                    [1, "run done seconds=94"],
                ]
            }
        )
        said = self.make()
        self.assertIn("| `deploy done` | 8 |", said)
        self.assertIn("| `sync done` | 77 |", said)
        self.assertIn("| `run done` | 1 |", said)

    def test_a_gpu_host_asks_for_a_gpu_and_a_windows_host_is_xl(self):
        self.relay()
        self.make(systems="gpu,win")
        made = {c["host"]: c["args"] for c in self.calls("lease", "create")}
        self.assertEqual(made["v%s-gpu-01a" % CARD][-2:], ["--gpu", "l4"])
        self.assertNotIn("--gpu", made["v%s-win-01a" % CARD])
        for args in made.values():
            self.assertEqual(args[args.index("--size") + 1], "xl")

    def test_a_build_beside_a_timing_is_told_and_runs_below_everything_else(self):
        self.relay()
        self.assertNotIn("meanwhile", self.make(), "Its own build ended before its start")
        self.conf(slow_build=OLD, sleep_lease=[ARM])
        first = self.start(
            [PYTHON, "-I", self.program, "--spool", self.path("spool"), "restart", ARM],
            self.env(HOME=self.path("ec2")),
            "restart",
        )
        self.until("the restart asks for its lease", lambda: len(self.calls("lease", "create")) == 2)
        other = self.start(
            [
                PYTHON,
                "-I",
                self.program,
                "--spool",
                self.path("spool"),
                "make",
                "--card",
                CARD,
                "--system",
                "amd",
                "--commit",
                OLD,
            ],
            self.env(HOME=self.path("ec2")),
            "make",
        )
        self.until("the other build runs", lambda: len(self.calls("xtask")) == 2)
        self.write("stand/go-build", "")  # It ends before the restart does, and was beside it all the same.
        self.assertEqual(other.wait(30), 0, self.read(other.log))
        self.write("stand/go-lease", "")
        self.assertEqual(first.wait(30), 0)
        self.assertIn("%s: The laptop built a commit's programs meanwhile" % ARM, self.read(first.log))
        self.assertEqual([c["nice"] for c in self.calls("xtask")], [os.nice(0) + 10] * 2)


class LeaseNames(Lab):
    """What a lease says its host is for, so that the host's name in EC2 is whole (#0664; D248). The label is the card, the
    system and the name's number and letter, and the project is agentspace, when the CLI that is asked knows the flags."""

    PAUSE = "0.1"

    @staticmethod
    def name_flags(args):
        return {word: args[args.index(word) + 1] for word in ("--for", "--label") if word in args}

    def asked(self, host):
        """The flags of each lease that was asked for on a host, in the order of the calls."""
        return [self.name_flags(c["args"]) for c in self.calls("lease", "create", host=host)]

    def said_of_the_name(self, *texts):
        return [line for text in texts for line in text.split("\n") if "EC2" in line and "name" in line.lower()]

    def test_name_every_lease_at_make_size_restart_update_and_with_a_gpu(self):
        relay = self.relay()
        gpu, win = "v%s-gpu-01a" % CARD, "v%s-win-01a" % CARD
        said = [self.make(systems="arm,gpu,win")]
        for args in (("size", ARM, "--size", "l"), ("restart", ARM), ("update", ARM, "--commit", OLD)):
            code, text = self.ec2(*args)
            self.assertEqual(code, 0, text)
            said.append(text)
        flags = lambda name: {"--for": "agentspace", "--label": name[1:]}
        self.assertEqual(self.asked(ARM), [flags(ARM)] * 4)
        self.assertEqual(self.asked(gpu), [flags(gpu)])
        self.assertEqual(self.asked(win), [flags(win)])
        self.assertEqual(flags(gpu), {"--for": "agentspace", "--label": "%s-gpu-01a" % CARD})
        self.assertEqual(self.said_of_the_name(self.read(relay.log), *said), [], "There is nothing to say of the name")
        self.assertEqual(
            len(self.lines("helps.jsonl")), 7, "The help was not read before each lease, and before an update's stop"
        )

    def test_named_hosts_use_only_the_commit_home_even_on_restart_and_retire(self):
        self.conf(help={"a": "host"})
        self.relay()
        self.make("--ephemeral-local-nvme", "--disk", "scratch-proof:32")
        name = ARM[1:] + "-tests"
        for action in ("update", "sync"):
            self.assertEqual(self.ec2(action, ARM, "--commit", OLD)[0], 1)
        self.assertFalse(self.calls("lease", "release"))
        for args in (("restart", ARM), ("size", ARM, "--size", "xl"), ("retire", ARM)):
            code, text = self.ec2(*args)
            self.assertEqual(code, 0, text)
        self.assertTrue(self.retired(ARM))
        leases = self.calls("lease", "create")
        self.assertEqual(len(leases), 3)
        for call in leases:
            args = call["args"]
            for flag, expected in (("--project", ARM), ("--host", name), ("--for", "agentspace")):
                self.assertEqual(args[args.index(flag) + 1], expected)
        self.assertTrue(all(c["args"][2] == ARM for c in self.calls("project", "create")))
        self.assertTrue(self.calls("disk"))
        self.assertTrue(self.calls("retire"))
        for call in self.calls(program="agentspace-operator"):
            args = call["args"]
            if "-Host" in args:
                self.assertEqual(args[args.index("-Host") + 1], f"{ARM}.{name}")
                self.assertEqual(args[args.index("-Platform") + 1], "linux/arm64")
            if args[0] == "retire":
                self.assertEqual(args[args.index("-Confirm") + 1], f"{ARM}.linux-arm64.{name}")
        probes = [c["args"][0] for c in self.calls(program="ssh", host=ARM) if c["args"][-1] == "probe"]
        self.assertTrue(probes and all(alias == f"{ARM}-{name}.{ARM}.project.agentspace" for alias in probes))

    def test_old_home_keeps_its_original_host_through_a_cli_upgrade(self):
        self.conf(help={"a": "host"})
        self.relay()
        self.make(commit=OLD)
        code, text = self.ec2("update", ARM, "--commit", NEW)
        self.assertEqual(code, 0, text)
        before, after = (c["args"] for c in self.calls("lease", "create"))
        self.assertNotIn("--host", before)
        self.assertEqual(after[after.index("--host") + 1], "architect")
        self.assertEqual(self.ec2("retire", ARM)[0], 0)

    def test_live_checks_reach_the_strict_cli_through_the_relay_and_commit_home(self):
        # The scratch check requires both durations to stay positive after rounding to tenths.
        self.conf(help={"a": "host"}, lease_seconds=0.1, probe_seconds=0.1)
        self.relay()
        self.make()
        # The two checks of a pending lease deliberately stop at a ready answer. Only their creates are under test.
        check = """
import pathlib, runpy, sys
here, work, name, spool, commit = sys.argv[1:]
def load(file):
    return runpy.run_path(here + "/" + file + ".py")
subject = load("nobody-holds")["Subject"](work, name)
host = subject.host
assert subject.ask()
new = load("new-host-times")
import types
programs = types.SimpleNamespace(**new)
assert load("no-room")["show"](programs, host, host.home / "unused") == 1
wait = load("waiting-lease")["Run"](programs, host, host.home / "unused")
assert wait.shown("m", False) == ["the lease was not pending"]
scratch = load("fast-scratch")["Check"](pathlib.Path(spool), commit, "arm")
scratch.lease("Make", fast=True, make=True)
"""
        code, _ = self.run_program(
            [PYTHON, "-I", "-c", check, LIVE, self.work, ARM, self.path("spool"), NEW], self.env()
        )
        self.assertEqual(code, 0, "A live check did not reach its expected answer")
        creates = self.calls("lease", "create")
        self.assertEqual(len(creates), 5)
        for call in creates:
            args = call["args"]
            self.assertEqual(args[args.index("--host") + 1], call["host"][1:] + "-tests")
            self.assertEqual(self.name_flags(args), {"--for": "agentspace", "--label": call["host"][1:]})
        self.assertTrue(creates[-1]["host"].startswith("v0640-"))
        self.assertIn("--ephemeral-local-nvme", creates[-1]["args"])

    def test_name_two_hosts_of_one_job_each_get_their_own_letter(self):
        self.relay()
        self.make("--against", OLD)
        self.assertEqual(
            (self.asked(ARM), self.asked(ARM_B)),
            (
                [{"--for": "agentspace", "--label": "%s-arm-01a" % CARD}],
                [{"--for": "agentspace", "--label": "%s-arm-01b" % CARD}],
            ),
        )

    def test_name_an_older_commit_is_given_what_its_own_help_knows_and_it_is_said(self):
        relay = self.relay()
        self.conf(help={"b": "label"})
        said = self.make("--against", OLD)
        self.assertEqual(self.asked(ARM), [{"--for": "agentspace", "--label": "%s-arm-01a" % CARD}])
        self.assertEqual(self.asked(ARM_B), [{"--label": CARD}])
        of_name = self.said_of_the_name(said, self.read(relay.log))
        self.assertTrue(of_name, "Nothing says that the name in EC2 will not be whole")
        self.assertFalse([line for line in of_name if ARM + ":" in line], "The host with the newer CLI is named too")
        self.conf(help={"b": "old"})
        mark = len(self.read(relay.log))
        code, text = self.ec2("update", ARM_B, "--commit", OLD)
        self.assertEqual(code, 0, text)
        self.assertEqual(self.asked(ARM_B)[-1], {})
        self.assertTrue(
            self.said_of_the_name(text, self.read(relay.log)[mark:]),
            "Nothing says that the name in EC2 will not be whole",
        )

    def test_name_an_update_to_programs_that_could_not_read_the_hosts_leases_is_refused_and_it_still_retires(self):
        self.relay()
        self.make()
        for kind in ("label", "old"):
            self.conf(help={"b": kind})
            began = len(self.lines("calls.jsonl"))
            for action in ("update", "sync"):
                code, text = self.ec2(action, ARM, "--commit", OLD)
                self.assertEqual(code, 1, text)
                self.assertIn("older than v1.20", text)
            self.assertEqual(
                [c for c in self.lines("calls.jsonl")[began:] if c["args"][:1] in (["lease"], ["down"])],
                [],
                "The host was stopped, or asked for a lease",
            )
        self.assertEqual(self.ec2("restart", ARM)[0], 0, "It is no longer worked by the commit that it had")
        self.assertEqual(self.ec2("retire", ARM)[0], 0)

    def test_name_a_help_that_cannot_be_read_fails_its_host_and_asks_for_no_lease(self):
        self.relay()
        self.conf(help={"b": "fail"})
        said = self.make("--against", OLD, code=1)
        self.assertRegex(said, "(?im)^.*%s: FAILED.*help" % ARM_B, "The failure does not say that it is the help")
        self.assertEqual(self.asked(ARM_B), [], "A lease was asked for with no help read")

    def test_legacy_lease_without_optional_members_still_probes_before_an_update(self):
        self.conf(help={"a": "old", "b": "fail"})
        self.relay()
        self.make()
        for action in ("update", "sync"):
            code, text = self.ec2(action, ARM, "--commit", OLD)
            self.assertEqual(code, 1)
            self.assertIn("help", text)
        self.assertFalse(self.calls("lease", "release"))
        self.assertFalse(self.calls("sync"))
        self.assertEqual(self.ec2("restart", ARM)[0], 0)

    def test_name_the_help_is_read_before_the_clock_starts(self):
        self.relay()
        self.conf(slow_help=["a"], help_seconds=4)
        self.make()
        self.assertEqual(self.ec2("restart", ARM)[0], 0)
        rows = [
            json.loads(self.read(self.path("spool/times", n)))
            for n in os.listdir(self.path("spool/times"))
            if n.startswith(ARM)
        ]
        self.assertEqual(len(rows), 2)
        for row in rows:
            self.assertLess(row["ready_s"], 3, "The time to ready holds the reading of the help")


class Failures(Lab):
    def test_a_set_up_that_failed_ends_at_once_with_its_reason(self):
        self.relay()
        self.conf(
            pending_first=True,
            stay_pending=True,
            log={
                "a": [
                    [0, "run begun"],
                    [9, "deploy done"],
                    [9, "sync failed reason=The made-up copy failed."],
                    [0, "run failed"],
                ]
            },
        )
        began = time.monotonic()
        said = self.make(code=1)
        self.assertLess(time.monotonic() - began, 20)
        self.assertIn("%s: FAILED. Its set-up failed. sync: reason=The made-up copy failed." % ARM, said)

    def test_a_host_that_fails_is_named_the_others_go_on_and_it_can_be_retired(self):
        self.relay()
        self.conf(fail_lease=["b"])
        said = self.make("--against", OLD, code=1)
        self.assertIn("%s: FAILED. Its lease is unsatisfiable" % ARM_B, said)
        self.assertNotIn("%s: FAILED" % ARM, said)
        self.assertIn("**`create` to `ready`**", said)
        self.assertEqual(self.ec2("retire", ARM, ARM_B)[0], 0)
        self.assertTrue(self.retired(ARM, ARM_B))

    def test_one_that_fails_before_the_start_holds_the_others_back(self):
        self.relay()
        self.conf(fail_ca=["b"])
        said = self.make("--against", OLD, code=1)
        self.assertIn("%s: FAILED. ca: exit 1" % ARM_B, said)
        self.assertIn("%s: FAILED. Another host of its job failed before the start" % ARM, said)
        self.assertEqual(self.calls("lease", "create"), [])
        self.assertEqual(self.ec2("retire", ARM, ARM_B)[0], 0)

    def test_a_retire_that_fails_says_so_and_can_be_done_again(self):
        self.relay()
        self.make()
        self.conf(fail_retire=[ARM])
        code, said = self.ec2("retire", ARM)
        self.assertEqual(code, 1, said)
        self.assertIn("NOT RETIRED. retire: exit 1", said)
        self.assertEqual(self.hosts()[ARM]["state"], "made")
        self.assertTrue(os.path.islink(os.path.join(self.home(ARM), ".aws")))
        self.conf(fail_retire=[])
        self.assertEqual(self.ec2("retire", ARM)[0], 0)

    def test_a_relay_that_ended_while_hosts_were_made_says_so_and_here_ends_them(self):
        relay = self.relay()
        self.conf(sleep_lease=["a"])
        make = self.start(
            [
                PYTHON,
                "-I",
                self.program,
                "--spool",
                self.path("spool"),
                "make",
                "--card",
                CARD,
                "--system",
                "arm",
                "--commit",
                NEW,
            ],
            self.env(HOME=self.path("ec2")),
            "make",
        )
        self.until("the lease is asked for", lambda: self.calls("lease", "create"))
        self.stop(relay)
        self.stop(make)
        self.conf(sleep_lease=[])
        again = self.relay()
        self.until("it says so", lambda: "%s: It was not made to its end" % ARM in self.read(again.log))
        self.stop(again)
        code, said = self.run_program([PYTHON, "-I", self.program, "here", "status", "--work", self.work], self.env())
        self.assertIn("%s  aaaaaaaa  m    making" % ARM, said)
        code, said = self.run_program(
            [PYTHON, "-I", self.program, "here", "retire", "--all", "--work", self.work], self.env()
        )
        self.assertEqual(code, 0, said)
        self.assertTrue(self.retired(ARM))

    def test_the_relay_itself_retires_a_host_past_4_hours_but_not_one_at_work(self):
        self.PAUSE = "0.02"  # It looks each 1.2 s.
        relay = self.relay()
        self.make(systems="arm,amd")
        amd = "v%s-amd-01a" % CARD
        self.conf(hold_script=[ARM])
        script = self.start(
            [PYTHON, "-I", self.program, "--spool", self.path("spool"), "script", ARM],
            self.env(HOME=self.path("ec2")),
            "script",
        )
        self.until("the script runs", lambda: self.calls("script-came"))
        self.backdate(ARM, amd)
        self.until("the idle one is retired", lambda: self.retired(amd))
        time.sleep(3)
        self.assertFalse(self.retired(ARM), "A host at work was retired")
        self.write("stand/go", "")
        script.wait(30)
        self.until("the other one follows", lambda: self.retired(ARM))
        self.assertIn("%s: It is past 4 hours, and is retired now" % ARM, self.read(relay.log))
        self.assertEqual(len(self.calls("retire", program="agentspace-operator")), 2)

    def test_a_retire_waits_for_a_run_that_goes_on_after_its_relay(self):
        self.PAUSE = "0.02"  # pyright: ignore[reportConstantRedefinition]  # This test's own pause
        self.relay()
        self.make()
        self.conf(run_under_way=[ARM])
        retire = self.start(
            [PYTHON, "-I", self.program, "--spool", self.path("spool"), "retire", ARM],
            self.env(HOME=self.path("ec2")),
            "retire",
        )
        tries = lambda: self.calls("retire", program="agentspace-operator")
        self.until("it tries again", lambda: len(tries()) > 2)
        self.assertFalse(self.retired(ARM))
        self.assertTrue(os.path.islink(os.path.join(self.home(ARM), ".aws")), "Its links went before its stack")
        self.write("stand/run-ended", "")
        self.assertEqual(retire.wait(30), 0, self.read(retire.log))
        self.assertTrue(self.retired(ARM))

    def test_a_host_past_4_hours_that_cannot_be_retired_is_told_here_and_not_each_minute(self):
        self.PAUSE = "0.01"  # pyright: ignore[reportConstantRedefinition]  # It looks each 0.6 s, and tries again after 6.
        relay = self.relay()
        self.make()
        self.conf(fail_retire=[ARM])
        self.backdate(ARM)
        out = self.path("spool/out")
        self.until(
            "the alarm is here", lambda: [n for n in os.listdir(out) if n.startswith("alarm-") and n.endswith(".txt")]
        )
        time.sleep(3)
        self.assertEqual(self.read(relay.log).count("PAST 4 HOURS AND NOT RETIRED"), 1)
        self.assertEqual(len(self.calls("retire", program="agentspace-operator")), 1)
        said = self.ec2("status")[1]
        self.assertIn("ALARM: ", said)
        self.assertIn("%s: PAST 4 HOURS AND NOT RETIRED" % ARM, said)
        self.assertNotIn("0123456789abcdef0", said)
        self.conf(fail_retire=[])
        self.until("it is tried again", lambda: self.retired(ARM), 20)

    def test_a_gpu_host_has_the_tailscale_client_by_a_second_name_of_the_one_file(self):
        real = self.write("real/.agentspace/tailscale-client.json", "made up\n", 0o600)
        self.relay()
        self.make(systems="gpu,win")
        gpu, win = "v%s-gpu-01a" % CARD, "v%s-win-01a" % CARD
        client = os.path.join(self.home(gpu), ".agentspace/tailscale-client.json")
        self.assertTrue(os.path.samefile(real, client), "It is a copy")
        self.assertFalse(os.path.exists(os.path.join(self.home(win), ".agentspace/tailscale-client.json")))
        self.assertEqual(self.ec2("retire", gpu, win)[0], 0)
        self.assertFalse(os.path.lexists(client))
        self.assertEqual(self.read(real), "made up\n")
        self.assertEqual((os.stat(real).st_nlink, os.stat(real).st_mode & 0o777), (1, 0o600))


class Bare(Lab):
    NAME_ = "v%s-win-01a" % CARD

    def test_a_bare_host_ends_at_its_first_copy_and_is_reached_as_windows_5_1(self):
        self.relay()
        said = self.make("--bare", systems="win")
        self.assertIn("| `start done` |", said)
        self.assertEqual([c["args"] for c in self.calls("no-ssh-answered")], [["no-ssh-answered", 97, 97]])
        provision = self.calls("provision")[0]
        names = ["AGENTSPACE_SCP_CMD", "AGENTSPACE_SSH_CMD", "AGENTSPACE_SSH_DIR", "AGENTSPACE_STATE_DIR"]
        self.assertEqual(provision["names"], names)
        # With no leases.json there, the run's end does not stop the host that is reached right after it.
        folder = os.path.join(self.home(self.NAME_), "no-leases")
        self.assertEqual([c["args"] for c in self.calls("state-folder")], [["state-folder", folder, []]])
        others = [
            c for c in self.lines() if "AGENTSPACE_STATE_DIR" in c.get("names", ()) and c["args"] != provision["args"]
        ]
        self.assertEqual(others, [], "Another program was given the empty state folder")
        self.assertEqual(self.calls("lease", "create"), [])
        mark = len(self.lines())
        code, said = self.ec2("script", self.NAME_, text="'it ran ' + [int][char]'\u00e9'\nexit 7\n")
        self.assertEqual(code, 7, said)
        self.assertIn("it ran 233", said)
        self.assertNotIn("NEW-HOSTS-EXIT", said)
        used = [(c["program"], c["args"][:2]) for c in self.lines()[mark:]]
        self.assertEqual(used[0], ("agentspace-operator", ["status", "-Host"]), used)
        self.assertEqual(used[1], ("ssh", ["agentspace-host.%s.windows-amd64" % self.NAME_, "powershell"]), used)
        boot = self.read(self.path("stand/boot-powershell.ps1"))
        self.assertIn("$PSHOME\\powershell.exe", boot)
        self.assertEqual(self.ec2("restart", self.NAME_)[0], 1)
        self.assertEqual(self.ec2("first-work", self.NAME_)[0], 1)
        with open(os.path.join(self.home(self.NAME_), ".agentspace/leases.json"), "rb") as handle:
            self.assertEqual(handle.read(), b'{"version":0,"leases":[]}\n')
        self.assertEqual(self.ec2("retire", self.NAME_)[0], 0)
        self.parse(self.path("stand/boot-powershell.ps1"))

    def test_a_bare_host_that_ssh_does_not_reach_is_a_failure(self):
        self.relay()
        self.conf(probe_exit=255)
        self.assertIn("FAILED. ssh to a bare host: exit 255", self.make("--bare", systems="win", code=1))

    def test_a_build_can_be_asked_for_alone(self):
        self.relay()
        code, said = self.ec2("build", "--commit", NEW)
        self.assertEqual(code, 0, said)
        self.assertEqual((len(self.calls("xtask")), self.calls("lease", "create")), (1, []))
        self.make()
        self.assertEqual(len(self.calls("xtask")), 1)

    def parse(self, *paths):
        code = (
            "$bad = 0; foreach ($f in $args) { $errors = $null; "
            "[void][Management.Automation.Language.Parser]::ParseFile($f, [ref]$null, [ref]$errors); "
            'foreach ($e in $errors) { $bad = 1; "$($f): $($e.Message)" } }; exit $bad'
        )
        self.write("parse.ps1", code)
        got, said = self.run_program(
            [PWSH, "-NoProfile", "-NonInteractive", "-File", self.path("parse.ps1"), *paths],
            self.env(HOME=self.path("ec2"), PATH="/usr/bin:/bin"),
        )
        self.assertEqual(got, 0, said)

    def test_a_run_that_did_not_get_to_its_start_or_got_past_its_first_copy_is_a_failure(self):
        self.relay()
        for mode, words in (
            ("nostart", "provision: exit 1"),
            ("past", "provision: exit 1"),
            ("past_setup", "provision: exit 1"),
            ("exit0", "did not end at its first copy"),
        ):
            self.conf(bare=mode)
            said = self.make("--bare", systems="win", code=1)
            self.assertIn("FAILED.", said, mode)
            self.assertIn(words, said, mode)
        self.assertEqual({h["state"] for h in self.hosts().values()}, {"making"})


class Masks(Lab):
    def test_no_id_leaves_the_laptop(self):
        self.relay()
        seen = []
        self.conf(
            fail_lease=["b"],
            event=IDS[1],
            log={"a": [[0, "run begun"], [1, "deploy done " + SAID_IDS], [1, "run done"]]},
        )
        seen.append(self.make("--against", OLD, "--first-work", code=1))
        self.conf(cargo_fail=SAID_IDS)
        seen.append(self.ec2("first-work", ARM)[1])
        seen.append(self.ec2("script", ARM, text="echo '%s'\necho '%s' >&2\nexit 5\n" % (SAID_IDS, SAID_IDS))[1])
        self.conf(fail_retire=[ARM])
        seen.append(self.ec2("retire", ARM)[1])
        self.conf(build_fail=OLD, fail_retire=[])
        shutil.rmtree(os.path.join(self.work, "b", OLD[:12]))  # This test's own throwaway folder.
        seen.append(self.ec2("update", ARM, "--commit", OLD)[1])
        for words in (
            "FAILED. Its lease is unsatisfiable",
            "The first work: exit 1",
            "<account>",
            "NOT RETIRED",
            "The build of",
        ):
            self.assertIn(words, "\n".join(seen))
        for folder, _, names in os.walk(self.path("spool")):
            seen += [self.read(os.path.join(folder, n)) for n in names]
        kept = [
            json.loads(self.read(os.path.join(self.path("spool/times"), n)))
            for n in os.listdir(self.path("spool/times"))
        ]
        came = json.dumps([r.get("events") for r in kept])
        self.assertIn('"<i>"', came, "No event's ID came, so its mask was not looked at")
        seen.append(json.dumps(kept))
        everything = "\n".join(seen)
        self.assertEqual(
            [i for i, made_up in enumerate(IDS) if made_up in everything], [], "These IDs, by number, came over"
        )


class FirstWork(Lab):
    def left(self, name):
        return [n for n in os.listdir(self.path("stand/host", name)) if n.startswith("first-work")]

    def test_linux_clones_at_the_hosts_commit_and_builds_under_touch(self):
        self.relay()
        self.conf(cargo_seconds=1.2)
        said = self.make("--first-work")
        for row in ("Clone of agentspace", "First `cargo build --workspace`", "**`create` to the first work done**"):
            self.assertIn("| %s |" % row, said)
        kept = json.loads(self.read(os.path.join(self.path("spool/times"), os.listdir(self.path("spool/times"))[0])))
        self.assertGreaterEqual(kept["build_s"], 1.0)
        self.assertGreaterEqual(kept["work_s"], kept["ready_s"] + kept["build_s"])
        ran = self.lines("host.jsonl")
        clone = next(c for c in ran if c["program"] == "git" and "clone" in c["args"])["args"]
        self.assertEqual(clone[:2], ["-c", "credential.helper="])
        self.assertIn("https://github.com/SixbucksSolutions/agentspace.git", clone)
        self.assertEqual([c["args"][-1] for c in ran if "checkout" in c["args"]], [NEW])
        self.assertEqual(
            [(c["args"], c["cwd"], c["under"]) for c in ran if c["program"] == "cargo"],
            [(["build", "--workspace"], "r", "yes")],
        )
        self.assertEqual(self.left(ARM), [], "Its folder is left on the host")

    def test_a_first_work_that_fails_leaves_no_folder_and_keeps_the_timings(self):
        self.relay()
        self.conf(cargo_fail="made-up compile error")
        said = self.make("--first-work", code=1)
        self.assertIn("The first work: exit 1", said)
        self.assertIn("made-up compile error", said)
        self.assertIn("**`create` to `ready`**", said)
        self.assertIn("| Clone of agentspace |", said)
        self.assertNotIn("first work done", said)
        self.assertEqual(self.hosts()[ARM]["state"], "made")
        self.assertEqual(self.left(ARM), [])
        self.conf(git_fail="made-up clone error")
        code, said = self.ec2("first-work", ARM)
        self.assertEqual(code, 1, said)
        self.assertIn("made-up clone error", said)
        self.assertNotIn("| Clone of agentspace |", said)
        self.assertEqual(self.left(ARM), [])

    def test_windows_clones_and_fetches_and_says_when_there_is_no_cargo(self):
        win = "v%s-win-01a" % CARD
        self.relay()
        said = self.make("--first-work", systems="win")
        self.assertIn("| `cargo fetch --locked` |", said)
        self.assertNotIn("cargo build", said)
        ran = self.lines("host.jsonl")
        self.assertEqual([c["args"] for c in ran if c["program"] == "cargo"], [["fetch", "--locked"]])
        self.assertEqual([c["under"] for c in ran if c["program"] == "cargo"], ["yes"])
        self.assertEqual(self.left(win), [])
        shutil.copy(self.path("stand/boot-pwsh.ps1"), self.path("boot.ps1"))
        script = next(iter(os.listdir(self.path("stand/scripts"))))
        shutil.copy(self.path("stand/scripts", script), self.path("first.ps1"))
        Bare.parse(self, self.path("boot.ps1"), self.path("first.ps1"))  # pyright: ignore[reportArgumentType]  # It takes any test
        self.conf(cargo_fail="made-up fetch error")
        code, said = self.ec2("first-work", win)
        self.assertEqual(code, 1, said)
        self.assertIn("made-up fetch error", said)
        self.assertEqual(self.left(win), [])
        os.remove(self.path("stand/hostbin/cargo"))
        code, said = self.ec2("first-work", win)
        self.assertEqual(code, 0, said)
        self.assertIn("%s: No `cargo` on this host" % win, said)
        self.assertIn("| Clone of agentspace |", said)
        self.assertNotIn("| `cargo fetch --locked` |", said)

    def test_a_script_has_its_exit_and_takes_the_spool_after_the_command_too(self):
        self.relay()
        self.make()
        env = self.env(HOME=self.path("ec2"))
        argv = [PYTHON, "-I", self.program, "script", ARM, "--timeout", "60", "--spool", self.path("spool")]
        code, said = self.run_program(argv, env, text="echo from the host\nexit 7\n")
        self.assertEqual(code, 7, said)
        self.assertIn("from the host", said)
        self.assertEqual([c["args"] for c in self.calls("script-came")], [["script-came", "whole"]])


def main():
    # A shell that starts this in the background has Ctrl+C ignored, and a program that inherits that never sees it.
    signal.signal(signal.SIGINT, signal.default_int_handler)
    loader = unittest.TestLoader()
    everything = []

    def flatten(suite):
        for one in suite:
            if isinstance(one, unittest.TestSuite):
                flatten(one)
            else:
                everything.append(one)

    flatten(loader.loadTestsFromModule(sys.modules[__name__]))
    wanted = sys.argv[1:]
    if wanted:
        names = {
            one: (one._testMethodName, type(one).__name__ + "." + one._testMethodName, type(one).__name__)
            for one in everything
        }
        unknown = [name for name in wanted if not any(name in found for found in names.values())]
        if unknown:
            print("No test has the name %s" % ", ".join(unknown))
            return 2
        everything = [one for one in everything if set(wanted) & set(names[one])]
    lock = threading.Lock()
    bad = []
    began = time.monotonic()

    def run_one(test):
        result = unittest.TestResult()
        started = time.monotonic()
        test.run(result)
        problems = result.errors + result.failures
        name = type(test).__name__ + "." + test._testMethodName
        ok = not problems and not result.skipped and not result.unexpectedSuccesses
        with lock:
            print("%s %5.1fs %s" % ("Pass" if ok else "FAIL", time.monotonic() - started, name), flush=True)
            if not ok:
                bad.append((name, [text for _, text in problems] + [why for _, why in result.skipped]))

    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        list(pool.map(run_one, everything))
    for name, texts in bad:
        print("\n=== %s ===" % name)
        for text in texts:
            print(text[-5000:])
    print(
        "\n%d tests, %d passed, %d failed, in %.0f seconds"
        % (len(everything), len(everything) - len(bad), len(bad), time.monotonic() - began)
    )
    return 1 if bad or not everything else 0


if __name__ == "__main__":
    sys.exit(main())
