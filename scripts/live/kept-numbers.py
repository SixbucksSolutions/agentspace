# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Keeper's eight stopped-disk trials for #0746 (D265 H12).

RFC 2119 keywords apply. The keeper MUST reserve these eight leases exclusively.
The original volumes stay detached for comparison until cleanup. No formatter
runs, and no command deletes a volume or snapshot. Keep stdout for the record.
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

ARMS = tuple(os + n for os in "lw" for n in "1234")
LINUX = r"""
import hashlib, json, os, pathlib, stat, struct, subprocess, sys, time
mode, serial = sys.argv[1:]
root = pathlib.Path("/data/kept-files")
def need(ok):
    if not ok:
        raise RuntimeError("Refused")
def run(*args):
    return subprocess.check_output(args, stderr=subprocess.DEVNULL, text=True).strip()
(dev,) = [p.parent.parent.name for p in pathlib.Path('/sys/block').glob('nvme*/device/serial')
          if p.read_text().strip() == serial]
path = '/dev/' + dev
need(run('lsblk', '-ndo', 'SIZE', '-b', path) == str(64<<30))
need(run('lsblk', '-ndo', 'FSTYPE', path) == 'ext4')
if mode == 'Mount' and not root.is_mount():
    need(root.is_dir() and not root.is_symlink() and not any(root.iterdir()))
    run('sudo','-n','mount','-t','ext4','-o','noatime',path,str(root))
need(root.is_mount() and run('findmnt','-nr','-o','SOURCE','--target',str(root))==path)
if mode == 'Mount':
    print('Mounted')
    sys.exit()
folder = root / 'trial'
saved = pathlib.Path.home() / 'trial-0746.json'
known={}
if mode == 'Fill':
    need(not saved.exists() and not (set(os.listdir(root))-{'lost+found'}))
    folder.mkdir()
    os.chdir(folder)
    run('/usr/bin/git','init','-q')
    f = pathlib.Path('build me.py')
    for n in range(2):
        f.write_text('print('+str(n)+')\n')
        run('/usr/bin/git','add','--',str(f))
        run('/usr/bin/git','-c','user.name=Trial','-c','user.email=trial'+chr(64)+'example.invalid','commit','-qm','Build')
    run('python3','-m','compileall','-q',str(f))
    os.link(f,'hard link')
    os.symlink(f,'soft link')
    odd = pathlib.Path(*(['x'*80]*4)) / 'odd [å]\nname'
    odd.parent.mkdir(parents=True)
    odd.write_bytes(os.urandom(4097))
    acl = struct.pack('<I',2)+b''.join(struct.pack('<HHI',tag,perm,uid)
        for tag,perm,uid in [(1,6,-1),(2,4,os.getuid()),(4,0,-1),(16,4,-1),(32,0,-1)]
        for uid in [uid & 0xffffffff])
    os.setxattr(odd,'system.posix_acl_access',acl)
    need(os.getxattr(odd,'system.posix_acl_access')==acl)
    for i in range(30):
        digest=hashlib.sha256()
        with open('part'+str(i),'xb') as out:
            for _ in range(128):
                data=os.urandom(8<<20)
                out.write(data)
                digest.update(data)
            known[folder/out.name]=digest.hexdigest()
    os.sync()
if mode == 'Trim':
    need(folder.is_dir() and not folder.is_symlink() and saved.is_file())
    for i in range(20):
        f=folder/('part'+str(i))
        need(f.is_file() and not f.is_symlink() and f.stat().st_size==1<<30)
        f.unlink()
    os.sync()
    print('Trimmed',int(subprocess.call(['sudo','-n','fstrim',str(root)],
          stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)==0))
    sys.exit()
start=time.monotonic()
rows={}
def fail(e):
    raise e
for base, dirs, files in os.walk(root,onerror=fail):
    if base==str(root) and 'lost+found' in dirs:
        dirs.remove('lost+found')
    for name in dirs+files:
        f=pathlib.Path(base)/name
        s=f.lstat()
        attrs={x:os.getxattr(f,x,follow_symlinks=False).hex() for x in os.listxattr(f,follow_symlinks=False)}
        if f.is_symlink():
            value=os.readlink(f)
        elif f in known:
            value=known[f]
        elif f.is_dir():
            value=None
        else:
            need(stat.S_ISREG(s.st_mode))
            with f.open('rb') as stream:
                value=hashlib.file_digest(stream,'sha256').hexdigest()
        rows[str(f.relative_to(root))]=[s.st_uid,s.st_gid,s.st_mode,s.st_mtime_ns,s.st_ctime_ns,
            s.st_ino,s.st_nlink,attrs,value]
need(len(rows)>30)
if mode=='Fill':
    with saved.open('x') as out:
        json.dump(rows,out)
elif json.loads(saved.read_text())!=rows:
    print('Mismatch')
    sys.exit(2)
print('Verified',len(rows),round(time.monotonic()-start,3))
"""
WINDOWS = r"""
# Temporary guest probe for #0746. PowerShell 7 on the same throwaway Windows host for every step.
param([string]$Mode, [string]$Serial)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$WarningPreference = 'SilentlyContinue'
Set-StrictMode -Version Latest
$clock = [Diagnostics.Stopwatch]::StartNew()
$step = 'Inputs'
$root = 'D:\numbers-0746'
$manifest = 'C:\numbers-0746.json'
$repo = "$root\source"
$build = "$root\build"
$known = @{}

function Get-NumbersDisk {
    $found = @(Get-Disk | Where-Object { (([string]$_.SerialNumber -split '_', 2)[0]).Trim() -ieq $Serial })
    if ($found.Count -ne 1 -or $found[0].IsBoot -ne $false -or $found[0].IsSystem -ne $false -or $found[0].Size -ne 64GB) { throw 'Disk' }
    return $found[0]
}

function Test-NumbersDrive {
    $now = Get-NumbersDisk
    $part = @(Get-Partition -DriveLetter D)
    if ($now.Number -ne $number -or $now.IsOffline -or $now.IsReadOnly -or
        $part.Count -ne 1 -or $part[0].DiskNumber -ne $number -or $part[0].PartitionNumber -ne $partition.PartitionNumber -or
        (Get-Volume -DriveLetter D).FileSystem -ne 'NTFS') { throw 'Drive' }
}

function Invoke-NumbersGit {
    & 'C:\Program Files\Git\cmd\git.exe' -C $repo -c user.name=Fixture -c ('user.email=fixture' + [char]64 + 'example.invalid') -c commit.gpgsign=false @args *> $null
    if ($LASTEXITCODE -ne 0) { throw 'Git' }
}

function Get-NumbersManifest {
    $tree = [IO.DirectoryInfo]::new($root)
    $queue = [Collections.Generic.Queue[IO.FileSystemInfo]]::new()
    $queue.Enqueue($tree)
    $records = [Collections.Generic.List[string]]::new()
    $bytes = 0L
    $files = 0
    $longest = 0
    while ($queue.Count) {
        $entry = $queue.Dequeue()
        $name = $entry.FullName
        if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Reparse' }
        $acl = [IO.FileSystemAclExtensions]::GetAccessControl($entry)
        $sddl = $acl.GetSecurityDescriptorSddlForm([Security.AccessControl.AccessControlSections]'Owner,Group,Access')
        if ($sddl -notmatch 'O:.+G:.+D:') { throw 'ACL' }
        $hash = 'Directory'
        if ($entry -is [IO.DirectoryInfo]) {
            foreach ($child in $entry.EnumerateFileSystemInfos()) { $queue.Enqueue($child) }
        } else {
            $files++
            $bytes += $entry.Length
            $longest = [Math]::Max($longest, $name.Length)
            if ($known.ContainsKey($name)) {
                $hash = $known[$name]
            } else {
                $stream = [IO.FileStream]::new($name, 'Open', 'Read', 'Read', 1MB, 'SequentialScan')
                try { $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($stream)) }
                finally { $stream.Dispose() }
            }
        }
        $records.Add(($name, $hash, $sddl, $entry.CreationTimeUtc.Ticks, $entry.LastWriteTimeUtc.Ticks, [int]$entry.Attributes -join '|'))
    }
    $links = @(& 'C:\Windows\System32\fsutil.exe' hardlink list "$root\pair.txt" 2>$null)
    if ($LASTEXITCODE -ne 0 -or $links.Count -ne 2 -or $links -notcontains '\numbers-0746\pair.txt' -or $links -notcontains '\numbers-0746\twin.txt') { throw 'Links' }
    if ($bytes -lt 30GB -or $files -lt 35 -or $longest -lt 270) { throw 'Coverage' }
    $records.Sort([StringComparer]::Ordinal)
    return [ordered]@{Files=$files; Bytes=$bytes; Longest=$longest; Entries=$records}
}

try {
    if (-not $IsWindows -or $Mode -cnotin 'Fill','Compare','Trim','Mount' -or $Serial -notmatch '\Avol[0-9a-f]{17}\z') { throw 'Input' }
    $step = 'Disk'
    $disk = Get-NumbersDisk
    $number = $disk.Number
    $holders = @(Get-Partition | Where-Object { $_.DriveLetter -eq 'D' })
    if ($holders.Count -gt 1 -or ($holders.Count -eq 1 -and $holders[0].DiskNumber -ne $number) -or
        ($holders.Count -eq 0 -and [IO.Directory]::GetLogicalDrives() -contains 'D:\')) { throw 'Busy' }
    if ($disk.IsOffline) { $disk | Set-Disk -IsOffline $false | Out-Null }
    $disk = Get-NumbersDisk
    if ($disk.Number -ne $number -or $disk.IsOffline) { throw 'Offline' }
    if ($disk.IsReadOnly) { $disk | Set-Disk -IsReadOnly $false | Out-Null }
    $step = 'Partition'
    $parts = @(Get-Partition -DiskNumber $number | Where-Object { $_.Type -ne 'Reserved' })
    if ($parts.Count -ne 1 -or $parts[0].Size -lt 63GB) { throw 'Layout' }
    $partition = $parts[0]
    if ($partition.DriveLetter -ne 'D') {
        if ([IO.Directory]::GetLogicalDrives() -contains 'D:\' -or (Get-NumbersDisk).Number -ne $number) { throw 'Busy' }
        $partition | Set-Partition -NewDriveLetter D | Out-Null
    }
    Test-NumbersDrive
    [Console]::WriteLine("Mounted ms=$($clock.ElapsedMilliseconds)")
    if ($Mode -eq 'Mount') { return }
    if ($Mode -eq 'Fill') {
        $step = 'Fresh'
        if ([IO.Path]::Exists($manifest) -or [IO.Path]::Exists($root) -or (Get-Volume -DriveLetter D).SizeRemaining -lt 31GB) { throw 'Existing' }
        New-Item -Path $root -ItemType Directory | Out-Null
        [void][IO.Directory]::CreateDirectory($repo)
        [void][IO.Directory]::CreateDirectory($build)
        $step = 'Git'
        Invoke-NumbersGit init -q
        foreach ($i in 1..3) {
            [IO.File]::WriteAllText("$repo\Value.cs", "public class Value { public const int Version = $i; }")
            Invoke-NumbersGit add -- Value.cs
            Invoke-NumbersGit commit -qm "Build $i"
        }
        $step = 'Build'
        Add-Type -Path "$repo\Value.cs" -OutputAssembly "$build\Value.dll"
        $deep = $root + ('\project-component-0746' * 14)
        [void][IO.Directory]::CreateDirectory($deep)
        [IO.File]::WriteAllText("$deep\brackets [one] cafe #&.txt", 'Nested')
        $step = 'Links'
        [IO.File]::WriteAllText("$root\pair.txt", 'Two names')
        New-Item -ItemType HardLink -Path "$root\twin.txt" -Target "$root\pair.txt" | Out-Null
        $step = 'ACL'
        $pair = [IO.FileInfo]::new("$root\pair.txt")
        $acl = [IO.FileSystemAclExtensions]::GetAccessControl($pair)
        $acl.SetAccessRuleProtection($true, $true)
        $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new([Security.Principal.WindowsIdentity]::GetCurrent().User, 'FullControl', 'Allow'))
        [IO.FileSystemAclExtensions]::SetAccessControl($pair, $acl)
        $step = 'Payload'
        $buffer = [byte[]]::new(4MB)
        $random = [Random]::new(746)
        foreach ($i in 1..30) {
            $name = "$build\output-$i.bin"
            $sha = [Security.Cryptography.IncrementalHash]::CreateHash('SHA256')
            $out = [IO.File]::Open($name, 'CreateNew', 'Write', 'None')
            try {
                for ($j = 0; $j -lt 256; $j++) {
                    $random.NextBytes($buffer)
                    $out.Write($buffer, 0, $buffer.Length)
                    $sha.AppendData($buffer)
                }
                $out.Flush($true)
                $known[$name] = [Convert]::ToHexString($sha.GetHashAndReset())
            } finally { $out.Dispose(); $sha.Dispose() }
        }
    }
    if ($Mode -eq 'Trim') {
        $step = 'VerifyTrim'
        $baseline = [IO.File]::ReadAllText($manifest) | ConvertFrom-Json
        foreach ($folder in $root,$build) {
            if ([IO.File]::GetAttributes($folder) -band [IO.FileAttributes]::ReparsePoint) { throw 'Reparse' }
        }
        $targets = foreach ($i in 1..20) {
            $file = [IO.FileInfo]::new("$build\output-$i.bin")
            if ($file.Length -ne 1GB -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Size' }
            $prefix = $file.FullName + '|'
            $lines = @($baseline.Entries | Where-Object { $_.StartsWith($prefix, [StringComparison]::Ordinal) })
            if ($lines.Count -ne 1 -or ($lines[0] -split '\|')[3] -cne [string]$file.CreationTimeUtc.Ticks -or
                ($lines[0] -split '\|')[4] -cne [string]$file.LastWriteTimeUtc.Ticks) { throw 'WrongFixture' }
            $file
        }
        if ($targets.Count -ne 20) { throw 'Count' }
        Test-NumbersDrive
        $step = 'Delete'
        foreach ($file in $targets) { $file.Delete() }
        foreach ($file in $targets) { if ([IO.File]::Exists($file.FullName)) { throw 'Remains' } }
        $trim = 'Accepted'
        try { Optimize-Volume -DriveLetter D -ReTrim -ErrorAction Stop | Out-Null }
        catch { $trim = 'Failed' }
        [Console]::WriteLine("Deleted bytes=$(20GB) retrim=$trim total_ms=$($clock.ElapsedMilliseconds)")
    } else {
        $step = 'Manifest'
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $result = Get-NumbersManifest
        $timer.Stop()
        $json = ConvertTo-Json -Depth 5 -Compress -InputObject $result
        $step = 'Baseline'
        if ($Mode -eq 'Fill') {
            $writer = [IO.File]::Open($manifest, 'CreateNew', 'Write', 'None')
            try { $writer.Write([Text.Encoding]::UTF8.GetBytes($json)); $writer.Flush($true) }
            finally { $writer.Dispose() }
        } elseif (-not [string]::Equals($json, [IO.File]::ReadAllText($manifest), [StringComparison]::Ordinal)) {
            [Console]::WriteLine('Mismatch'); exit 2
        }
        [Console]::WriteLine("$Mode files=$($result.Files) bytes=$($result.Bytes) longest=$($result.Longest) scan_ms=$($timer.ElapsedMilliseconds) total_ms=$($clock.ElapsedMilliseconds)")
    }
} catch {
    [Console]::Error.WriteLine("Failed step=$step line=$($_.InvocationInfo.ScriptLineNumber) ms=$($clock.ElapsedMilliseconds)")
    exit 1
}

"""


def require(ok: bool) -> None:
    """Do not put an identifier or a subprocess error in a diagnostic."""
    if not ok:
        raise RuntimeError("Unexpected inventory or result")


def tags(row: dict[str, Any]) -> dict[str, str]:
    """Reject ambiguous tags even on a matching resource."""
    result = {v["Key"]: v["Value"] for v in row["Tags"]}
    require(len(result) == len(row["Tags"]))
    return result


class Trial:
    def __init__(self, arm: str, dry: bool, log: Path | None):
        require(arm in ARMS)
        self.arm = arm
        self.dry = dry
        self.log = log
        self.project = "v0614-num-" + arm
        self.host = "0746-num-" + arm
        self.win = arm.startswith("w")
        self.platform = "windows/amd64" if self.win else "linux/arm64"
        self.stack = (
            ("agentspace-windows-amd64-host-" if self.win else "agentspace-host-") + self.project + "--" + self.host
        )
        self.labels = {
            "agentspace-project": self.project,
            "agentspace-platform": self.platform,
            "agentspace-host": self.host,
        }
        self.stage = "Setup"
        self.machine = ""
        self.started = time.monotonic()

    def say(self, line: str) -> None:
        text = f"Trial {self.arm} +{time.monotonic() - self.started:.1f}s {line}"
        print(text, flush=True)
        if self.log:
            with self.log.open("a", encoding="utf-8") as out:
                print(text, file=out)

    def aws(self, verb: str, *args: str) -> Any:
        self.stage = verb
        words = ["aws", "ec2", verb, *args, "--region", "us-east-2", "--no-cli-pager", "--output", "json"]
        if self.dry:
            self.say("Call " + " ".join(words))
            return None
        result = subprocess.run(words, capture_output=True, timeout=100, check=True)
        return json.loads(result.stdout or b"{}")

    def instance(self) -> str:
        reply = self.aws(
            "describe-instances",
            "--filters",
            "Name=tag:project,Values=" + self.stack,
            "Name=instance-state-name,Values=running,pending,stopping,stopped",
        )
        if self.dry:
            self.machine = "<machine>"
            return "running"
        (row,) = [i for r in reply["Reservations"] for i in r["Instances"]]
        require(tags(row)["project"] == self.stack and tags(row)["aws:cloudformation:stack-name"] == self.stack)
        require(not self.machine or row["InstanceId"] == self.machine)
        self.machine = row["InstanceId"]
        self.root = row["RootDeviceName"]
        self.zone = row["Placement"]["AvailabilityZone"]
        return row["State"]["Name"]

    def wait(self, read: Callable[[], str], expected: str) -> None:
        until = time.monotonic() + 2400
        while read() != expected and not self.dry:
            require(time.monotonic() < until)
            time.sleep(4)

    def power(self, start: bool) -> None:
        require(self.instance() == ("stopped" if start else "running") or self.dry)
        self.aws("start-instances" if start else "stop-instances", "--instance-ids", self.machine)
        self.wait(self.instance, "running" if start else "stopped")

    def source(self) -> str:
        filters = [f"Name=tag:{k},Values={v}" for k, v in self.labels.items()]
        result = self.aws("describe-volumes", "--filters", *filters)
        if self.dry:
            self.zone = "<zone>"
            self.device = "<data-device>"
            return "<source>"
        (row,) = result["Volumes"]
        t = tags(row)
        require(self.labels.items() <= t.items() and row["Size"] == 64)
        require(t["agentspace-letter" if self.win else "agentspace-name"] == ("D" if self.win else "kept-files"))
        (a,) = row["Attachments"]
        require(
            a["InstanceId"] == self.machine
            and a["Device"] != self.root
            and a["State"] == "attached"
            and not a["DeleteOnTermination"]
        )
        self.device = a["Device"]
        return row["VolumeId"]

    def guest(self, mode: str, volume: str) -> None:
        self.stage = mode
        if self.dry:
            self.say(f"Call ssh <verified host> {mode} {volume}")
            return
        require(re.fullmatch(r"vol-[0-9a-f]{17}", volume) is not None)
        serial = volume.replace("-", "")
        alias = f"{self.project}-{self.host}.{self.project}.project.agentspace"
        command = f"agentspace-touch -- python3 - {mode} {serial}"
        data = LINUX
        if self.win:
            wrapper = f"& ([scriptblock]::Create([Console]::In.ReadToEnd())) -Mode {mode} -Serial {serial}"
            command = (
                "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -EncodedCommand "
                + base64.b64encode(wrapper.encode("utf-16-le")).decode()
            )
            data = WINDOWS
        result = subprocess.run(
            [
                "ssh",
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=20",
                "-o",
                "ClearAllForwardings=yes",
                "--",
                alias,
                command,
            ],
            input=data.encode(),
            capture_output=True,
            timeout=2400,
            check=False,
        )
        value = result.stdout.decode().strip()
        if self.win:
            err = re.search(rb"Failed step=[A-Za-z]+ line=[0-9]+ ms=[0-9]+", result.stderr)
            if err:
                self.say(err[0].decode())
            value = value.splitlines()[-1] if value else ""
            if value.startswith(mode + " files="):
                require(
                    re.fullmatch(mode + r" files=\d+ bytes=\d+ longest=\d+ scan_ms=\d+ total_ms=\d+", value) is not None
                )
                require(result.returncode == 0)
                self.say(value)
                return
            if mode == "Mount" and re.fullmatch(r"Mounted ms=\d+", value):
                value = "Mounted"
            if mode == "Trim" and re.fullmatch(
                r"Deleted bytes=21474836480 retrim=(?:Accepted|Failed) total_ms=\d+", value
            ):
                value = "Trimmed " + str(int("Accepted" in value))
        if not self.win and result.returncode:
            for line in re.findall(rb'File "<stdin>", line ([0-9]+)', result.stderr):
                self.say("Guest failure at line " + line.decode())
        if value == "Mismatch" or (result.returncode == 2 and mode == "Compare"):
            self.say("Q1 MISMATCH or guest exit 2. Hold for review.")
        require(
            result.returncode == 0
            and re.fullmatch(
                {"Mount": "Mounted", "Trim": "Trimmed [01]"}.get(mode, r"Verified [1-9][0-9]* [0-9.]+"), value
            )
            is not None
        )
        self.say(mode + " " + value)

    def spec(self, kind: str, role: str) -> str:
        return json.dumps(
            [{"ResourceType": kind, "Tags": [{"Key": k, "Value": v} for k, v in self.mark(role).items()]}]
        )

    def mark(self, role: str) -> dict[str, str]:
        return {"project": self.project, "trial-host": self.host, "trial-role": role}

    def snapshot(self, source: str, role: str) -> str:
        require(self.instance() == "stopped" or self.dry)
        start = time.monotonic()
        result = self.aws("create-snapshot", "--volume-id", source, "--tag-specifications", self.spec("snapshot", role))
        snap = "<snapshot>" if self.dry else result["SnapshotId"]

        def state() -> str:
            reply = self.aws("describe-snapshots", "--owner-ids", "self", "--snapshot-ids", snap)
            if self.dry:
                return "completed"
            (s,) = reply["Snapshots"]
            require(
                s["SnapshotId"] == snap
                and s["VolumeId"] == source
                and s["VolumeSize"] == 64
                and self.mark(role).items() <= tags(s).items()
            )
            require(s["State"] in ("pending", "completed"))
            if s["State"] == "completed":
                self.say(
                    f"Snapshot {role} {time.monotonic() - start:.1f}s full bytes {int(s['FullSnapshotSizeInBytes'])}"
                )
            return s["State"]

        self.wait(state, "completed")
        return snap

    def measure(self) -> None:
        require(self.instance() == "running")
        original = self.source()
        self.guest("Fill", original)
        self.power(False)
        snap = self.snapshot(original, "full")
        require(self.source() == original)
        self.aws("detach-volume", "--volume-id", original, "--instance-id", self.machine, "--device", self.device)
        self.aws("wait", "volume-available", "--volume-ids", original)
        started = time.monotonic()
        extra = ["--volume-initialization-rate", "300"] if self.arm[-1] in "24" else []
        result = self.aws(
            "create-volume",
            "--volume-type",
            "gp3",
            "--iops",
            "3000",
            "--throughput",
            "125",
            "--snapshot-id",
            snap,
            "--availability-zone",
            self.zone,
            "--tag-specifications",
            self.spec("volume", "return"),
            *extra,
        )
        restored = "<restored>" if self.dry else result["VolumeId"]

        def available() -> str:
            result = self.aws("describe-volumes", "--volume-ids", restored)
            if self.dry:
                return "available"
            (v,) = result["Volumes"]
            require(
                v["VolumeId"] == restored
                and v["Size"] == 64
                and v["SnapshotId"] == snap
                and self.mark("return").items() <= tags(v).items()
            )
            return v["State"]

        self.wait(available, "available")
        require(self.instance() == "stopped" or self.dry)
        self.aws("attach-volume", "--volume-id", restored, "--instance-id", self.machine, "--device", self.device)
        self.aws("wait", "volume-in-use", "--volume-ids", restored)
        self.say(f"Restore before boot {time.monotonic() - started:.1f}s")
        self.power(True)
        for attempt in range(10):
            try:
                self.guest("Mount", restored)
                break
            except RuntimeError:
                if attempt == 9:
                    raise
                time.sleep(5)
        self.say(f"Mounted from restore request {time.monotonic() - started:.1f}s")
        self.guest("Compare", restored)
        self.say("Q1 verified" if not self.dry else "Plan only")


def main() -> int:
    """Only an explicit live invocation may contact a host."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--arms", nargs="+", choices=ARMS, default=ARMS)
    args = parser.parse_args()
    require(len(set(args.arms)) == len(args.arms))
    if not args.dry_run:
        if args.out is None or sys.platform != "win32":
            parser.error("Live runs need Windows and a new --out file")
        args.out.touch(exist_ok=False)

    def run(arm: str) -> bool:
        trial = Trial(arm, args.dry_run, None if args.dry_run else args.out)
        try:
            trial.measure()
        except Exception as exc:  # noqa: BLE001  # Raw subprocess exceptions include identifiers.
            trial.say(f"Failed {trial.stage} {type(exc).__name__}")
            return False
        return True

    with concurrent.futures.ThreadPoolExecutor(max_workers=8 if not args.dry_run else 1) as pool:
        return int(not all(list(pool.map(run, args.arms))))


if __name__ == "__main__":
    sys.exit(main())
