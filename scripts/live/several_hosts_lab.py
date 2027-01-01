# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Laptop side of the live check of named hosts and self-service (D260 and D262).

RFC 2119 keywords are binding. Only a fresh, private project is a target. A retirement MUST
match its reservation, the registry, and the stack's own name and public CA key. A missing
or ambiguous proof leaves the resource for the keeper. No home is removed recursively.
"""

import concurrent.futures
import datetime
import importlib.util
import json
import os
import re
import secrets
import shutil
import subprocess
import threading
import time
from pathlib import Path
from types import ModuleType
from typing import Any

ARM, AMD, WINDOWS = "linux/arm64", "linux/amd64", "windows/amd64"
Record = dict[str, Any]
Result = tuple[int | None, str, str]


def _relay() -> ModuleType:
    spec = importlib.util.spec_from_file_location("new_hosts", Path(__file__).with_name("new-host-times.py"))
    if not spec or not spec.loader:
        raise ImportError("Missing new host relay")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


new = _relay()


class Lab:
    """Build before any timed run. Reuse only a complete build of exactly this pushed commit."""

    def __init__(self, commit: str, old: str | None) -> None:
        if not new.WINDOWS or any(k.startswith(("NEW_HOSTS_", "WINDOWS_FLEET_")) for k in os.environ):
            raise RuntimeError("The live check requires the Windows laptop without test overrides")
        real: Path = new.real_home()
        if shutil.disk_usage(real).free < new.FREE:
            raise RuntimeError("The laptop needs at least 200 GB free for the live check")
        if not new.has_include(real / ".ssh/config"):
            raise RuntimeError("The SSH include must already be in place")
        self.work = real / "as-new-hosts"
        self.builds = new.Builds(self.work)
        self.commit = self._build(commit)
        self.old = self._build(old) if old else None

    def _build(self, ref: str) -> str:
        sha: str = new.spool_of.commit(new.HERE.parents[1], ref)
        # Builds.bin has a thread lock. Separate invocations of a part need
        # the same exclusion across processes, including the marker check.
        until = time.monotonic() + 5400
        while not (held := new.hold(self.work / "live-build.lock")):
            if time.monotonic() >= until:
                raise RuntimeError("Another live build is still running")
            time.sleep(2)
        with held:
            folder: Path = self.builds.folder / sha[:12]
            marker = folder / "whole"
            if folder.exists() and marker.read_text().strip() != sha:
                raise RuntimeError("The cached build is for another commit")
            programs: Path = self.builds.bin(sha)
            if marker.read_text().strip() != sha:
                raise RuntimeError("The build marker is for another commit")
        required = ("agentspace", "agentspace-operator", "agentspace-keeper", "agentspace-ssh-proxy")
        if not all((programs / f"{name}.exe").is_file() for name in required):
            raise RuntimeError("The build is incomplete")
        return sha

    def group(self, tag: str, platform: str, *, gpu: bool = False, legacy: bool = False, limit: int = 8) -> Group:
        if (
            platform not in (ARM, WINDOWS)
            or (gpu and platform != WINDOWS)
            or (legacy and (not self.old or platform != ARM))
            or limit not in (8, 12)
        ):
            raise ValueError("Unexpected live check setup")
        return Group(self, tag, platform, gpu, legacy, limit)


class _Home:
    """The reservation that new-host-times.Host reads to prepare one home shared by the whole group."""

    def __init__(self, lab: Lab, platform: str, gpu: bool, legacy: bool, ticket: str) -> None:
        self.work = lab.work
        self.project = f"v{ticket}-{secrets.token_hex(9)}"
        self.platform = platform
        self.system = "gpu" if gpu else "win" if platform == WINDOWS else "arm"
        self.commit = lab.old if legacy else lab.commit

    def hosts(self) -> dict[str, Record]:
        return {self.project: {"commit": self.commit, "platform": self.platform, "system": self.system}}


class _Reservation:
    """All the names for one target, even when an old lease does not carry the name architect."""

    def __init__(self, project: str, platform: str, host: str, disk: str | None) -> None:
        named = "" if (platform, host) == (ARM, "architect") else host
        self.target = new.fleet.Target(project, platform, named)
        self.host, self.disk = host, disk
        self.where = ("-Host", self.target.operator, "-Platform", platform)
        self.label = f"{project} {platform} {host}"
        part = "" if platform == ARM else platform.replace("/", "-") + "-"
        self.stack = f"agentspace-{part}host-{project}" + (f"--{named}" if named else "")
        self.retired = False
        self.volumes: dict[str, str] = {}
        self.requests: dict[str, tuple[str, int, str | None]] = {}
        if disk:
            name, size = disk.split(":")
            self.requests[name] = disk, int(size), None

    def aliases(self, ssh: Path) -> bool:
        return any(
            os.path.lexists(ssh / "agentspace.d" / f"agentspace-{kind}.{self.target.key}")
            for kind in ("project", "host")
        )


# Read only. A PID can already belong to another process when the keeper exits.
HOLDER_START = """
$ErrorActionPreference = 'Stop'
$number = [int][Console]::ReadLine()
try { $p = [Diagnostics.Process]::GetProcessById($number) }
catch [ArgumentException] { 'Gone'; exit 0 }
try {
    $null = $p.SafeHandle
    if ($p.HasExited) { 'Gone' }
    else { $p.StartTime.ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ', [Globalization.CultureInfo]::InvariantCulture) }
} finally { $p.Dispose() }
"""


def _valid_start(value: str) -> bool:
    when = datetime.datetime.fromisoformat(value)
    return when.isoformat(timespec="milliseconds").replace("+00:00", "Z") == value


class Group:
    """One private registry and CA, and the in-memory list of just what this run reserved."""

    ticket = "0615"

    def __init__(self, lab: Lab, tag: str, platform: str, gpu: bool, legacy: bool, limit: int) -> None:
        source = _Home(lab, platform, gpu, legacy, self.ticket)
        self.project, self.platform, self._legacy, self._gpu = source.project, platform, legacy, gpu
        self._other: str | None = None
        self._reservations: dict[str, _Reservation] = {}
        self._lock = threading.Lock()
        self._keeper: subprocess.Popen[bytes] | None = None
        self._closed = False
        self._current: Path = lab.builds.bin(lab.commit)
        self._host = new.Host(source, lab.builds, self.project)
        self.home: Path = self._host.home
        self.ssh: Path = self._host.ssh
        self.env: dict[str, str] = self._host.env
        self.state = self.home / ".agentspace"
        # Windows OpenSSH resolves Include under HOME if set. USERPROFILE keeps the
        # programs and proxy in this private home, but SSH needs the laptop's include.
        self.env.pop("HOME", None)
        self.env.update(AGENTSPACE_STATE_DIR=str(self.state), POWERSHELL_TELEMETRY_OPTOUT="1")
        if os.path.lexists(self.home) or not new.has_include(self.ssh / "config"):
            raise RuntimeError("The home is taken or the SSH configuration has changed")
        if not re.fullmatch(r"[A-Za-z0-9 -]{1,40}", tag):
            raise ValueError("Invalid group label")
        new.say(f"Preparing {tag} in {self.project} on {platform} for #{self.ticket}")
        try:
            self._host.make_home()
            self._prepare(limit)
        except BaseException as exc:
            # A concurrent creator can own the name even after the check above.
            if isinstance(exc, FileExistsError) and exc.filename == str(self.home):
                new.say(f"Home collision for {self.project}. The existing home was left alone")
            else:
                for leftover in self._unlink():
                    new.say(f"Left for the keeper after setup failed — {leftover}")
            raise

    @property
    def bin(self) -> Path:
        return self._host.bin

    def _prepare(self, limit: int) -> None:
        if new.fleet.named(self._host.lease_help(self.bin)) == self._legacy:
            raise RuntimeError("The build does not have the expected host option")
        regions = self.state / "regions.json"
        self.region: str = json.loads(regions.read_bytes())["current"] if regions.exists() else "us-east-2"
        if not re.fullmatch(r"[a-z]{2}(-[a-z]+)+-[0-9]{1,2}", self.region):
            raise RuntimeError("Invalid region")
        if self._volumes():
            raise RuntimeError("Refusing a project with existing disks")
        if self._legacy or (self.platform != ARM and limit == 8):
            return
        path = self.state / "projects.json"
        document = json.loads(path.read_bytes())
        (entry,) = document["projects"]
        if entry["name"] != self.project:
            raise RuntimeError("The project file names another project")
        if self.platform == ARM:
            entry["platforms"] = [{"platform": p, "approved": entry["approved"]} for p in (ARM, AMD)]
        if limit != 8:
            entry["most_hosts"] = limit
        path.write_text(json.dumps(document), encoding="utf-8")

    def upgrade(self) -> None:
        if not self._legacy or self._keeper or not new.fleet.named(self._host.lease_help(self._current)):
            raise RuntimeError("Only an old host without a keeper can be upgraded to a named build")
        self._host.bin = self._current
        self._legacy = False

    def _aws(self, *args: str) -> Result:
        return new.run(
            [new.AWS, *args, "--region", self.region, "--output", "json"], env=self.env, cwd=self.home, seconds=120
        )

    def _stack(self, item: _Reservation) -> Record | None:
        code, out, err = self._aws("cloudformation", "describe-stacks", "--stack-name", item.stack)
        if code == 0:
            (stack,) = json.loads(out)["Stacks"]
            if stack["StackName"] != item.stack:
                raise RuntimeError("The stack name does not match")
            return stack
        if code and "(ValidationError)" in err and f"Stack with id {item.stack} does not exist" in err:
            return None
        raise RuntimeError("Could not check whether the stack exists")

    def _volumes(self) -> list[Record]:
        if self._other:
            code, out, _ = self._aws(
                "ec2", "describe-volumes", "--filters", f"Name=tag:agentspace-project,Values={self._other}"
            )
            if code != 0 or json.loads(out)["Volumes"] != []:
                raise RuntimeError("Unexpected second project disk")
        code, out, _ = self._aws(
            "ec2", "describe-volumes", "--filters", f"Name=tag:agentspace-project,Values={self.project}"
        )
        if code != 0:
            raise RuntimeError("Could not check the project's disks")
        return json.loads(out)["Volumes"]

    def second_project(self) -> str:
        """A second project in the same registry, for a real scope check. It never requests disks."""
        if self._other or self._closed or self.ticket != "0643":
            raise RuntimeError("Unexpected second project")
        name = f"v0643-{secrets.token_hex(9)}"
        if name == self.project:
            raise RuntimeError("Project collision")
        self._host.lease_cli(
            "project", "create", name, "--platform", self.platform, "--repository", f"SixbucksSolutions/{name}"
        )
        if {p["name"] for p in self._records("projects")} != {self.project, name}:
            raise RuntimeError("Unexpected project list")
        self._other = name
        self._volumes()
        return name

    def reserve(self, host: str, disk: str | None, *, other: bool = False) -> None:
        """Run before the start barrier. Never adopt a pre-existing host, stack or alias."""
        if (self._legacy and host != "architect") or (
            not self._legacy and not re.fullmatch(self.ticket + r"-[a-z0-9-]{1,25}", host)
        ):
            raise ValueError("Not a host of this check")
        if disk is not None and not new.fits(self.platform, disk):
            raise ValueError("Invalid disk for this check")
        project = self._other if other else self.project
        if not project or (other and disk):
            raise ValueError("Unexpected project or disk")
        with self._lock:
            if host in self._reservations:
                if self._item(host).disk != disk or self._item(host).target.project != project:
                    raise ValueError("The reserved disk cannot change")
                return
        item = _Reservation(project, self.platform, host, disk)
        if item.aliases(self.ssh) or self._stack(item) is not None:
            raise RuntimeError("Refusing a name already in use")
        with self._lock:
            if self._closed or host in self._reservations:
                raise RuntimeError("The reservation is no longer free")
            self._reservations[host] = item
            new.say(f"Reserved {item.label} for the check" + (f" with disk {disk}" if disk else ""))

    def reserve_disk(self, host: str, disk: str, snapshot: str, original_gib: int) -> None:
        """Reserve an additional data disk made from a known copy of this test."""
        item = self._item(host)
        name, _, amount = disk.partition(":")
        if not re.fullmatch(r"snap-[0-9a-f]{17}", snapshot):
            raise ValueError("Invalid snapshot")
        if amount == f"from={snapshot}":
            size = original_gib
        elif re.fullmatch(r"[0-9]{2,3},from=" + re.escape(snapshot), amount):
            size = int(amount.partition(",")[0])
        else:
            raise ValueError("Unexpected restore request")
        if name in item.requests or not new.fits(self.platform, f"{name}:{size}") or size < original_gib:
            raise ValueError("Disk conflicts with its reservation")
        item.requests[name] = disk, size, snapshot

    def _item(self, host: str) -> _Reservation:
        item = self._reservations.get(host)
        if self._closed or not item or item.retired:
            raise RuntimeError("This host is not on the live reservation list")
        return item

    def _records(self, name: str) -> list[Record]:
        path = self.state / f"{name}.json"
        for attempt in range(21):
            try:
                return json.loads(new.fleet.text_of(path))[name]
            except FileNotFoundError:
                if attempt == 20:
                    if name == "hosts" and not any(self.state.glob("hosts.json.*.tmp")):
                        return []
                    raise
                time.sleep(0.1)
        raise RuntimeError("Could not read the registry")

    def _registry(self) -> dict[str, Record]:
        records: dict[str, Record] = {}
        for row in self._records("hosts"):
            host = row.get("host", "architect")
            item = self._item(host)
            if (
                host in records
                or not item.target.matches(row, record=True)
                or row["stack"] != item.stack
                or row.get("region", "us-east-2") != self.region
            ):
                raise RuntimeError("The registry does not match the reservation")
            records[host] = row
        return records

    def _verify(self, item: _Reservation) -> Record | None:
        """The stack's CA comes from this invocation's throwaway home (agentspace-sync, deploy)."""
        row = self._registry().get(item.host)
        stack = self._stack(item)
        if stack is None:
            if row and (row.get("instance_id") or row["state"] == "ready"):
                raise RuntimeError("Cannot match the recorded instance to its stack")
            return row
        params = {p["ParameterKey"]: p["ParameterValue"] for p in stack["Parameters"]}
        ca = (self.state / "ca/agentspace_ca.pub").read_text(encoding="utf-8").split()
        instances = [o["OutputValue"] for o in stack.get("Outputs", []) if o["OutputKey"] == "InstanceId"]
        if (
            not row
            or (row["state"] == "ready" and not row.get("instance_id"))
            or params["HostName"] != item.stack
            or len(ca) < 2
            or params["CaPublicKey"] != " ".join(ca[:2])
            or (row.get("instance_id") and instances != [row["instance_id"]])
        ):
            raise RuntimeError("The stack is not proven to belong to this check")
        return row

    def _lease(self, lease: Record) -> _Reservation:
        item = self._item(lease.get("host", "architect"))
        if not item.target.matches(lease):
            raise RuntimeError("The lease does not match the reservation")
        return item

    def _check_create(self, args: tuple[str, ...]) -> None:
        options: dict[str, str] = {}
        words = iter(args)
        for flag in words:
            if flag in ("--yes", "--wait"):
                continue
            if (
                flag
                not in (
                    "--project",
                    "--platform",
                    "--host",
                    "--disk",
                    "--gpu",
                    "--size",
                    "--memory",
                    "--ttl",
                    "--label",
                    "--for",
                )
                or flag in options
            ):
                raise ValueError("Unexpected create option")
            value = next(words, "")
            if not value or value.startswith("-"):
                raise ValueError("Missing create argument")
            options[flag] = value
        if not new.has_include(self.ssh / "config"):
            raise RuntimeError("Unexpected project or missing SSH include")
        platform = options.get("--platform")
        name = options.get("--host", "architect" if self._legacy else "")
        if (
            options.get("--project") == self.project
            and name in ("", "host-001")
            and platform == self.platform == ARM
            and not self._legacy
            and not ({"--gpu", "--disk"} & options.keys())
        ):
            return  # The two intentionally invalid requests in L4.
        item = self._item(name)
        if platform != self.platform and not (platform == AMD and self.platform == ARM and name in self._registry()):
            raise ValueError("Unexpected platform")
        if (
            options.get("--project") != item.target.project
            or options.get("--disk") not in (None, *(request[0] for request in item.requests.values()))
            or ("--gpu" in options) != self._gpu
        ):
            raise ValueError("Unexpected disk or GPU")

    def cli(self, *args: str) -> Result:
        if self._closed or args[:1] != ("lease",):
            raise ValueError("Only this check's lease commands are allowed")
        if args[1:2] == ("create",):
            self._check_create(args[2:])
        elif args[1:2] in (("release",), ("get",), ("touch",), ("renew",)):
            if len(args) != 3 or args[2].startswith("-"):
                raise ValueError("Expected a single lease identifier")
            (row,) = [lease for lease in self._records("leases") if lease["id"] == args[2]]
            item = self._lease(row)
            if args[1] == "release":
                if self._verify(item) is None and row["state"] == "ready":
                    raise RuntimeError("A ready lease has no verified host")
                new.say(f"Releasing a lease on {item.label} because its use in the check has ended")
        elif args == ("lease", "list", "--project", self.project, "--all"):
            args = (*args[:-1], *new.history(self.bin, self.env, self.home))
        else:
            raise ValueError("Unexpected lease command")
        return new.run([self.bin / "agentspace.exe", *args], env=self.env, cwd=self.home, seconds=new.READY_SECONDS)

    def operator(self, *args: str) -> str:
        if self._closed:
            raise RuntimeError("The group is closed")
        registry = self._registry()
        if args != ("status", "-All"):
            if args[:1] not in (("sync",), ("status",)) or not any(
                args[1:] == self._item(name).where for name in registry
            ):
                raise ValueError("Unexpected operator command")
        if args[0] == "sync" and not self._verify(
            next(self._item(name) for name in registry if args[1:] == self._item(name).where)
        ):
            raise RuntimeError("The original host has no verified record")
        return self._host.operator(*args, seconds=1800)

    def start_keeper(self) -> None:
        if self._closed or self._keeper or not self._registry():
            raise RuntimeError("No hosts for a fresh keeper")
        for row in self._records("leases"):
            if row["state"] in ("ready", "pending"):
                self._verify(self._lease(row))
        # A holder starts with the logon environment. As in nobody-holds.py it needs the private
        # home again, including for the proxy. The idle probe already inherits the right home.
        wrapper = self.home / "holder-ssh.cmd"
        guard = self.home / "no-guard.cmd"
        wrapper.write_text(
            "@echo off\r\nsetlocal DisableDelayedExpansion\r\n"
            'set "AGENTSPACE_SSH_DIR=%USERPROFILE%\\.ssh"\r\n'
            'set "USERPROFILE=%~dp0."\r\nset "HOME="\r\n'
            'set "AGENTSPACE_STATE_DIR=%USERPROFILE%\\.agentspace"\r\n'
            '"%SystemRoot%\\System32\\OpenSSH\\ssh.exe" %*\r\n',
            encoding="ascii",
            newline="",
        )
        guard.write_text("@exit /b 0\r\n", encoding="ascii", newline="")
        new.say(f"Starting the private keeper of {self.project} with a stand-in guard")
        self._keeper = subprocess.Popen(
            [self.bin / "agentspace-keeper.exe", "-Watch", "-SshExe", wrapper],
            env=self.env | {"AGENTSPACE_GUARD_CMD": str(guard), "AGENTSPACE_IDLE_SSH_CMD": new.fleet.SSH},
            cwd=self.home,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )

    def _disks(self, item: _Reservation, row: Record | None, *, retiring: bool = False) -> dict[str, str]:
        disks: dict[str, str] = {}
        for volume in self._volumes():
            tags = {t["Key"]: t["Value"] for t in volume["Tags"]}
            if tags["agentspace-project"] != self.project or tags["agentspace-platform"] != self.platform:
                raise RuntimeError("Found a volume outside the project and platform")
            if volume["State"] == "deleting":
                continue
            if tags.get("agentspace-host") != (item.target.hostname or None):
                if tags.get("agentspace-host", "architect") not in self._reservations:
                    raise RuntimeError("Found an unreserved disk")
                continue
            name = tags["agentspace-letter" if self.platform == WINDOWS else "agentspace-name"]
            if (
                not row
                or not row.get("instance_id")
                or name not in item.requests
                or name in disks
                or volume["Size"] != item.requests[name][1]
                or (volume.get("SnapshotId") or None) != item.requests[name][2]
                or not volume["VolumeId"]
                or (name in item.volumes and item.volumes[name] != volume["VolumeId"])
                or (
                    not (
                        retiring
                        and name in item.volumes
                        and volume["State"] == "available"
                        and not volume["Attachments"]
                    )
                    and (
                        volume["State"] != "in-use"
                        or len(volume["Attachments"]) != 1
                        or volume["Attachments"][0]["State"] != "attached"
                    )
                )
                or any(a["InstanceId"] != row.get("instance_id") for a in volume["Attachments"])
            ):
                raise RuntimeError("The disk or its attachment does not match the reservation")
            disks[name] = volume["VolumeId"]
        return disks

    def bind_disk(self, host: str, instance: str, name: str | None = None) -> str:
        """Pin the in-use data disks to their verified stack before any guest write or removal."""
        item = self._item(host)
        row = self._verify(item)
        if not row or row["state"] != "ready" or row["instance_id"] != instance:
            raise RuntimeError("The disk has no verified machine")
        disks = self._disks(item, row)
        key = name or (item.disk or "").partition(":")[0]
        if not disks.get(key) or not item.volumes.items() <= disks.items():
            raise RuntimeError("One of the disks is missing")
        item.volumes.update(disks)
        return disks[key]

    def _stopped(self, instance: str) -> None:
        """A stopping machine can still hold its data disk. A lease release starts the stop detached."""
        until = time.monotonic() + 900
        while True:
            code, out, _ = self._aws("ec2", "describe-instances", "--instance-ids", instance)
            if code != 0:
                raise RuntimeError("Could not check whether the machine stopped")
            (reservation,) = json.loads(out)["Reservations"]
            (machine,) = reservation["Instances"]
            if machine["InstanceId"] != instance or time.monotonic() >= until:
                raise RuntimeError("Could not confirm the stop before disk removal")
            if machine["State"]["Name"] == "stopped":
                return
            time.sleep(5)

    def retire(self, host: str) -> None:
        item = self._item(host)
        for lease in self._records("leases"):
            if item.target.matches(lease) and lease["state"] in ("pending", "ready"):
                if self.cli("lease", "release", lease["id"])[0] != 0:
                    raise RuntimeError("The lease was not released")
        row = self._verify(item)
        disks = self._disks(item, row, retiring=True)
        if row:
            if disks:
                if disks != item.volumes:
                    raise RuntimeError("No proof of the original disk")
                self._stopped(row["instance_id"])
            while disks:
                if self._disks(item, self._verify(item), retiring=True) != disks:
                    raise RuntimeError("A disk changed while waiting")
                name, _ = disks.popitem()
                new.say(f"Removing disk {name} of {item.label} because its test files are no longer needed")
                extra = ("-DiscardWork",) if self.platform == ARM else ()
                self._host.patiently(
                    "disk", *item.where, "-Remove", name, "-Confirm", f"{item.target.key}:{name}", *extra
                )
                self._verify(item)
            new.say(f"Retiring {item.label} and its boot disk because the check has finished with them")
            self._host.patiently("retire", *item.where, "-Confirm", item.target.key)
        if self._verify(item) or self._disks(item, None) or item.aliases(self.ssh):
            raise RuntimeError("The host, disk or alias remains")
        item.retired = True

    def _finish(self, item: _Reservation) -> list[str]:
        if item.retired:
            return []
        try:
            self.retire(item.host)
        except Exception:  # noqa: BLE001  # Fail this reservation while the other retirements run.
            return [item.label + (" with reserved disks " + ", ".join(item.requests) if item.requests else "")]
        return []

    def _unlink(self) -> list[str]:
        failed: list[str] = []
        new.say(f"Removing links from the private home of {self.project} because its programs are finished")
        links = [*self._host.LINKS]
        if self._gpu:
            links.append(self._host.CLIENT)
        for name in links:
            try:
                link = self.home / name
                if name == self._host.CLIENT:
                    link.unlink(missing_ok=True)  # The name in the new home only, never the source of the hard link.
                else:
                    new.drop_link(link)
            except Exception:  # noqa: BLE001  # Report each remaining link without printing paths.
                failed.append(f"{self.project} home link {name}")
        return failed

    def _leases_left(self) -> bool:
        for row in self._records("leases"):
            if row["state"] in ("pending", "ready"):
                return True
            project = self._reservations[row.get("host", "architect")].target.project
            if project != row["project"]:
                return True
            short = row["id"][:8]
            if not re.fullmatch("[a-f0-9]{8}", short) or os.path.lexists(
                self.ssh / "agentspace.d" / f"agentspace-{project}-{short}"
            ):
                return True
        return False

    def _holders_left(self) -> list[str]:
        left: list[str] = []
        try:
            for path in self.state.iterdir():
                if not (path.name.startswith("board-holder.") and path.name.endswith(".json")):
                    continue
                record = json.loads(path.read_bytes())
                item = self._reservations[record.get("host", "architect")]
                pid, start = record["pid"], record["process_started_at"]
                if (
                    path.name != f"board-holder.{item.target.key}.json"
                    or record.get("platform", ARM) != self.platform
                    or type(pid) is not int
                    or not 0 < pid <= 2147483647
                    or not _valid_start(start)
                ):
                    raise ValueError("Unverified holder record")
                code, out, _ = new.run(
                    [
                        r"C:\Program Files\PowerShell\7\pwsh.exe",
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        HOLDER_START,
                    ],
                    cwd=self.home,
                    env=self.env,
                    given=str(pid).encode("ascii"),
                    seconds=15,
                )
                found = out.strip()
                if code != 0 or (found != "Gone" and not _valid_start(found)):
                    raise ValueError("Unverified holder process")
                if found == start:
                    left.append(f"{item.label} live board holder")
                else:
                    new.say(f"Old board holder record for {item.label}. The recorded process has ended")
        except OSError, KeyError, ValueError, TypeError, AttributeError:
            left.append(f"{self.project} unverified board holder")
        return left

    def close(self) -> list[str]:
        if self._closed:
            raise RuntimeError("The group is already closed")
        left: list[str] = []
        try:
            with concurrent.futures.ThreadPoolExecutor(max_workers=12) as pool:
                for result in pool.map(self._finish, self._reservations.values()):
                    left.extend(result)
            try:
                if self._registry() or any(v["State"] != "deleting" for v in self._volumes()) or self._leases_left():
                    left.append(f"{self.project} registry, disks or leases")
            except Exception:  # noqa: BLE001  # A failed inventory is not evidence that nothing remains.
                left.append(f"{self.project} unverified inventory")
        finally:
            self._closed = True
            if self._keeper:
                try:
                    until = time.monotonic() + 60
                    while self._keeper.poll() is None and any(self.state.glob("board-holder.*.json")):
                        if time.monotonic() >= until:
                            break
                        time.sleep(2)
                    if self._keeper.poll() is None:
                        new.say(f"Ending the private keeper of {self.project} because its check is over")
                        self._keeper.kill()  # Only through the process handle held since start_keeper.
                    else:
                        left.append(f"{self.project} keeper exited early")
                    self._keeper.wait(timeout=30)
                    left.extend(self._holders_left())
                except OSError, subprocess.TimeoutExpired:
                    left.append(f"{self.project} keeper may still be running")
            left.extend(self._unlink())
        return left
