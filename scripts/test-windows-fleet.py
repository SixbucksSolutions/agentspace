#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of the Windows test fleet's programs, scripts/live/windows-fleet* (#0629).

  uv run scripts/test-windows-fleet.py                 Runs every test
  python3 -I scripts/test-windows-fleet.py             The same
  python3 -I scripts/test-windows-fleet.py <test> ...  Runs those tests, by name

RFC 2119 keywords; the capitals are load-bearing. Linux alone, on agentspace's EC2 host. The programs are started as
processes and never imported. Stand-ins play ssh, agentspace and agentspace-operator, and stubs that log and fail play
aws, scp, git, powershell, pwsh and the shells. No test MAY reach a real host, a real AWS or the real agentspace
programs. Every path is below one throwaway folder per test, under TMPDIR when that is not under /tmp, else under the
checkout's target folder; heavy-gate.sh refuses /tmp. HOME and USERPROFILE are in that folder, but for the tests that
run cargo, which keep HOME (AGENTS.md: a toolchain program MUST NOT run under a moved home).

A stand-in names its interpreter by its full path, holds a shared lock while it lives, and ends when the program that
started it has ended. Each test ends what it started through the Popen object that started it, and then shows that no
stand-in is left by taking the lock alone. No process is ended by its number.

WINDOWS_FLEET_TEST_PROGRAMS names another folder of the programs, to show that a test fails on a broken copy.
"""

import base64
import concurrent.futures
import datetime
import fcntl
import hashlib
import json
import os
import queue
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import zipfile
from typing import IO, Any

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
LIVE = os.environ.get("WINDOWS_FLEET_TEST_PROGRAMS") or os.path.join(HERE, "live")
PYTHON = "/usr/bin/python3"
CARD = "0623"
FEED_REAL = "ec2-real"
FEED_FAKE = "ec2-fake"

# The stubs stand where a program that MUST NOT be started would be found.
STUBS = ("aws", "scp", "git", "powershell", "powershell.exe", "pwsh", "bash", "sh", "cmd", "cmd.exe")

COMMON = r"""#!/usr/bin/python3 -I
import base64, fcntl, hashlib, json, os, re, signal, stat, subprocess, sys, threading, time

S = os.environ["STANDIN"]
NAME = os.path.basename(sys.argv[0])
ARGS = sys.argv[1:]
BORN = os.getppid()


def p(*parts):
    return os.path.join(S, *parts)


ALIVE = open(p("alive.lock"), "a")
fcntl.flock(ALIVE, fcntl.LOCK_SH)


def locked(function):
    with open(p("lock"), "a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        return function()


def load(name, default):
    try:
        with open(p(name), encoding="utf-8") as handle:
            return json.load(handle)
    except FileNotFoundError:
        return default


def save(name, document):
    with open(p(name + ".new"), "w", encoding="utf-8") as handle:
        json.dump(document, handle)
    os.replace(p(name + ".new"), p(name))


def note(file, **record):
    def write():
        record.update(program=NAME, t=time.monotonic())
        with open(p(file), "a", encoding="utf-8") as handle:
            handle.write(json.dumps(record) + "\n")
    locked(write)


def over():
    # The test's folder is gone once the test is: that also ends a stand-in whose parent ended before it looked.
    return os.getppid() != BORN or os.path.exists(p("stop")) or not os.path.isdir(S)


def pause(seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if over():
            sys.exit(99)
        time.sleep(0.02)


def wait_file(path, seconds=60):
    end = time.monotonic() + seconds
    while not os.path.exists(path):
        if over() or time.monotonic() > end:
            sys.exit(99)
        time.sleep(0.02)


def config():
    return load("config.json", {})
"""

STUB = (
    COMMON
    + r"""
note("calls.jsonl", args=ARGS)
sys.exit(97)
"""
)

SSH = (
    COMMON
    + r'''
HOST = re.compile(r"^(?:[A-Za-z0-9_-]+@)?host-001\.(v[0-9]+-win-[0-9]+)\.project\.agentspace$")


def layers(text, depth=0):
    """The text, and every text that is in it as base64, so that any bootstrap's way of sending a script is seen."""
    yield text
    if depth >= 3:
        return
    for blob in re.findall(r"[A-Za-z0-9+/]{24,}={0,2}", text):
        blob = blob.rstrip("=")
        try:
            raw = base64.b64decode(blob + "=" * (-len(blob) % 4), validate=True)
        except ValueError:
            continue
        for encoding in ("utf-8", "utf-16-le"):
            try:
                inner = raw.decode(encoding)
            except UnicodeDecodeError:
                continue
            plain = sum(1 for c in inner if c in "\r\n\t" or " " <= c < "\x7f")
            if inner and plain >= 0.9 * len(inner):
                yield from layers(inner, depth + 1)


def real_feed(command):
    if os.path.exists(p("hold")):
        sys.exit(255)
    generation = load("cut.json", 0)
    child = subprocess.Popen(["/bin/sh", "-c", "exec " + command], env=dict(os.environ, PATH=config()["feed_path"]))

    asked = []
    # The handler only takes note: a wait inside it can block for ever on the lock that the loop's own poll holds.
    for number in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(number, lambda *_: asked.append(True))
    note("feeds.jsonl", args=ARGS)
    while child.poll() is None:
        if asked or over() or load("cut.json", 0) != generation:
            child.kill()
            child.wait()
            os._exit(255)
        time.sleep(0.02)
    sys.exit(child.returncode)


def fake_feed():
    if os.path.exists(p("hold")):
        sys.exit(255)
    generation = load("cut.json", 0)
    note("feeds.jsonl", args=ARGS)
    with open(p("feeds.jsonl"), encoding="utf-8") as handle:
        connection = sum(1 for _ in handle)

    def read():
        for line in sys.stdin.buffer:
            note("feed-in.jsonl", connection=connection, line=line.decode("utf-8", "replace"))
        os._exit(0)

    threading.Thread(target=read, daemon=True).start()
    while not over() and load("cut.json", 0) == generation:
        for name in sorted(os.listdir(p("feed-out"))):
            if name.endswith(".new"):
                continue
            with open(p("feed-out", name), "rb") as handle:
                line = handle.read()
            os.replace(p("feed-out", name), p("feed-sent", name))
            sys.stdout.buffer.write(line.rstrip(b"\n") + b"\n")
            sys.stdout.buffer.flush()
        time.sleep(0.02)
    os._exit(255)


def fake_host(project, seen):
    """Acts a Windows host of the fleet: it keeps a root with a queue, gives each piece a result by the test's rules, and
    answers `say` and `log` with the real windows-fleet-host.py over that root."""
    settings = config()
    root = p("hosts", project)
    for folder in ("q", "run", "out"):
        os.makedirs(os.path.join(root, folder), exist_ok=True)

    def whole(path, text):
        with open(path + ".part", "w", encoding="utf-8") as handle:
            handle.write(text)
        os.replace(path + ".part", path)

    text = "\n".join(seen)
    if "FLEET-READY" in text:
        # With each key that the script itself gives, since the relay's mask reads the line on its way back.
        keys = re.findall(r"(\w+)=", re.search(r"\$say=\[ordered\]@\{([^}]*)\}", text).group(1))
        print("FLEET-READY " + json.dumps(dict(dict.fromkeys(keys, False), ok=True, why="", user="quokka", admin="False",
                                               encrypts="True", room=40), separators=(",", ":")))
        return 0
    if "FLEET-QUEUED" in text:
        rows = None
        for layer in seen:
            try:
                document = json.loads(layer)
            except ValueError:
                continue
            document = [document] if isinstance(document, dict) else document
            if isinstance(document, list) and document and all(isinstance(r, dict) and "entry" in r for r in document):
                rows = document
        if rows is None:
            print("The stand-in found no rows", file=sys.stderr)
            return 9
        there = [r for r in rows if any(os.path.exists(os.path.join(root, f, r["name"] + ".json"))
                                        for f in ("q", "run", "out"))]
        if there:
            print("FLEET-THERE %d" % len(there))
            return 1
        for row in rows:
            entry = json.loads(row["entry"])
            planned = None
            if entry["kind"] != "tree":
                tag = row["name"].rsplit("-r", 1)[0]
                planned = any(row["name"] in open(os.path.join(p("..", "spool", "runs", run), "plan.json")).read()
                              for run in os.listdir(p("..", "spool", "runs")) if row["name"].startswith(run + "-"))
            note("queued.jsonl", project=project, name=row["name"], entry=entry, planned=planned)
            words = " ".join([entry["kind"], entry.get("file", ""), *entry.get("args", [])]).strip()
            result = {"name": row["name"], "kind": entry["kind"], "exit": 0, "ended": "itself", "seconds": 1.0,
                      "passed": 3, "failed": 0, "skipped": 0, "summary": True, "lines": []}
            if entry["kind"] == "crates":
                result.update(passed=2, ignored=1, programs=[{"name": "tiny/tiny (lib)", "exit": 0, "passed": 2,
                                                              "failed": 0, "ignored": 1, "result": True}])
                if "shard" in entry:
                    index, count = entry["shard"]
                    result["inventory"] = ["tiny/part%d" % n for n in range(count)]
                    result["programs"][0].update(name=result["inventory"][index], seconds=1)
            if entry["kind"] == "tree":
                own = settings.get("own_hashes") and project
                result["cleared"] = settings.get("cleared") or []
                result.update(passed=0, summary=False, hashes={
                    "agentspace.exe": hashlib.sha256(b"agentspace").hexdigest().upper(),
                    "agentspace-keeper.exe": hashlib.sha256((own or "keeper").encode()).hexdigest().upper()})
            for part, change in settings.get("results", []):
                if part in words:
                    result.update(change)
                    break
            if result.get("queued_for_ever"):
                whole(os.path.join(root, "q", row["name"] + ".json"), row["entry"])
                continue
            if result.get("vanish"):
                continue
            for part, log in settings.get("logs", []):
                if part in words:
                    whole(os.path.join(root, "out", row["name"] + ".log"), log)
                    break
            else:
                whole(os.path.join(root, "out", row["name"] + ".log"), "\n".join(result["lines"]) + "\n")
            whole(os.path.join(root, "out", row["name"] + ".json"), json.dumps(result))
        print("FLEET-QUEUED %d" % len(rows))
        return 0
    for command in ("say", "log"):
        found = re.search(r"windows-fleet-host\.py[^\n]*\s%s\s+'([A-Za-z0-9._-]+)'" % command, text)
        if found:
            sys.stdout.flush()
            done = subprocess.run(["/usr/bin/python3", "-I", settings["host_program"], "--root", root, command,
                                   found.group(1)], stdin=subprocess.DEVNULL)
            return done.returncode
    print("The stand-in does not know this script", file=sys.stderr)
    return 9


def host(project):
    data = b"" if sys.stdin.isatty() else sys.stdin.buffer.read()
    text = data.decode("utf-8", "replace") + "\n" + " ".join(ARGS)
    seen, marker = [], None
    for layer in layers(text):
        seen.append(layer)
        found = re.search(r"STANDIN (\{[^\n]*\})", layer)
        if found and marker is None:
            try:
                marker = json.loads(found.group(1))
            except ValueError:
                pass
    if data.strip():
        with open(p("raw", "%05d-%s-%d.ps1" % (len(os.listdir(p("raw"))), project, os.getpid())), "wb") as handle:
            handle.write(data)
    number = len(os.listdir(p("sent")))
    with open(p("sent", "%05d-%s-%d" % (number, project, os.getpid())), "w", encoding="utf-8") as handle:
        handle.write("\n".join(seen))
    plan = dict(config().get("hosts", {}).get(project, {}))
    plan.update(marker or {})
    note("calls.jsonl", args=ARGS)
    note("host.jsonl", project=project, event="start", id=plan.get("id"), marked=marker is not None)
    if project in config().get("fail_set_up", []) and len(data) > 1000:
        print("STOP: planted")
        sys.exit(5)
    if config().get("fakehost") and marker is None:
        sys.exit(fake_host(project, seen))
    if plan.get("until"):
        wait_file(p(plan["until"]))
    pause(plan.get("sleep", 0))
    if "say_file" in plan:
        with open(p(plan["say_file"]), "rb") as handle:
            sys.stdout.buffer.write(handle.read())
    sys.stdout.write(plan.get("say", "" if marker else "ok\n"))
    sys.stderr.write(plan.get("err", ""))
    sys.stdout.flush()
    note("host.jsonl", project=project, event="end", id=plan.get("id"), marked=marker is not None)
    sys.exit(plan.get("exit", 0))


for index, argument in enumerate(ARGS):
    if argument == os.environ.get("STANDIN_REAL_NAME", "ec2-real"):
        note("calls.jsonl", args=ARGS)
        real_feed(" ".join(ARGS[index + 1:]))
    if argument == "ec2-fake":
        note("calls.jsonl", args=ARGS)
        fake_feed()
    named = re.fullmatch(r"(?:\w+@)?agentspace-tests-([0-9]{4}-win-[0-9]{2,3}-tests)\.agentspace-tests\.project\.agentspace", argument)
    if named:
        host(named[1])
    found = HOST.match(argument)
    if found:
        host(found.group(1))
note("calls.jsonl", args=ARGS)
sys.exit(255)
'''
)

AGENTSPACE = (
    COMMON
    + r"""
def value(flag):
    return ARGS[ARGS.index(flag) + 1] if flag in ARGS else None


def fail(what):
    note("calls.jsonl", args=ARGS, end=True)
    print("agentspace %s failed: made to fail by the test" % what, file=sys.stderr)
    sys.exit(1)


def lease(number, project, state, row=None):
    document = {"id": "a1b2c3d4-5678-4abc-8def-%012d" % number, "project": project, "state": state,
                "platform": "windows/amd64", "profile": "agent-windows", "size": "xl", "ttl_seconds": 28800,
                "created_at": "2026-01-01T00:00:00Z", "label": "windows-tests"}
    if row and row.get("host"):
        document.update(host=row["host"], platform=row["platform"])
    if row and row.get("nvme"):
        document.update(fast_scratch=True)
    if state == "ready":
        document.update(expires_at="2099-01-01T00:00:00Z",
                        ssh={"host_alias": "agentspace-%s-%08x" % (project, number), "user": "agent"})
    return document


def done(document):
    print(json.dumps(document))
    note("calls.jsonl", args=ARGS, end=True)
    sys.exit(0)


# What `lease create --help` says, by the CLI's age: a row for --for and one for --label, a row for --label alone, or neither.
HELP = {
    "for": "Usage: agentspace lease create --project <name>\n                               [--for <project>] [--label <text>]\n\n"
           "  --for <project>       The project the lease's host is for.\n  --label <text>        What the lease is for.\n"
           "  --ttl <duration>      How long.\n",
    "label": "Usage: agentspace lease create --project <name>\n                               [--label <text>]\n\n"
             "  --label <text>        What the lease is for.\n  --ttl <duration>      How long.\n",
    "old": "Usage: agentspace lease create --project <name>\n\n  --ttl <duration>      How long.\n",
}

HELP["host"] = HELP["for"] + "  --host <name>         The required hostname.\n"
settings = config()
if ARGS == ["lease", "create", "--help"]:
    # Not in calls.jsonl, whose lease creates are the leases that were asked for.
    note("helps.jsonl", args=ARGS)
    kind = settings.get("cli", "for")
    if kind == "fail":
        print("agentspace: made to fail by the test", file=sys.stderr)
        sys.exit(1)
    sys.stdout.write(HELP[kind])
    if settings.get("nvme"):
        print("  " + settings["nvme"] + "  Local NVMe")
    sys.exit(0)
if ARGS[:2] == ["project", "create"]:
    name = ARGS[2]
    info = os.fstat(0)
    pipe = stat.S_ISFIFO(info.st_mode)
    given = os.read(0, 100) if pipe else b""
    note("calls.jsonl", args=ARGS, start=True, stdin_is_empty_pipe=pipe and given == b"")
    if name in settings.get("fail_project", []):
        fail("project create")
    if name == "agentspace-tests":
        status = settings.get("github", "missing")
        if status != "stored":
            why = "is not stored" if status == "missing" else "cannot be used"
            print("agentspace project create: The GitHub token of agentspace-tests " + why + ". A lease works without it; "
                  "gh and git over https on the project's hosts wait for it. To store it, a person runs this "
                  "at a console: agentspace-operator github-token -Project agentspace-tests", file=sys.stderr)
        done({"name": name, "platforms": ["windows/amd64","linux/arm64"], "repository": value("--repository"),
              "github_token": "stored" if status == "stored" else "missing"})
    done({"name": name, "platforms": ["windows/amd64"], "repository": value("--repository"), "github_token": "missing"})
note("calls.jsonl", args=ARGS, start=True)
if ARGS[:2] == ["lease", "create"]:
    project = value("--project")
    if (settings.get("cli") == "host") != ("--host" in ARGS):
        fail("lease create host")
    if settings.get("hold_create"):
        wait_file(p(settings["hold_create"]))
    if project in config().get("fail_create", []):
        fail("lease create")
    pause(settings.get("create_sleep", 0))

    def make():
        leases = load("leases.json", [])
        number = len(leases) + 1
        state = "pending" if settings.get("pending_gets") else "ready"
        leases.append({"number": number, "project": project, "state": state, "gets": 0,
                       "host": value("--host"), "platform": value("--platform"),
                       "nvme": "--ephemeral-local-nvme" in ARGS or "--fast-scratch" in ARGS})
        save("leases.json", leases)
        return lease(number, project, state, leases[-1])

    done(locked(make))
if ARGS[:2] in (["lease", "get"], ["lease", "release"]):
    wanted = ARGS[2]

    def act():
        leases = load("leases.json", [])
        for one in leases:
            if lease(one["number"], one["project"], "ready")["id"] != wanted:
                continue
            if ARGS[1] == "release":
                if one["project"] in settings.get("fail_release", []):
                    return "failed"
                one["state"] = "released"
            elif one["state"] == "pending":
                one["gets"] += 1
                if one["gets"] >= settings.get("pending_gets", 1) or "--wait" in ARGS:
                    one["state"] = "ready"
            save("leases.json", leases)
            return lease(one["number"], one["project"], one["state"], one)
        return None

    document = locked(act)
    if document in (None, "failed"):
        fail("lease " + ARGS[1])
    done(document)
if ARGS[:2] == ["lease", "list"]:
    project, states = value("--project"), value("--state") or "ready,pending"
    leases = locked(lambda: load("leases.json", []))
    done({"leases": [lease(one["number"], one["project"], one["state"], one) for one in leases
                     if project in (None, one["project"]) and (not states or one["state"] in states.split(","))]})
fail("that")
"""
)

OPERATOR = (
    COMMON
    + r"""
settings = config()
host = ARGS[ARGS.index("-Host") + 1] if "-Host" in ARGS else None
open_leases = [one for one in load("leases.json", []) if one["project"] == host and one["state"] != "released"]
note("calls.jsonl", args=ARGS, start=True, open_leases=len(open_leases))
pause(settings.get("retire_sleep", 0))
note("calls.jsonl", args=ARGS, end=True)
if host in settings.get("fail_retire", []):
    print("retire failed: made to fail by the test", file=sys.stderr)
    sys.exit(1)
print("Retired")
"""
)


def test_base():
    base = os.environ.get("TMPDIR", "")
    if not base or os.path.realpath(base).startswith("/tmp"):
        base = os.path.join(REPO, "target", "windows-fleet-test")
    os.makedirs(base, exist_ok=True)
    return os.path.realpath(base)


def b64(text):
    return base64.b64encode(text.encode()).decode()


def marker(**plan):
    return "# STANDIN %s\nWrite-Output 'from the script'\n" % json.dumps(plan)


def project(number):
    return "v%s-win-%02d" % (CARD, number)


def ssh_name(number):
    return "host-001.%s.project.agentspace" % project(number)


class LinuxRuns(unittest.TestCase):
    """Run the actual remote command against a second local clone. The tools it can start are a closed list."""

    def setUp(self):
        from pathlib import Path

        self.root = Path(tempfile.mkdtemp(dir=test_base()))
        self.addCleanup(shutil.rmtree, self.root)
        self.source = self.root / "source"
        self.bin = self.root / "bin"
        self.source.mkdir()
        self.bin.mkdir()
        self.env = {
            "PATH": str(self.bin),
            "HOME": str(self.root),
            "USERPROFILE": str(self.root),
            "AWS_CONFIG_FILE": str(self.root / "nothing"),
            "GIT_ALLOW_PROTOCOL": "file",
            "TMPDIR": str(self.root),
        }
        for tool in ("python3", "bash", "tar", "mkdir", "mktemp", "grep", "rm", "tail", "git", "flock"):
            (self.bin / tool).symlink_to("/usr/bin/" + tool)
        self.stub("mountpoint", '[[ $1 == -q && $2 == "$HOME" ]]')
        self.stub("agentspace-touch", '[[ $1 == -- ]] && shift && exec "$@"')
        self.stub("uv", '[[ $1 == run ]] && shift && exec python3 "$@"')
        self.stub(
            "agentspace",
            r"""
[[ $# == 3 && $1 == ssh && $2 == second-host ]] || exit 99
[[ $3 == *root=/data/fast-scratch* ]] || exit 98
export PYTHON_CPU_COUNT=3
exec bash -c "${3//\/data\/fast-scratch/$HOME}"
""",
        )
        self.git("init", "-q")
        self.git("config", "user.name", "Test")
        self.git("config", "user.email", "Test")
        self.git("commit", "-q", "--allow-empty", "-m", "Base")
        self.git("clone", "-q", ".", str(self.root / "agentspace"))
        scripts = self.source / "scripts"
        (scripts / "live").mkdir(parents=True)
        (self.source / "Cargo.toml").touch()
        (scripts / "heavy-gate.sh").write_text(
            "set -eu\n[[ $1 == --out && $3 == --name && $5 == --slots && $6 == 2 && $7 == -- ]]\n"
            'file=$2/$4.out\nshift 7\n"$@" >"$file"\n'
        )
        shutil.copy(os.path.join(LIVE, "windows-fleet-run.py"), scripts / "live")
        (scripts / "live" / "windows-fleet-host.py").write_text(
            "import sys, pathlib\n"
            "args = sys.argv[1:]\n"
            'assert args[0] == "crates" and pathlib.Path(args[2], "Cargo.toml").exists()\n'
            'if args[args.index("--most")+1:] == ["3"]:\n'
            '    print("TOTAL 2 programs in 4 s: 3 passed, 0 failed, 0 ignored; not clean: 0")\n'
            'elif args[args.index("--most")+1:] == ["7", "-p", "abc; exit 10"]:\n'
            '    print("TOTAL 1 programs in 4 s: 1 passed, 0 failed, 0 ignored; not clean: 0")\n'
        )
        (self.source / "check.py").write_text(
            "import os, pathlib\n"
            'assert pathlib.Path(".git").exists() and os.environ["PATH"].startswith(os.environ["HOME"] + "/bin:")\n'
            'print("27 passed, 0 failed, 0 could not run, 0 not run, in 4 seconds")\n'
        )
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "The commit to test")
        self.at = self.git("rev-parse", "HEAD")
        (self.source / "check.py").write_text("raise SystemExit(10)\n")
        (scripts / "live" / "windows-fleet-run.py").write_text("raise SystemExit(10)\n")
        self.git("commit", "-qa", "-m", "A later commit")

    def git(self, *words):
        return subprocess.run(
            ["git", *words], cwd=self.source, env=self.env, check=True, capture_output=True, text=True
        ).stdout.strip()

    def stub(self, name, script):
        path = self.bin / name
        path.write_text("#!/usr/bin/bash\n" + script)
        path.chmod(0o700)

    def linux(self, name, *more):
        command = [
            PYTHON,
            "-I",
            os.path.join(LIVE, "windows-fleet-run.py"),
            "--repo",
            str(self.source),
            "here",
            "--host",
            "second-host",
            "--at",
            self.at,
            "--out",
            str(self.root / "out"),
            "--name",
            name,
            *more,
        ]
        return subprocess.run(command, env=self.env, capture_output=True, text=True, check=False, timeout=30)

    def test_here_sizes_on_the_second_host_and_passes_overrides_literally(self):
        automatic = self.linux("1000-wide")
        self.assertEqual(automatic.returncode, 0)
        self.assertIn("3 passed", automatic.stdout)
        override = self.linux("123-small", "--most", "7", "-p", "abc; exit 10")
        self.assertEqual(override.returncode, 0)
        self.assertIn("1 passed", override.stdout)
        self.assertFalse(list(self.root.glob("run.*")))

    def test_check_needs_a_pushed_commit_and_keeps_its_result(self):
        checked = self.linux("1001-check", "--check")
        self.assertEqual(checked.returncode, 0)
        self.assertIn("27 passed", checked.stdout)
        self.assertEqual(self.linux("1001-check", "--check").returncode, 2)
        self.assertTrue((self.root / "out/1001-check.remote").read_text() == checked.stdout)
        self.at = self.git("commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "Unpushed")
        self.assertNotEqual(self.linux("1002-unpushed", "--check").returncode, 0)

    def test_untrusted_output_and_missing_summary_never_pass(self):
        self.stub("agentspace", "echo private-text; echo private-text >&2")
        missing = self.linux("1003-empty")
        self.assertNotEqual(missing.returncode, 0)
        self.assertNotIn("private-text", missing.stdout + missing.stderr)
        self.stub("agentspace", "echo private-text >&2; exit 75")
        lost = self.linux("1004-lost")
        self.assertEqual(lost.returncode, 75)
        self.assertNotIn("private-text", lost.stdout + lost.stderr)
        self.assertIn("may have run", lost.stdout)
        self.assertEqual(self.linux("1005-zero", "--most", "0").returncode, 2)
        self.assertEqual(self.linux("1006-check", "--check", "-p", "abc").returncode, 2)
        self.assertEqual(self.linux("10000-many").returncode, 2)


class Lab(unittest.TestCase):
    maxDiff = 4000

    def setUp(self):
        self.lab = tempfile.mkdtemp(prefix="fleet-", dir=test_base())
        self.addCleanup(shutil.rmtree, self.lab, True)
        self.stand, self.home, self.spool = self.path("stand"), self.path("home"), self.path("spool")
        for folder in (
            self.home,
            self.path("tmp"),
            self.path("bin"),
            self.path("tools"),
            self.stand,
            self.path("stand/feed-out"),
            self.path("stand/feed-sent"),
            self.path("stand/sent"),
            self.path("stand/raw"),
        ):
            os.makedirs(folder, exist_ok=True)
        for name in STUBS:
            self.program("bin/" + name, STUB)
        self.ssh = self.program("stand/ssh", SSH)
        self.agentspace = self.program("stand/agentspace", AGENTSPACE)
        self.operator = self.program("stand/agentspace-operator", OPERATOR)
        for name in ("git",):
            os.symlink("/usr/bin/" + name, self.path("tools/" + name))
        self.settings = {"feed_path": self.path("tools") + ":/usr/bin:/bin"}
        self.configure()
        self.processes = []
        self.sequence = 0
        self.addCleanup(self.finish)

    # Files.

    def path(self, relative):
        return os.path.join(self.lab, relative)

    def write(self, relative, text):
        path = self.path(relative)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        return path

    def read(self, path):
        with open(path if os.path.isabs(path) else self.path(path), encoding="utf-8", errors="replace") as handle:
            return handle.read()

    def program(self, relative, text):
        path = self.write(relative, text)
        os.chmod(path, 0o700)
        return path

    def configure(self, **settings):
        self.settings.update(settings)
        self.write("stand/config.json.new", json.dumps(self.settings))
        os.replace(self.path("stand/config.json.new"), self.path("stand/config.json"))

    def flag(self, name):
        self.write("stand/" + name, "")

    def lines(self, name):
        try:
            text = self.read("stand/" + name)
        except FileNotFoundError:
            return []
        return [json.loads(line) for line in text.split("\n") if line.endswith("}")]

    def calls(self, program=None):
        """One record for each start of a stand-in."""
        records = [one for one in self.lines("calls.jsonl") if not one.get("end")]
        return [one for one in records if program is None or one["program"] == program]

    def sent(self, number=None):
        """What each ssh to a host carried, with every base64 layer opened, in the order of the calls."""
        names = sorted(os.listdir(self.path("stand/sent")))
        if number is not None:
            names = [name for name in names if "-%s-" % project(number) in name]
        return [self.read("stand/sent/" + name) for name in names]

    # Processes.

    def env(self, **more):
        env = {
            "PATH": self.path("bin"),
            "HOME": self.home,
            "USERPROFILE": self.home,
            "TMPDIR": self.path("tmp"),
            "TEMP": self.path("tmp"),
            "TMP": self.path("tmp"),
            "LANG": "C.UTF-8",
            "STANDIN": self.stand,
            "WINDOWS_FLEET_SPOOL": self.spool,
            "WINDOWS_FLEET_SSH": self.ssh,
            "WINDOWS_FLEET_AGENTSPACE": self.agentspace,
            "WINDOWS_FLEET_OPERATOR": self.operator,
            "WINDOWS_FLEET_PAUSE": "0.05",
        }
        env.update(more)
        return env

    def start(
        self, argv, env=None, stdin: int | IO[bytes] = subprocess.DEVNULL, tag=None
    ) -> Any:  # Any: with its `tag`
        """A program that runs beside the test. Its output goes to files."""
        self.sequence += 1
        tag = tag or "p%d" % self.sequence
        with open(self.path(tag + ".out"), "wb") as out, open(self.path(tag + ".err"), "wb") as err:
            process: Any = subprocess.Popen(
                argv, env=env or self.env(), stdin=stdin, stdout=out, stderr=err, cwd=self.lab
            )  # Any: with its `tag`
        process.tag = tag
        self.processes.append(process)
        return process

    def output(self, process):
        return self.read(process.tag + ".out") + self.read(process.tag + ".err")

    def ended(self, process, seconds=60):
        try:
            code = process.wait(seconds)
        except subprocess.TimeoutExpired:
            self.fail("A program did not end in %d seconds. It said:\n%s" % (seconds, self.output(process)[-3000:]))
        return code, self.output(process)

    def run_program(self, argv, env=None, text=None, seconds=60):
        self.sequence += 1
        source: int | IO[bytes] = subprocess.DEVNULL
        if text is not None:
            source = open(self.write("in%d" % self.sequence, text), "rb")
        try:
            process = self.start(argv, env=env, stdin=source)
        finally:
            if text is not None:
                source.close()  # pyright: ignore[reportAttributeAccessIssue]  # With a text, it is a file
        return self.ended(process, seconds)

    def finish(self):
        self.flag("stop")
        for process in self.processes:
            if process.poll() is None:
                process.send_signal(signal.SIGINT)
                try:
                    process.wait(5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(5)
            for pipe in (process.stdin, process.stdout):
                if pipe:
                    pipe.close()
        with open(self.path("stand/alive.lock"), "a") as lock:

            def alone():
                try:
                    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    return True
                except BlockingIOError:
                    return False

            self.until(alone, "no stand-in to be left running", 15)

    def until(self, condition, what, seconds=30, every=0.02):
        end = time.monotonic() + seconds
        while True:
            found = condition()
            if found:
                return found
            if time.monotonic() > end:
                said = "".join(
                    "\n--- %s ---\n%s" % (one.tag, self.output(one)[-1500:])
                    for one in self.processes
                    if hasattr(one, "tag") and os.path.exists(self.path(one.tag + ".out"))
                )
                self.fail("Waited %d seconds for %s.%s" % (seconds, what, said))
            time.sleep(every)

    def plant(self, program, old, new, count=1):
        """A copy of the programs with `old` replaced in one of them, to show that a check can fail."""
        folder = self.path("planted")
        if not os.path.isdir(folder):
            os.makedirs(folder)
            for name in os.listdir(LIVE):
                if name.startswith("windows-fleet"):
                    shutil.copy(os.path.join(LIVE, name), folder)
        text = self.read(os.path.join(folder, program))
        self.assertEqual(text.count(old), count, "The text to plant over is not in %s as expected" % program)
        with open(os.path.join(folder, program), "w", encoding="utf-8") as handle:
            handle.write(text.replace(old, new))
        return folder

    # The laptop's program.

    def fleet(self, hosts, name="fleet.json", card=CARD, made=None):
        """hosts: a number to a state, or to a whole entry."""
        entries = {}
        for number, entry in hosts.items():
            if isinstance(entry, str):
                entry = {"project": project(number), "made": made, "state": entry}
            entries[str(number)] = entry
        return self.write(name, json.dumps({"card": card, "hosts": entries}))

    def laptop_argv(self, *args):
        return [PYTHON, os.path.join(LIVE, "windows-fleet.py"), *args]

    def laptop(self, *args, seconds=60, **env):
        return self.run_program(self.laptop_argv(*args), env=self.env(**env), seconds=seconds)

    def leases(self, *entries):
        """(project number, state) pairs that the stand-in holds already."""
        self.write(
            "stand/leases.json",
            json.dumps(
                [
                    {"number": index + 1, "project": project(number), "state": state, "gets": 0}
                    for index, (number, state) in enumerate(entries)
                ]
            ),
        )

    def lease_states(self):
        return [(one["project"], one["state"]) for one in json.loads(self.read("stand/leases.json"))]

    def agentspace_calls(self, verb, sub):
        return [one for one in self.calls("agentspace") if one["args"][:2] == [verb, sub]]

    def assert_named_as_failed(self, said, number):
        plain = re.sub(r"\d{1,2}:\d\d[ap]m", "", said)
        self.assertRegex(plain, r"(?im)^(?=.*fail)(?=.*(\b|win-)%d\b).*$" % number, "The host that failed is not named")

    def assert_only_allowed_programs(self, operator=False):
        started = sorted({one["program"] for one in self.calls()})
        allowed = {"ssh", "agentspace"} | ({"agentspace-operator"} if operator else set())
        self.assertEqual(
            [name for name in started if name not in allowed],
            [],
            "The laptop program started a program that it MUST NOT start",
        )

    # The relay.

    def relay(self, fleet, feed=FEED_FAKE, **env):
        args = ["relay", "--fleet", fleet, "--from", feed]
        if feed == FEED_REAL:
            args += [
                "--feed-command",
                "%s -I %s --spool %s feed" % (PYTHON, os.path.join(LIVE, "windows-fleet-run.py"), self.spool),
            ]
        planted = {"USERNAME": "PlantedUserName", "COMPUTERNAME": "PLANTEDBOX7"}
        planted.update(env)
        return self.start(self.laptop_argv(*args), env=self.env(**planted))

    def give(self, job):
        self.sequence += 1
        line = job if isinstance(job, str) else json.dumps(job)
        self.write("stand/feed-out/%06d.json.new" % self.sequence, line)
        os.replace(
            self.path("stand/feed-out/%06d.json.new" % self.sequence),
            self.path("stand/feed-out/%06d.json" % self.sequence),
        )

    def job(self, ident, number, lane="a", timeout=60, text=None, **plan):
        plan.setdefault("id", ident)
        self.give(
            {
                "id": ident,
                "host": self.host_value(number),
                "lane": lane,
                "timeout": timeout,
                "script": b64(text if text is not None else marker(**plan)),
            }
        )

    @staticmethod
    def host_value(number):
        return str(number)

    def said(self):
        """Every line that the relay sent to the feed, parsed."""
        found = []
        for record in self.lines("feed-in.jsonl"):
            try:
                found.append(dict(json.loads(record["line"]), connection=record["connection"]))
            except ValueError:
                found.append({"unparsed": record["line"], "connection": record["connection"]})
        return found

    def results(self, ident):
        return [one for one in self.said() if one.get("id") == ident]

    def result(self, ident, seconds=30):
        one = self.until(lambda: self.results(ident), "the result of job " + ident, seconds)[0]
        one["text"] = base64.b64decode(one.get("out", "")).decode("utf-8", "replace")
        return one

    def host_events(self, ident=None, event="start"):
        return [
            one for one in self.lines("host.jsonl") if one["event"] == event and (ident is None or one["id"] == ident)
        ]


class LaptopRefusals(Lab):
    """Every refusal of the laptop's program is exit 2 with nothing started, beside its sound case."""

    def refused(self, *args):
        before = len(self.calls())
        code, said = self.laptop(*args)
        self.assertEqual(code, 2, "%s was not refused:\n%s" % (args[0], said))
        self.assertEqual(len(self.calls()), before, "%s was refused, but a program was started" % args[0])
        return said

    def test_refusal_a_host_outside_the_fleet_file(self):
        fleet = self.fleet({11: "set up"})
        for command in ("sleep", "wake", "setup"):
            self.refused(command, "--fleet", fleet, "--hosts", "99")
            self.refused(command, "--fleet", fleet, "--hosts", "11,99")
        self.refused("retire", "--fleet", fleet, "--hosts", "11-12", "--confirm", CARD)
        code, said = self.laptop("sleep", "--fleet", fleet, "--hosts", "11")
        self.assertEqual(code, 0, said)
        self.assertTrue(self.agentspace_calls("lease", "list"), "The sound case started nothing")

    def test_refusal_a_fleet_file_that_names_a_project_outside_the_fleet(self):
        good = {"project": project(11), "made": None, "state": "set up"}
        for bad in ("itinerarywatch", "v0623-win-12", "v623-win-11", "xpired", "v0623-win-11 ", "V0623-WIN-11"):
            fleet = self.fleet({11: dict(good, project=bad)})
            self.refused("sleep", "--fleet", fleet, "--hosts", "11")
            self.refused("status", "--fleet", fleet)
            self.refused("retire", "--fleet", fleet, "--hosts", "11", "--confirm", CARD)
        # A wrong name anywhere in the file refuses the whole file, also for a host that is not asked for.
        fleet = self.fleet({11: "set up", 12: {"project": "itinerarywatch", "made": None, "state": "set up"}})
        self.refused("wake", "--fleet", fleet, "--hosts", "11")
        self.refused("make", "--fleet", fleet, "--card", CARD, "--hosts", "11", "--license-accepted")
        self.refused("relay", "--fleet", fleet, "--from", FEED_FAKE)
        code, said = self.laptop("sleep", "--fleet", self.fleet({11: "set up", 12: "set up"}), "--hosts", "11")
        self.assertEqual(code, 0, said)
        self.assertTrue(self.calls(), "The sound case started nothing")

    def test_refusal_a_cut_off_fleet_file(self):
        fleet = self.fleet({11: "set up", 12: "set up"})
        whole = self.read(fleet)
        for part in (whole[: len(whole) // 2], whole[:-1], ""):
            self.write("fleet.json", part)
            self.refused("sleep", "--fleet", fleet, "--hosts", "11")
            self.refused("status", "--fleet", fleet)
            self.refused("make", "--fleet", fleet, "--card", CARD, "--hosts", "13", "--license-accepted")
            self.assertEqual(self.read(fleet), part, "A file that was refused was written over")
        self.write("fleet.json", whole)
        code, said = self.laptop("status", "--fleet", fleet)
        self.assertEqual(code, 0, said)

    def test_refusal_make_without_license_accepted(self):
        fleet = self.path("fleet.json")
        self.refused("make", "--fleet", fleet, "--card", CARD, "--hosts", "11")
        self.assertFalse(os.path.exists(fleet), "A refused make wrote the fleet file")
        code, said = self.laptop("make", "--fleet", fleet, "--card", CARD, "--hosts", "11", "--license-accepted")
        self.assertEqual(code, 0, said)
        self.assertEqual(len(self.agentspace_calls("lease", "create")), 1)

    def test_refusal_retire_with_the_wrong_card(self):
        fleet = self.fleet({11: "set up"})
        self.refused("retire", "--fleet", fleet, "--hosts", "11", "--confirm", "0624")
        self.refused("retire", "--fleet", fleet, "--hosts", "11", "--confirm", "623")
        self.refused("retire", "--fleet", fleet, "--hosts", "11")
        code, said = self.laptop("retire", "--fleet", fleet, "--hosts", "11", "--confirm", CARD)
        self.assertEqual(code, 0, said)
        self.assertEqual(len(self.calls("agentspace-operator")), 1)

    def test_refusal_a_retired_host(self):
        fleet = self.fleet({11: "set up", 12: "retired"})
        for command in ("sleep", "wake", "setup"):
            self.refused(command, "--fleet", fleet, "--hosts", "12")
            self.refused(command, "--fleet", fleet, "--hosts", "11-12")
        self.refused("retire", "--fleet", fleet, "--hosts", "12", "--confirm", CARD)
        code, said = self.laptop("sleep", "--fleet", fleet, "--hosts", "11")
        self.assertEqual(code, 0, said)


class Laptop(Lab):
    def retire_three(self):
        fleet = self.fleet({11: "set up", 12: "set up", 13: "set up"})
        self.leases((11, "ready"), (12, "ready"), (13, "ready"))
        self.configure(retire_sleep=0.6, fail_retire=[project(12)])
        code, said = self.laptop("retire", "--fleet", fleet, "--hosts", "11-13", "--confirm", CARD)
        return fleet, code, said

    def test_retire_never_two_at_a_time_and_goes_on_after_one_fails(self):
        fleet, code, said = self.retire_three()
        self.assertEqual(code, 1, said)
        records = [one for one in self.lines("calls.jsonl") if one["program"] == "agentspace-operator"]
        starts = [one for one in records if one.get("start")]
        ends = [one for one in records if one.get("end")]
        self.assertEqual(
            [one["args"] for one in starts],
            [
                ["retire", "-Host", project(n), "-Platform", "windows/amd64", "-Confirm", project(n) + ".windows-amd64"]
                for n in (11, 12, 13)
            ],
        )
        self.assertEqual(len(ends), 3)
        self.assertEqual(retires_at_once(records), 1, "Two retires ran at the same time")
        self.assertEqual([one["open_leases"] for one in starts], [0, 0, 0], "A host was retired before its release")
        self.assert_named_as_failed(said, 12)
        states = {number: entry["state"] for number, entry in json.loads(self.read(fleet))["hosts"].items()}
        self.assertEqual((states["11"], states["13"]), ("retired", "retired"))
        self.assertNotEqual(states["12"], "retired", "A retire that failed was saved as retired")
        self.assert_only_allowed_programs(operator=True)

    def test_make_runs_in_waves_of_the_size_asked_and_saves_its_state_on_the_way(self):
        fleet = self.path("fleet.json")
        self.configure(hold_create="go")
        process = self.start(
            self.laptop_argv(
                "make", "--fleet", fleet, "--card", CARD, "--hosts", "11-13", "--wave", "2", "--license-accepted"
            )
        )
        creates = lambda: self.agentspace_calls("lease", "create")
        self.until(lambda: len(creates()) >= 2, "the two leases of the first wave", 30)
        saved = json.loads(self.read(fleet))["hosts"]
        self.assertTrue({"11", "12"} <= set(saved), "The fleet file does not name the hosts that are being made")
        self.assertNotIn("set up", [entry["state"] for entry in saved.values()])
        end = time.monotonic() + 2.5
        while time.monotonic() < end:
            self.assertEqual(len(creates()), 2, "A third host was started beside a wave of 2")
            time.sleep(0.1)
        self.flag("go")
        code, said = self.ended(process, 60)
        self.assertEqual(code, 0, said)
        self.assertEqual(len(self.agentspace_calls("project", "create")), 3)
        hosts = json.loads(self.read(fleet))["hosts"]
        self.assertEqual(
            {number: entry["state"] for number, entry in hosts.items()},
            {"11": "set up", "12": "set up", "13": "set up"},
        )
        for entry in hosts.values():
            self.assertIsNotNone(datetime.datetime.fromisoformat(entry["made"]).tzinfo, "made has no time zone")
        self.assert_only_allowed_programs()

    def test_make_starts_the_hosts_of_a_wave_5_seconds_apart(self):
        # With the pause the laptop has in real use. The tests' short pause MAY shorten the gap.
        fleet = self.path("fleet.json")
        code, said = self.laptop(
            "make", "--fleet", fleet, "--card", CARD, "--hosts", "11-12", "--license-accepted", WINDOWS_FLEET_PAUSE="15"
        )
        self.assertEqual(code, 0, said)
        first, second = [one["t"] for one in self.agentspace_calls("project", "create")]
        self.assertGreaterEqual(second - first, 4.5, "Two hosts of a wave did not start 5 s apart")

    def test_plant_retires_side_by_side_are_caught(self):
        programs = self.plant(
            "windows-fleet.py", "lambda n: retire(fleet, n), at_once=1)", "lambda n: retire(fleet, n))"
        )
        fleet = self.fleet({11: "set up", 12: "set up", 13: "set up"})
        self.configure(retire_sleep=1.0)
        code, said = self.run_program(
            [
                PYTHON,
                os.path.join(programs, "windows-fleet.py"),
                "retire",
                "--fleet",
                fleet,
                "--hosts",
                "11-13",
                "--confirm",
                CARD,
            ]
        )
        self.assertEqual(code, 0, said)
        self.assertGreater(
            retires_at_once(self.lines("calls.jsonl")),
            1,
            "The check of one retire at a time passes on a program that runs them side by side",
        )

    def test_make_run_again_touches_only_hosts_that_are_not_set_up(self):
        fleet = self.fleet({13: "set up"})
        self.configure(fail_create=[project(12)], pending_gets=2)
        args = ("make", "--fleet", fleet, "--card", CARD, "--hosts", "11-13", "--license-accepted")
        code, said = self.laptop(*args)
        self.assertEqual(code, 1, said)
        self.assert_named_as_failed(said, 12)
        hosts = json.loads(self.read(fleet))["hosts"]
        self.assertEqual(hosts["11"]["state"], "set up")
        self.assertNotEqual(hosts["12"]["state"], "set up")
        self.assertNotIn(
            project(13), json.dumps([one["args"] for one in self.calls()]), "A host that is set up was touched"
        )
        self.check_make_calls_of(11)
        first = len(self.calls())
        self.configure(fail_create=[])
        code, said = self.laptop(*args)
        self.assertEqual(code, 0, said)
        again = json.dumps([one["args"] for one in self.calls()[first:]])
        self.assertIn(project(12), again)
        self.assertNotIn(project(11), again, "The second run touched a host that was set up")
        self.assertNotIn(project(13), again, "The second run touched a host that was set up")
        self.assertEqual(json.loads(self.read(fleet))["hosts"]["12"]["state"], "set up")
        self.assert_only_allowed_programs()

    def check_make_calls_of(self, number):
        name = project(number)
        create = [one for one in self.agentspace_calls("project", "create") if one["args"][2] == name]
        self.assertEqual(len(create), 1)
        self.assertEqual(
            pairs(create[0]["args"][3:]),
            {("--platform", "windows/amd64"), ("--repository", "SixbucksSolutions/" + name)},
        )
        self.assertTrue(create[0]["stdin_is_empty_pipe"], "project create did not get an empty pipe as stdin")
        lease = [one for one in self.agentspace_calls("lease", "create") if name in one["args"]]
        self.assertEqual(len(lease), 1)
        self.assertEqual(
            pairs(lease[0]["args"][2:]),
            {
                ("--project", name),
                ("--platform", "windows/amd64"),
                ("--size", "xl"),
                ("--ttl", "8h"),
                ("--for", "agentspace"),
                ("--label", name[1:]),
                ("--wait", None),
            },
        )
        self.assertTrue(self.agentspace_calls("lease", "get"), "A pending lease was not asked for again")
        sent = self.sent(number)
        first = {}
        for script in ("windows-fleet-tools.ps1", "windows-fleet-user.ps1"):
            line = longest_line(self.read(os.path.join(LIVE, script)))
            found = [index for index, text in enumerate(sent) if line in text]
            self.assertTrue(found, script + " was not piped to the host")
            first[script] = found[0]
        self.assertLess(first["windows-fleet-tools.ps1"], first["windows-fleet-user.ps1"])
        self.assertIn((name, "released"), self.lease_states(), "The host was left awake without --awake")

    def test_make_says_that_a_host_whose_set_up_failed_is_still_awake(self):
        fleet = self.path("fleet.json")
        self.configure(fail_set_up=[project(12)])
        code, said = self.laptop("make", "--fleet", fleet, "--card", CARD, "--hosts", "11-12", "--license-accepted")
        self.assertEqual(code, 1, said)
        self.assertRegex(said, r"12: FAILED\. .*STOP: planted.* It is still awake")
        self.assertNotRegex(said, r"11: .*still awake")
        self.assertIn((project(12), "ready"), self.lease_states())
        self.assertIn((project(11), "released"), self.lease_states())

    def test_make_with_awake_leaves_the_lease_and_passes_the_ttl(self):
        fleet = self.path("fleet.json")
        code, said = self.laptop(
            "make", "--fleet", fleet, "--card", CARD, "--hosts", "11", "--ttl", "2h", "--awake", "--license-accepted"
        )
        self.assertEqual(code, 0, said)
        self.assertIn(("--ttl", "2h"), pairs(self.agentspace_calls("lease", "create")[0]["args"][2:]))
        self.assertEqual(self.agentspace_calls("lease", "release"), [])
        self.assertEqual(self.lease_states(), [(project(11), "ready")])

    def test_only_ssh_agentspace_and_in_retire_the_operator_are_started(self):
        fleet = self.path("fleet.json")
        steps = [
            ("adopt", "--card", CARD, "--hosts", "11-12"),
            ("status",),
            ("setup", "--hosts", "11"),
            ("wake", "--hosts", "11-12"),
            ("sleep", "--hosts", "11-12"),
        ]
        for step in steps:
            code, said = self.laptop(step[0], "--fleet", fleet, *step[1:])
            self.assertEqual(code, 0, said)
            self.assert_only_allowed_programs()
        code, said = self.laptop("retire", "--fleet", fleet, "--hosts", "11", "--confirm", CARD)
        self.assertEqual(code, 0, said)
        self.assert_only_allowed_programs(operator=True)
        self.assertEqual(len(self.calls("agentspace-operator")), 1)

    def test_adopt_names_hosts_as_set_up_and_starts_nothing(self):
        fleet = self.path("fleet.json")
        code, said = self.laptop("adopt", "--fleet", fleet, "--card", CARD, "--hosts", "11-12,20")
        self.assertEqual(code, 0, said)
        self.assertEqual(
            json.loads(self.read(fleet)),
            {
                "card": CARD,
                "hosts": {str(n): {"project": project(n), "made": None, "state": "set up"} for n in (11, 12, 20)},
            },
        )
        self.assertEqual(self.calls(), [])

    def test_nvme_follows_only_the_chosen_host_across_an_upgrade(self):
        fleet = self.path("fleet.json")
        self.configure(cli="host", nvme="--fast-scratch", pending_gets=1)
        code, said = self.laptop(
            "make", "--fleet", fleet, "--card", CARD, "--hosts", "11-12", "--nvme-hosts", "12", "--license-accepted"
        )
        self.assertEqual(code, 0, said)
        self.configure(nvme="--ephemeral-local-nvme")
        code, said = self.laptop("wake", "--fleet", fleet, "--hosts", "11-12")
        self.assertEqual(code, 0, said)
        creates = [row["args"] for row in self.agentspace_calls("lease", "create")]
        self.assertEqual(len(creates), 4)
        options = ("--fast-scratch", "--ephemeral-local-nvme")
        for number, expected in ((11, []), (12, list(options))):
            flags = [a for args in creates if f"{CARD}-win-{number}-tests" in args for a in args if a in options]
            self.assertEqual(flags, expected)

    def test_adopt_remembers_nvme_on_wake(self):
        fleet = self.path("fleet.json")
        self.configure(cli="host", nvme="--fast-scratch")
        code, said = self.laptop("adopt", "--fleet", fleet, "--card", CARD, "--hosts", "11-12", "--nvme-hosts", "12")
        self.assertEqual(code, 0, said)
        self.assertEqual(self.laptop("wake", "--fleet", fleet, "--hosts", "11-12")[0], 0)
        options = [row["args"] for row in self.agentspace_calls("lease", "create")]
        self.assertEqual(sum("--fast-scratch" in row for row in options), 1)

    def test_nvme_must_name_a_host_in_the_request(self):
        code, said = self.laptop(
            "adopt", "--fleet", self.path("fleet.json"), "--card", CARD, "--hosts", "11", "--nvme-hosts", "12"
        )
        self.assertEqual(code, 2, said)
        self.assertEqual(self.calls(), [])

    def test_sleep_releases_every_lease_that_is_not_released(self):
        fleet = self.fleet({11: "set up", 12: "set up"})
        self.leases(
            (11, "released"), (11, "ready"), (11, "pending"), (11, "expired"), (11, "unsatisfiable"), (12, "ready")
        )
        code, said = self.laptop("sleep", "--fleet", fleet, "--hosts", "11")
        self.assertEqual(code, 0, said)
        self.assertEqual([state for name, state in self.lease_states() if name == project(11)], ["released"] * 5)
        self.assertEqual(len(self.agentspace_calls("lease", "release")), 4)
        self.assertIn((project(12), "ready"), self.lease_states(), "A host that was not asked for was put to sleep")

    def test_a_result_line_has_the_time_that_the_work_ended(self):
        # The program runs with a clock whose minute is the number of agentspace commands that have ended.
        fleet = self.fleet({11: "set up"})
        self.leases((11, "ready"))
        clock = (
            "import json, runpy, sys, time\n"
            "def now(form, *_):\n"
            "    with open(%r) as calls: return '01:%%02dPM' %% sum(bool(json.loads(x).get('end')) for x in calls)\n"
            "time.strftime = now\n"
            "sys.argv = sys.argv[1:]\n"
            "runpy.run_path(sys.argv[0], run_name='__main__')\n" % self.path("stand/calls.jsonl")
        )
        self.write("clock.py", clock)
        self.write("stand/calls.jsonl", "")
        argv = self.laptop_argv("sleep", "--fleet", fleet, "--hosts", "11")
        code, said = self.run_program([PYTHON, self.path("clock.py"), *argv[1:]])
        self.assertEqual(code, 0, said)
        self.assertRegex(said, "(?m)^1:02pm 11: Its leases are released", "The line has a time before its work's end")

    def test_wake_leases_at_once_only_the_hosts_with_no_ready_lease(self):
        fleet = self.fleet({11: "set up", 12: "set up", 13: "set up"})
        self.leases((11, "ready"), (12, "released"))
        self.configure(hold_create="go")
        process = self.start(self.laptop_argv("wake", "--fleet", fleet, "--hosts", "11-13"))
        self.until(
            lambda: len(self.agentspace_calls("lease", "create")) >= 2, "both new leases to be asked for at once", 20
        )
        self.flag("go")
        code, said = self.ended(process)
        self.assertEqual(code, 0, said)
        asked = sorted(dict(pairs(one["args"][2:]))["--project"] for one in self.agentspace_calls("lease", "create"))
        self.assertEqual(asked, [project(12), project(13)])
        self.assertEqual(
            {one["project"] for one in self.host_events()},
            {project(11), project(12), project(13)},
            "Not every host was asked over ssh",
        )

    def test_wake_names_a_host_that_fails_and_exits_1(self):
        fleet = self.fleet({11: "set up", 12: "set up"})
        self.configure(fail_create=[project(12)])
        code, said = self.laptop("wake", "--fleet", fleet, "--hosts", "11-12")
        self.assertEqual(code, 1, said)
        self.assert_named_as_failed(said, 12)

    def test_status_shows_each_host_and_says_past_4_hours(self):
        zone = datetime.timezone(datetime.timedelta(hours=-5))
        now = datetime.datetime.now(zone).replace(microsecond=0)
        entry = lambda n, hours: {
            "project": project(n),
            "state": "set up",
            "made": (now - datetime.timedelta(hours=hours)).isoformat(),
        }
        fleet = self.fleet({11: entry(11, 5), 12: entry(12, 1), 13: "set up"})
        self.leases((11, "ready"), (12, "pending"))
        code, said = self.laptop("status", "--fleet", fleet)
        self.assertEqual(code, 0, said)
        line = {}
        for number in (11, 12, 13):
            found = [one for one in said.split("\n") if re.search(r"^\s*%d\b|win-%d\b" % (number, number), one)]
            self.assertEqual(len(found), 1, "Not one line for host %d:\n%s" % (number, said))
            line[number] = found[0]
        self.assertIn("ready", line[11].lower())
        self.assertIn("pending", line[12].lower())
        self.assertIn("asleep", line[13].lower())
        self.assertIn("PAST 4 HOURS", line[11])
        self.assertNotIn("PAST 4 HOURS", line[12] + line[13])


def retires_at_once(records):
    """The most retires that ran at one time, from the operator stand-in's own times."""
    most = now = 0
    for one in sorted((r for r in records if r["program"] == "agentspace-operator"), key=lambda r: r["t"]):
        now += 1 if one.get("start") else -1
        most = max(most, now)
    return most


def pairs(args):
    """Flags and their values, as a set, so that their order is free."""
    found, index = set(), 0
    while index < len(args):
        if index + 1 < len(args) and not args[index + 1].startswith("--"):
            found.add((args[index], args[index + 1]))
            index += 2
        else:
            found.add((args[index], None))
            index += 1
    return found


def longest_line(text):
    return max((line.strip() for line in text.split("\n")), key=len)


def made_up_values(lab):
    """Every kind of ID of the contract's mask list, made up in the documented example shapes."""
    body = "b3BlbnNzaC1rZXktdjEAAAAAMADEUPKEYBODY"
    head = "-----BEGIN OPENSSH " + "PRIVATE KEY-----"
    foot = "-----END OPENSSH " + "PRIVATE KEY-----"
    return [
        ("account", "123456789012", "123456789012"),
        ("instance", "i-1234567890abcdef0", "1234567890abcdef0"),
        ("vpc", "vpc-1a2b3c4d5e6f7a8b9", "1a2b3c4d5e6f7a8b9"),
        ("subnet", "subnet-0bb1c79de3EXAMPLE".replace("EXAMPLE", "abcde"), "0bb1c79de3abcde"),
        ("group", "sg-903004f8", "903004f8"),
        ("image", "ami-0abcdef1234567890", "0abcdef1234567890"),
        ("volume", "vol-049df61146c4d7901", "049df61146c4d7901"),
        ("interface", "eni-0f123456789abcdef", "0f123456789abcdef"),
        ("snapshot", "snap-066877671789bd71b", "066877671789bd71b"),
        ("gateway", "igw-7f3a1c9e", "7f3a1c9e"),
        ("table", "rtb-22574640", "22574640"),
        ("arn", "arn:aws:iam::123456789012:user/madeupperson", "madeupperson"),
        ("uuid", "a1b2c3d4-5678-90ab-cdef-1234567890ab", "5678-90ab-cdef"),
        ("sid", "S-1-5-21-1004336348-1177238915-682003330-512", "1177238915"),
        ("address", "203.0.113.77", "203.0.113.77"),
        ("inner address", "10.0.1.23", "10.0.1.23"),
        ("computer", "EC2AMAZ-A1B2C3D", "A1B2C3D"),
        ("other computer", "WIN-4K5L6M7N8P9", "4K5L6M7N8P9"),
        ("inner name", "ip-172-31-5-9", "172-31-5-9"),
        ("public name", "ec2-203-0-113-7.us-east-2.compute.amazonaws.com", "203-0-113-7"),
        ("private key", head + "\n" + body + "\n" + foot, body),
        ("public key", "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIMadeUpKeyBodyOne", "MadeUpKeyBodyOne"),
        ("rsa key", "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQMadeUpKeyBodyTwo", "MadeUpKeyBodyTwo"),
        (
            "certificate",
            "ssh-ed25519-cert-v01@openssh.com AAAAIHNzaC1lZDI1NTE5MadeUpKeyBodyThree",
            "MadeUpKeyBodyThree",
        ),
        ("access key", "AKIAIOSFODNN7EXAMPLE", "IOSFODNN7EXAMPLE"),
        ("session key", "ASIAIOSFODNN7EXAMPLE", "IOSFODNN7EXAMPLE"),
        ("token", "token=MadeUpTokenValue1", "MadeUpTokenValue1"),
        ("secret", "secret: MadeUpSecretValue2", "MadeUpSecretValue2"),
        ("password", "password = MadeUpPassValue3", "MadeUpPassValue3"),
        ("passwd", "PASSWD=MadeUpPassValue4", "MadeUpPassValue4"),
        ("api key", "api_key=MadeUpApiValue5", "MadeUpApiValue5"),
        ("lease alias", "agentspace-demo-3f2a9c1e", "3f2a9c1e"),
        ("its host name", ssh_name(11), ssh_name(11)),
        ("another host name", ssh_name(12), ssh_name(12)),
        ("feed name", FEED_FAKE, FEED_FAKE),
        ("profile", os.path.join(lab, "home"), os.path.join(lab, "home")),
        ("user name", "PlantedUserName", "PlantedUserName"),
        ("computer name", "PLANTEDBOX7", "PLANTEDBOX7"),
    ]


def unmasked(values, text):
    """The kinds of made-up ID that are still in the text."""
    return [name for name, _, secret in values if secret in text]


DIGEST = "9f" + "123456789012" + "ab" * 25
COMMIT = "d41" + "123456789012" + "c" * 25


class LeaseNames(Lab):
    """What a lease says its host is for, so that the host's name in EC2 is whole (#0664; D248). The label is the card, the
    system and the number that the program made, and the project is agentspace, when the CLI that is asked knows the flags."""

    def asked(self):
        """The flags of each lease that was asked for, by its host's project."""
        return {
            dict(pairs(one["args"][2:]))["--project"]: dict(pairs(one["args"][2:]))
            for one in self.agentspace_calls("lease", "create")
        }

    def name_flags(self, flags):
        return {name: flags[name] for name in ("--for", "--label") if name in flags}

    def said_of_the_name(self, said):
        return [line for line in said.split("\n") if "EC2" in line and "name" in line.lower()]

    def test_named_fleet_leaves_every_other_lease_alone(self):
        self.configure(cli="host", pending_gets=1)
        name = f"{CARD}-win-11-tests"
        # A sibling on the same platform, a lease without a host, and the right name on a different platform.
        others = [
            {"host": f"{CARD}-win-12-tests", "platform": "windows/amd64"},
            {},
            {"host": name, "platform": "linux/arm64"},
        ]
        self.write(
            "stand/leases.json",
            json.dumps(
                [
                    dict(row, number=i, project="agentspace-tests", state="ready", gets=0)
                    for i, row in enumerate(others, 1)
                ]
            ),
        )
        fleet = self.path("fleet.json")
        code, said = self.laptop("make", "--fleet", fleet, "--card", CARD, "--hosts", "11", "--license-accepted")
        self.assertEqual(code, 0, said)
        self.assertEqual(self.lease_states(), [("agentspace-tests", "ready")] * 3 + [("agentspace-tests", "released")])
        self.relay(fleet)
        self.give({"id": "w", "host": self.host_value(11), "act": "wake"})
        self.assertEqual(self.result("w")["exit"], 0)
        self.assertEqual(len(self.agentspace_calls("lease", "create")), 2)
        for call in self.agentspace_calls("lease", "create"):
            flags = dict(pairs(call["args"][2:]))
            self.assertEqual(
                (flags["--project"], flags["--platform"], flags["--host"]), ("agentspace-tests", "windows/amd64", name)
            )
            self.assertEqual(self.name_flags(flags), {"--for": "agentspace", "--label": f"{CARD}-win-11"})
        checks = self.agentspace_calls("project", "create")
        self.assertEqual(len(checks), 4)  # Before each lease and its first SSH.
        for check in checks:
            self.assertTrue(check["stdin_is_empty_pipe"])
            self.assertEqual(
                check["args"][2:],
                [
                    "agentspace-tests",
                    "--platform",
                    "windows/amd64",
                    "--platform",
                    "linux/arm64",
                    "--repository",
                    "SixbucksSolutions/agentspace-tests",
                ],
            )
        self.assertEqual({row["project"] for row in self.lines("host.jsonl")}, {name})
        code, said = self.laptop("retire", "--fleet", fleet, "--hosts", "11", "--confirm", CARD)
        self.assertEqual(code, 0, said)
        self.assertEqual(
            self.lease_states(), [("agentspace-tests", "ready")] * 3 + [("agentspace-tests", "released")] * 2
        )
        (retire,) = self.calls("agentspace-operator")
        self.assertEqual(
            dict(pairs(retire["args"][1:])),
            {
                "-Host": f"agentspace-tests.{name}",
                "-Platform": "windows/amd64",
                "-Confirm": f"agentspace-tests.windows-amd64.{name}",
            },
        )

    def test_a_stored_or_unreadable_token_stops_make_and_wake_before_the_first_lease_or_connection(self):
        self.configure(cli="host")
        fleet = self.fleet(
            {12: {"project": "agentspace-tests", "host": f"{CARD}-win-12-tests", "made": None, "state": "set up"}}
        )
        self.relay(fleet)
        for status in ("stored", "unreadable"):
            self.configure(github=status)
            for action, number, extra in (
                ("make", "11", ["--card", CARD, "--license-accepted"]),
                ("wake", "12", []),
                ("setup", "12", []),
            ):
                code, text = self.laptop(action, "--fleet", fleet, "--hosts", number, *extra)
                self.assertNotEqual(code, 0)
                self.assertIn("GitHub token", text)
            self.assertNotIn("11", json.loads(self.read(fleet))["hosts"])
            self.job(status, 12)
            self.assertIn("GitHub token", self.result(status)["text"])
        self.assertEqual(len(self.agentspace_calls("project", "create")), 8)
        self.assertFalse([c for c in self.calls() if c["args"][:1] == ["lease"]])
        self.assertFalse(self.lines("host.jsonl"))

    def test_a_fleet_file_cannot_redirect_a_sleep(self):
        live = self.fleet(
            {11: {"project": "agentspace", "host": f"{CARD}-win-11-tests", "made": None, "state": "set up"}}
        )
        self.assertNotEqual(self.laptop("sleep", "--fleet", live, "--hosts", "11")[0], 0)
        for hostname in ("architect", "gpu-desktop", "111-win-11-tests", f"{CARD}-win-12-tests", None):
            fleet = self.fleet({11: {"project": "agentspace-tests", "host": hostname, "made": None, "state": "set up"}})
            self.assertNotEqual(self.laptop("sleep", "--fleet", fleet, "--hosts", "11")[0], 0)
        self.assertFalse(self.calls())

    def test_the_relay_refuses_a_changed_identity_even_on_the_same_card(self):
        self.relay(self.fleet({11: "set up"}))
        self.give({"id": "first", "host": self.host_value(11), "act": "sleep"})
        self.assertEqual(self.result("first")["exit"], 0)
        self.fleet(
            {11: {"project": "agentspace-tests", "host": f"{CARD}-win-11-tests", "made": None, "state": "set up"}}
        )
        self.give({"id": "second", "host": self.host_value(11), "act": "sleep"})
        self.assertNotEqual(self.result("second")["exit"], 0)
        self.assertEqual(len(self.agentspace_calls("lease", "list")), 1)

    def test_name_every_wake_says_agentspace_and_the_host_on_the_laptop_and_over_the_relay(self):
        fleet = self.fleet({11: "set up", 12: "set up", 13: "set up"})
        code, said = self.laptop("wake", "--fleet", fleet, "--hosts", "11-12")
        self.assertEqual(code, 0, said)
        self.assertEqual(self.said_of_the_name(said), [], "A CLI that knows both flags leaves nothing to say")
        self.relay(fleet)
        self.give({"id": "w", "host": self.host_value(13), "act": "wake"})
        one = self.result("w")
        self.assertEqual(one["exit"], 0, one["text"])
        self.assertEqual(
            {name: self.name_flags(flags) for name, flags in self.asked().items()},
            {project(n): {"--for": "agentspace", "--label": "%s-win-%02d" % (CARD, n)} for n in (11, 12, 13)},
        )

    def test_name_the_cli_is_asked_before_each_lease_and_not_once(self):
        # The installed programs MAY be changed while a relay runs, so what one lease's CLI knew says nothing of the next.
        fleet = self.fleet({11: "set up", 12: "set up"})
        self.relay(fleet)
        self.give({"id": "a", "host": self.host_value(11), "act": "wake"})
        self.assertEqual(self.result("a")["exit"], 0)
        self.configure(cli="label")
        self.give({"id": "b", "host": self.host_value(12), "act": "wake"})
        self.assertEqual(self.result("b")["exit"], 0)
        self.assertEqual(
            {name: self.name_flags(flags) for name, flags in self.asked().items()},
            {project(11): {"--for": "agentspace", "--label": "%s-win-11" % CARD}, project(12): {"--label": CARD}},
        )
        helps = self.lines("helps.jsonl")
        creates = self.agentspace_calls("lease", "create")
        self.assertEqual(len(helps), 2)
        for asked, create in zip(helps, creates, strict=True):
            self.assertLess(asked["t"], create["t"], "A lease was asked for before its CLI's help was read")

    def test_name_a_cli_that_knows_label_alone_gets_the_card_and_it_is_said(self):
        self.configure(cli="label")
        code, said = self.laptop("wake", "--fleet", self.fleet({11: "set up"}), "--hosts", "11")
        self.assertEqual(code, 0, said)
        self.assertEqual(self.name_flags(self.asked()[project(11)]), {"--label": CARD})
        self.assertEqual(len(self.said_of_the_name(said)), 1, said)

    def test_name_a_cli_with_neither_gets_nothing_and_it_is_said(self):
        self.configure(cli="old")
        code, said = self.laptop(
            "make", "--fleet", self.path("fleet.json"), "--card", CARD, "--hosts", "11", "--license-accepted"
        )
        self.assertEqual(code, 0, said)
        self.assertEqual(self.name_flags(self.asked()[project(11)]), {})
        self.assertEqual(len(self.said_of_the_name(said)), 1, said)

    def test_name_a_help_that_cannot_be_read_fails_its_host_and_asks_for_no_lease(self):
        # A failed lookup gives no authority to guess which host owns an existing lease.
        fleet = self.fleet({11: "set up", 12: "set up"})
        self.leases((11, "ready"))
        self.configure(cli="fail")
        code, said = self.laptop("wake", "--fleet", fleet, "--hosts", "11-12")
        self.assertEqual(code, 1, said)
        self.assert_named_as_failed(said, 12)
        self.assertRegex(said, r"(?im)^.*\b12: FAILED.*help", "The failure does not say that it is the help")
        self.assert_named_as_failed(said, 11)
        self.assertEqual(self.agentspace_calls("lease", "create"), [], "A lease was asked for with no help read")


class Relay(Lab):
    def test_relay_says_status_first_on_each_connection_with_one_id_per_process(self):
        fleet = self.fleet({11: "set up", 12: "set up"})
        first = self.relay(fleet)
        hello = self.until(lambda: self.said(), "the relay's first line")[0]
        self.assertEqual(hello["id"], "status")
        self.assertEqual(sorted(int(n) for n in hello["status"]), [11, 12])
        self.assertTrue(hello["relay"])
        self.write("stand/cut.json", "1")
        later = self.until(lambda: [one for one in self.said() if one["connection"] > 1], "a new connection", 20)[0]
        self.assertEqual((later["id"], later["relay"]), ("status", hello["relay"]))
        first.send_signal(signal.SIGINT)
        self.ended(first, 15)
        count = len(self.lines("feeds.jsonl"))
        self.relay(fleet)
        other = self.until(lambda: [one for one in self.said() if one["connection"] > count], "the second relay")[0]
        self.assertNotEqual(other["relay"], hello["relay"])

    def test_relay_default_feed_command_runs_the_feed_on_the_ec2_path(self):
        fleet = self.fleet({11: "set up"})
        for extra, path in (
            ((), "/data/d/agentspace/scripts/live/windows-fleet-run.py"),
            (("--ec2-script", "/srv/x/run.py"), "/srv/x/run.py"),
        ):
            before = len(self.lines("feeds.jsonl"))
            process = self.start(self.laptop_argv("relay", "--fleet", fleet, "--from", FEED_FAKE, *extra))
            args = self.until(lambda: self.lines("feeds.jsonl")[before:], "the connection to the feed")[0]["args"]
            command = " ".join(args[args.index(FEED_FAKE) + 1 :])
            self.assertEqual(command.split(), ["python3", "-I", path, "feed"])
            process.send_signal(signal.SIGINT)
            self.ended(process, 15)

    def test_relay_masks_every_kind_of_id_before_it_leaves(self):
        values = made_up_values(self.lab)
        text = "".join("[[%s]] %s [[end]]\n" % (name, value) for name, value, _ in values)
        self.write("stand/planted.txt", text)
        self.relay(self.fleet({11: "set up", 12: "set up"}))
        self.job("j1", 11, say_file="planted.txt", err="on stderr: i-0fedcba9876543210 and 198.51.100.9\n")
        out = self.result("j1")["text"]
        self.assertEqual(unmasked(values, out), [], "Not masked, by kind")
        missing = [name for name, _, _ in values if "[[%s]]" % name not in out]
        self.assertEqual(missing, [], "Lines were lost, by kind")
        self.assertNotIn("0fedcba9876543210", out, "What the script wrote to stderr was not masked")
        self.assertNotIn("198.51.100.9", out, "What the script wrote to stderr was not masked")
        self.assertIn("on stderr", out, "What the script wrote to stderr did not come back")

    def test_plant_a_relay_that_skips_its_mask_is_caught(self):
        programs = self.plant("windows-fleet.py", "text = mask(text, [self.source])", "pass")
        fleet = self.fleet({11: "set up"})
        self.start([PYTHON, os.path.join(programs, "windows-fleet.py"), "relay", "--fleet", fleet, "--from", FEED_FAKE])
        values = made_up_values(self.lab)
        self.job("j1", 11, say="".join(value + "\n" for _, value, _ in values))
        self.assertGreater(
            len(unmasked(values, self.result("j1")["text"])),
            30,
            "The check of the mask passes on a program that does not mask",
        )

    def test_relay_leaves_a_sha256_and_a_git_sha_as_they_are(self):
        self.assertEqual((len(DIGEST), len(COMMIT)), (64, 40))
        kept = [
            "digest " + DIGEST,
            "commit " + COMMIT,
            "digest " + hashlib.sha256(b"a").hexdigest(),
            "loopback 127.0.0.1",
            "plain words stay",
            "version 7.4.1",
        ]
        self.relay(self.fleet({11: "set up"}))
        self.job("j1", 11, say="\n".join(kept) + "\n")
        out = self.result("j1")["text"]
        self.assertEqual([line for line in kept if line not in out], [], "Changed by the mask")

    def test_relay_masks_a_json_line_and_it_is_still_json(self):
        lines = [
            "Paste the token:",
            "password =",
            "the words after",
            'token="MadeUpTokenValue6"',
            "secret: MadeUpSecretValue7,",
            "api_key:",
        ]
        self.write(
            "stand/line.json",
            "FLEET-JSON " + json.dumps({"results": [{"name": "t-1", "lines": lines}], "queued": 0}) + "\n",
        )
        self.relay(self.fleet({11: "set up"}))
        self.job("j1", 11, say_file="line.json")
        out = self.result("j1")["text"]
        document = json.loads(out.split("FLEET-JSON ")[1])
        self.assertEqual(
            document["results"][0]["lines"],
            ["Paste the token:", "password =", "the words after", 'token="<secret>"', "secret: <secret>,", "api_key:"],
        )

    def test_relay_cuts_a_very_long_text_in_the_middle(self):
        line = "x" * 99 + "\n"
        self.write("stand/long.txt", "the first line\n" + line * 33000 + "the last line\n")
        self.relay(self.fleet({11: "set up"}))
        self.job("j1", 11, say_file="long.txt")
        out = self.result("j1", 60)["text"]
        self.assertLess(len(out), 3001000)
        self.assertGreater(len(out), 2900000)
        self.assertIn("the first line", out)
        self.assertIn("the last line", out)
        self.assertRegex(out, r"(?i)\bcut\b")

    def test_relay_gives_the_exit_and_the_seconds(self):
        self.relay(self.fleet({11: "set up"}))
        self.job("j1", 11, say="words\n", exit=7, sleep=0.4)
        one = self.result("j1")
        self.assertEqual((one["exit"], one["done"]), (7, 1))
        self.assertGreaterEqual(one["seconds"], 0.3)
        self.assertEqual(str(one["host"]), "11")
        self.assertIn("words", one["text"])
        self.assertRegex(
            self.sent(11)[-1],
            r"agentspace-touch|agentspace\\alive",
            "The script went out with no stamp of the host's proof of life",
        )

    def test_relay_answers_minus_3_for_an_unknown_or_retired_host_and_reads_the_file_again(self):
        fleet = self.fleet({11: "set up", 13: "retired"})
        self.relay(fleet)
        self.job("j1", 99)
        self.job("j2", 13)
        self.job("j3", 12)
        for ident in ("j1", "j2", "j3"):
            one = self.result(ident)
            self.assertEqual(one["exit"], -3, ident)
            self.assertIn("No such host here", one["text"])
        self.assertEqual(self.host_events(), [], "A script reached a host that is not in the fleet")
        self.fleet({11: "set up", 12: "set up", 13: "retired"})
        self.job("j4", 12, say="now known\n")
        one = self.result("j4")
        self.assertEqual(one["exit"], 0, one["text"])

    def test_relay_waits_for_a_fleet_file_that_is_locked_for_a_moment(self):
        # On Windows a file cannot be opened at the moment that `make` puts a new one in its place.
        fleet = self.fleet({11: "set up"})
        self.relay(fleet)
        self.until(lambda: self.said(), "the relay's first line")
        os.chmod(fleet, 0)
        self.job("j1", 11, say="it ran\n")
        time.sleep(0.8)
        self.assertEqual(self.results("j1"), [], "A job was refused for a file that is locked for a moment")
        os.chmod(fleet, 0o600)
        self.assertEqual(self.result("j1")["exit"], 0)

    def test_relay_answers_minus_1_for_a_script_that_does_not_end_in_time(self):
        self.relay(self.fleet({11: "set up"}))
        self.job("j1", 11, timeout=1, sleep=60)
        one = self.result("j1", 20)
        self.assertEqual(one["exit"], -1)
        self.assertRegex(one["text"], r"(?i)still")
        self.job("j2", 11, say="after it\n")
        self.assertEqual(self.result("j2")["exit"], 0, "The lane did not go on after a timeout")

    def test_relay_runs_lanes_and_hosts_side_by_side_and_one_lane_in_order(self):
        self.relay(self.fleet({11: "set up", 12: "set up"}))
        self.job("first", 11, lane="a", until="go")
        self.job("second", 11, lane="a")
        self.job("lane", 11, lane="b", until="go")
        self.job("host", 12, lane="a", until="go")
        self.until(
            lambda: self.host_events("first") and self.host_events("lane") and self.host_events("host"),
            "three scripts to run side by side",
            20,
        )
        end = time.monotonic() + 0.6
        while time.monotonic() < end:
            self.assertEqual(self.host_events("second"), [], "Two scripts of one lane ran at the same time")
            time.sleep(0.05)
        self.flag("go")
        for ident in ("first", "second", "lane", "host"):
            self.assertEqual(self.result(ident)["exit"], 0)
        self.assertGreaterEqual(self.host_events("second")[0]["t"], self.host_events("first", "end")[0]["t"])

    def test_relay_ignores_a_bad_id_a_beat_and_an_id_seen_before(self):
        self.relay(self.fleet({11: "set up"}))
        self.give({"beat": 1})
        self.job("bad id!", 11)
        self.job("x" * 65, 11)
        self.job("../up", 11)
        self.job("y" * 64, 11)
        self.assertEqual(self.result("y" * 64)["exit"], 0, "An id of 64 characters is sound")
        self.job("once", 11)
        self.assertEqual(self.result("once")["exit"], 0)
        self.job("once", 11)
        self.job("after", 11)
        self.assertEqual(self.result("after")["exit"], 0)
        self.assertEqual(sorted(str(one["id"]) for one in self.host_events()), ["after", "once", "y" * 64])
        self.assertEqual(len(self.results("once")), 1)
        self.assertEqual([one for one in self.said() if one.get("id") in ("bad id!", "x" * 65, "../up")], [])

    def test_relay_wakes_and_sleeps_and_does_nothing_else_for_the_feed(self):
        fleet = self.fleet({11: "set up"})
        before = self.read(fleet)
        self.relay(fleet)
        for index, act in enumerate(("retire", "make", "adopt", "setup", "status")):
            self.give({"id": "no%d" % index, "host": self.host_value(11), "act": act, "confirm": CARD})
        self.job("sync", 11)
        self.result("sync")
        end = time.monotonic() + 1.0
        while time.monotonic() < end:
            self.assertEqual(self.calls("agentspace-operator"), [], "The feed started the operator")
            self.assertEqual(self.calls("agentspace"), [], "The feed started agentspace for an act it MUST NOT have")
            time.sleep(0.05)
        self.assertEqual(self.read(fleet), before)
        self.give({"id": "w", "host": self.host_value(11), "act": "wake"})
        one = self.result("w")
        self.assertEqual(one["exit"], 0, one["text"])
        self.assertEqual(self.lease_states(), [(project(11), "ready")])
        self.give({"id": "s", "host": self.host_value(11), "act": "sleep"})
        one = self.result("s")
        self.assertEqual(one["exit"], 0, one["text"])
        self.assertEqual(self.lease_states(), [(project(11), "released")])
        self.assert_only_allowed_programs()


class Feed(Lab):
    """The EC2 side of the relay, alone and with the laptop's side."""

    def run_argv(self, *args):
        return [PYTHON, os.path.join(LIVE, "windows-fleet-run.py"), "--spool", self.spool, *args]

    def ec2_env(self):
        return self.env(PATH=self.path("tools") + ":/usr/bin:/bin")

    def script(self, hosts, text, *more):
        self.sequence += 1
        with open(self.write("script%d.ps1" % self.sequence, text), "rb") as source:
            return self.start(self.run_argv("script", hosts, *more), env=self.ec2_env(), stdin=source)

    def through_relay(self, hosts=None):
        if hosts is None:
            hosts = {11: "set up", 12: "set up"}
        return self.relay(self.fleet(hosts), feed=FEED_REAL)

    def test_feed_a_script_goes_out_and_its_masked_output_comes_back(self):
        self.through_relay()
        process = self.script("11-12", marker(say="account 123456789012 says hello-there\n"))
        code, said = self.ended(process)
        self.assertEqual(code, 0, said)
        self.assertEqual(said.count("hello-there"), 2, said)
        self.assertNotIn("123456789012", said)
        code, said = self.ended(self.script("11", marker(say="it failed\n", exit=5)))
        self.assertEqual(code, 1, said)
        self.assertIn("it failed", said)
        code, said = self.ended(self.script("99", marker(say="never")))
        self.assertNotEqual(code, 0, said)
        self.assertIn("No such host here", said)

    def test_feed_wake_and_sleep_go_through_the_relay(self):
        self.through_relay()
        code, said = self.ended(self.start(self.run_argv("wake", "11-12"), env=self.ec2_env()))
        self.assertEqual(code, 0, said)
        self.assertEqual(sorted(self.lease_states()), [(project(11), "ready"), (project(12), "ready")])
        code, said = self.ended(self.start(self.run_argv("sleep", "11"), env=self.ec2_env()))
        self.assertEqual(code, 0, said)
        self.assertEqual(sorted(self.lease_states()), [(project(11), "released"), (project(12), "ready")])
        self.assertEqual(self.calls("agentspace-operator"), [])

    def test_feed_a_dead_connection_hands_its_jobs_to_the_next_and_none_runs_twice(self):
        self.through_relay()
        process = self.script("11", marker(id="once", until="go", say="done-once\n"))
        self.until(lambda: self.host_events("once"), "the script to start")
        self.write("stand/cut.json", "1")
        self.until(lambda: len(self.lines("feeds.jsonl")) >= 2, "a new feed after the cut", 20)
        end = time.monotonic() + 0.8
        while time.monotonic() < end:
            self.assertEqual(len(self.host_events("once")), 1, "A job that was given again ran twice")
            time.sleep(0.05)
        # Now the script ends while no connection is up: its result MUST still arrive.
        self.flag("hold")
        self.write("stand/cut.json", "2")
        self.flag("go")
        self.until(lambda: self.host_events("once", "end"), "the script to end")
        tries = lambda: len([one for one in self.calls("ssh") if FEED_REAL in one["args"]])
        seen = tries()
        self.until(lambda: tries() >= seen + 3, "the relay to try the feed again while it is held")
        os.remove(self.path("stand/hold"))
        code, said = self.ended(process, 30)
        self.assertEqual(code, 0, said)
        self.assertIn("done-once", said)
        self.assertEqual(len(self.host_events("once")), 1)

    def test_feed_a_relay_started_anew_gets_minus_4_for_what_was_under_way(self):
        first = self.through_relay()
        process = self.script("11", marker(id="lost", until="never"))
        self.until(lambda: self.host_events("lost"), "the script to start")
        first.send_signal(signal.SIGINT)
        self.ended(first, 15)
        self.through_relay()
        code, said = self.ended(process, 30)
        self.assertNotEqual(code, 0, said)
        self.assertIn("The relay was started again", said)
        self.assertIn("not known whether this ran", said)
        self.assertEqual(len(self.host_events("lost")), 1, "A job of the old relay ran again")
        code, said = self.ended(self.script("11", marker(say="the new relay works\n")))
        self.assertEqual(code, 0, said)

    def direct(self, relay=None):
        """A feed that the test speaks with itself. Its lines arrive on a queue."""
        process: Any = subprocess.Popen(  # Any: with its `tag` and the queue of its `jobs`
            self.run_argv("feed"),
            env=self.ec2_env(),
            cwd=self.lab,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        process.tag = "no-output-file"
        self.processes.append(process)
        process.jobs = queue.Queue()

        def read():
            for line in process.stdout:
                document = json.loads(line)
                if not document.get("beat"):
                    process.jobs.put(document)

        threading.Thread(target=read, daemon=True).start()
        hello = {"id": "status", "status": [11]}
        if relay:
            hello["relay"] = relay
        self.tell(process, hello)
        return process

    def tell(self, process, document):
        process.stdin.write((json.dumps(document) + "\n").encode())
        process.stdin.flush()

    def next_job(self, process, seconds=20):
        try:
            return process.jobs.get(timeout=seconds)
        except queue.Empty:
            self.fail("The feed gave no job in %d seconds" % seconds)

    def answer(self, process, job, text, code=0):
        self.tell(
            process, {"id": job["id"], "host": job["host"], "exit": code, "seconds": 0.1, "done": 1, "out": b64(text)}
        )

    def close(self, process):
        process.stdin.close()
        try:
            process.wait(10)
        except subprocess.TimeoutExpired:
            self.fail("A feed did not end when its connection closed")

    def test_feed_a_second_feed_on_one_spool_ends_the_first(self):
        first = self.direct("relay-one")
        waiting = self.script("11", "Write-Output 'x'\n")
        job = self.next_job(first)
        self.answer(first, job, "from the first\n")
        self.assertIn("from the first", self.ended(waiting)[1])
        second = self.direct("relay-one")
        try:
            first.wait(15)
        except subprocess.TimeoutExpired:
            self.fail("The first feed did not end when a second one served the spool")
        self.assertIsNone(second.poll(), "The second feed ended")
        waiting = self.script("11", "Write-Output 'y'\n")
        job = self.next_job(second)
        self.assertEqual(base64.b64decode(job["script"]).decode(), "Write-Output 'y'\n")
        self.answer(second, job, "from the second\n")
        code, said = self.ended(waiting)
        self.assertEqual(code, 0, said)
        self.assertIn("from the second", said)

    def test_feed_gives_taken_jobs_again_to_the_same_relay_alone(self):
        first = self.direct("relay-one")
        waiting = self.script("11", "Write-Output 'x'\n", "--lane", "special", "--timeout", "300")
        job = self.next_job(first)
        self.assertEqual((job["lane"], int(job["timeout"]), str(job["host"])), ("special", 300, "11"))
        self.assertRegex(job["id"], r"\A[A-Za-z0-9_-]{1,64}\Z")
        self.close(first)
        same = self.direct("relay-one")
        self.assertEqual(self.next_job(same)["id"], job["id"], "The same relay did not get its job again")
        self.close(same)
        # A hello with no relay id (the trial's) leaves what was taken alone.
        trial = self.direct()
        end = time.monotonic() + 1.0
        while time.monotonic() < end:
            self.assertIsNone(waiting.poll(), "A hello with no relay id answered a job that was taken")
            self.assertTrue(trial.jobs.empty(), "A hello with no relay id got a job that was taken")
            time.sleep(0.05)
        self.close(trial)
        self.direct("relay-two")
        code, said = self.ended(waiting, 20)
        self.assertNotEqual(code, 0, said)
        self.assertIn("The relay was started again", said)

    def test_feed_reads_answers_while_the_jobs_it_gives_again_wait_to_be_read(self):
        # The relay sends its unsent answers before it reads a job. A feed that wrote from its reading thread would then
        # wait for the relay, and the relay for it, with the connection alive.
        for folder in ("jobs", "taken", "out"):
            os.makedirs(os.path.join(self.spool, folder))
        for n in range(40):
            self.write(
                "spool/taken/j%02d.json" % n, json.dumps({"id": "j%02d" % n, "host": "11", "script": "x" * 60000})
            )
            self.write("spool/taken/j%02d.by" % n, "relay-one")
        process: Any = subprocess.Popen(  # Any: with its `tag` and the queue of its `jobs`
            self.run_argv("feed"),
            env=self.ec2_env(),
            cwd=self.lab,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        process.tag = "no-output-file"
        self.processes.append(process)
        self.tell(process, {"id": "status", "status": [11], "relay": "relay-one"})

        def send():
            for n in range(40):
                self.answer(process, {"id": "late%02d" % n, "host": "11"}, "y" * 60000)

        sender = threading.Thread(target=send, daemon=True)
        sender.start()
        sender.join(15)
        self.assertFalse(sender.is_alive(), "The feed does not read answers while its own lines wait")
        given = {json.loads(process.stdout.readline()).get("id") for _ in range(41)}
        self.assertEqual(len(given - {None}), 40, "A taken job was not given again")

    def test_feed_settles_every_taken_job_though_one_cannot_be_read(self):
        os.makedirs(os.path.join(self.spool, "taken"))
        self.write("spool/taken/a.json", "cut off")
        self.write("spool/taken/b.json", json.dumps({"id": "b", "host": "11"}))
        self.write("spool/taken/b.by", "relay-one")
        self.assertEqual(self.next_job(self.direct("relay-one"))["id"], "b")

    def test_feed_an_answer_that_was_read_leaves_nothing_in_the_spool(self):
        self.through_relay()
        code, said = self.ended(self.script("11-12", marker(say="done\n")))
        self.assertEqual(code, 0, said)
        for folder in ("jobs", "taken", "out"):
            self.assertEqual(os.listdir(os.path.join(self.spool, folder)), [], "Left in " + folder)


_SNAP = "/snap/powershell/current/opt/powershell/pwsh"
PWSH = _SNAP if os.path.exists(_SNAP) else (shutil.which("pwsh") or "/snap/bin/pwsh")
PWSH_PATH = os.path.dirname(PWSH) + ":/usr/bin:/bin"
HOST_PROGRAMS = ("agentspace", "agentspace-operator", "agentspace-ssh-proxy", "agentspace-keeper")
VARIABLES = ("AGENTSPACE_CMD", "AGENTSPACE_OPERATOR_CMD", "AGENTSPACE_SSH_PROXY_CMD", "AGENTSPACE_KEEPER_CMD")


def quoted(path):
    return "'" + path.replace("'", "''") + "'"


class Host(Lab):
    """windows-fleet-host.py on this host: serve, and say."""

    def setUp(self):
        super().setUp()
        self.root = self.path("root")
        for folder in ("q", "run", "out", "src", "bin"):
            os.makedirs(os.path.join(self.root, folder))
        self.events = self.path("events")
        self.addCleanup(self.drain)  # Runs before the programs are ended.

    def drain(self):
        """A piece is in a session of its own and outlives a serve that is ended, so each is let end first."""
        self.flag("stop")
        run = os.path.join(self.root, "run")
        if any(process.poll() is None for process in self.processes):
            self.until(lambda: not [n for n in os.listdir(run) if n.endswith(".json")], "the pieces to end", 20)

    def host_argv(self, *args):
        return [PYTHON, "-I", os.path.join(LIVE, "windows-fleet-host.py"), "--root", self.root, *args]

    def serve(self):
        return self.start(self.host_argv("serve"), env=self.env(PATH=PWSH_PATH))

    def script_entry(self, name, text, folder="q", slots=1, limit=60):
        entry = {"name": name, "kind": "script", "slots": slots, "limit": limit, "script": b64(text)}
        return self.entry(entry, folder)

    def entry(self, entry, folder="q"):
        where = os.path.join(self.root, folder, entry["name"] + ".json")
        self.write(where + ".part", json.dumps(entry))
        os.replace(where + ".part", where)

    def noting(self, name, go=None):
        """A script that notes its start and its end, and waits between them for the file `go`. Two scripts can write
        at once, and .NET does not append on Linux, so each note is written by python3, which does."""
        append = self.write("append.py", "import sys\nopen(sys.argv[1], 'a').write(sys.argv[2] + '\\n')\n")
        note = "function Note($what) { & /usr/bin/python3 -I %s %s $what }\n" % (quoted(append), quoted(self.events))
        text = note + "Note '%s start'\n" % name
        if go:
            text += (
                "$n = 0\nwhile (-not (Test-Path -LiteralPath %s) -and -not (Test-Path -LiteralPath %s) "
                "-and (Test-Path -LiteralPath %s) -and $n -lt 800) { Start-Sleep -Milliseconds 50; $n++ }\n"
                % (quoted(self.path(go)), quoted(self.path("stand/stop")), quoted(self.stand))
            )
        return text + "Note '%s end'\n" % name

    def noted(self):
        try:
            return [line for line in self.read(self.events).split("\n") if line]
        except FileNotFoundError:
            return []

    def piece(self, name, seconds=60):
        path = os.path.join(self.root, "out", name + ".json")
        self.until(lambda: os.path.exists(path), "the result of " + name, seconds)
        return json.loads(self.read(path))

    def quiet(self, seconds, condition, message):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            self.assertTrue(condition(), message)
            time.sleep(0.05)

    def test_private_shell_checks_the_zip_before_running_the_version_probe(self):
        sha, version = "a" * 40, "7.7.0"
        archive = self.path("made-up.zip")
        with zipfile.ZipFile(archive, "w") as release:
            release.writestr(
                "pwsh.exe",
                "#!/usr/bin/python3 -I\nimport sys\nassert sys.argv[1:] == ['-Version']\n"
                "open(%r, 'a').write('probed\\n')\nprint('PowerShell 7.7.0')\n" % self.events,
            )
        with open(archive, "rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        self.program(
            "fake/pwsh",
            "#!/usr/bin/python3 -I\nimport os, shutil, sys\n"
            "assert '/v7.7.0/PowerShell-7.7.0-win-x64.zip' in sys.argv[-1]\n"
            "shutil.copy(%r, os.environ['FLEET_ZIP'])\n" % archive,
        )
        # Windows runs an extracted .exe as it is. Linux needs its execute bit.
        wrapper = (
            "import os, runpy, sys, zipfile\n"
            "extract = zipfile.ZipFile.extractall\n"
            "def unpack(self, path):\n"
            "    extract(self, path)\n"
            "    os.chmod(os.path.join(path, 'pwsh.exe'), 0o700)\n"
            "zipfile.ZipFile.extractall = unpack\n"
            "sys.argv = sys.argv[1:]\nrunpy.run_path(sys.argv[0], run_name='__main__')\n"
        )
        for name in HOST_PROGRAMS:
            self.write("root/src/aaaaaaaa/target/dist/" + name, "made up")
        hashes = dict.fromkeys(HOST_PROGRAMS, hashlib.sha256(b"made up").hexdigest().upper())
        self.write(
            "root/src/aaaaaaaa.json",
            json.dumps({"sha": sha, "patch": hashlib.sha256(b"").hexdigest(), "hashes": hashes}),
        )
        for marker, given, expected in (("b", "f" * 64, 2), ("c", digest, 0)):
            run = marker * 32
            argv = self.host_argv("tree", "--name", sha[:8], "--sha", sha, "--powershell", version, given, run)
            code, said = self.run_program(
                [*argv[:2], "-c", wrapper, *argv[2:]], env=self.env(PATH=self.path("fake") + ":/usr/bin:/bin")
            )
            self.assertEqual(code, expected, said)
            if expected:
                self.assertIn("wrong SHA-256", said)
                self.assertEqual(self.noted(), [])
            else:
                self.assertEqual(self.noted(), ["probed"])
                self.assertEqual(json.loads(self.read("root/pwsh-" + run + "/verified.json")), [version, digest, run])

    def test_serve_selects_the_verified_shell_for_this_run_only(self):
        run = "b" * 32
        shell = ["7.7.0", "c" * 64, run]
        for name in HOST_PROGRAMS:
            self.write("root/src/aaaaaaaa/target/dist/" + name, "made up")
        self.write("root/src/aaaaaaaa/test-shell.ps1", "# Test input")
        self.write("root/pwsh-" + run + "/verified.json", json.dumps(shell))
        self.program(
            "root/pwsh-" + run + "/pwsh.exe",
            "#!/usr/bin/python3 -I\nimport os, sys\n"
            "assert os.path.dirname(sys.argv[0]) == os.environ['PATH'].split(os.pathsep)[0]\n"
            "print('3 passed, 0 failed, 0 skipped')\n",
        )
        for name, asked in (("good", run), ("wrong", "d" * 32)):
            self.entry(
                {
                    "name": name,
                    "kind": "file",
                    "tree": "aaaaaaaa",
                    "file": "test-shell.ps1",
                    "pwsh_pin": shell,
                    "run": asked,
                }
            )
        self.serve()
        good, wrong = self.piece("good"), self.piece("wrong")
        self.assertEqual((good["passed"], good["pwsh_version"]), (3, "7.7.0"))
        self.assertNotEqual(wrong["exit"], 0)
        self.assertNotIn("pwsh_version", wrong)

    def test_serve_takes_entries_in_name_order_and_nothing_passes_one_that_does_not_fit(self):
        self.write("root/most.txt", "2\n")
        # Written in another order than their names.
        self.script_entry("t-003-c", self.noting("c"))
        self.script_entry("t-002-b", self.noting("b"), slots=2)
        self.script_entry("t-001-a", self.noting("a", go="go"))
        self.serve()
        self.until(lambda: "a start" in self.noted(), "the first piece to start", 40)
        self.quiet(2.5, lambda: self.noted() == ["a start"], "A piece started beside or past one that does not fit")
        self.flag_file("go")
        for name in ("t-001-a", "t-002-b", "t-003-c"):
            self.assertEqual(self.piece(name)["ended"], "itself")
        self.assertEqual(self.noted(), ["a start", "a end", "b start", "b end", "c start", "c end"])
        said = self.read("root/out/runner.txt")
        for part in ("user=", "admin=False", "encrypts=", "started="):
            self.assertIn(part, said)

    def flag_file(self, name):
        self.write(name, "")

    def test_serve_runs_as_many_pieces_at_once_as_it_has_slots(self):
        self.write("root/most.txt", "2\n")
        for name in ("a", "b", "c"):
            self.script_entry("t-%s" % name, self.noting(name, go="go"))
        self.serve()
        self.until(lambda: {"a start", "b start"} <= set(self.noted()), "two pieces to run at once", 40)
        self.quiet(2.0, lambda: "c start" not in self.noted(), "More pieces ran than the host has slots")
        self.flag_file("go")
        self.assertEqual(self.piece("t-c")["exit"], 0)

    def test_serve_ends_a_piece_at_its_limit_with_its_child(self):
        parent, child = self.path("beat-parent"), self.path("beat-child")
        stop = self.path("stand/stop")
        self.write(
            "child.py",
            "import os, sys, time\nfor n in range(600):\n    if os.path.exists(%r) or not os.path.isdir(%r):\n        break\n"
            "    open(%r, 'a').write('.')\n    time.sleep(0.05)\n" % (stop, self.stand, child),
        )
        text = (
            "Start-Process -FilePath /usr/bin/python3 -ArgumentList '-I', %s\n"
            "for ($n = 0; $n -lt 600 -and -not (Test-Path -LiteralPath %s) -and (Test-Path -LiteralPath %s); $n++) "
            "{ Add-Content -LiteralPath %s -Value '.'; Start-Sleep -Milliseconds 50 }\n"
            "Write-Output '1 passed, 0 failed, 0 skipped'\n"
            % (quoted(self.path("child.py")), quoted(stop), quoted(self.stand), quoted(parent))
        )
        self.script_entry("t-slow", text, limit=4)
        self.serve()
        result = self.piece("t-slow", 40)
        self.assertEqual((result["ended"], result["summary"]), ("limit", False))
        self.assertTrue(os.path.exists(parent) and os.path.exists(child), "The piece and its child did not both run")
        sizes = lambda: (os.path.getsize(parent), os.path.getsize(child))
        before = sizes()
        self.quiet(1.2, lambda: sizes() == before, "The piece or its child still ran after the limit")

    def test_serve_says_host_stopped_and_never_runs_a_piece_twice(self):
        self.script_entry("t-cut", self.noting("cut"), folder="run")
        kept = json.dumps({"name": "t-done", "exit": 0, "ended": "itself", "summary": True, "lines": []})
        self.write("root/out/t-done.json", kept)
        self.script_entry("t-done", self.noting("done"))
        self.script_entry("t-next", self.noting("next"))
        self.serve()
        cut = self.piece("t-cut")
        self.assertEqual((cut["ended"], cut["summary"], cut["passed"]), ("host stopped", False, 0))
        self.assertEqual(self.piece("t-next")["ended"], "itself")
        self.assertEqual(self.noted(), ["next start", "next end"])
        self.assertEqual(self.read("root/out/t-done.json"), kept, "A result was written over")

    def test_serve_stamps_the_proof_of_life_with_work_and_never_when_idle(self):
        alive = os.path.join(self.root, "alive")
        self.serve()
        self.until(lambda: os.path.exists(os.path.join(self.root, "out", "runner.txt")), "serve to start", 30)
        self.quiet(1.5, lambda: not os.path.exists(alive), "A serve with no work stamped the proof of life")
        self.script_entry("t-work", self.noting("work", go="go"))
        self.until(lambda: os.path.exists(alive), "the stamp while there is work", 30)
        self.flag_file("go")
        self.piece("t-work")  # The result is written after the last stamp.
        os.remove(alive)
        self.quiet(1.5, lambda: not os.path.exists(alive), "A serve with no work stamped the proof of life")

    def test_serve_file_piece_gets_the_trees_programs_and_is_not_run_without_one(self):
        for tree, programs in (("aaaaaaaa", HOST_PROGRAMS), ("bbbbbbbb", HOST_PROGRAMS[:3])):
            for name in programs:
                self.write("root/src/%s/target/dist/%s" % (tree, name), "made up\n")
            body = "param([string]$Case)\n"
            body += "".join('Write-Output "%s=$env:%s"\n' % (name, name) for name in VARIABLES)
            body += (
                "Add-Content -LiteralPath %s -Value \"ran $Case\"\nWrite-Output 'FAIL planted-failure'\n"
                "Write-Output 'SKIPPED planted-skip'\nWrite-Output '3 passed, 1 failed, 1 skipped'\nexit 1\n"
                % quoted(self.events)
            )
            self.write("root/src/%s/conformance/operator/test-x.ps1" % tree, body)
        for name, tree in (("t-a", "aaaaaaaa"), ("t-b", "bbbbbbbb")):
            self.entry(
                {
                    "name": name,
                    "kind": "file",
                    "slots": 1,
                    "limit": 60,
                    "tree": tree,
                    "file": "conformance/operator/test-x.ps1",
                    "args": ["-Case", "k*"],
                }
            )
        self.serve()
        good, bad = self.piece("t-a"), self.piece("t-b")
        self.assertEqual((good["exit"], good["ended"], good["summary"]), (1, "itself", True))
        self.assertEqual((good["passed"], good["failed"], good["skipped"]), (3, 1, 1))
        self.assertIn("FAIL planted-failure", good["lines"])
        self.assertIn("SKIPPED planted-skip", good["lines"])
        log = self.read("root/out/t-a.log")
        for variable, program in zip(VARIABLES, HOST_PROGRAMS, strict=True):
            self.assertIn("%s=%s" % (variable, os.path.join(self.root, "src/aaaaaaaa/target/dist", program)), log)
        self.assertEqual(self.noted(), ["ran k*"], "A piece ran with a program missing, or its arguments were lost")
        self.assertNotEqual(bad["exit"], 0)
        self.assertEqual((bad["passed"], bad["summary"]), (0, False))

    def test_say_gives_one_tags_results_and_counts(self):
        for name, folder in (
            ("t-q", "q"),
            ("tt-q", "q"),
            ("t-r", "run"),
            ("t-one", "out"),
            ("tt-two", "out"),
            ("t2-three", "out"),
        ):
            self.write("root/%s/%s.json" % (folder, name), json.dumps({"name": name, "ended": "itself"}))
        code, said = self.run_program(self.host_argv("say", "t"))
        self.assertEqual(code, 0, said)
        lines = [line for line in said.split("\n") if line.startswith("FLEET-JSON ")]
        self.assertEqual(len(lines), 1, said)
        document = json.loads(lines[0][len("FLEET-JSON ") :])
        self.assertEqual([one["name"] for one in document["results"]], ["t-one"])
        self.assertEqual((document["queued"], document["running"]), (1, 1))

    def test_say_stays_short_enough_for_the_relay_and_says_what_it_left_out(self):
        lines = ["FAIL %03d %s" % (n, "x" * 500) for n in range(200)]
        for n in range(60):
            self.write(
                "root/out/t-%02d.json" % n, json.dumps({"name": "t-%02d" % n, "ended": "itself", "lines": lines})
            )
        code, said = self.run_program(self.host_argv("say", "t"))
        self.assertEqual(code, 0, said[-300:])
        self.assertLess(len(said), 3000000, "The relay cuts such a line, and every result in it is lost")
        results = json.loads(said.split("FLEET-JSON ")[1])["results"]
        self.assertEqual(len(results), 60)
        self.assertEqual(results[0]["lines"][0], lines[0])
        self.assertRegex(results[0]["lines"][-1], r"And \d+ more lines, in the log")

    def test_say_waits_for_a_result_that_is_locked_and_names_one_that_is_broken(self):
        self.write("root/out/t-broken.json", "cut off")
        self.write("root/out/t-locked.json", "{}")
        os.chmod(self.path("root/out/t-locked.json"), 0)
        code, said = self.run_program(self.host_argv("say", "t"))
        self.assertEqual(code, 0, said)
        document = json.loads(said.split("FLEET-JSON ")[1])
        self.assertEqual([one["name"] for one in document["results"]], ["t-broken"])
        self.assertEqual(document["running"], 1, "A result that is there and is locked was given up")

    def test_tree_builds_one_commit_whole_and_never_takes_another_for_it(self):
        sha = "a1b2c3d4" + "0" * 32
        made_up = self.path("made-up.zip")
        self.program(
            "fake/pwsh",
            "#!/usr/bin/python3 -I\nimport re, shutil, sys\nassert %r in sys.argv[-1]\n"
            "shutil.copy(%r, re.search(\"-OutFile '([^']+)'\", sys.argv[-1])[1])\n"
            % ("/archive/" + sha + ".zip", made_up),
        )
        self.program(
            "fake/cargo",
            "#!/usr/bin/python3 -I\nimport os, sys\nassert sys.argv[1:] == ['xtask', 'dist']\n"
            "os.makedirs('target/dist')\nfor n in %r:\n    open('target/dist/' + n, 'w').write(n + open('x.txt').read())\n"
            "open(%r, 'a').write('built, warnings ' + os.environ.get('CARGO_BUILD_WARNINGS', 'as set') + '\\n')\n"
            % (HOST_PROGRAMS, self.events),
        )

        def tree(name, *more, sha=sha):
            return self.run_program(
                self.host_argv("tree", "--name", name, "--sha", sha, *more),
                env=self.env(PATH=self.path("fake") + ":/usr/bin:/bin"),
            )

        def archive(**files):
            with zipfile.ZipFile(made_up, "w") as z:
                for name, text in files.items():
                    z.writestr(name.replace("__", "/").replace("SHA", sha), text)

        archive(**{"agentspace-SHA__x.txt": "one\n"})
        code, said = tree("a1b2c3d4")
        self.assertEqual(code, 0, said)
        self.assertEqual(said.count(hashlib.sha256(b"agentspaceone\n").hexdigest().upper() + " agentspace\n"), 1, said)
        code, said = tree("a1b2c3d4")
        self.assertEqual((code, len(self.noted())), (0, 1), "A tree that is whole was built again")
        self.write("root/src/a1b2c3d4/target/dist/agentspace", "another program")
        code, said = tree("a1b2c3d4")
        self.assertEqual((code, len(self.noted())), (0, 2), "A program that is not the build's was kept")
        patch = self.write("p.patch", "--- a/x.txt\n+++ b/x.txt\n@@ -1 +1 @@\n-one\n+two\n")
        self.assertEqual(tree("a1b2c3d4", "--patch", patch)[0], 2, "A patched tree took the name of one that is not")
        code, said = tree("a1b2c3d4-p", "--patch", patch)
        self.assertEqual(code, 0, said)
        self.assertIn(hashlib.sha256(b"agentspacetwo\n").hexdigest().upper(), said)
        self.assertEqual(self.noted(), ["built, warnings as set"] * 2 + ["built, warnings allow"])
        self.assertEqual(tree("b1b2c3d4")[0], 2, "A tree took a name that is not its commit's")
        for bad in ("agentspace-SHA__..__up.txt", "agentspace-other__x.txt"):
            archive(**{bad: "x"})
            self.assertEqual(tree("a1b2c3d4-bad")[0], 2, bad)

    def make_room(self, free, folders, name="a1b2c3d4", held=""):
        """Runs `tree` for a tree that cannot be fetched, on a disk where each build folder takes 10 GB and `free` GB are
        left. `folders` gives each one's age in hours, and `held` one that a program has open. What it said, and what is
        left."""
        for folder, hours in folders.items():
            path = self.write("root/%s/file" % folder, "built")
            then = time.time() - hours * 3600
            os.utime(os.path.dirname(path), (then, then))
        self.program("fake/pwsh", "#!/bin/sh\nexit 1\n")
        count = "sum(n.startswith(('target-', 'clearing-')) for n in os.listdir(%r))" % self.root
        there = len(folders) + (0 if "target-" + name in folders else 1)
        wrapper = (
            "import os, runpy, shutil, sys, types\n"
            "shutil.disk_usage = lambda _: types.SimpleNamespace(free=(%d + 10 * (%d - %s)) * 2**30)\n"
            "rename = os.rename\n"
            "def refuse(a, b, **more):\n"
            "    if %r and str(a).endswith(%r):\n        raise PermissionError('held')\n"
            "    return rename(a, b, **more)\n"
            "os.rename = refuse\n"
            "sys.argv = sys.argv[1:]\nrunpy.run_path(sys.argv[0], run_name='__main__')\n"
        ) % (free, there, count, held, held)
        code, said = self.run_program(
            [PYTHON, "-I", "-c", wrapper, *self.host_argv("tree", "--name", name, "--sha", name + "0" * 32)[2:]],
            env=self.env(PATH=self.path("fake") + ":/usr/bin:/bin"),
        )
        left = sorted(n for n in os.listdir(self.root) if n.startswith(("target-", "clearing-")))
        for folder in left:
            shutil.rmtree(os.path.join(self.root, folder))
        return code, said, left

    def test_tree_clears_the_oldest_builds_until_there_is_room_and_none_that_a_run_uses(self):
        self.entry({"name": "a", "kind": "crates", "tree": "queued"})
        self.entry({"name": "b", "kind": "crates", "tree": "running-p"}, "run")
        self.write("root/q/broken.json", "{")
        ages = {"target-queued": 9, "target-running-p": 8, "target-old": 7, "target-older": 9, "target-new": 0.5}
        # None of the ones that are left MAY go, though there is still no room.
        code, said, left = self.make_room(20, ages)
        self.assertEqual(code, 1, said)
        self.assertEqual(left, ["target-a1b2c3d4", "target-new", "target-queued", "target-running-p"])
        first, second = said.index("Cleared target-older, 10 GB. C: has 30 GB free"), said.index("Cleared target-old, ")
        self.assertLess(first, second)
        # It ends as soon as there is room, and clears nothing when there is.
        self.assertEqual(self.make_room(50, ages)[2].count("target-old"), 1)
        self.assertNotIn("Cleared", self.make_room(60, ages)[1])
        # The tree's own folder stays, however old it is, and so does one that Windows does not let go.
        code, said, left = self.make_room(20, {"target-a1b2c3d4": 99, "target-old": 7, "target-held": 8}, held="held")
        self.assertEqual(left, ["target-a1b2c3d4", "target-held"], said)
        self.assertIn("target-held could not be cleared: PermissionError", said)
        # What a run left that was cut off goes first.
        self.assertEqual(self.make_room(70, {"clearing-old": 0})[2], ["target-a1b2c3d4"])
        code, said, left = self.make_room(5, {"target-new": 0})
        self.assertEqual((code, left), (2, ["target-a1b2c3d4", "target-new"]))
        self.assertIn("C: has only 5 GB free, and no old build is left to clear", said)


ENVS_TEST = r"""
#[test]
fn what_cargo_test_gives() {
    let get = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("unset {name}"));
    assert_eq!(get("CARGO_PKG_NAME"), "tiny");
    assert_eq!(get("CARGO_PKG_VERSION"), "1.2.3");
    assert_eq!(get("CARGO_PKG_VERSION_MAJOR"), "1");
    assert_eq!(get("CARGO_PKG_VERSION_MINOR"), "2");
    assert_eq!(get("CARGO_PKG_VERSION_PATCH"), "3");
    assert_eq!(get("CARGO_MANIFEST_DIR"), env!("CARGO_MANIFEST_DIR"));
    assert!(std::path::Path::new(&get("CARGO_MANIFEST_PATH")).ends_with("Cargo.toml"));
    assert!(std::path::Path::new(&get("CARGO")).is_file());
}

#[test]
fn runs_in_the_crates_folder() {
    assert_eq!(std::env::current_dir().unwrap(), std::path::Path::new(env!("CARGO_MANIFEST_DIR")));
}
"""


LIMIT_LIB = """const LIMIT: u32 = 3;

pub fn allowed(n: u32) -> bool {
    n < LIMIT
}

#[test]
fn three_is_too_many() {
    assert!(allowed(2) && !allowed(3), "planted-limit");
}

#[test]
fn no_word_on_warnings_is_given() {
    assert!(std::env::var_os("CARGO_BUILD_WARNINGS").is_none(), "warnings-allowed");
}
"""


def tiny_package(lab, folder, bad=True):
    """A cargo package with no dependencies: a unit test, two test programs, and with `bad` two that are not clean."""
    toml = '[package]\nname = "tiny"\nversion = "1.2.3"\nedition = "2021"\n\n[workspace]\n'
    if bad:
        toml += '\n[[test]]\nname = "silent"\nharness = false\n'
        lab.write(
            folder + "/tests/bad.rs",
            '#[test]\nfn fails() { panic!("planted-failure-words"); }\n#[test]\nfn passes() {}\n',
        )
        lab.write(folder + "/tests/silent.rs", "fn main() {}\n")
    lab.write(folder + "/Cargo.toml", toml)
    lab.write(folder + "/Cargo.lock", 'version = 4\n\n[[package]]\nname = "tiny"\nversion = "1.2.3"\n')
    lab.write(folder + "/src/lib.rs", "#[test]\nfn unit() {}\n")
    lab.write(folder + "/tests/envs.rs", ENVS_TEST)


def toolchain_env(lab, **more):
    """For a program that runs cargo. HOME is kept: AGENTS.md says that a toolchain program MUST NOT run under a moved
    home. agentspace-touch is left off PATH, so no real proof file is stamped."""
    cargo = shutil.which("cargo")
    lab.assertIsNotNone(cargo, "cargo is not on PATH")
    for name in ("HOME", "CARGO_HOME", "RUSTUP_HOME"):
        if name in os.environ:
            more.setdefault(name, os.environ[name])
    assert cargo
    env = lab.env(PATH=os.path.dirname(cargo) + ":/usr/bin:/bin", **more)
    env.pop("USERPROFILE")
    return env


class Crates(Lab):
    def crates(self, *more):
        out = self.path("crates.json")
        code, said = self.run_program(
            [
                PYTHON,
                "-I",
                os.path.join(LIVE, "windows-fleet-host.py"),
                "crates",
                "--tree",
                self.path("pkg"),
                "--target",
                self.path("target"),
                "--out",
                out,
                *more,
            ],
            env=toolchain_env(self),
            seconds=150,
        )
        return code, said, json.loads(self.read(out))

    def test_crates_counts_each_program_once_gives_cargos_variables_and_names_a_failure(self):
        tiny_package(self, "pkg")
        code, said, document = self.crates()
        self.assertEqual(code, 1, said)
        names = [one["name"] for one in document["programs"]]
        self.assertEqual(len(names), 4, names)
        self.assertEqual(len(set(names)), 4, "A program was counted twice")
        self.assertEqual((document["passed"], document["failed"], document["summary"]), (4, 1, False), said)
        self.assertIn("planted-failure-words", said, "A failure's own words are not given")
        self.assertRegex(said, r"silent.*no `test result:` line")
        self.assertIn("4 passed, 1 failed", said)
        code, said, document = self.crates("-p", "tiny", "--test", "envs")
        self.assertEqual(code, 0, said)
        self.assertEqual((document["passed"], document["failed"], document["summary"]), (2, 0, True), said)

    def test_split_uses_the_same_times_on_all_hosts_and_keeps_new_programs(self):
        tiny_package(self, "pkg", bad=False)
        self.write("pkg/tests/new.rs", "#[test] fn new_test() {}")
        seen = []
        for index in range(3):
            self.write("split.json", json.dumps({"shard": [index, 3], "durations": {"tiny/envs": 10}}))
            code, said, doc = self.crates("--split", self.path("split.json"))
            self.assertEqual(code, 0, said)
            self.assertEqual(doc["inventory"], ["tiny/envs", "tiny/new", "tiny/tiny (lib)"])
            seen.extend(p["name"] for p in doc["programs"])
        self.assertEqual(seen, ["tiny/envs", "tiny/new", "tiny/tiny (lib)"])

    def test_plant_a_warning_stops_a_build_but_not_that_of_a_patched_tree(self):
        """With a real cargo and settings that deny warnings, by `tree` and then `crates`, as serve runs them."""
        root, plain, warns = self.path("root"), "a1b2c3d4" + "0" * 32, "a1b2c3d4" + "1" * 32
        self.program(
            "fake/pwsh",
            "#!/usr/bin/python3 -I\nimport re, shutil, sys\nsha = re.search('archive/([0-9a-f]+)', sys.argv[-1])[1]\n"
            "shutil.copy(%r + '/' + sha, re.search(\"-OutFile '([^']+)'\", sys.argv[-1])[1])\n" % self.lab,
        )
        files = {
            ".cargo/config.toml": '[build]\nwarnings = "deny"\n\n[alias]\nxtask = "run --"\n',
            "Cargo.toml": '[package]\nname = "tiny"\nversion = "1.2.3"\nedition = "2024"\n\n[workspace]\n',
            "Cargo.lock": 'version = 4\n\n[[package]]\nname = "tiny"\nversion = "1.2.3"\n',
            "src/main.rs": 'fn main() {\n    std::fs::create_dir_all("target/dist").unwrap();\n    for name in %s {\n'
            '        std::fs::write(format!("target/dist/{name}"), name).unwrap();\n    }\n}\n'
            % json.dumps(HOST_PROGRAMS),
            "src/lib.rs": LIMIT_LIB,
        }
        for sha, library in ((plain, LIMIT_LIB), (warns, LIMIT_LIB.replace("n < LIMIT", "n < 5"))):
            with zipfile.ZipFile(self.path(sha), "w") as z:
                for name, text in (files | {"src/lib.rs": library}).items():
                    z.writestr(f"agentspace-{sha}/{name}", text)
        patch = self.write(
            "p.patch",
            "--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -3,3 +3,3 @@\n pub fn allowed(n: u32) -> bool {\n"
            "-    n < LIMIT\n+    n < 5\n }\n",
        )
        env = toolchain_env(self)
        env["PATH"] = self.path("fake") + ":" + env["PATH"]

        def run(command, *args):
            return self.run_program(
                [PYTHON, "-I", os.path.join(LIVE, "windows-fleet-host.py"), "--root", root, command, *args],
                env=env,
                seconds=150,
            )

        def crates(name):
            out = self.path(name + "-crates.json")
            code, said = run(
                "crates", "--tree", root + "/src/" + name, "--target", root + "/target-" + name, "--out", out
            )
            return code, said, json.loads(self.read(out))

        code, said = run("tree", "--name", "a1b2c3d4", "--sha", plain)
        self.assertEqual(code, 0, said)
        code, said, document = crates("a1b2c3d4")
        self.assertEqual((code, document["passed"], document["failed"]), (0, 2, 0), said)
        # The same text as the patch makes: so the patch does leave a warning, which `allow` keeps out of its log.
        code, said = run("tree", "--name", "a1b2c3d4-warns", "--sha", warns)
        self.assertEqual(code, 1, said)
        self.assertIn(
            "constant `LIMIT` is never used", said, "A tree with no patch was built though the compiler warned"
        )
        code, said = run("tree", "--name", "a1b2c3d4-p", "--sha", plain, "--patch", patch)
        self.assertEqual(code, 0, said)
        code, said, document = crates("a1b2c3d4-p")
        self.assertEqual((code, document["passed"], document["failed"], document["summary"]), (1, 0, 2, True), said)
        self.assertIn("planted-limit", said, "The patched tree's test did not fail by its own words")
        self.assertIn(
            "warnings-allowed", said, "A test of a patched tree that starts cargo itself is stopped by a warning"
        )


CUT_FILE = "conformance/operator/test-cut.ps1"
CUT_TEXT = """param([string]$Case)
Invoke-Case 'alpha-one' {}
Invoke-Case 'Beta-two' {}
Get-Selected 'gamma-three'
Add-Result -Id 'delta-four'
"""
CUT_ROW: dict[str, Any] = {"flag": "-Case", "parts": ["a*", "b*", "g*", "d*"], "whole": 12}
PLAIN_FILES = (
    "conformance/operator/test-clean.ps1",
    "conformance/lease-cli/test-lease.ps1",
    "conformance/keeper/test-keep.ps1",
    "conformance/schemas/test-schema.ps1",
    "box/windows/tests/test-box.ps1",
)
BAD_FILES = tuple(
    "conformance/operator/test-bad-%s.ps1" % n
    for n in ("fail", "skipped", "exit", "summary", "missing", "limit", "stopped", "none")
)
BAD_RULES = [
    ["test-bad-fail", {"failed": 1, "exit": 1, "lines": ["FAIL planted-%02d" % n for n in range(20)]}],
    ["test-bad-skipped", {"skipped": 1, "lines": ["SKIPPED planted-skip", "Not run: planted-on-request"]}],
    ["test-bad-exit", {"exit": 7}],
    ["test-bad-summary", {"summary": False, "passed": 0}],
    ["test-bad-missing", {"vanish": True}],
    ["test-bad-limit", {"ended": "limit", "exit": 1, "summary": False, "passed": 0}],
    ["test-bad-stopped", {"ended": "host stopped", "exit": None, "summary": False, "passed": 0}],
    ["test-bad-none", {"passed": 0}],
]


class Repo(Lab):
    """A checkout with a bare origin, and the fleet's relay with fake hosts behind it."""

    def git(self, *args, at=None):
        done = subprocess.run(
            [
                "/usr/bin/git",
                "-C",
                at or self.path("repo"),
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "init.defaultBranch=main",
                *args,
            ],
            capture_output=True,
            stdin=subprocess.DEVNULL,
            env={
                "PATH": "/usr/bin:/bin",
                "HOME": self.home,
                "GIT_CONFIG_GLOBAL": "/dev/null",
                "GIT_CONFIG_NOSYSTEM": "1",
            },
        )
        self.assertEqual(done.returncode, 0, "git %s: %s" % (args[0], done.stderr.decode()[-500:]))
        return done.stdout.decode().strip()

    def table(self, **row):
        return json.dumps({"seconds": {"crates": 375, CUT_FILE: 100}, "cut": {CUT_FILE: dict(CUT_ROW, **row)}})

    def commit_files(self, files, push=True, message="made up"):
        for name, text in files.items():
            self.write("repo/" + name, text)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", message)
        if push:
            self.git("push", "-q", "origin", "main")
        return self.git("rev-parse", "HEAD")

    def make_repo(self):
        self.git("init", "-q", "--bare", self.path("origin.git"), at=self.lab)
        self.git("init", "-q", self.path("repo"), at=self.lab)
        self.git("remote", "add", "origin", self.path("origin.git"))
        files = dict.fromkeys(PLAIN_FILES + BAD_FILES, "Write-Output 'made up'\n")
        files[CUT_FILE] = CUT_TEXT
        files["scripts/live/windows-fleet-parts.json"] = self.table()
        return self.commit_files(files)

    def setUp(self):
        super().setUp()
        self.configure(fakehost=True, host_program=os.path.join(LIVE, "windows-fleet-host.py"))
        self.sha = self.make_repo()

    def run_argv(self, *args):
        return [
            PYTHON,
            os.path.join(self.programs, "windows-fleet-run.py"),
            "--spool",
            self.spool,
            "--repo",
            self.path("repo"),
            *args,
        ]

    programs = LIVE

    def ec2(self, *args, seconds=90, text=None):
        return self.run_program(
            self.run_argv(*args), env=self.env(PATH=self.path("tools") + ":/usr/bin:/bin"), text=text, seconds=seconds
        )

    def up(self, hosts=None):
        if hosts is None:
            hosts = {11: "set up", 12: "set up"}
        return self.relay(self.fleet(hosts), feed=FEED_REAL)

    def queued(self):
        return self.lines("queued.jsonl")

    def check(self, items, tag="t1", hosts="11-12", sha=None, more=(), seconds=90):
        listed = self.write("list-%s.txt" % tag, "# A list\n" + "\n".join(items) + "\n")
        return self.ec2("check", hosts, "--at", sha or self.sha, "--tag", tag, "--list", listed, *more, seconds=seconds)

    def report_of(self, tag):
        return self.read("spool/runs/%s/report.md" % tag)

    def plan_of(self, tag):
        return json.loads(self.read("spool/runs/%s/plan.json" % tag))

    def nothing_queued(self, tag=None):
        for folder in ("jobs", "taken"):
            path = os.path.join(self.spool, folder)
            found = list(os.listdir(path)) if os.path.isdir(path) else []
            self.assertEqual(found, [], "A refused command left a job")
        if tag:
            self.assertFalse(os.path.exists(os.path.join(self.spool, "runs", tag)), "A refused command made a run")


def section(report, title):
    """The lines under `title`, to the next title or the verdict."""
    found, inside = [], False
    for line in report.split("\n"):
        if line.strip() == title:
            inside = True
        elif inside and (line.startswith("**Verdict") or line in ("Not clean:", "No result:", "Not run by default:")):
            break
        elif inside:
            found.append(line)
    return "\n".join(found)


def missing_piece_problem(report, code, file):
    """What is wrong with the report of a run whose one fault is that `file` has no result. None when nothing is."""
    if "**Verdict: NOT CLEAN: 1 of 2 pieces.**" not in report:
        return "The verdict counts the missing piece as clean"
    if file not in section(report, "No result:"):
        return "The piece with no result is not named"
    if code == 0:
        return "The exit says clean"
    return None


class Check(Repo):
    def test_check_requests_one_private_shell_for_the_build_and_all_pieces(self):
        self.up()
        code, said = self.check(["crates", PLAIN_FILES[0]], more=("--powershell", "7.7.0", "c" * 64))
        self.assertEqual(code, 0, said)
        wanted = ["7.7.0", "c" * 64, self.plan_of("t1")["run"]]
        entries = [row["entry"] for row in self.queued()]
        self.assertCountEqual([entry["kind"] for entry in entries], ["tree", "tree", "crates", "file"])
        for entry in entries:
            self.assertEqual(entry["pwsh_pin"], wanted)

    def test_check_a_clean_run_of_the_whole_list_says_clean(self):
        self.up()
        # The whole list: every test file of the five folders, the cut one in its parts, and the crates.
        code, said = self.ec2("check", "11-12", "--at", self.sha, "--tag", "clean-1")
        self.assertEqual(code, 0, said)
        pieces = self.plan_of("clean-1")["pieces"]
        self.assertEqual(
            sorted({one.get("file", one["kind"]) for one in pieces}),
            sorted([*PLAIN_FILES, *BAD_FILES, CUT_FILE, "crates"]),
        )
        self.assertEqual(len(pieces), len(PLAIN_FILES) + len(BAD_FILES) + 4 + 1)
        # A shorter list, read from a file.
        items = [*PLAIN_FILES, CUT_FILE, "crates"]
        code, said = self.check(items, tag="clean-2")
        self.assertEqual(code, 0, said)
        report = self.report_of("clean-2")
        self.assertTrue(report.startswith("**Windows check of %s**" % self.sha), report[:200])
        self.assertTrue(report.rstrip().endswith("**Verdict: clean.**"), report[-400:])
        self.assertIn("plain local user", report)
        self.assertIn("2 Windows test hosts", report)
        self.assertIn("`clean-2`", report)
        self.assertNotIn("Not clean:", report)
        self.assertNotIn("No result:", report)
        self.assertRegex(report, r"\| `conformance/operator` \| 2 \| 5 \| 15 \| 0 \| 0 \|")
        self.assertRegex(report, r"\| `box/windows/tests` \| 1 \| 1 \| 3 \| 0 \| 0 \|")
        self.assertRegex(report, r"(?m)^\|[^|]*\| 1 \| 2 \| 0 \| 1 \|$")
        for name in (b"agentspace", b"keeper"):
            self.assertIn(hashlib.sha256(name).hexdigest().upper(), report)
        queued = [one for one in self.queued() if one["entry"]["kind"] != "tree" and one["name"].startswith("clean-2-")]
        self.assertEqual(len(queued), 10, "Five plain files, four parts and crates")
        self.assertTrue(all(one["planned"] for one in queued), "A piece was queued before plan.json named it")
        parts = sorted(one["entry"]["args"][1] for one in queued if one["entry"].get("file") == CUT_FILE)
        self.assertEqual(parts, ["a*", "b*", "d*", "g*"])
        code, said = self.ec2("report", "clean-2", "--out", self.path("again.md"))
        self.assertEqual(code, 0, said)
        self.assertIn("**Verdict: clean.**", self.read("again.md"))
        self.assertTrue(json.loads(self.read("spool/runs/clean-2/results.json"))["results"])

    def test_whole_workspace_runs_once_per_round_and_reports_lost_or_duplicate_programs(self):
        self.up({11: "set up", 12: "set up", 13: "set up"})
        code, said = self.check(["crates"], hosts="11-13", more=("--times", "2"))
        self.assertEqual(code, 0, said)
        pieces = self.plan_of("t1")["pieces"]
        self.assertEqual(len(pieces), 6)
        for again in range(2):
            round_pieces = [p for p in pieces if p["again"] == again]
            self.assertEqual(len({p["host"] for p in round_pieces}), 3)
            self.assertEqual([p["shard"][0] for p in round_pieces], [0, 1, 2])
        results = "spool/runs/t1/results.json"
        saved = json.loads(self.read(results))
        for key, value in (("exit", 1), ("late", True), ("failed", 1), ("passed", 0), ("ignored", 0)):
            changed = json.loads(json.dumps(saved))
            changed["results"][pieces[0]["name"]]["programs"][0][key] = value
            self.write(results, json.dumps(changed))
            code, said = self.ec2("report", "t1")
            self.assertEqual(code, 1, f"Contradictory {key} accepted: {said}")
        saved["results"][pieces[0]["name"]]["programs"][0]["name"] = "tiny/part1"
        self.write(results, json.dumps(saved))
        code, said = self.ec2("report", "t1")
        self.assertEqual(code, 1, said)
        self.assertIn("tiny/part0 ran 0 times", said)
        self.assertIn("tiny/part1 ran 2 times", said)

    def test_check_each_kind_of_bad_piece_makes_the_run_not_clean_and_is_named(self):
        self.up()
        self.configure(
            results=BAD_RULES
            + [
                [
                    "crates",
                    {
                        "exit": 1,
                        "summary": False,
                        "programs": [
                            {"name": "tiny/silent", "exit": 0, "passed": 0, "failed": 0, "ignored": 0, "result": False}
                        ],
                    },
                ]
            ]
        )
        code, said = self.check([*PLAIN_FILES, *BAD_FILES, "crates"])
        self.assertEqual(code, 1, said)
        report = self.report_of("t1")
        not_clean, missing = section(report, "Not clean:"), section(report, "No result:")
        for file in BAD_FILES:
            where = missing if "missing" in file else not_clean
            self.assertIn(file, where, "Not named: " + file)
        self.assertIn("`crates`", not_clean, "A program with no `test result:` line is not named as not clean")
        for file in PLAIN_FILES:
            self.assertNotIn(file, not_clean + missing, "A clean piece is named")
        self.assertIn("**Verdict: NOT CLEAN: 9 of 14 pieces.**", report)
        self.assertNotIn("Verdict: clean", report)
        shown = len(re.findall(r"FAIL planted-\d\d", report))
        self.assertTrue(1 <= shown <= 15, "%d lines of one piece are shown" % shown)
        self.assertIn("Not run: planted-on-request", section(report, "Not run by default:"))
        # Nine operator pieces, four of them with 3 passed: nothing is counted for a piece with no result.
        self.assertRegex(report, r"\| `conformance/operator` \| 8 of 9 \| 8 of 9 \| 12 \| 1 \| 1 \|")
        for name in ("fail", "limit", "stopped"):
            piece = next(
                one["name"] for one in self.plan_of("t1")["pieces"] if "test-bad-" + name in one.get("file", "")
            )
            self.assertTrue(
                os.path.isfile(os.path.join(self.spool, "runs/t1/logs", piece + ".log")),
                "A piece that is not clean has no log: " + name,
            )

    def one_piece_missing(self, tag):
        self.configure(results=[["test-bad-missing", {"vanish": True}]])
        code, _said = self.check([PLAIN_FILES[0], "conformance/operator/test-bad-missing.ps1"], tag=tag)
        return self.report_of(tag), code

    def test_check_a_report_never_counts_a_missing_piece(self):
        self.up()
        report, code = self.one_piece_missing("m1")
        self.assertIsNone(missing_piece_problem(report, code, "test-bad-missing.ps1"), report)

    def test_plant_a_report_that_counts_a_missing_piece_is_caught(self):
        self.programs = self.plant("windows-fleet-run.py", "for p in bad + missing}", "for p in bad}")
        self.up()
        report, code = self.one_piece_missing("m2")
        self.assertIsNotNone(
            missing_piece_problem(report, code, "test-bad-missing.ps1"),
            "The check of a missing piece passes on a program that counts it",
        )

    def test_check_parts_that_do_not_add_up_are_not_clean(self):
        self.up()
        self.configure(results=[["-Case b*", {"passed": 2}]])
        code, said = self.check([CUT_FILE, PLAIN_FILES[0]])
        self.assertEqual(code, 1, said)
        report = self.report_of("t1")
        self.assertIn("Does not add up: its parts give 11 results, the whole file 12", section(report, "Not clean:"))
        self.assertIn(CUT_FILE, section(report, "Not clean:"))
        self.assertIn("**Verdict: NOT CLEAN: 4 of 5 pieces.**", report)
        self.configure(results=[["-Case b*", {"vanish": True}]])
        code, said = self.check([CUT_FILE, PLAIN_FILES[0]], tag="t2")
        self.assertEqual(code, 1, said)
        report = self.report_of("t2")
        self.assertIn("-Case b*", section(report, "No result:"))
        self.assertIn("**Verdict: NOT CLEAN: 1 of 5 pieces.**", report)

    def test_check_a_list_that_never_ends_is_exit_3_and_names_every_piece_without_a_result(self):
        self.up()
        self.configure(results=[["test-bad-", {"queued_for_ever": True}]])
        code, said = self.check([PLAIN_FILES[0], BAD_FILES[0], BAD_FILES[1]], more=("--minutes", "0.1"), seconds=60)
        self.assertEqual(code, 3, said)
        report = self.report_of("t1")
        for file in BAD_FILES[:2]:
            self.assertIn(file, section(report, "No result:"))
        self.assertIn("**Verdict: NOT CLEAN: 2 of 3 pieces.**", report)

    def test_check_says_what_a_host_cleared(self):
        self.up()
        self.configure(cleared=["Cleared target-0a1b2c3d, 9 GB. C: has 62 GB free"])
        code, said = self.check([PLAIN_FILES[0]])
        self.assertEqual(code, 0, said)
        for host in (11, 12):
            self.assertIn("%d: Cleared target-0a1b2c3d, 9 GB. C: has 62 GB free\n" % host, said)

    def test_check_no_wait_then_wait_and_hosts_that_built_differently(self):
        self.up()
        self.configure(own_hashes=True)
        code, said = self.check([*PLAIN_FILES], more=("--no-wait",))
        self.assertEqual(code, 0, said)
        self.assertFalse(os.path.exists(os.path.join(self.spool, "runs/t1/results.json")))
        code, said = self.ec2("wait", "t1")
        self.assertEqual(code, 0, said)
        report = self.report_of("t1")
        self.assertIn("**Verdict: clean.**", report)
        self.assertRegex(report, r"(?i)`agentspace-keeper\.exe`.*each host built its own")
        self.assertRegex(report, "`agentspace.exe`: `%s`" % hashlib.sha256(b"agentspace").hexdigest().upper())

    def test_wait_again_keeps_what_it_has_and_adds_what_came(self):
        self.up()
        self.configure(results=[["test-bad-", {"queued_for_ever": True}]])
        code, said = self.check([PLAIN_FILES[0], BAD_FILES[0]], hosts="11", more=("--minutes", "0.02"))
        self.assertEqual(code, 3, said)
        out = os.path.join(self.path("stand/hosts"), project(11), "out")
        done, late = [one["name"] for one in sorted(self.plan_of("t1")["pieces"], key=lambda one: "bad" in one["file"])]
        os.remove(os.path.join(out, done + ".json"))  # As when the host is another one by now, or asleep.
        code, said = self.ec2("wait", "t1", "--minutes", "0.02")
        self.assertEqual(code, 3, said)
        self.assertIn("**Verdict: NOT CLEAN: 1 of 2 pieces.**", self.report_of("t1"), "A second look lost a result")
        plan = self.plan_of("t1")
        os.remove(os.path.join(self.path("stand/hosts"), project(11), "q", late + ".json"))
        self.write(
            os.path.join(out, late + ".json"),
            json.dumps(
                {
                    "name": late,
                    "run": plan["run"],
                    "exit": 0,
                    "ended": "itself",
                    "summary": True,
                    "passed": 1,
                    "failed": 0,
                    "skipped": 0,
                }
            ),
        )
        code, said = self.ec2("wait", "t1")
        self.assertEqual(code, 0, said)

    def test_check_a_tag_used_on_a_host_is_not_queued_over(self):
        self.up()
        code, said = self.check(PLAIN_FILES[:2])
        self.assertEqual(code, 0, said)
        kept = self.read("stand/hosts/%s/out/%s.json" % (project(11), self.plan_of("t1")["pieces"][0]["name"]))
        shutil.rmtree(os.path.join(self.spool, "runs", "t1"))
        self.configure(results=[["file", {"failed": 1, "exit": 1}]])
        code, said = self.check(PLAIN_FILES[:2])
        self.assertNotEqual(code, 0, said)
        self.assertEqual(
            self.read("stand/hosts/%s/out/%s.json" % (project(11), self.plan_of("t1")["pieces"][0]["name"])),
            kept,
            "A result on a host was written over",
        )

    def test_every_script_that_goes_to_a_host_is_sound_powershell(self):
        # The fake hosts do not run these scripts, so pwsh at least reads each one.
        self.up()
        self.configure(results=[["test-clean", {"failed": 1, "exit": 1}]])
        code, said = self.check(PLAIN_FILES[:1])
        self.assertEqual(code, 1, said)
        encoded = [part for one in self.calls("ssh") for part in " ".join(one["args"]).split("-EncodedCommand ")[1:]]
        self.assertTrue(encoded, "No bootstrap was seen")
        self.write("stand/raw/bootstrap.ps1", base64.b64decode(encoded[0].split()[0]).decode("utf-16-le"))
        for name in ("windows-fleet-tools.ps1", "windows-fleet-user.ps1"):
            shutil.copy(os.path.join(LIVE, name), self.path("stand/raw/" + name))
        scripts = os.listdir(self.path("stand/raw"))
        self.assertGreaterEqual(len(scripts), 3 + 4, "Not the bootstrap, the two set-up scripts and the run's four")
        reader = self.write(
            "parse.ps1",
            "param($Folder)\nforeach ($f in Get-ChildItem -LiteralPath $Folder -File) {\n"
            "  $errors = $null\n  [void][System.Management.Automation.Language.Parser]::ParseFile("
            "$f.FullName, [ref]$null, [ref]$errors)\n"
            "  if ($errors) { \"BAD $($f.Name): $($errors[0].Message)\" }\n}\n'READ'\n",
        )
        code, said = self.run_program(
            [PWSH, "-NoProfile", "-NonInteractive", "-File", reader, self.path("stand/raw")],
            env=self.env(PATH="/usr/bin:/bin"),
        )
        self.assertEqual((code, said.split()), (0, ["READ"]), said)

    def test_a_host_keeps_the_right_python_and_takes_no_other(self):
        """The two lines of `ready` themselves, over what a host can have in python.txt."""
        with open(os.path.join(LIVE, "windows-fleet-run.py"), encoding="utf-8") as f:
            lines = f.read().splitlines()
        lines = [one for one in lines if one.startswith(("$pythonVersion=", "if ($python -notmatch"))]
        self.assertEqual(len(lines), 2, lines)
        wanted = lines[0].split("'")[1]
        for name, kept in (
            (f"cpython-{wanted}-windows-x86_64-none", True),
            (f"cpython-{wanted}.3-windows-x86_64-none", True),
            ("cpython-3.13-windows-x86_64-none", False),
            (f"cpython-{wanted}0-windows-x86_64-none", False),
            ("", False),
        ):
            python = f"C:\\t\\python\\{name}\\python.exe" if name else ""
            text = (
                f"Set-StrictMode -Version Latest; $python='{python}'\n" + "\n".join(lines) + '\n"KEPT $([bool]$python)"'
            )
            code, said = self.run_program(
                [PWSH, "-NoProfile", "-NonInteractive", "-Command", text], env=self.env(PATH="/usr/bin:/bin")
            )
            self.assertEqual((code, said.split()), (0, ["KEPT", str(kept)]), name)

    def test_prove_compares_whole_and_parts(self):
        self.up()
        lines = ["PASS %s" % n for n in ("alpha-one", "Beta-two", "gamma-three", "delta-four")]
        logs = [["-Case %s" % part, line + "\n"] for part, line in zip(CUT_ROW["parts"], lines, strict=True)]
        logs.append(["test-cut.ps1", "\n".join(reversed(lines)) + "\n"])
        self.configure(logs=logs)
        code, said = self.ec2("prove", "11-12", "--at", self.sha, "--tag", "p1", CUT_FILE)
        self.assertEqual(code, 0, said)
        self.assertRegex(self.report_of("p1"), r'"whole":\s*4\b')
        logs[0][1] = "FAIL alpha-one\n"
        self.configure(logs=logs)
        code, said = self.ec2("prove", "11-12", "--at", self.sha, "--tag", "p2", CUT_FILE)
        self.assertEqual(code, 1, said)
        self.assertIn("NOT THE SAME", self.report_of("p2"))


class CheckRefusals(Repo):
    """Each is exit 2 before anything is queued. No relay runs, so a program that goes on would hang and fail here."""

    def refused(self, *args, tag=None):
        code, said = self.ec2(*args, seconds=30)
        self.assertEqual(code, 2, said)
        self.nothing_queued(tag)
        self.assertEqual(self.calls("ssh"), [])
        return said

    def checks(self, items, sha=None, tag="t1"):
        listed = self.write("list.txt", "\n".join(items) + "\n")
        return ("check", "11", "--at", sha or self.sha, "--tag", tag, "--list", listed)

    def test_refusal_a_commit_that_is_not_pushed(self):
        local = self.commit_files({"new.txt": "local\n"}, push=False)
        said = self.refused(*self.checks(PLAIN_FILES[:1], sha=local), tag="t1")
        self.assertIn("not pushed", said)
        self.assertIn("not pushed", self.refused("head", "11", "--at", local))
        self.refused(*self.checks(PLAIN_FILES[:1], sha="0" * 40), tag="t1")
        self.git("push", "-q", "origin", "main")
        self.up()
        code, said = self.ec2(*self.checks(PLAIN_FILES[:1], sha=local))
        self.assertEqual(code, 0, said)

    def test_refusal_no_commit_is_pushed_only_to_a_local_branch_and_a_fetch_is_made(self):
        # A commit that another clone pushed is on a branch of origin once this checkout fetches.
        self.git("clone", "-q", self.path("origin.git"), self.path("other"), at=self.lab)
        self.write("other/new.txt", "pushed from elsewhere\n")
        self.git("add", "-A", at=self.path("other"))
        self.git("commit", "-q", "-m", "elsewhere", at=self.path("other"))
        self.git("push", "-q", "origin", "HEAD:refs/heads/elsewhere", at=self.path("other"))
        theirs = self.git("rev-parse", "HEAD", at=self.path("other"))
        self.up()
        code, said = self.ec2(*self.checks(PLAIN_FILES[:1], sha=theirs))
        self.assertEqual(code, 0, said)

    def test_refusal_a_tag_used_before_and_a_tag_of_another_shape(self):
        kept = self.write("spool/runs/t1/report.md", "the evidence\n")
        self.refused(*self.checks(PLAIN_FILES[:1]))
        self.assertEqual(os.listdir(os.path.dirname(kept)), ["report.md"])
        self.assertEqual(self.read(kept), "the evidence\n")
        for tag in ("Bad", "a_b", "x" * 41, "../up", "main-202612281530"):  # The mask takes 12 digits for an account.
            self.refused(*self.checks(PLAIN_FILES[:1], tag=tag))
        self.up()
        code, said = self.ec2(*self.checks(PLAIN_FILES[:1], tag="x" * 40))
        self.assertEqual(code, 0, said)

    def test_refusal_a_list_line_that_matches_nothing(self):
        self.write("repo/conformance/operator/test-only-here.ps1", "not committed\n")
        for line in (
            "conformance/operator/nothing-*",
            "conformance/operator/test-only-here.ps1",
            "conformance/operator/test-clean.ps1x",
        ):
            self.refused(*self.checks([PLAIN_FILES[0], line]), tag="t1")
        self.refused(*self.checks(["# Nothing but a comment"]), tag="t1")
        self.refused("check", "11", "--at", self.sha, "--tag", "t1", "--list", self.path("no-such-list"), tag="t1")
        self.refused("prove", "11", "--at", self.sha, "--tag", "t1", "crates", tag="t1")
        self.up()
        # A path, a pattern, a path with arguments and a comment are each sound.
        code, said = self.ec2(
            *self.checks(
                ["# one", PLAIN_FILES[1], "conformance/keeper/*  # two", "conformance/operator/test-cut.ps1 -Case g*"]
            )
        )
        self.assertEqual(code, 0, said)
        pieces = self.plan_of("t1")["pieces"]
        self.assertEqual(
            sorted((one["file"], " ".join(one["args"])) for one in pieces),
            sorted([(PLAIN_FILES[1], ""), (PLAIN_FILES[2], ""), (CUT_FILE, "-Case g*")]),
        )

    def test_box_parts_catch_a_new_case_starting_with_a_number(self):
        table = "scripts/live/windows-fleet-parts.json"
        with open(os.path.join(REPO, table), encoding="utf-8") as handle:
            cuts = json.load(handle)["cut"]
        for script in ("desktop", "setup"):
            file = f"box/windows/tests/test-agentspace-{script}.ps1"
            with open(os.path.join(REPO, file), encoding="utf-8") as handle:
                files = {file: handle.read(), table: json.dumps({"cut": {file: cuts[file]}})}
            sha = self.commit_files(files, message="The existing cases")
            code, said = self.ec2("parts", "--at", sha, seconds=30)
            self.assertEqual(code, 0, said)
            files[file] += "\nTest-WtCase '2nd boot' { throw 'Unselected' }\n"
            sha = self.commit_files(files, message="A case outside every part")
            code, said = self.ec2("parts", "--at", sha, seconds=30)
            self.assertEqual(code, 2, said)
            self.assertIn("2nd boot", said)

    def test_refusal_a_parts_table_that_misses_a_case_or_picks_one_twice(self):
        wrong = {
            "Misses a case": (["a*", "b*", "g*"], "delta-four"),
            "Picks one twice": (["a*", "b*", "g*", "d*", "*-two"], "Beta-two"),
            "Has a part that picks nothing": (["a*", "b*", "g*", "d*", "z*"], "z*"),
            "Has other seconds than parts": (["a*", "b*", "g*", "[d]*"], "seconds"),
        }
        for why, (parts, named) in wrong.items():
            more = {"seconds": [1, 2]} if named == "seconds" else {}
            sha = self.commit_files(
                {"scripts/live/windows-fleet-parts.json": self.table(parts=parts, **more)}, message=why
            )
            code, said = self.ec2("parts", "--at", sha, seconds=30)
            self.assertEqual(code, 2, why + ": " + said)
            self.assertIn(named, said, why)
            said = self.refused(*self.checks([CUT_FILE], sha=sha), tag="t1")
            self.assertIn(named, said, why)
        for why, row in {
            "Sound": {"parts": ["a*", "b*", "g*", "d*"]},
            "Sound, with a case on request": {"parts": ["a*", "b*", "g*"], "on_request": ["delta-four"]},
        }.items():
            sha = self.commit_files({"scripts/live/windows-fleet-parts.json": self.table(**row)}, message=why)
            code, said = self.ec2("parts", "--at", sha, seconds=30)
            self.assertEqual(code, 0, why + ": " + said)


class Here(Lab):
    def here(self, sha, name, *more):
        env = toolchain_env(self, HEAVY_GATE_DIR=self.path("gate"))
        return self.run_program(
            [
                PYTHON,
                os.path.join(LIVE, "windows-fleet-run.py"),
                "--spool",
                self.spool,
                "--repo",
                self.path("repo"),
                "here",
                "--at",
                sha,
                "--out",
                self.path("out"),
                "--name",
                name,
                *more,
            ],
            env=env,
            seconds=150,
        )

    git = Repo.git

    def test_here_builds_an_extraction_through_the_heavy_gate_and_deletes_it(self):
        self.git("init", "-q", self.path("repo"), at=self.lab)
        tiny_package(self, "repo", bad=False)
        shutil.copy(os.path.join(REPO, "scripts", "heavy-gate.sh"), self.write("repo/scripts/heavy-gate.sh", ""))
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "made up")
        sound = self.git("rev-parse", "HEAD")
        self.write("repo/tests/bad.rs", '#[test]\nfn fails() { panic!("planted-failure-words"); }\n')
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "a failing test")
        bad = self.git("rev-parse", "HEAD")
        # What the checkout holds and the commit does not MUST NOT count.
        self.write("repo/tests/uncommitted.rs", "this does not compile\n")
        code, said = self.here(sound, "001-sound")
        self.assertEqual(code, 0, said)
        self.assertIn("3 passed, 0 failed", said)
        self.assertTrue(os.path.isfile(self.path("out/001-sound.exit")), "The run did not go through the heavy gate")
        for left in ("001-sound-src", "001-sound-target"):
            self.assertFalse(os.path.exists(self.path("out/" + left)), "Left behind: " + left)
        code, said = self.here(bad, "002-bad")
        self.assertEqual(code, 1, said)
        self.assertIn("3 passed, 1 failed", said)
        self.assertIn("planted-failure-words", said)
        os.makedirs(self.path("out/003-taken-src"))
        kept = self.write("out/003-taken-src/kept", "x")
        code, said = self.here(sound, "003-taken")
        self.assertEqual(code, 2, said)
        self.assertTrue(os.path.isfile(kept), "A folder that was there was taken or deleted")
        self.assertFalse(os.path.exists(self.path("out/003-taken.start")), "A refused run started")


# Functions that shadow Windows' commands. What they are given is kept OUTSIDE the root and the home, in $env:OUTSIDE.
STAND_INS = r"""
$global:made = [bool]$env:USER_IS_THERE
function Keep([string]$What) { [IO.File]::AppendAllText($env:OUTSIDE, "$What`n") }
function Plain($Secure) { [System.Net.NetworkCredential]::new('', $Secure).Password }
function Get-ScheduledTask { param($TaskName, $ErrorAction) }
function Stop-ScheduledTask { param($TaskName) }
function Unregister-ScheduledTask { param($TaskName, [switch]$Confirm) }
function Start-ScheduledTask { param($TaskName) Keep "started=$TaskName" }
function Get-LocalUser { param($Name, $ErrorAction) if ($global:made) { [pscustomobject]@{ Name = $Name; SID = 'S-1-5-21-1-2-3-1001' } } }
function New-LocalUser { param($Name, $Password, [switch]$PasswordNeverExpires, $Description) $global:made = $true; Keep "user=$Name"; Keep "password=$(Plain $Password)" }
function Set-LocalUser { param($Name, $Password) Keep "user=$Name"; Keep "password=$(Plain $Password)" }
function Get-LocalGroupMember { param($Group) }
function Add-LocalGroupMember { param($Group, $Member) Keep "group=$Group" }
function icacls { }
function secedit {
  $at = [array]::IndexOf([object[]]$args, '/cfg')
  if ($args -contains '/export') { [IO.File]::WriteAllText($args[$at + 1], "[Privilege Rights]`r`nSeBatchLogonRight = *S-1-5-32-544`r`n", [Text.Encoding]::Unicode) }
  if ($args -contains '/configure') { Keep "rights=$([regex]::Match([IO.File]::ReadAllText($args[$at + 1]), 'SeBatchLogonRight = (.*)').Groups[1].Value.Trim())" }
}
function New-ScheduledTaskAction { param($Execute, $Argument, $WorkingDirectory) Keep "action=$Argument" }
function New-ScheduledTaskSettingsSet { param($ExecutionTimeLimit, $Priority, $MultipleInstances) }
function New-ScheduledTaskTrigger { param([switch]$AtStartup) }
function Register-ScheduledTask {
  param($TaskName, $Action, $Trigger, $Settings, $User, $Password, $RunLevel)
  Keep "task=$TaskName user=$User level=$RunLevel"; Keep "password=$Password"
  if ($env:TASK_FAILS) { throw "Windows refused the task, and said $Password back" }
}
"""


class UserSetup(Lab):
    def setUp(self):
        super().setUp()
        self.assertTrue(os.path.exists(PWSH), "pwsh is not on this host")
        self.write("stand-ins.ps1", STAND_INS)
        self.write("home/.local/bin/uv.exe", '#!/bin/sh\nif [ "$2" = find ]; then echo /usr/bin/python3; fi\n')
        os.chmod(self.path("home/.local/bin/uv.exe"), 0o700)

    def set_up(self, run, script=None, **env):
        """One run of the script. Gives its exit code, what it printed, and the passwords that Windows was given."""
        script = script or os.path.join(LIVE, "windows-fleet-user.ps1")
        outside = self.path("outside-%s.txt" % run)
        root = self.path("host-%s" % run)
        command = ". %s; & %s -Root %s; exit $LASTEXITCODE" % (
            quoted(self.path("stand-ins.ps1")),
            quoted(script),
            quoted(root),
        )
        code, said = self.run_program(
            [PWSH, "-NoProfile", "-NonInteractive", "-Command", command],
            env=self.env(PATH="/usr/bin:/bin", OUTSIDE=outside, **env),
        )
        kept = self.read(outside).split("\n") if os.path.exists(outside) else []
        passwords = [line[len("password=") :] for line in kept if line.startswith("password=")]
        safe = said
        for password in filter(None, passwords):
            safe = safe.replace(password, "<the password>")
        return code, said, safe, kept, passwords

    def leaks(self, password, said):
        """Where the password is, by name alone: in what was printed, or in a file that the run left."""
        forms = [
            password.encode("utf-8"),
            password.encode("utf-16-le"),
            password.encode("utf-16-be"),
            base64.b64encode(password.encode("utf-8")),
            base64.b64encode(password.encode("utf-16-le")),
        ]
        found = []
        if password in said:
            found.append("The output")
        for folder, _, names in os.walk(self.lab):
            for name in names:
                if name.startswith("outside-"):
                    continue
                with open(os.path.join(folder, name), "rb") as handle:
                    data = handle.read()
                if any(form in data for form in forms):
                    found.append(os.path.relpath(os.path.join(folder, name), self.lab))
        return found

    def test_password_is_made_given_to_windows_and_is_in_no_output_and_no_file(self):
        seen = []
        for run, env in (("new", {}), ("again", {"USER_IS_THERE": "1"})):
            code, said, safe, kept, passwords = self.set_up(run, **env)
            self.assertEqual(code, 0, safe)
            self.assertEqual(len(passwords), 2, "The user and the task are each given the password")
            self.assertTrue(passwords[0] == passwords[1], "The task was given another password than the user")
            self.assertGreaterEqual(len(passwords[0]), 24, "The password is short")
            self.assertEqual(self.leaks(passwords[0], said), [], "The password was found, in")
            seen.append(passwords[0])
            self.assertIn("user=quokka", kept)
            self.assertIn("task=t-runner user=quokka level=Limited", kept)
            self.assertIn("rights=*S-1-5-32-544,*S-1-5-21-1-2-3-1001", kept)
            self.assertTrue(os.path.isfile(self.path("host-%s/runner.ps1" % run)))
        self.assertTrue(seen[0] != seen[1], "Two runs made the same password")

    def test_password_is_not_in_the_words_of_an_error_that_windows_gives(self):
        code, said, safe, _, passwords = self.set_up("fails", TASK_FAILS="1")
        self.assertEqual(code, 1, safe)
        self.assertIn("Windows refused the task", safe)
        self.assertEqual(self.leaks(passwords[0], said), [], "The password was found, in")

    def test_plant_each_leak_of_the_password_is_caught(self):
        line = "$secret = ConvertTo-UserSecret $password"
        plants = {
            "printed": "[Console]::Out.WriteLine($password)",
            "written under the root": '[void][IO.Directory]::CreateDirectory("$Root/out"); '
            '[IO.File]::WriteAllText("$Root/out/left.txt", $password)',
            "put into an error": 'Write-Error "No good: $password" -ErrorAction Continue',
        }
        for number, (what, extra) in enumerate(plants.items()):
            folder = self.plant("windows-fleet-user.ps1", line, line + "; " + extra)
            _code, said, safe, _, passwords = self.set_up(
                "p%d" % number, script=os.path.join(folder, "windows-fleet-user.ps1")
            )
            self.assertTrue(passwords, safe)
            self.assertTrue(self.leaks(passwords[0], said), "Not caught, with the password " + what)
            shutil.rmtree(folder)
            shutil.rmtree(self.path("host-p%d" % number))
            for name in os.listdir(self.lab):  # What this plant printed is on purpose, and is not the next one's.
                if name.endswith((".out", ".err")) or name.startswith("outside-"):
                    os.remove(self.path(name))


def main():
    # A shell that starts this in the background has Ctrl+C ignored, and a program that inherits that never sees it. A
    # handler here gives each started program the default again.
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
