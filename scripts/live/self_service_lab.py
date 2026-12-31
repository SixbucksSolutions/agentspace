# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Run the commands of D262 L4 through one private keeper and its real forwards."""

import base64
import importlib.util
import json
import re
import secrets
import shlex
import sys
import time
from pathlib import Path
from types import ModuleType
from typing import Any

import several_hosts_lab as lab

ARM, WINDOWS, new = lab.ARM, lab.WINDOWS, lab.new
type Doc = dict[str, Any]


class Failed(Exception):
    """Only fixed text, never a program's output or a value from the environment."""


def require(condition: object, message: str) -> None:
    if not condition:
        raise Failed(message)


def answer(reply: lab.Result, code: int = 0, error: str | None = None) -> Doc:
    status, out, err = reply
    require(status == code and (not code or not out), f"Expected exit {code}, got {status}")
    document = json.loads(err if error == "not_found" else err.strip().splitlines()[-1] if code else out)
    require(isinstance(document, dict), "Expected one JSON object")
    if code:
        require(error and document.get("code") == error, "Wrong refusal")
    return document


def missing(reply: lab.Result, message: str, **fields: str) -> None:
    require(
        answer(reply, 3, "not_found") == {"code": "not_found", "message": message, **fields},
        "Foreign refusal contained unexpected details",
    )


def over_limit(doc: Doc, limit: str) -> None:
    (reason,) = doc["reasons"]
    require(
        doc["state"] == "unsatisfiable" and reason["code"] == "over_limit" and f"exceeds {limit}." in reason["message"],
        "Expected refusal for this limit",
    )


def check_time(operation: str, duration: float, wait: bool, status: int, output: str) -> None:
    connection = operation in ("ssh", "lease touch", "lease renew", "copy make", "lease resize", "lease release")
    bound = 45 if connection and status != 69 else 10
    if duration > bound:
        require(
            wait and status == 0 and json.loads(output)["state"] == "ready",
            f"{operation} exceeded {bound} seconds",
        )


def _ssh(group: Any, args: list[str], probe: str, given: bytes = b"") -> str:
    require(args[0] == new.fleet.SSH and args[-1] in (new.BASH, new.fleet.BOOTSTRAP), "Unexpected guest command")
    status, out, _ = new.run(args, cwd=group.home, env=group.env, given=given, seconds=180)
    require(status == 0, f"{probe} failed")
    return str(out).strip()


def _pair() -> ModuleType:
    spec = importlib.util.spec_from_file_location("named_hosts", Path(__file__).with_name("several-hosts.py"))
    if not spec or not spec.loader:
        raise ImportError("Missing named host check")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    vars(module)["run"] = _ssh
    return module


pair = _pair()


def size(platform: str, large: bool = False) -> str:
    if platform == WINDOWS:
        return "xl" if large else "l"
    return "l" if large else "m"


def create_words(platform: str, host: str, *extra: str, large: bool = False) -> tuple[str, ...]:
    return (
        "lease",
        "create",
        "--host",
        host,
        "--platform",
        platform,
        "--size",
        size(platform, large),
        "--memory",
        "64" if platform == WINDOWS else "16",
        "--for",
        "agentspace",
        "--label",
        "0643-check",
        "--wait",
        *extra,
    )


# The pipe that carries this script is never a command's stdin. Only a framed
# answer is read back, and its payload is never printed by the laptop.
CALL = r"""
set -eu
d=$(mktemp -d)
trap 'rm -f -- "$d/out" "$d/err"; rmdir -- "$d"' EXIT
start=$(date +%s%N)
code=0
agentspace "$@" </dev/null >"$d/out" 2>"$d/err" || code=$?
elapsed=$(( $(date +%s%N) - start ))
printf 'Result %s %s\n' "$code" "$elapsed"
base64 -w0 <"$d/out"; echo
base64 -w0 <"$d/err"; echo
"""


# Only a fixed outcome, elapsed nanoseconds and a successful response
# survive the cut on this private boot disk. No raw error is read back.
CONFIRM = r"""
set -eu
trap '' HUP
umask 077
d="$HOME/NOTE"
mkdir "$d"
printf 'Started\n' > "$d/result"
start=$(date +%s%N)
code=0
agentspace "$@" </dev/null >"$d/out" 2>"$d/err" || code=$?
elapsed=$(( $(date +%s%N) - start ))
reply=Failed
if test "$code" = 0 && test -s "$d/out"; then
    reply=Answered
elif test "$code" = 75 && grep -Fq 'The connection to the laptop was lost before the answer was whole' "$d/err"; then
    reply=Lost
fi
printf '%s %s\n' "$reply" "$elapsed" > "$d/result"
if test "$reply" = Answered; then base64 -w0 < "$d/out" >> "$d/result"; fi
rm -f -- "$d/out" "$d/err"
"""


class Group(lab.Group):
    """Each caller is selected by its live lease in this invocation's private registry."""

    ticket = "0643"

    def __init__(self, work: lab.Lab, part: str, platform: str) -> None:
        require(platform in (ARM, WINDOWS), "Unexpected platform")
        self.work = work
        self.timings: list[tuple[str, str, float]] = []
        super().__init__(work, part, platform, False, False, 8)

    def machine(self, host: str) -> Doc:
        row = self._verify(self._item(host))
        require(row and row.get("instance_id"), "No verified instance")
        if not row:
            raise Failed("Missing row")
        code, out, _ = self._aws("ec2", "describe-instances", "--instance-ids", row["instance_id"])
        require(code == 0, "Instance observation failed")
        (reservation,) = json.loads(out)["Reservations"]
        (instance,) = reservation["Instances"]
        require(instance["InstanceId"] == row["instance_id"], "Unexpected instance")
        return instance

    def ready(self, host: str, doc: Doc) -> Any:
        require(self._lease(doc).host == host and doc["state"] == "ready", "Wrong ready lease")
        alias = doc["ssh"]["host_alias"]
        require(
            re.fullmatch(r"[0-9a-f-]{36}", doc["id"]) and alias == f"agentspace-{doc['project']}-{doc['id'][:8]}",
            "Unexpected connection name",
        )
        require(self.machine(host)["State"]["Name"] == "running", "AWS does not show a running machine")
        return pair.Lease(pair.Host(self, host), doc["id"], alias, 0, 0, True)

    def make(self, host: str, disk: str | None = None, *, large: bool = False) -> Any:
        self.reserve(host, disk)
        extra = ("--disk", disk) if disk else ()
        doc = answer(self.cli(*create_words(self.platform, host, *extra, large=large), "--project", self.project))
        return self.ready(host, doc)

    def _caller(self, host: str) -> str:
        row = next(r for r in self._records("leases") if r.get("host") == host and r["state"] == "ready")
        require(self._lease(row).host == host and re.fullmatch("[a-f0-9-]{36}", row["id"]), "Wrong caller")
        return f"agentspace-{row['project']}-{row['id'][:8]}"

    def confirm(self, host: str, *words: str) -> str:
        """Read the outcome even if releasing the alias ends the laptop's own SSH process."""
        require(words[:2] in (("lease", "resize"), ("lease", "release")), "Unexpected confirmation")
        note = ".0643-answer-" + secrets.token_hex(12)
        prefix = "export PATH=/c/ProgramData/agentspace/bin:$PATH\n" if self.platform == WINDOWS else ""
        script = prefix + "set -- " + shlex.join((*words, "--yes")) + "\n" + CONFIRM.replace("NOTE", note)
        code, _, _ = new.run(
            [new.fleet.SSH, *pair.OPTIONS, "--", self._caller(host), new.BASH],
            cwd=self.home,
            env=self.env,
            given=(script + "\n#fleet-end").encode(),
            seconds=180,
        )
        print(f"Confirmed {words[1]} outer SSH exit {code}", flush=True)
        require(code in (0, 1, 255), "Unexpected outer SSH result")
        return note

    def outcome(self, host: str, note: str, identity: str, verb: str) -> None:
        require(re.fullmatch(r"\.0643-answer-[0-9a-f]{24}", note), "Unexpected result name")
        script = f'cat "$HOME/{note}/result" 2>/dev/null || echo Unknown\n#fleet-end'
        result = _ssh(
            self,
            [new.fleet.SSH, *pair.OPTIONS, "--", self._caller(host), new.BASH],
            "Reading guest receipt",
            script.encode(),
        )
        status, _, payload = result.partition("\n")
        word, _, elapsed = status.partition(" ")
        require(word in ("Answered", "Lost", "Started", "Unknown", "Failed"), "Unexpected result")
        print(f"Guest {verb} confirmation result — {word}", flush=True)
        require(elapsed.isdecimal(), "Guest did not record an answer")
        duration = int(elapsed) / 1e9
        self.timings.append((f"lease {verb} --yes", word, duration))
        require(word == "Answered", "Guest did not receive the answer")
        check_time("lease " + verb, duration, False, 0, "")
        print(f"Guest {verb} took {duration:.3f} s", flush=True)
        reply = json.loads(base64.b64decode(payload, validate=True))
        require(
            reply["id"] == identity
            and reply["host"] == host
            and reply["project"] == self.project
            and reply["state"] in (("pending", "ready") if verb == "resize" else ("released",)),
            "Guest self-confirmation disagrees with the registry",
        )

    def guest(self, host: str, *words: str) -> lab.Result:
        prefix = "export PATH=/c/ProgramData/agentspace/bin:$PATH\n" if self.platform == WINDOWS else ""
        script = prefix + "set -- " + shlex.join(words) + "\n" + CALL
        code, out, _ = new.run(
            [new.fleet.SSH, *pair.OPTIONS, "--", self._caller(host), new.BASH],
            cwd=self.home,
            env=self.env,
            given=(script + "\n#fleet-end").encode(),
            seconds=new.READY_SECONDS if "--wait" in words else 180,
        )
        require(code == 0, f"Guest runner exit {code}")
        head, stdout, stderr = out.splitlines()
        tag, status, elapsed = head.split()
        require(tag == "Result" and status.isdecimal() and elapsed.isdecimal(), "Invalid guest measurement")
        duration = int(elapsed) / 1e9
        operation = " ".join(words[:2] if words[0] in ("project", "lease", "copy") else words[:1])
        print(f"Guest {host} {operation} took {duration:.3f} s, exit {int(status)}", flush=True)
        self.timings.append((operation, status, duration))
        output = base64.b64decode(stdout, validate=True).decode()
        check_time(operation, duration, "--wait" in words, int(status), output)
        return (
            int(status),
            output,
            base64.b64decode(stderr, validate=True).decode(),
        )

    def holder(self, host: str) -> Doc:
        target = self._item(host).target
        record = json.loads((self.state / f"board-holder.{target.key}.json").read_bytes())
        require(
            record["host"] == host
            and record.get("platform", ARM) == self.platform
            and 32768 <= record["port"] < 49152
            and record["pid"] > 0
            and record["process_started_at"],
            "Unexpected holder",
        )
        return record

    def wait(self, host: str) -> Doc:
        until = time.monotonic() + 240
        while time.monotonic() < until:
            require(self._keeper and self._keeper.poll() is None, "Private keeper exited")
            code, out, _ = self.guest(host, "--help")
            if code == 0 and "Usage: agentspace" in out:
                return self.holder(host)
            time.sleep(4)
        raise Failed("Holder did not answer")

    def connect(self) -> None:
        self.start_keeper()
        holders = [self.wait(name) for name in self._registry()]
        require(holders and len({h["port"] for h in holders}) == len(holders), "Missing or shared listener")

    def stop(self) -> None:
        if not self._keeper or self._keeper.poll() is not None:
            raise Failed("Private keeper ended early")
        self._keeper.kill()  # The held process handle, never the holder or a process ID.
        self._keeper.wait(timeout=30)
        self._keeper = None

    def leases(self) -> list[Doc]:
        return self._records("leases")

    def lease(self, identity: str) -> Doc:
        (row,) = (r for r in self.leases() if r["id"] == identity)
        self._lease(row)
        return row

    def stopped(self, host: str) -> None:
        self._stopped(self.machine(host)["InstanceId"])
        require(self.machine(host)["State"]["Name"] == "stopped", "The host did not stop")

    def upgrade_host(self, work: lab.Lab, host: str) -> None:
        require(self._current != self.bin and work.old and self.bin == work.builds.bin(work.old), "Wrong old build")
        self._host.bin = self._current
        self.operator("sync", *self._item(host).where)

    def switch_to_old(self, work: lab.Lab) -> None:
        require(work.old and not self._reservations, "Old build needed before creating a host")
        self._host.bin = work.builds.bin(work.old)

    def other_caller(self, name: str) -> None:
        project = self.second_project()
        self.reserve(name, None, other=True)
        doc = answer(self.cli(*create_words(self.platform, name), "--project", project))
        self.ready(name, doc)

    def snapshot(self, host: str) -> tuple[Any, ...]:
        item = self._item(host)
        machine = self.machine(host)
        return (
            machine["InstanceId"],
            machine["InstanceType"],
            machine["State"]["Name"],
            self._disks(item, self._verify(item)),
            self.holder(host),
            [r for r in self.leases() if r["host"] == host and r["state"] in ("ready", "pending")],
        )

    def limits(self, *words: str) -> Doc:
        options = (*words, "--confirm", self.project) if words else ()
        doc = answer(
            new.run(
                [self.bin / "agentspace.exe", "project", "limits", self.project, *options], env=self.env, cwd=self.home
            )
        )
        require(doc["project"] == self.project, "Wrong project limits")
        return doc["limits"]

    def untouched(self, host: str) -> None:
        require(self._stack(self._item(host)) is None and host not in self._registry(), "A refused host exists")

    def close(self) -> list[str]:
        left: list[str] = []
        # A refused operation can itself be broken. A leftover copy survives
        # retirement, so look independently, including in the other project.
        for project in (self.project, self._other):
            if not project:
                continue
            try:
                code, out, _ = self._aws(
                    "ec2",
                    "describe-snapshots",
                    "--owner-ids",
                    "self",
                    "--filters",
                    f"Name=tag:agentspace-project,Values={project}",
                )
                require(code == 0 and json.loads(out)["Snapshots"] == [], "Snapshot inventory not empty")
            except Exception:  # noqa: BLE001  # Still retire the machines when the independent check failed.
                left.append(f"{project} snapshots remain or could not be verified")
        return [*left, *super().close()]

    def move_type(self, host: str, before: str, after: str, held: bool) -> None:
        """Only this run's verified, diskless machine can be changed by hand (#0719)."""
        machine = self.machine(host)
        identity = machine["InstanceId"]
        require(machine["InstanceType"] == before and not self._volumes(), "Wrong drift target")

        def change(operation: str, *args: str) -> None:
            require(self.machine(host)["InstanceId"] == identity, "Machine changed")
            require(
                self._aws("ec2", operation, "--instance-ids" if not args else "--instance-id", identity, *args)[0] == 0,
                "AWS change failed",
            )

        if held:
            require(machine["State"]["Name"] == "running", "Machine was not running")
            change("stop-instances")
        self.stopped(host)
        change("modify-instance-attribute", "--instance-type", "Value=" + after)
        if held:
            change("start-instances")
        until = time.monotonic() + 300
        while time.monotonic() < until:
            machine = self.machine(host)
            if machine["InstanceType"] == after and machine["State"]["Name"] == ("running" if held else "stopped"):
                return
            time.sleep(4)
        raise Failed("Changed type not seen")
