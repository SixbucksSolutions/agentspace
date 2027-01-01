# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""Times a new host's first set-up with a full run's boot disk step and without it, in pairs (#0624; D230 X5 and X10,
D234 G1 to G6). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing.

The keeper runs it on the laptop, once the draft's programs are built:

    uv run scripts\live\first-setup-timing.py --out <folder> --draft <folder> [--check] [--apart 5]
        [--keep <pair>-<arm> ...] [--repository <owner>/<name>] w1 w2 w3 a1 a2 x1 x2
    uv run scripts\live\first-setup-timing.py --out <folder> --verdict

- A word is a pair: w is windows/amd64 at xl, a linux/arm64 at m, x linux/amd64 at m, and a number 1 to 9. Its two
  projects are v117-0624-<word>-raise, set up by the installed programs, and v117-0624-<word>-plain, set up by the
  draft's. Both MUST agree on --host support before they share a state file. Where they have it they name
  0624-<word>-<arm>-tests. No other project is ever touched: any other word is exit 2.
- --draft is the folder that holds the draft's programs. Each arm's lease commands are its own folder's agentspace,
  which starts the agentspace-operator beside it.
- --check does every refusal and makes nothing.
- A host is timed from just before `lease create --wait` to the answer `ready`. It counts only when its provisioning
  log holds one run that ended well, with `boot-disk raised` for raise and no boot-disk line for plain, and AWS gives
  its boot volume the speed that goes with that (G5). One that AWS had no host free for at first does not count, since
  its time holds a second try. The only AWS calls made here are two that read a volume.
- Each lease is released when its host has been measured, but for a --keep one. At its end, a Ctrl+C or a fault of its
  own included, it releases every lease of its own that is still held, but the kept ones. When it is killed outright
  or its window is closed, leases MAY stay held: release those by hand. It retires and deletes nothing.
- It writes one row a host to <out>/first-setups.csv, adding to what is there, and nothing else. The verdict is over
  every counted row of that file. It prints and writes no ID, address, profile path or program's error text.

Exit 0: every host counted and every verdict given. 1: something was not measured, or a verdict is open, each named.
2: refused before anything was done.
"""

import argparse
import concurrent.futures
import csv
import datetime
import importlib.util
import json
import os
import pathlib
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
from collections.abc import Callable, Sequence
from types import ModuleType
from typing import Any, NoReturn, TypeGuard

WINDOWS = os.name == "nt"
END = ".exe" if WINDOWS else ""
AWS_EXE = r"C:\Program Files\Amazon\AWSCLIV2\aws.exe"
SYSTEMS = {"w": ("windows/amd64", "xl"), "a": ("linux/arm64", "m"), "x": ("linux/amd64", "m")}
LETTERS = {platform: letter for letter, (platform, _) in SYSTEMS.items()}
ARMS = ("raise", "plain")
WORD = re.compile(r"[wax][1-9]")
KEEP = re.compile(r"([wax][1-9])-(raise|plain)")
PROJECT = re.compile(r"v117-0624-[wax][1-9]-(?:raise|plain)")
REPOSITORY = re.compile(r"[A-Za-z0-9](?:[A-Za-z0-9-]{0,37}[A-Za-z0-9])?/[A-Za-z0-9._-]{1,100}")
ROOT_DEVICE = "/dev/sda1"
# gp3's own speed, which the plain arm's boot volume is to have.
LEAST_IOPS, LEAST_MBPS = 3000, 125
CODES = (
    "internal",
    "usage",
    "invalid_value",
    "out_of_range",
    "not_found",
    "invalid_state",
    "sign_in_expired",
    "unknown_project",
)
REASONS = (
    "no_capacity",
    "unsupported_platform",
    "unsupported_size",
    "unsupported_profile",
    "unsupported_disk",
    "plan_too_large",
)
# A test's seams alone: how long a host is waited for, what the pauses are multiplied by, and where the installed
# programs are.
LIMIT = float(os.environ.get("FIRST_SETUP_LIMIT") or 1800)
PAUSE = float(os.environ.get("FIRST_SETUP_PAUSE") or 1)

# The parts of a set-up that a Windows host alone has. Its parts run side by side.
WINDOWS_PARTS = {"powershell-7", "git", "uv", "claude-code", "node", "gh", "cloudwatch", "tools"}
STEPS = [
    "deploy_s",
    "start_s",
    "boot_disk_s",
    "sync_s",
    "bootstrap_s",
    "gpu_s",
    "resync_s",
    "record_s",
    "place_s",
    "run_s",
]
COLUMNS = [
    "pair",
    "system",
    "arm",
    "project",
    "first_of_pair",
    "started",
    "ready_s",
    *STEPS,
    "volume_iops",
    "volume_mbps",
    "target_iops",
    "target_mbps",
    "counted",
    "why",
    "note",
]


class Refused(Exception):
    """Why nothing is done, with words that hold nothing private."""


class Missed(Exception):
    """Why a step was not done, with words that hold nothing private."""


class Stopped(Exception):
    """The run is being stopped."""


# A line of a provisioning log: its time, step, outcome and fields.
Line = tuple[datetime.datetime, str, str, dict[str, str]]
# A row of first-setups.csv as it is written.
Row = dict[str, int | str]


def is_list(value: object) -> TypeGuard[list[Any]]:
    return isinstance(value, list)


def is_object(value: object) -> TypeGuard[dict[str, Any]]:
    """A JSON object, whose names are all text."""
    return isinstance(value, dict)


STOP = threading.Event()


def clock() -> str:
    """The time now, as a person reads it."""
    now = datetime.datetime.now().astimezone()
    return f"{now.hour % 12 or 12}:{now.minute:02}{'am' if now.hour < 12 else 'pm'}"


SAYING = threading.Lock()


def say(line: str) -> None:
    with SAYING:
        print(line, flush=True)


def home() -> pathlib.Path:
    return pathlib.Path(os.path.expanduser("~"))


def installed() -> pathlib.Path:
    return pathlib.Path(os.environ.get("FIRST_SETUP_BIN") or home() / ".agentspace" / "bin")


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


def run(arguments: Sequence[object], seconds: float, words: str, stoppable: bool = True) -> tuple[int, str, str]:
    """One program, to its end. It is ended, by its handle, when its time is up or the run is being stopped."""
    if stoppable and STOP.is_set():
        raise Stopped
    # In a group of its own, so that Ctrl+C reaches this script alone, which then ends what it started.
    group: dict[str, Any] = (  # Popen's options, which differ by system.
        {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP}
        if sys.platform == "win32"
        else {"start_new_session": True}
    )
    env = dict(os.environ, AWS_PAGER="", AWS_CLI_OUTPUT_ENCODING="UTF-8")
    try:
        child = subprocess.Popen(
            [str(a) for a in arguments],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            text=True,
            encoding="utf-8",
            errors="replace",
            **group,
        )
    except OSError:
        raise Missed(f"{words}: the program could not be started") from None
    end = time.monotonic() + seconds
    try:
        while True:
            try:
                out, err = child.communicate(timeout=0.2)
                return child.returncode, out, err
            except subprocess.TimeoutExpired:
                if stoppable and STOP.is_set():
                    raise Stopped from None
                if time.monotonic() >= end:
                    raise Missed(f"{words}: no end in {round(seconds)} s") from None
    finally:
        if child.poll() is None:
            child.kill()
            try:
                child.communicate(timeout=30)
            except subprocess.TimeoutExpired:
                pass


def failure(words: str, code: int, err: str) -> Missed:
    """A failed command, by its exit code and the contract's error code alone."""
    for line in err.splitlines():
        try:
            told = json.loads(line)["code"]
        except ValueError, KeyError, TypeError:
            continue
        if told in CODES:
            return Missed(f"{words}: exit {code}, {told}")
    return Missed(f"{words}: exit {code}")


def program(folder: pathlib.Path, name: str) -> pathlib.Path:
    return folder / f"{name}{END}"


def lease(folder: pathlib.Path, arguments: list[str], seconds: float, stoppable: bool = True) -> dict[str, Any]:
    words = f"lease {arguments[0]}"
    code, out, err = run([program(folder, "agentspace"), "lease", *arguments], seconds, words, stoppable)
    if code != 0:
        raise failure(words, code, err)
    try:
        answer: Any = json.loads(out)
        if not is_object(answer):
            raise ValueError  # It is caught below, with what json.loads raises
    except ValueError:
        raise Missed(f"{words}: its answer is no JSON object") from None
    return answer


class Host:
    """One host of a pair."""

    def __init__(self, word: str, arm: str, folder: pathlib.Path, keep: bool, first: bool, named: bool) -> None:
        self.word, self.arm, self.folder, self.keep, self.first = word, arm, folder, keep, first
        self.platform, self.size = SYSTEMS[word[0]]
        self.project = f"v117-0624-{word}-{arm}"
        if not PROJECT.fullmatch(self.project):
            raise Refused("A project's name is not of this test's form")
        self.name = f"{word}-{arm}"
        self.target = fleet.Target(self.project, self.platform, f"0624-{self.name}-tests" if named else "")
        self.log = home() / ".agentspace" / "hosts" / self.target.key / "provision.log"
        self.lease_asked = False
        self.ready = False
        self.released = False
        self.done = False
        self.counted = False


# ---------------------------------------------------------------------------------------------------------
# What is read on the laptop
# ---------------------------------------------------------------------------------------------------------


def read_shared(path: pathlib.Path) -> bytes:
    """A file's bytes, opened so that the programs that replace it are never held back (docs/state.md)."""
    if sys.platform != "win32":
        return path.read_bytes()
    import ctypes
    import msvcrt
    from ctypes import wintypes

    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.argtypes = [
        wintypes.LPCWSTR,
        wintypes.DWORD,
        wintypes.DWORD,
        wintypes.LPVOID,
        wintypes.DWORD,
        wintypes.DWORD,
        wintypes.HANDLE,
    ]
    kernel.CreateFileW.restype = wintypes.HANDLE
    # Read access; read, write and delete sharing; an existing file.
    handle = kernel.CreateFileW(str(path), 0x80000000, 7, None, 3, 0x80, None)
    if handle == wintypes.HANDLE(-1).value:
        raise ctypes.WinError(ctypes.get_last_error())
    with os.fdopen(msvcrt.open_osfhandle(handle, os.O_RDONLY), "rb") as file:
        return file.read()


def listed(name: str, member: str) -> list[dict[str, Any]]:
    """The array `member` of the state file `name`, empty when there is no file."""
    path = home() / ".agentspace" / name
    for attempt in range(5):
        try:
            items: Any = json.loads(read_shared(path).decode("utf-8"))[member]
            if not is_list(items) or not all(is_object(item) for item in items):
                raise ValueError
            return items
        except FileNotFoundError:
            return []
        except OSError, ValueError, KeyError, TypeError:
            if attempt < 4:
                time.sleep(0.2)
    raise Missed(f"{name} could not be read")


def host_record(host: Host) -> dict[str, Any] | None:
    for record in listed("hosts.json", "hosts"):
        if host.target.matches(record, record=True):
            return record
    return None


def read_log(path: pathlib.Path) -> list[Line]:
    """The lines of a provisioning log, each as (time, step, outcome, fields)."""
    try:
        text = read_shared(path).decode("utf-8", errors="replace")
    except OSError:
        return []
    lines: list[Line] = []
    for line in text.split("\n")[:-1]:  # A line that has no LF yet is not whole.
        parts = line.split(" reason=", 1)[0].split()
        if len(parts) < 3:
            continue
        try:
            at = datetime.datetime.strptime(parts[0], "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.UTC)
        except ValueError:
            continue
        fields = dict(part.split("=", 1) for part in parts[3:] if "=" in part)
        lines.append((at, parts[1], parts[2].rstrip(";"), fields))
    return lines


def step_times(lines: list[Line]) -> Row:
    """Each step's seconds, from the line before it, in whole seconds as the log has them.

    From v1.19 a full run writes `setup` lines where it wrote `sync`, `bootstrap` and `resync` ones before (#0647,
    #0652). A part written twice, as after a lost connection, counts where it was last done.
    - A Linux host's parts come one after another: `patch` ends sync_s, `bootstrap` ends bootstrap_s, and `setup done`
      ends resync_s.
    - A Windows host's overlap, so its log cannot tell the three apart, and sync_s, bootstrap_s and resync_s are empty.
      Its gpu_s, or its record_s when it has no GPU, counts from `setup done`."""
    first: dict[tuple[str, str], datetime.datetime] = {}
    part: dict[str | None, datetime.datetime] = {}
    for when, step, outcome, fields in lines:
        first.setdefault((step, outcome), when)
        if (step, outcome) == ("setup", "part"):
            part[fields.get("name")] = when

    def at(step: str, *outcomes: str) -> datetime.datetime | None:
        found = [first[(step, outcome)] for outcome in outcomes if (step, outcome) in first]
        return min(found) if found else None

    def took(since: datetime.datetime | None, until: datetime.datetime | None) -> int | str:
        return "" if since is None or until is None else round((until - since).total_seconds())

    begun, deployed, started = at("run", "begun"), at("deploy", "done"), at("start", "done")
    boot = at("boot-disk", "raised", "failed")
    synced, strapped = at("sync", "done"), at("bootstrap", "done")
    gpu, resynced = at("gpu", "done", "failed"), at("resync", "done", "failed")
    # What the GPU step, and the record's, come after.
    before_gpu, before_record = strapped, resynced
    if at("setup", "begun"):
        before_gpu = at("setup", "done")
        before_record = gpu or before_gpu
        synced, strapped, resynced = part.get("patch"), part.get("bootstrap"), before_gpu
        if WINDOWS_PARTS & part.keys():
            synced = strapped = resynced = None
    recorded, placed = at("record", "done"), at("place", "done")
    return {
        "deploy_s": took(begun, deployed),
        "start_s": took(deployed, started),
        "boot_disk_s": took(started, boot),
        "sync_s": took(boot or started, synced),
        "bootstrap_s": took(synced, strapped),
        "gpu_s": took(before_gpu, gpu) if at("gpu", "begun") else "none",
        "resync_s": took(gpu or strapped, resynced),
        "record_s": took(before_record, recorded),
        "place_s": took(recorded, placed),
        "run_s": took(begun, at("run", "done")),
    }


def failed_step(lines: list[Line]) -> str | None:
    """The first step that failed or was refused, by its name alone."""
    for _, step, outcome, _ in lines:
        if outcome in ("failed", "refused") and step not in (
            "resync",
            "boot-disk",
            "note",
            "quick",
            "tailscale",
            "place",
            "success",
            "name",
        ):
            name = step if re.fullmatch(r"[a-z-]{1,20}", step) else "another"
            if name == "deploy":
                return f"its log says the deploy step {outcome}; a stack that AWS refuses is a finding about v1.16 (G6)"
            return f"its log says the {name} step {outcome}"
    return None


def log_problems(host: Host, lines: list[Line]) -> list[str]:
    """What of G5 the log does not show."""

    def count(step: str, outcome: str) -> int:
        return sum(1 for line in lines if line[1] == step and line[2] == outcome)

    problems: list[str] = []
    if count("run", "begun") != 1 or count("run", "done") != 1 or count("run", "failed"):
        problems.append(f"the log does not hold exactly one run that ended well (runs begun: {count('run', 'begun')})")
    if any(line[1] == "quick" for line in lines):
        problems.append("the log shows a quick start, so this was not a first set-up")
    if any(line[2] == "full" for line in lines):
        problems.append("AWS had no host free at first, so its time holds a second try")
    boot = [line for line in lines if line[1] == "boot-disk"]
    if host.arm == "plain" and boot:
        problems.append("the log has a boot-disk line, so an operator that raises the disk ran")
    if host.arm == "raise":
        if len(boot) != 1 or boot[0][2] != "raised":
            problems.append("the log does not have one `boot-disk raised` line")
        elif asked(boot[0]) is None:
            problems.append("the `boot-disk raised` line does not ask for more than 3000 IOPS and 125 MiB/s")
    return problems


def asked(line: Line) -> tuple[int, int] | None:
    """The IOPS and MiB/s that a `boot-disk raised` line says it asked for, when both are more than gp3's own."""
    try:
        iops, mbps = int(line[3]["iops"]), int(line[3]["mbps"])
    except KeyError, ValueError:
        return None
    return (iops, mbps) if iops > LEAST_IOPS and mbps > LEAST_MBPS else None


def aws_program() -> str | None:
    named = os.environ.get("AGENTSPACE_AWS_CMD", "")
    if named.strip():
        return named if os.path.isfile(named) else None
    if WINDOWS and os.path.isfile(AWS_EXE):
        return AWS_EXE
    return shutil.which("aws")


def volume_figures(host: Host, lines: list[Line]) -> tuple[Row, list[str]]:
    """AWS's own word on the boot volume: its figures, and what is wrong with them for this arm."""
    record = host_record(host) or {}
    instance, region = record.get("instance_id"), record.get("region", "us-east-2")
    if not isinstance(instance, str) or not re.fullmatch(r"i-[0-9a-f]{8,17}", instance):
        raise Missed("hosts.json holds no instance for it")
    if not isinstance(region, str) or not re.fullmatch(r"[a-z]{2}(-[a-z]+)+-[0-9]+", region):
        raise Missed("hosts.json holds no region that can be used")

    def ask(operation: str, member: str, *filters: str) -> list[dict[str, Any]]:
        words = f"ec2 {operation}"
        code, out, _ = run(
            [aws_program(), "ec2", operation, "--region", region, "--output", "json", "--filters", *filters], 120, words
        )
        if code != 0:
            raise Missed(f"{words}: exit {code}")
        try:
            items: Any = json.loads(out)[member]
            if not is_list(items) or not all(is_object(item) for item in items):
                raise ValueError
        except ValueError, KeyError, TypeError:
            raise Missed(f"{words}: its answer is not of the form expected") from None
        return items

    volumes = ask(
        "describe-volumes",
        "Volumes",
        f"Name=attachment.instance-id,Values={instance}",
        f"Name=attachment.device,Values={ROOT_DEVICE}",
    )
    if len(volumes) != 1:
        raise Missed(f"AWS gives {len(volumes)} boot volumes, not one")
    volume, iops, mbps = volumes[0].get("VolumeId"), volumes[0].get("Iops"), volumes[0].get("Throughput")
    if not isinstance(volume, str) or not re.fullmatch(r"vol-[0-9a-f]{8,17}", volume):
        raise Missed("AWS's answer names no volume")
    if volumes[0].get("VolumeType") != "gp3" or type(iops) is not int or type(mbps) is not int:
        raise Missed("AWS's answer is not a gp3 volume with its figures")
    changes = [
        change
        for change in ask("describe-volumes-modifications", "VolumesModifications", f"Name=volume-id,Values={volume}")
        if change.get("ModificationState") != "failed"
    ]
    targets = [
        max((c[key] for c in changes if type(c.get(key)) is int), default=None)
        for key in ("TargetIops", "TargetThroughput")
    ]
    figures: Row = {
        "volume_iops": iops,
        "volume_mbps": mbps,
        "target_iops": "" if targets[0] is None else targets[0],
        "target_mbps": "" if targets[1] is None else targets[1],
    }
    most = (max(iops, targets[0] or 0), max(mbps, targets[1] or 0))
    problems: list[str] = []
    if host.arm == "plain":
        if (iops, mbps) != (LEAST_IOPS, LEAST_MBPS):
            problems.append(f"AWS gives its boot volume {iops} IOPS and {mbps} MiB/s, not 3000 and 125")
        elif most != (LEAST_IOPS, LEAST_MBPS):
            problems.append("AWS has a change of its boot volume to more than 3000 and 125 under way")
    else:
        lines_asked = [asked(line) for line in lines if line[1] == "boot-disk" and line[2] == "raised"]
        wanted = lines_asked[0] if lines_asked and lines_asked[0] else (LEAST_IOPS + 1, LEAST_MBPS + 1)
        if most[0] < wanted[0] or most[1] < wanted[1]:
            problems.append(
                f"AWS has its boot volume at, or changing to, {most[0]} IOPS and {most[1]} MiB/s, "
                "which is less than the raise asks"
            )
    return figures, problems


# ---------------------------------------------------------------------------------------------------------
# One host
# ---------------------------------------------------------------------------------------------------------


def wait_ready(host: Host, begun: float) -> str | None:
    """`lease create --wait`, then `lease get --wait` until the limit. The lease's ID, once it is ready."""
    arguments = [
        "create",
        "--project",
        host.project,
        *(
            ["--host", host.target.hostname, "--for", "agentspace", "--label", f"0624-{host.name}"]
            if host.target.hostname
            else []
        ),
        "--platform",
        host.platform,
        "--size",
        host.size,
        "--ttl",
        "2h",
        "--wait",
    ]
    host.lease_asked = True
    last = time.monotonic()
    answer = lease(host.folder, arguments, LIMIT + 60)
    identity = answer.get("id")
    while True:
        state = answer.get("state")
        if state in ("pending", "ready") and not host.target.matches(answer):
            raise Missed("the lease answer belongs to a different host")
        if state == "ready":
            return identity
        if state != "pending":
            reasons: Any = answer.get("reasons")
            codes = [r.get("code") for r in reasons if is_object(r)] if is_list(reasons) else []
            told = ", ".join(code for code in codes if code in REASONS)
            state = state if state in ("unsatisfiable", "released", "expired") else "in a state not expected"
            raise Missed(f"the lease is {state}{': ' + told if told else ''}")
        if not isinstance(identity, str):
            raise Missed("the lease is pending and its answer names no lease")
        # An answer that came early is not asked for again at once.
        if time.monotonic() - last < 30 * PAUSE and STOP.wait(30 * PAUSE):
            raise Stopped
        left = begun + LIMIT - time.monotonic()
        if left <= 0:
            raise Missed(f"not ready within {round(LIMIT / 60)} minutes")
        last = time.monotonic()
        try:
            answer = lease(host.folder, ["get", identity, "--wait"], left)
        except Missed:
            if time.monotonic() >= begun + LIMIT:
                raise Missed(f"not ready within {round(LIMIT / 60)} minutes") from None
            raise


def ended_log(host: Host) -> list[Line]:
    """The host's log, once its run has written its end, which comes a moment after the lease is ready."""
    end = time.monotonic() + 120 * PAUSE
    while True:
        lines = read_log(host.log)
        if any(line[1] == "run" and line[2] in ("done", "failed") for line in lines) or time.monotonic() >= end:
            return lines
        if STOP.wait(PAUSE):
            raise Stopped


def release(host: Host, identity: str | None = None, stoppable: bool = True) -> None:
    """Releases the host's leases that are still held. Its project is one of this test's own."""
    if not PROJECT.fullmatch(host.project):
        raise Missed("not a project of this test")
    history: list[str] = []
    if not identity:
        code, out, _ = run(
            [program(host.folder, "agentspace"), "lease", "list", "--help"], 120, "lease list --help", stoppable
        )
        if code != 0 or "--project" not in out:
            raise Missed("The help of lease list could not be read")
        if "--all" in out.split():
            history.append("--all")
    held = (
        [identity]
        if identity
        else [
            one["id"]
            for one in lease(host.folder, ["list", "--project", host.project, *history], 300, stoppable).get(
                "leases", []
            )
            if host.target.matches(one) and one.get("state") in ("ready", "pending", "expired")
        ]
    )
    for one in held:
        lease(host.folder, ["release", one], 300, stoppable)
    host.released = True


def measure(host: Host, delay: float, write: Callable[[Row], None]) -> None:
    if STOP.wait(delay):
        return
    row: Row = dict.fromkeys(COLUMNS, "")
    row.update(
        pair=host.word,
        system=host.platform,
        arm=host.arm,
        project=host.project,
        first_of_pair="yes" if host.first else "no",
        started=datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
    )
    problems: list[str] = []
    notes: list[str] = []
    identity: str | None = None
    try:
        say(f"{clock()}  {host.name}  started")
        begun = time.monotonic()
        identity = wait_ready(host, begun)
        row["ready_s"] = f"{time.monotonic() - begun:.1f}"
        host.ready = True
        say(f"{clock()}  {host.name}  ready in {row['ready_s']} s")
        lines = ended_log(host)
        problems += log_problems(host, lines)
        figures, wrong = volume_figures(host, lines)
        row.update(figures)
        problems += wrong
    except Missed as why:
        problems.append(str(why))
    except Stopped:
        problems.append("stopped before it was measured")
    except Exception as why:  # noqa: BLE001  # Its text could hold an ID or a path: its kind alone is told
        problems.append(f"stopped on {type(why).__name__}")
    try:
        lines = read_log(host.log)
        row.update(step_times(lines))
        step = failed_step(lines)
        if step:
            problems.append(step)
        if any(line[1:3] == ("resync", "failed") for line in lines):
            notes.append("the resync failed")
    except Exception as why:  # noqa: BLE001  # The row MUST still be written
        problems.append(f"its log could not be used: {type(why).__name__}")
    if not host.keep and host.lease_asked and not STOP.is_set():
        try:
            release(host, identity if isinstance(identity, str) else None)
        except Stopped:
            pass  # The end of the run releases it.
        except Exception as why:  # noqa: BLE001  # The row MUST still be written, and the release is tried again
            notes.append("its release failed, and is tried again at the end")
            say(f"{clock()}  {host.name}  release not done: {why if isinstance(why, Missed) else type(why).__name__}")
    host.counted = not problems
    row.update(counted="yes" if host.counted else "no", why="; ".join(problems), note="; ".join(dict.fromkeys(notes)))
    write(row)
    host.done = True
    say(
        f"{clock()}  {host.name}  {'counts' if host.counted else 'does not count: ' + str(row['why'])}"
        f"{'  (' + str(row['note']) + ')' if row['note'] else ''}"
    )


# ---------------------------------------------------------------------------------------------------------
# The verdict
# ---------------------------------------------------------------------------------------------------------


def read_rows(path: pathlib.Path) -> list[dict[str, str]]:
    with open(path, newline="", encoding="utf-8") as file:
        table = csv.DictReader(file)
        if table.fieldnames != COLUMNS:
            raise Refused("first-setups.csv does not have this script's columns")
        return list(table)


def next_pair(rows: list[dict[str, str]], platform: str) -> str | None:
    used = {row["pair"] for row in rows}
    return next((f"{LETTERS[platform]}{n}" for n in range(1, 10) if f"{LETTERS[platform]}{n}" not in used), None)


def judge(rows: list[dict[str, str]], platform: str) -> dict[str, Any]:
    """One system's figures and verdict. Times are kept in whole tenths, so that 10% is exactly 10%."""
    times = {
        arm: [
            max(1, round(float(row["ready_s"]) * 10))
            for row in rows
            if row["system"] == platform and row["arm"] == arm and row["counted"] == "yes"
        ]
        for arm in ARMS
    }
    # A JSON document that is written: numbers, lists of numbers and texts.
    told: dict[str, Any] = {f"{arm}_times_s": [t / 10 for t in times[arm]] for arm in ARMS}
    for arm in ARMS:
        if times[arm]:
            told[f"{arm}_mean_s"] = round(sum(times[arm]) / len(times[arm]) / 10, 1)
            told[f"{arm}_spread_percent"] = round((max(times[arm]) / min(times[arm]) - 1) * 100, 1)
    raised, plain = times["raise"], times["plain"]
    if raised and plain:
        told["plain_over_raise_percent"] = round(sum(plain) * len(raised) / (sum(raised) * len(plain)) * 100, 2)
    fewest = min(len(raised), len(plain))
    wide = [arm for arm in ARMS if times[arm] and max(times[arm]) * 10 > min(times[arm]) * 11]
    if fewest < 2 or (wide and fewest < 3):
        word = next_pair(rows, platform)
        why = (
            "an arm has fewer than two counted hosts"
            if fewest < 2
            else f"two hosts of the {' and '.join(wide)} arm differ by more than 10%"
        )
        told.update(
            verdict="open",
            next_pair=word,
            text=f"No verdict yet: {why}. Another pair is needed"
            + (f": {word}" if word else ", and every number of this system is used"),
        )
    elif sum(plain) * len(raised) * 10 > sum(raised) * len(plain) * 11:
        told.update(verdict="stays", text=f"Slower: the step stays for {platform}")
    else:
        told.update(verdict="goes", text="No more than 10% slower: the step goes")
    if wide and told["verdict"] != "open":
        told["text"] += f". Two hosts of the {' and '.join(wide)} arm differ by more than 10%"
    return told


def mean(values: list[int]) -> str:
    return f"{sum(values) / len(values):.0f}" if values else "-"


def print_verdict(rows: list[dict[str, str]]) -> list[str]:
    """Prints every system's verdict from every counted row. The systems whose verdict is open."""
    found: dict[str, dict[str, Any]] = {}
    say("")
    say("System         Arm    Hosts  Mean s  Spread  Times s")
    for platform, _ in SYSTEMS.values():
        if not any(row["system"] == platform for row in rows):
            continue
        told = found[platform] = judge(rows, platform)
        for arm in ARMS:
            times = told[f"{arm}_times_s"]
            spread = f"{told[f'{arm}_spread_percent']:.1f}%" if times else "-"
            say(
                f"{platform:14} {arm:6} {len(times):<6} {told.get(f'{arm}_mean_s', '-')!s:7} {spread:7} "
                f"{' '.join(f'{t:.1f}' for t in times)}".rstrip()
            )
        ratio = told.get("plain_over_raise_percent")
        if ratio is not None:
            say(f"  The plain mean is {ratio:.2f}% of the raise mean")
        say(f"  {told['text']}")
    if not found:
        say("No rows to judge")
    else:
        say("")
        say("Mean seconds of each step, from the log, in counted hosts")
        say(f"{'System':14} {'Arm':6} " + " ".join(f"{step[:-2]:>9}" for step in STEPS))
        for platform in found:
            for arm in ARMS:
                of = [
                    row for row in rows if row["system"] == platform and row["arm"] == arm and row["counted"] == "yes"
                ]
                say(
                    f"{platform:14} {arm:6} "
                    + " ".join(
                        f"{mean([int(row[step]) for row in of if row[step].lstrip('-').isdigit()]):>9}"
                        for step in STEPS
                    )
                )
    say("")
    say(
        json.dumps(
            {
                "verdicts": {
                    platform: {key: value for key, value in told.items() if key != "text"}
                    for platform, told in found.items()
                }
            },
            separators=(",", ":"),
        )
    )
    return [platform for platform, told in found.items() if told["verdict"] == "open"] if found else ["no rows"]


# ---------------------------------------------------------------------------------------------------------
# The run
# ---------------------------------------------------------------------------------------------------------


def preflight(given: argparse.Namespace) -> list[Host]:
    """Every refusal, before anything is made. The hosts, pair by pair, and the projects to add."""
    words = given.pairs
    if not words:
        raise Refused("Give the pairs, such as w1 a1 x1")
    for word in words:
        if not WORD.fullmatch(word):
            shown = word if re.fullmatch(r"[A-Za-z0-9-]{1,16}", word) else "(not shown)"
            raise Refused(f"Not a pair of this test: {shown}. A pair is w, a or x and a number 1 to 9")
    if len(set(words)) != len(words):
        raise Refused("A pair is given twice")
    kept: set[str] = set()
    for one in given.keep:
        found = KEEP.fullmatch(one)
        if not found or found[1] not in words:
            raise Refused("--keep takes <pair>-<arm> of a pair that is given, such as w1-plain")
        kept.add(one)
    if not given.apart >= 0:
        raise Refused("--apart is a number of seconds, 0 or more")
    if given.repository and not REPOSITORY.fullmatch(given.repository):
        raise Refused("--repository is <owner>/<name>")
    if os.environ.get("AGENTSPACE_PROVISION_CMD"):
        raise Refused("AGENTSPACE_PROVISION_CMD is set, so both arms would run one operator")
    if not given.draft:
        raise Refused("Give --draft, the folder of the draft's programs")
    old, new = installed(), given.draft.resolve()
    for name in ("agentspace", "agentspace-operator"):
        if not program(old, name).is_file():
            raise Refused(f"The installed programs lack {name}{END}")
        if not program(new, name).is_file():
            raise Refused(f"--draft lacks {name}{END}")
    if not program(new, "agentspace-ssh-proxy").is_file():
        raise Refused(f"--draft lacks agentspace-ssh-proxy{END}, which its hosts are reached by")
    # The installed programs' bytes MUST NOT be read (docs/handoff-v1.0-keeper.md), so this looks at size and time. Each
    # host's own log is what shows which build set it up.
    was, now = (program(folder, "agentspace-operator").stat() for folder in (old, new))
    if new == old.resolve() or (was.st_size, was.st_mtime_ns) == (now.st_size, now.st_mtime_ns):
        raise Refused("The draft's operator has the installed one's size and time, so both arms would be alike")
    if not aws_program():
        raise Refused("The AWS CLI was not found")

    def names_hosts(folder: pathlib.Path) -> bool:
        try:
            result = run([program(folder, "agentspace"), "lease", "create", "--help"], 120, "lease create --help")
            return fleet.named(fleet.helped(*result))
        except fleet.Trouble, Missed:
            raise Refused("The help of lease create could not be read") from None

    named = names_hosts(old)
    if names_hosts(new) != named:
        raise Refused("Only one build takes --host, so the two cannot share their lease state")
    hosts: list[Host] = []
    for number, word in enumerate(words):
        order = ARMS if number % 2 == 0 else ARMS[::-1]
        hosts += [
            Host(word, arm, old if arm == "raise" else new, f"{word}-{arm}" in kept, arm == order[0], named)
            for arm in order
        ]
    try:
        records, projects = listed("hosts.json", "hosts"), listed("projects.json", "projects")
    except Missed as why:
        raise Refused(str(why)) from None
    there = sorted({h.project for h in hosts} & {r.get("project") for r in records})
    if there:
        raise Refused(f"A host is there already, and only a first set-up is measured: {', '.join(there)}")
    old_logs = [h.project for h in hosts if h.log.exists()]
    if old_logs:
        raise Refused(f"A provisioning log is there already: {', '.join(old_logs)}")
    entries = {entry.get("name"): entry for entry in projects}
    owners = {str(e["repository"]).split("/")[0].lower() for e in projects if e.get("repository")}
    for host in hosts:
        entry = entries.get(host.project)
        if entry is None:
            if not given.repository and len(owners) != 1:
                raise Refused("The project list's repositories have no one owner, so give --repository")
            continue
        approved: list[Any] = entry.get("platforms") or [{"platform": "linux/arm64"}]
        if [a.get("platform") for a in approved if is_object(a)] != [host.platform]:
            raise Refused(f"{host.project} is on the project list for other platforms")
        if given.repository and entry.get("repository") != given.repository:
            raise Refused(f"{host.project} is on the project list with another repository than --repository")
    table = given.out / "first-setups.csv"
    try:
        if table.exists():
            read_rows(table)
    except OSError, UnicodeDecodeError, csv.Error:
        raise Refused("first-setups.csv in --out could not be read") from None
    return hosts


def add_projects(hosts: list[Host], repository: str | None) -> None:
    """One at a time, before any clock. `project create` changes nothing for a project that is there."""
    for host in hosts:
        arguments = ["project", "create", host.project, "--platform", host.platform]
        if repository:
            arguments += ["--repository", repository]
        words = f"project create of {host.project}"
        # With no console, it asks for no token and never waits.
        code, _, err = run([program(installed(), "agentspace"), *arguments], 120, words)
        if code != 0:
            raise failure(words, code, err)


def interrupt(*_: object) -> NoReturn:
    raise KeyboardInterrupt


def release_at_the_end(hosts: list[Host]) -> list[Host]:
    """Releases every lease of this run that is still held, but the kept ones. The hosts it could not."""
    left: list[Host] = []
    for host in hosts:
        if host.keep or not host.lease_asked or host.released:
            continue
        try:
            release(host, stoppable=False)
            say(f"{clock()}  {host.name}  its leases are released")
        except Exception as why:  # noqa: BLE001  # The other hosts' leases MUST still be released
            left.append(host)
            say(f"{clock()}  {host.name}  NOT released: {why if isinstance(why, Missed) else type(why).__name__}")
    return left


def heartbeat(hosts: list[Host]) -> None:
    say(f"{clock()}  {sum(h.ready for h in hosts)} of {len(hosts)} hosts ready, {sum(h.done for h in hosts)} done")


def timed_run(given: argparse.Namespace, hosts: list[Host]) -> int:
    path = given.out / "first-setups.csv"
    given.out.mkdir(parents=True, exist_ok=True)
    new = not path.exists()
    lock = threading.Lock()
    interrupted = False
    broke: str | None = None
    left: list[Host] = []
    with open(path, "a", newline="", encoding="utf-8") as file:
        table = csv.DictWriter(file, COLUMNS)
        if new:
            table.writeheader()
            file.flush()

        def write(row: Row) -> None:
            with lock:
                table.writerow(row)
                file.flush()

        pool = concurrent.futures.ThreadPoolExecutor(len(hosts))
        try:
            say(f"{clock()}  Making sure {len(hosts)} projects are on the project list")
            add_projects(hosts, given.repository)
            say(f"{clock()}  Starting {len(hosts)} hosts, {given.apart:g} s apart")
            first = time.monotonic()
            waiting = {
                pool.submit(measure, host, max(0.0, first + n * given.apart - time.monotonic()), write)
                for n, host in enumerate(hosts)
            }
            beat = time.monotonic()
            while waiting:
                done, waiting = concurrent.futures.wait(waiting, timeout=0.2)
                for future in done:
                    future.result()
                if time.monotonic() - beat >= 60 * PAUSE:
                    beat = time.monotonic()
                    heartbeat(hosts)
        except KeyboardInterrupt:
            interrupted = True
        except Missed as why:
            broke = f"{why}. No host was made"
        except Exception as why:  # noqa: BLE001  # The releases and the verdict MUST still come
            broke = f"stopped on {type(why).__name__}"
        finally:
            # A second Ctrl+C does not stop the releases.
            for name in ("SIGTERM", "SIGBREAK", "SIGINT"):
                if hasattr(signal, name):
                    signal.signal(getattr(signal, name), signal.SIG_IGN)
            if interrupted or broke:
                say(f"{clock()}  Stopping: {'Ctrl+C' if interrupted else broke}")
                STOP.set()
            pool.shutdown(wait=True, cancel_futures=True)
            left = release_at_the_end(hosts)

    say("")
    unmeasured = [h for h in hosts if not h.counted]
    for host in unmeasured:
        say(f"Not measured: {host.name}")
    for host in left:
        say(f"NOT released: {host.name}, project {host.project}. Release it by hand")
    for host in hosts:
        if host.keep and host.lease_asked:
            say(f"Kept: {host.name}, project {host.project}. Its lease was not released")
    if broke:
        say(f"Stopped: {broke}")
    if any(h.lease_asked and not h.ready for h in hosts):
        say("A host that did not get ready MAY still be running: check it with agentspace-operator status")
    open_verdicts = print_verdict(read_rows(path))
    say(f"{clock()}  {len(hosts) - len(unmeasured)} of {len(hosts)} hosts of this run counted")
    return 1 if unmeasured or left or open_verdicts or interrupted or broke else 0


def main() -> int:
    given = argparse.ArgumentParser(description="Times first set-ups for #0624.", allow_abbrev=False)
    given.add_argument("pairs", nargs="*", help="Pairs, such as w1 a1 x1")
    given.add_argument("--out", required=True, type=pathlib.Path)
    given.add_argument("--draft", type=pathlib.Path, help="The folder of the draft's programs")
    given.add_argument("--apart", type=float, default=5, help="Seconds between two starts")
    given.add_argument("--keep", action="append", default=[], help="<pair>-<arm> whose lease is not released")
    given.add_argument("--repository", help="For project create, when the list's repositories have no one owner")
    given.add_argument("--check", action="store_true", help="Do every refusal and make nothing")
    given.add_argument("--verdict", action="store_true", help="Read the file and start nothing")
    given = given.parse_args()
    try:
        if given.verdict:
            try:
                rows = read_rows(given.out / "first-setups.csv")
                return 1 if print_verdict(rows) else 0
            except OSError, UnicodeDecodeError, csv.Error, ValueError, KeyError:
                raise Refused("first-setups.csv in --out could not be read") from None
        hosts = preflight(given)
        if given.check:
            for host in hosts:
                say(
                    f"Would set up {host.name}: project {host.project}, {host.platform} at {host.size}, by the "
                    f"{'installed' if host.arm == 'raise' else 'draft'} programs{', kept' if host.keep else ''}"
                )
            say(f"Every check passed for {len(hosts)} hosts. Nothing was made")
            return 0
        for name in ("SIGTERM", "SIGBREAK", "SIGINT"):
            if hasattr(signal, name):
                signal.signal(getattr(signal, name), interrupt)
        return timed_run(given, hosts)
    except Refused as why:
        say(f"Refused: {why}. Nothing was done")
        return 2
    except KeyboardInterrupt:
        say("Stopped by Ctrl+C")
        return 1
    except Exception as why:  # noqa: BLE001  # Its text could hold an ID or a path: its kind alone is told
        say(f"Stopped on {type(why).__name__}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
