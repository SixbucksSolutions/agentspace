# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The keeper's live check of self-service (#0735, D262 L4).

RFC 2119 keywords apply. Only the keeper MAY run the laptop trials, with approval
for the throwaway machines and retirement. A partial run MUST end in No.
Each laptop part runs both platforms and retires its own machines. A complete
run uses up to twelve at once. The keeper MUST reserve that capacity for it.

The architect runs the sessions part from this checkout on Linux with
--cli <Cargo debug or release binary> --evidence <new directory>. This writes
sessions.json. It tests the proposed instructions in the parent of each
empty repository. The real global file is checked separately after install.

For a full run --evidence MUST contain aws-age.json, windows-1.json,
windows-2.json, linux.json and sessions.json. Each is the responsible
runner's record of a complete check of this commit. Required fields are
part (the filename without .json), commit (full hash), time (ISO 8601 with
zone), seconds (elapsed) and verdict ("Yes" on success). The sign-in record
also has hours (age above 28), the Windows records have distinct tag strings
and times and the sessions record has claude and codex (three passes each).
"""

import argparse
import concurrent.futures
import contextlib
import datetime
import json
import math
import re
import threading
import time
from collections.abc import Callable
from pathlib import Path

from self_service_lab import (
    ARM,
    WINDOWS,
    Doc,
    Failed,
    Group,
    answer,
    create_words,
    lab,
    missing,
    over_limit,
    pair,
    require,
    size,
)

type Record = Callable[[str, float], None]


class Report:
    def __init__(self, names: list[str]) -> None:
        self.names = names
        self.rows: dict[str, float] = {}
        self.timings: dict[str, list[tuple[str, str, float]]] = {}
        self.failed = False
        self.lock = threading.Lock()

    def record(self, name: str, seconds: float) -> None:
        with self.lock:
            if name in self.rows or name not in self.names or not math.isfinite(seconds) or seconds < 0:
                self.failed = True
                return
            self.rows[name] = seconds
            print(f"{name} passed in {seconds:.2f} s", flush=True)

    def finish(self) -> int:
        if self.timings:
            print(f"{'Guest command without outer SSH or checks':52} {'Exit':10} Seconds")
            for title, calls in sorted(self.timings.items()):
                for index, (operation, status, elapsed) in enumerate(calls, 1):
                    label = f"{title} {index} {operation}"
                    print(f"{label:52} {status:10} {elapsed:.3f}")
        print(f"{'Check':40} Result  Seconds")
        for name in self.names:
            print(f"{name:40} Yes     {self.rows[name]:.2f}" if name in self.rows else f"{name:40} No")
        ok = bool(self.names) and not self.failed and len(self.names) == len(self.rows)
        print("Yes" if ok else "No", flush=True)
        return 0 if ok else 1


def restart(group: Group, record: Record) -> None:
    host = "0643-restart"
    group.make(host)
    group.connect()
    before = group.holder(host)
    then = time.monotonic()
    group.stop()
    try:
        code, out, err = group.guest(host, "--help")
        require(code == 69 and not out and "The laptop does not answer" in err, "Missing offline answer")
        record("Offline", time.monotonic() - then)
    finally:
        group.start_keeper()
    then = time.monotonic()
    require(before == group.wait(host), "Holder changed across restart")
    record("Same holder", time.monotonic() - then)


def copies(group: Group, record: Record) -> None:
    import self_service_copy

    self_service_copy.run(group, record)


OLD = "85164c9d97182b3f7cfd6b7e98f6cd7be012de77"


def resize_words(platform: str, identity: str) -> tuple[str, ...]:
    return (
        "lease",
        "resize",
        identity,
        "--size",
        size(platform, True),
        "--memory",
        "64" if platform == WINDOWS else "16",
    )


def check_change(group: Group, host: str, old: str, current: Doc) -> None:
    require(
        group.lease(old)["state"] == "released"
        and current["id"] != old
        and current["size"] == size(group.platform, True),
        "Not a replacement lease",
    )
    group.ready(host, current)
    require(group.machine(host)["InstanceType"] == kind(group.platform, True), "AWS disagrees with requested size")


def kind(platform: str, large: bool) -> str:
    if platform == WINDOWS:
        return "m8a.4xlarge" if large else "r8a.2xlarge"
    return "c9g.2xlarge" if large else "m9g.xlarge"


def lifecycle(group: Group, record: Record) -> None:
    caller, target = "0643-caller", "0643-worker"
    group.make(caller)
    group.connect()
    disk = "D" if group.platform == WINDOWS else "worker-files"
    request = f"{disk}:32"
    group.reserve(target, request)
    then = time.monotonic()
    original = group.ready(target, answer(group.guest(caller, *create_words(group.platform, target))))
    machine = group.machine(target)
    require(machine["InstanceType"] == kind(group.platform, False), "Wrong first size")
    record("Create", time.monotonic() - then)
    then = time.monotonic()
    probe = pair.guest_guard(original) + ("Write-Output Verified" if group.platform == WINDOWS else "echo Verified")
    code, out, _ = group.guest(caller, "ssh", target, pair.remote(group.platform, probe))
    require(code == 0 and out.splitlines() == ["Verified"], "Remote command failed")
    record("Command", time.monotonic() - then)
    then = time.monotonic()
    disk_lease = group.ready(
        target, answer(group.guest(caller, *create_words(group.platform, target, "--disk", request)))
    )
    volume = group.bind_disk(target, machine["InstanceId"], disk)
    require(
        disk_lease.identity != original.identity and group.lease(original.identity)["state"] == "ready",
        "First lease lost",
    )
    require(
        answer(group.guest(caller, "lease", "release", disk_lease.identity))["state"] == "released",
        "Extra lease remained",
    )
    record("Add disk", time.monotonic() - then)
    then = time.monotonic()
    current = answer(group.guest(caller, *resize_words(group.platform, original.identity), "--wait"))
    check_change(group, target, original.identity, current)
    require(group.bind_disk(target, group.machine(target)["InstanceId"], disk) == volume, "Resize lost disk")
    record("Resize", time.monotonic() - then)
    identity = current["id"]
    for verb in ("renew", "touch"):
        then = time.monotonic()
        before = group.lease(identity)
        result = answer(group.guest(caller, "lease", verb, identity))
        after = group.lease(identity)
        require(
            result["id"] == identity and result["state"] == "ready" and after["touched_at"] > before["touched_at"],
            "Proof unchanged",
        )
        if verb == "renew":
            require(
                after["expires_at"] > before["expires_at"] and result["expires_at"] == after["expires_at"],
                "Lease did not renew",
            )
        record(verb.capitalize(), time.monotonic() - then)
    then = time.monotonic()
    view = answer(group.guest(caller, "project", "show"))
    require(
        view["project"] == group.project
        and view["used"]["hosts"] == 2
        and view["used"]["disk_gib"] == 32
        and {r["host"] for r in view["hosts"] if r["state"] == "running"} == {caller, target}
        and {r["id"] for r in view["leases"]} == {r["id"] for r in group.leases() if r["state"] == "ready"}
        and view["disks"] == [{"host": target, "platform": group.platform, "name": disk, "gib": 32}]
        and view["copies"] == [],
        "Project inventory disagrees",
    )
    record("Inventory", time.monotonic() - then)
    then = time.monotonic()
    require(answer(group.guest(caller, "lease", "release", identity))["state"] == "released", "Release failed")
    group.stopped(target)
    record("Release", time.monotonic() - then)


def self_stop(group: Group, record: Record) -> None:
    host = "0643-self"
    first = group.make(host)
    group.connect()
    identity = first.identity
    for verb in ("resize", "release"):
        then = time.monotonic()
        words = resize_words(group.platform, identity) if verb == "resize" else ("lease", "release", identity)
        before = group.leases()
        denial = answer(group.guest(host, *words), 2, "usage")
        require(
            denial["field"] == "yes" and group.leases() == before and group.machine(host)["State"]["Name"] == "running",
            "Missing confirmation guard",
        )
        record(f"Refused {verb}", time.monotonic() - then)
        then = time.monotonic()
        # The machine can take this very SSH session down before the answer arrives.
        note = group.confirm(host, *words)
        until = time.monotonic() + 900
        while group.lease(identity)["state"] != "released":
            require(time.monotonic() < until, "Original lease not released")
            time.sleep(3)
        if verb == "resize":
            (replacement,) = (r for r in group.leases() if r["id"] != identity)
            while replacement["state"] == "pending":
                require(time.monotonic() < until, "Resize pending")
                time.sleep(5)
                replacement = group.lease(replacement["id"])
            check_change(group, host, identity, answer(group.cli("lease", "get", replacement["id"])))
            group.wait(host)
            identity = replacement["id"]
        else:
            group.stopped(host)
            # Only after observing the stop. A fresh lease on the same machine
            # lets us read the answer that survived a cut outer connection.
            group.make(host, large=True)
        group.outcome(host, note, identity, verb)
        record(f"Confirmed {verb}", time.monotonic() - then)


def upgrade(group: Group, record: Record) -> None:
    host = "0643-upgrade"
    group.switch_to_old(group.work)
    lease = group.make(host)
    before = group.machine(host)["InstanceId"]
    then = time.monotonic()
    with contextlib.closing(pair.Connection(lease, lease.alias)) as session:
        require(session.responds(), "Old session absent")
        group.upgrade_host(group.work, host)
        group.connect()
        require(
            session.responds()
            and group.machine(host)["InstanceId"] == before
            and answer(group.guest(host, "project", "show"))["project"] == group.project,
            "Upgrade changed the session",
        )
    record("Open session", time.monotonic() - then)


def scope(group: Group, record: Record) -> None:
    import self_service_copy as copy

    caller = "0643-other"
    owner = copy.SOURCE
    disk = "D" if group.platform == WINDOWS else "source-files"
    require(not copy.inventory(group, disk), "Unexpected copy")
    first = group.make(owner, disk + ":32")
    volume = group.bind_disk(owner, group.machine(owner)["InstanceId"], disk)
    group.other_caller(caller)
    group.connect()
    verified = None
    try:
        made = copy.copies(group, "make", disk, "--host", owner)
        copy.complete(group, disk, volume, made)
        verified = made["id"]
        before = group.snapshot(owner)
        then = time.monotonic()
        for verb in ("get", "touch", "renew", "resize", "release"):
            options = ("--size", size(group.platform)) if verb == "resize" else ()
            missing(
                group.guest(caller, "lease", verb, first.identity, *options),
                f"No lease has ID '{first.identity}'.",
                lease_id=first.identity,
            )
        (own,) = (r for r in group.leases() if r["host"] == caller)
        (listed,) = answer(group.guest(caller, "lease", "list"))["leases"]
        require(listed["id"] == own["id"] and listed["project"] == own["project"], "Foreign lease in list")
        view = answer(group.guest(caller, "project", "show"))
        require(
            view["project"] == own["project"]
            and [r["host"] for r in view["hosts"]] == [caller]
            and [r["host"] for r in view["leases"]] == [caller]
            and view["copies"] == []
            and view["disks"] == [],
            "Foreign inventory leaked",
        )
        record("Foreign lease", time.monotonic() - then)
        then = time.monotonic()
        answer(group.guest(caller, "lease", "list", "--project", group.project), 3, "not_allowed")
        answer(group.guest(caller, "--asked-by", first.host.key, "lease", "list"), 2, "usage")
        missing(
            group.guest(caller, "ssh", owner, "true"), f"No host named '{owner}' of {own['project']} has a ready lease."
        )
        # The far side's bash reads the word as options of its own and prints its settings.
        code, _, err = group.guest(caller, "ssh", caller, "-oBatchMode=yes")
        require(
            code and re.search(r"bash(\.exe)?: -M: invalid option|-oBatchMode=yes: command not found", err),
            "Missing remote option refusal",
        )
        record("Foreign host", time.monotonic() - then)
        then = time.monotonic()
        require(answer(group.guest(caller, "copy", "list")) == {"copies": []}, "Copy visible outside project")
        missing(
            group.guest(caller, "copy", "make", disk, "--host", owner),
            "No such data disk belongs to this project's host.",
        )
        missing(group.guest(caller, "copy", "delete", verified, "--yes"), "No such copy belongs to this project.")
        request = create_words(group.platform, caller, "--disk", f"{disk}:from={verified}")
        denial = answer(group.guest(caller, *request), 2, "invalid_value")
        require(denial["field"] == "disk" and "No such copy" in denial["message"], "Wrong refusal of foreign copy")
        (snapshot,) = copy.inventory(group, disk, volume)
        require(
            snapshot["SnapshotId"] == verified and snapshot["State"] == "completed" and before == group.snapshot(owner),
            "Foreign state changed",
        )
        record("Foreign copy", time.monotonic() - then)
    finally:
        copy.cleanup(group, disk, volume, verified)


def drift(group: Group, record: Record) -> None:
    host = "0643-machine"
    larger, smaller = kind(group.platform, True), kind(group.platform, False)
    lease = group.make(host, large=True)
    then = time.monotonic()
    require(lease.call("release")["state"] == "released", "First lease not released")
    group.stopped(host)
    group.move_type(host, larger, smaller, False)
    held = group.make(host, large=True)
    require(group.machine(host)["InstanceType"] == larger, "Stopped machine was not put right")
    record("Stopped", time.monotonic() - then)
    then = time.monotonic()
    group.move_type(host, larger, smaller, True)
    result = answer(group.cli(*create_words(group.platform, host, large=True), "--project", group.project))
    require(
        result["state"] == "unsatisfiable"
        and result["reasons"][0]["code"] == "no_capacity"
        and group.lease(held.identity)["state"] == "ready"
        and group.machine(host)["InstanceType"] == smaller,
        "Held machine was judged by the recorded type",
    )
    record("Held", time.monotonic() - then)


def questions(group: Group, expected: list[str]) -> None:
    """Wait for the keeper to drain the questions, then count whole log lines, including duplicates."""
    until = time.monotonic() + 180
    while True:
        data = json.loads((group.state / "limit-requests.json").read_bytes())[group.project]
        if not data["pending"]:
            break
        require(time.monotonic() < until, "Limit log not drained")
        time.sleep(3)
    lines = (group.state / "attention.log").read_text(encoding="utf-8")
    pattern = rf"^\S+ limit project={re.escape(group.project)} request=\d+ (.+)$"
    require(sorted(re.findall(pattern, lines, re.MULTILINE)) == sorted(expected), "Missing or repeated limit question")


def limits(group: Group, record: Record) -> None:
    import self_service_copy as copy

    caller, target = copy.SOURCE, "0643-limit-worker"
    win = group.platform == WINDOWS
    disk = "D" if win else "source-files"
    current = size(group.platform)
    group.reserve(target, None)
    group.reserve(caller, disk + ":32")
    first = group.ready(caller, answer(group.cli(*create_words(group.platform, caller), "--project", group.project)))
    group.connect()
    require(not copy.inventory(group, disk), "Unexpected copy")
    cases = [
        ("most_hosts", "1", "2", create_words(group.platform, target)),
        ("largest_size", "m" if win else "s", current, create_words(group.platform, caller)),
        ("most_disk_gib", "31", "32", create_words(group.platform, caller, "--disk", disk + ":32")),
        ("most_copies", "0", "1", ("copy", "make", disk, "--host", caller)),
    ]
    if win:
        cases.insert(0, ("gpus", "l4", "l40s", create_words(WINDOWS, caller, "--gpu", "l40s", large=True)))
    expected: list[str] = []
    volume = None
    for key, low, ask, words in cases:
        then = time.monotonic()
        flag = "--" + key.replace("_", "-")
        if key == "gpus":
            require(group.limits()["gpus"] == ["l4"], "Unexpected GPU default")
        else:
            group.limits(flag, low)
        before = group.snapshot(caller)
        with contextlib.ExitStack() as cleanup:
            if key == "most_copies":
                if not volume:
                    raise Failed("Missing disk")
                cleanup.callback(copy.cleanup, group, disk, volume, None)
            for _ in range(2):
                reply = group.guest(caller, *words)
                if key == "most_copies":
                    denial = answer(reply, 3, "over_limit")
                    require(f"exceeds {key}." in denial["message"], "Wrong copy limit")
                    require(not copy.inventory(group, disk), "A copy was made")
                else:
                    over_limit(answer(reply), key)
                if key == "most_hosts":
                    group.untouched(target)
            require(before == group.snapshot(caller), "Refusal changed a live resource")
            expected.append(f"{key} asked={ask} limit={low}")
            group.limits(flag, "l4,l40s" if key == "gpus" else ask)
            if key == "most_copies":
                if not volume:
                    raise Failed("Disk went missing before copy")
                made = copy.copies(group, *words[1:])
                copy.complete(group, disk, volume, made)
        if key == "gpus":
            # Only on the held non-GPU machine. The same request now reaches placement.
            require(
                group.limits()["gpus"] == ["l4", "l40s"]
                and group.lease(first.identity)["state"] == "ready"
                and group.machine(caller)["InstanceType"] == kind(WINDOWS, False),
                "Missing held CPU host",
            )
            refused = answer(group.guest(caller, *words))
            require(
                refused["state"] == "unsatisfiable"
                and refused["reasons"][0]["code"] == "no_capacity"
                and group.snapshot(caller) == before,
                "Unexpected GPU placement",
            )
        elif key != "most_copies":
            group.ready(target if key == "most_hosts" else caller, answer(group.guest(caller, *words)))
            if key == "most_disk_gib":
                volume = group.bind_disk(caller, group.machine(caller)["InstanceId"], disk)
        record(key, time.monotonic() - then)
    then = time.monotonic()
    questions(group, expected)
    record("Attention", time.monotonic() - then)


PARTS = {
    "limits": (limits, ("most_hosts", "largest_size", "most_disk_gib", "most_copies", "Attention")),
    "scope": (scope, ("Foreign lease", "Foreign host", "Foreign copy")),
    "drift": (drift, ("Stopped", "Held")),
    "lifecycle": (lifecycle, ("Create", "Command", "Add disk", "Resize", "Renew", "Touch", "Inventory", "Release")),
    "self": (self_stop, ("Refused resize", "Confirmed resize", "Refused release", "Confirmed release")),
    "upgrade": (upgrade, ("Open session",)),
    "restart": (restart, ("Offline", "Same holder")),
    "copy": (copies, ("Pending", "Same host", "Other host", "Writer", "Copy cleanup")),
}


def failure(report: Report, title: str, exc: BaseException) -> None:
    report.failed = True
    tb = exc.__traceback__
    while tb and tb.tb_next:
        tb = tb.tb_next
    why = str(exc) if isinstance(exc, Failed) else type(exc).__name__
    print(f"{title} failed at line {tb.tb_lineno if tb else 0} ({why})", flush=True)


def trial(report: Report, work: lab.Lab, platform: str, part: str) -> None:
    title = ("Linux" if platform == ARM else "Windows") + " " + part

    def record(point: str, seconds: float) -> None:
        report.record(f"{title} {point}", seconds)

    try:
        group = Group(work, part, platform)
        try:
            PARTS[part][0](group, record)
        finally:
            then = time.monotonic()
            with report.lock:
                report.timings[title] = group.timings
            left = group.close()
            for item in left:
                print(f"Left for keeper — {item}", flush=True)
            require(not left, "Cleanup incomplete")
            record("Cleanup", time.monotonic() - then)
    except Exception as exc:  # noqa: BLE001  # Report a failed row without printing private error text.
        failure(report, title, exc)


EXTERNAL = ("aws-age", "windows-1", "windows-2", "linux", "sessions")


def receipts(report: Report, folder: Path, commit: str, parts: tuple[str, ...] = EXTERNAL) -> None:
    """The keeper and architect own the independent runs. Never infer them from the host trials."""
    first: datetime.datetime | None = None
    first_tag = ""
    for part in parts:
        try:
            doc = json.loads((folder / f"{part}.json").read_bytes())
            stamp = datetime.datetime.fromisoformat(doc["time"])
            require(stamp.tzinfo and stamp <= datetime.datetime.now(datetime.UTC), "Invalid evidence time")
            require(doc["part"] == part and doc["commit"] == commit and doc["verdict"] == "Yes", "Wrong run or verdict")
            elapsed = doc["seconds"]
            require(type(elapsed) in (float, int) and 0 < elapsed < math.inf, "Invalid duration")
            if part == "aws-age":
                require(type(doc["hours"]) in (float, int) and 28 < doc["hours"] < math.inf, "Sign-in too young")
            if part.startswith("windows-"):
                require(isinstance(doc["tag"], str) and doc["tag"].strip(), "Missing Windows run tag")
            if part == "windows-1":
                first_tag = doc["tag"].strip()
                first = stamp
            if part == "windows-2":
                require(stamp != first and first_tag != doc["tag"].strip(), "Duplicate Windows run")
            if part == "sessions":
                require(doc["claude"] == doc["codex"] == 3, "Missing agent trial")
            report.record(part, elapsed)
        except (OSError, ValueError, KeyError, TypeError, Failed, OverflowError) as exc:
            failure(report, part, exc)


def points() -> list[str]:
    return [
        f"{system} {part} {point}"
        for part, (_, names) in PARTS.items()
        for system in ("Linux", "Windows")
        for point in (*names, *(["gpus"] if part == "limits" and system == "Windows" else []), "Cleanup")
    ]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--commit", required=True, help="Full pushed hash for the programs and evidence")
    parser.add_argument(
        "--part", choices=[*PARTS, "sessions"], help="Run one trial. Only a complete laptop run can pass L4."
    )
    parser.add_argument("--evidence", type=Path, help="Directory with the five results listed above")
    parser.add_argument("--cli", type=Path, help="Local Cargo build for the architect's session trial")
    args = parser.parse_args()
    report = Report([*points(), *EXTERNAL])
    try:
        require(re.fullmatch("[0-9a-f]{40}", args.commit), "Expected a full commit")
        if args.part == "sessions":
            from self_service_sessions import sessions

            require(args.evidence and args.cli, "Sessions requires --cli and --evidence")
            sessions(args.commit, args.cli, args.evidence)
            receipts(report, args.evidence, args.commit, ("sessions",))
            return report.finish()
        parts = [args.part] if args.part else list(PARTS)
        work = lab.Lab(args.commit, OLD if "upgrade" in parts else None)
        # A trial reserves one or two hosts. The next wave waits for verified
        # retirement, including when one of the checks itself failed.
        jobs = [(platform, part) for part in parts for platform in (ARM, WINDOWS)]
        with concurrent.futures.ThreadPoolExecutor(6) as pool:
            for start in range(0, len(jobs), 6):
                runs = [pool.submit(trial, report, work, platform, part) for platform, part in jobs[start : start + 6]]
                for run in runs:
                    run.result()
                require(
                    sum(key.endswith(" Cleanup") for key in report.rows) == min(len(jobs), start + 6),
                    "Unverified cleanup, no more hosts will be started",
                )
        if args.evidence:
            receipts(report, args.evidence, args.commit)
    except Exception as exc:  # noqa: BLE001  # Report setup failure without exposing machine identifiers.
        failure(report, "Setup", exc)
    return report.finish()


if __name__ == "__main__":
    raise SystemExit(main())
