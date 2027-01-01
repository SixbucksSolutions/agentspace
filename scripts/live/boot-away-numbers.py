# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The trial of #0754: a boot disk that is put away as a snapshot while its host is off, and comes back.

RFC 2119 keywords; the capitals are load-bearing. Process tool, not product. The keeper runs it on the laptop:

    uv run scripts/live/boot-away-numbers.py run --out <new folder> [--hosts arm amd win gpu]
    uv run scripts/live/boot-away-numbers.py look --out <the same folder> [--hosts ...]
    uv run scripts/live/boot-away-numbers.py bare --out <the same folder> [--hosts ...]
    uv run scripts/live/boot-away-numbers.py clean-up --out <the same folder> [--hosts ...]

- It touches only the four hosts 0754-boot-<arm|amd|win|gpu> of agentspace-tests, each found by its stack's own tags, and
  volumes and snapshots that it made itself, or that were a boot disk of one of the four. It MUST NOT be given others.
- `run`, for each host, all side by side: a plain stop and start; a first snapshot of the running machine beside it; a
  stop and a second snapshot; a start with no boot disk, whose refusal is told; a boot disk from the snapshot, made
  plain; another stop and snapshot; one made at 300 MiB/s; and a last plain stop and start. After each start it times
  ssh and the first use of the tools, and takes a list of files with owner, mode, time and hash.
- **The plain restart is the control:** a file that changed over a return and not over a plain restart is told by name.
- The original boot disk stays, detached, until `clean-up`. So a host that does not come back can be given it again.
- `look` reads each host's boot disk again, after a change of machine type by the product's own programs.
- `bare` comes last, after `look`: it takes the boot disk off for good, and reads the launch time around a start of the
  machine without one. The host is then retired as it stands, which shows what a retire does with such a machine.
- `clean-up` MUST run after each host is retired: it says what a retire left behind, and deletes that, and nothing else.
- No ID of AWS's is printed. The folder holds them, and MUST NOT be committed.

Exit 0: every step was done. 1: one failed, and says which.
"""

import argparse
import base64
import concurrent.futures
import json
import re
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

PROJECT = "agentspace-tests"
SYSTEMS = {"arm": "linux/arm64", "amd": "linux/amd64", "win": "windows/amd64", "gpu": "windows/amd64"}
STACKS = {
    "linux/arm64": "agentspace-host-",
    "linux/amd64": "agentspace-linux-amd64-host-",
    "windows/amd64": "agentspace-windows-amd64-host-",
}
MARK = "trial-0754"

# The tools first, each timed, since they are what an agent waits for. Then the files, read whole.
LINUX = r"""
import hashlib, json, os, pathlib, stat, subprocess, sys, time
out = {"tools": {}, "files": {}, "unread": 0}
t0 = time.monotonic()
home = pathlib.Path.home()
out["up_s"] = float(pathlib.Path("/proc/uptime").read_text().split()[0])
for tool in ("git", "gh", "node", "codex", "claude", "cargo", "uv"):
    t = time.monotonic()
    done = subprocess.run(["bash", "-lc", tool + " --version"], capture_output=True, text=True)
    out["tools"][tool] = [done.returncode, round(time.monotonic() - t, 2)]
out["tools_s"] = round(time.monotonic() - t0, 2)
use = os.statvfs("/")
out["used_gib"] = round((use.f_blocks - use.f_bfree) * use.f_frsize / 2**30, 2)
t = time.monotonic()
read = 0
disk = os.stat("/").st_dev
for base in (home, pathlib.Path("/etc"), pathlib.Path("/usr"), pathlib.Path("/var/lib"), pathlib.Path("/opt")):
    for folder, names, files in os.walk(base):
        names[:] = [n for n in names if os.lstat(os.path.join(folder, n)).st_dev == disk]
        for name in files + [n for n in names if os.path.islink(os.path.join(folder, n))]:
            p = os.path.join(folder, name)
            try:
                s = os.lstat(p)
                if s.st_dev != disk:
                    continue
                if stat.S_ISLNK(s.st_mode):
                    value = os.readlink(p)
                elif stat.S_ISREG(s.st_mode):
                    with open(p, "rb") as f:
                        value = hashlib.file_digest(f, "sha256").hexdigest()[:20]
                    read += s.st_size
                else:
                    continue
                out["files"][p] = [s.st_uid, s.st_gid, s.st_mode, s.st_mtime_ns, s.st_size, value]
            except OSError:
                out["unread"] += 1
out["read_gib"] = round(read / 2**30, 2)
out["read_s"] = round(time.monotonic() - t, 2)
print(json.dumps(out))
"""

WINDOWS = r"""
$ErrorActionPreference = 'Stop'
$clock = [Diagnostics.Stopwatch]::StartNew()
$out = [ordered]@{ tools = [ordered]@{}; files = [ordered]@{}; unread = 0 }
$out.up_s = [Math]::Round([Environment]::TickCount64 / 1000, 1)
$env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
foreach ($tool in 'git', 'gh', 'node', 'claude', 'uv') {
    $one = [Diagnostics.Stopwatch]::StartNew()
    $code = 127
    try { & $tool --version *> $null; $code = $LASTEXITCODE } catch { $code = 127 }
    $out.tools[$tool] = @($code, [Math]::Round($one.Elapsed.TotalSeconds, 2))
}
$out.tools_s = [Math]::Round($clock.Elapsed.TotalSeconds, 2)
if ($env:TRIAL_GPU -eq '1') {
    $until = [Diagnostics.Stopwatch]::StartNew()
    while ($until.Elapsed.TotalSeconds -lt 600) {
        $shell = Get-Process -Name explorer -ErrorAction SilentlyContinue
        $dcv = Get-Service -Name dcvserver -ErrorAction SilentlyContinue
        if ($shell -and $dcv -and $dcv.Status -eq 'Running') { break }
        Start-Sleep -Seconds 1
    }
    & "$env:SystemRoot\System32\nvidia-smi.exe" *> $null
    $out.gpu = [ordered]@{ driver = $LASTEXITCODE; desktop = [bool]$shell; viewer = [bool]($dcv -and $dcv.Status -eq 'Running'); up_s = [Math]::Round([Environment]::TickCount64 / 1000, 1) }
}
$drive = [IO.DriveInfo]::new('C')
$out.used_gib = [Math]::Round(($drive.TotalSize - $drive.TotalFreeSpace) / 1GB, 2)
$read = [long]0
$one = [Diagnostics.Stopwatch]::StartNew()
$walk = [IO.EnumerationOptions]::new()
$walk.RecurseSubdirectories = $true
$walk.IgnoreInaccessible = $true
$walk.AttributesToSkip = [IO.FileAttributes]::ReparsePoint
$sha = [Security.Cryptography.SHA256]::Create()
foreach ($base in 'C:\Users\agent', 'C:\ProgramData\ssh', 'C:\ProgramData\agentspace', 'C:\Program Files', 'C:\Windows\System32\config') {
    if (-not [IO.Directory]::Exists($base)) { continue }
    foreach ($path in [IO.Directory]::EnumerateFiles($base, '*', $walk)) {
        try {
            $info = [IO.FileInfo]::new($path)
            $stream = [IO.File]::Open($path, 'Open', 'Read', 'ReadWrite, Delete')
            try { $hash = [Convert]::ToHexString($sha.ComputeHash($stream)).Substring(0, 20) } finally { $stream.Dispose() }
            $read += $info.Length
            $out.files[$path] = @([int]$info.Attributes, $info.LastWriteTimeUtc.Ticks, $info.Length, $hash)
        } catch { $out.unread++ }
    }
}
$out.read_gib = [Math]::Round($read / 1GB, 2)
$out.read_s = [Math]::Round($one.Elapsed.TotalSeconds, 2)
[Console]::WriteLine((ConvertTo-Json -Depth 5 -Compress -InputObject $out))
"""


def require(ok: bool) -> None:
    """Fail with no identifier in the words."""
    if not ok:
        raise RuntimeError("Unexpected inventory or result")


def without_ids(text: str) -> str:
    """AWS's words with each ID, account and address left out."""
    text = re.sub(r"\b(i|vol|snap|sg|subnet|vpc|eni|ami)-[0-9a-f]{8,17}\b", r"<\1>", text)
    return re.sub(r"\b\d{12}\b|\b\d{1,3}(\.\d{1,3}){3}\b|arn:\S+", "<left out>", text).strip()


def tags(row: dict[str, Any]) -> dict[str, str]:
    return {v["Key"]: v["Value"] for v in row.get("Tags", [])}


class Host:
    def __init__(self, arm: str, out: Path):
        self.arm = arm
        self.out = out
        self.name = f"0754-boot-{arm}"
        self.stack = f"{STACKS[SYSTEMS[arm]]}{PROJECT}--{self.name}"
        self.alias = f"{PROJECT}-{self.name}.{PROJECT}.project.agentspace"
        self.win = SYSTEMS[arm] == "windows/amd64"
        self.stage = "find"
        self.id = ""
        self.began = time.monotonic()

    def say(self, line: str) -> None:
        text = f"{self.arm} +{time.monotonic() - self.began:.0f}s {line}"
        print(text, flush=True)
        with (self.out / "log.txt").open("a", encoding="utf-8") as log:
            print(text, file=log)

    def aws(self, verb: str, *args: str) -> Any:
        self.stage = verb
        words = ["aws", "ec2", verb, *args, "--region", "us-east-2", "--no-cli-pager", "--output", "json"]
        done = subprocess.run(words, capture_output=True, text=True, timeout=120, check=False)
        if done.returncode:
            raise RuntimeError(without_ids(done.stderr))
        return json.loads(done.stdout or "{}")

    def machine(self) -> dict[str, Any]:
        """The machine, by its stack's own tag alone."""
        reply = self.aws(
            "describe-instances",
            "--filters",
            f"Name=tag:aws:cloudformation:stack-name,Values={self.stack}",
            "Name=instance-state-name,Values=running,pending,stopping,stopped",
        )
        (row,) = [i for r in reply["Reservations"] for i in r["Instances"]]
        require(tags(row)["aws:cloudformation:stack-name"] == self.stack)
        require(not self.id or row["InstanceId"] == self.id)
        self.id = row["InstanceId"]
        return row

    def boot_volume(self) -> dict[str, Any] | None:
        row = self.machine()
        found = [m for m in row["BlockDeviceMappings"] if m["DeviceName"] == row["RootDeviceName"]]
        return found[0]["Ebs"] if found else None

    def wait(self, read: Callable[[], str], wanted: str, seconds: int = 3600) -> None:
        until = time.monotonic() + seconds
        while read() != wanted:
            require(time.monotonic() < until)
            time.sleep(3)

    def stop(self) -> None:
        began = time.monotonic()
        self.aws("stop-instances", "--instance-ids", self.id)
        self.wait(lambda: self.machine()["State"]["Name"], "stopped")
        self.say(f"Stopped in {time.monotonic() - began:.0f}s")

    def ssh(self, command: str, data: str, seconds: int) -> subprocess.CompletedProcess[str]:
        options = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=240", "-o", "ClearAllForwardings=yes"]
        return subprocess.run(
            ["ssh", *options, "--", self.alias, command],
            input=data,
            capture_output=True,
            encoding="utf-8",
            timeout=seconds,
            check=False,
        )

    def start(self, what: str, since: float | None = None) -> dict[str, Any]:
        """Start the machine, and time ssh, the tools and the files. The alias checks the host's own key."""
        asked = time.monotonic()
        self.aws("start-instances", "--instance-ids", self.id)
        self.stage = "ssh after " + what
        while True:
            done = self.ssh("echo Up", "", 300)
            if done.returncode == 0 and "Up" in done.stdout:
                break
            require(time.monotonic() - asked < 1500)
            time.sleep(1)
        up = time.monotonic()
        command = "agentspace-touch -- python3 -"
        script = LINUX
        if self.win:
            gpu = "$env:TRIAL_GPU='1'; " if self.arm == "gpu" else ""
            wrapper = gpu + "& ([scriptblock]::Create([Console]::In.ReadToEnd()))"
            command = (
                "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -EncodedCommand "
                + base64.b64encode(wrapper.encode("utf-16-le")).decode()
            )
            script = WINDOWS
        self.stage = "files after " + what
        done = self.ssh(command, script, 5400)
        if done.returncode:
            raise RuntimeError("The host's part failed: " + without_ids(done.stderr)[-400:])
        seen: dict[str, Any] = json.loads(done.stdout.strip().splitlines()[-1])
        (self.out / f"{self.arm}-{what}.json").write_text(json.dumps(seen), encoding="utf-8")
        whole = f", {up - since:.0f}s from the request for the disk" if since else ""
        slow = ", ".join(f"{k} {v[1]}" + ("" if v[0] == 0 else f" (exit {v[0]})") for k, v in seen["tools"].items())
        gpu = f"; GPU {json.dumps(seen['gpu'])}" if "gpu" in seen else ""
        self.say(
            f"{what}: ssh in {up - asked:.0f}s{whole}; tools {seen['tools_s']}s ({slow}){gpu}; "
            f"{seen['read_gib']} GiB in {len(seen['files'])} files read in {seen['read_s']}s, {seen['unread']} unread; "
            f"{seen['used_gib']} GiB used"
        )
        return seen

    def marked(self, kind: str, role: str) -> str:
        pairs = {"Name": f"trial {self.name} {role}", MARK: self.name, "trial-role": role}
        return json.dumps([{"ResourceType": kind, "Tags": [{"Key": k, "Value": v} for k, v in pairs.items()]}])

    def snapshot(self, volume: str, role: str) -> str:
        began = time.monotonic()
        made = self.aws("create-snapshot", "--volume-id", volume, "--tag-specifications", self.marked("snapshot", role))
        return self.complete(made["SnapshotId"], role, began)

    def complete(self, snapshot: str, role: str, began: float) -> str:
        row: dict[str, Any] = {}

        def state() -> str:
            (row_now,) = self.aws("describe-snapshots", "--owner-ids", "self", "--snapshot-ids", snapshot)["Snapshots"]
            require(row_now["State"] in ("pending", "completed"))
            row.update(row_now)
            return row_now["State"]

        self.wait(state, "completed", 7200)
        gib = int(row["FullSnapshotSizeInBytes"]) / 2**30
        self.say(f"Snapshot {role}: {time.monotonic() - began:.0f}s, {gib:.2f} GiB of a disk of {row['VolumeSize']}")
        return snapshot

    def detach_boot(self) -> str:
        """Take the boot disk off the stopped machine. It is not deleted."""
        row = self.machine()
        require(row["State"]["Name"] == "stopped")
        boot = self.boot_volume()
        require(boot is not None)
        volume: str = boot["VolumeId"] if boot else ""
        self.aws("create-tags", "--resources", volume, "--tags", f"Key={MARK},Value={self.name}")
        self.aws("detach-volume", "--volume-id", volume, "--instance-id", self.id)
        self.wait(lambda: self.volume(volume)["State"], "available", 600)
        return volume

    def volume(self, volume: str) -> dict[str, Any]:
        (row,) = self.aws("describe-volumes", "--volume-ids", volume)["Volumes"]
        return row

    def bring(self, snapshot: str, role: str, zone: str, rate: int) -> float:
        """A boot disk from the snapshot, on the stopped machine. Gives the time at which it was asked."""
        began = time.monotonic()
        extra = ["--volume-initialization-rate", str(rate)] if rate else []
        gp3 = ["--volume-type", "gp3", "--iops", "3000", "--throughput", "125"]
        made = self.aws(
            "create-volume",
            *gp3,
            "--snapshot-id",
            snapshot,
            "--availability-zone",
            zone,
            "--tag-specifications",
            self.marked("volume", role),
            *extra,
        )
        volume = made["VolumeId"]
        self.wait(lambda: self.volume(volume)["State"], "available", 600)
        device = self.machine()["RootDeviceName"]
        self.aws("attach-volume", "--volume-id", volume, "--instance-id", self.id, "--device", device)
        self.wait(lambda: (self.boot_volume() or {}).get("Status", "none"), "attached", 600)
        boot = self.boot_volume() or {}
        require(boot["VolumeId"] == volume)
        self.say(
            f"Boot disk {role} on {device} in {time.monotonic() - began:.0f}s; encrypted {made['Encrypted']}; "
            f"DeleteOnTermination by itself {boot['DeleteOnTermination']}"
        )
        change = json.dumps([{"DeviceName": device, "Ebs": {"DeleteOnTermination": True}}])
        self.aws("modify-instance-attribute", "--instance-id", self.id, "--block-device-mappings", change)
        self.say(f"DeleteOnTermination after it was set {(self.boot_volume() or {}).get('DeleteOnTermination')}")
        return began

    def changed(self, before: dict[str, Any], after: dict[str, Any]) -> set[str]:
        a, b = before["files"], after["files"]
        return {p for p in a.keys() | b.keys() if a.get(p) != b.get(p)}

    def compare(self, what: str, control: set[str], before: dict[str, Any], after: dict[str, Any]) -> None:
        found = self.changed(before, after)
        odd = sorted(found - control)
        gone = sorted(before["files"].keys() - after["files"].keys())
        (self.out / f"{self.arm}-{what}-changed.json").write_text(
            json.dumps({"odd": odd, "gone": gone, "changed": sorted(found)}, indent=1), encoding="utf-8"
        )
        self.say(
            f"Files over {what}: {len(found)} changed, {len(control)} over the plain restart, "
            f"{len(odd)} of them not among those, {len(gone)} gone"
        )

    def run(self) -> None:
        row = self.machine()
        require(row["State"]["Name"] == "running")
        zone = row["Placement"]["AvailabilityZone"]
        boot = self.boot_volume()
        require(boot is not None and boot["DeleteOnTermination"])
        original = boot["VolumeId"] if boot else ""
        self.say(f"Machine {row['InstanceType']}, boot tags {sorted(tags(self.volume(original)))}")
        # A snapshot of the running machine, so that the later ones hold only what changed.
        began = time.monotonic()
        first = self.aws(
            "create-snapshot", "--volume-id", original, "--tag-specifications", self.marked("snapshot", "first")
        )["SnapshotId"]
        self.stop()
        plain0 = self.start("plain-1")
        self.stop()
        plain1 = self.start("plain-2")
        control = self.changed(plain0, plain1)
        self.complete(first, "first", began)
        self.stop()
        second = self.snapshot(original, "second")
        require(self.detach_boot() == original)
        try:
            self.aws("start-instances", "--instance-ids", self.id)
            self.say("A start with no boot disk was taken")
            time.sleep(20)
            self.wait(lambda: self.machine()["State"]["Name"], "stopped", 900)
        except RuntimeError as refused:
            self.say(f"A start with no boot disk was refused: {refused}")
        asked = self.bring(second, "lazy", zone, 0)
        lazy = self.start("lazy", asked)
        self.compare("lazy", control, plain1, lazy)
        self.stop()
        from_lazy = (self.boot_volume() or {})["VolumeId"]
        third = self.snapshot(from_lazy, "third")
        require(self.detach_boot() == from_lazy)
        asked = self.bring(third, "fast", zone, 300)
        fast = self.start("fast", asked)
        self.compare("fast", control, lazy, fast)
        self.stop()
        self.start("plain-3")
        self.say("DONE")

    def look(self) -> None:
        """After the product's own change of type: the same boot disk, and its files."""
        row = self.machine()
        boot = self.boot_volume() or {}
        role = tags(self.volume(boot["VolumeId"])).get("trial-role", "the original")
        self.say(
            f"Machine {row['InstanceType']} {row['State']['Name']}, boot disk {role}, {boot['DeleteOnTermination']}"
        )
        done = self.ssh("echo Up", "", 300)
        self.say(f"Ssh exit {done.returncode}")
        require(done.returncode == 0)

    def bare(self) -> None:
        """The machine with no boot disk: whether its launch time moves over a start, and then its retire."""
        if self.machine()["State"]["Name"] == "running":
            self.stop()
        self.detach_boot()
        before = self.machine()["LaunchTime"]
        try:
            self.aws("start-instances", "--instance-ids", self.id)
            self.say("The start was taken")
            time.sleep(20)
            self.wait(lambda: self.machine()["State"]["Name"], "stopped", 900)
        except RuntimeError as refused:
            self.say(f"The start was refused: {refused}")
        row = self.machine()
        moved = row["LaunchTime"] != before
        self.say(
            f"Launch time moved: {moved}. State {row['State']['Name']}, its reason: {without_ids(row['StateTransitionReason'])}"
        )

    def clean_up(self) -> None:
        """After the retire. Only what carries this trial's mark, and only once the machine is gone."""
        reply = self.aws(
            "describe-instances",
            "--filters",
            f"Name=tag:aws:cloudformation:stack-name,Values={self.stack}",
            "Name=instance-state-name,Values=running,pending,stopping,stopped",
        )
        require(not reply["Reservations"])
        mine = f"Name=tag:{MARK},Values={self.name}"
        disks = self.aws("describe-volumes", "--filters", mine)["Volumes"]
        copies = self.aws("describe-snapshots", "--owner-ids", "self", "--filters", mine)["Snapshots"]
        self.say(f"Left by the retire: disks {sorted(tags(d).get('trial-role', 'the original') for d in disks)}")
        for disk in disks:
            require(tags(disk)[MARK] == self.name and not disk["Attachments"] and disk["State"] == "available")
            self.aws("delete-volume", "--volume-id", disk["VolumeId"])
        for copy in copies:
            require(tags(copy)[MARK] == self.name)
            self.aws("delete-snapshot", "--snapshot-id", copy["SnapshotId"])
        self.say(f"Deleted {len(disks)} disks and {len(copies)} snapshots")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("what", choices=("run", "look", "bare", "clean-up"))
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--hosts", nargs="+", choices=tuple(SYSTEMS), default=tuple(SYSTEMS))
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=args.what != "run")

    def one(arm: str) -> bool:
        host = Host(arm, args.out)
        try:
            {"run": host.run, "look": host.look, "bare": host.bare, "clean-up": host.clean_up}[args.what]()
        except Exception as error:  # noqa: BLE001  # One host's fault MUST NOT end the others' part.
            host.say(f"FAILED at {host.stage}: {type(error).__name__} {without_ids(str(error))[:500]}")
            return False
        return True

    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        return int(not all(list(pool.map(one, args.hosts))))


if __name__ == "__main__":
    sys.exit(main())
