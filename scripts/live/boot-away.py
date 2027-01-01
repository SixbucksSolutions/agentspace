# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The keeper's live check of boot disks (#0758, D269 L4). RFC 2119 keywords apply.

    uv run scripts/live/boot-away.py --dry-run
    uv run scripts/live/boot-away.py --commit <full pushed SHA> --confirm 0754 --evidence <directory>

Only the keeper MAY run the live check on the laptop, with the key for up to
16 fresh v0754- projects and their retirement. Each has its own registry and CA.
The keeper MUST reconcile any reported leftovers. The only command on real
projects is boot-disk -PutAway -DryRun, last. A partial run (--part NAME),
including control (plain starts only) or manual (return by hand), ends in No.
--part real makes no host: it is the whole run's last step alone, for a check whose
parts passed in several runs of one commit. The architect rules on such a check.

The evidence directory holds skew.json from the same tree's ignored
boot_disk_skew test, with AGENTSPACE_TEST_PROJECT a v0754- name,
AGENTSPACE_TEST_REGION us-east-2, AGENTSPACE_TEST_TREE the full tree hash
and AGENTSPACE_TEST_EVIDENCE the new receipt's path. The laptop clock stays
unchanged. The two Windows runs, Linux suite and check.py run separately.
"""

import argparse
import concurrent.futures
import importlib.util
import json
import os
import re
import secrets
import subprocess
import sys
import time
from pathlib import Path
from types import ModuleType, SimpleNamespace
from typing import Any

from disks_end_files import LINUX
from self_service_copy import guard
from self_service_lab import ARM, WINDOWS, Doc, Failed, Group, answer, lab, new, pair, require, size


def disk_helpers() -> ModuleType:
    spec = importlib.util.spec_from_file_location("disk_check", Path(__file__).with_name("disks-end.py"))
    if not spec or not spec.loader:
        raise ImportError("Missing data disk check")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


disk = disk_helpers()
SYSTEMS = {"arm": ARM, "amd": lab.AMD, "win": WINDOWS, "gpu": WINDOWS}
PUT = {"save": "create-snapshot", "tag": "create-tags", "detach": "detach-volume", "delete": "delete-volume"}
BACK = {"make": "create-volume", "attach": "attach-volume", "flag": "modify-instance-attribute"}
PARTS = {
    "arm": ("round", "data", "saving", "detached"),
    "amd": ("round", "save", "tag", "detach"),
    "win": ("round", "delete", "make", "attach", "flag", "refuse"),
    "gpu": ("round", "retire"),
}
JOBS = tuple((system, part) for system, parts in PARTS.items() for part in parts)
GONE = ("deleting", "deleted")


def tags(row: Doc) -> dict[str, str]:
    result = {t["Key"]: t["Value"] for t in row["Tags"]}
    require(len(result) == len(row["Tags"]), "Duplicate tags")
    return result


def root(machine: Doc) -> Doc | None:
    name = machine["RootDeviceName"]
    mappings: list[Doc] = machine["BlockDeviceMappings"]
    require(name and type(mappings) is list, "No root inventory")
    matches = [m["Ebs"] for m in mappings if m["DeviceName"] == name]
    if not matches:
        return None
    (found,) = matches
    require(re.fullmatch("vol-[a-f0-9]{17}", found["VolumeId"]), "Bad root volume")
    return found


def boot_tags(row: Doc, key: str, instance: str) -> dict[str, str]:
    values = tags(row)
    require(
        values["agentspace-boot"] == key
        and values["agentspace-boot-machine"] == instance
        and not {"agentspace-project", "agentspace-kept"}.intersection(values),
        "Wrong boot tags",
    )
    return values


def valid_disk(volume: Doc, mapping: Doc, gib: int) -> None:
    require(
        volume["VolumeId"] == mapping["VolumeId"]
        and mapping["Status"] == "attached"
        and mapping["DeleteOnTermination"] is True
        and volume["Encrypted"] is True
        and volume["VolumeType"] == "gp3"
        and volume["Iops"] == 3000
        and volume["Throughput"] == 125
        and volume["Size"] == gib,
        "Boot disk settings changed",
    )


class Trial(Group):
    """Every destructive command is bound to this invocation's single reservation."""

    ticket = "0754"

    def __init__(self, work: lab.Lab, system: str, part: str) -> None:
        require((system, part) in JOBS or part in ("control", "manual"), "Unknown trial")
        self.name = f"0754-{system}-{part}"
        self.part = part
        self.system = system
        self.instance = self.original = self.warm = self.snapshot_id = self.launch = ""
        self.disks: set[str] = set()
        self.copies: set[str] = set()
        self.gib = 0
        self.alias = ""
        self.first = "source-files"
        self.second = "copied-files"
        # Group's self-service constructor supports only ARM and non-GPU Windows.
        lab.Group.__init__(self, work, self.name, SYSTEMS[system], system == "gpu", False, 8)

    def target(self) -> Any:
        item = self._item(self.name)
        require(
            re.fullmatch("v0754-[a-f0-9]{18}", self.project)
            and item.target.project == self.project
            and item.target.hostname == self.name
            and item.target.platform == self.platform == SYSTEMS[self.system]
            and item.target.operator == f"{self.project}.{self.name}"
            and self.home.name == self.project
            and self.env["USERPROFILE"] == str(self.home)
            and self.env["AGENTSPACE_STATE_DIR"] == str(self.home / ".agentspace"),
            "Not this check's private host",
        )
        return item

    def verified(self) -> Any:
        item = self.target()
        row = self._verify(item)
        require(row and self.instance and row["instance_id"] == self.instance, "Changed machine")
        return item

    def observe(self) -> Doc:
        machine = self.machine(self.name)
        require(machine["InstanceId"] == self.instance, "Unexpected machine")
        return machine

    def _aws(self, *args: str) -> Any:
        """A read is asked again. With 16 trials at once the laptop's own AWS CLI fails now and then, before it reaches AWS."""
        code, out, err = super()._aws(*args)
        for attempt in range(5):
            known = "does not exist" in err or "NotFound" in err
            if code == 0 or known or not args[1].startswith("describe-"):
                break
            new.say(new.mask(f"{self.name} {args[1]} asked again: {new.last_line(err, out)}"))
            time.sleep(2 + 3 * attempt + secrets.randbelow(3))
            code, out, err = super()._aws(*args)
        return code, out, err

    def ec2(self, verb: str, *args: str) -> Doc:
        code, out, _ = self._aws("ec2", verb, *args)
        require(code == 0, f"Could not complete {verb}")
        return json.loads(out or "{}")

    def inventory(self, kind: str, field: str, value: str) -> list[Doc]:
        owner = ("--owner-ids", "self") if kind == "snapshots" else ()
        rows = self.ec2(f"describe-{kind}", *owner, "--filters", f"Name={field},Values={value}")[kind.title()]
        require(type(rows) is list, "Incomplete AWS inventory")
        return rows

    def volume(self, identity: str) -> Doc:
        (row,) = self.inventory("volumes", "volume-id", identity)
        require(row["VolumeId"] == identity, "Wrong volume")
        return row

    def request(self, *, large: bool = False, pending: bool = False) -> float:
        item = self.target()
        if self.instance:
            self.verified()
        else:
            require(not self._registry() and not item.aliases(self.ssh) and not self._stack(item), "Name in use")
        windows = self.platform == WINDOWS
        options: list[str] = []
        if self._gpu:
            options.extend(("--gpu", "l4"))
        if self.part == "data" and not self.instance:
            options.extend(("--disk", self.first + ":32", "--disk", self.second + ":32"))
        command = [
            self.bin / "agentspace.exe",
            "lease",
            "create",
            "--project",
            self.project,
            "--host",
            self.name,
            "--platform",
            self.platform,
            "--size",
            size(self.platform, large or self._gpu),
            "--memory",
            "64" if windows else "16",
            "--for",
            "agentspace",
            "--label",
            "0754-check",
            "--ttl",
            "5h",
            *options,
        ]
        began = time.monotonic()
        doc = answer(new.run(command if pending else [*command, "--wait"], env=self.env, cwd=self.home, seconds=1800))
        if pending:
            require(self._lease(doc) is item and doc["state"] == "pending", "Missed lease arrival")
            require(self.saved()["State"] == "pending", "Snapshot finished before the lease arrived")
            doc = answer(self.cli("lease", "get", doc["id"]))
            if doc["state"] == "pending":
                doc = answer(
                    new.run(
                        [self.bin / "agentspace.exe", "lease", "get", doc["id"], "--wait"],
                        env=self.env,
                        cwd=self.home,
                        seconds=1800,
                    )
                )
        elapsed = time.monotonic() - began
        require(self._lease(doc) is item and doc["state"] == "ready" and elapsed <= 1800, "Lease not ready")
        self.identity = doc["id"]
        self.alias = doc["ssh"]["host_alias"]
        require(
            re.fullmatch("[a-f0-9-]{36}", self.identity)
            and self.alias == f"agentspace-{self.project}-{self.identity[:8]}",
            "Unexpected lease",
        )
        row = self.lease(self.identity)
        require(row["state"] == "ready" and bool(row.get("disks_end")) == (self.part != "refuse"), "Wrong terms")
        machine = self.machine(self.name)
        require(machine["State"]["Name"] == "running", "Ready machine is not running")
        if not self.instance:
            self.instance = machine["InstanceId"]
            self.original = (root(machine) or {})["VolumeId"]
            self.gib = self.volume(self.original)["Size"]
        require(self.instance == machine["InstanceId"], "Machine replaced")
        mapping = root(machine) or {}
        self.disks.add(mapping["VolumeId"])
        valid_disk(self.volume(mapping["VolumeId"]), mapping, self.gib)
        new.say(f"Ready {self.name} in {elapsed:.1f} s")
        return elapsed

    def release(self, *, retain: bool = False, idle: bool = False) -> None:
        item = self.verified()
        require(self._lease(self.lease(self.identity)) is item, "Wrong live lease")
        extra = ["--retain-data-dir", self.first] if retain else []
        env = self.env
        if idle:
            stub = disk.private_command(self.home / "no-run.cmd", "exit /b 0\n")
            env = self.env | {"AGENTSPACE_PROVISION_CMD": str(stub)}
        doc = answer(
            new.run(
                [self.bin / "agentspace.exe", "lease", "release", self.identity, *extra],
                env=env,
                cwd=self.home,
                seconds=300,
            )
        )
        require(doc["id"] == self.identity and self.lease(self.identity)["state"] == "released", "Release failed")
        if not idle:
            self.stopped(self.name)
            row = self.lease(self.identity)
            if row.get("disks_end"):
                # A private home has no guard. The detached stop may have
                # left a waiting report even for a host with no data disks.
                report = self.state / "hosts" / item.target.key / "disks-end.json"

                def finished() -> bool:
                    self.pass_once("-End")
                    result = json.loads(report.read_bytes())
                    require(result["end"] == row["released_at"], "Wrong disk end")
                    return result["state"] == "done"

                disk.until(finished, "Disk end still waiting", 1200)

    def files(self, *, write: bool = False) -> str:
        self.verified()
        require(self.lease(self.identity)["state"] == "ready", "No ready lease for file check")
        seed = secrets.token_hex(16) if write else "-"
        windows = self.platform == WINDOWS
        # The earlier pair helper chooses its shell by ARM, not by OS.
        host = SimpleNamespace(
            group=SimpleNamespace(platform=WINDOWS if windows else ARM), record=lambda: {"instance_id": self.instance}
        )
        script = pair.guest_guard(SimpleNamespace(host=host))
        if windows:
            script = "$ErrorActionPreference='Stop'\n" + script + windows_probe(seed, gpu=self._gpu)
        else:
            script += linux_probe(seed)
        command = new.fleet.BOOTSTRAP if windows else new.BASH
        code, out, _ = new.run(
            [new.fleet.SSH, *pair.OPTIONS, "--", self.alias, command],
            cwd=self.home,
            env=self.env,
            given=script.rstrip().encode() + b"\n#fleet-end",
            seconds=900,
        )
        require(code == 0 and re.fullmatch("[a-fA-F0-9]{64}", out.strip()), "Guest file probe failed")
        return out.strip().lower()

    def baseline(self) -> None:
        """One independent snapshot of this new machine, beside its plain restart."""
        self.verified()
        require((root(self.observe()) or {})["VolumeId"] == self.original, "Wrong warmup source")
        mark = [{"Key": "trial-0754", "Value": self.project}]
        request = json.dumps([{"ResourceType": "snapshot", "Tags": mark}])
        row = self.ec2("create-snapshot", "--volume-id", self.original, "--tag-specifications", request)
        require(row["VolumeId"] == self.original, "Wrong warmup snapshot")
        self.warm = row["SnapshotId"]
        self.copies.add(self.warm)

    def warm_copy(self) -> Doc:
        (row,) = self.inventory("snapshots", "snapshot-id", self.warm)
        require(
            row["VolumeId"] == self.original
            and row["SnapshotId"] == self.warm
            and tags(row)["trial-0754"] == self.project,
            "Unverified warmup snapshot",
        )
        return row

    def operator_call(self, action: str, *, dry: bool = False) -> lab.Result:
        item = self.verified()
        require(action in ("-PutAway", "-BringBack", "-End", "down"), "Unknown operation")
        words = ["disk" if action == "-End" else "boot-disk", *item.where, action]
        if action == "down":
            words = ["down", *item.where]
        if dry:
            words.append("-DryRun")
        return new.run([self.bin / "agentspace-operator.exe", *words], env=self.env, cwd=self.home, seconds=300)

    def pass_once(self, action: str) -> None:
        deadline = time.monotonic() + 180
        while True:
            code, out, err = self.operator_call(action)
            if code == 0:
                if action in ("-PutAway", "-BringBack"):
                    new.say(f"{self.name} {action}: {new.last_line(err, out)}")
                return
            new.say(f"{self.name} {action} {new.ended(code)}: {new.last_line(err, out)}")
            if action in ("-PutAway", "-BringBack"):
                self.look()
            require(
                code == 1
                and err.strip()
                in ("Nothing was changed: The provisioning lock is missing, busy or unreadable.", disk.BUSY)
                and time.monotonic() < deadline,
                f"Operator refused {action}",
            )
            time.sleep(2)

    def look(self) -> None:
        """Show both views of the attachment independently, without changing the trial's inventory."""
        mapping = None
        try:
            machine = self.observe()
            mapping = root(machine)
            fields = ("Status", "AttachTime", "DeleteOnTermination")
            shown = {k: mapping.get(k) for k in fields} if mapping else None
            new.say(new.mask(f"{self.name} machine {machine['State']['Name']}, root {shown}"))
        except Exception:  # noqa: BLE001  # The volume view can still explain the refusal.
            new.say(f"{self.name} machine view unavailable")
        try:
            rows = self.inventory("volumes", "tag:agentspace-boot", self.target().target.key)
            if not rows:
                new.say(f"{self.name} no tagged boot volumes")
            # The original has no boot tag until the pass that detaches it.
            if mapping and not any(row["VolumeId"] == mapping["VolumeId"] for row in rows):
                try:
                    rows = [*rows, self.volume(mapping["VolumeId"])]
                except Exception:  # noqa: BLE001  # A stale mapping must not hide the tagged volumes.
                    new.say(f"{self.name} mapped volume unavailable")
            for row in rows:
                fields = ("State", "AttachTime", "Device", "DeleteOnTermination")
                links = [{k: a.get(k) for k in fields} for a in row["Attachments"]]
                keys = (
                    "State",
                    "Size",
                    "VolumeType",
                    "Iops",
                    "Throughput",
                    "Encrypted",
                    "CreateTime",
                    "AvailabilityZone",
                )
                details = {k: row.get(k) for k in keys}
                source = "original" if row["VolumeId"] == self.original else "made"
                ours = bool(self.snapshot_id) and row.get("SnapshotId") == self.snapshot_id
                new.say(
                    new.mask(
                        f"{self.name} volume {source} {details} from a snapshot: {bool(row.get('SnapshotId'))}, "
                        f"of ours: {ours}, links {links}"
                    )
                )
        except Exception:  # noqa: BLE001  # Keep the operator's refusal even when AWS cannot be read.
            new.say(f"{self.name} volume view unavailable")

    def timed_lookup(self) -> None:
        """Measure just the extra EC2 read in boot_return::present on a normal machine."""
        item = self.verified()
        began = time.monotonic()
        reply = self.ec2(
            "describe-instances",
            "--no-paginate",
            "--instance-ids",
            self.instance,
            "--filters",
            f"Name=tag:aws:cloudformation:stack-name,Values={item.stack}",
        )
        elapsed = time.monotonic() - began
        machines = [m for r in reply["Reservations"] for m in r["Instances"]]
        require(
            reply.get("NextToken") is None and len(machines) == 1 and machines[0]["InstanceId"] == self.instance,
            "Extra read did not return exactly the expected machine",
        )
        new.say(f"{self.name} extra describe-instances read in {elapsed:.3f} s, exactly one machine")

    def log_tails(self) -> list[str]:
        """Capture the private logs before retirement can remove the host folder."""
        lines: list[str] = []
        try:
            item = self.target()
            require(self.state == self.home / ".agentspace", "Wrong private state")
            paths = (
                self.state / "release.log",
                self.state / "attention.log",
                self.state / "hosts" / item.target.key / "provision.log",
            )
            for path in paths:
                try:
                    if not path.resolve().is_relative_to(self.home.resolve()):
                        continue
                    text = path.read_text(encoding="utf-8", errors="replace")
                except OSError:
                    continue
                for line in new.mask(text).splitlines()[-8:]:
                    lines.append(f"{self.name} {path.name} — {line[:500]}")
        except Exception:  # noqa: BLE001  # Missing reservation or unreadable evidence must not prevent cleanup.
            lines.append(f"{self.name} private logs unavailable")
        return lines

    def saved(self) -> Doc:
        item = self.target()
        (row,) = self.inventory("snapshots", "tag:agentspace-boot", item.target.key)
        values = boot_tags(row, item.target.key, self.instance)
        require(
            values["agentspace-boot-launch"] == self.launch
            and row["VolumeId"] == self.original
            and row["VolumeSize"] == self.gib
            and row["State"] in ("pending", "completed")
            and (not self.snapshot_id or self.snapshot_id == row["SnapshotId"]),
            "Wrong boot snapshot",
        )
        self.snapshot_id = row["SnapshotId"]
        self.copies.add(self.snapshot_id)
        return row

    def detached(self) -> bool:
        return root(self.observe()) is None and self.volume(self.original)["State"] == "available"

    def deleted(self) -> bool:
        rows = self.inventory("volumes", "volume-id", self.original)
        return all(row["State"] in GONE for row in rows)

    def data_files(self, name: str, *, write: bool = False) -> str:
        """An attached, reserved data disk on ARM. Reuse the v1.25 ACL and link inventory."""
        item = self.verified()
        require(self.part == "data" and self.platform == ARM and name in item.requests, "Not a reserved disk")
        lease = pair.Lease(pair.Host(self, self.name), self.identity, self.alias, 0, 0, True)
        volume, script = guard(lease, name, 32)
        self.disks.add(volume)
        seed = secrets.token_hex(16) if write else "-"
        script += f"python3 - {seed} 0 <<'DATA'\n{LINUX}\nDATA\n"
        result = lease.ssh(script, probe="Kept disk files")
        require(re.fullmatch("[a-f0-9]{64}", result), "Incomplete data inventory")
        return result

    def keep_one(self) -> tuple[str, str]:
        item = self.verified()
        item.requests = {n: (n + ":32", 32, None) for n in (self.first, self.second)}
        expected = self.data_files(self.first, write=True)
        self.data_files(self.second, write=True)
        original = item.volumes.copy()
        self.release(retain=True)

        def ended() -> bool:
            return all(v["State"] in GONE for v in self.inventory("volumes", "volume-id", ",".join(original.values())))

        disk.until(ended, "Data disks remain", 1200)
        (copy,) = self.inventory("snapshots", "tag:agentspace-project", self.project)
        values = tags(copy)
        require(
            copy["VolumeId"] == original[self.first]
            and copy["State"] == "completed"
            and values["agentspace-kept"] == self.first
            and values["agentspace-host"] == self.name
            and values["agentspace-platform"] == self.platform,
            "Wrong kept disk",
        )
        snapshot = copy["SnapshotId"]
        self.copies.add(snapshot)
        item.requests = {self.first: (self.first + ":32", 32, snapshot)}
        item.volumes = {}
        return expected, snapshot

    def check_data(self, expected: str, snapshot: str) -> None:
        item = self.verified()
        require(self.data_files(self.first) == expected, "Kept files changed")
        (volume,) = [row for row in self._volumes() if row["State"] not in GONE]
        require(
            volume["SnapshotId"] == snapshot and item.volumes == {self.first: volume["VolumeId"]},
            "Unexpected disk after restore",
        )
        self.release()

        def ended() -> bool:
            return not self.inventory("snapshots", "tag:agentspace-project", self.project) and all(
                v["State"] in GONE for v in self._volumes()
            )

        disk.until(ended, "Final data end did not finish", 1200)

    def retire(self, host: str) -> None:
        item = self.target()
        require(host == self.name, "Unreserved retire")
        if self.instance:
            self.verified()
        super().retire(host)
        # T01 has no boot cleanup on retire. Only the manual rehearsal
        # may remove its own pinned snapshot, after lab verified retirement.
        if self.part == "manual" and self.snapshot_id:
            left = self.inventory("snapshots", "snapshot-id", self.snapshot_id)
            if left:
                (row,) = left
                values = boot_tags(row, item.target.key, self.instance)
                require(
                    row["State"] == "completed"
                    and row["SnapshotId"] == self.snapshot_id
                    and row["VolumeId"] == self.original
                    and values["agentspace-boot-launch"] == self.launch,
                    "Unverified manual snapshot",
                )
                self.ec2("delete-snapshot", "--snapshot-id", self.snapshot_id)
        if self.warm:
            disk.until(lambda: self.warm_copy()["State"] == "completed", "Unfinished warmup snapshot", 4500)
            self.ec2("delete-snapshot", "--snapshot-id", self.warm)

        def gone() -> bool:
            return (
                all(row["State"] in GONE for row in self.inventory("volumes", "tag:agentspace-boot", item.target.key))
                and not self.inventory("snapshots", "tag:agentspace-boot", item.target.key)
                and not self.inventory("snapshots", "tag:trial-0754", self.project)
                and not self.inventory("snapshots", "tag:agentspace-project", self.project)
                and (
                    not self.disks
                    or all(row["State"] in GONE for row in self.inventory("volumes", "volume-id", ",".join(self.disks)))
                )
                and (not self.copies or not self.inventory("snapshots", "snapshot-id", ",".join(self.copies)))
            )

        disk.until(gone, "Retire left resources", 1200)

    def close(self) -> list[str]:
        return lab.Group.close(self)


def linux_probe(seed: str) -> str:
    """Check a private fixture and the guest's public host keys, all on the root filesystem."""
    if not re.fullmatch(r"-|[0-9a-f]{32}", seed):
        raise ValueError("Invalid boot probe seed")
    body = r"""
import hashlib, json, os, stat, struct, sys
from pathlib import Path

root = Path("/")
disk = root.stat().st_dev
home = Path.home()
folder = home / ".boot-away-0754"
payload = folder / "payload"
link = folder / "linked"
seed = sys.argv[1]
acl_name = "system.posix_acl_access"

def check(path, kind):
    info = path.lstat()
    if info.st_dev != disk or not kind(info.st_mode):
        sys.exit(1)
    return info

check(home, stat.S_ISDIR)
if seed != "-":
    folder.mkdir(mode=0o700)
check(folder, stat.S_ISDIR)
if seed != "-":
    with payload.open("xb") as stream:
        stream.write(seed.encode() + os.urandom(1 << 20))
    link.hardlink_to(payload)
    entries = [(1, 6, -1), (2, 4, os.getuid()), (4, 0, -1), (16, 4, -1), (32, 0, -1)]
    acl = struct.pack("<I", 2) + b"".join(struct.pack("<HHI", t, p, i & 0xffffffff) for t, p, i in entries)
    os.setxattr(payload, acl_name, acl)
    with payload.open("rb") as stream:
        os.fsync(stream.fileno())

if set(folder.iterdir()) != {payload, link}:
    sys.exit(1)
info = check(payload, stat.S_ISREG)
check(link, stat.S_ISREG)
if not payload.samefile(link) or info.st_nlink != 2 or info.st_size != 32 + (1 << 20):
    sys.exit(1)
keys = sorted(k for k in (root / "etc/ssh").iterdir() if k.match("ssh_host_*_key.pub"))
if not keys:
    sys.exit(1)
rows = []
for path in [folder, payload, link, *keys]:
    s = check(path, stat.S_ISDIR if path == folder else stat.S_ISREG)
    acl = os.getxattr(path, acl_name).hex() if acl_name in os.listxattr(path) else None
    if path == payload and not acl:
        sys.exit(1)
    digest = None
    if path != folder:
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
    rows.append([str(path), s.st_uid, s.st_gid, s.st_mode, s.st_size, s.st_mtime_ns, s.st_ctime_ns, acl, digest])
print(hashlib.sha256(json.dumps(rows).encode()).hexdigest())
"""
    return f"python3 -I - {seed} 2>/dev/null <<'PROBE'\n{body}\nPROBE\n"


def windows_probe(seed: str, *, gpu: bool) -> str:
    """Hash a fresh fixture and stable files on C:. Never read private keys or return a path."""
    if seed != "-" and not re.fullmatch("[0-9a-f]{32}", seed):
        raise ValueError("Invalid Windows probe seed")
    return (
        f"$seed='{seed}'\n$gpu=${str(gpu).lower()}\n"
        r"""
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
trap { exit 1 }
$root = 'C:\'
$disk = @(Get-Disk -Partition (Get-Partition -DriveLetter C))
if ($disk.Count -ne 1 -or $disk[0].IsBoot -ne $true -or $disk[0].IsOffline -ne $false) { exit 1 }
$users = Join-Path $root 'Users'
if ($HOME -ne (Join-Path $users 'agent')) { exit 1 }
$keys = Join-Path $root 'ProgramData/ssh'
foreach ($dir in $users, $HOME, (Split-Path $keys), $keys) {
    if ([IO.File]::GetAttributes($dir) -band [IO.FileAttributes]::ReparsePoint) { exit 1 }
}

if ($gpu) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        $desktop = Get-Process -Name explorer -ErrorAction SilentlyContinue
        $viewer = Get-Service -Name dcvserver -ErrorAction SilentlyContinue
        if ($desktop -and $viewer.Status -eq 'Running') { break }
        if ($clock.Elapsed.TotalSeconds -ge 600) { exit 1 }
        Start-Sleep -Seconds 1
    } while ($true)
    & "$env:SystemRoot\System32\nvidia-smi.exe" *> $null
    if ($LASTEXITCODE -ne 0) { exit 1 }
}

$base = Join-Path $HOME 'agentspace-boot-proof'
if ($seed -ne '-') { New-Item -ItemType Directory -Path $base | Out-Null }
if ([IO.File]::GetAttributes($base) -band [IO.FileAttributes]::ReparsePoint) { exit 1 }
$proof = Join-Path $base 'proof.bin'
if ($seed -ne '-') {
    $stream = [IO.File]::Open($proof, 'CreateNew', 'Write', 'None')
    try {
        $stream.Write([Text.Encoding]::ASCII.GetBytes($seed))
        $stream.Write([Security.Cryptography.RandomNumberGenerator]::GetBytes(1MB))
        $stream.Flush($true)
    } finally { $stream.Dispose() }
}
$items = @(Get-ChildItem -LiteralPath $base -Force)
if ($items.Count -ne 1 -or $items[0].Name -cne 'proof.bin') { exit 1 }
$items[0].Refresh()
if ($items[0].Length -ne (1MB + 32)) { exit 1 }
$public = @(Get-ChildItem -LiteralPath $keys -Force -Filter 'ssh_host_*_key.pub' | Sort-Object Name)
if (-not $public.Count) { exit 1 }
$program = Get-Item -LiteralPath (Join-Path $root 'Program Files/PowerShell/7/pwsh.exe')
$rows = foreach ($file in ($items + $public + $program)) {
    $file.Refresh()
    if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or !$file.Length) { exit 1 }
    $acl = (Get-Acl -LiteralPath $file.FullName).GetSecurityDescriptorSddlForm('Owner,Group,Access')
    $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
    if (!$acl -or $hash -notmatch '^[0-9a-f]{64}$') { exit 1 }
    $file.FullName, $file.CreationTimeUtc.Ticks, $file.LastWriteTimeUtc.Ticks, $file.Length, $acl, $hash -join '|'
}
[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes(($rows -join '|'))))
"""
    )


def control(t: Trial, expected: str) -> float:
    t.release()
    plain = t.request()
    require(
        (root(t.observe()) or {})["VolumeId"] == t.original and t.files() == expected,
        "Plain restart lost the disk or changed files",
    )
    return plain


def cut(t: Trial, step: str) -> None:
    """Hold back a successful AWS reply until this operator has been killed through its own handle."""
    item = t.verified()
    require(
        step in (*PUT.values(), *BACK.values(), "delete-snapshot") and not any(c in sys.executable for c in '"%!\r\n'),
        "Invalid cut",
    )
    marker = t.home / (step + ".seen")
    seam = disk.private_command(
        t.home / (step + ".cmd"),
        f'"{new.AWS}" %*\n'
        "if errorlevel 1 exit /b %errorlevel%\n"
        'if /i not "%~1"=="ec2" exit /b 0\n'
        f'if /i not "%~2"=="{step}" exit /b 0\n'
        f'echo Done > "%~dp0{marker.name}"\n'
        f'"{sys.executable}" -I -c "import time; time.sleep(10)"\n'
        "exit /b 1\n",
    )
    action = "-BringBack" if step in BACK.values() else "-PutAway"
    with subprocess.Popen(
        [t.bin / "agentspace-operator.exe", "boot-disk", *item.where, action],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        env=t.env | {"AGENTSPACE_AWS_CMD": str(seam)},
        cwd=t.home,
    ) as process:
        try:
            disk.until(lambda: marker.is_file() or process.poll() is not None, "Cut deadline", 300, 0.1)
            require(marker.is_file() and process.poll() is None, f"Missed {step} cut")
        finally:
            if process.poll() is None:
                process.kill()  # Only the private operator by its retained handle.
            process.wait(timeout=30)
        require(process.returncode != 0, "Operator exited before the cut")
    new.say(f"Cut {t.name} after {step}")


def refusal(t: Trial, reason: str, *, running: bool = False) -> None:
    state = "running" if running else "stopped"
    item = t.verified()
    before = t.observe()
    require(
        before["State"]["Name"] == state and not t.inventory("snapshots", "tag:agentspace-boot", item.target.key),
        "Wrong refusal setup",
    )
    code, out, err = t.operator_call("-PutAway")
    require(code == (0 if running else 1) and not out and err.strip() == reason, "Wrong refusal")
    after = t.observe()
    require(
        after["State"]["Name"] == state
        and root(before) == root(after)
        and not t.inventory("snapshots", "tag:agentspace-boot", item.target.key)
        and not any(tag["Key"] == "agentspace-boot" for tag in t.volume(t.original).get("Tags", [])),
        "A refusal changed the disk",
    )


def refusals(t: Trial) -> None:
    # The first machine is stopped but still held. The next lease has
    # ended but its stop is suppressed in this private home only.
    t.verified()
    t.ec2("stop-instances", "--instance-ids", t.instance)
    t.stopped(t.name)
    require(t.lease(t.identity)["state"] == "ready", "Missing live lease")
    refusal(t, "Nothing was changed: The host has a live lease.")
    t.release()
    t.request()
    t.release(idle=True)
    refusal(t, "Nothing to do: The machine is not stopped.", running=True)
    t.pass_once("down")
    t.stopped(t.name)
    t.verified()
    path = t.state / "leases.json"
    original = path.read_bytes()
    try:
        path.write_bytes(original[: len(original) // 2])
        refusal(t, "Nothing was changed: The lease file could not be read whole.")
    finally:
        path.write_bytes(original)


def prove_preview(t: Trial) -> None:
    """Check the preview on the private stopped host before trusting it on real hosts."""
    item = t.verified()
    path = t.state / "hosts" / item.target.key / "boot-disk.json"
    before = path.read_bytes() if path.exists() else None
    machine = t.observe()
    volume = t.volume(t.original)
    require(
        machine["State"]["Name"] == "stopped" and (root(machine) or {})["VolumeId"] == t.original,
        "Wrong preview source",
    )
    require(preview(*t.operator_call("-PutAway", dry=True)) == "Would save", "Wrong preview on private host")
    after = t.observe()
    require(
        (path.read_bytes() if path.exists() else None) == before
        and not t.inventory("snapshots", "tag:agentspace-boot", item.target.key)
        and after["State"] == machine["State"]
        and root(after) == root(machine)
        and t.volume(t.original) == volume,
        "Preview changed the private host",
    )


def put_away(t: Trial) -> str:
    """Advance one pass at a time. Every interruption returns to its own new lease."""
    machine = t.observe()
    require(
        machine["State"]["Name"] == "stopped" and (root(machine) or {})["VolumeId"] == t.original,
        "Not the stopped original",
    )
    t.launch = machine["LaunchTime"]
    if t.part == "round":
        prove_preview(t)
    if t.part == "save":
        cut(t, PUT[t.part])
    else:
        t.pass_once("-PutAway")
    if t.part in ("save", "saving"):
        require(
            t.saved()["State"] in ("pending", "completed") and (root(t.observe()) or {})["VolumeId"] == t.original,
            "Save lost original",
        )
        return "original"
    disk.until(lambda: t.saved()["State"] == "completed", "Snapshot incomplete", 1200)
    if t.part in ("tag", "detach"):
        cut(t, PUT[t.part])
    else:
        t.pass_once("-PutAway")
    if t.part == "tag":
        boot_tags(t.volume(t.original), t.target().target.key, t.instance)
        require((root(t.observe()) or {})["VolumeId"] == t.original, "Tag cut missed the attached disk")
        return "original"
    disk.until(t.detached, "Not detached", 300)
    boot_tags(t.volume(t.original), t.target().target.key, t.instance)
    require(t.saved()["State"] == "completed", "No complete copy after detach")
    if t.part in ("detached", "detach"):
        return "original"
    if t.part == "delete":
        cut(t, PUT[t.part])
    else:
        t.pass_once("-PutAway")
    disk.until(t.deleted, "Original volume remains", 300)
    require(root(t.observe()) is None and t.saved()["State"] == "completed", "No complete copy while away")
    if t.part not in BACK:
        return "restored"
    cut(t, BACK[t.part])
    # AWS can show the old disk as deleting for half an hour (D262 S19).
    rows = t.inventory("volumes", "tag:agentspace-boot", t.target().target.key)
    (made,) = [row for row in rows if row["State"] not in GONE]
    boot_tags(made, t.target().target.key, t.instance)
    require(made["SnapshotId"] == t.snapshot_id, "Cut on wrong return")
    t.disks.add(made["VolumeId"])
    if t.part == "make":
        require(root(t.observe()) is None and not made["Attachments"], "Create cut missed the unattached disk")
    else:
        disk.until(lambda: (root(t.observe()) or {}).get("Status") == "attached", "Not attached", 300)
        mapping = root(t.observe()) or {}
        require(
            mapping["VolumeId"] == made["VolumeId"] and mapping["DeleteOnTermination"] is (t.part == "flag"),
            "Wrong attachment at cut",
        )
    return made["VolumeId"]


def returned(t: Trial, expected: str, source: str, *, pending: bool = False) -> float:
    if t.part == "manual":
        t.pass_once("-BringBack")
        machine = t.observe()
        mapping = root(machine) or {}
        require(machine["State"]["Name"] == "stopped" and mapping, "Manual return did not attach the root")
        volume = t.volume(mapping["VolumeId"])
        valid_disk(volume, mapping, t.gib)
        require(
            mapping["VolumeId"] != t.original and volume["SnapshotId"] == t.snapshot_id,
            "Manual return used the wrong volume",
        )
        source = mapping["VolumeId"]
    elapsed = t.request(large=t.part == "data", pending=pending)
    mapping = root(t.observe()) or {}
    volume = t.volume(mapping["VolumeId"])
    if source == "original":
        require(mapping["VolumeId"] == t.original, "Lease failed to recover its original disk")
    else:
        require(
            mapping["VolumeId"] != t.original
            and volume["SnapshotId"] == t.snapshot_id
            and source in ("restored", mapping["VolumeId"]),
            "Not restored from this snapshot",
        )
        boot_tags(volume, t.target().target.key, t.instance)
    require(t.files() == expected, "Returned files or metadata differ")
    return elapsed


def cut_old(t: Trial, expected: str) -> None:
    """The earlier lease may already have cleaned up its snapshot. Never manufacture a stale one."""
    item = t.verified()
    old = t.snapshot_id

    def ready() -> bool:
        rows = t.inventory("snapshots", "snapshot-id", old)
        return not rows or rows[0]["State"] == "completed"

    disk.until(ready, "Interrupted snapshot did not finish", 1200)
    t.release()
    if not t.inventory("snapshots", "snapshot-id", old):
        new.say("Not shown — no older boot snapshot remained for a delete-snapshot cut")
        return
    require(t.saved()["SnapshotId"] == old, "Different older snapshot")
    machine = t.observe()
    require(
        machine["LaunchTime"] != t.launch and (root(machine) or {})["VolumeId"] == t.original,
        "Second launch not confirmed",
    )
    t.launch = machine["LaunchTime"]
    t.pass_once("-PutAway")

    def complete() -> bool:
        rows = t.inventory("snapshots", "tag:agentspace-boot", item.target.key)
        require(len(rows) == 2 and any(row["SnapshotId"] == old for row in rows), "Expected an older snapshot")
        (current,) = [row for row in rows if row["SnapshotId"] != old]
        require(
            boot_tags(current, item.target.key, t.instance)["agentspace-boot-launch"] == t.launch
            and current["VolumeId"] == t.original,
            "Newer snapshot has wrong source",
        )
        t.copies.add(current["SnapshotId"])
        t.snapshot_id = current["SnapshotId"]
        return current["State"] == "completed"

    disk.until(complete, "Newer snapshot incomplete", 1200)
    cut(t, "delete-snapshot")
    disk.until(lambda: not t.inventory("snapshots", "snapshot-id", old), "Older snapshot remains", 300)
    require(
        t.saved()["State"] == "completed" and (root(t.observe()) or {})["VolumeId"] == t.original,
        "No complete copy after pruning",
    )
    returned(t, expected, "original")


def run_part(t: Trial) -> None:
    t.reserve(t.name, None)
    if t.part == "refuse":
        # With no stop after the second release, a data end would mask the running-machine check.
        t.target()
        result = new.run(
            [
                t.bin / "agentspace.exe",
                "project",
                "disks",
                t.project,
                "--end-with-lease",
                "off",
                "--confirm",
                t.project,
            ],
            env=t.env,
            cwd=t.home,
        )
        require(result[0] == 0, "Could not isolate the running-machine refusal")
    t.request()
    if t.part != "control":
        t.baseline()
    expected = t.files(write=True)
    plain = control(t, expected) if t.part in ("manual", "control", "round") else None
    if t.part == "control":
        return
    if t.part == "round":
        t.timed_lookup()
    before = t.observe()["InstanceType"]
    data = None
    if t.part == "refuse":
        refusals(t)
    elif t.part == "data":
        data = t.keep_one()
    else:
        t.release()
    disk.until(lambda: t.warm_copy()["State"] == "completed", "First snapshot incomplete", 4500)
    source = put_away(t)
    if t.part == "retire":
        return  # The finally clause retires the machine with no root, then checks the AWS inventory.
    elapsed = returned(t, expected, source, pending=t.part == "saving")
    if plain is not None:
        new.say(f"Ready {t.name} plain {plain:.1f} s, restored {elapsed:.1f} s. File digests match")
    if t.part == "saving":
        cut_old(t, expected)
    if data:
        require(t.observe()["InstanceType"] != before, "Return did not change size")
        t.check_data(*data)


def preview(code: int | None, out: str, err: str) -> str:
    """Only known outcomes may be printed. An unexplained refusal is never safe."""
    line = err.strip()
    require(not out and len(line.splitlines()) == 1, "Missing or extra preview output")
    if code == 1 and line == "Nothing was changed: The host has a live lease.":
        return "Live lease"
    require(code == 0, "Preview refused")
    if line == "Would save the boot disk.":
        return "Would save"
    if line == "Nothing to do: The machine is not stopped.":
        return "Running"
    if line == "Waiting: The data disk end is not complete. Run -PutAway again to continue.":
        return "Waiting for data disks"
    raise Failed("Unexpected preview")


def real(programs: Path) -> None:
    """Only the keeper runs this point, after the throwaways. No state override or mutating command."""
    require(new.WINDOWS and not any(k.upper().startswith("AGENTSPACE_") for k in os.environ), "Need a clean laptop")
    home: Path = new.real_home()

    def names() -> list[tuple[str, str]]:
        doc = json.loads((home / ".agentspace/hosts.json").read_bytes())
        targets = [disk.real_target(row) for row in doc["hosts"]]
        require(doc["version"] == 0 and targets and len(targets) == len(set(targets)), "Empty or ambiguous registry")
        return sorted(targets)

    targets = names()

    def dry(target: str, platform: str) -> None:
        result = new.run(
            [
                programs / "agentspace-operator.exe",
                "boot-disk",
                "-Host",
                target,
                "-Platform",
                platform,
                "-PutAway",
                "-DryRun",
            ],
            cwd=home,
            seconds=180,
        )
        new.say(f"Dry run {target} {platform} — {preview(*result)}")

    results = [
        disk.one(f"Dry run {target} {platform}", lambda target=target, platform=platform: dry(target, platform))
        for target, platform in targets
    ]
    require(targets == names() and all(results), "Real preview failed or targets changed")


def trial(work: lab.Lab, system: str, part: str) -> bool:
    t = Trial(work, system, part)
    passed = False
    cleaned = False
    try:
        passed = disk.one(t.name, lambda: run_part(t))
    finally:
        tails = t.log_tails()
        try:
            cleaned = not t.close()
        finally:
            if not passed or not cleaned:
                for line in tails:
                    new.say(line)
            if not cleaned:
                new.say(f"Keeper cleanup needed for {t.name} in {t.project}")
    return passed and cleaned


def jobs(part: str | None, system: str | None) -> list[tuple[str, str]]:
    all_jobs = [(key, part) for key in SYSTEMS] if part in ("control", "manual") else list(JOBS)
    return [(s, p) for s, p in all_jobs if system in (None, s) and part in (None, p)]


def check(work: lab.Lab, selected: list[tuple[str, str]], evidence: Path | None) -> bool:
    programs = work.builds.bin(work.commit)
    if selected == [("real", "real")]:
        return bool(disk.one("Real hosts", lambda: real(programs)))
    if not selected or any(part != "control" for _, part in selected):
        code, out, err = new.run([programs / "agentspace-operator.exe", "boot-disk", "--help"], seconds=30)
        require(
            code == 0 and all(flag in out + err for flag in ("-PutAway", "-BringBack", "-DryRun")), "Need boot-disk"
        )
    passed: list[bool] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=16) as pool:
        futures = [pool.submit(trial, work, system, part) for system, part in selected]
        for future in concurrent.futures.as_completed(futures):
            try:
                passed.append(future.result())
            except Exception as exc:  # noqa: BLE001  # Continue independent hosts and withhold command text and paths.
                new.say(f"Setup or cleanup failed ({type(exc).__name__})")
                passed.append(False)
    if tuple(selected) != JOBS or evidence is None:
        new.say("Rehearsal passed" if passed and all(passed) else "Partial or failed rehearsal")
        return False
    tree = new.spool_of.git(new.HERE.parents[1], "rev-parse", work.commit + "^{tree}").strip()

    def clock() -> None:
        receipt = json.loads((evidence / "skew.json").read_bytes())
        require(
            re.fullmatch("[a-f0-9]{40}", tree)
            and receipt["check"] == "boot_disk_skew"
            and receipt["tree"] == tree
            and receipt["passed"] is True,
            "Missing proof of a refused boot save an hour ahead on this tree",
        )

    passed.append(disk.one("One hour ahead", clock))
    if len(passed) != len(JOBS) + 1 or not all(passed):
        new.say("Real hosts skipped because an earlier check failed")
        return False
    return bool(disk.one("Real hosts", lambda: real(programs)))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--commit")
    parser.add_argument("--confirm")
    parser.add_argument("--part", choices=sorted({"manual", "control", "real", *(p for _, p in JOBS)}))
    parser.add_argument("--system", choices=tuple(SYSTEMS))
    parser.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    selected = [("real", "real")] if args.part == "real" else jobs(args.part, args.system)
    if args.dry_run:
        for system, part in selected if args.part != "real" else []:
            new.say(f"Would make and retire a fresh v0754 project for {system} {part}")
        if args.part == "real" or (not args.system and not args.part):
            new.say("Would check every real host by boot-disk -PutAway -DryRun last")
        new.say("Plan only. No live result.")
        return 0

    def run() -> None:
        require(
            args.confirm == "0754" and args.commit and re.fullmatch("[0-9a-f]{40}", args.commit) and selected,
            "Need --confirm 0754 and a full commit",
        )
        require(args.part or args.system or args.evidence, "Full run needs --evidence")
        require(
            check(lab.Lab(args.commit, None), selected, args.evidence) and not args.part and not args.system,
            "Partial or failed check",
        )

    ok = disk.one("Full check", run)
    print("Yes" if ok else "No", flush=True)
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
