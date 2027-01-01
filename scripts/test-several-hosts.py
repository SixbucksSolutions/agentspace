# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Offline D260 L4 rehearsal. Run each wrong answer against the check and a weakened copy (#0728)."""

import contextlib
import hashlib
import importlib
import io
import json
import os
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
SOURCE = (HERE / "several-hosts.py").read_text(encoding="utf-8")
ARM = "linux/arm64"
WIN = "windows/amd64"
A, B = "0615-proof-a", "0615-proof-b"

# Each replacement removes exactly the condition exercised by that row's wrong answer.
PLANTS = {
    "Linux pair": ('len({x.host.record()["instance_id"] for x in leases}) == count', "True"),
    "Windows pair": ('len({x.host.record()["instance_id"] for x in leases}) == count', "True"),
    "Linux disks": ("all(writes + reads)", "all(writes)"),
    "Windows disks": ("all(writes + reads)", "all(writes)"),
    "Linux stop": ("down and alive and kept and files and logged", "down and kept and files and logged"),
    "Windows stop": ("down and alive and kept and files and logged", "down and alive and files and logged"),
    "Requests": (
        '(body["project"], body["host"]) != (host.group.project, host.key)',
        'body["project"] != host.group.project',
    ),
    "Status": ('current[x.host.key]["Last used"] == "now"', "True"),
    "Refusals": ("code == 2", "True"),
    "Resize": ('a.host.record()["instance_type"] != old_type', "True"),
    "Idle": ("seconds >= 3600", "True"),
    "Retire": ("and snapshot(b) == before\n        and marker", "and marker"),
    "Upgrade": ("settings[0] == settings[1] == settings[2]", "True"),
    "GPU": ('names == [f"{group.project}-{x.host.name}" for x in leases]', "True"),
    "Ninth": ('doc["reasons"][0]["code"] == "no_capacity"', "True"),
    "Twelve": ("100 * first <= 115 * second", "100 * first <= 116 * second"),
    "Cleanup": ("left = group.close()", "left = group.close()[:0]"),
}


def program(plant: str = "") -> Any:
    source = SOURCE
    if plant:
        needle, weakened = PLANTS[plant]
        if source.count(needle) != 1:
            raise AssertionError(f"Stale plant for {plant}")
        source = source.replace(needle, weakened)
    module = types.ModuleType("several")
    with patch.dict(sys.modules, several=module), patch.object(sys, "path", [str(HERE), *sys.path]):
        exec(compile(source, "several-hosts.py", "exec"), module.__dict__)  # noqa: S102  # Only the checked-in script with this test's own substitution.
    return module


class Lab:
    """A private home and made-up replies. No AWS, SSH, keeper or lease executable starts."""

    def __init__(self, root: Path, fault: str):
        self.root, self.fault = root, fault
        self.seconds = 0.0
        self.closed: list[str] = []
        self.groups: list[Group] = []
        self.made: list[str] = []
        self.local = threading.local()
        self.lock = threading.Lock()
        (root / ".agentspace").mkdir()

    def group(self, tag, platform, **kwargs):
        g = Group(self, tag, platform)
        self.groups.append(g)
        return g

    def sleep(self, seconds):
        self.seconds += seconds

    def monotonic(self):
        return self.seconds

    def time(self):
        return 1000.0 + getattr(self.local, "delay", 0.0)


class Group:
    def __init__(self, lab, tag, platform):
        self.lab, self.tag, self.platform = lab, tag, platform
        self.project = "v0615-" + tag
        self.home = lab.root / tag
        self.state = self.home / ".agentspace"
        self.ssh = self.home / "ssh"
        self.state.mkdir(parents=True)
        (self.ssh / "agentspace.d").mkdir(parents=True)
        self.hosts: dict[str, Any] = {}
        self.leases: dict[str, Any] = {}
        self.reserved: set[str] = set()
        self.new = tag != "old"

    def bind_disk(self, host, instance):
        if self.hosts[host]["instance_id"] != instance:
            raise AssertionError("Unexpected machine")
        return host

    def reserve(self, host, disk):
        self.reserved.add(host)

    def key(self, host):
        return (
            self.project if host == "architect" else self.project + "." + self.platform.replace("/", "-") + "." + host
        )

    def close(self):
        self.lab.closed.append(self.tag)
        return ["Unretired"] if self.lab.fault == "Cleanup" and self.tag == "solo0" else []

    def retire(self, host):
        del self.hosts[host]
        if self.lab.fault == "Retire":
            (self.state / "known_hosts").write_text(f"agentspace-host.{self.key(B)} other-key\n")

    def upgrade(self):
        self.new = True

    def start_keeper(self):
        for pid, (name, doc) in enumerate(self.leases.items(), 1):
            data = dict(
                host=name, alias=doc["ssh"]["host_alias"], lease_id=doc["id"], pid=pid, process_started_at="start"
            )
            (self.state / f"board-holder.{self.key(name)}.json").write_text(json.dumps(data))

    def operator(self, *args):
        if args[0] == "sync":
            return ""
        text = ""
        for host, rec in self.hosts.items():
            state = "running" if self.leases[host]["state"] == "ready" else "stopped"
            last = "never" if self.lab.fault == "Status" and host == B else "now"
            text += f"Host      {self.key(host)} (stack), ready\nHostname  {host}\nLast used {last}\nInstance  {rec['instance_id']}\nState     {state}\nLeases    1 live\n"
        return text

    def cli(self, verb, action, *args):
        with self.lab.lock:
            if action == "create":
                return self.create(list(args))
            if action == "list":
                assert args == ("--project", self.project, "--all")
                if self.lab.fault == "Empty inventory":
                    return 0, json.dumps({"leases": []}), ""
                return 0, json.dumps({"leases": list(self.leases.values())}), ""
            row = next(x for x in self.leases.values() if x["id"] == args[0])
            if action == "release":
                row["state"] = "released"
                (self.state / "release.log").write_text(
                    f"Now lease={args[0]} stop asked project={self.project} platform={self.platform} host={self.key(A)}\n"
                )
            if (
                action == "get"
                and row["size"] == "l"
                and self.tag == "pair"
                and row["host"] == A
                and self.lab.seconds >= 3600
            ):
                row["state"] = "released"
                row["released_at"] = "2026-01-01T00:59:59Z" if self.lab.fault == "Idle" else "2026-01-01T01:00:00Z"
                (self.state / "idle.log").write_text(
                    f"Now alive acted project={self.project} platform={ARM} host={self.key(A)} last=2026-01-01T00:00:00Z released=1 of=1\n"
                )
            return 0, json.dumps(row), ""

    def create(self, args):
        platform = args[args.index("--platform") + 1]
        host = args[args.index("--host") + 1] if "--host" in args else "" if self.new else "architect"
        if not host or host == "host-001" or platform != self.platform:
            code = 1 if self.lab.fault == "Refusals" and "--yes" in args else 2
            err = {
                "code": "invalid_value" if host else "usage",
                "field": "host",
                "message": f"{A} ({ARM}) and {B} ({ARM})",
            }
            reading = "That request is parsed as CPU: 4.\n" if platform != self.platform else ""
            return code, "", reading + json.dumps({"error": err} if self.lab.fault == "Wrapped" else err)
        if host not in self.reserved:
            raise AssertionError("Unreserved host")
        if host == "0615-limit-8":
            reason = "other" if self.lab.fault == "Ninth" else "no_capacity"
            return (
                0,
                json.dumps(
                    dict(
                        project=self.project,
                        host=host,
                        state="unsatisfiable",
                        reasons=[dict(code=reason, message="Ask the keeper about 8")],
                    )
                ),
                "",
            )
        self.lab.made.append(host)
        size = args[args.index("--size") + 1]
        num = len(self.lab.made)
        ident = f"{num:08x}-made-up"
        record = dict(
            project=self.project,
            stack=("agentspace-host-" if platform == ARM else "agentspace-windows-amd64-host-") + self.project,
            state="ready",
            platform=platform,
            instance_id=self.key(host),
            instance_type=size,
        )
        doc: dict[str, Any] = dict(
            project=self.project,
            state="ready",
            platform=platform,
            size=size,
            id=ident,
            ssh={"host_alias": f"agentspace-{self.project}-{ident[:8]}"},
        )
        if self.new:
            record["stack"] += "--" + host
            doc["host"] = record["host"] = host
        if "--gpu" in args:
            doc["gpu"] = "l4"
        if host == B and self.lab.fault == "Linux pair" and platform == ARM:
            record["instance_id"] = self.key(A)
        if host == B and self.lab.fault == "Windows pair" and platform == WIN:
            record["instance_id"] = self.key(A)
        if self.lab.fault == "Resize":
            record["instance_type"] = "m"
        first = host not in self.hosts
        self.hosts[host] = record
        self.leases[host] = doc
        (self.state / "leases.json").write_text(json.dumps({"leases": list(self.leases.values())}))
        (self.state / "hosts.json").write_text(json.dumps({"hosts": list(self.hosts.values())}))
        (self.ssh / "agentspace.d" / f"agentspace-project.{self.key(host)}").write_text(
            f"{self.project}-{host}.{self.project}.project.agentspace"
        )
        if host == B:
            (self.state / "known_hosts").write_text(f"agentspace-host.{self.key(host)} test-key\n")
        message = f"Host {host} of {self.project} is new, and is made for this lease." if first else "There"
        self.lab.local.delay = 2
        if self.tag == "many":
            self.lab.local.delay = {"Twelve": 116, "At limit": 115, "Faster": 90}.get(self.lab.fault, 100)
        elif self.tag.startswith("solo"):
            self.lab.local.delay = 100
        return 0, json.dumps(doc), message


class Probes:
    def __init__(self, lab):
        self.lab = lab
        self.reads: dict[str, int] = {}
        self.sessions = 0

    def ssh(self, lease, command, alias=None, **kwargs):
        host = lease.host
        group = host.group
        fault = self.lab.fault
        if "curl" in command and "8811" in command:
            return "Board"
        if "instance/project" in command:
            if fault == "SSH":
                raise RuntimeError("Made-up probe failure")
            return "Wrong" if fault == "Project tag" else "Match"
        if "agentspace-ask" in command:
            request = command.split("'")[3]
            key = host.key if fault != "Requests" else "other"
            body = json.dumps(dict(project=group.project, host=key, text=request))
            with (self.lab.root / ".agentspace/requests.log").open("a") as log:
                log.write(json.dumps(dict(form="request", body=body)) + "\n")
            if fault == "Bare receipt":
                return "Sent to agentspace"
            return "agentspace-ask: Sent to agentspace's keeper. The answer comes into this session."
        if "tailscale.exe" in command:
            return group.project + "-" + host.name + ("-wrong" if fault == "GPU" else "")
        if fault == "Project tag" and group.platform == ARM and group.tag == "pair" and "set -C" in command:
            self.lab.made.append("Unsafe write")
        if "sha256sum" not in command and "Get-FileHash" not in command:
            raise AssertionError("Unexpected command")
        expected = hashlib.sha256(group.hosts[host.name]["instance_id"].encode()).hexdigest()
        if "meta-data/instance-id" not in command or expected not in command:
            raise AssertionError("Missing guest identity check")
        self.reads[host.key] = self.reads.get(host.key, 0) + 1
        if (
            self.reads[host.key] == 2
            and host.name == A
            and fault == ("Windows disks" if group.platform == WIN else "Linux disks")
        ):
            return "Wrong"
        return hashlib.sha256(f"{group.project}-{host.name}".encode()).hexdigest()

    def ec2(self, host, command, *args):
        if command != "describe-instances":
            raise AssertionError("Unexpected AWS call")
        text = f"agentspace - project: agentspace - Linux/arm64 - {host.name} - #0615-check"
        return dict(
            Reservations=[
                dict(
                    Instances=[
                        dict(InstanceId=host.group.hosts[host.name]["instance_id"], Tags=[dict(Key="Name", Value=text)])
                    ]
                )
            ]
        )

    def config(self, group, args, probe):
        if args[1] != "-G":
            raise AssertionError("Unexpected local program")
        k = "other" if self.lab.fault == "Upgrade" and args[2].startswith("host-001") else "key"
        return f"hostkeyalias {k}\nidentityfile private\nproxycommand proxy\nuser user"

    def session(self, lease, alias):
        count = 0
        self.sessions += 1

        def responds():
            nonlocal count
            count += 1
            if count == 2 and self.lab.fault == "Windows stop" and lease.host.group.platform == WIN:
                path = lease.host.group.state / f"board-holder.{lease.host.key}.json"
                item = json.loads(path.read_bytes())
                item["pid"] += 1
                path.write_text(json.dumps(item))
            return not (
                count == 2
                and self.sessions == 1
                and self.lab.fault == "Linux stop"
                and lease.host.group.platform == ARM
            )

        return types.SimpleNamespace(responds=responds, close=lambda: None)


def exercise(fault="", plant="", trial=None):
    code = program(plant)
    with tempfile.TemporaryDirectory() as root:
        lab = Lab(Path(root), fault)
        probes = Probes(lab)
        output = io.StringIO()
        with (
            patch.dict(os.environ, USERPROFILE=root, HOME=root, AWS_CONFIG_FILE=str(lab.root / "nothing")),
            patch.object(code, "time", lab),
            patch.object(code, "Lab", lambda *args: lab),
            patch.object(code, "os", types.SimpleNamespace(name="nt", environ=os.environ)),
            patch.object(code, "Connection", probes.session),
            patch.object(code, "run", probes.config),
            patch.object(code.Host, "ec2", lambda *args: probes.ec2(*args)),
            patch.object(code.Lease, "ssh", lambda *args, **kwargs: probes.ssh(*args, **kwargs)),
            patch.object(sys, "argv", ["check", "--commit", "trial", "--confirm", "0615", *([trial] if trial else [])]),
            patch("subprocess.Popen", side_effect=AssertionError("No real programs in this test")),
            contextlib.redirect_stdout(output),
        ):
            result = code.main()
        return result, output.getvalue(), lab


class TestAnswers(unittest.TestCase):
    def test_complete_run(self):
        result, table, lab = exercise()
        self.assertEqual(result, 0, table)
        self.assertEqual(set(PLANTS), set(program().POINTS))
        self.assertEqual(table.splitlines()[-1], "Yes")
        self.assertCountEqual(lab.closed, [g.tag for g in lab.groups])
        self.assertGreaterEqual(lab.seconds, 3600)
        self.assertEqual(len(lab.made), 40)

    def test_every_wrong_answer_turns_red_and_a_loosened_check_would_miss_it(self):
        for point in PLANTS:
            with self.subTest(point=point):
                result, table, lab = exercise(point)
                self.assertEqual(result, 1, table)
                self.assertEqual(table.splitlines()[-1], "No")
                self.assertRegex(table, rf"(?m)^{point} \| [\d.]+s \| No \| (?!Not run)", table)
                self.assertCountEqual(lab.closed, [g.tag for g in lab.groups])
                result, table, _ = exercise(point, point)
                self.assertEqual(result, 0, table)

    def test_trials_are_never_full_evidence(self):
        for mode in ("--pair", "--stop"):
            result, table, lab = exercise(trial=mode)
            self.assertEqual(result, 1, table)
            self.assertIn("Linux disks passed", table)
            self.assertEqual("Linux stop passed" in table, mode == "--stop")
            self.assertEqual(table.splitlines()[-1], "No")
            self.assertCountEqual(lab.closed, ["pair", "old"] if mode == "--stop" else ["pair"])
            self.assertEqual("Upgrade passed" in table, mode == "--stop")

    def test_short_refusal_run_checks_the_flat_error_and_the_sender_receipt(self):
        for fault in ("", "Wrapped", "Bare receipt"):
            with self.subTest(fault=fault):
                result, table, lab = exercise(fault, trial="--refusals")
                self.assertEqual(result, 1, table)
                self.assertEqual(table.splitlines()[-1], "No")
                self.assertEqual(lab.closed, ["pair"])
                self.assertEqual(len(lab.made), 2)
                for row in ("Linux pair", "Linux disks", "Status", "Cleanup"):
                    self.assertIn(row + " passed", table)
                self.assertEqual("Refusals passed" in table, fault != "Wrapped")
                self.assertEqual("Requests passed" in table, fault != "Bare receipt")
                self.assertNotIn("Linux stop passed", table)
                self.assertNotIn("Upgrade passed", table)

    def test_wrong_guest_tag_aborts_before_writing(self):
        result, table, lab = exercise("Project tag")
        self.assertEqual(result, 1)
        self.assertNotIn("Unsafe write", lab.made)
        self.assertIn("Wrong volume or project tag", table)
        self.assertIn("Windows disks passed", table)
        self.assertIn("pair", lab.closed)

    def test_empty_lease_list_cannot_prove_a_refusal(self):
        result, table, _ = exercise("Empty inventory")
        self.assertEqual(result, 1)
        self.assertIn("Missing original leases", table)

    def test_disk_ownership(self):
        """Use the real adapter against a private CA, fake CloudFormation and EC2 answers, and no executable."""
        with patch.dict(sys.modules), patch.object(sys, "path", [str(HERE), *sys.path]):
            adapter = importlib.import_module("several_hosts_lab")
        with (
            tempfile.TemporaryDirectory() as directory,
            patch("subprocess.Popen", side_effect=AssertionError("Unexpected external command")),
        ):
            group = object.__new__(adapter.Group)
            group._closed = False
            group.project = "v0615-test"
            group.region = "us-east-2"
            group.platform = WIN
            group.state = Path(directory)
            group.ssh = group.state / "ssh"
            (group.state / "ca").mkdir()
            (group.state / "ca/agentspace_ca.pub").write_text("test-key trial")
            item = adapter._Reservation(group.project, WIN, A, "D:32")
            group._reservations = {A: item}
            group._host = types.SimpleNamespace(patiently=lambda *args: self.fail("Unsafe operator call"))
            row = dict(
                project=group.project, platform=WIN, host=A, state="ready", instance_id="machine-a", stack=item.stack
            )
            for name, values in (("hosts", [row]), ("leases", [])):
                (group.state / f"{name}.json").write_text(json.dumps({name: values}))
            params = [
                dict(ParameterKey="HostName", ParameterValue=item.stack),
                dict(ParameterKey="CaPublicKey", ParameterValue="test-key trial"),
            ]
            stack = dict(
                StackName=item.stack, Parameters=params, Outputs=[dict(OutputKey="InstanceId", OutputValue="machine-a")]
            )
            tags = {"project": group.project, "platform": WIN, "host": A, "letter": "D"}
            volume = dict(
                State="in-use",
                Size=32,
                VolumeId="original",
                Attachments=[dict(State="attached", InstanceId="machine-a")],
                Tags=[dict(Key="agentspace-" + k, Value=v) for k, v in tags.items()],
            )
            group._stack = lambda _: stack
            group._volumes = lambda: [volume]
            group._stopped = lambda _: None
            with self.assertRaises(RuntimeError):
                group.retire(B)
            params[1]["ParameterValue"] = "test-key stranger"
            with self.assertRaises(RuntimeError):
                group.retire(A)
            params[1]["ParameterValue"] = "test-key trial"
            for state, machine in (("detaching", "machine-a"), ("attached", "machine-b")):
                volume["Attachments"] = [dict(State=state, InstanceId=machine)]
                with self.assertRaises(RuntimeError):
                    group.bind_disk(A, "machine-a")
            volume["Attachments"] = [dict(State="attached", InstanceId="machine-a")]
            with self.assertRaises(RuntimeError):
                group.retire(A)
            self.assertEqual(group.bind_disk(A, "machine-a"), "original")
            volume.update(Attachments=[], State="available", VolumeId="swapped")
            with self.assertRaises(RuntimeError):
                group.retire(A)
            self.assertFalse(item.retired)

    def test_failed_probe_allows_independent_trials(self):
        result, table, lab = exercise("SSH", trial="--stop")
        self.assertEqual(result, 1)
        self.assertIn("Linux disks failed", table)
        self.assertIn("Upgrade passed", table)
        self.assertIn("Cleanup passed", table)
        self.assertCountEqual(lab.closed, ["pair", "old"])

    def test_complete_scripts_on_stdin_and_masked_failure(self):
        code = program()
        for platform in (ARM, WIN):
            with self.subTest(platform=platform), tempfile.TemporaryDirectory() as directory:
                group = types.SimpleNamespace(home=Path(directory), env={}, platform=platform)
                lease = code.Lease(code.Host(group, A), "made-up", "private-alias", 0, 1, True)
                script = 'echo "Quoted"\necho Done'
                output = io.StringIO()
                with (
                    patch.dict(os.environ, USERPROFILE=directory, HOME=directory, clear=True),
                    patch.object(
                        code.new, "run", return_value=(17, "", "Previous\nMissing file private-alias token=fixture")
                    ) as fake,
                    contextlib.redirect_stdout(output),
                ):
                    with self.assertRaises(code.Failed):
                        lease.ssh(script, probe="Guest check")
                args = fake.call_args.args[0]
                self.assertEqual(args[-1], code.new.BASH if platform == ARM else code.new.fleet.BOOTSTRAP)
                self.assertNotIn(script, args)
                self.assertTrue(fake.call_args.kwargs["given"].endswith(script.encode() + b"\n#fleet-end"))
                text = output.getvalue()
                for value in ("Previous", "fixture", "private-alias"):
                    self.assertNotIn(value, text)
                for value in ("Guest check", "exit 17", "Missing file"):
                    self.assertIn(value, text)

    def test_private_profile_without_moving_the_windows_ssh_include(self):
        code = program()
        with tempfile.TemporaryDirectory() as root:
            home = Path(root) / "private"
            ssh = Path(root) / "include"
            relay = types.SimpleNamespace(
                home=home,
                ssh=ssh,
                bin=home / "programs",
                make_home=home.mkdir,
                env={"HOME": str(home), "USERPROFILE": str(home), "AGENTSPACE_SSH_DIR": str(ssh)},
            )
            lab = types.SimpleNamespace(
                work=home, commit="fixture", builds=types.SimpleNamespace(bin=lambda _: relay.bin)
            )

            def verify_env(env):
                self.assertTrue("HOME" not in env)
                self.assertTrue(env["USERPROFILE"] == str(home))
                self.assertTrue(env["AGENTSPACE_STATE_DIR"] == str(home / ".agentspace"))
                self.assertTrue(env["AGENTSPACE_SSH_DIR"] == str(ssh))

            def keeper(*args, **kwargs):
                verify_env(kwargs["env"])
                self.assertTrue(bool(kwargs["env"].get("AGENTSPACE_GUARD_CMD")))
                return object()

            with (
                patch.object(code.new, "Host", return_value=relay),
                patch.object(code.new, "has_include", return_value=True),
                patch.object(code.new, "say", lambda _: None),
                patch.object(code.Group, "_prepare", lambda *_: None),
                patch.object(code.Group, "_registry", lambda _: {A: {}}),
                patch.object(code.Group, "_records", lambda *_: []),
                patch("subprocess.Popen", keeper),
            ):
                group = code.Group(lab, "pair", ARM, False, False, 8)
                verify_env(group.env)
                group.start_keeper()
                wrapper = (home / "holder-ssh.cmd").read_text()
                self.assertIn('set "HOME="', wrapper)
                self.assertNotIn('set "HOME=%USERPROFILE%"', wrapper)

    def test_speed_relative_to_twelve_projects(self):
        for case, status, elapsed, delta in (
            ("At limit", 0, "115.00", "+15.00%"),
            ("Twelve", 1, "116.00", "+16.00%"),
            ("Faster", 0, "90.00", "-10.00%"),
        ):
            with self.subTest(case=case):
                result, table, _ = exercise(case)
                self.assertEqual(result, status, table)
                self.assertIn(
                    f"One project {elapsed}s, twelve projects 100.00s. One project relative to twelve {delta}", table
                )

    def test_only_a_gone_or_reused_holder_is_clear(self):
        code = program()
        group = object.__new__(code.Group)
        group.project, group.platform, group.env = "fixture", ARM, {}
        item = types.SimpleNamespace(target=types.SimpleNamespace(key="fixture.key"), label="Fixture")
        group._reservations = {A: item}
        start = "2026-12-30T12:00:00.123Z"
        record = {"host": A, "pid": 123, "process_started_at": start}
        with tempfile.TemporaryDirectory() as root, patch.object(code.new, "say") as say:
            group.home = group.state = Path(root)
            path = group.state / "board-holder.fixture.key.json"
            path.write_text(json.dumps(record))
            for status, answer, clear in (
                (0, "Gone", True),
                (0, "2026-12-30T12:00:00.124Z", True),
                (0, start, False),
                (1, "Gone", False),
                (0, "", False),
                (0, "2026-12-30T12:00:00Z", False),
            ):
                with (
                    self.subTest(answer=answer, status=status),
                    patch.object(code.new, "run", return_value=(status, answer + "\r\n", "")) as probe,
                ):
                    self.assertEqual(not group._holders_left(), clear)
                    self.assertEqual(probe.call_args.kwargs["given"], b"123")
            self.assertEqual(say.call_count, 2)
            with patch.object(code.new, "run") as probe:
                for bad in ({"pid": True}, {"host": B}, {"process_started_at": "2026-02-30T12:00:00.123Z"}):
                    path.write_text(json.dumps(record | bad))
                    self.assertTrue(group._holders_left())
                path.write_text("{")
                self.assertTrue(group._holders_left())
                probe.assert_not_called()


if __name__ == "__main__":
    unittest.main()
