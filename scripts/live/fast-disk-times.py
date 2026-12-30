# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Compare whole workspace builds on EBS and local NVMe, by platform (#0708, D257 F1)."""

import argparse
import base64
import concurrent.futures
import ctypes
import datetime
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
import urllib.request
import zipfile
from collections import defaultdict
from pathlib import Path
from typing import cast

type Row = dict[str, object]
type Runs = dict[str, list[Row]]

PLATFORMS = {"arm": "linux/arm64", "amd": "linux/amd64", "win": "windows/amd64"}
DISKS = {"ebs": "a", "nvme": "b", "fast-ebs": "a", "other-ebs": "b", "memory": "a", "dirty": "a"}
METRICS = ("cold1", "change1", "cold4", "change4")


def measurements(runs: list[Row]) -> tuple[list[int], str]:
    """A duplicate disqualifies both records. A bad run contributes no time to any column."""
    if len(runs) != 1:
        return [], "Duplicate"
    row = runs[0]
    if row.get("ok") is not True:
        return [], "Failed"
    if row.get("alone") is not True:
        return [], "Overlap or unknown"
    times: list[int] = []
    # A four-way build occupied more than twice the machine's memory in the pilot.
    for metric in METRICS[:2] if row.get("disk") == "memory" else METRICS:
        value = row.get(metric)
        if type(value) is not int or value <= 0:
            return [], "Invalid time"
        times.append(value)
    return times, ""


def percent(a: float, b: float) -> str:
    """Keep a near miss below the cutoff even when the percentage rounds up."""
    text = f"{(a - b) / a:+.2%}"
    return "<10.00%" if text == "+10.00%" and 10 * b > 9 * a else text


def platform_table(system: str, groups: dict[str, Runs]) -> str:
    lines = [
        f"Platform {PLATFORMS[system]} (ms, positive savings mean faster than EBS)",
        "Disk       Host or statistic  |     Cold 1 |  Changed 1 |     Cold 4 |  Changed 4",
    ]
    medians: dict[str, list[float]] = {}
    for disk in DISKS:
        if system == "win" and disk in {"memory", "dirty"}:
            continue
        samples: list[list[int]] = []
        label = disk.upper() if disk != "nvme" else "NVMe"
        for host, runs in sorted(groups.get(disk, {}).items()):
            times, reason = measurements(runs)
            prefix = f"{label:<10} {host:<18} |"
            if reason:
                lines.append(f"{prefix} Excluded ({reason})")
            else:
                samples.append(times)
                lines.append(prefix + " |".join(f"{t:11}" for t in times))
        if len(samples) < 5:
            lines.append(f"{label:<10} Incomplete ({len(samples)}/5)")
            if not samples or disk in {"ebs", "nvme"}:
                continue
        values = [statistics.median(column) for column in zip(*samples, strict=True)]
        medians[disk] = values
        lines.append(f"{label:<10} {'Median':18} |" + " |".join(f"{v:11}" for v in values))
        if disk != "ebs" and "ebs" in medians:
            savings = [percent(a, b) for a, b in zip(medians["ebs"][: len(values)], values, strict=True)]
            lines.append(f"{label:<10} {'Time saved':18} |" + " |".join(f"{s:>11}" for s in savings))

    if "ebs" in medians and "nvme" in medians:
        faster = any(10 * medians["nvme"][i] <= 9 * medians["ebs"][i] for i in (0, 2))
        verdict = "Yes" if faster else "No"
    else:
        verdict = "No verdict (need five valid hosts each for EBS and NVMe)"
    lines.append(f"F1 {PLATFORMS[system]}  {verdict}")
    return "\n".join(lines)


def side(host: str) -> str:
    """The relay assigns successive letters within a batch, one adjacent pair per comparison."""
    return "a" if host.endswith(("a", "c", "e", "g")) else "b"


def report(rows: list[Row]) -> str:
    """One row per host and disk. Only a name from the measurement fleet reaches the table."""
    groups: dict[str, dict[str, Runs]] = {system: defaultdict(dict) for system in PLATFORMS}
    if len({row.get("commit") for row in rows}) > 1:
        raise ValueError("Cannot combine measurements of different revisions")
    for row in rows:
        host, disk = row.get("host"), row.get("disk")
        if not isinstance(host, str) or not isinstance(disk, str):
            raise TypeError("Missing or non-text host or disk")
        match = re.fullmatch(r"v0640-(arm|amd|win)-[0-9]{2}([a-h])", host)
        if not match or DISKS.get(disk) != side(host):
            raise ValueError("Unexpected host or disk for this side of the experiment")
        if match[1] == "win" and disk in {"memory", "dirty"}:
            raise ValueError("Memory and dirty page controls are Linux only")
        groups[match[1]][disk].setdefault(host, []).append(row)
    return "\n\n".join(platform_table(system, groups[system]) for system in PLATFORMS)


# The relay transports this file to dedicated, already provisioned measurement hosts.
# No host is created here. The keeper supplies ready, mounted disks.


def flush_cache() -> None:
    if os.name == "nt":
        # These are the file cache and standby list operations on a Windows measurement host.
        system = ctypes.WinDLL("ntdll")  # pyright: ignore[reportAttributeAccessIssue]  # Windows only
        kernel = ctypes.WinDLL("kernel32")  # pyright: ignore[reportAttributeAccessIssue]  # Windows only
        for privilege in (5, 13):  # IncreaseQuota, ProfileSingleProcess
            if system.RtlAdjustPrivilege(privilege, 1, 0, ctypes.byref(ctypes.c_ubyte())):
                raise RuntimeError("Cache privilege unavailable")
        if not kernel.SetSystemFileCacheSize(ctypes.c_size_t(-1), ctypes.c_size_t(-1), 0):
            raise RuntimeError("File cache not cleared")
        for command in (3, 4):  # Write modified pages, then empty the standby list.
            if system.NtSetSystemInformation(80, ctypes.byref(ctypes.c_uint(command)), 4):
                raise RuntimeError("Standby list not cleared")
    else:
        subprocess.run(["sync"], check=True)
        subprocess.run(
            ["sudo", "-n", "tee", "/proc/sys/vm/drop_caches"], input=b"3\n", stdout=subprocess.DEVNULL, check=True
        )


def build(source: Path, target: Path) -> int:
    with (target / "build.log").open("wb") as log:
        result = subprocess.run(
            ["cargo", "test", "--workspace", "--locked", "--offline", "--no-run", "--target-dir", str(target)],
            cwd=source,
            stdout=log,
            stderr=subprocess.STDOUT,
            check=False,
        )
    text = (target / "build.log").read_bytes()
    if result.returncode or b"Compiling agentspace-values " not in text or b"Finished " not in text:
        raise RuntimeError("Cargo did not complete a fresh build")
    return text.count(b"Executable ")


def measure(root: Path, source: Path, count: int) -> Row:
    with tempfile.TemporaryDirectory(dir=root) as temporary:
        targets = [Path(temporary) / str(i) for i in range(count)]
        for folder in targets:
            folder.mkdir()
        times: Row = {}
        for phase in ("cold", "change"):
            if phase == "change":
                with (source / "crates/agentspace-values/src/lib.rs").open("a", encoding="utf-8") as f:
                    f.write("\npub const DISK_BENCHMARK: bool = true;\n")
            flush_cache()
            free = shutil.disk_usage(root).free
            before = written(root)
            with concurrent.futures.ThreadPoolExecutor(count) as pool:
                times[f"start_{phase}{count}"] = datetime.datetime.now(datetime.UTC).isoformat(timespec="seconds")
                start = time.monotonic_ns()
                totals = list(pool.map(build, [source] * count, targets))
                times[f"{phase}{count}"] = round((time.monotonic_ns() - start) / 1_000_000)
            delta = written(root) - before
            after = shutil.disk_usage(root).free
            if (delta < 0 and root.name != "0640-memory-builds") or (phase == "cold" and free <= after):
                raise RuntimeError("Device counters did not confirm the build")
            times[f"io_{phase}{count}"] = [round(v / 2**20, 1) for v in (free, after, delta)]
            if min(totals) < 300 or len(set(totals)) != 1:
                raise RuntimeError("Missing test binaries")
            print("Built", phase, count, totals[0], times[f"{phase}{count}"], flush=True)
        return times


def powershell(command: str) -> str:
    return subprocess.check_output(
        [
            r"C:\Program Files\PowerShell\7\pwsh.exe",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$ErrorActionPreference='Stop';" + command,
        ],
        text=True,
    ).strip()


def written(root: Path) -> int:
    """Bytes the selected device has seen. The clock does not include a forced writeback."""
    if os.name == "nt":
        return int(
            powershell(
                f"$n=(Get-Partition -DriveLetter {root.drive[0]}).DiskNumber;"
                '$v=Get-CimInstance Win32_PerfRawData_PerfDisk_PhysicalDisk | Where-Object Name -like "$n *";'
                "if (@($v).Count -ne 1) {throw 'Counter unavailable'}; $v.DiskWriteBytesPersec"
            )
        )
    if root.name == "0640-memory-builds":
        return shutil.disk_usage(root).used
    device = os.stat(root).st_dev
    fields = Path(f"/sys/dev/block/{os.major(device)}:{os.minor(device)}/stat").read_text().split()
    return int(fields[6]) * 512


def disk_root(disk: str) -> Path:
    nvme = disk == "nvme"
    if os.name == "nt":
        root = Path("S:/" if nvme else "D:/")
        model = powershell(f"(Get-Disk -Number (Get-Partition -DriveLetter {root.drive[0]}).DiskNumber).Model.Trim()")
        if model != ("Amazon EC2 NVMe" if nvme else "Amazon Elastic B"):
            raise RuntimeError("Unexpected Windows disk model")
        return root
    root = Path("/data") / {"nvme": "fast-scratch", "memory": "0640-memory-builds"}.get(disk, "0640-measure-builds")
    if not root.is_mount() or root.is_symlink():
        raise RuntimeError("A data disk is not mounted")
    if disk == "dirty":
        for field, expected in (("dirty_background_ratio", 40), ("dirty_ratio", 80)):
            if int((Path("/proc/sys/vm") / field).read_text()) != expected:
                raise RuntimeError("Unexpected limit for unwritten data")
    if disk == "memory":
        if subprocess.check_output(["findmnt", "-no", "FSTYPE", "-M", root], text=True).strip() != "tmpfs":
            raise RuntimeError("Not tmpfs")
        return root
    device = os.stat(root).st_dev
    model = Path(f"/sys/dev/block/{os.major(device)}:{os.minor(device)}/device/model").read_text().strip()
    if model != ("Amazon EC2 NVMe Instance Storage" if nvme else "Amazon Elastic Block Store"):
        raise RuntimeError("Unexpected disk model")
    return root


def worker(host: str, disk: str, commit: str) -> None:
    data = disk_root("ebs")
    root = disk_root(disk)
    # A crash leaves this in place. A host with an unfinished run MUST NOT produce a second timing.
    lock = data / "fast-disk.busy"
    lock.mkdir()
    stage = "Other builds"
    try:
        if os.name == "nt":
            busy = powershell("@(Get-Process -Name cargo,rustc -ErrorAction SilentlyContinue).Count") != "0"
        else:
            probe = subprocess.run(["pgrep", "-x", "cargo|rustc"], stdout=subprocess.DEVNULL, check=False)
            busy = probe.returncode != 1
        if busy:
            raise RuntimeError("Another build is active")
        stage = "Fetch"
        with tempfile.TemporaryDirectory(dir=data) as working:
            work = Path(working)
            archive = work / "src.zip"
            url = f"https://github.com/SixbucksSolutions/agentspace/archive/{commit}.zip"
            with (
                urllib.request.urlopen(url, timeout=120) as answer,
                archive.open("wb") as sink,
            ):  # Fixed HTTPS origin, a checked commit
                shutil.copyfileobj(answer, sink)
            with zipfile.ZipFile(archive) as z:
                z.extractall(work)
            source = work / f"agentspace-{commit}"
            stage = "Cargo fetch"
            subprocess.run(["cargo", "fetch", "--locked"], cwd=source, check=True, capture_output=True)
            pair = int(host[-3:-1]) + (ord(host[-1]) - ord("a")) // 2
            order = [1, 4] if pair % 2 else [4, 1]
            if disk == "memory":
                order = [1]
            row: Row = {"host": host, "disk": disk, "commit": commit, "order": order}
            for count in order:
                stage = f"Build {count}"
                src = work / f"src{count}"
                shutil.copytree(source, src)
                row.update(measure(root, src, count))
    except Exception as exc:  # noqa: BLE001  # At the relay boundary, a traceback can name a profile.
        print("Failed at", stage, type(exc).__name__, flush=True)
        raise SystemExit(1) from None
    else:
        lock.rmdir()
        row.update(ok=True, alone=True)
        print("Result", json.dumps(row))


def payload(host: str, disk: str, commit: str) -> str:
    """Pass a checked copy of the same worker to uv, via the relay's complete-script check."""
    code = base64.b64encode(Path(__file__).read_bytes()).decode()
    if "-win-" in host:
        return rf"""
$ErrorActionPreference='Stop'
$env:Path='C:\t\cargo\bin;'+[Environment]::GetEnvironmentVariable('Path','Machine')+';'+[Environment]::GetEnvironmentVariable('Path','User')
$env:CARGO_HOME='C:\t\cargo'
$env:RUSTUP_HOME='C:\t\rustup'
$f='C:\relay\fast-'+[IO.Path]::GetRandomFileName()+'.py'
[IO.File]::WriteAllBytes($f,[Convert]::FromBase64String('{code}'))
& 'C:\ProgramData\agentspace\bin\agentspace-touch.ps1' '--' "$env:USERPROFILE\.local\bin\uv.exe" run --no-project --script $f worker {host} {disk} {commit}
exit $LASTEXITCODE
"""
    return f"""
set -eu
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
f=$(mktemp --suffix=.py)
echo '{code}' | base64 -d > "$f"
exec agentspace-touch -- uv run --no-project --script "$f" worker {host} {disk} {commit}
"""


def run_one(relay: Path, spool: Path, out: Path, host: str, disk: str, commit: str) -> bool:
    job = subprocess.run(
        ["uv", "run", str(relay), "--spool", str(spool), "script", host, "--timeout", "7200"],
        cwd=relay.parents[2],
        input=payload(host, disk, commit),
        text=True,
        capture_output=True,
        check=False,
    )
    messages = job.stdout.splitlines()
    with (out / f"{host}.log").open("x", encoding="utf-8") as log:
        # Only structured evidence is kept. An ssh failure can include a local profile path.
        print("Exit", job.returncode, file=log)
        for line in messages:
            if re.fullmatch(r"Built (?:cold|change) [14] [0-9]+ [0-9]+|Failed at [A-Za-z0-9 ]+", line):
                print(line, file=log)
    try:
        raw: list[object] = [json.loads(line[7:]) for line in messages if line.startswith("Result ")]
        results = [cast("Row", raw[0])] if len(raw) == 1 and isinstance(raw[0], dict) else []
    except json.JSONDecodeError:
        results = []
    ok = (
        job.returncode == 0
        and len(results) == 1
        and results[0].get("host") == host
        and results[0].get("disk") == disk
        and results[0].get("commit") == commit
        and not measurements(results)[1]
    )
    row = results[0] if ok else {"host": host, "disk": disk, "commit": commit, "ok": False}
    with (out / f"{host}.json").open("x", encoding="utf-8") as f:
        json.dump(row, f)
    print("Finished" if ok else "Failed", host, disk, flush=True)
    return ok


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    run = commands.add_parser("run")
    run.add_argument("--relay", type=Path, required=True)
    run.add_argument("--spool", type=Path, required=True)
    run.add_argument("--commit", required=True)
    run.add_argument("--out", type=Path, required=True)
    run.add_argument("--disk", choices=list(DISKS))
    run.add_argument("hosts", nargs="+")
    read = commands.add_parser("report")
    read.add_argument("folders", nargs="+", type=Path)
    if len(sys.argv) == 5 and sys.argv[1] == "worker":
        _, _, host, disk, commit = sys.argv
        report([{"host": host, "disk": disk}])
        if not re.fullmatch("[0-9a-f]{40}", commit) or ("-win-" in host) != (os.name == "nt"):
            parser.error("Unexpected commit or system")
        worker(host, disk, commit)
        return 0
    a = parser.parse_args()
    ok = True
    if a.action == "run":
        if not re.fullmatch("[0-9a-f]{40}", a.commit) or len(set(a.hosts)) != len(a.hosts):
            parser.error("A full commit and distinct hosts are needed")
        disks = {host: a.disk or ("ebs" if side(host) == "a" else "nvme") for host in a.hosts}
        report([{"host": host, "disk": disk} for host, disk in disks.items()])
        a.out.mkdir()
        with concurrent.futures.ThreadPoolExecutor(len(disks)) as pool:
            jobs = [
                pool.submit(run_one, a.relay.resolve(), a.spool.resolve(), a.out, host, disk, a.commit)
                for host, disk in disks.items()
            ]
            for job in jobs:
                ok = job.result() and ok
        a.folders = [a.out]
    rows = [json.loads(p.read_bytes()) for folder in a.folders for p in folder.glob("*.json")]
    print(report(rows))
    return 0 if ok and rows else 1


if __name__ == "__main__":
    sys.exit(main())
