# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The keeper's live check for #0746, D266 L4. RFC 2119 keywords apply.

    uv run scripts/live/disks-end.py --dry-run
    uv run scripts/live/disks-end.py --commit <pushed SHA> --evidence <directory> --confirm 0614

Only the keeper MAY run the second command, on the laptop with the release key
and room for 24 throwaway hosts. Each has a fresh project beginning with v0614-
and its own registry and CA. Only the real point MAY name any other host and
only for disk -End -DryRun. A partial check (--part <name>) MUST end in No.

The architect supplies windows1.json, windows2.json, linux.json, check.json and skew.json
in the evidence directory, one receipt per complete run. Each has the form
{"tree": "<full git tree hash>", "passed": true}. The script checks them after
the live trials so the suites can run alongside them. A failed cleanup is a
failure of the check. The keeper MUST reconcile leftovers by reservation.

The skew receipt comes from
    cargo test -p agentspace-sync --test disks_end_skew -- --ignored
with AGENTSPACE_TEST_PROJECT a v0614- name, AGENTSPACE_TEST_REGION us-east-2,
AGENTSPACE_TEST_TREE the same full tree hash and AGENTSPACE_TEST_EVIDENCE
the path to a new skew.json. This keeps the false clock out of the product.
"""

import argparse
import concurrent.futures
import datetime
import json
import os
import re
import subprocess
import sys
import time
from collections.abc import Callable
from pathlib import Path
from typing import Any

from disks_end_files import probe
from self_service_lab import ARM, WINDOWS, Doc, Failed, Group, answer, lab, new, pair, require, size

GATES = ("windows1", "windows2", "linux", "check", "skew")
SYSTEMS = {ARM: "arm", WINDOWS: "win"}
CUTS = ("create-snapshot", "detach-volume", "delete-volume")
GONE = ("deleting", "deleted")
type Inventory = dict[str, Doc]


BUSY = "Nothing was ended: the host's provisioning lock is busy or unreadable."
# Only complete, fixed messages from the disk engine and codes from the
# error schema can leave the private home. Never copy the command's text.
END_REASONS = {
    BUSY,
    "Nothing was ended: A failed snapshot has no complete replacement.",
    "Nothing was ended: A kept disk has no volume or complete snapshot of its latest hold.",
    "Nothing was ended: A kept snapshot may belong to a later hold.",
    "Nothing was ended: A name to keep belongs only to a newer volume.",
    "Nothing was ended: A name to keep has no disk or snapshot on this host.",
    "Nothing was ended: A snapshot does not match the stopped host's volume.",
    "Nothing was ended: A snapshot records a later machine launch.",
    "Nothing was ended: A volume's attachment does not identify this host's data disk.",
    "Nothing was ended: A volume's tags do not identify a single data disk.",
    "Nothing was ended: An EC2 disk change could not be confirmed.",
    "Nothing was ended: The disk did not come from its kept snapshot.",
    "Nothing was ended: The disk end is uncertain.",
    "Nothing was ended: The disk has no stopped machine.",
    "Nothing was ended: The host's kept snapshots could not be verified.",
    "Nothing was ended: The host's machine could not be verified.",
    "Nothing was ended: The host's machine is not stopped.",
    "Nothing was ended: The host's stack could not be verified.",
    "Nothing was ended: The host's stack or region is uncertain.",
    "Nothing was ended: The host's volumes could not be verified.",
    "Nothing was ended: The machine changed during the disk checks.",
    "Nothing was ended: The machine is unknown.",
    "Nothing was ended: The names to keep disagree with a snapshot of this hold.",
    "Nothing was ended: The second clock could not be read.",
    "Nothing was ended: The two clocks are more than five minutes apart.",
    "Nothing was ended: Two volumes have the same disk name.",
    "Nothing was ended: the host record changed or could not be read.",
    "Nothing was ended: the lease file could not be read whole.",
    "Nothing was ended: the lease lock is missing.",
    "Nothing was ended: the previous hold is still ending.",
    "Nothing was ended: the provisioning lock is missing.",
    "Nothing was ended: the time could not be read.",
}
ERROR_CODES = {
    "internal",
    "usage",
    "invalid_value",
    "out_of_range",
    "not_found",
    "invalid_state",
    "sign_in_expired",
    "unknown_project",
    "over_limit",
    "not_allowed",
    "cannot_resize",
}


def detail(stderr: str) -> str:
    for line in reversed(stderr.splitlines()):
        if line in END_REASONS:
            return line
        if line.startswith("{"):
            try:
                doc: Doc = json.loads(line)
            except ValueError, RecursionError:
                continue
            code = doc.get("code") if type(doc) is dict else None
            if isinstance(code, str) and code in ERROR_CODES:
                return f"Error code {code}"
    for fragment, explanation in (
        ("Cannot write the guard's log", "Guard log write failed"),
        ("The lease state file", "Lease state read failed"),
        ("1 of 1 hosts failed.", "The guard reported one failed host"),
        ("Nothing was ended:", "Unrecognized disk refusal"),
    ):
        if fragment in stderr:
            return explanation
    return "No recognized diagnostic" if stderr.strip() else "No diagnostic"


def stamp(value: str) -> float:
    require(value.endswith("Z"), "No UTC timestamp")
    return datetime.datetime.strptime(value, "%Y-%m-%dT%H:%M:%S%z").timestamp()


def until(test: Callable[[], object], message: str, seconds: int = 900, delay: float = 4) -> None:
    deadline = time.monotonic() + seconds
    while not test():
        require(time.monotonic() < deadline, message)
        time.sleep(delay)


def scoped(project: str) -> None:
    require(re.fullmatch(r"v0614-[a-f0-9]{18}", project), "Not a fresh project of this check")


def tags(row: Doc, project: str, platform: str, host: str) -> dict[str, str]:
    scoped(project)
    values = {t["Key"]: t["Value"] for t in row["Tags"]}
    require(
        len(values) == len(row["Tags"])
        and values["agentspace-project"] == project
        and values["agentspace-platform"] == platform
        and values["agentspace-host"] == host
        and "agentspace-copy" not in values,
        "Ambiguous disk ownership",
    )
    return values


def private_command(path: Path, script: str) -> Path:
    with path.open("x", encoding="ascii", newline="\r\n") as stream:
        stream.write("@echo off\nsetlocal DisableDelayedExpansion\n" + script)
    return path


class Trial(Group):
    """One private project and one machine. The lab checks the stack against its own public CA."""

    ticket = "0614"

    def __init__(self, work: lab.Lab, platform: str, host: str) -> None:
        self.name = host
        self.first, self.second = ("D", "E") if platform == WINDOWS else ("source-files", "copied-files")
        self.known: dict[str, tuple[str, int]] = {}
        self.saved: dict[str, str] = {}
        self.expected: dict[str, object] = {}
        super().__init__(work, host, platform)

    def prepare(self) -> None:
        scoped(self.project)
        require(not self.snapshots(), "Found an existing snapshot")
        self.reserve(self.name, None)
        self.idle = private_command(self.home / "no-run.cmd", "exit /b 0\n")

    def target(self) -> Any:
        scoped(self.project)
        item = self._item(self.name)
        require(
            item.target.project == self.project
            and item.target.hostname == self.name
            and item.target.platform == self.platform
            and item.target.operator == f"{self.project}.{self.name}"
            and re.fullmatch(r"0614-(arm|win)-[a-z-]+", self.name),
            "Wrong target",
        )
        return item

    def verified(self) -> Any:
        item = self.target()
        require(self._verify(item), "No private host to check")
        return item

    def _volumes(self) -> list[Doc]:
        """Validate the original tags before the shared lab reduces them to a mapping."""
        scoped(self.project)
        rows = super()._volumes()
        for row in rows:
            tags(row, self.project, self.platform, self.name)
        return rows

    def volumes(self) -> Inventory:
        result: Inventory = {}
        scoped(self.project)
        for row in self._volumes():
            values = tags(row, self.project, self.platform, self.name)
            if row["State"] in GONE:
                continue
            name = values["agentspace-letter" if self.platform == WINDOWS else "agentspace-name"]
            require(
                name in (self.first, self.second)
                and name not in result
                and re.fullmatch("vol-[0-9a-f]{17}", row["VolumeId"]),
                "Unexpected or duplicate volume",
            )
            result[name] = row
        return result

    def snapshots(self) -> Inventory:
        scoped(self.project)
        code, out, _ = self._aws(
            "ec2",
            "describe-snapshots",
            "--owner-ids",
            "self",
            "--filters",
            f"Name=tag:agentspace-project,Values={self.project}",
        )
        require(code == 0, "Cannot inventory snapshots")
        result: Inventory = {}
        for row in json.loads(out)["Snapshots"]:
            values = tags(row, self.project, self.platform, self.name)
            identity, volume = row["SnapshotId"], row["VolumeId"]
            name = values["agentspace-kept"]
            require(
                name == self.first
                and name not in result
                and re.fullmatch("snap-[0-9a-f]{17}", identity)
                and values["agentspace-kept-volume"] == volume
                and self.known.get(volume) == (name, row["VolumeSize"])
                and stamp(values["agentspace-kept-end"]) > 0
                and row["State"] in ("pending", "completed")
                and self.saved.setdefault(identity, volume) == volume,
                "Snapshot is not an intact copy of the reserved disk",
            )
            result[name] = row
        return result

    def absent(self) -> None:
        """A dropped tag is not proof of deletion. Ask for every pinned volume again by identity."""
        require(self.known, "No previous volumes to check")
        status, out, _ = self._aws(
            "ec2", "describe-volumes", "--filters", "Name=volume-id,Values=" + ",".join(self.known)
        )
        require(status == 0, "Cannot confirm volume deletion")
        rows: list[Doc] = json.loads(out)["Volumes"]
        require(type(rows) is list and all(v["State"] in GONE for v in rows), "Original volume still present")

    def tick(self) -> None:
        """Run one pass of the same guard that advances a stopped host's disk end."""
        self.verified()
        require(
            set(self._registry()) == {self.name}
            and self.home.name == self.project
            and self.env["USERPROFILE"] == str(self.home)
            and self.env["AGENTSPACE_STATE_DIR"] == str(self.home / ".agentspace"),
            "Guard needs the reservation's own home and a single host",
        )
        code, _, err = new.run(
            [self.bin / "agentspace-operator.exe", "guard"], env=self.env, cwd=self.home, seconds=300
        )
        require(code == 0, f"Guard failed with exit {code}. {detail(err)}")

    def words(self, *args: str, idle: bool = False) -> lab.Result:
        self.target()
        env = self.env | ({"AGENTSPACE_PROVISION_CMD": str(self.idle)} if idle else {})
        return new.run([self.bin / "agentspace.exe", *args], env=env, cwd=self.home, seconds=new.READY_SECONDS)

    def terms(self, mode: str) -> None:
        self.target()
        code, _, _ = self.words("project", "disks", self.project, "--end-with-lease", mode, "--confirm", self.project)
        require(code == 0, f"Project disks {mode} failed with exit {code}")
        (entry,) = self._records("projects")
        require(entry["name"] == self.project and entry.get("disks_end", False) is (mode == "on"), "Wrong terms")

    def create(self, *requests: str, ttl: str = "2h", pending: bool = False, old: bool = False) -> Any:
        item = self.target()
        if self._registry():
            self.verified()
        else:
            require(not item.aliases(self.ssh) and not self._stack(item), "Reserved name taken")
        for request in requests:
            name, _, gib = request.partition(":")
            require(name in (self.first, self.second) and gib in ("32", "36"), "Unexpected disk request")
        options = [arg for disk in requests for arg in ("--disk", disk)]
        doc = answer(
            self.words(
                "lease",
                "create",
                "--project",
                self.project,
                "--host",
                self.name,
                "--platform",
                self.platform,
                "--size",
                size(self.platform),
                "--memory",
                "64" if self.platform == WINDOWS else "16",
                "--label",
                "0614-check",
                "--for",
                "agentspace",
                "--ttl",
                ttl,
                *options,
                *(() if pending else ("--wait",)),
                idle=pending,
            )
        )
        require(doc.get("state") == ("pending" if pending else "ready"), "Lease did not reach the expected state")
        row = self.lease(doc["id"])
        require(row["state"] == doc["state"] and row.get("disks_end", False) is (not old), "Wrong lease terms")
        if pending:
            require("expires_at" not in row and "ssh" not in row, "Lease had already been ready")
            return doc["id"]
        return self.ready(self.name, doc)

    def release(self, identity: str, *extra: str, idle: bool = False) -> None:
        self.verified()
        self.lease(identity)
        reply = self.words("lease", "release", identity, *extra, idle=idle)
        label = extra[0] if extra else "lease"
        require(reply[0] == 0, f"Release {label} failed with exit {reply[0]}. {detail(reply[2])}")
        doc = answer(reply)
        require(doc["id"] == identity and doc["state"] == "released", "Lease not released")
        row = self.lease(identity)
        require(row["state"] == "released", "Release not recorded")
        if extra == ("--silent-hour",):
            require(row.get("silent") is True, "Silent end not recorded")
        if extra[:1] == ("--retain-data-dir",):
            require(row.get("retain") == [self.first], "Retained name not recorded")

    def operation(self, *words: str, seam: Path | None = None) -> lab.Result:
        item = self.verified()
        env = self.env | ({"AGENTSPACE_AWS_CMD": str(seam)} if seam else {})
        return new.run(
            [self.bin / "agentspace-operator.exe", words[0], *item.where, *words[1:]],
            env=env,
            cwd=self.home,
            seconds=300,
        )

    def end(self) -> None:
        # A detached down -Unleased may still own provision.lock after
        # EC2 reports stopped. Retry only the exact lock refusal.
        deadline = time.monotonic() + 180
        retries = 0
        while True:
            status, _, err = self.operation("disk", "-End")
            if status == 0:
                if retries:
                    new.say(f"Disk end on {self.name} succeeded after {retries} lock retries")
                return
            if status != 1 or err.splitlines() != [BUSY] or time.monotonic() + 2 >= deadline:
                raise Failed(f"Disk end failed with exit {status}. {detail(err)}")
            if not retries:
                new.say(f"Retrying disk end on {self.name}. {BUSY}")
            retries += 1
            time.sleep(2)

    def seed(self, *, two: bool = False, ttl: str = "2h", old: bool = False) -> Any:
        names = (self.first, self.second) if two else (self.first,)
        lease = self.create(*(f"{name}:32" for name in names), ttl=ttl, old=old)
        self.pin(dict.fromkeys(names, 32))
        for name in names:
            self.expected[name] = probe(lease, name, 32, write=True)
            require(self.expected[name], "Empty file inventory")
        return lease

    def pin(self, sizes: dict[str, int], snapshot: str | None = None) -> None:
        """Bind each disk to the private machine before a guest write, read or removal."""
        item = self.verified()
        requests = {name: (f"{name}:{n}", n, snapshot) for name, n in sizes.items()}
        item.requests = requests
        if snapshot:
            require(snapshot in self.saved, "Unexpected source snapshot")
            item.volumes = {}
        disks = self._disks(item, self._verify(item))
        require(disks.keys() == sizes.keys(), f"Expected {len(sizes)} attached volumes, got {len(disks)}")
        for name, identity in disks.items():
            require(re.fullmatch("vol-[a-f0-9]{17}", identity), "Invalid volume")
            require(not snapshot or identity not in self.known, "Old volume reused")
            self.known[identity] = name, sizes[name]
        item.volumes = disks

    def same(self, lease: Any, gib: int = 32, *, kept: bool = False) -> None:
        names = [self.first] if kept else list(self.expected)
        for name in names:
            require(probe(lease, name, gib, write=False) == self.expected[name], "Returned files or metadata differ")

    def intact(self) -> None:
        item = self.target()
        host = self._verify(item)
        require(host and host.get("instance_id"), "Cannot verify the attached disks")
        disks = self.volumes()
        require(
            {k: v["VolumeId"] for k, v in disks.items()} == item.volumes
            and disks
            and all(v["State"] == "in-use" for v in disks.values())
            and all(
                self.known.get(v["VolumeId"]) == (name, v["Size"])
                and len(v["Attachments"]) == 1
                and v["Attachments"][0]["InstanceId"] == (host or {})["instance_id"]
                and v["Attachments"][0]["State"] == "attached"
                for name, v in disks.items()
            )
            and not self.snapshots(),
            f"Expected original disks, got {len(disks)} volumes",
        )

    def saved_copy(self, *, pending: bool = False) -> str:
        def present() -> bool:
            rows = self.snapshots()
            if pending:
                return bool(rows)
            if rows and rows[self.first]["State"] == "completed" and not self.volumes():
                return True
            if rows and rows[self.first]["State"] == "pending":
                require(self.volumes()[self.first]["VolumeId"] == rows[self.first]["VolumeId"], "Lost snapshot source")
            else:
                self.tick()
            return False

        until(present, "Kept disk did not reach the expected snapshot state", 1200)
        row = self.snapshots()[self.first]
        if pending:
            require(row["State"] == "pending", "Missed the pending snapshot")
            require(self.volumes()[self.first]["VolumeId"] == row["VolumeId"], "Pending snapshot lost its source")
        else:
            require(row["State"] == "completed" and not self.volumes(), "Disk was not put away")
            self.absent()
        return str(row["SnapshotId"])

    def restore(self, gib: int = 32) -> None:
        snapshot = self.saved_copy()
        lease = self.create(*(() if gib == 32 else (f"{self.first}:{gib}",)))
        self.pin({self.first: gib}, snapshot)
        self.same(lease, gib, kept=True)

    def wait_empty(self, *, explicit: bool = False) -> None:
        def empty() -> bool:
            if explicit:
                self.end()
            else:
                self.tick()
            return not self.volumes() and not self.snapshots()

        until(empty, "Disks remain after their end", 300)
        self.absent()

    def retire(self, host: str) -> None:
        """Reconcile changing identities before delegating retirement to the original lab."""
        item = self.target()
        require(host == self.name, "Cannot retire another host")
        # Even cleanup's release may end disks. Check the inventory before
        # asking for it, including when setup or the first bind failed.
        for name, disk in self.volumes().items():
            require(self.known.get(disk["VolumeId"]) == (name, disk["Size"]), "Unproven disk before release")
        self.snapshots()
        for row in self.leases():
            require(self._lease(row) is item, "Unexpected lease at cleanup")
            if row["state"] in ("ready", "pending"):
                status, _, err = self.cli("lease", "release", row["id"])
                require(status == 0, f"Cleanup release failed with exit {status}. {detail(err)}")
        row = self._verify(item)
        if row:
            if row.get("instance_id"):
                self._stopped(row["instance_id"])
            # Under old terms there may still be attached disks. The original
            # lab removes those only when their observed IDs match its pins.
            if self.known and any(r.get("disks_end") for r in self.leases()):
                self.end()
            remaining = self.volumes()
            pending = self.snapshots()
            if pending:
                until(
                    lambda: all(r["State"] == "completed" for r in self.snapshots().values()),
                    "A snapshot is still pending",
                    1200,
                )
                self.end()
                remaining = self.volumes()
            item.volumes = {name: vol["VolumeId"] for name, vol in remaining.items()}
            for name, volume in remaining.items():
                require(self.known.get(volume["VolumeId"]) == (name, volume["Size"]), "Unproven cleanup disk")
            for name in self.snapshots().keys() - remaining.keys():
                require(self.snapshots()[name]["State"] == "completed", "Unproven cleanup snapshot")
                more = ("-DiscardWork",) if self.platform == ARM else ()
                self._host.patiently(
                    "disk", *item.where, "-Remove", name, "-Confirm", f"{item.target.key}:{name}", *more
                )
        super().retire(host)
        require(not self.snapshots(), "A snapshot remains")
        if self.known:
            self.absent()
        if self.saved:
            status, out, _ = self._aws(
                "ec2",
                "describe-snapshots",
                "--owner-ids",
                "self",
                "--filters",
                "Name=snapshot-id,Values=" + ",".join(self.saved),
            )
            require(status == 0 and json.loads(out)["Snapshots"] == [], "An original snapshot remains")

    def close(self) -> list[str]:
        # Here a kept snapshot can legitimately exist until the retirement.
        return lab.Group.close(self)


def retain(t: Trial) -> None:
    lease = t.seed(two=True)
    t.release(lease.identity, "--retain-data-dir", t.first)
    t.stopped(t.name)
    t.restore()


def expire(t: Trial) -> None:
    lease = t.seed(two=True, ttl="5m")
    end = stamp(t.lease(lease.identity)["expires_at"])
    require(0 < end - time.time() <= 300, "No short live lease")
    t.intact()
    until(lambda: time.time() >= end, "Lease clock did not advance", 330, 1)
    require(lease.call("get")["state"] == "expired", "Lease is not expired")
    # Do not wait for the keeper's 15-minute grace or turn expiry into a release.
    require(t.operation("down", "-Unleased")[0] == 0, "Could not stop after expiry")
    t.stopped(t.name)
    t.wait_empty()
    fresh = t.create()
    marker = "echo Booted" if t.platform == ARM else "'Booted'"
    require(fresh.ssh(pair.guest_guard(fresh) + marker, probe="Boot after expiry") == "Booted", "SSH probe failed")
    require(not t.volumes(), "Boot recreated expired disks")


def guest_stop(t: Trial, lease: Any) -> None:
    """Exercise a guest-initiated stop whose EC2 reason may have no timestamp."""
    t.verified()
    require(t.lease(lease.identity)["state"] == "ready", "Guest stop needs a ready lease")
    # Release removes this alias and ends its clients. Check the machine
    # inside the same connection as shutdown, while the alias is still live.
    guard = pair.guest_guard(lease)
    if t.platform == ARM:
        command = new.BASH
        script = guard + "echo Stopping\nsudo -n shutdown -h now"
    else:
        command = new.fleet.BOOTSTRAP
        script = "$ErrorActionPreference='Stop'\n" + guard + "[Console]::WriteLine('Stopping')\nStop-Computer -Force"
    code, out, _ = new.run(
        [new.fleet.SSH, *pair.OPTIONS, "--", lease.alias, command],
        cwd=t.home,
        env=t.env,
        given=(script + "\n#fleet-end").encode(),
        seconds=180,
    )
    # SSH can lose the connection to the shutting-down guest. An exit code
    # alone proves nothing. Require the guarded marker and EC2's own result.
    require(code in (0, 255) and out.strip() == "Stopping", "Unconfirmed guest shutdown")
    t.stopped(t.name)
    new.say(f"Confirmed guest stop on {t.name}")


def silent(t: Trial, part: str) -> None:
    lease = t.seed(two=True, ttl="7m" if part == "silent" else "1h")
    end = stamp(t.lease(lease.identity)["expires_at"])
    if part in ("silent", "late-keep"):
        guest_stop(t, lease)
    t.release(lease.identity, "--silent-hour")
    if part == "takeover":
        t.stopped(t.name)
    t.end()
    t.intact()
    require(time.time() < end, "Missed the window before the silent lease expired")
    if part == "takeover":
        fresh = t.create()
        require(stamp(t.lease(fresh.identity)["created_at"]) < end, "New lease came too late")
        t.intact()
        t.same(fresh)
    elif part == "late-keep":
        t.release(lease.identity, "--retain-data-dir", t.first)
        t.restore()
    else:
        # The last inventory includes several EC2 calls on a busy laptop.
        until(lambda: time.time() >= end - 60, "No silent deadline", 450, 1)
        t.intact()
        require(time.time() < end, "Missed the last check before the deadline")
        until(lambda: time.time() >= end, "Silent clock did not advance", 75, 1)
        t.wait_empty()


def resize(t: Trial) -> None:
    lease = t.seed()
    t.verified()
    t.lease(lease.identity)
    before = t.machine(t.name)["InstanceType"]
    doc = answer(
        t.words(
            "lease",
            "resize",
            lease.identity,
            "--size",
            size(t.platform, True),
            "--memory",
            "64" if t.platform == WINDOWS else "16",
            "--wait",
        )
    )
    fresh = t.ready(t.name, doc)
    require(
        t.lease(lease.identity)["state"] == "released"
        and fresh.identity != lease.identity
        and t.machine(t.name)["InstanceType"] != before,
        "No actual resize",
    )
    t.intact()
    t.same(fresh)


def overlap(t: Trial) -> None:
    first = t.seed()
    refusal(t, first)
    second = t.create()
    require(first.identity != second.identity, "No second lease")
    t.release(first.identity)
    t.end()
    require(second.call("get")["state"] == "ready", "Second lease stopped")
    t.intact()
    t.same(second)


def legacy(t: Trial) -> None:
    t.terms("off")
    old = t.seed(old=True)
    t.terms("on")
    t.release(old.identity)
    t.stopped(t.name)
    t.end()
    t.intact()


def unready(t: Trial) -> None:
    previous = t.seed()
    t.release(previous.identity, "--silent-hour")
    t.stopped(t.name)
    identity = t.create(pending=True)
    t.release(identity)
    require("expires_at" not in t.lease(identity), "The unready lease was ever ready")
    t.end()
    t.intact()


def refusal(t: Trial, lease: Any) -> None:
    t.verified()
    before = t.lease(lease.identity)
    status, _, err = t.words("lease", "release", lease.identity, "--retain-data-dir", t.second)
    listed = re.search(r"(?<![\w-])" + re.escape(t.first) + r"(?![\w-])", err)
    require(status == 2 and listed, f"Wrong disk name did not give the disk list, exit {status}. {detail(err)}")
    require(t.lease(lease.identity) == before, "Typo changed the lease")
    t.intact()


def interrupted_release(t: Trial, *, keep: bool) -> None:
    """Pause between release and end in this one private home. No detached run or keeper can race the cut."""
    lease = t.seed()
    t.release(lease.identity, *(("--retain-data-dir", t.first) if keep else ()), idle=True)
    require(t.operation("down")[0] == 0, "Failed to stop the reserved host")
    t.stopped(t.name)
    t.intact()


def held(t: Trial, status: int | None, err: str, reason: str) -> None:
    require(status == 1 and err.strip().startswith("Nothing was ended: "), f"Missing refusal. {detail(err)}")
    path = t.state / "hosts" / t.target().target.key / "disks-end.json"
    record = json.loads(path.read_bytes())
    require(record["state"] == "held" and record["why"] == reason, "Wrong reason for preserving disk")


def doubts(t: Trial) -> None:
    interrupted_release(t, keep=False)
    # The valid records in the private home stay intact. Only this invocation
    # of the operator can see the broken file or the forged retain request.
    original = (t.state / "leases.json").read_bytes()
    outage = private_command(t.home / "outage.cmd", 'echo Called > "%~dp0outage.seen"\nexit /b 1\n')
    marker = t.home / "outage.seen"
    wrong = json.loads(original)
    (row,) = wrong["leases"]
    row["retain"] = [t.second]
    for case, data in (("truncated", original[: len(original) // 2]), ("missing", json.dumps(wrong).encode())):
        folder = t.home / case
        folder.mkdir()
        (folder / "leases.json").write_bytes(data)
        item = t.verified()
        env = t.env | {"AGENTSPACE_STATE_DIR": str(folder)}
        if case == "truncated":
            env["AGENTSPACE_AWS_CMD"] = str(outage)
        status, _, err = new.run(
            [t.bin / "agentspace-operator.exe", "disk", *item.where, "-End"],
            env=env,
            cwd=t.home,
            seconds=300,
        )
        if case == "truncated":
            require(
                status == 1
                and err.strip() == "Nothing was ended: the lease file could not be read whole."
                and not marker.exists(),
                f"Did not refuse the truncated lease file before AWS. {detail(err)}",
            )
        else:
            held(t, status, err, "A name to keep has no disk or snapshot on this host.")
        t.intact()
        new.say(f"Preserved {t.name} with {case} records")
    status, _, err = t.operation("disk", "-End", seam=outage)
    require(marker.exists(), "AWS failure was not exercised")
    held(t, status, err, "The host's stack could not be verified.")
    t.intact()
    # A positive control with exactly the same host, disk and real lease end.
    t.wait_empty(explicit=True)


def cut(t: Trial, step: str) -> None:
    """Hold back exactly one successful EC2 answer until the parent has been killed by handle."""
    item = t.verified()
    require(step in CUTS and not any(c in sys.executable for c in '"%!\r\n'), "Unusable cut command")
    marker = t.home / (step + ".seen")
    seam = private_command(
        t.home / (step + ".cmd"),
        f'"{new.AWS}" %*\n'
        "if errorlevel 1 exit /b %errorlevel%\n"
        'if /i not "%~1"=="ec2" exit /b 0\n'
        f'if /i not "%~2"=="{step}" exit /b 0\n'
        f'echo Done > "%~dp0{marker.name}"\n'
        f'"{sys.executable}" -I -c "import time; time.sleep(5)"\n'
        "exit /b 1\n",
    )
    with subprocess.Popen(
        [t.bin / "agentspace-operator.exe", "disk", *item.where, "-End"],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        env=t.env | {"AGENTSPACE_AWS_CMD": str(seam)},
        cwd=t.home,
    ) as process:
        try:
            until(lambda: marker.is_file() or process.poll() is not None, "Cut deadline passed", 300, 0.1)
            require(marker.is_file() and process.poll() is None, f"Missed {step} cut")
        finally:
            if process.poll() is None:
                process.kill()  # Only this trial's operator through the handle held since its start.
            process.wait(timeout=30)
        require(process.returncode != 0, "Operator finished before the cut")
    new.say(f"Cut {t.name} after {step}")


def cuts(t: Trial) -> None:
    interrupted_release(t, keep=True)
    cut(t, CUTS[0])
    identity = t.target().volumes[t.first]

    def complete() -> bool:
        disks = t.volumes()
        require(disks[t.first]["VolumeId"] == identity, "Lost the disk before the snapshot was ready")
        copies = t.snapshots()
        return bool(copies) and copies[t.first]["State"] == "completed"

    until(complete, "No complete snapshot after the first cut", 1200)
    snapshot = t.snapshots()[t.first]["SnapshotId"]
    for step in CUTS[1:]:
        cut(t, step)
        row = t.snapshots()[t.first]
        require(row["SnapshotId"] == snapshot and row["State"] == "completed", "No whole copy after the cut")
        if step == "detach-volume":
            until(lambda: t.volumes()[t.first]["State"] == "available", "Volume did not detach")
    t.end()
    t.restore(36)


def race(t: Trial) -> None:
    interrupted_release(t, keep=True)
    t.end()
    snapshot = t.saved_copy(pending=True)
    # The lease may take longer to reach ready than the snapshot takes
    # to complete. Observe the request itself before checking the files.
    previous = {row["id"] for row in t.leases()}
    with concurrent.futures.ThreadPoolExecutor(1) as pool:
        started = pool.submit(t.create)
        until(lambda: started.done() or any(r["id"] not in previous for r in t.leases()), "No lease arrived", 180, 0.25)
        row = t.snapshots()[t.first]
        lease = started.result()
    # StartTime alone does not show the two requests overlapped.
    require(row["SnapshotId"] == snapshot, "Snapshot changed while taking a lease")
    if row["State"] != "pending":
        require(
            "CompletionTime" in row
            and stamp(t.lease(lease.identity)["created_at"])
            < datetime.datetime.fromisoformat(row["CompletionTime"]).timestamp(),
            "Could not prove the lease arrived before completion",
        )
    t.pin({t.first: 32})
    t.same(lease)


PARTS: dict[str, Callable[[Trial], None]] = {
    "retain": retain,
    "expire": expire,
    "silent": lambda t: silent(t, "silent"),
    "takeover": lambda t: silent(t, "takeover"),
    "late-keep": lambda t: silent(t, "late-keep"),
    "resize": resize,
    "overlap": overlap,
    "legacy": legacy,
    "unready": unready,
    "doubts": doubts,
    "cuts": cuts,
    "race": race,
}


def job_names() -> list[tuple[str, str, str]]:
    jobs = [(system, part, f"0614-{prefix}-{part}") for system, prefix in SYSTEMS.items() for part in PARTS]
    require(0 < len(jobs) <= 24 and len({job[2] for job in jobs}) == len(jobs), "Unsafe live check size")
    return jobs


def one(label: str, action: Callable[[], None]) -> bool:
    began = time.monotonic()
    try:
        action()
    except Exception as exc:  # noqa: BLE001  # Continue independent checks without exposing paths, IDs or command errors.
        tb = exc.__traceback__
        while tb and tb.tb_next:
            tb = tb.tb_next
        detail = str(exc) if isinstance(exc, Failed) else type(exc).__name__
        new.say(f"Failed {label} at line {tb.tb_lineno if tb else 0} ({detail})")
        return False
    new.say(f"Passed {label} in {time.monotonic() - began:.1f} s")
    return True


def trial(work: lab.Lab, system: str, part: str, host: str) -> bool:
    group = Trial(work, system, host)

    def check() -> None:
        group.prepare()
        PARTS[part](group)

    def cleanup() -> None:
        left = group.close()
        for reservation in left:
            new.say(f"Left for the keeper — {reservation}")
        require(not left, "Cleanup incomplete")

    try:
        success = one(host, check)
    finally:
        cleaned = one(host + " cleanup", cleanup)
    return success and cleaned


def real_target(row: Doc) -> tuple[str, str]:
    """Only names move from the keeper's own registry to a read-only DryRun."""
    project = row["project"]
    platform = row.get("platform", ARM)
    defaults = {ARM: "architect", lab.AMD: "architect-amd64", WINDOWS: "gpu-desktop"}
    default = defaults[platform]
    host = row.get("host", default)
    require(
        re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", project)
        and len(project) <= 32
        and re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", host)
        and 3 <= len(host) <= 30
        and new.mask(project) == project
        and new.mask(host) == host,
        "Malformed host name",
    )
    return (project if host == default else f"{project}.{host}"), platform


def real(programs: Path) -> None:
    """This is the sole exception to the check's v0614- boundary. No program output is printed."""
    require(new.WINDOWS and not any(k.upper().startswith("AGENTSPACE_") for k in os.environ), "Need a clean laptop")
    home: Path = new.real_home()
    path = home / ".agentspace/hosts.json"

    def names() -> list[tuple[str, str]]:
        doc = json.loads(path.read_bytes())
        targets = [real_target(r) for r in doc["hosts"]]
        require(doc["version"] == 0 and targets and len(targets) == len(set(targets)), "Ambiguous or empty registry")
        return sorted(targets)

    targets = names()
    failures = 0
    for target, platform in targets:
        code, out, err = new.run(
            [programs / "agentspace-operator.exe", "disk", "-Host", target, "-Platform", platform, "-End", "-DryRun"],
            cwd=home,
            seconds=300,
        )
        # The operator sends reports to stderr. Neither stream can hide a warning.
        lines = out.strip().splitlines() + err.strip().splitlines()
        # Even "would be kept" would mean the old records had triggered an
        # end. Z6 permits a line saying a disk stays on legacy terms.
        ok = (
            code == 0
            and lines[-1:] == ["Nothing would be deleted."]
            and all(
                re.fullmatch(r"[a-z0-9.-]+ " + platform + r" [A-Za-z0-9-]+ [0-9]+: stays", line) for line in lines[:-1]
            )
        )
        new.say(
            f"Dry run {target} {platform} — exit {code}, {max(0, len(lines) - 1)} disk lines, "
            + ("safe" if ok else f"unsafe or unreadable. {detail(err)}")
        )
        failures += int(not ok)
    require(names() == targets, "Host registry changed during the dry run")
    require(not failures, f"Dry run failed on {failures} of {len(targets)} hosts. Do not install")


def receipt(path: Path, tree: str) -> None:
    record = json.loads(path.read_bytes())
    require(
        re.fullmatch("[0-9a-f]{40}", tree) and record["tree"] == tree and record["passed"] is True,
        "Wrong tree or failed check",
    )


def commands(programs: Path) -> bool:
    """A missing command is reported by name before any real host or throwaway project is touched."""
    found = True
    for binary, words, flags in (
        ("agentspace-operator", ("disk",), ("-End", "-DryRun")),
        ("agentspace", ("lease", "release"), ("--retain-data-dir",)),
        ("agentspace", ("project", "disks"), ("--end-with-lease",)),
    ):
        code, out, _ = new.run([programs / (binary + ".exe"), *words, "--help"], seconds=30)
        for flag in flags:
            if code != 0 or not re.search(r"(?<![\w-])" + flag + r"(?![\w-])", out):
                new.say(f"Not there yet — {binary} {' '.join(words)} {flag}")
                found = False
    return found


def check(work: lab.Lab, evidence: Path, part: str | None) -> bool:
    programs = work.builds.bin(work.commit)
    tree = new.spool_of.git(new.HERE.parents[1], "rev-parse", work.commit + "^{tree}").strip()
    require(commands(programs), "Missing command or option")
    jobs = job_names()
    # Do the read-only real point separately. The new labs have private
    # registries but OpenSSH has a single Include shared across the laptop.
    passed: list[bool] = []
    if part in (None, "real"):
        passed.append(one("real", lambda: real(programs)))
    with concurrent.futures.ThreadPoolExecutor(max_workers=24) as pool:
        futures = {
            pool.submit(trial, work, system, key, host): host for system, key, host in jobs if part in (None, key)
        }
        for future in concurrent.futures.as_completed(futures):
            try:
                passed.append(future.result())
            except Exception as exc:  # noqa: BLE001  # A setup error fails only this host. Nothing private is printed.
                new.say(f"Failed {futures[future]} during setup ({type(exc).__name__})")
                passed.append(False)
    for gate in GATES:
        passed.append(one(gate, lambda gate=gate: receipt(evidence / f"{gate}.json", tree)))
    return part is None and len(passed) == len(jobs) + 1 + len(GATES) and all(passed)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true", help="List the targets without touching the laptop or AWS")
    parser.add_argument("--commit", help="Full pushed hash of the last stack")
    parser.add_argument("--confirm", help="The epic number authorizing creation and retirement")
    parser.add_argument("--evidence", type=Path)
    parser.add_argument("--part", choices=[*PARTS, "real"])
    args = parser.parse_args()
    if args.dry_run:
        for system, part, host in job_names():
            if args.part in (None, part):
                new.say(f"Would make and retire v0614-<fresh>.{host} on {system}")
        if args.part in (None, "real"):
            new.say("Would check the keeper's registry by disk -End -DryRun only")
        new.say("Plan only. No live result.")
        return 0

    def run() -> None:
        require(
            args.confirm == "0614"
            and args.commit
            and re.fullmatch("[0-9a-f]{40}", args.commit)
            and args.evidence is not None,
            "Need --confirm 0614, --commit and --evidence",
        )
        require(
            check(lab.Lab(args.commit, None), Path(str(args.evidence)), args.part), "Incomplete or failed live check"
        )

    ok = one("Full check", run)
    print("Yes" if ok else "No", flush=True)
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
