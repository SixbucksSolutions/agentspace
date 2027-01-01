#!/usr/bin/env python3
"""The tests of scripts/live/first-setup-timing.py (#0624; D234 G5).

RFC 2119 keywords; the capitals are load-bearing.

Run with `python3 -I scripts/test-first-setup-timing.py -v`. The standard library alone, Linux alone, since the
stand-ins are scripts that name their interpreter in their first line.

Stand-ins play agentspace, in the installed folder and in the draft's, and the AWS CLI. No test MAY reach a real
program: every run gets a throwaway home, an empty PATH and the stand-ins by their full paths. No stand-in starts a
child. A stand-in that waits holds a shared lock on one file while it lives, and ends by itself in a minute, so a test
shows that none is left by taking that lock alone. The one signal sent here is a Ctrl+C to the script under test, which
the test started and has not yet waited for.
"""

import csv
import itertools
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

WINDOWS = os.name == "nt"
ROOT = Path(__file__).resolve().parent.parent
# TIMING_SCRIPT points the tests at a loosened copy, to show that a case can fail.
SCRIPT = Path(os.environ.get("TIMING_SCRIPT") or ROOT / "scripts" / "live" / "first-setup-timing.py")

TOKEN = "ghp_PLANTEDTOKEN0000"
ADDRESS = "203.0.113.77"
LEASE = "5eed0000-aaaa-4bbb-8ccc-"
PLANTED = [TOKEN, ADDRESS, LEASE, "i-0abc", "vol-0abc", "PLANTEDPROFILE", "agentspace-host-v117"]

STUB = r'''
import datetime, fcntl, hashlib, json, os, sys, time

state = os.environ["STUB_STATE"]
home = os.environ["HOME"]
name = os.path.basename(sys.argv[0])
folder = os.path.basename(os.path.dirname(os.path.abspath(sys.argv[0])))
args = sys.argv[1:]
PRIVATE = "%TOKEN% %ADDRESS% /home/PLANTEDPROFILE/.aws"


def locked(function):
    with open(os.path.join(state, "lock"), "a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        return function()


def load(file, default):
    try:
        with open(os.path.join(state, file), encoding="utf-8") as handle:
            return json.load(handle)
    except FileNotFoundError:
        return default


def save(path, document):
    with open(path + ".new", "w", encoding="utf-8") as handle:
        json.dump(document, handle)
    os.replace(path + ".new", path)


def call(what):
    def write():
        with open(os.path.join(state, "calls.jsonl"), "a", encoding="utf-8") as handle:
            handle.write(json.dumps({"program": name, "folder": folder, "args": what, "at": time.monotonic()}) + "\n")
    locked(write)


def plan(project):
    return load("scenario.json", {}).get(project.removeprefix("v117-0624-"), {})


def number(project):
    return hashlib.sha256(project.encode()).hexdigest()[:12]


def aws():
    call(args)
    values = {a.split("Values=")[1] for a in args if "Values=" in a}
    for project, host in load("hosts-made.json", {}).items():
        todo = plan(project)
        raised = host["arm"] == "raise"
        if args[1] == "describe-volumes" and host["instance"] in values:
            figures = todo.get("volume", [16000, 1000] if raised else [3000, 125])
            print(json.dumps({"Volumes": [{"VolumeId": host["volume"], "VolumeType": "gp3", "Size": 100,
                                           "Iops": figures[0], "Throughput": figures[1], "Note": PRIVATE}]}))
            return 0
        if args[1] == "describe-volumes-modifications" and host["volume"] in values:
            changes = [{"ModificationState": "modifying", "TargetIops": t[0], "TargetThroughput": t[1]}
                       for t in ([todo["change"]] if "change" in todo else [])]
            print(json.dumps({"VolumesModifications": changes}))
            return 0
    print("An error " + PRIVATE, file=sys.stderr)
    return 254


def log_lines(arm, todo):
    stamp = datetime.datetime(2026, 1, 1)
    out = []

    def line(text, after=1):
        nonlocal stamp
        stamp += datetime.timedelta(seconds=after)
        out.append(stamp.strftime("%Y-%m-%dT%H:%M:%SZ ") + text)

    kind = todo.get("log", "")
    boot = "boot-disk raised iops=16000 mbps=1000" if arm == "raise" else None
    if kind == "no_boot":
        boot = None
    if kind == "boot_failed":
        boot = "boot-disk failed reason=refused " + PRIVATE
    if kind == "has_boot":
        boot = "boot-disk raised iops=16000 mbps=1000"
    if kind == "low_asked":
        boot = "boot-disk raised iops=3000 mbps=125"
    if kind == "killed_run":
        line("run begun")
    for _ in range(2 if kind == "two_runs" else 1):
        line("run begun")
        if kind == "refused":
            line("deploy aws reason=" + PRIVATE)
            line("deploy refused stack=agentspace-host-v117")
            return out
        if kind == "quick":
            line("quick begun")
        if kind == "full_at_first":
            line("deploy full type=m8a.4xlarge zone=us-east-2a", 40)
        line("deploy done type=m8a.4xlarge", 60)
        line("start done", 30)
        if boot:
            line(boot, 2)
        if kind.startswith("windows"):
            # A Windows host's full run from v1.19 on: its parts overlap, and each is written as it ends.
            line("setup begun", 0)
            for name, seconds, after in (("rules", 0, 0), ("powershell-7", 30, 30), ("uv", 35, 5), ("install", 40, 35),
                                         ("localswim", 75, 5), ("node", 60, 15), ("patch", 300, 220), ("tools", 9, 0)):
                line(f"setup part name={name} seconds={seconds}", after)
            line("setup done", 0)
            if kind == "windows_gpu":
                line("gpu begun gpu=l4", 0)
                line("gpu done", 150)
        elif kind.startswith("setup"):
            # A Linux host's full run from v1.19 on, with a connection that is lost in the bootstrap or without one.
            line("setup begun", 0)
            line("setup part name=install seconds=40", 40)
            if kind == "setup_lost":
                line("setup part name=patch seconds=9", 9)
                line("setup part name=bootstrap seconds=8", 8)
                line("setup lost reason=" + PRIVATE, 1)
                line("setup part name=install seconds=2", 2)
            line("setup part name=patch seconds=60", 60)
            line("setup part name=localswim seconds=130", 30)
            line("setup part name=bootstrap seconds=200", 170)
            line("setup part name=swap seconds=5", 5)
            line("setup warning reason=" + PRIVATE, 0)
            line("setup part name=rules seconds=15", 15)
            if kind == "setup_failed":
                line("setup failed reason=" + PRIVATE)
                line("run failed")
                return out
            line("setup done" + ("; the patch run failed, see the host's journal" if kind == "setup_patch" else ""), 0)
        else:
            line("sync done", 100)
            line("bootstrap done", 200)
            if kind == "resync_failed":
                line("resync failed reason=" + PRIVATE, 20)
            else:
                line("resync done", 20)
        line("record done", 3)
        line("place done placed=1", 4)
        if kind != "no_done":
            line("run done", 0)
    return out


def make_host(project, platform, arm, todo, ready, hostname):
    """What the product leaves on the laptop: the host's record and its log."""
    made = {"instance": "i-0abc" + number(project), "volume": "vol-0abc" + number(project), "arm": arm}

    def write():
        hosts = load("hosts-made.json", {})
        hosts[project] = made
        save(os.path.join(state, "hosts-made.json"), hosts)
        path = os.path.join(home, ".agentspace", "hosts.json")
        try:
            with open(path, encoding="utf-8") as handle:
                document = json.load(handle)
        except FileNotFoundError:
            document = {"version": 0, "hosts": []}
        record = {"project": project, "stack": "agentspace-host-" + project, "state": "ready" if ready else "creating",
                  "instance_id": made["instance"]}
        if platform != "linux/arm64":
            record["platform"] = platform
        if hostname:
            record["host"] = hostname
        document["hosts"].append(record)
        save(path, document)

    locked(write)
    shown = project if platform == "linux/arm64" else project + "." + platform.replace("/", "-")
    if hostname:
        shown = project + "." + platform.replace("/", "-") + "." + hostname
    log = os.path.join(home, ".agentspace", "hosts", shown)
    os.makedirs(log, exist_ok=True)
    with open(os.path.join(log, "provision.log"), "w", encoding="utf-8") as handle:
        handle.write("".join(line + "\n" for line in log_lines(arm, todo)))


def keep_lease(identity, project, told, **fields):
    def write():
        leases = load("leases.json", {})
        leases[identity] = {**leases.get(identity, {}), "id": identity, "project": project, "state": told, **fields}
        save(os.path.join(state, "leases.json"), leases)
    locked(write)


def wait_long():
    with open(os.path.join(state, "alive"), "a") as alive:
        fcntl.flock(alive, fcntl.LOCK_SH)
        call(["waiting"])
        time.sleep(60)


def answer(identity, project, told, **more):
    print(json.dumps({"id": identity, "project": project, "state": told,
                      "ssh": {"host_alias": "agentspace-" + project, "address": "%ADDRESS%"}, **more}))


def error(code):
    print("warning: " + PRIVATE, file=sys.stderr)
    print(json.dumps({"code": "internal", "message": PRIVATE}), file=sys.stderr)
    return code


def agentspace():
    modern = folder in os.environ.get("NAMED_PROGRAMS", "").split(",")
    if args == ["lease", "list", "--help"]:
        print("  --project <name>" + ("\n  --all" if modern else ""))
        return 0
    if args == ["lease", "create", "--help"]:
        if os.environ.get("BAD_HELP"):
            return error(1)
        print("Usage: agentspace lease create --project <name>" + (" --host <name>\n  --host <name>" if modern else ""))
        return 0
    call(args)
    flags = dict(zip(args[2::2], args[3::2]))
    if args[:2] == ["project", "create"]:
        project = args[2]
        if plan(project).get("project_fails"):
            return error(1)
        path = os.path.join(home, ".agentspace", "projects.json")
        try:
            with open(path, encoding="utf-8") as handle:
                document = json.load(handle)
        except FileNotFoundError:
            document = {"version": 0, "projects": []}
        if project not in [p["name"] for p in document["projects"]]:
            platform = args[args.index("--platform") + 1]
            document["projects"].append({"name": project, "approved": "2026-01-01", "repository": "owner/" + project,
                                         "platforms": [{"platform": platform, "approved": "2026-01-01"}]})
            save(path, document)
        print(json.dumps({"name": project, "created": True, "github_token": "missing"}))
        print("The token is not stored " + PRIVATE, file=sys.stderr)
        return 0
    if args[:2] == ["lease", "create"]:
        flags = {a: args[n + 1] for n, a in enumerate(args) if a.startswith("--") and a != "--wait"}
        project, platform = flags["--project"], flags["--platform"]
        hostname = flags.get("--host")
        if modern != bool(hostname) or not project.startswith("v117-0624-"):
            return error(2)
        fields = {"platform": platform} | ({"host": hostname} if hostname else {})
        arm = project.rsplit("-", 1)[1]
        todo = plan(project)
        identity = "%LEASE%" + number(project)
        kind = todo.get("create", "ready")
        if kind == "fail":
            return error(1)
        if kind == "unsatisfiable":
            answer(identity, project, "unsatisfiable", reasons=[{"code": "no_capacity", "message": PRIVATE}])
            return 0
        keep_lease(identity, project, "pending", **fields)
        if kind == "hang":
            wait_long()
        time.sleep(todo.get("seconds", 0))
        make_host(project, platform, arm, todo, kind == "ready", hostname)
        if kind == "ready":
            keep_lease(identity, project, "ready")
        answer(identity, project, "ready" if kind == "ready" else "pending", **fields)
        print("still pending " + PRIVATE, file=sys.stderr)
        return 0
    leases = load("leases.json", {})
    if args[:2] == ["lease", "get"]:
        lease = leases[args[2]]
        todo = plan(lease["project"])
        told = "ready" if todo.get("create") == "later" else "pending"
        keep_lease(args[2], lease["project"], told)
        fields = {k: lease[k] for k in ("host", "platform") if k in lease}
        answer(args[2], lease["project"], told, **fields)
        return 0
    if args[:2] == ["lease", "release"]:
        lease = leases[args[2]]
        if plan(lease["project"]).get("release_fails"):
            return error(1)
        keep_lease(args[2], lease["project"], "released")
        answer(args[2], lease["project"], "released")
        return 0
    if args[:2] == ["lease", "list"]:
        assert modern == ("--all" in args)
        print(json.dumps({"leases": [v for v in leases.values() if v["project"] == flags["--project"]]}))
        return 0
    return error(2)


sys.exit(aws() if name == "aws" else agentspace())
'''


@unittest.skipIf(WINDOWS, "The stand-ins are scripts with an interpreter line")
class Case(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="first-setup-"))
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.home, self.state, self.out = self.root / "home", self.root / "state", self.root / "out"
        self.installed, self.draft = self.root / "installed", self.root / "draft"
        (self.home / ".agentspace").mkdir(parents=True)
        self.state.mkdir()
        self.state_file("projects.json", {"version": 0, "projects": [{"name": "seed", "repository": "owner/seed"}]})
        body = STUB.replace("%TOKEN%", TOKEN).replace("%ADDRESS%", ADDRESS).replace("%LEASE%", LEASE)
        for folder, names in (
            (self.installed, ["agentspace", "agentspace-operator"]),
            (self.draft, ["agentspace", "agentspace-operator", "agentspace-ssh-proxy"]),
            (self.root / "cli", ["aws"]),
        ):
            folder.mkdir()
            for name in names:
                path = folder / name
                path.write_text(f"#!{sys.executable} -I\n# Of {folder.name}.\n{body}", encoding="utf-8")
                path.chmod(0o700)
        self.scenario({})
        self.env = {
            "HOME": str(self.home),
            "USERPROFILE": str(self.home),
            "PATH": "",
            "STUB_STATE": str(self.state),
            "FIRST_SETUP_BIN": str(self.installed),
            "AGENTSPACE_AWS_CMD": str(self.root / "cli" / "aws"),
            "FIRST_SETUP_PAUSE": "0.02",
            "FIRST_SETUP_LIMIT": "30",
        }

    def state_file(self, name, document):
        (self.home / ".agentspace" / name).write_text(
            document if isinstance(document, str) else json.dumps(document), encoding="utf-8"
        )

    def tearDown(self):
        self.assert_no_stand_in_left()

    def scenario(self, document):
        (self.state / "scenario.json").write_text(json.dumps(document), encoding="utf-8")

    def command(self, *words, draft=True):
        arguments = ["--out", str(self.out), "--apart", "0"]
        if draft:
            arguments += ["--draft", str(self.draft)]
        return [*arguments, *words]

    def run_script(self, *words, draft=True):
        done = subprocess.run(
            [sys.executable, "-I", str(SCRIPT), *self.command(*words, draft=draft)],
            env=self.env,
            capture_output=True,
            text=True,
            timeout=120,
        )
        self.assert_private(done.stdout + done.stderr)
        return done

    def assert_private(self, output):
        table = self.out / "first-setups.csv"
        text = output + (table.read_text(encoding="utf-8") if table.is_file() else "")
        for secret in [*PLANTED, str(self.root)]:
            self.assertNotIn(secret, text)

    def assert_no_stand_in_left(self):
        import fcntl

        with open(self.state / "alive", "a") as alive:
            fcntl.flock(alive, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def calls(self, *start):
        path = self.state / "calls.jsonl"
        if not path.exists():
            return []
        every = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()]
        return [c for c in every if c["args"][: len(start)] == list(start)]

    def rows(self):
        with open(self.out / "first-setups.csv", newline="", encoding="utf-8") as file:
            return {f"{row['pair']}-{row['arm']}": row for row in csv.DictReader(file)}

    def states(self):
        path = self.state / "leases.json"
        leases = json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}
        return {one["project"].removeprefix("v117-0624-"): one["state"] for one in leases.values()}

    def verdicts(self, done):
        line = [line for line in done.stdout.splitlines() if line.startswith('{"verdicts"')][-1]
        return json.loads(line)["verdicts"]


class RunTests(Case):
    def test_both_builds_use_the_ticket_and_their_own_projects(self):
        self.env["NAMED_PROGRAMS"] = "installed,draft"
        done = self.run_script("a1", "w1")
        # A single pair per system leaves the timing verdict open, even with every host counted.
        self.assertIn("4 of 4 hosts of this run counted", done.stdout)
        created = [c["args"] for c in self.calls("lease", "create")]
        self.assertEqual(len(created), 4)
        for args in created:
            project = args[args.index("--project") + 1]
            self.assertEqual(args[args.index("--host") + 1], project.removeprefix("v117-") + "-tests")
        self.assertEqual(list(self.states().values()), ["released"] * 4)

    def test_shared_state_refuses_mixed_builds_and_unreadable_help_before_writing(self):
        for setting in ({"NAMED_PROGRAMS": "draft"}, {"BAD_HELP": "yes"}):
            self.env.update(setting)
            done = self.run_script("w1")
            self.assertNotEqual(done.returncode, 0)
            self.assertFalse(self.calls())
            self.env.pop(next(iter(setting)))

    def test_both_arms_are_timed_checked_and_released(self):
        words = ["w1", "w2", "w3", "a1", "a2", "a3"]
        self.scenario({f"{w}-{arm}": {"seconds": 0.5} for w in words for arm in ("raise", "plain")})
        done = self.run_script(*words)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        rows = self.rows()
        self.assertEqual(len(rows), 12)
        for name, row in rows.items():
            self.assertEqual((row["counted"], row["why"]), ("yes", ""), name)
            self.assertGreaterEqual(float(row["ready_s"]), 0.5)
            self.assertEqual(row["project"], f"v117-0624-{name}")
        self.assertEqual([rows[f"{w}-raise"]["first_of_pair"] for w in words], ["yes", "no", "yes", "no", "yes", "no"])
        self.assertEqual(
            {
                k: rows["w1-raise"][k]
                for k in (
                    "deploy_s",
                    "start_s",
                    "boot_disk_s",
                    "sync_s",
                    "gpu_s",
                    "bootstrap_s",
                    "resync_s",
                    "record_s",
                    "run_s",
                )
            },
            {
                "deploy_s": "60",
                "start_s": "30",
                "boot_disk_s": "2",
                "sync_s": "100",
                "gpu_s": "none",
                "bootstrap_s": "200",
                "resync_s": "20",
                "record_s": "3",
                "run_s": "419",
            },
        )
        self.assertEqual((rows["w1-plain"]["boot_disk_s"], rows["w1-plain"]["sync_s"]), ("", "100"))
        self.assertEqual((rows["a1-raise"]["volume_iops"], rows["a1-plain"]["volume_iops"]), ("16000", "3000"))
        created = {c["args"][3]: c for c in self.calls("lease", "create")}
        self.assertEqual(created["v117-0624-w1-raise"]["folder"], "installed")
        self.assertEqual(created["v117-0624-w1-plain"]["folder"], "draft")
        self.assertEqual(
            created["v117-0624-w1-plain"]["args"][2:],
            ["--project", "v117-0624-w1-plain", "--platform", "windows/amd64", "--size", "xl", "--ttl", "2h", "--wait"],
        )
        self.assertEqual(created["v117-0624-a2-raise"]["args"][4:8], ["--platform", "linux/arm64", "--size", "m"])
        made = self.calls("project", "create")
        self.assertEqual([c["folder"] for c in made], ["installed"] * 12)
        self.assertLess(max(c["at"] for c in made), min(c["at"] for c in created.values()))
        self.assertEqual(set(self.states().values()), {"released"})
        self.assertEqual(len(self.calls("lease", "release")), 12)
        aws = [c["args"][:2] for c in self.calls("ec2")]
        self.assertEqual(
            {tuple(a) for a in aws}, {("ec2", "describe-volumes"), ("ec2", "describe-volumes-modifications")}
        )
        for call in self.calls("ec2", "describe-volumes"):
            self.assertIn("Name=attachment.device,Values=/dev/sda1", call["args"])
            self.assertEqual(call["args"][call["args"].index("--region") + 1], "us-east-2")
        self.assertEqual(set(self.verdicts(done)), {"windows/amd64", "linux/arm64"})

    def test_a_linux_hosts_set_up_lines_give_the_same_times(self):
        self.env["FIRST_SETUP_LIMIT"] = "3"
        self.scenario(
            {
                "a1-raise": {"log": "setup"},
                "a1-plain": {"log": "setup_lost"},
                "x1-raise": {"log": "setup_patch"},
                "x1-plain": {"log": "setup_failed"},
            }
        )
        done = self.run_script("a1", "x1")
        rows = self.rows()
        names = ("boot_disk_s", "sync_s", "bootstrap_s", "gpu_s", "resync_s", "record_s", "run_s")
        times = {name: [row[k] for k in names] for name, row in rows.items()}
        self.assertEqual(times["a1-raise"], ["2", "100", "200", "none", "20", "3", "419"])
        # The first run of the script is before the second one's patch step, so it is in sync_s.
        self.assertEqual(times["a1-plain"], ["", "120", "200", "none", "20", "3", "437"])
        self.assertEqual(times["x1-raise"], times["a1-raise"])
        self.assertEqual(
            [rows[name]["counted"] for name in ("a1-raise", "a1-plain", "x1-raise", "x1-plain")],
            ["yes", "yes", "yes", "no"],
            done.stdout,
        )
        self.assertIn("its log says the setup step failed", rows["x1-plain"]["why"])
        self.assertEqual((rows["x1-plain"]["resync_s"], rows["x1-plain"]["record_s"]), ("", ""))

    def test_a_windows_hosts_set_up_lines_leave_what_they_cannot_tell_empty(self):
        self.scenario({"w1-raise": {"log": "windows"}, "w1-plain": {"log": "windows_gpu"}})
        done = self.run_script("w1")
        rows = self.rows()
        names = ("start_s", "boot_disk_s", "sync_s", "bootstrap_s", "gpu_s", "resync_s", "record_s", "place_s", "run_s")
        times = {name: [row[k] for k in names] for name, row in rows.items()}
        # From `run begun`: 60, 30, 2, the set-up's 310, 3 and 4 seconds, and the GPU's 150 on the other.
        self.assertEqual(times["w1-raise"], ["30", "2", "", "", "none", "", "3", "4", "409"], done.stdout)
        self.assertEqual(times["w1-plain"], ["30", "", "", "", "150", "", "3", "4", "557"], done.stdout)
        self.assertEqual({row["counted"] for row in rows.values()}, {"yes"}, done.stdout)

    def test_the_arms_of_a_pair_start_one_after_the_other_and_apart(self):
        done = subprocess.run(
            [
                sys.executable,
                "-I",
                str(SCRIPT),
                "--out",
                str(self.out),
                "--draft",
                str(self.draft),
                "--apart",
                "0.4",
                "w1",
                "a1",
            ],
            env=self.env,
            capture_output=True,
            text=True,
            timeout=120,
        )
        self.assert_private(done.stdout + done.stderr)
        creates = sorted(self.calls("lease", "create"), key=lambda c: c["at"])
        self.assertEqual(
            [c["args"][3].removeprefix("v117-0624-") for c in creates], ["w1-raise", "w1-plain", "a1-plain", "a1-raise"]
        )
        for before, after in itertools.pairwise(creates):
            self.assertGreater(after["at"] - before["at"], 0.2)

    def test_a_host_that_does_not_show_its_arm_does_not_count(self):
        faults = {
            "w1-raise": ({"log": "no_boot"}, "does not have one `boot-disk raised` line"),
            "w1-plain": ({"log": "has_boot"}, "the log has a boot-disk line"),
            "w2-raise": ({"volume": [3000, 125]}, "less than the raise asks"),
            "w2-plain": ({"volume": [16000, 1000]}, "not 3000 and 125"),
            "w3-raise": ({"log": "boot_failed"}, "does not have one `boot-disk raised` line"),
            "w3-plain": ({"change": [16000, 1000]}, "change of its boot volume to more than 3000 and 125 under way"),
            "a1-raise": ({"log": "two_runs"}, "runs begun: 2"),
            "a1-plain": ({"log": "no_done"}, "exactly one run that ended well"),
            "a2-raise": ({"log": "low_asked"}, "does not ask for more than 3000 IOPS and 125 MiB/s"),
            "a2-plain": ({"log": "quick"}, "a quick start"),
            "a3-raise": ({"log": "full_at_first"}, "AWS had no host free at first"),
            "a3-plain": ({"log": "killed_run"}, "runs begun: 2"),
            "x1-raise": ({"volume": [3000, 125], "change": [16000, 1000]}, ""),
            "x1-plain": ({"log": "resync_failed"}, ""),
            "x2-raise": ({"volume": [3000, 125], "change": [6000, 1000]}, "less than the raise asks"),
        }
        self.scenario({name: todo for name, (todo, _) in faults.items()})
        done = self.run_script("w1", "w2", "w3", "a1", "a2", "a3", "x1", "x2")
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        rows = self.rows()
        for name, (_, why) in faults.items():
            self.assertEqual(rows[name]["counted"], "no" if why else "yes", f"{name}: {rows[name]['why']}")
            self.assertIn(why, rows[name]["why"], name)
            if why:
                self.assertIn(f"Not measured: {name}", done.stdout)
        self.assertEqual((rows["x1-raise"]["volume_iops"], rows["x1-raise"]["target_iops"]), ("3000", "16000"))
        self.assertEqual(rows["x1-plain"]["note"], "the resync failed")
        self.assertEqual(rows["x2-plain"]["counted"], "yes")
        self.assertEqual(set(self.states().values()), {"released"})

    def test_a_host_that_fails_is_told_by_its_step_alone(self):
        self.env["FIRST_SETUP_LIMIT"] = "3"
        self.scenario(
            {
                "w1-raise": {"create": "fail"},
                "w1-plain": {"create": "pending", "log": "refused"},
                "a1-raise": {"create": "unsatisfiable"},
                "a1-plain": {"release_fails": True},
            }
        )
        done = self.run_script("w1", "a1")
        self.assertEqual(done.returncode, 1)
        rows = self.rows()
        self.assertIn("lease create: exit 1, internal", rows["w1-raise"]["why"])
        self.assertIn("not ready within", rows["w1-plain"]["why"])
        self.assertIn("finding about v1.16", rows["w1-plain"]["why"])
        self.assertIn("the lease is unsatisfiable: no_capacity", rows["a1-raise"]["why"])
        self.assertEqual(self.states()["w1-plain"], "released")
        self.assertIn("NOT released: a1-plain", done.stdout)

    def test_a_wait_that_ends_while_pending_goes_on(self):
        self.scenario({"w1-raise": {"create": "later"}, "w1-plain": {"create": "later"}})
        done = self.run_script("w1")
        rows = self.rows()
        self.assertEqual([rows[n]["counted"] for n in ("w1-raise", "w1-plain")], ["yes", "yes"], done.stdout)
        self.assertGreaterEqual(float(rows["w1-raise"]["ready_s"]), 0.5)
        gets = self.calls("lease", "get")
        self.assertEqual(sorted(c["folder"] for c in gets), ["draft", "installed"])
        self.assertTrue(all(c["args"][-1] == "--wait" for c in gets))

    def test_the_time_ends_at_ready_and_not_at_the_logs_end(self):
        self.env["FIRST_SETUP_PAUSE"] = "0.1"  # The log's end, which never comes here, is waited for 12 seconds.
        self.scenario({f"w1-{arm}": {"log": "no_done"} for arm in ("raise", "plain")})
        self.run_script("w1")
        for name, row in self.rows().items():
            self.assertLess(float(row["ready_s"]), 9, name)

    def test_a_kept_lease_is_left(self):
        done = self.run_script("--keep", "w1-plain", "--keep", "a1-raise", "w1", "a1")
        self.assertEqual(
            self.states(), {"w1-raise": "released", "w1-plain": "ready", "a1-raise": "ready", "a1-plain": "released"}
        )
        self.assertIn("Kept: w1-plain, project v117-0624-w1-plain", done.stdout)
        self.assertEqual(self.rows()["w1-plain"]["counted"], "yes")

    def test_a_second_run_appends_and_the_verdict_is_over_every_row(self):
        self.scenario({f"w{n}-{arm}": {"seconds": 0.5} for n in (1, 2, 3) for arm in ("raise", "plain")})
        self.run_script("w1")
        done = self.run_script("w2", "w3")
        self.assertEqual(done.returncode, 0, done.stdout)
        lines = (self.out / "first-setups.csv").read_text(encoding="utf-8").splitlines()
        self.assertEqual((len(lines), sum(line.startswith("pair,") for line in lines)), (7, 1))
        self.assertEqual(len(self.verdicts(done)["windows/amd64"]["plain_times_s"]), 3)

    def test_ctrl_c_releases_every_lease_of_the_run(self):
        self.scenario({name: {"create": "hang"} for name in ("w1-raise", "w1-plain", "a1-raise", "a1-plain")})
        child = subprocess.Popen(
            [sys.executable, "-I", str(SCRIPT), *self.command("--keep", "a1-plain", "w1", "a1")],
            env=self.env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        self.addCleanup(child.kill)
        end = time.monotonic() + 60
        while len(self.calls("waiting")) < 4:
            self.assertLess(time.monotonic(), end, "The creates did not start")
            time.sleep(0.05)
        child.send_signal(signal.SIGINT)  # Ours, started above and not yet waited for.
        out, err = child.communicate(timeout=60)
        self.assert_private(out + err)
        self.assertEqual(child.returncode, 1, out + err)
        self.assertEqual(
            self.states(),
            {"w1-raise": "released", "w1-plain": "released", "a1-raise": "released", "a1-plain": "pending"},
        )
        self.assertIn("Stopping: Ctrl+C", out)
        self.assertEqual({row["why"] for row in self.rows().values()}, {"stopped before it was measured"})

    def patched(self, patch, *words):
        """The script with one of its functions replaced, as a fault of its own would."""
        code = (
            "import importlib.util, sys\n"
            "sys.dont_write_bytecode = True\n"
            f"spec = importlib.util.spec_from_file_location('timing', {str(SCRIPT)!r})\n"
            "timing = importlib.util.module_from_spec(spec)\n"
            "spec.loader.exec_module(timing)\n"
            "def fault(*_):\n"
            f"    raise RuntimeError('{TOKEN} /home/PLANTEDPROFILE')\n"
            f"{patch}\n"
            "sys.exit(timing.main())\n"
        )
        done = subprocess.run(
            [sys.executable, "-I", "-c", code, *self.command(*words)],
            env=self.env,
            capture_output=True,
            text=True,
            timeout=120,
        )
        self.assert_private(done.stdout + done.stderr)
        return done

    def test_an_exception_in_the_run_releases_every_lease(self):
        self.scenario({name: {"create": "hang"} for name in ("w1-raise", "w1-plain")})
        done = self.patched("timing.heartbeat = fault", "w1")
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertIn("stopped on RuntimeError", done.stdout)
        self.assertEqual(self.states(), {"w1-raise": "released", "w1-plain": "released"})

    def test_an_exception_for_one_host_still_releases_it(self):
        done = self.patched("timing.volume_figures = fault", "w1")
        self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
        self.assertEqual({row["why"] for row in self.rows().values()}, {"stopped on RuntimeError"})
        self.assertEqual(self.states(), {"w1-raise": "released", "w1-plain": "released"})

    def test_a_project_that_cannot_be_added_makes_no_host(self):
        self.scenario({"w1-plain": {"project_fails": True}})
        done = self.run_script("w1")
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("No host was made", done.stdout)
        self.assertEqual(self.calls("lease", "create"), [])


class RefusalTests(Case):
    def refused(self, words, *arguments, draft=True):
        done = self.run_script(*arguments, "w1", "a1", draft=draft)
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
        self.assertIn(words, done.stdout)
        self.assertEqual(self.calls(), [])
        self.assertFalse(self.out.exists())

    def test_check_passes_and_makes_nothing(self):
        done = self.run_script("--check", "w1", "w2", "a1", "x1")
        self.assertEqual(done.returncode, 0, done.stdout)
        self.assertIn("Every check passed for 8 hosts", done.stdout)
        self.assertEqual(self.calls(), [])
        self.assertFalse(self.out.exists())
        projects = json.loads((self.home / ".agentspace" / "projects.json").read_text(encoding="utf-8"))
        self.assertEqual([p["name"] for p in projects["projects"]], ["seed"])

    def test_words(self):
        for word in ("w0", "w10", "z1", "v117-0624-w1-raise", "agentspace"):
            with self.subTest(word=word):
                self.refused("Not a pair of this test", word)
        self.refused("A pair is given twice", "w1")
        for keep in ("w2-plain", "w1", "w1-both"):
            with self.subTest(keep=keep):
                self.refused("--keep takes", "--keep", keep)

    def test_the_provision_command_is_set(self):
        self.env["AGENTSPACE_PROVISION_CMD"] = "x"
        self.refused("AGENTSPACE_PROVISION_CMD is set")

    def test_the_draft_lacks_a_program(self):
        self.refused("Give --draft", draft=False)
        for name in ("agentspace-ssh-proxy", "agentspace-operator", "agentspace"):
            (self.draft / name).unlink()
            with self.subTest(name=name):
                self.refused(f"--draft lacks {name}")

    def test_the_draft_operator_is_the_installed_one(self):
        shutil.copy2(self.installed / "agentspace-operator", self.draft / "agentspace-operator")
        self.refused("the installed one's size and time")

    def test_a_host_is_there_already(self):
        for platform in ({}, {"platform": "windows/amd64"}):
            self.state_file("hosts.json", {"version": 0, "hosts": [{"project": "v117-0624-w1-plain", **platform}]})
            with self.subTest(platform=platform):
                self.refused("A host is there already")

    def test_hosts_json_cannot_be_read(self):
        self.state_file("hosts.json", "{")
        self.refused("hosts.json could not be read")

    def test_a_log_is_there_already(self):
        folder = self.home / ".agentspace" / "hosts" / "v117-0624-w1-raise.windows-amd64"
        folder.mkdir(parents=True)
        (folder / "provision.log").write_text("x\n", encoding="utf-8")
        self.refused("A provisioning log is there already")

    def test_the_project_list_has_no_one_owner(self):
        self.state_file(
            "projects.json",
            {
                "version": 0,
                "projects": [{"name": "one", "repository": "a/one"}, {"name": "two", "repository": "b/two"}],
            },
        )
        self.refused("give --repository")
        done = self.run_script("--check", "--repository", "a/x", "w1")
        self.assertEqual(done.returncode, 0, done.stdout)

    def test_a_listed_project_has_another_platform(self):
        self.state_file(
            "projects.json", {"version": 0, "projects": [{"name": "v117-0624-w1-raise", "repository": "a/b"}]}
        )
        self.refused("for other platforms")

    def test_the_table_of_another_script(self):
        self.out.mkdir()
        (self.out / "first-setups.csv").write_text("a,b\n", encoding="utf-8")
        done = self.run_script("w1")
        self.assertEqual(done.returncode, 2, done.stdout)
        self.assertEqual(self.calls(), [])


class VerdictTests(Case):
    COLUMNS = [
        "pair",
        "system",
        "arm",
        "project",
        "first_of_pair",
        "started",
        "ready_s",
        "deploy_s",
        "start_s",
        "boot_disk_s",
        "sync_s",
        "bootstrap_s",
        "gpu_s",
        "resync_s",
        "record_s",
        "place_s",
        "run_s",
        "volume_iops",
        "volume_mbps",
        "target_iops",
        "target_mbps",
        "counted",
        "why",
        "note",
    ]

    def judge(self, raised, plain, extra=()):
        self.out.mkdir(exist_ok=True)
        with open(self.out / "first-setups.csv", "w", newline="", encoding="utf-8") as file:
            table = csv.DictWriter(file, self.COLUMNS, restval="")
            table.writeheader()
            for arm, times in (("raise", raised), ("plain", plain)):
                for n, seconds in enumerate(times, 1):
                    table.writerow(
                        {"pair": f"w{n}", "system": "windows/amd64", "arm": arm, "ready_s": seconds, "counted": "yes"}
                    )
            for row in extra:
                table.writerow(row)
        done = self.run_script("--verdict", draft=False)
        self.assertEqual(self.calls(), [])
        return done, self.verdicts(done).get("windows/amd64")

    def test_exactly_10_percent_is_no_more_than_10(self):
        for raised, plain in (([500.0, 500.0], [550.0, 550.0]), ([333.3, 333.3, 333.4], [366.6, 366.7, 366.7])):
            done, told = self.judge(raised, plain)
            self.assertEqual((done.returncode, told["verdict"]), (0, "goes"), done.stdout)
            self.assertIn("No more than 10% slower: the step goes", done.stdout)

    def test_more_than_10_percent_keeps_the_step(self):
        done, told = self.judge([500.0, 500.0], [550.0, 550.1])
        self.assertEqual((done.returncode, told["verdict"]), (0, "stays"), done.stdout)
        self.assertIn("Slower: the step stays for windows/amd64", done.stdout)
        self.assertEqual(told["plain_over_raise_percent"], 110.01)

    def test_two_hosts_of_an_arm_that_differ_ask_for_another_pair(self):
        done, told = self.judge([500.0, 550.1], [500.0, 500.0])
        self.assertEqual((done.returncode, told["verdict"], told["next_pair"]), (1, "open", "w3"), done.stdout)
        self.assertIn("differ by more than 10%. Another pair is needed: w3", done.stdout)
        done, told = self.judge([500.0, 550.0], [500.0, 500.0])
        self.assertEqual(told["verdict"], "goes", done.stdout)

    def test_three_pairs_give_a_verdict_and_the_spread(self):
        done, told = self.judge([500.0, 600.0, 500.0], [500.0, 500.0, 500.0])
        self.assertEqual((done.returncode, told["verdict"], told["raise_spread_percent"]), (0, "goes", 20.0))
        self.assertIn("the step goes. Two hosts of the raise arm differ by more than 10%", done.stdout)

    def test_a_wide_spread_of_the_plain_arm_asks_for_another_pair_too(self):
        done, told = self.judge([500.0, 500.0], [450.0, 500.0])
        self.assertEqual((told["verdict"], told["next_pair"]), ("open", "w3"), done.stdout)
        self.assertIn("two hosts of the plain arm differ by more than 10%", done.stdout)

    def test_the_means_are_compared_when_one_arm_has_more_hosts(self):
        for raised, plain, verdict in (([500.0] * 2, [500.0] * 3, "goes"), ([500.0] * 3, [560.0] * 2, "stays")):
            done, told = self.judge(raised, plain)
            self.assertEqual(told["verdict"], verdict, done.stdout)

    def test_each_system_is_judged_by_its_own_hosts(self):
        others = [
            {"pair": f"a{n}", "system": "linux/arm64", "arm": arm, "ready_s": seconds, "counted": "yes"}
            for n in (1, 2)
            for arm, seconds in (("raise", 400.0), ("plain", 500.0))
        ]
        done, told = self.judge([500.0, 500.0], [500.0, 500.0], others)
        self.assertEqual((told["verdict"], self.verdicts(done)["linux/arm64"]["verdict"]), ("goes", "stays"))

    def test_an_arm_of_one_counted_host_gives_no_verdict(self):
        uncounted = {"pair": "w5", "system": "windows/amd64", "arm": "plain", "ready_s": 900.0, "counted": "no"}
        done, told = self.judge([500.0, 500.0], [500.0], [uncounted])
        self.assertEqual((done.returncode, told["verdict"], told["next_pair"]), (1, "open", "w3"), done.stdout)
        self.assertEqual(told["plain_times_s"], [500.0])

    def test_no_file(self):
        done = self.run_script("--verdict", draft=False)
        self.assertEqual(done.returncode, 2, done.stdout)


if __name__ == "__main__":
    unittest.main()
