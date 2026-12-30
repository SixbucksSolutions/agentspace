# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Guest checks for #0714, on the new-host relay's throwaway machines alone (D258 L4).

Each script returns one proof. No error from a guest program, disk identifier or path goes back.
The caller chooses a fresh nonce for each machine and checks it at every step.
"""

import re

# These machines are xl (950 GB, or 600 GB with a GPU) and gpu2 is 2xl (two of 450 GB).
# Check the devices within 1% of the advertised decimal GB and allow 5% for filesystem and pool overhead.
_LINUX = r"""
import errno
import hashlib
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time

nonce = "@NONCE@"
scratch = Path("/data/fast-scratch")
data = Path("/data/scratch-proof")
value = "ok"

def require(condition):
    if not condition:
        raise SystemExit(1)

def root(*args):
    return subprocess.run(["/usr/bin/sudo", "-n", *args], capture_output=True, check=True).stdout

def stores():
    found = []
    ebs = 0
    for disk in Path("/sys/block").iterdir():
        if re.fullmatch(r"nvme[0-9]+n[0-9]+", disk.name):
            model = (disk / "device/model").read_text().strip()
            serial = (disk / "device/serial").read_text().strip()
            if model == "Amazon EC2 NVMe Instance Storage" and re.fullmatch("AWS[0-9a-fA-F]{17}", serial):
                found.append(disk)
            else:
                require(model == "Amazon Elastic Block Store" and re.fullmatch("vol[0-9a-fA-F]{17}", serial))
                ebs += 1
    require(ebs > 0)
    return found

def mounted(place):
    require(place.resolve(strict=True) == place)
    number = place.stat().st_dev
    device = f"{os.major(number)}:{os.minor(number)}"
    mounts = [line.split() for line in Path("/proc/self/mountinfo").read_text().splitlines()]
    only, = [row for row in mounts if row[4] == str(place)]
    require(only[2] == device and only[3] == "/")
    return Path("/sys/dev/block", device).resolve(strict=True)

def present():
    disk, = stores()
    require(mounted(scratch) == disk.resolve(strict=True))
    size = int((disk / "size").read_text()) * 512
    require(abs(size - 950_000_000_000) <= 9_500_000_000)
    fs = os.statvfs(scratch)
    require(0.95 * size <= fs.f_blocks * fs.f_frsize <= size)
    device = "/dev/" + disk.name
    require(os.stat(device).st_rdev == scratch.stat().st_dev)
    require(root("/usr/sbin/blkid", "-p", "-s", "LABEL", "-o", "value", device).strip() == b"fast-scratch")
    with tempfile.TemporaryFile(dir=scratch) as probe:
        require(probe.write(nonce.encode()) == len(nonce))
        probe.flush()
        os.fsync(probe.fileno())
    return device

def closed():
    require(os.geteuid() == 0 and scratch.resolve(strict=True) == scratch)
    require(not scratch.is_mount() and not any(scratch.iterdir()))
    try:
        with (scratch / nonce).open("xb"):
            raise SystemExit(1)
    except OSError as e:
        require(e.errno in (errno.EPERM, errno.EACCES, errno.EROFS))
"""

_LINUX_DATA = r"""
durable = mounted(data)
require((durable / "device/model").read_text().strip() == "Amazon Elastic Block Store")
require(int((durable / "size").read_text()) * 512 == 32 * 2**30)
marker = data / nonce
sample = scratch / nonce
payload = nonce.encode() * 128
"""

_LINUX_SEED = r"""
with marker.open("xb") as f:
    require(f.write(payload) == len(payload))
    f.flush()
    os.fsync(f.fileno())
chunk = os.urandom(2**20)
start = time.monotonic()
with sample.open("xb") as f:
    for _ in range(512):
        require(f.write(chunk) == len(chunk))
    require(f.write(payload) == len(payload))
    f.flush()
    os.fsync(f.fileno())
value = f"{512 / (time.monotonic() - start):.3f}"
"""

_LINUX_KEPT = r"""
require(sample.stat().st_size == 512 * 2**20 + len(payload))
with sample.open("rb") as f:
    f.seek(-len(payload), os.SEEK_END)
    require(f.read() == payload)
"""

_LINUX_DIAGNOSTIC = r"""
# Map the observations to fixed flags here. No guest text or identifiers leave the machine.
models = root("/usr/bin/lsblk", "-dn", "-o", "MODEL").splitlines()
local = sum(line.strip() == b"Amazon EC2 NVMe Instance Storage" for line in models)
devices = stores()
labelled = False
if len(devices) == 1:
    seen = subprocess.run(["/usr/sbin/blkid", "-p", "-o", "export", "/dev/" + devices[0].name], capture_output=True)
    labelled = seen.returncode == 0 and b"LABEL=fast-scratch" in seen.stdout.splitlines()
mounts = Path("/proc/self/mountinfo").read_text().splitlines()
mounted_here = any(line.split()[4] == str(scratch) for line in mounts)
marked = Path("/var/lib/agentspace/fast-scratch").is_file()
lines = root("/usr/bin/journalctl", "-b", "-u", "agentspace-disks.service", "--no-pager", "-o", "cat")
flags = (local == 1, labelled, mounted_here, marked, bool(lines), b"in use by a program" in lines, b"failed" in lines.lower())
value = "".join(str(int(flag)) for flag in flags)
"""


_LINUX_HOLD = r"""
subprocess.run(["/usr/bin/umount", str(scratch)], check=True, capture_output=True)
closed()
# A transient helper holds only this throwaway instance store across two SSH connections.
# It exits on our datagram or after three minutes if the next connection never arrives.
holder = (
    "import os,socket,sys;"
    "fd=os.open(sys.argv[1],os.O_RDONLY|os.O_EXCL);"
    "s=socket.socket(socket.AF_UNIX,socket.SOCK_DGRAM);"
    "s.bind(chr(0)+sys.argv[2]);s.settimeout(180);s.recv(1)"
)
root("/usr/bin/systemd-run", "--quiet", "--collect", "/usr/bin/python3", "-I", "-c", holder, device, nonce)
"""

_LINUX_LOCK = r"""
import socket

def held():
    try:
        fd = os.open(device, os.O_RDONLY | os.O_EXCL)
    except OSError as error:
        require(error.errno == errno.EBUSY)
        return True
    os.close(fd)
    return False

def wait_for_lock(wanted):
    for _ in range(100):
        if held() == wanted:
            return
        time.sleep(0.1)
    raise SystemExit(1)
"""

_LINUX_BUSY = r"""
disk, = stores()
device = "/dev/" + disk.name
closed()
require(held())
setup = ["/usr/local/sbin/agentspace-disk", "scratch"]
with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as release:
    release.connect(chr(0) + nonce)
    try:
        refused = subprocess.run(setup, capture_output=True)
        require(refused.returncode == 1 and not refused.stdout)
        reason, = refused.stderr.splitlines()
        require(b"The instance disk is in use" in reason)
        closed()
        require(held())
    finally:
        release.send(b"x")
wait_for_lock(False)
subprocess.run(setup, check=True, capture_output=True)
require(present() == device)
"""


def _linux(stage: str) -> str:
    body = 'root("/usr/bin/test", "-f", "/var/lib/agentspace/fast-scratch")\n'
    if stage == "diagnostic":
        body = _LINUX_DIAGNOSTIC
    elif stage == "boot":
        body = r"""
boot = Path("/proc/sys/kernel/random/boot_id").read_bytes().strip()
require(re.fullmatch(rb"[0-9a-f-]{36}", boot))
value = hashlib.sha256(boot).hexdigest()
"""
    elif stage == "reboot":
        body = 'root("/usr/bin/systemd-run", "--quiet", "--on-active=10s", "/usr/bin/systemctl", "reboot")'
    elif stage == "plain":
        body = (
            'require(not stores() and not scratch.is_mount() and not Path("/var/lib/agentspace/fast-scratch").exists())'
        )
    elif stage == "busy":
        body += _LINUX_LOCK + _LINUX_BUSY
    elif stage == "absent":
        body += "require(not stores())\nclosed()"
    else:
        body += "device = present()\n"
        if stage == "hold":
            body += _LINUX_LOCK + _LINUX_HOLD + "wait_for_lock(True)"
        elif stage != "present":
            body += _LINUX_DATA
            if stage == "seed":
                body += _LINUX_SEED
            body += "require(hashlib.sha256(marker.read_bytes()).digest() == hashlib.sha256(payload).digest())\n"
            body += "require(not any(p.name == nonce for p in scratch.iterdir()))" if stage == "empty" else _LINUX_KEPT
    admin = "/usr/bin/sudo -n " if stage in {"absent", "busy", "hold", "plain", "diagnostic"} else ""
    return (
        f"exec {admin}/usr/bin/python3 -I - 2>/dev/null <<'PY'\n"
        + _LINUX
        + body
        + '\nprint("Proof @NONCE@ @STAGE@", value)\nPY\n'
    )


_WINDOWS = r"""
$global:ProgressPreference = 'SilentlyContinue'
$global:WarningPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$nonce = '@NONCE@'
$value = 'ok'
$mark = 'C:\ProgramData\agentspace\fast-scratch'
$serial = '^(?:[0-9A-F]{4}_){7}[0-9A-F]{4}\.$'

function Assert-ProofStore($disk, [long]$wanted) {
    if ($disk.Model.Trim() -cne 'Amazon EC2 NVMe' -or $disk.SerialNumber.Trim() -cnotmatch $serial -or
        $disk.FriendlyName.Trim() -cne 'NVMe Amazon EC2 NVMe' -or
        [Math]::Abs([long]$disk.Size - $wanted) -gt $wanted * 0.01) { throw 'Wrong instance store' }
}

function Get-ProofDisk($letter) {
    $disks = @(Get-Disk -Partition (Get-Partition -DriveLetter $letter))
    if ($disks.Count -ne 1 -or $disks[0].IsBoot -ne $false -or $disks[0].IsSystem -ne $false) {
        throw 'Unexpected backing disk'
    }
    return $disks[0]
}

function Write-ProofFile($path, [int]$blocks) {
    $payload = [Text.Encoding]::ASCII.GetBytes($nonce * 128)
    $chunk = [Security.Cryptography.RandomNumberGenerator]::GetBytes(1MB)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $file = [IO.File]::Open($path, 'CreateNew', 'Write', 'None')
    try {
        for ($i = 0; $i -lt $blocks; $i++) { $file.Write($chunk, 0, $chunk.Length) }
        $file.Write($payload, 0, $payload.Length)
        $file.Flush($true)
    } finally { $file.Dispose() }
    $clock.Stop()
    if ($blocks) { return ($blocks / $clock.Elapsed.TotalSeconds).ToString('F3', [cultureinfo]::InvariantCulture) }
}

function Assert-ProofFile($path, [int]$blocks) {
    $payload = [Text.Encoding]::ASCII.GetBytes($nonce * 128)
    $file = [IO.File]::OpenRead($path)
    try {
        $file.Position = $blocks * 1MB
        if ($file.Length -ne ($file.Position + $payload.Length)) { throw 'File length changed' }
        $hash = [Security.Cryptography.SHA256]
        if ([Convert]::ToHexString($hash::HashData($file)) -cne [Convert]::ToHexString($hash::HashData($payload))) {
            throw 'File content changed'
        }
    } finally { $file.Dispose() }
}

try {
    @BODY@
    [Console]::Out.WriteLine("Proof @NONCE@ @STAGE@ $value")
    exit 0
} catch {
    [Console]::Error.WriteLine('The @STAGE@ check failed.')
    exit 1
}
"""

_WINDOWS_BOOT = r"""
    $boot = @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-General'; Id = 12 }
    $record = (Get-WinEvent -FilterHashtable $boot -MaxEvents 1).RecordId
    if ($record -le 0) { throw 'Missing boot event' }
    $bytes = [Text.Encoding]::ASCII.GetBytes([string]$record)
    $value = [Convert]::ToHexStringLower([Security.Cryptography.SHA256]::HashData($bytes))
"""
_WINDOWS_REBOOT = r"""
    & 'C:\Windows\System32\shutdown.exe' /r /t 10 *> $null
    if ($LASTEXITCODE -ne 0) { throw 'No reboot scheduled' }
"""

_WINDOWS_CLOSED = r"""
    if ([IO.Directory]::GetLogicalDrives() -contains 'S:\' -or @(Get-Volume | Where-Object DriveLetter -eq S).Count) {
        throw 'Scratch drive exists'
    }
    try {
        $unexpected = [IO.File]::Open("S:\$nonce", 'CreateNew', 'Write', 'None')
        $unexpected.Dispose()
        throw 'Write succeeded'
    } catch [IO.DirectoryNotFoundException], [IO.DriveNotFoundException] {}
"""

_WINDOWS_RAW = r"""
    if (Test-Path -LiteralPath $mark) { throw 'Unexpected setup mark' }
    $localDisks = @(Get-Disk | Where-Object { $_.Model.Trim() -ceq 'Amazon EC2 NVMe' })
    if ($localDisks.Count -ne 1) { throw 'Expected one instance store' }
    $store = $localDisks[0]
    Assert-ProofStore $store (600 * 1e9)
    if ($store.FriendlyName.Trim() -cne 'NVMe Amazon EC2 NVMe' -or
        $store.IsBoot -ne $false -or $store.IsSystem -ne $false -or
        $store.PartitionStyle -ne 'RAW' -or $store.NumberOfPartitions -ne 0) { throw 'Not a raw local disk' }
"""

# Only 'foreign' carries commands that initialize or format a disk. The disk MUST still be raw
# with blank ends on this call, regardless of what the earlier 'raw' call saw.
_WINDOWS_FOREIGN = r"""
    if ([IO.Directory]::GetLogicalDrives() -contains 'T:\') { throw 'Letter in use' }
    if ($store.IsOffline) { Set-Disk -InputObject $store -IsOffline $false | Out-Null }
    $now = Get-Disk -Number $store.Number
    Assert-ProofStore $now (600 * 1e9)
    if ($now.SerialNumber -cne $store.SerialNumber -or $now.IsBoot -ne $false -or $now.IsSystem -ne $false -or
        $now.PartitionStyle -ne 'RAW' -or $now.NumberOfPartitions -ne 0 -or $now.IsReadOnly) {
        throw 'Not the same raw disk'
    }
    # D209 X10 with instance storage's measured 16 KiB zero edges. A short read fails too.
    Add-Type -TypeDefinition @'
using System.IO;
public static class ScratchProof {
    public static bool Blank(Stream stream, long size) {
        var block = new byte[4096];
        foreach (var start in new long[] {0, size - (2 << 20)}) {
            stream.Position = start;
            var end = start == 0 ? (32 << 20) : size;
            int low = 0;
            while (stream.Position < end) {
                var edge = stream.Position < 16384 || stream.Position >= size - 16384;
                stream.ReadExactly(block, 0, block.Length);
                var counts = new int[256];
                foreach (var b in block) {
                    if (edge) {
                        if (b != 0) return false;
                        continue;
                    }
                    low = b < 128 ? low + 1 : 0;
                    if (low >= 64 || ++counts[b] > 64) return false;
                }
            }
        }
        return true;
    }
}
'@
    $path = '\\.\PhysicalDrive' + $now.Number
    $stream = [IO.FileStream]::new($path, 'Open', 'Read', 'ReadWrite', 0)
    try {
        if (![ScratchProof]::Blank($stream, $now.Size)) { throw 'Nonblank disk' }
    } finally { $stream.Dispose() }
    $beforeFormat = Get-Disk -Number $now.Number
    Assert-ProofStore $beforeFormat (600 * 1e9)
    if ($beforeFormat.SerialNumber -cne $now.SerialNumber -or $beforeFormat.PartitionStyle -ne 'RAW' -or
        $beforeFormat.NumberOfPartitions -ne 0 -or $beforeFormat.IsBoot -or $beforeFormat.IsSystem) {
        throw 'Disk changed before initialization'
    }
    Initialize-Disk -InputObject $beforeFormat -PartitionStyle GPT | Out-Null
    $fresh = Get-Disk -Number $store.Number
    Assert-ProofStore $fresh (600 * 1e9)
    if ($fresh.SerialNumber -cne $store.SerialNumber -or $fresh.PartitionStyle -ne 'GPT') { throw 'Disk changed' }
    $part = New-Partition -DiskNumber $fresh.Number -UseMaximumSize -DriveLetter T
    # Windows may need a few seconds to publish the new volume. Never repeat the partition command.
    for ($attempt = 0; $attempt -lt 10; $attempt++) {
        try {
            $volumes = @(Get-Volume -Partition $part -ErrorAction Stop)
            if ($volumes.Count -eq 1) { break }
            if ($volumes.Count -gt 1) { throw 'Ambiguous volume' }
        } catch {
            if ($_.CategoryInfo.Category -ne [Management.Automation.ErrorCategory]::ObjectNotFound) { throw }
        }
        Start-Sleep -Milliseconds 500
    }
    if ($attempt -eq 10) { throw 'Missing volume' }
    $target = Get-ProofDisk T
    $before = $volumes[0]
    if ($before.FileSystem -notin @('', 'RAW', $null) -or $before.FileSystemLabel) { throw 'Volume is not blank' }
    Assert-ProofStore $target (600 * 1e9)
    if ($target.SerialNumber -cne $store.SerialNumber -or $target.Number -ne $part.DiskNumber -or
        $part.DiskNumber -ne $store.Number) { throw 'Partition changed' }
    Format-Volume -Partition $part -FileSystem NTFS -NewFileSystemLabel project-proof -Confirm:$false | Out-Null
    Write-ProofFile "T:\$nonce" 0
    Assert-ProofFile "T:\$nonce" 0

    $command = [Diagnostics.ProcessStartInfo]::new()
    $command.FileName = Join-Path $PSHOME 'pwsh.exe'
    $command.Arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File C:\ProgramData\agentspace\agentspace-scratch.ps1 -SetUp'
    $command.UseShellExecute = $false
    $command.RedirectStandardOutput = $true
    $command.RedirectStandardError = $true
    $child = [Diagnostics.Process]::Start($command)
    try {
        $output = $child.StandardOutput.ReadToEndAsync()
        $errorLine = $child.StandardError.ReadToEndAsync()
        $child.WaitForExit()
        $expected = 'The partition does not have the fast-scratch NTFS file system and label. It was left alone.'
        if ($child.ExitCode -ne 1 -or $output.Result.Length -or
            $errorLine.Result -cne ($expected + [Environment]::NewLine)) {
            throw 'Missing refusal or reason'
        }
    } finally { $child.Dispose() }

    $after = Get-ProofDisk T
    Assert-ProofStore $after (600 * 1e9)
    if ($after.SerialNumber -cne $store.SerialNumber -or (Get-Volume -DriveLetter T).FileSystemLabel -cne 'project-proof' -or
        (Test-Path -LiteralPath $mark)) { throw 'The project disk or setup mark changed' }
    Assert-ProofFile "T:\$nonce" 0
"""

_WINDOWS_PRESENT = r"""
    $disk = Get-ProofDisk S
    $volume = Get-Volume -DriveLetter S
    if ($volume.FileSystemLabel -cne 'fast-scratch' -or $volume.FileSystem -ne 'NTFS' -or
        $volume.Size -lt 0.95 * @SIZE@ -or $volume.Size -gt 1.01 * @SIZE@) { throw 'Unexpected scratch volume' }
"""

_WINDOWS_WRITABLE = r"""
    $path = 'S:\' + [IO.Path]::GetRandomFileName()
    $probe = [IO.FileStream]::new($path, 'CreateNew', 'Write', 'None', 4096, [IO.FileOptions]::DeleteOnClose)
    try { $probe.WriteByte(1); $probe.Flush($true) } finally { $probe.Dispose() }
"""

_WINDOWS_STRIPE = r"""
    $pools = @(Get-StoragePool | Where-Object FriendlyName -eq 'agentspace-fast-scratch')
    if ($pools.Count -ne 1) { throw 'Missing scratch pool' }
    $stripes = @(Get-VirtualDisk -StoragePool $pools[0])
    if ($stripes.Count -ne 1 -or $stripes[0].ResiliencySettingName -ne 'Simple' -or $stripes[0].NumberOfColumns -ne 2) {
        throw 'Missing stripe'
    }
    $backing = @(Get-Disk -VirtualDisk $stripes[0])
    if ($backing.Count -ne 1 -or $backing[0].Number -ne $disk.Number) { throw 'Wrong stripe' }
    $devices = @(Get-PhysicalDisk -StoragePool $pools[0])
    if ($devices.Count -ne 2 -or $devices[0].SerialNumber -eq $devices[1].SerialNumber) { throw 'Missing stripe member' }
    foreach ($device in $devices) { Assert-ProofStore $device (450 * 1e9) }
"""

_WINDOWS_DATA = r"""
    $data = Get-ProofDisk D
    if ($data.Model.Trim() -cne 'Amazon Elastic B' -or $data.SerialNumber.Trim() -cnotmatch '^vol' -or
        $data.Size -ne 32GB) { throw 'Missing data disk' }
"""

_WINDOWS_SEED = r"""
    Write-ProofFile "D:\$nonce" 0
    $value = Write-ProofFile "S:\$nonce" 512
"""


def _windows(system: str, stage: str) -> str:
    body = "if (!(Test-Path -LiteralPath $mark -PathType Leaf)) { throw 'No setup mark' }\n"
    if stage == "boot":
        body = _WINDOWS_BOOT
    elif stage == "reboot":
        body = _WINDOWS_REBOOT
    elif stage in {"raw", "foreign"}:
        body = _WINDOWS_CLOSED + _WINDOWS_RAW
        if stage == "foreign":
            body += _WINDOWS_FOREIGN + _WINDOWS_CLOSED
    else:
        size = {"win": 950_000_000_000, "gpu": 600_000_000_000, "gpu2": 900_000_000_000}[system]
        body += _WINDOWS_PRESENT.replace("@SIZE@", str(size))
        body += _WINDOWS_STRIPE if system == "gpu2" else f"    Assert-ProofStore $disk {size}\n"
        body += _WINDOWS_WRITABLE
        if stage != "present":
            body += _WINDOWS_DATA
            if stage == "seed":
                body += _WINDOWS_SEED
            body += '    Assert-ProofFile "D:\\$nonce" 0\n'
            body += (
                '    if (Test-Path -LiteralPath "S:\\$nonce") { throw "Scratch survived stop" }'
                if stage == "empty"
                else '    Assert-ProofFile "S:\\$nonce" 512'
            )
    return _WINDOWS.replace("@BODY@", body)


def script(system: str, stage: str, nonce: str) -> str:
    """Build the text for Host.script. Reject unknown combinations before interpolating anything."""
    linux = system in {"amd", "arm"}
    if not linux and system not in {"win", "gpu", "gpu2"}:
        raise ValueError("Unknown probe system")
    stages = {"present"}
    if linux or system == "win":
        stages.update(("seed", "kept", "empty", "boot", "reboot"))
    if linux:
        stages.update(("busy", "hold", "plain", "absent", "diagnostic"))
    if system == "gpu":
        stages.update(("raw", "foreign"))
    if stage not in stages or not re.fullmatch("[0-9a-f]{32}", nonce):
        raise ValueError("Invalid probe request")
    text = _linux(stage) if linux else _windows(system, stage)
    return text.replace("@NONCE@", nonce).replace("@STAGE@", stage)
