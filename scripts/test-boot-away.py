# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Rehearse the boot disk check with isolated fixtures and stand-ins (#0758)."""

import contextlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import types
import unittest
from pathlib import Path
from typing import Any
from unittest.mock import patch

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent / "live"
SCRIPT = HERE / "boot-away.py"
SOURCE = SCRIPT.read_text(encoding="utf-8")


def program(source: str = SOURCE) -> Any:
    module = types.ModuleType("boot")
    module.__file__ = str(SCRIPT)
    with patch.object(sys, "path", [str(HERE), *sys.path]):
        exec(compile(source, SCRIPT.name, "exec"), module.__dict__)  # noqa: S102  # Only the checked-in script and local test plants.
    return module


boot = program()


@unittest.skipUnless(sys.platform == "linux", "Linux filesystem probe")
class LinuxProbeTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.home = self.root / "home"
        self.home.mkdir()
        self.folder = self.home / ".boot-away-0754"
        self.payload = self.folder / "payload"
        self.key = self.root / "etc/ssh/ssh_host_ed25519_key.pub"
        self.key.parent.mkdir(parents=True)
        self.key.write_bytes(b"Fixture")

    def probe(self, seed="-", *, success=True, other_disk=False):
        script = boot.linux_probe(seed)
        self.assertTrue('root = Path("/")' in script)
        script = script.replace('root = Path("/")', "root = Path.cwd()")
        if other_disk:
            script = script.replace("disk = root.stat().st_dev", "disk = -1")
        result = subprocess.run(
            ["/bin/bash", "-eu"],
            cwd=self.root,
            env={
                "HOME": str(self.home),
                "USERPROFILE": str(self.home),
                "AWS_CONFIG_FILE": str(self.home / "aws-config"),
                "AGENTSPACE_STATE_DIR": str(self.home / "state"),
                "AGENTSPACE_SSH_DIR": str(self.home / "ssh"),
                "PATH": "/usr/bin:/bin",
            },
            input=script,
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        self.assertEqual(result.returncode == 0, success)
        self.assertFalse(result.stderr)
        self.assertTrue(re.fullmatch(r"[0-9a-f]{64}\n", result.stdout) if success else not result.stdout)
        return result.stdout

    def test_seed_only_once_on_boot_disk(self):
        with self.assertRaises(ValueError):
            boot.linux_probe("a" * 32 + "\n")
        self.probe(success=False)
        self.probe("b" * 32, success=False, other_disk=True)
        self.assertFalse(self.folder.exists())
        original = self.probe("a" * 32)
        self.probe("b" * 32, success=False)
        self.assertTrue(self.probe() == original)

    def test_payload_key_and_permissions(self):
        original = self.probe("a" * 32)
        with self.payload.open("r+b") as stream:
            stream.seek(-1, os.SEEK_END)
            last = stream.read(1)[0]
            stream.seek(-1, os.SEEK_END)
            stream.write(bytes([last ^ 1]))
        changed = self.probe()
        self.assertTrue(original != changed)
        self.key.write_bytes(b"Changed")
        replaced = self.probe()
        self.assertTrue(changed != replaced)
        self.payload.chmod(0o600)
        self.assertTrue(replaced != self.probe())
        os.removexattr(self.payload, "system.posix_acl_access")
        self.probe(success=False)

    def test_unexpected_files_and_links(self):
        self.probe("a" * 32)
        extra = self.folder / "extra"
        extra.touch()
        self.probe(success=False)
        extra.unlink()
        self.payload.unlink()
        self.probe(success=False)
        self.payload.symlink_to("linked")
        self.probe(success=False)


class WindowsProbeTests(unittest.TestCase):
    def test_seed_cannot_supply_script(self):
        for bad in ("", "a" * 31, "A" * 32, "0" * 32 + "\n", "'; exit 0; '"):
            with self.assertRaises(ValueError):
                boot.windows_probe(bad, gpu=False)

    @unittest.skipUnless(os.name == "posix", "Windows disk and ACL stand-ins run on Linux")
    def test_windows_inventory(self):
        """PowerShell reads real throwaway files. Stub the Windows drive, ACL and GPU checks."""
        pwsh = shutil.which("pwsh")
        if not pwsh:
            self.fail("PowerShell 7 required")
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            home = root / "Users/agent"
            home.mkdir(parents=True)
            key = root / "ProgramData/ssh/ssh_host_ed25519_key.pub"
            tool = root / "Program Files/PowerShell/7/pwsh.exe"
            for path in (key, tool):
                path.parent.mkdir(parents=True)
                path.write_bytes(b"before")
            env = {
                "HOME": str(home),
                "USERPROFILE": str(home),
                "PATH": os.defpath,
                "POWERSHELL_TELEMETRY_OPTOUT": "1",
            }

            def inventory(seed="-", *, is_boot="$true", acl="first", gpu=False, driver=0, viewer="Running", ok=True):
                script = boot.windows_probe(seed, gpu=gpu)
                for needle, value in (
                    ("Get-Process -Name explorer -ErrorAction SilentlyContinue", "$true"),
                    ("Get-Service -Name dcvserver -ErrorAction SilentlyContinue", f"@{{Status='{viewer}'}}"),
                    ("$clock.Elapsed.TotalSeconds -ge 600", "$true"),
                    (r'& "$env:SystemRoot\System32\nvidia-smi.exe" *> $null', f"$LASTEXITCODE={driver}"),
                    ("$root = 'C:\\'", "$root = (Get-Location).Path"),
                    ("Get-Disk -Partition (Get-Partition -DriveLetter C)", f"@{{IsBoot={is_boot}; IsOffline=$false}}"),
                    (
                        "(Get-Acl -LiteralPath $file.FullName).GetSecurityDescriptorSddlForm('Owner,Group,Access')",
                        f"'{acl}'",
                    ),
                ):
                    self.assertEqual(script.count(needle), 1)
                    script = script.replace(needle, value)
                result = subprocess.run(
                    [
                        pwsh,
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        "& ([scriptblock]::Create([Console]::In.ReadToEnd()))",
                    ],
                    input=script,
                    text=True,
                    capture_output=True,
                    check=False,
                    env=env,
                    cwd=root,
                    timeout=15,
                )
                self.assertEqual(result.returncode, 0 if ok else 1)
                self.assertFalse(result.stderr)
                answer = result.stdout.strip()
                self.assertTrue(re.fullmatch("[0-9A-F]{64}", answer) if ok else not answer)
                return answer

            seed = "a" * 32
            inventory(seed, is_boot="$false", ok=False)
            before = inventory(seed)
            inventory(seed, ok=False)
            self.assertEqual(inventory(), before)
            self.assertEqual(inventory(gpu=True), before)
            inventory(gpu=True, driver=1, ok=False)
            inventory(gpu=True, viewer="Stopped", ok=False)
            self.assertNotEqual(inventory(acl="changed"), before)
            times = key.stat()
            key.write_bytes(b"after!")
            os.utime(key, ns=(times.st_atime_ns, times.st_mtime_ns))
            self.assertNotEqual(inventory(), before)
            (home / "agentspace-boot-proof/z-extra").touch()
            inventory(ok=False)


class StandIn:
    """A single host with separate identities for the original and the restored volume."""

    def __init__(self, code: Any, part: str, fault: str):
        self.code = code
        self.part = part
        self.name = "0754-arm-" + part
        self.fault = fault
        self.instance = "instance"
        self.original = "vol-" + "1" * 17
        self.new = "vol-" + "2" * 17
        self.snapshot_id = "saved"
        self.launch = ""
        self.mapping = self.original
        self.state = "running"
        self.type = "small"
        self.snap = ""
        self.flag = True
        self.gib = 12
        self.gone = False
        self.round = 0
        self.disks: set[str] = set()
        self.copies: set[str] = set()
        self.calls: list[str] = []
        self.closed = False
        self.project = "v0754-" + "c" * 18
        self.target = self.verified = lambda: types.SimpleNamespace(target=types.SimpleNamespace(key="private"))
        self.reserve = lambda *args: None
        self.baseline = lambda: None
        self.warm_copy = lambda: {"State": "completed"}

    def timed_lookup(self):
        self.calls.append("lookup")
        if self.fault == "lookup":
            raise self.code.Failed("Missing machine")

    def log_tails(self):
        return []

    def close(self):
        self.closed = True
        if self.part == "retire" and (not self.gone or self.mapping or self.snap != "completed"):
            raise AssertionError("Retired without putting away")
        return ["leftover"] if self.fault == "cleanup" else []

    def observe(self) -> dict[str, Any]:
        rows = (
            [
                {
                    "DeviceName": "root",
                    "Ebs": {"VolumeId": self.mapping, "Status": "attached", "DeleteOnTermination": self.flag},
                }
            ]
            if self.mapping
            else []
        )
        return {
            "RootDeviceName": "root",
            "BlockDeviceMappings": rows,
            "LaunchTime": "launch",
            "State": {"Name": self.state},
            "InstanceType": self.type,
        }

    def volume(self, identity) -> dict[str, Any]:
        return {
            "VolumeId": identity,
            "State": "available",
            "Encrypted": True,
            "Size": self.gib,
            "VolumeType": "gp3",
            "Iops": 3000,
            "Throughput": 125,
            "Attachments": [],
            "SnapshotId": "older" if self.fault == "older" else self.snapshot_id,
            "Tags": [
                {"Key": "agentspace-boot", "Value": "private"},
                {"Key": "agentspace-boot-machine", "Value": self.instance},
            ],
        }

    def inventory(self, kind, field, value):
        if kind != "volumes" or field != "tag:agentspace-boot":
            raise AssertionError("Unexpected inventory")
        source = self.volume(self.original)
        source["State"] = "available" if self.fault == "extra-volume" else "deleting"
        return [source, self.volume(self.new)]

    def request(self, *, large=False, pending=False):
        self.round += 1
        if self.snap:
            self.calls.append("lease")
            if pending != (self.part == "saving"):
                raise AssertionError("Wrong lease path")
            if pending and self.fault == "late":
                raise self.code.Failed("Snapshot finished before arrival")
            if self.fault == "wrong-source":
                self.mapping = self.original if self.gone else self.new
            else:
                self.mapping = self.new if self.gone else self.original
        if large and self.fault != "resize":
            self.type = "large"
        self.flag = True
        self.state = "running"
        return 42.0

    def files(self, *, write=False):
        if write and self.round != 1:
            raise AssertionError("Reseeded disk")
        changed = (self.fault == "plain" and not self.snap and not write) or (self.fault == "files" and self.snap)
        return "changed" if changed else "digest"

    def release(self):
        self.state = "stopped"

    def keep_one(self):
        self.release()
        return "kept", "saved"

    def check_data(self, expected, snapshot):
        self.calls.append("data")
        if self.fault == "missing":
            raise self.code.Failed("No kept disk")

    def saved(self):
        return {"State": self.snap}

    def pass_once(self, action):
        self.calls.append(action)
        if action == "-BringBack":
            if self.fault != "skipped":
                self.mapping = self.new
        elif not self.snap:
            self.snap = "pending" if self.part == "saving" else "completed"
        elif self.mapping:
            self.mapping = ""
        else:
            self.gone = True

    def detached(self):
        return not self.mapping and not self.gone

    def deleted(self):
        return self.gone

    def cut(self, step):
        self.calls.append(step)
        if self.fault == "cut":
            raise self.code.Failed("Missed cut")
        if step == "create-tags":
            return
        if step in self.code.PUT.values():
            self.pass_once("-PutAway")
        elif step != "create-volume":
            self.mapping = self.new
            self.flag = step == "modify-instance-attribute"

    def run(self):
        with (
            patch.object(self.code, "Trial", return_value=self),
            patch.object(self.code, "cut", lambda t, step: t.cut(step)),
            patch.object(self.code.new, "say"),
            patch.object(self.code, "prove_preview"),
            patch.object(self.code, "cut_old"),
            patch.object(self.code.disk, "until", self.until),
        ):
            result = self.code.trial(None, "arm", self.part)
        if not self.closed:
            raise AssertionError("Skipped cleanup")
        return result

    @staticmethod
    def until(test, reason, seconds):
        if not test():
            raise RuntimeError(reason)


class LiveTests(unittest.TestCase):
    def test_all_jobs_and_failures(self):
        self.assertEqual(len(boot.JOBS), 16)
        self.assertEqual(len(set(boot.JOBS)), 16)
        self.assertEqual(boot.jobs(None, None), list(boot.JOBS))
        self.assertEqual(boot.jobs("manual", "arm"), [("arm", "manual")])
        for part in (
            "manual",
            "control",
            "round",
            "data",
            "save",
            "saving",
            "tag",
            "detach",
            "detached",
            "delete",
            "make",
            "attach",
            "flag",
            "retire",
        ):
            with self.subTest(part=part):
                host = StandIn(boot, part, "")
                self.assertTrue(host.run())
                if part in (*boot.PUT, *boot.BACK):
                    self.assertIn((boot.PUT | boot.BACK)[part], host.calls)
                    self.assertFalse(StandIn(boot, part, "cut").run())
                if part not in ("retire", "control"):
                    self.assertIn("lease", host.calls)
                    self.assertFalse(StandIn(boot, part, "files").run())
                    self.assertFalse(StandIn(boot, part, "wrong-source").run())
                self.assertEqual(host.calls.count("lookup"), int(part == "round"))
                self.assertEqual("-BringBack" in host.calls, part == "manual")
                self.assertFalse(StandIn(boot, part, "cleanup").run())
        for part, fault in [
            ("round", "plain"),
            ("round", "lookup"),
            ("manual", "skipped"),
            ("make", "extra-volume"),
            ("round", "older"),
            ("data", "resize"),
            ("data", "missing"),
            ("saving", "late"),
        ]:
            with self.subTest(part=part, fault=fault):
                self.assertFalse(StandIn(boot, part, fault).run())

    def test_refused_pass_reports_both_views_without_retry(self):
        host = StandIn(boot, "manual", "")
        machine = host.observe()
        volume = host.volume(host.new)
        volume["Attachments"] = [
            {"State": "attaching", "Device": "/dev/root", "InstanceId": "hidden", "VolumeId": host.new}
        ]
        for action in ("-PutAway", "-BringBack", "down", "-End"):
            with self.subTest(action=action):
                messages = []
                with (
                    patch.object(
                        host, "operator_call", create=True, return_value=(1, "", "Refused " + host.new)
                    ) as call,
                    patch.object(host, "observe", return_value=machine) as observe,
                    patch.object(host, "inventory", return_value=[volume]) as inventory,
                    patch.object(host, "look", create=True, side_effect=lambda: boot.Trial.look(host)),
                    patch.object(boot.new, "say", messages.append),
                    patch.object(boot.time, "sleep", side_effect=AssertionError("Unexpected retry")),
                    self.assertRaisesRegex(boot.Failed, "Operator refused"),
                ):
                    boot.Trial.pass_once(host, action)
                call.assert_called_once_with(action)
                text = " ".join(messages)
                self.assertIn(f"{action} exit 1: Refused <vol>", text)
                self.assertFalse(any(value in text for value in ("hidden", host.new, host.original)))
                boot_action = action in ("-PutAway", "-BringBack")
                self.assertEqual(observe.call_count, int(boot_action))
                self.assertEqual(inventory.call_count, int(boot_action))
                if boot_action:
                    self.assertIn("'Status': 'attached'", text)
                    self.assertIn("'State': 'attaching'", text)
                    self.assertIn("of ours: True", text)
                    self.assertIn("volume original", text)

    def test_unavailable_evidence_does_not_replace_refusal(self):
        host = StandIn(boot, "manual", "")
        messages = []
        with (
            patch.object(host, "operator_call", create=True, return_value=(1, "Operator reason", "")),
            patch.object(host, "observe", side_effect=OSError("hidden")),
            patch.object(host, "inventory", side_effect=KeyError("hidden")),
            patch.object(host, "look", create=True, side_effect=lambda: boot.Trial.look(host)),
            patch.object(boot.new, "say", messages.append),
            self.assertRaisesRegex(boot.Failed, "Operator refused -BringBack"),
        ):
            boot.Trial.pass_once(host, "-BringBack")
        self.assertIn("Operator reason", messages[0])
        self.assertIn("machine view unavailable", messages[1])
        self.assertIn("volume view unavailable", messages[2])
        self.assertNotIn("hidden", " ".join(messages))

    def test_a_read_is_asked_again_and_a_change_is_not(self):
        answers = [(255, "", "Could not connect"), (0, "{}", "")]
        asked = []

        def call(_, *args):
            asked.append(args)
            return answers.pop(0)

        trial = object.__new__(boot.Trial)
        trial.name = "0754-arm-round"
        with (
            patch.object(boot.lab.Group, "_aws", call),
            patch.object(boot.time, "sleep"),
            contextlib.redirect_stdout(None),
        ):
            self.assertEqual(trial._aws("ec2", "describe-volumes"), (0, "{}", ""))
            self.assertEqual(len(asked), 2)
            for args, error in (
                (("ec2", "delete-volume"), "Could not connect"),
                (("cloudformation", "describe-stacks"), "Stack with id x does not exist"),
            ):
                asked.clear()
                answers[:] = [(255, "", error)]
                self.assertEqual(trial._aws(*args)[0], 255)
                self.assertEqual(asked, [args])

    def test_the_last_step_alone_makes_no_host(self):
        work = types.SimpleNamespace(commit="a" * 40, builds=types.SimpleNamespace(bin=Path))
        seen = []
        with patch.object(boot, "real", seen.append), patch.object(boot, "trial", side_effect=AssertionError):
            self.assertIs(boot.check(work, [("real", "real")], None), True)
        self.assertEqual(seen, [Path("a" * 40)])

    def test_extra_read_times_only_the_filtered_call(self):
        machine = {"InstanceId": "expected"}
        one = {"Instances": [machine]}
        for reservations, token, ok in [
            ([one], None, True),
            ([], None, False),
            ([one, one], None, False),
            ([{"Instances": [machine, machine]}], None, False),
            ([{"Instances": [{"InstanceId": "other"}]}], None, False),
            ([one], "another", False),
        ]:
            with self.subTest(count=len(reservations), ok=ok):
                host = types.SimpleNamespace(
                    name="round", instance="expected", verified=lambda: types.SimpleNamespace(stack="stack")
                )
                result = {"Reservations": reservations, "NextToken": token}
                messages = []
                with (
                    patch.object(host, "ec2", create=True, return_value=result) as read,
                    patch.object(boot.time, "monotonic", side_effect=[3, 3.125]),
                    patch.object(boot.new, "say", messages.append),
                    contextlib.nullcontext() if ok else self.assertRaises(boot.Failed),
                ):
                    boot.Trial.timed_lookup(host)
                read.assert_called_once_with(
                    "describe-instances",
                    "--no-paginate",
                    "--instance-ids",
                    "expected",
                    "--filters",
                    "Name=tag:aws:cloudformation:stack-name,Values=stack",
                )
                if ok:
                    self.assertIn("0.125 s, exactly one machine", messages[0])
                else:
                    self.assertFalse(messages)

    def test_failed_part_keeps_masked_private_tails_before_cleanup(self):
        with tempfile.TemporaryDirectory() as folder:
            source = StandIn(boot, "round", "")
            host = types.SimpleNamespace(
                name=source.name, project=source.project, target=source.target, home=Path(folder) / source.project
            )
            host.state = host.home / ".agentspace"
            host.log_tails = lambda: boot.Trial.log_tails(host)
            private = host.state / "hosts" / "private"
            private.mkdir(parents=True)
            planted = [
                source.original,
                "snap-" + "a" * 17,
                "i-" + "2" * 17,
                "vpc-" + "3" * 8,
                "4" * 12,
                "agentspace-test-" + "b" * 8,
                "-".join("c" * n for n in (8, 4, 4, 4, 12)),
            ]
            logs = [host.state / "release.log", host.state / "attention.log", private / "provision.log"]
            for failed, leftovers in ((False, False), (True, False), (False, True)):
                for path in logs:
                    path.write_text("Old line\n" * 20 + "Latest " + " ".join(planted), encoding="utf-8")
                messages = []

                def close():
                    logs[-1].unlink()
                    return ["left"] if leftovers else []

                with (
                    patch.object(host, "close", create=True, side_effect=close),
                    patch.object(boot, "Trial", return_value=host, wraps=boot.Trial),
                    patch.object(boot, "run_part", side_effect=boot.Failed("Fault") if failed else None),
                    patch.object(boot.new, "say", messages.append),
                ):
                    self.assertEqual(boot.trial(None, "arm", "round"), not (failed or leftovers))
                text = " ".join(messages)
                self.assertFalse(any(value in text for value in planted))
                for path in logs:
                    self.assertEqual(f"{path.name} — Latest" in text, failed or leftovers)
                    self.assertLessEqual(text.count(path.name), 8)

    def test_wrong_settings(self):
        mapping = {"Status": "attached", "VolumeId": "original", "DeleteOnTermination": True}
        volume = {
            "VolumeId": "original",
            "Encrypted": True,
            "VolumeType": "gp3",
            "Iops": 3000,
            "Throughput": 125,
            "Size": 12,
        }
        boot.valid_disk(volume, mapping, 12)
        for key in volume:
            with self.assertRaises(boot.Failed):
                boot.valid_disk(volume | {key: None}, mapping, 12)
        for key in mapping:
            with self.assertRaises(boot.Failed):
                boot.valid_disk(volume, mapping | {key: None}, 12)

    def test_refusals_and_restore(self):
        for fault in ("", "live", "running", "truncated", "snapshot", "changed"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as folder:
                t = StandIn(boot, "refuse", "")
                path = Path(folder) / "leases.json"
                original = b'{"version":0,"leases":[{}]}'
                path.write_bytes(original)
                seen = []
                state = "running"

                def stopped(*args):
                    nonlocal state
                    state = "stopped"

                def request(*args):
                    nonlocal state
                    state = "running"

                def observe():
                    return {
                        "State": {"Name": state},
                        "RootDeviceName": "boot",
                        "BlockDeviceMappings": [
                            {
                                "DeviceName": "boot",
                                "Ebs": {"VolumeId": "vol-" + ("3" if seen and fault == "changed" else "1") * 17},
                            }
                        ],
                    }

                def call(action):
                    self.assertEqual(action, "-PutAway")
                    if path.read_bytes() != original:
                        self.assertEqual(len(path.read_bytes()), len(original) // 2)
                        case, code, msg = "truncated", 1, "Nothing was changed: The lease file could not be read whole."
                    elif state == "running":
                        case, code, msg = "running", 0, "Nothing to do: The machine is not stopped."
                    else:
                        case, code, msg = "live", 1, "Nothing was changed: The host has a live lease."
                    seen.append(case)
                    return code, "", "Wrong" if case == fault else msg

                fixture = types.SimpleNamespace(
                    state=Path(folder),
                    verified=t.verified,
                    original=t.original,
                    instance=t.instance,
                    identity="private",
                    name=t.name,
                    ec2=lambda *a: None,
                    stopped=stopped,
                    lease=lambda _: {"state": "ready"},
                    release=lambda **k: None,
                    request=request,
                    pass_once=stopped,
                    observe=observe,
                    inventory=lambda *a: [{}] if seen and fault == "snapshot" else [],
                    volume=lambda _: {"Tags": []},
                    operator_call=call,
                )
                if fault:
                    with self.assertRaises(boot.Failed):
                        boot.refusals(fixture)
                else:
                    boot.refusals(fixture)
                    self.assertEqual(seen, ["live", "running", "truncated"])
                self.assertTrue(path.read_bytes() == original)

    def test_real_only_previews(self):
        with tempfile.TemporaryDirectory() as folder:
            home = Path(folder)
            (home / ".agentspace").mkdir()
            path = home / ".agentspace/hosts.json"
            path.write_text(
                json.dumps(
                    {
                        "version": 0,
                        "hosts": [
                            {"project": "maple"},
                            {"project": "maple", "host": "test-machine", "platform": "windows/amd64"},
                        ],
                    }
                )
            )

            def run(command, *, cwd, seconds):
                self.assertEqual(cwd, home)
                self.assertEqual(command[1:3], ["boot-disk", "-Host"])
                self.assertEqual(command[4], "-Platform")
                self.assertEqual(command[6:], ["-PutAway", "-DryRun"])
                return (
                    (1, "", "Nothing was changed: The host has a live lease.")
                    if command[3] == "maple"
                    else (0, "", "Would save the boot disk.")
                )

            with (
                patch.dict(
                    os.environ,
                    {"HOME": folder, "USERPROFILE": folder, "AWS_CONFIG_FILE": str(home / "config")},
                    clear=True,
                ),
                patch.object(boot.new, "real_home", return_value=home),
                patch.object(boot.new, "WINDOWS", True),
                patch.object(boot.new, "say"),
                patch.object(boot.new, "run", side_effect=run) as invoked,
            ):
                boot.real(home)
                self.assertEqual(invoked.call_count, 2)
                invoked.side_effect = None
                invoked.return_value = (0, "", "Saving the boot disk.")
                with self.assertRaises(boot.Failed):
                    boot.real(home)
                self.assertEqual(invoked.call_count, 4)
                path.write_text('{"version":0,"hosts":[]}')
                with self.assertRaises(boot.Failed):
                    boot.real(home)
                self.assertEqual(invoked.call_count, 4)

    def test_gate_binds_clock_to_tree_and_previews_last(self):
        tree = "a" * 40
        lab = types.SimpleNamespace(builds=types.SimpleNamespace(bin=lambda _: Path(".")), commit="b" * 40)
        with tempfile.TemporaryDirectory() as folder:
            for fault in ("", "tree", "skew", "data-receipt", "missing", "part", "cleanup", "preview", "command"):
                with self.subTest(fault=fault):
                    logs = []
                    evidence = Path(folder) / fault if fault else Path(folder) / "pass"
                    evidence.mkdir()
                    if fault != "missing":
                        (evidence / "skew.json").write_text(
                            json.dumps(
                                {
                                    "check": "disks_end_skew" if fault == "data-receipt" else "boot_disk_skew",
                                    "tree": "0" * 40 if fault == "tree" else tree,
                                    "passed": fault != "skew",
                                }
                            )
                        )

                    def job(work, system, part):
                        logs.append((system, part))
                        return not (fault == "cleanup" and part == "retire")

                    def real(_):
                        self.assertCountEqual(logs, boot.JOBS)
                        if fault == "preview":
                            raise boot.Failed("Unsafe preview")

                    help_line = "-PutAway -BringBack" if fault == "command" else "-PutAway -BringBack -DryRun"
                    with (
                        patch.object(boot, "trial", side_effect=job),
                        patch.object(boot, "real", side_effect=real) as dry,
                        patch.object(boot.new, "say"),
                        patch.object(boot.new, "run", return_value=(0, help_line, "")),
                        patch.object(boot.new.spool_of, "git", return_value=tree),
                    ):
                        if fault == "command":
                            with self.assertRaises(boot.Failed):
                                boot.check(lab, list(boot.JOBS), evidence)
                            self.assertFalse(logs)
                        else:
                            result = boot.check(
                                lab, list(boot.JOBS)[:-1] if fault == "part" else list(boot.JOBS), evidence
                            )
                            self.assertEqual(result, not fault)
                        self.assertEqual(dry.call_count, int(fault in ("", "preview")))

    def test_wrong_machine_tags_and_root(self):
        row = StandIn(boot, "round", "").volume("volume")
        for key in ("agentspace-project", "agentspace-kept", "agentspace-boot-machine"):
            with self.assertRaises(boot.Failed):
                boot.boot_tags({"Tags": [*row["Tags"], {"Key": key, "Value": "foreign"}]}, "private", "instance")
        with self.assertRaises(boot.Failed):
            boot.boot_tags(row, "private", "other")
        machine = StandIn(boot, "round", "").observe()
        with self.assertRaises(KeyError):
            boot.root({})
        with self.assertRaises(ValueError):
            boot.root(machine | {"BlockDeviceMappings": machine["BlockDeviceMappings"] * 2})

    def test_weakened_copy_lets_the_defect_through(self):
        for part, fault, needle, weaker in [
            ("round", "plain", 't.files() == expected,\n        "Plain restart', 'True,\n        "Plain restart'),
            ("data", "resize", 't.observe()["InstanceType"] != before', "True"),
            (
                "round",
                "older",
                'and volume["SnapshotId"] == t.snapshot_id\n            and source',
                "and True\n            and source",
            ),
            ("round", "files", 't.files() == expected, "Returned files', 'True, "Returned files'),
            ("detached", "wrong-source", 'mapping["VolumeId"] == t.original, "Lease failed', 'True, "Lease failed'),
            ("retire", "cleanup", "passed and cleaned", "passed"),
        ]:
            with self.subTest(part=part, fault=fault):
                self.assertEqual(SOURCE.count(needle), 1)
                self.assertFalse(StandIn(boot, part, fault).run())
                self.assertTrue(StandIn(program(SOURCE.replace(needle, weaker)), part, fault).run())

    def test_lease_is_pending_while_the_snapshot_is_pending(self):
        for fault in ("", "too-late", "not-ready", "replaced"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as folder:
                host = StandIn(boot, "saving", "")
                item = host.target()
                identity = "a" * 36
                pending = {"id": identity, "state": "pending"}
                result = (
                    pending
                    if fault == "not-ready"
                    else {
                        "state": "ready",
                        "id": identity,
                        "ssh": {"host_alias": f"agentspace-{host.project}-{identity[:8]}"},
                    }
                )
                calls = []

                def invoke(args, **kwargs):
                    calls.append(args[2])
                    if args[2] == "create":
                        self.assertNotIn("--wait", args)
                        return 0, json.dumps(pending), ""
                    self.assertEqual(args[2:], ["get", identity, "--wait"])
                    return 0, json.dumps(result), ""

                fixture = types.SimpleNamespace(
                    target=lambda: item,
                    verified=lambda: item,
                    instance=host.instance,
                    platform=boot.ARM,
                    _gpu=False,
                    part="saving",
                    bin=Path(folder),
                    home=Path(folder),
                    env={},
                    name=host.name,
                    project=host.project,
                    _lease=lambda doc: item,
                    saved=lambda: {"State": "completed" if fault == "too-late" else "pending"},
                    cli=lambda *args: (0, json.dumps(pending), ""),
                    lease=lambda _: {"state": "ready", "disks_end": True},
                    machine=lambda _: (
                        host.observe() | {"InstanceId": "different" if fault == "replaced" else host.instance}
                    ),
                    disks=set(),
                    gib=host.gib,
                    volume=host.volume,
                )
                with patch.object(boot.new, "run", invoke), patch.object(boot.new, "say"):
                    if fault:
                        with self.assertRaises(boot.Failed):
                            boot.Trial.request(fixture, pending=True)
                    else:
                        boot.Trial.request(fixture, pending=True)
                self.assertEqual(calls, ["create"] if fault == "too-late" else ["create", "get"])

    def test_second_launch_cut_uses_the_new_complete_snapshot(self):
        for fault in ("", "missing", "stale", "left", "wrong-lease"):
            with self.subTest(fault=fault):
                host = StandIn(boot, "saving", "")
                host.launch = "earlier"
                host.snapshot_id = "old"
                rows = {}

                def add(identity, launch):
                    values = {
                        "agentspace-boot": "private",
                        "agentspace-boot-machine": host.instance,
                        "agentspace-boot-launch": launch,
                    }
                    rows[identity] = {
                        "SnapshotId": identity,
                        "Tags": [{"Key": k, "Value": v} for k, v in values.items()],
                        "State": "completed",
                        "VolumeId": host.original,
                        "VolumeSize": 12,
                    }

                if fault != "missing":
                    add("old", "earlier")

                def inventory(kind, field, value):
                    self.assertEqual(kind, "snapshots")
                    if field == "snapshot-id":
                        return [rows[value]] if value in rows else []
                    return list(rows.values())

                def interrupt(t, step):
                    self.assertEqual(step, "delete-snapshot")
                    if fault != "left":
                        del rows["old"]

                def lease(*, large, pending):
                    self.assertFalse(pending or large)
                    if fault == "wrong-lease":
                        host.mapping = host.new
                    return 1.0

                with (
                    patch.object(host, "inventory", inventory),
                    patch.object(host, "pass_once", lambda _: add("new", "earlier" if fault == "stale" else "launch")),
                    patch.object(host, "request", lease),
                    patch.object(host, "saved", lambda: boot.Trial.saved(host)),
                    patch.object(boot, "cut", side_effect=interrupt) as stopped,
                    patch.object(boot.new, "say") as said,
                    patch.object(boot.disk, "until", StandIn.until),
                ):
                    if fault == "missing":
                        boot.cut_old(host, "digest")
                        self.assertIn("Not shown", said.call_args.args[0])
                        stopped.assert_not_called()
                    elif fault:
                        with self.assertRaises((boot.Failed, RuntimeError)):
                            boot.cut_old(host, "digest")
                    else:
                        boot.cut_old(host, "digest")
                        self.assertEqual(host.snapshot_id, "new")
                        stopped.assert_called_once()

    def test_private_stop_waits_for_this_disk_end(self):
        with tempfile.TemporaryDirectory() as folder:
            home = Path(folder)
            item = types.SimpleNamespace(target=types.SimpleNamespace(key="private"))
            report = home / "hosts/private/disks-end.json"
            report.parent.mkdir(parents=True)
            events = []
            lease = {"id": "held", "state": "released", "disks_end": True, "released_at": "current"}

            def end(action):
                events.append(action)
                report.write_text(json.dumps({"state": "waiting" if len(events) == 2 else "done", "end": "current"}))

            fixture = types.SimpleNamespace(
                verified=lambda: item,
                lease=lambda _: lease,
                _lease=lambda _: item,
                identity="held",
                name="reserved",
                bin=home,
                home=home,
                state=home,
                env={},
                stopped=events.append,
                pass_once=end,
            )

            def wait(done, reason, seconds):
                self.assertFalse(done())
                self.assertTrue(done())

            with (
                patch.object(boot.new, "run", return_value=(0, json.dumps(lease), "")),
                patch.object(boot.disk, "until", wait),
            ):
                boot.Trial.release(fixture)
                self.assertEqual(events, ["reserved", "-End", "-End"])
                lease["released_at"] = "different"
                with self.assertRaisesRegex(boot.Failed, "Wrong disk end"):
                    boot.Trial.release(fixture)

    def test_keeps_only_the_requested_volume(self):
        for fault in ("", "wrong-kept", "ending-still-there", "files", "second-returned"):
            with self.subTest(fault=fault):
                volumes = {"source-files": "first", "copied-files": "second"}
                item = types.SimpleNamespace(volumes=volumes)
                data = {
                    "agentspace-kept": "source-files",
                    "agentspace-platform": "linux/arm64",
                    "agentspace-host": "private",
                }
                copy = {
                    "State": "completed",
                    "SnapshotId": "snapshot",
                    "VolumeId": "second" if fault == "wrong-kept" else "first",
                    "Tags": [{"Key": k, "Value": v} for k, v in data.items()],
                }
                retained = False

                def release(*, retain=False):
                    nonlocal retained
                    retained = retain

                def inventory(kind, *args):
                    if kind == "snapshots":
                        return [copy] if retained else []
                    return [{"State": "available"}] if fault == "ending-still-there" else []

                def files(name, *, write=False):
                    item.volumes[name] = volumes[name] if write else "restored"
                    return "changed" if not write and fault == "files" else name

                fixture = types.SimpleNamespace(
                    verified=lambda: item,
                    first="source-files",
                    second="copied-files",
                    name="private",
                    platform=boot.ARM,
                    project="fixture",
                    copies=set(),
                    release=release,
                    data_files=files,
                    inventory=inventory,
                    pass_once=lambda action: self.assertEqual(action, "-End"),
                    _volumes=lambda: (
                        [
                            {"State": "in-use", "SnapshotId": "snapshot", "VolumeId": "restored"},
                            {"State": "available" if fault == "second-returned" else "deleting", "VolumeId": "second"},
                            {"State": "deleted", "VolumeId": "first"},
                        ]
                        if retained
                        else []
                    ),
                )

                def test():
                    outcome = boot.Trial.keep_one(fixture)
                    self.assertTrue(retained)
                    self.assertEqual(item.requests, {"source-files": ("source-files:32", 32, "snapshot")})
                    boot.Trial.check_data(fixture, *outcome)
                    self.assertFalse(retained)

                with patch.object(boot.disk, "until", StandIn.until):
                    if fault:
                        with self.assertRaises((boot.Failed, RuntimeError, ValueError)):
                            test()
                    else:
                        test()

    def test_manual_cleanup_only_after_proven_retirement(self):
        for part, fault in (
            ("manual", ""),
            ("manual", "foreign"),
            ("manual", "retire"),
            ("round", "left"),
            ("retire", "left"),
        ):
            with self.subTest(part=part, fault=fault):
                item = types.SimpleNamespace(target=types.SimpleNamespace(key="private"))
                left = {"snapshot"}
                order = []

                def retire(_t, _host):
                    if fault == "retire":
                        raise RuntimeError("Unverified retirement")
                    order.append("retire")

                def inventory(kind, field, value):
                    if field != "snapshot-id" or value not in left:
                        return []
                    return [
                        {
                            "SnapshotId": value,
                            "State": "completed",
                            "VolumeId": "source" if fault != "foreign" else "other",
                            "Tags": [
                                {"Key": "agentspace-boot", "Value": "private"},
                                {"Key": "agentspace-boot-machine", "Value": "instance"},
                                {"Key": "agentspace-boot-launch", "Value": "launch"},
                            ],
                        }
                    ]

                def delete(operation, flag, identity):
                    self.assertEqual((operation, flag), ("delete-snapshot", "--snapshot-id"))
                    left.remove(identity)
                    order.append("delete")

                fixture: Any = object.__new__(boot.Trial)
                fixture.target = fixture.verified = lambda: item
                fixture.name = "private"
                fixture.part = part
                fixture.original = "source"
                fixture.warm = ""
                fixture.launch = "launch"
                fixture.project = "fixture"
                fixture.instance = "instance"
                fixture.copies = {"snapshot"}
                fixture.snapshot_id = "snapshot"
                fixture.disks = set()
                fixture.ec2 = delete
                fixture.inventory = inventory
                with patch.object(boot.lab.Group, "retire", retire), patch.object(boot.disk, "until", StandIn.until):
                    if fault:
                        with self.assertRaises((boot.Failed, RuntimeError)):
                            fixture.retire("private")
                        self.assertNotIn("delete", order)
                    else:
                        fixture.retire("private")
                        self.assertEqual(order, ["retire", "delete"])

    def test_cut_requires_a_marker_and_a_live_handle(self):
        for fault in ("", "early", "missed"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                group = types.SimpleNamespace(
                    name="private", home=root, bin=root, env={}, verified=lambda: types.SimpleNamespace(where=())
                )
                handle = types.SimpleNamespace(returncode=None)
                calls = []

                def kill():
                    calls.append("ended by handle")
                    handle.returncode = 1

                def start(*args, **kwargs):
                    if fault != "missed":
                        (root / "attach-volume.seen").touch()
                    if fault == "early":
                        handle.returncode = 0
                    handle.kill = kill
                    handle.poll = lambda: handle.returncode
                    handle.wait = lambda **kw: calls.append("wait")
                    return contextlib.nullcontext(handle)

                def until(test, reason, seconds, delay):
                    StandIn.until(test, reason, seconds)

                with (
                    patch.object(boot.subprocess, "Popen", start),
                    patch.object(boot.disk, "until", until),
                    patch.object(boot.new, "say"),
                ):
                    if fault:
                        with self.assertRaises((boot.Failed, RuntimeError)):
                            boot.cut(group, "attach-volume")
                    else:
                        boot.cut(group, "attach-volume")
                    self.assertEqual(calls, ["wait"] if fault == "early" else ["ended by handle", "wait"])

    def test_preview_does_not_write(self):
        for fault in ("", "file", "snapshot", "words", "flag", "started", "tag"):
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as folder:
                path = Path(folder) / "hosts/private/boot-disk.json"
                path.parent.mkdir(parents=True)
                host = StandIn(boot, "round", "")

                host.state = "stopped"
                tags = []

                def command(action, *, dry):
                    self.assertTrue(dry and action == "-PutAway")
                    if fault == "started":
                        host.state = "running"
                    if fault == "flag":
                        host.flag = False
                    if fault == "tag":
                        tags.append("agentspace-boot")
                    if fault == "file":
                        path.write_text("Changed")
                    return 0, "", "Saving" if fault == "words" else "Would save the boot disk."

                group = types.SimpleNamespace(
                    state=Path(folder),
                    verified=host.verified,
                    original=host.original,
                    observe=host.observe,
                    volume=lambda identity: {"Tags": list(tags)},
                    operator_call=command,
                    inventory=lambda *a: [{}] if fault == "snapshot" else [],
                )
                if fault:
                    with self.assertRaises(boot.Failed):
                        boot.prove_preview(group)
                else:
                    boot.prove_preview(group)


if __name__ == "__main__":
    unittest.main()
