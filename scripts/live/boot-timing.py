# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""Times how long a stopped host takes to come back, for each speed of its boot disk (#0620; D227). Process tool, not
product.

RFC 2119 keywords; the capitals are load-bearing.

The keeper runs it on the laptop, once the boot disk of every host it is given is at that host's speed and AWS says
that the change is `completed`:

    uv run scripts\live\boot-timing.py --out <folder> [--rounds 5] [--at-once 4] [--until 21:00] <host> ...

- Each name is v0620-<w or l>-<iops>-<mibs>, with -b for a second one of the same speed. An older one is given with
  its speed: v116-0620=w-3000-125. No other name is accepted. With --host these name ticket hosts of agentspace-tests,
  such as 0620-w-3000-125-tests and 0620-v116-tests. Before it they name the throwaway project.
- One restart is: release its lease, wait until it is stopped, ask for a lease with --wait, then ssh until it answers.
  Then two reads on the host: how much its boot disk had read by then, and how long the first `claude --version` takes.
- Every round runs the hosts in a new random order, --at-once at a time, so that the laptop's own load and the time of
  day fall on every speed alike.
- It writes one line a restart to <folder>/restarts.csv, as each ends. It prints no ID, address or error text.
- At its end, however it ends, it releases what it leased, so every host is asked to stop. It retires nothing.

Exit 0: every restart was measured. 1: some were not, each named. 2: refused before anything was done.
"""

import argparse
import base64
import concurrent.futures
import csv
import datetime
import functools
import importlib.util
import json
import os
import pathlib
import random
import re
import subprocess
import sys
import threading
import time
from collections.abc import Callable, Sequence
from types import ModuleType
from typing import Any

WINDOWS = os.name == "nt"
HOME = pathlib.Path(os.path.expanduser("~"))
BIN = pathlib.Path(os.environ.get("BOOT_TIMING_BIN") or HOME / ".agentspace" / "bin")
SSH = os.environ.get("BOOT_TIMING_SSH") or (r"C:\Windows\System32\OpenSSH\ssh.exe" if WINDOWS else "ssh")
PAUSE = float(os.environ.get("BOOT_TIMING_PAUSE") or 1)
END = ".exe" if WINDOWS else ""
CELL = r"(?P<system>[wl])-(?P<iops>[0-9]{4,5})-(?P<mibs>[0-9]{3,4})"
OWN = re.compile(rf"v0620-{CELL}(?:-b)?")
OLDER = re.compile(rf"(?P<host>v116-0620(?:-arm)?)={CELL}")
SYSTEMS = {"w": ("windows/amd64", "xl"), "l": ("linux/arm64", "m")}
COLUMNS = [
    "host",
    "system",
    "iops",
    "mibs",
    "round",
    "at",
    "ready_s",
    "ssh_s",
    "boot_to_ssh_service_s",
    "reads",
    "read_mib",
    "first_claude_s",
    "result",
]

LINUX_PROBE = r"""
set -- $(cat /sys/dev/block/$(mountpoint -d /)/stat); reads=$1; sectors=$3
up=$(systemctl show ssh.service ssh.socket -p ActiveEnterTimestampMonotonic --value | grep -v '^0*$' | sort -n | head -1)
a=$(date +%s%N); bash -lc 'claude --version' >/dev/null 2>&1; ok=$?; b=$(date +%s%N)
echo "{\"reads\":$reads,\"bytes\":$((sectors*512)),\"up_ms\":$((${up:-0}/1000)),\"claude_ms\":$(((b-a)/1000000)),\"claude\":$ok}"
"""
WINDOWS_PROBE = r"""
$ErrorActionPreference = 'Stop'
$d = Get-CimInstance Win32_PerfRawData_PerfDisk_PhysicalDisk | Where-Object Name -like '*C:*' | Select-Object -First 1
$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
$s = Get-CimInstance Win32_Process -Filter "Name='sshd.exe'" | Sort-Object CreationDate | Select-Object -First 1
$up = [int64]($s.CreationDate - $boot).TotalMilliseconds
$w = [Diagnostics.Stopwatch]::StartNew(); $ok = 0
try { claude --version *> $null; $ok = $LASTEXITCODE } catch { $ok = 1 }
@{ reads = [int64]$d.DiskReadsPersec; bytes = [int64]$d.DiskReadBytesPersec; up_ms = $up; claude_ms = $w.ElapsedMilliseconds; claude = $ok } | ConvertTo-Json -Compress
"""


class Missed(Exception):
    """A restart that was not measured, with words that hold nothing private."""


def run(arguments: Sequence[str | pathlib.Path], seconds: float, words: str) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(
            [str(a) for a in arguments],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=seconds,
            check=False,
        )
    except subprocess.TimeoutExpired:
        raise Missed(f"{words}: no end in {seconds} s") from None


def lease(*arguments: str, seconds: float = 120) -> dict[str, Any]:
    words = f"lease {arguments[0]}"
    answer = run([BIN / f"agentspace{END}", "lease", *arguments], seconds, words)
    if answer.returncode != 0:
        raise Missed(f"{words}: exit {answer.returncode}")
    return json.loads(answer.stdout)


def shared() -> ModuleType:
    """The fleet's host names and check of the CLI's help."""
    spec = importlib.util.spec_from_file_location("windows_fleet", pathlib.Path(__file__).with_name("windows-fleet.py"))
    if not spec or not spec.loader:
        raise ImportError("Missing Windows fleet program")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


sys.dont_write_bytecode = True
fleet = shared()


@functools.cache
def create_help() -> str:
    try:
        result = run([BIN / f"agentspace{END}", "lease", "create", "--help"], 120, "lease create --help")
        return fleet.helped(result.returncode, result.stdout, result.stderr)
    except fleet.Trouble, OSError:
        raise Missed("The help of lease create could not be read") from None


def target_of(host: str, system: str) -> Any:
    platform, _ = SYSTEMS[system]
    if not fleet.named(create_help()):
        return fleet.Target(host, platform)
    stem = host[1:] if OWN.fullmatch(host) else host.replace("v116-0620", "0620-v116")
    return fleet.Target(fleet.TEST_PROJECT, platform, f"{stem}-tests")


def release_all(target: Any) -> None:
    for one in lease("list")["leases"]:
        if target.matches(one) and one["state"] in ("ready", "pending"):
            lease("release", one["id"])


def wait_stopped(host: str, platform: str) -> None:
    end = time.monotonic() + 600
    while time.monotonic() < end:
        answer = run([BIN / f"agentspace-operator{END}", "status", "-Host", host, "-Platform", platform], 120, "status")
        # The operator writes its table to stderr.
        state = re.search(r"^State +(\S+)", answer.stdout + "\n" + answer.stderr, re.M)
        if state and state[1] == "stopped":
            return
        if state and state[1] == "terminated":
            raise Missed("the host is gone")
        time.sleep(5 * PAUSE)
    raise Missed("not stopped in 600 s")


def ssh(alias: str, command: str, seconds: float) -> subprocess.CompletedProcess[str]:
    # A connection through agentspace's proxy takes about 6 s by itself, so a short limit never gets one.
    return run([SSH, "-o", "BatchMode=yes", "-o", "ConnectTimeout=30", alias, command], seconds, "ssh")


def restart(host: str, system: str, remember: Callable[[str, Any], None]) -> dict[str, float | str]:
    platform, size = SYSTEMS[system]
    target = target_of(host, system)
    flags = target.host_args(create_help())
    if target.hostname:
        try:
            fleet.check_test_project(str(BIN / f"agentspace{END}"))
        except fleet.Refused as why:
            raise Missed(str(why)) from None
        flags += ["--for", "agentspace", "--label", target.hostname.removesuffix("-tests")]
    remember(host, target)
    release_all(target)
    wait_stopped(target.operator, platform)
    start = time.monotonic()
    made = lease(
        "create",
        "--project",
        target.project,
        *flags,
        "--platform",
        platform,
        "--size",
        size,
        "--ttl",
        "1h",
        "--wait",
        seconds=1500,
    )
    ready = time.monotonic() - start
    if made["state"] != "ready":
        raise Missed(f"the lease is {made['state']}")
    if not target.matches(made):
        raise Missed("The lease answer belongs to a different host")
    alias = target.alias if target.hostname else made["ssh"]["host_alias"]
    end = time.monotonic() + 300
    while True:
        try:
            if "timing-ok" in ssh(alias, "echo timing-ok", 60).stdout:
                break
        except Missed:
            pass
        if time.monotonic() > end:
            raise Missed("no ssh in 300 s")
        time.sleep(PAUSE)
    row: dict[str, float | str] = {"ready_s": round(ready, 1), "ssh_s": round(time.monotonic() - start, 1)}
    if system == "w":
        coded = base64.b64encode(WINDOWS_PROBE.encode("utf-16-le")).decode()
        probe = f"pwsh -NoProfile -NonInteractive -EncodedCommand {coded}"
    else:
        probe = f"echo {base64.b64encode(LINUX_PROBE.encode()).decode()} | base64 -d | bash"
    try:
        lines = [line for line in ssh(alias, probe, 180).stdout.splitlines() if line.startswith("{")]
        told = json.loads(lines[-1])
        row |= {
            "boot_to_ssh_service_s": round(told["up_ms"] / 1000, 1),
            "reads": told["reads"],
            "read_mib": round(told["bytes"] / 2**20),
        }
        if told["claude"] == 0:
            row["first_claude_s"] = round(told["claude_ms"] / 1000, 2)
        row["result"] = "ok"
    except Missed, IndexError, KeyError, ValueError, TypeError:
        row["result"] = "ok, but the host's own figures could not be read"
    return row


def parse(word: str) -> tuple[str, str, int, int]:
    found = OWN.fullmatch(word) or OLDER.fullmatch(word)
    if not found:
        raise SystemExit2(f"Not a host of this test: {word}")
    return (word.split("=", maxsplit=1)[0], found["system"], int(found["iops"]), int(found["mibs"]))


def stop_at(asked: str, now: datetime.datetime) -> datetime.datetime:
    """The time HH:MM that is meant: today's, or tomorrow's when today's is more than half a day ago, as 1:00 is at 22:00."""
    hour, minute = (int(part) for part in asked.split(":"))
    today = now.replace(hour=hour, minute=minute, second=0, microsecond=0)
    return today if now - today < datetime.timedelta(hours=12) else today + datetime.timedelta(days=1)


class SystemExit2(Exception):
    pass


def main() -> int:
    given = argparse.ArgumentParser(description="Times restarts for #0620.")
    given.add_argument("hosts", nargs="+")
    given.add_argument("--out", required=True, type=pathlib.Path)
    given.add_argument("--rounds", type=int, default=5)
    given.add_argument("--at-once", type=int, default=4)
    given.add_argument(
        "--until",
        default="21:00",
        help="No restart starts after this local time, HH:MM. One that is 12 hours past or more is tomorrow's",
    )
    given = given.parse_args()
    try:
        hosts = [parse(word) for word in given.hosts]
        if len({host[0] for host in hosts}) != len(hosts):
            raise SystemExit2("A host is given twice")
        until = stop_at(given.until, datetime.datetime.now().astimezone())
        create_help.cache_clear()
        create_help()  # Before any releases, and shared by the restarts and the final releases.
    except (SystemExit2, ValueError, Missed) as why:
        print(why)
        return 2
    given.out.mkdir(parents=True, exist_ok=True)
    path = given.out / "restarts.csv"
    new = not path.exists()
    lock = threading.Lock()
    missed: list[str] = []
    started: dict[str, Any] = {}

    def remember(name: str, target: Any) -> None:
        with lock:
            started[name] = target

    with open(path, "a", newline="", encoding="utf-8") as file:
        table = csv.DictWriter(file, COLUMNS)
        if new:
            table.writeheader()

        def one(number: int, host: tuple[str, str, int, int]) -> None:
            name, system, iops, mibs = host
            if datetime.datetime.now().astimezone() >= until:
                missed.append(f"{name}, round {number}: past the time to stop")
                return
            row: dict[str, float | str] = {
                "host": name,
                "system": system,
                "iops": iops,
                "mibs": mibs,
                "round": number,
                "at": datetime.datetime.now().astimezone().strftime("%H:%M:%S"),
            }
            try:
                row |= restart(name, system, remember)
            except Missed as why:
                row["result"] = str(why)
            except Exception as why:  # noqa: BLE001  # Its text could hold an ID or a path: its kind alone is told
                row["result"] = f"stopped on {type(why).__name__}"
            with lock:
                table.writerow(row)
                file.flush()
                if not str(row["result"]).startswith("ok"):
                    missed.append(f"{name}, round {number}: {row['result']}")
                print(
                    f"Round {number}  {name}  ready {row.get('ready_s', '-')} s  ssh {row.get('ssh_s', '-')} s  "
                    f"{row['result']}",
                    flush=True,
                )

        try:
            for number in range(1, given.rounds + 1):
                order = random.sample(hosts, len(hosts))
                with concurrent.futures.ThreadPoolExecutor(given.at_once) as pool:
                    list(pool.map(functools.partial(one, number), order))
        finally:
            # A refused or unstarted round MUST NOT release a lease it never touched.
            for name, target in started.items():
                try:
                    release_all(target)
                except Exception:  # noqa: BLE001  # The other hosts' leases MUST still be released
                    missed.append(f"{name}: its lease was NOT released")
    for line in missed:
        print(f"Not measured: {line}")
    print(f"{len(hosts)} hosts, {given.rounds} rounds, {len(missed)} not measured")
    return 1 if missed else 0


if __name__ == "__main__":
    sys.exit(main())
