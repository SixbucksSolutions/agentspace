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
import re
import secrets
import time
from pathlib import Path
from types import ModuleType, SimpleNamespace
from typing import Any

from self_service_lab import ARM, WINDOWS, Doc, Group, answer, lab, new, pair, require, size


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
        require(row["state"] == "ready" and row["disks_end"] is True, "Wrong terms")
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
            code, _, err = self.operator_call(action)
            if code == 0:
                return
            require(
                code == 1
                and err.strip() == "Nothing was changed: The provisioning lock is missing, busy or unreadable."
                and time.monotonic() < deadline,
                f"Operator refused {action}",
            )
            time.sleep(2)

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
                not self.inventory("volumes", "tag:agentspace-boot", item.target.key)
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
if ($items.Count -ne 1 -or $items[0].Name -cne 'proof.bin' -or $items[0].Length -ne (1MB + 32)) { exit 1 }
$public = @(Get-ChildItem -LiteralPath $keys -Force -Filter 'ssh_host_*_key.pub' | Sort-Object Name)
if (-not $public.Count) { exit 1 }
$program = Get-Item -LiteralPath (Join-Path $root 'Program Files/PowerShell/7/pwsh.exe')
$rows = foreach ($file in ($items + $public + $program)) {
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


def put_away(t: Trial) -> None:
    machine = t.observe()
    require(
        machine["State"]["Name"] == "stopped" and (root(machine) or {})["VolumeId"] == t.original,
        "Not the stopped original",
    )
    t.launch = machine["LaunchTime"]
    t.pass_once("-PutAway")
    disk.until(lambda: t.saved()["State"] == "completed", "Snapshot incomplete", 1200)
    t.pass_once("-PutAway")
    disk.until(t.detached, "Not detached", 300)
    boot_tags(t.volume(t.original), t.target().target.key, t.instance)
    t.pass_once("-PutAway")
    disk.until(t.deleted, "Original volume remains", 300)
    require(root(t.observe()) is None and t.saved()["State"] == "completed", "No complete copy while away")


def returned(t: Trial, expected: str, *, large: bool = False) -> float:
    began = time.monotonic()
    if t.part == "manual":
        t.pass_once("-BringBack")
    t.request(large=large)
    elapsed = time.monotonic() - began
    mapping = root(t.observe()) or {}
    volume = t.volume(mapping["VolumeId"])
    require(
        mapping["VolumeId"] != t.original and volume["SnapshotId"] == t.snapshot_id, "Not restored from this snapshot"
    )
    boot_tags(volume, t.target().target.key, t.instance)
    require(t.files() == expected, "Returned files or metadata differ")
    return elapsed


def run_part(t: Trial) -> None:
    t.reserve(t.name, None)
    t.request()
    if t.part != "control":
        t.baseline()
    expected = t.files(write=True)
    plain = control(t, expected)
    if t.part == "control":
        return
    disk.until(lambda: t.warm_copy()["State"] == "completed", "First snapshot incomplete", 4500)
    t.release()
    put_away(t)
    elapsed = returned(t, expected)
    new.say(f"Ready {t.name} plain {plain:.1f} s, restored {elapsed:.1f} s. File digests match")


def trial(work: lab.Lab, system: str, part: str) -> bool:
    t = Trial(work, system, part)
    try:
        passed = disk.one(t.name, lambda: run_part(t))
    finally:
        left = t.close()
        if left:
            new.say(f"Keeper cleanup needed for {t.name} in {t.project}")
    return bool(passed and not left)


def jobs(part: str | None, system: str | None) -> list[tuple[str, str]]:
    all_jobs = [(key, part) for key in SYSTEMS] if part in ("control", "manual") else list(JOBS)
    return [(s, p) for s, p in all_jobs if system in (None, s) and part in (None, p)]


def check(work: lab.Lab, selected: list[tuple[str, str]], evidence: Path | None) -> bool:
    programs = work.builds.bin(work.commit)
    if any(part != "control" for _, part in selected):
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
    require(evidence is None and all(part in ("manual", "control") for _, part in selected), "T01 rehearsal only")
    new.say("Rehearsal passed" if all(passed) else "Rehearsal failed")
    return False


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--commit")
    parser.add_argument("--confirm")
    parser.add_argument("--part", choices=sorted({"manual", "control", "real", *(p for _, p in JOBS)}))
    parser.add_argument("--system", choices=tuple(SYSTEMS))
    parser.add_argument("--evidence", type=Path)
    args = parser.parse_args()
    selected = jobs(args.part, args.system)
    if args.dry_run:
        for system, part in selected:
            new.say(f"Would make and retire a fresh v0754 project for {system} {part}")
        if not args.system and args.part in (None, "real"):
            new.say("Would check every real host by boot-disk -PutAway -DryRun last")
        new.say("Plan only. No live result.")
        return 0

    def run() -> None:
        require(
            args.confirm == "0754"
            and args.commit
            and re.fullmatch("[0-9a-f]{40}", args.commit)
            and (selected or (args.part == "real" and not args.system)),
            "Need --confirm 0754 and a full commit",
        )
        require(args.part in ("manual", "control") and args.evidence is None, "T01 rehearsal only")
        require(
            check(lab.Lab(args.commit, None), selected, args.evidence) and not args.part and not args.system,
            "Partial or failed check",
        )

    ok = disk.one("Full check", run)
    print("Yes" if ok else "No", flush=True)
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
