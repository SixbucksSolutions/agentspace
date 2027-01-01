# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Rehearse D266 L4 against stand-ins, including a weakened copy of each check (#0746)."""

import contextlib
import datetime
import io
import json
import sys
import tempfile
import threading
import types
import unittest
from pathlib import Path
from typing import Any
from unittest.mock import patch

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent / "live"
SOURCE = (HERE / "disks-end.py").read_text(encoding="utf-8")
PROJECT = "v0614-" + "a" * 18
TREE = "b" * 40
ARM, WIN = "linux/arm64", "windows/amd64"
type Doc = dict[str, Any]
FILES = ("probe(lease, name, gib, write=False) == self.expected[name]", "probe(lease, name, gib, write=False)")
ATTACHED = ('all(v["State"] == "in-use" for v in disks.values())', "True")
# Each named defect has a corresponding change to the check that would let it through.
PLANTS = {
    "retain": FILES,
    "expire": ('== "Booted", "SSH probe failed"', '!= "", "SSH probe failed"'),
    "silent": ATTACHED,
    "takeover": FILES,
    "late-keep": FILES,
    "resize": ('and t.machine(t.name)["InstanceType"] != before', ""),
    "overlap": ("status == 2 and listed", "status == 2"),
    "legacy": ATTACHED,
    "unready": ATTACHED,
    "doubts": ATTACHED,
    "cuts": ('row["SnapshotId"] == snapshot and row["State"] == "completed"', 'row["State"] == "completed"'),
    "race": FILES,
    "cleanup": ("left = group.close()", "left = group.close()[:0]"),
    "scope": ('values["agentspace-host"] == host', "True"),
    "real": ('lines[-1:] == ["Nothing would be deleted."]', "bool(lines)"),
    "tree": ('record["tree"] == tree', "True"),
    "passed": ('record["passed"] is True', "True"),
}


def program(plant: str = "") -> Any:
    source = SOURCE
    if plant:
        needle, weakened = PLANTS[plant]
        if source.count(needle) != 1:
            raise AssertionError(f"Stale plant for {plant}")
        source = source.replace(needle, weakened)
    module = types.ModuleType("disks_end")
    with patch.object(sys, "path", [str(HERE), *sys.path]):
        exec(compile(source, "disks-end.py", "exec"), module.__dict__)  # noqa: S102  # Only this test's copy of the checked-in script.
    return module


def utc(seconds: float) -> str:
    return datetime.datetime.fromtimestamp(seconds, datetime.UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


class StandIn:
    """One made-up stack. Only the private fixture files and in-memory volumes change."""

    def __init__(self, home: Path, code: Any, fault: str):
        self.home = home / PROJECT
        self.code = code
        self.fault = fault
        self.closed = False
        self.clock = 100000.0
        self.volumes: dict[str, Doc] = {}
        self.copies: list[Doc] = []
        self.leases: dict[str, Doc] = {}
        self.next_volume = 0
        self.new = True
        self.instance = "small"
        self.cuts: list[str] = []
        self.seen: list[str] = []
        self.lines: list[str] = []
        self.t: Any = None

    def time(self) -> float:
        return self.clock

    def sleep(self, seconds: float):
        self.clock += seconds

    monotonic = time

    def setup(self, t: Any, _work, name, system):
        self.t = t
        t.project, t.platform = PROJECT, system
        t.home, t.state, t.ssh = self.home, self.home / ".agentspace", self.home / "ssh"
        t.state.mkdir(parents=True)
        t.env = {"AGENTSPACE_STATE_DIR": str(t.state), "USERPROFILE": str(t.home)}
        t._host = types.SimpleNamespace(bin=self.home)
        t._closed, t._legacy, t._lock, t._reservations = False, False, threading.Lock(), {}
        t._stack = lambda item: None
        t.leases = lambda: list(self.leases.values())
        t._verify = lambda item: {"state": "ready", "instance_id": "i-" + "c" * 17}
        t._registry = lambda: {name: t._verify(None)} if self.leases else {}
        t._aws = self.aws
        t._other = None
        t.machine = lambda host: {"InstanceType": self.instance}
        t.ready = self.ready
        t.stopped = lambda host: self.seen.append("stopped")
        t.close = self.close

    def close(self):
        self.closed = True
        return ["Reservation"] if self.fault == "cleanup" else []

    def ready(self, host, doc):
        def call(verb):
            row = self.leases[doc["id"]]
            return {"state": "expired" if self.code.stamp(row["expires_at"]) <= self.clock else row["state"]}

        return types.SimpleNamespace(
            identity=doc["id"],
            alias="fixture",
            call=call,
            ssh=lambda *args, **kwargs: "Failed" if self.fault == "expire" else "Booted",
        )

    def tags(self, **extra):
        values = {"agentspace-project": PROJECT, "agentspace-host": self.t.name, "agentspace-platform": self.t.platform}
        return [{"Key": k, "Value": v} for k, v in (values | extra).items()]

    def disk(self, name, gib=32, snapshot=None):
        self.next_volume += 1
        tag = "agentspace-letter" if self.t.platform == WIN else "agentspace-name"
        self.volumes[name] = {
            "VolumeId": f"vol-{self.next_volume:017x}",
            "State": "in-use",
            "Size": gib,
            "SnapshotId": snapshot,
            "Attachments": [{"InstanceId": "i-" + "c" * 17, "State": "attached"}],
            "Tags": self.tags(**{tag: name}),
        }

        if self.fault == "duplicate":
            self.volumes[name]["Tags"].insert(0, {"Key": "agentspace-host", "Value": "other"})
        elif self.fault == "copy-tag":
            self.volumes[name]["Tags"].append({"Key": "agentspace-copy", "Value": "other"})

    def save(self, pending=False):
        name = self.t.first
        source = self.volumes[name]
        self.copies = [
            {
                "VolumeId": source["VolumeId"],
                "VolumeSize": source["Size"],
                "SnapshotId": "snap-" + "1" * 17,
                "State": "pending" if pending else "completed",
                "Tags": self.tags(
                    **{
                        "agentspace-kept": name,
                        "agentspace-kept-volume": source["VolumeId"],
                        "agentspace-kept-end": utc(self.clock),
                    }
                ),
            }
        ]

    def aws(self, service, verb, *opts):
        if service == "ec2" and verb == "describe-snapshots":
            return 0, json.dumps({"Snapshots": self.copies}), ""
        if (
            service == "ec2"
            and verb == "describe-volumes"
            and opts[-1].startswith(("Name=volume-id,", "Name=tag:agentspace-project,"))
        ):
            return 0, json.dumps({"Volumes": list(self.volumes.values())}), ""
        raise AssertionError("Unexpected AWS request")

    def create(self, words):
        identity = f"{len(self.leases) + 1:08x}-" + "-".join(("d" * 4, "4ddd", "8ddd", "d" * 12))
        ready = "--wait" in words
        row = {
            "id": identity,
            "state": "ready" if ready else "pending",
            "disks_end": self.new,
            "host": self.t.name,
            "platform": self.t.platform,
            "project": PROJECT,
            "created_at": utc(self.clock),
        }
        if ready:
            ttl = words[words.index("--ttl") + 1] if "--ttl" in words else "2h"
            row["expires_at"] = utc(self.clock + int(ttl[:-1]) * (60 if ttl.endswith("m") else 3600))
        if self.copies and not self.volumes:
            size = 36 if self.t.first + ":36" in words else 32
            self.disk(self.t.first, size, self.copies[0]["SnapshotId"])
        elif not self.copies:
            for i, word in enumerate(words):
                if word == "--disk":
                    self.disk(words[i + 1].split(":")[0])
        self.leases[identity] = row
        return row

    def cli(self, words):
        if words[:2] == ["project", "disks"]:
            self.new = words[4] == "on"
            (self.t.state / "projects.json").write_text(
                json.dumps({"projects": [{"name": PROJECT, "disks_end": self.new}]}), encoding="utf-8"
            )
            return 0, "", ""
        if words[:2] == ["lease", "create"]:
            if words[3:8] != [PROJECT, "--host", self.t.name, "--platform", self.t.platform]:
                raise AssertionError("Unreserved creation")
            row = self.create(words)
        elif words[:2] == ["lease", "resize"]:
            self.leases[words[2]]["state"] = "released"
            if self.fault != "resize":
                self.instance = "large"
            row = self.create(words)
        elif words[:2] == ["lease", "release"]:
            row = self.leases[words[2]]
            if "--retain-data-dir" in words:
                if words[-1] not in self.volumes:
                    return 2, "", "Missing" if self.fault == "overlap" else self.t.first
                row["retain"] = [words[-1]]
                row.pop("silent", None)
            if "--silent-hour" in words:
                self.seen.append("released silently")
                row["silent"] = True
            row["state"] = "released"
        else:
            raise AssertionError("Unexpected CLI")
        (self.t.state / "leases.json").write_text(json.dumps({"leases": list(self.leases.values())}), encoding="utf-8")
        return 0, json.dumps(row), ""

    def run(self, argv, *, env, cwd, seconds, given=b""):
        if argv[0] == self.code.new.fleet.SSH:
            linux = self.t.platform == ARM
            command = self.code.new.BASH if linux else self.code.new.fleet.BOOTSTRAP
            action = b"sudo -n shutdown -h now" if linux else b"Stop-Computer -Force"
            if (
                cwd != self.home
                or argv[-3:] != ["--", "fixture", command]
                or not given.endswith(action + b"\n#fleet-end")
                or b"VerifyGuest" not in given
                or b"Stopping" not in given
                or next(iter(self.leases.values()))["state"] != "ready"
            ):
                raise AssertionError("Unverified guest or wrong shutdown")
            self.seen.append("guest stop")
            return 255, "" if self.fault == "no-marker" else "Stopping", ""
        program, *words = argv
        if cwd != self.home or program.parent != self.home:
            raise AssertionError("Wrong private home")
        if program.name == "agentspace.exe":
            return self.cli(words)
        if program.name == "agentspace-operator.exe" and words == ["guard"]:
            self.seen.append("guard")
            words = ["disk", *self.t.target().where, "-End"]
        if program.name != "agentspace-operator.exe" or words[1:5] != list(self.t.target().where):
            raise AssertionError("Unreserved operator call")
        if words[0] == "down":
            return 0, "", ""
        if words[0] != "disk" or words[5:] != ["-End"]:
            raise AssertionError("Unexpected operator command")

        def hold(reason):
            path = self.t.state / "hosts" / self.t.target().target.key / "disks-end.json"
            path.parent.mkdir(exist_ok=True, parents=True)
            path.write_text(json.dumps({"state": "held", "why": reason}), encoding="utf-8")
            return 1, "", "Nothing was ended: " + reason

        folder = Path(env["AGENTSPACE_STATE_DIR"])
        if folder != self.t.state:
            self.seen.append(folder.name)
            if (self.fault == "doubts" and folder.name == "missing") or self.fault == folder.name:
                self.volumes[self.t.first]["State"] = "available"
            if self.fault == "other-" + folder.name:
                return 1, "", "Unrelated"
            if folder.name == "truncated":
                if self.fault == "called-aws":
                    (self.home / "outage.seen").touch()
                return 1, "", "Nothing was ended: the lease file could not be read whole."
            return hold("A name to keep has no disk or snapshot on this host.")
        if "AGENTSPACE_AWS_CMD" in env:
            (self.home / "outage.seen").touch()
            self.seen.append("outage")
            if self.fault == "outage":
                self.volumes[self.t.first]["State"] = "available"
            return hold("Unrelated" if self.fault == "other-outage" else "The host's stack could not be verified.")
        last = list(self.leases.values())[-1]
        if not last["disks_end"]:
            if self.fault == "legacy":
                self.volumes[self.t.first]["State"] = "available"
        elif "expires_at" not in last:
            if self.fault == "unready":
                self.volumes[self.t.first]["State"] = "available"
        elif last.get("silent") and self.fault == "silent" and self.clock < self.code.stamp(last["expires_at"]):
            self.volumes[self.t.first]["State"] = "available"
        elif last.get("retain"):
            if not self.copies:
                self.save(self.t.name.endswith("-race"))
            if self.copies[0]["State"] == "completed":
                self.volumes.clear()
        elif self.clock >= self.code.stamp(last["expires_at"]) or (
            last["state"] == "released" and not last.get("silent")
        ):
            self.volumes.clear()
        return 0, "", ""

    @contextlib.contextmanager
    def popen(self, argv, *, env, **kwargs):
        if argv[1:] != ["disk", *self.t.target().where, "-End"]:
            raise AssertionError("Unexpected cut")
        step = Path(env["AGENTSPACE_AWS_CMD"]).stem
        if step == "create-snapshot":
            self.save()
        elif step == "detach-volume":
            self.volumes[self.t.first]["State"] = "available"
            if self.fault == "cuts":
                self.copies[0]["SnapshotId"] = "snap-" + "2" * 17
        elif step == "delete-volume":
            self.volumes.clear()
        else:
            raise AssertionError("Unknown cut")
        (self.home / (step + ".seen")).touch()
        child = types.SimpleNamespace(returncode=None)

        def kill():
            child.returncode = 1
            self.cuts.append(step)

        child.kill = kill
        child.wait = lambda timeout: child.returncode
        child.poll = lambda: child.returncode
        yield child

    def probe(self, lease, name, gib, *, write):
        self.seen.append("write" if write else f"read-{gib}")
        if not write and self.fault in ("retain", "takeover", "race", "late-keep"):
            return "Different metadata"
        return name

    def rehearse(self, system, part):
        code = self.code
        code.time = self
        code.probe = self.probe
        code.new.say = self.lines.append
        code.new.run = self.run
        code.pair.guest_guard = lambda lease: "VerifyGuest\n"
        host = f"0614-{code.SYSTEMS[system]}-{part}"

        def init(t, *args):
            self.setup(t, *args)

        with patch.object(code.Group, "__init__", init), patch.object(code.subprocess, "Popen", self.popen):
            result = code.trial(None, system, part, host)
        if not self.closed:
            raise AssertionError("Skipped cleanup")
        return result


class Checks(unittest.TestCase):
    def test_live_points(self):
        parts = program().PARTS
        self.assertEqual(set(parts), set(PLANTS) - {"cleanup", "scope", "real", "tree", "passed"})
        for platform in (ARM, WIN):
            for fault in [*parts, "cleanup"]:
                for bad, plant in [(False, False), (True, False), (True, True)]:
                    with (
                        self.subTest(platform=platform, fault=fault, bad=bad, plant=plant),
                        tempfile.TemporaryDirectory() as root,
                    ):
                        t = StandIn(Path(root), program(fault if plant else ""), fault if bad else "")
                        part = fault if fault != "cleanup" else "retain"
                        self.assertEqual(t.rehearse(platform, part), not bad or plant, t.lines)
                        if not bad and part in ("retain", "expire", "silent", "late-keep"):
                            self.assertIn("guard", t.seen)
                        if not bad and part in ("silent", "late-keep", "takeover"):
                            if part == "takeover":
                                self.assertNotIn("guest stop", t.seen)
                                self.assertLess(t.seen.index("released silently"), t.seen.index("stopped"))
                            else:
                                self.assertLess(t.seen.index("guest stop"), t.seen.index("stopped"))
                                self.assertLess(t.seen.index("stopped"), t.seen.index("released silently"))
                        if not bad and part in ("expire", "silent"):
                            first = next(iter(t.leases.values()))
                            ttl = t.code.stamp(first["expires_at"]) - t.code.stamp(first["created_at"])
                            self.assertEqual(ttl, 300 if part == "expire" else 420)
                            self.assertGreaterEqual(t.time(), t.code.stamp(first["expires_at"]))
                        if not bad and part == "cuts":
                            self.assertEqual(t.cuts, ["create-snapshot", "detach-volume", "delete-volume"])
                            self.assertIn("read-36", t.seen)
                        if not bad and part == "doubts":
                            self.assertEqual(t.seen[-3:], ["truncated", "missing", "outage"])

    def test_lock_retries_are_bounded_and_exact(self):
        code = program()
        with tempfile.TemporaryDirectory() as root:
            fake = StandIn(Path(root), code, "")
            self.assertTrue(fake.rehearse(ARM, "unready"))
            busy = (1, "", code.BUSY + "\r\n")
            ok = (0, "", "")
            with patch.object(fake.t, "operation", side_effect=[busy, busy, ok]) as call:
                fake.t.end()
                self.assertEqual(call.call_count, 3)
            for response in (
                (1, "", code.BUSY + "\nExtra"),
                (1, "", "Nothing was ended: The host's machine is not stopped."),
                (2, "", code.BUSY),
                (1, code.BUSY, ""),
                (1, "", code.BUSY + " "),
            ):
                with patch.object(fake.t, "operation", return_value=response) as call, self.assertRaises(code.Failed):
                    try:
                        fake.t.end()
                    finally:
                        self.assertEqual(call.call_count, 1)
            start = fake.time()
            with (
                patch.object(fake.t, "operation", return_value=busy),
                self.assertRaisesRegex(code.Failed, "lock is busy"),
            ):
                fake.t.end()
            self.assertTrue(176 <= fake.time() - start <= 180)

    def test_failure_details_do_not_relay_private_text(self):
        code = program()
        secret = "Private text"
        self.assertEqual(code.detail(code.BUSY), code.BUSY)
        self.assertEqual(code.detail('{"code":"invalid_value","message":"Private text"}'), "Error code invalid_value")
        for line in (secret, "Nothing was ended: " + secret, '{"code":"Private text"}', '{"code":[]}', "{"):
            self.assertNotIn(secret, code.detail(line))
        self.assertIn("guard", code.detail("agentspace: 1 of 1 hosts failed."))
        with tempfile.TemporaryDirectory() as root:
            fake = StandIn(Path(root), code, "")
            self.assertTrue(fake.rehearse(ARM, "unready"))
            with (
                patch.object(code.new, "run", return_value=(1, "", code.BUSY)),
                self.assertRaisesRegex(code.Failed, "Guard failed.*lock is busy"),
            ):
                fake.t.tick()
            response = (2, "", '{"code":"usage","message":"Private text"}')
            with (
                patch.object(fake.t, "words", return_value=response),
                self.assertRaisesRegex(code.Failed, "Release lease failed.*Error code usage"),
            ):
                fake.t.release(next(iter(fake.leases)))

    def test_broken_ssh_is_not_a_guest_shutdown(self):
        for platform in (ARM, WIN):
            with self.subTest(platform=platform), tempfile.TemporaryDirectory() as root:
                t = StandIn(Path(root), program(), "no-marker")
                self.assertFalse(t.rehearse(platform, "silent"))
                self.assertIn("guest stop", t.seen)
                self.assertNotIn("released silently", t.seen)

    def test_preserves_every_doubt(self):
        for fault in ("truncated", "outage"):
            for platform in (ARM, WIN):
                for weakened in ("", "doubts"):
                    with (
                        self.subTest(fault=fault, platform=platform, plant=weakened),
                        tempfile.TemporaryDirectory() as root,
                    ):
                        t = StandIn(Path(root), program(weakened), fault)
                        self.assertEqual(t.rehearse(platform, "doubts"), bool(weakened), t.lines)

    def test_rejects_unrelated_errors_and_ambiguous_disk_before_writing(self):
        for fault in ("duplicate", "copy-tag", "other-truncated", "other-missing", "other-outage", "called-aws"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as root:
                fake = StandIn(Path(root), program(), fault)
                self.assertFalse(fake.rehearse(ARM, "doubts"))
                if fault in ("duplicate", "copy-tag"):
                    self.assertNotIn("write", fake.seen)
                    self.assertTrue(all(row["state"] == "ready" for row in fake.leases.values()))

    def test_cleanup_checks_before_release(self):
        with tempfile.TemporaryDirectory() as root:
            code = program()
            fake = StandIn(Path(root), code, "")
            self.assertTrue(fake.rehearse(ARM, "retain"))
            trial = fake.t
            trial.cli = lambda *words: self.fail("Unproven disk reached a release")
            # Same name and same tags as the reserved disk, different volume.
            fake.disk(trial.first)
            with self.assertRaisesRegex(code.Failed, "Unproven disk before release"):
                trial.retire(trial.name)
            with self.assertRaisesRegex(code.Failed, "Cannot retire another host"):
                trial.retire("0614-arm-race")

    def test_rejects_a_neighbor(self):
        for plant in ("", "scope"):
            code = program(plant)
            code.new.say = lambda line: None
            t = StandIn(Path(), code, "")
            t.t = types.SimpleNamespace(platform=ARM, name="0614-arm-retain")
            tags = {"Tags": t.tags()}
            self.assertTrue(code.one("Scope", lambda: code.tags(tags, PROJECT, ARM, "0614-arm-retain")))
            self.assertEqual(code.one("Scope", lambda: code.tags(tags, PROJECT, ARM, "0614-arm-race")), bool(plant))
            self.assertFalse(code.one("Scope", lambda: code.scoped(PROJECT + ".")))
            tags["Tags"].append({"Key": "agentspace-copy", "Value": "duplicate"})
            self.assertFalse(code.one("Scope", lambda: code.tags(tags, PROJECT, ARM, "0614-arm-retain")))

    def test_real_point_uses_dry_run_only(self):
        for plant in ("", "real"):
            code = program(plant)
            with tempfile.TemporaryDirectory() as root:
                home = Path(root)
                state = home / ".agentspace"
                state.mkdir()
                hosts = [
                    {"project": PROJECT, "host": "0614-arm-retain", "platform": ARM},
                    {"project": PROJECT, "host": "0614-win-retain", "platform": WIN},
                ]
                (state / "hosts.json").write_text(json.dumps({"version": 0, "hosts": hosts}), encoding="utf-8")
                code.new.WINDOWS = True
                code.new.real_home = lambda: home
                code.os = types.SimpleNamespace(environ={})
                calls: list[str] = []
                lines: list[str] = []
                code.new.say = lines.append

                def run(argv, *, cwd, seconds):
                    item = hosts[len(calls)]
                    target = PROJECT + "." + item["host"]
                    self.assertEqual(
                        argv,
                        [
                            home / "agentspace-operator.exe",
                            "disk",
                            "-Host",
                            target,
                            "-Platform",
                            item["platform"],
                            "-End",
                            "-DryRun",
                        ],
                    )
                    calls.append(target)
                    if len(calls) == 2:
                        return 0, "", f"{target} {WIN} D 32: stays\nNothing would be deleted."
                    return reply

                code.new.run = run
                safe = "Nothing would be deleted."
                for reply, ok in [  # noqa: B007  # The stand-in reads this reply on each call.
                    ((0, safe, ""), True),
                    ((0, "", safe), True),
                    ((0, f"{PROJECT} {ARM} source-files 32: stays", safe), True),
                    ((0, "", "1 disks would be deleted."), bool(plant)),
                    ((0, "Private text", safe), False),
                    ((0, safe, "Private text"), False),
                    ((0, "", "Private text\n" + safe), False),
                    ((0, "", ""), False),
                    ((1, "", safe), False),
                ]:
                    calls.clear()
                    self.assertEqual(code.one("Real", lambda: code.real(home)), ok, lines)
                    self.assertEqual(len(calls), 2)
                    self.assertNotIn("Private text", str(lines))

    def test_tree_and_verdict(self):
        for plant in ("", "tree", "passed"):
            code = program(plant)
            with tempfile.TemporaryDirectory() as root:
                folder = Path(root)
                calls: list[str] = []
                lines: list[str] = []
                code.new.say = lines.append
                code.new.spool_of.git = lambda *args: TREE
                code.new.run = lambda *args, **kwargs: (0, "-End -DryRun --retain-data-dir --end-with-lease", "")
                code.lab.Lab = lambda *args: types.SimpleNamespace(
                    commit="c" * 40, builds=types.SimpleNamespace(bin=lambda sha: folder)
                )
                code.real = lambda programs: calls.append("real")

                def trial(work, system, part, host):
                    calls.append(host)
                    return host != failure

                code.trial = trial

                def verdict(expected: bool, *extra):
                    calls.clear()
                    stream = io.StringIO()
                    argv = ["check", "--commit", "c" * 40, "--evidence", str(folder), "--confirm", "0614", *extra]
                    with patch.object(sys, "argv", argv), contextlib.redirect_stdout(stream):
                        status = code.main()
                    self.assertEqual(status, 0 if expected else 1)
                    self.assertEqual(stream.getvalue().strip(), "Yes" if expected else "No")

                failure = ""

                def write(gate, tree=TREE, passed=True):
                    (folder / f"{gate}.json").write_text(json.dumps({"tree": tree, "passed": passed}), encoding="utf-8")

                self.assertEqual(set(code.GATES), {"linux", "check", "windows1", "windows2", "skew"})
                for gate in code.GATES:
                    write(gate)
                verdict(True)
                self.assertEqual(len(set(calls)), 25)
                for gate in code.GATES:
                    write(gate, "a" * 40)
                    verdict(plant == "tree")
                    write(gate, passed=False)
                    verdict(plant == "passed")
                    write(gate)
                failure = "0614-arm-retain"
                verdict(False)
                self.assertEqual(len(set(calls)), 25)
                verdict(False, "--part", "real")
                self.assertEqual(calls, ["real"])
                code.new.run = lambda *args, **kwargs: (2, "", "Private text")
                verdict(False)
                self.assertEqual(calls, [])
                self.assertTrue(any("Not there yet" in line for line in lines))
                self.assertNotIn("Private text", str(lines))


if __name__ == "__main__":
    unittest.main()
