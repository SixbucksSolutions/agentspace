# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The live copy part of #0735 (D262 L4). Run by the self-service check on the laptop.

RFC 2119 keywords apply. A guest write MUST match the instance and the data disk in
that same connection. Cleanup MUST match the project's only snapshot to its source.
"""

import concurrent.futures
import hashlib
import json
import re
import secrets
import time
from collections.abc import Callable
from typing import Any

from self_service_lab import ARM, WINDOWS, answer, create_words, new, pair, require

SOURCE = "0643-copy-source"
SECOND = "0643-copy-second"
WRITES = 300
Record = Callable[[str, float], None]


def inventory(group: Any, disk: str, volume: str | None = None) -> list[dict[str, Any]]:
    code, out, _ = group._aws(  # noqa: SLF001  # The independent read uses this lab's private AWS context.
        "ec2",
        "describe-snapshots",
        "--owner-ids",
        "self",
        "--filters",
        f"Name=tag:agentspace-project,Values={group.project}",
    )
    require(code == 0, "Snapshot inventory unavailable")
    rows: list[dict[str, Any]] = json.loads(out)["Snapshots"]
    require(type(rows) is list and len(rows) <= 1, "Ambiguous snapshot inventory")
    for row in rows:
        tags = {tag["Key"]: tag["Value"] for tag in row["Tags"]}
        require(
            volume is not None
            and row["VolumeId"] == volume
            and len(tags) == len(row["Tags"])
            and tags["agentspace-project"] == group.project
            and tags["agentspace-host"] == SOURCE
            and tags["agentspace-platform"] == group.platform
            and tags["agentspace-copy"] == disk
            and tags["agentspace-letter" if group.platform == WINDOWS else "agentspace-name"] == disk
            and re.fullmatch(r"snap-[0-9a-f]{17}", row["SnapshotId"]) is not None
            and row["VolumeSize"] == 32,
            "Snapshot ownership uncertain, leaving it for inspection",
        )
    return rows


def copies(group: Any, *words: str) -> dict[str, Any]:
    code, out, err = group.guest(SOURCE, "copy", *words)
    require(code == 0, "Guest copy command failed")
    require("warning" not in err.lower(), "Copy reported a flush failure")
    return json.loads(out)


def cleanup(group: Any, disk: str, volume: str, expected: str | None) -> None:
    rows = inventory(group, disk, volume)
    if expected is not None:
        require([row["SnapshotId"] for row in rows] == [expected], "Copy changed before deletion")
    if rows:
        identity = rows[0]["SnapshotId"]
        try:
            require(
                copies(group, "delete", identity, "--yes") == {"id": identity, "deleted": True},
                "Guest copy deletion failed",
            )
        except Exception:
            # Even if the line broke, try the private CLI once for cleanup. A failed
            # guest check remains a failure. No second delete after an ambiguous read.
            if [s["SnapshotId"] for s in inventory(group, disk, volume)] == [identity]:
                reply = new.run(
                    [group.bin / "agentspace.exe", "copy", "delete", identity, "--yes", "--project", group.project],
                    cwd=group.home,
                    env=group.env,
                    seconds=180,
                )
                require(answer(reply) == {"id": identity, "deleted": True}, "Fallback copy deletion failed")
            raise
        for _ in range(24):
            if not inventory(group, disk, volume):
                break
            time.sleep(5)
        else:
            raise RuntimeError("Snapshot still present")
    require(copies(group, "list") == {"copies": []}, "Guest still lists a copy")


def guard(lease: Any, disk: str, gib: int) -> tuple[str, str]:
    group = lease.host.group
    instance = lease.host.record()["instance_id"]
    volume = group.bind_disk(lease.host.name, instance, disk)
    require(re.fullmatch(r"vol-[0-9a-f]{17}", volume) is not None, "Unexpected volume identifier")
    serial = volume.replace("-", "")
    script = pair.guest_guard(lease)
    if group.platform == ARM:
        require(disk in ("source-files", "copied-files"), "Unexpected Linux disk")
        script += f"""
cd /data/{disk}
mountpoint -q .
dev=$(findmnt -nr -o SOURCE --target .)
test "$(cat "/sys/block/${{dev##*/}}/device/serial")" = "{serial}"
test "$(df -B1 --output=size . | tail -1)" -gt {int((gib - 1.5) * (1024**3))}
set -C
"""
    else:
        require(group.platform == WINDOWS and disk in ("D", "E"), "Unexpected Windows disk")
        script += rf"""
$p=Get-Partition -DriveLetter {disk}
$d=Get-Disk -Number $p.DiskNumber
if ($d.IsSystem -or $d.IsBoot -or $d.IsOffline -or $d.SerialNumber.Trim() -notmatch '^{serial}(_[0-9]+\.?)?$') {{exit 1}}
if ((Get-Volume -DriveLetter {disk}).Size -lt {gib - 1}GB) {{exit 1}}
Set-Location '{disk}:\'
"""
    return volume, script


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def files(lease: Any, disk: str, value: str, action: str, gib: int) -> tuple[str, list[str]]:
    """Write once, remove only the checked file, and verify both hashes on each restore."""
    volume, script = guard(lease, disk, gib)
    expected = [digest((value + tag).encode("ascii")) for tag in ("one", "two")]
    if lease.host.group.platform == ARM:
        if action == "write":
            script += f"printf %s {value}one > keep; printf %s {value}two > recover\n"
        script += "sha256sum keep recover | cut -d ' ' -f 1\n"
        if action == "delete":
            script += f"""test "$(sha256sum recover | cut -d ' ' -f 1)" = "{expected[1]}"
test "$(sha256sum keep | cut -d ' ' -f 1)" = "{expected[0]}"
rm -- recover
test ! -e recover
"""
        if action == "read":
            script += "stat -c %s journal\nsha256sum journal | cut -d ' ' -f 1\n"
    else:
        if action == "write":
            for name, tag in (("keep", "one"), ("recover", "two")):
                script += rf"""$f=[IO.File]::Open('{disk}:\{name}','CreateNew')
try {{$f.Write([Text.Encoding]::ASCII.GetBytes('{value}{tag}'))}} finally {{$f.Dispose()}}
"""
        script += "(Get-FileHash keep).Hash\n(Get-FileHash recover).Hash\n"
        if action == "delete":
            script += f"""if ((Get-FileHash keep).Hash -ne '{expected[0]}' -or (Get-FileHash recover).Hash -ne '{expected[1]}') {{exit 1}}
Remove-Item -LiteralPath recover -ErrorAction Stop
if (Test-Path recover) {{exit 1}}
"""
        if action == "read":
            script += "(Get-Item journal).Length\n(Get-FileHash journal).Hash\n"
    lines = lease.ssh(script, probe="Copy files").lower().splitlines()
    require(lines[:2] == expected and len(lines) == (4 if action == "read" else 2), "Stable file hashes differ")
    return volume, lines[2:]


def writer(lease: Any, disk: str, value: str) -> str:
    """A bounded writer in one SSH connection. No child survives its loop."""
    _, script = guard(lease, disk, 32)
    if lease.host.group.platform == ARM:
        script += f"""
: > journal
for ((n=1; n<={WRITES}; n++)); do
    printf '%06d%s\\n' "$n" {value} >> journal
    sync -d journal
    sleep 0.2
done
sha256sum journal | cut -d ' ' -f 1
"""
    else:
        script += rf"""
$path='{disk}:\journal'
[IO.File]::Open($path,'CreateNew').Dispose()
for ($n=1; $n -le {WRITES}; $n++) {{
    $f=[IO.File]::Open($path,'Append','Write','Read')
    try {{
        $f.Write([Text.Encoding]::ASCII.GetBytes($n.ToString('D6') + "{value}`n"))
        $f.Flush($true)
    }} finally {{ $f.Dispose() }}
    Start-Sleep -Milliseconds 200
}}
(Get-FileHash journal).Hash
"""
    return lease.ssh(script, probe="Copy writer").lower()


def length(lease: Any, disk: str) -> int:
    _, script = guard(lease, disk, 32)
    if lease.host.group.platform == ARM:
        script += """
for n in {1..40}; do
    if test -s journal; then stat -c %s journal; exit 0; fi
    sleep 0.5
done
exit 1
"""
    else:
        script += """
for ($n=1; $n -le 40; $n++) {
    if ((Test-Path journal) -and (Get-Item journal).Length -gt 0) { (Get-Item journal).Length; exit 0 }
    Start-Sleep -Milliseconds 500
}
exit 1
"""
    return int(lease.ssh(script, probe="Writer progress"))


def restore(group: Any, host: str, request: str) -> tuple[int | None, str, str]:
    return group.guest(SOURCE, *create_words(group.platform, host, "--disk", request))


def pending(group: Any, request: str) -> None:
    before = group._records("leases")  # noqa: SLF001  # This trial's private lease registry only.
    response = answer(restore(group, SOURCE, request), 2, "invalid_value")
    require(
        response["field"] == "disk" and "not complete" in response["message"],
        "Wrong reason for refusing the restore",
    )
    require(group._records("leases") == before, "A refusal changed a lease")  # noqa: SLF001  # Private registry only.


def complete(group: Any, disk: str, volume: str, made: dict[str, Any]) -> None:
    deadline = time.monotonic() + 1200
    while time.monotonic() < deadline:
        (listed,) = copies(group, "list")["copies"]
        require(listed == made | {"complete": listed["complete"]}, "Copy list differs from make")
        if listed["complete"] is True:
            break
        time.sleep(5)
    else:
        raise RuntimeError("Copy did not complete")
    (row,) = inventory(group, disk, volume)
    require(row["SnapshotId"] == made["id"] and row["State"] == "completed", "AWS did not confirm the completed copy")


def run(group: Any, record: Record) -> None:
    source, target = ("D", "E") if group.platform == WINDOWS else ("source-files", "copied-files")
    group.reserve(SOURCE, source + ":32")
    group.reserve(SECOND, None)
    require(not inventory(group, source), "A copy already exists")
    first = group.make(SOURCE, source + ":32")
    group.connect()
    value = secrets.token_hex(24)
    journal = "".join(f"{n:06d}{value}\n" for n in range(1, WRITES + 1)).encode("ascii")
    volume, _ = files(first, source, value, "write", 32)
    verified = None
    try:
        started = time.monotonic()
        with concurrent.futures.ThreadPoolExecutor(max_workers=1) as pool:
            writing = pool.submit(writer, first, source, value)
            before = length(first, source)
            require(not writing.done() and before > 0, "Writer did not start")
            made = copies(group, "make", source, "--host", SOURCE)
            identity = made["id"]
            require(
                re.fullmatch(r"snap-[0-9a-f]{17}", identity) is not None
                and made["region"] == group.region
                and made["platform"] == group.platform
                and made["host"] == SOURCE
                and made["disk"] == source
                and made["gib"] == 32,
                "Wrong make answer",
            )
            (snapshot,) = inventory(group, source, volume)
            require(snapshot["SnapshotId"] == identity, "AWS did not confirm the new copy")
            verified = identity
            same, other = f"{target}:36,from={identity}", f"{target}:from={identity}"
            group.reserve_disk(SOURCE, same, identity, 32)
            group.reserve_disk(SECOND, other, identity, 32)
            if made["complete"] is False and snapshot["State"] == "pending":
                then = time.monotonic()
                pending(group, same)
                record("Pending", time.monotonic() - then)
            after = length(first, source)
            require(before < after < len(journal), "Writer did not span the copy")
            files(first, source, value, "delete", 32)
            complete(group, source, volume, made)
            require(writing.result() == digest(journal), "Writer failed to produce the full journal")
        prefix = None
        for name, host, request, gib in (("Same host", SOURCE, same, 36), ("Other host", SECOND, other, 32)):
            then = time.monotonic()
            code, out, _ = restore(group, host, request)
            require(code == 0, "Guest restore failed")
            lease = group.ready(host, json.loads(out))
            _, (size, checksum) = files(lease, target, value, "read", gib)
            used = int(size)
            require(before <= used <= after and checksum == digest(journal[:used]), "Restored journal is not a prefix")
            require(prefix is None or prefix == used, "Restored journals differ")
            prefix = used
            record(name, time.monotonic() - then)
        record("Writer", time.monotonic() - started)
    finally:
        then = time.monotonic()
        cleanup(group, source, volume, verified)
        record("Copy cleanup", time.monotonic() - then)
