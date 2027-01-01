# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The keeper's live check of named hosts (#0728, D260 L4).

RFC 2119 keywords are binding. Only the keeper MAY run this on the laptop, with approval for
the throwaway hosts and their retirement. The request watcher MUST be running for the full check and --refusals.
The Windows and Rust suites run separately. A partial trial always ends in No.
"""

import argparse
import base64
import concurrent.futures
import contextlib
import datetime
import hashlib
import json
import os
import pathlib
import queue
import re
import secrets
import subprocess
import threading
import time
import traceback
from collections.abc import Generator
from dataclasses import dataclass
from typing import Any

from several_hosts_lab import Group, Lab, new

ARM = "linux/arm64"
WIN = "windows/amd64"
OLD = "2a3f83eccebf43c48b0648153a49ee4e83b2c846"
SSH = r"C:\Windows\System32\OpenSSH\ssh.exe"
AWS = r"C:\Program Files\Amazon\AWSCLIV2\aws.exe"
OPTIONS = ["-T", "-oBatchMode=yes", "-oClearAllForwardings=yes", "-oServerAliveInterval=15", "-oConnectTimeout=60"]
POINTS = (
    "Linux pair",
    "Linux disks",
    "Linux stop",
    "Requests",
    "Status",
    "Refusals",
    "Resize",
    "Idle",
    "Retire",
    "Upgrade",
    "Windows pair",
    "Windows disks",
    "Windows stop",
    "GPU",
    "Ninth",
    "Twelve",
    "Cleanup",
)
type Document = dict[str, Any]


class Failed(Exception):
    """A fixed description only. Never pass command output or untrusted text here."""


def require(condition: bool, why: str) -> None:
    if not condition:
        raise Failed(why)


class Report:
    def __init__(self) -> None:
        self.start = time.monotonic()
        self.rows: dict[str, tuple[bool, float, str]] = {}
        self.left: list[str] = []
        self.aborted = False

    def record(self, name: str, ok: bool, detail: str) -> None:
        require(name in POINTS and name not in self.rows, "Unexpected or repeated measurement")
        self.rows[name] = ok, time.monotonic() - self.start, detail
        print(f"{name} {'passed' if ok else 'failed'} at +{self.rows[name][1]:.1f}s. {detail}", flush=True)

    def finish(self) -> int:
        print("Point | Elapsed | Result | Observations")
        good = not self.aborted
        for name in POINTS:
            ok, elapsed, detail = self.rows.get(name, (False, 0.0, "Not run or incomplete"))
            print(f"{name} | {elapsed:.1f}s | {'Yes' if ok else 'No'} | {detail}")
            good &= ok
        print("Yes" if good else "No", flush=True)
        return 0 if good else 1


def document(reply: tuple[int | None, str, str]) -> Document:
    code, out, _ = reply
    require(code == 0, "Lease command failed")
    return json.loads(out)


def run(group: Group, args: list[str], probe: str, given: bytes = b"") -> str:
    code, out, err = new.run(args, cwd=group.home, env=group.env, given=given, seconds=120)
    if code != 0:
        tail = new.last_line(err, out)
        tail = new.mask(tail, [args[-1] if args[1] == "-G" else args[-2]]) if args[0] == SSH else tail
        tail = re.sub(r"(?i)\S+\.project\.agentspace|\S+@\S+|[A-Za-z0-9+/_=-]{32,}", "<masked>", tail)
        tail = re.sub(r"[\x00-\x1f\x7f]", " ", tail)
        detail = f"{probe} failed, {new.ended(code)}. Last line — {tail}"
        print(detail, flush=True)
        raise Failed(detail)
    return str(out).strip()


@contextlib.contextmanager
def point(report: Report, name: str) -> Generator[None]:
    """A missing answer fails its row. Independent probes still run."""
    try:
        yield
    except Exception as exc:  # A raw exception can contain command output, identifiers or paths.
        reason = str(exc) if isinstance(exc, Failed) else type(exc).__name__
        if name not in report.rows:
            report.record(name, False, reason)
        elif report.rows[name][0]:
            raise


def remote(platform: str, script: str) -> str:
    if platform == WIN:
        data = "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; " + script
        return (
            "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -EncodedCommand "
            + base64.b64encode(data.encode("utf-16-le")).decode()
        )
    return script


@dataclass(frozen=True)
class Host:
    group: Group
    name: str

    @property
    def key(self) -> str:
        if self.name == "architect":
            return self.group.project
        return f"{self.group.project}.{self.group.platform.replace('/', '-')}.{self.name}"

    @property
    def stable(self) -> str:
        return f"{self.group.project}-{self.name}.{self.group.project}.project.agentspace"

    def record(self) -> Document:
        rows = json.loads((self.group.home / ".agentspace/hosts.json").read_bytes())["hosts"]
        (row,) = (
            r
            for r in rows
            if r["project"] == self.group.project
            and r.get("platform", ARM) == self.group.platform
            and r.get("host", "architect") == self.name
        )
        prefix = "agentspace-host-" if self.group.platform == ARM else "agentspace-windows-amd64-host-"
        expected = prefix + self.group.project + ("" if self.name == "architect" else "--" + self.name)
        require(row["stack"] == expected and row["state"] == "ready", "Unexpected host record")
        return row

    def ec2(self, action: str, *args: str) -> Document:
        return json.loads(
            run(
                self.group,
                [AWS, "ec2", action, *args, "--region", self.record().get("region", "us-east-2"), "--output", "json"],
                f"EC2 {action} for {self.name}",
            )
        )


@dataclass(frozen=True)
class Lease:
    host: Host
    identity: str
    alias: str
    began: float
    ended: float
    new: bool

    def call(self, verb: str) -> Document:
        doc = document(self.host.group.cli("lease", verb, self.identity))
        require(
            doc["id"] == self.identity
            and doc["project"] == self.host.group.project
            and doc["platform"] == self.host.group.platform
            and doc.get("host", "architect") == self.host.name,
            "Lease changed its host",
        )
        return doc

    def ssh(self, script: str, alias: str | None = None, *, probe: str) -> str:
        command = new.BASH if self.host.group.platform == ARM else new.fleet.BOOTSTRAP
        if self.host.group.platform == WIN:
            script = "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'\n" + script
        return run(
            self.host.group,
            [SSH, *OPTIONS, alias or self.alias, command],
            f"{probe} on {self.host.name}",
            script.rstrip().encode() + b"\n#fleet-end",
        )


def create(
    host: Host,
    disk: str | None,
    size: str,
    *,
    gpu: bool = False,
    legacy: bool = False,
    start: threading.Barrier | None = None,
) -> Lease:
    group = host.group
    args = [
        "lease",
        "create",
        "--project",
        group.project,
        "--platform",
        group.platform,
        "--size",
        size,
        "--for",
        "agentspace",
        "--label",
        "0615-check",
        "--wait",
    ]
    if not legacy:
        args += ["--host", host.name]
    if disk:
        args += ["--disk", disk]
    if gpu:
        args += ["--gpu", "l4"]
    if start:
        start.wait(60)
    began = time.time()
    reply = group.cli(*args)
    ended = time.time()
    doc = document(reply)
    require(
        doc["project"] == group.project
        and doc.get("host") == (None if legacy else host.name)
        and doc["state"] == "ready"
        and doc["platform"] == group.platform
        and doc["size"] == size,
        "Ready lease does not match its request",
    )
    require(not gpu or doc.get("gpu") == "l4", "Missing GPU")
    alias = doc["ssh"]["host_alias"]
    require(
        bool(re.fullmatch(rf"agentspace-{re.escape(group.project)}-[a-f0-9]{{8}}", alias))
        and alias.endswith("-" + doc["id"][:8]),
        "Unexpected lease connection name",
    )
    new = f"Host {host.name} of {group.project} is new, and is made for this lease." in reply[2].partition("\n")[0]
    return Lease(host, doc["id"], alias, began, ended, new)


def together(hosts: list[Host], disk: str | None = None, *, gpu: bool = False) -> list[Lease]:
    for host in hosts:
        host.group.reserve(host.name, disk)
    start = threading.Barrier(len(hosts) + 1)
    with concurrent.futures.ThreadPoolExecutor(len(hosts)) as pool:
        pending = [
            pool.submit(create, h, disk, "xl" if gpu else "l" if h.group.platform == WIN else "m", gpu=gpu, start=start)
            for h in hosts
        ]
        # Leave room in the same wall-clock second even on a busy laptop.
        time.sleep(1.05 - time.time() % 1)
        start.wait(60)
        return [f.result() for f in pending]


def same_second(leases: list[Lease], count: int) -> bool:
    return (
        len(leases) == count
        and len({int(x.began) for x in leases}) == 1
        and len({x.identity for x in leases}) == count
        and len({x.alias for x in leases}) == count
        and len({x.host.record()["instance_id"] for x in leases}) == count
    )


def elapsed(leases: list[Lease]) -> float:
    return max(x.ended for x in leases) - min(x.began for x in leases)


def tags(row: Document) -> dict[str, str]:
    return {t["Key"]: t["Value"] for t in row["Tags"]}


def volume(host: Host) -> str:
    return host.group.bind_disk(host.name, host.record()["instance_id"])


def guest_guard(lease: Lease) -> str:
    """The marker and its identity check run in the same SSH connection. Only a digest goes in the command."""
    digest = hashlib.sha256(lease.host.record()["instance_id"].encode("ascii")).hexdigest()
    if lease.host.group.platform == ARM:
        return f"""set -eu
url=http://169.254.169.254/latest
t=$(curl -fsS --max-time 5 -X PUT -H 'X-aws-ec2-metadata-token-ttl-seconds: 60' "$url/api/token")
v=$(printf 'X-aws-ec2-metadata-token: %s\\n' "$t" | curl -fsS --max-time 5 -H @- "$url/meta-data/instance-id")
test "$(printf %s "$v" | sha256sum | cut -d ' ' -f 1)" = "{digest}" || {{ echo "Wrong guest" >&2; exit 11; }}
"""
    return f"""$u='http://169.254.169.254/latest'
$t=Invoke-RestMethod -NoProxy -TimeoutSec 5 -Method Put -Uri "$u/api/token" -Headers @{{'X-aws-ec2-metadata-token-ttl-seconds'='60'}}
$v=Invoke-RestMethod -NoProxy -TimeoutSec 5 -Uri "$u/meta-data/instance-id" -Headers @{{'X-aws-ec2-metadata-token'=$t}}
if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::ASCII.GetBytes($v))) -ne '{digest}') {{exit 1}}
"""


def project_tag(lease: Lease) -> bool:
    # The guest returns only a match bit. Neither the IMDSv2 token nor the tag leaves it.
    expected = lease.host.record()["stack"]
    script = f"""set -eu
url=http://169.254.169.254/latest
t=$(curl -fsS --max-time 5 -X PUT -H 'X-aws-ec2-metadata-token-ttl-seconds: 60' "$url/api/token")
v=$(printf 'X-aws-ec2-metadata-token: %s\\n' "$t" | curl -fsS --max-time 5 -H @- "$url/meta-data/tags/instance/project")
test "$v" = "{expected}" || {{ echo "Wrong project tag" >&2; exit 10; }}
echo Match"""
    return lease.ssh(script, probe="Project tag") == "Match"


def marker(lease: Lease, other: str, *, write: bool = False, alias: str | None = None) -> bool:
    """Exclusive writes on the mounted data disk. Check the sibling's absence after both writes."""
    name = lease.host.name
    value = f"{lease.host.group.project}-{name}"
    if lease.host.group.platform == ARM:
        command = "set -eu; cd /data/pair-proof; mountpoint -q .; "
        if write:
            command += f"set -C; printf %s {value} > {name}; "
        command += f"test ! -e {other}; sha256sum {name} | cut -d ' ' -f 1"
    else:
        command = r"Set-Location D:\; "
        if write:
            command += f"$f=[IO.File]::Open('D:\\{name}','CreateNew'); try {{ $f.Write([Text.Encoding]::ASCII.GetBytes('{value}')) }} finally {{ $f.Dispose() }}; "
        command += f"if(Test-Path {other}){{exit 1}}; (Get-FileHash {name}).Hash"
    return (
        lease.ssh(guest_guard(lease) + command, alias, probe="File write" if write else "File read").lower()
        == hashlib.sha256(value.encode()).hexdigest()
    )


def pair(report: Report, group: Group) -> tuple[Lease, Lease]:
    linux = group.platform == ARM
    title = "Linux" if linux else "Windows"
    leases = together([Host(group, "0615-proof-a"), Host(group, "0615-proof-b")], "pair-proof:32" if linux else "D:32")
    a, b = leases
    valid = same_second(leases, 2)
    report.record(
        title + " pair",
        valid,
        f"2 ready in {elapsed(leases):.1f}s. Starts {abs(a.began - b.began):.3f}s apart. Distinct hosts in one second = {valid}",
    )
    require(valid, "Invalid pair")
    with point(report, title + " disks"):
        check_disks(report, title, leases)
    return a, b


def check_disks(report: Report, title: str, leases: list[Lease]) -> None:
    a, b = leases
    linux = title == "Linux"
    volumes = [volume(x.host) for x in leases]
    right = len(set(volumes)) == 2
    print(f"{title} disks. Verified both attachments and host tags, distinct volumes = {right}", flush=True)
    project = [project_tag(x) for x in leases] if linux else []
    if linux:
        print(f"Linux disks. Guest project tags matched {sum(project)}/2", flush=True)
    require(right and all(project), "Wrong volume or project tag")
    writes = [marker(a, b.host.name, write=True), marker(b, a.host.name, write=True)]
    reads = [marker(a, b.host.name), marker(b, a.host.name)]
    ok = all(writes + reads) and (linux or all(x.new for x in leases))
    report.record(
        title + " disks",
        ok,
        f"Distinct tagged volumes attached. Project tags matched {sum(project)}/{len(project)}. Own hashes alone {sum(reads)}/2",
    )


def states(group: Group) -> dict[str, Document]:
    text = group.operator("status", "-All")
    result: dict[str, Document] = {}
    for block in re.split(r"(?m)^Host +", text)[1:]:
        key = block.split()[0]
        require(key not in result, "Repeated status")
        result[key] = dict(re.findall(r"(?m)^(Hostname|State|Last used|Leases|Type|Instance) +([^\r\n]+)", block))
    return result


def stopped(a: Lease, b: Lease) -> bool:
    end = time.monotonic() + 600
    while time.monotonic() < end:
        current = states(a.host.group)
        if current[b.host.key]["State"] != "running":
            return False
        if current[a.host.key]["State"] == "stopped":
            return (
                a.call("get")["state"] == "released"
                and b.call("get")["state"] == "ready"
                and current[b.host.key]["Instance"] == b.host.record()["instance_id"]
                and current[a.host.key]["Instance"] == a.host.record()["instance_id"]
            )
        time.sleep(10)
    return False


def holder(lease: Lease) -> tuple[int, str]:
    path = lease.host.group.home / ".agentspace" / f"board-holder.{lease.host.key}.json"
    data = json.loads(path.read_bytes())
    require(
        data["host"] == lease.host.name and data["lease_id"] == lease.identity and data["alias"] == lease.alias,
        "The board holder names another host or lease",
    )
    return data["pid"], data["process_started_at"]


def board(lease: Lease) -> bool:
    command = "curl -fsS -o /dev/null --max-time 5 http://127.0.0.1:8811/ && echo Board"
    if lease.host.group.platform == WIN:
        command = "curl.exe -fsS -o NUL --max-time 5 http://127.0.0.1:8811/; if(!$LASTEXITCODE){'Board'}"
    return lease.ssh(command, probe="Board") == "Board"


class Connection:
    """One SSH process with an explicit response to each challenge. No reconnect."""

    def __init__(self, lease: Lease, alias: str) -> None:
        group = lease.host.group
        echo = (
            "cat" if group.platform == ARM else "while($null -ne ($k=[Console]::ReadLine())){[Console]::WriteLine($k)}"
        )
        self.process = subprocess.Popen(
            [SSH, *OPTIONS, alias, remote(group.platform, echo)],
            cwd=group.home,
            env=group.env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        self.lines: queue.Queue[bytes] = queue.Queue()
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def read(self) -> None:
        if self.process.stdout:
            for line in self.process.stdout:
                self.lines.put(line.strip())
        self.lines.put(b"")

    def responds(self) -> bool:
        if not self.process.stdin or self.process.poll() is not None:
            return False
        word = secrets.token_hex(12).encode()
        self.process.stdin.write(word + b"\n")
        self.process.stdin.flush()
        return self.lines.get(timeout=90) == word

    def close(self) -> None:
        with self.process:
            if self.process.stdin:
                self.process.stdin.close()
            try:
                self.process.wait(15)
            except subprocess.TimeoutExpired:
                self.process.kill()  # Only this run's SSH process, by its held handle.
        self.reader.join(5)


def console(lease: Lease) -> bool:
    host = lease.host
    instance = host.record()["instance_id"]
    result = host.ec2("describe-instances", "--instance-ids", instance)
    (row,) = result["Reservations"][0]["Instances"]
    platform = "Linux/arm64" if host.group.platform == ARM else "Win/amd64"
    return (
        row["InstanceId"] == instance
        and tags(row)["Name"] == f"agentspace - project: agentspace - {platform} - {host.name} - #0615-check"
    )


def release_one(report: Report, a: Lease, b: Lease) -> None:
    group = a.host.group
    group.start_keeper()
    end = time.monotonic() + 240
    while True:
        try:
            owners = (holder(a), holder(b))
            if owners[0] != owners[1] and board(a) and board(b):
                break
        except FileNotFoundError, Failed:
            pass
        require(time.monotonic() < end, "Failed to confirm two board connections")
        time.sleep(30)
    with contextlib.closing(Connection(b, b.host.stable)) as session:
        require(session.responds(), "No session before release")
        began = time.monotonic()
        require(a.call("release")["state"] == "released", "Release failed")
        down = stopped(a, b)
        alive = session.responds()
        kept = holder(b) == owners[1] and board(b)
        files = marker(b, a.host.name, alias=b.host.stable)
        lines = (group.home / ".agentspace/release.log").read_text(encoding="utf-8").splitlines()
        logged = any(
            line.endswith(
                f" lease={a.identity} stop asked project={group.project} platform={group.platform} host={a.host.key}"
            )
            for line in lines
        )
        ok = down and alive and kept and files and logged
        report.record(
            ("Linux" if group.platform == ARM else "Windows") + " stop",
            ok,
            f"After {time.monotonic() - began:.1f}s only first stopped = {down}. Stop logged = {logged}. Same session = {alive}, same board holder and HTTP = {kept}, hash = {files}",
        )
        require(ok, "Release isolation failed")


def status(report: Report, a: Lease, b: Lease) -> None:
    current = states(a.host.group)
    ok = set(current) == {a.host.key, b.host.key} and all(
        x.new
        and current[x.host.key]["Hostname"] == x.host.name
        and current[x.host.key]["Last used"] == "now"
        and current[x.host.key]["Leases"] == "1 live"
        and console(x)
        for x in (a, b)
    )
    report.record(
        "Status",
        ok,
        f"Two new names announced, last used now, one live lease each and both console names with label = {ok}",
    )


def recorded(path: pathlib.Path, offset: int, expected: dict[str, Host]) -> bool:
    with path.open("rb") as log:
        log.seek(offset)
        found: set[str] = set()
        for line in log:
            if not line.endswith(b"\n") or not any(text.encode() in line for text in expected):
                continue
            row = json.loads(line)
            if row.get("form") != "request":
                continue
            body = json.loads(row["body"])
            text = body.get("text", "").strip()
            if text in expected:
                host = expected[text]
                if (body["project"], body["host"]) != (host.group.project, host.key):
                    return False
                found.add(text)
    return found == expected.keys()


def requests(report: Report, a: Lease, b: Lease) -> None:
    log = pathlib.Path(os.environ["USERPROFILE"]) / ".agentspace/requests.log"
    offset = log.stat().st_size if log.exists() else 0
    expected = {f"Check 0615 {secrets.token_hex(12)}. No reply needed.": x.host for x in (a, b)}
    for text, lease in zip(expected, (a, b), strict=True):
        sent = lease.ssh(f"printf '%s' '{text}' | agentspace-ask", probe="Request")
        require(sent.startswith("agentspace-ask: Sent to agentspace's keeper."), "Request did not send")
    deadline = time.monotonic() + 180
    while not (ok := log.exists() and recorded(log, offset, expected)) and time.monotonic() < deadline:
        time.sleep(5)
    report.record("Requests", ok, f"Two new requests received with matching project and host = {ok}")


def refusals(report: Report, a: Lease, b: Lease) -> None:
    group = a.host.group
    base = ("lease", "create", "--project", group.project, "--size", "m")
    before = document(group.cli("lease", "list", "--project", group.project, "--all"))
    records = group.home / ".agentspace/leases.json"
    original = json.loads(records.read_bytes())
    for inventory in (original, before):
        require(
            len(inventory["leases"]) == 2 and {row["id"] for row in inventory["leases"]} == {a.identity, b.identity},
            "Missing original leases",
        )
    results: list[bool] = []
    for extra, platform in (
        ((), ARM),
        (("--yes",), ARM),
        (("--host", "host-001"), ARM),
        (("--host", a.host.name), "linux/amd64"),
    ):
        code, out, err = group.cli(*base, "--platform", platform, *extra)
        # A cross-platform conflict can follow the initial reading of the request on stderr.
        error: dict[str, str] = json.loads(err.strip().splitlines()[-1])
        require(set(error) == {"code", "field", "message"}, "Unexpected refusal document")
        missing = "--host" not in extra
        ok = (
            code == 2
            and not out
            and error["code"] == ("usage" if missing else "invalid_value")
            and error["field"] == "host"
        )
        if missing:
            ok &= all(f"{x.host.name} ({ARM})" in error["message"] for x in (a, b))
        if platform != ARM:
            ok &= ARM in error["message"]
        results.append(
            ok
            and original == json.loads(records.read_bytes())
            and before == document(group.cli("lease", "list", "--project", group.project, "--all"))
        )
    report.record(
        "Refusals",
        all(results),
        f"Missing host with and without yes, empty meaning and wrong platform refused without a record {sum(results)}/4",
    )


def idle(report: Report, a: Lease, b: Lease) -> None:
    """Measure by the keeper's last proof and the release timestamp as well as a monotonic clock."""
    start = time.monotonic()
    require(a.call("touch")["state"] == "ready", "No initial proof")
    turns = 0
    while time.monotonic() - start < 80 * 60:
        require(b.call("touch")["state"] == "ready" and marker(b, a.host.name), "The active sibling failed")
        turns += 1
        quiet = a.call("get")
        if quiet["state"] == "released":
            break
        require(quiet["state"] == "ready", "Unexpected quiet lease state")
        time.sleep(120)
    else:
        raise Failed("Idle release did not happen within 80 minutes")
    duration = time.monotonic() - start
    down = stopped(a, b)
    lines = (a.host.group.home / ".agentspace/idle.log").read_text(encoding="utf-8")
    (proof,) = re.findall(
        rf"alive acted project={re.escape(a.host.group.project)} platform={ARM} host={re.escape(a.host.key)} last=(\S+) released=1 of=1\b",
        lines,
    )
    seconds = (
        datetime.datetime.fromisoformat(quiet["released_at"]) - datetime.datetime.fromisoformat(proof)
    ).total_seconds()
    ok = duration >= 3600 and seconds >= 3600 and turns >= 2 and down
    report.record(
        "Idle",
        ok,
        f"Last proof to release {seconds:.0f}s, elapsed {duration:.1f}s, sibling reads {turns}. Only idle stopped = {down}",
    )
    require(ok, "Idle isolation failed")


type Snapshot = tuple[str, str, bytes, tuple[bytes, ...]]


def snapshot(lease: Lease) -> Snapshot:
    host = lease.host
    alias = (host.group.ssh / "agentspace.d" / f"agentspace-project.{host.key}").read_bytes()
    keys = (host.group.home / ".agentspace/known_hosts").read_bytes().splitlines()
    own = tuple(k for k in keys if k.split()[:1] == [f"agentspace-host.{host.key}".encode()])
    require(bool(own) and host.stable.encode() in alias, "No host key or stable name")
    return host.record()["instance_id"], volume(host), alias, own


def resize(report: Report, a: Lease, b: Lease) -> tuple[Lease, Snapshot]:
    before = snapshot(b)
    original_volume = volume(a.host)
    old_type = a.host.record()["instance_type"]
    with contextlib.closing(Connection(b, b.host.stable)) as session:
        require(session.responds(), "No session before resize")
        resized = create(a.host, "pair-proof:32", "l")
        ok = (
            resized.identity != a.identity
            and not resized.new
            and a.host.record()["instance_type"] != old_type
            and volume(a.host) == original_volume
            and marker(resized, b.host.name)
            and session.responds()
            and marker(b, a.host.name)
            and snapshot(b) == before
        )
        report.record(
            "Resize",
            ok,
            f"Changed type in {resized.ended - resized.began:.1f}s. Both hashes and live sibling unchanged = {ok}",
        )
        require(ok, "Resize isolation failed")
    return resized, before


def idle_and_retire(report: Report, a: Lease, b: Lease, before: Snapshot) -> None:
    group = a.host.group
    idle(report, a, b)
    group.retire(a.host.name)
    current = states(group)
    kept = (
        set(current) == {b.host.key}
        and current[b.host.key]["State"] == "running"
        and snapshot(b) == before
        and marker(b, a.host.name, alias=b.host.stable)
        and b.call("get")["state"] == "ready"
    )
    report.record(
        "Retire", kept, f"Only survivor remains. Same instance, disk, file, stable alias and host key = {kept}"
    )


def config(group: Group, name: str) -> list[str]:
    text = run(group, [SSH, "-G", name], "SSH configuration")
    keys = {"hostkeyalias", "identityfile", "proxycommand", "user", "remoteforward"}
    selected = [line for line in text.splitlines() if line.partition(" ")[0] in keys]
    require(keys - {"remoteforward"} <= {s.partition(" ")[0] for s in selected}, "Incomplete SSH configuration")
    return selected


def upgrade(report: Report, group: Group) -> None:
    host = Host(group, "architect")
    group.reserve(host.name, "pair-proof:32")
    old = create(host, "pair-proof:32", "m", legacy=True)
    number = f"host-001.{group.project}.project.agentspace"
    file = f"agentspace-project.{group.project}"
    before = host.record()["instance_id"]
    disk = volume(host)
    require(marker(old, "absent", write=True, alias=number), "No marker before upgrade")
    with contextlib.closing(Connection(old, number)) as session:
        require(session.responds(), "No session under the old name")
        group.upgrade()
        group.operator("sync", "-Host", group.project, "-Platform", ARM)
        require(old.call("renew")["state"] == "ready", "Renewal failed")
        current = states(group)
        names = (number, host.stable, file)
        settings = [config(group, n) for n in names]
        ok = (
            current[host.key]["Hostname"] == "architect"
            and host.record()["instance_id"] == before
            and volume(host) == disk
            and settings[0] == settings[1] == settings[2]
            and all(marker(old, "absent", alias=n) for n in names)
            and session.responds()
        )
        report.record(
            "Upgrade",
            ok,
            f"Same host, open session and disk hash through v1.22 upgrade, all three SSH names agree = {ok}",
        )


def gpu_pair(report: Report, group: Group) -> None:
    leases = together([Host(group, "0615-gpu-a"), Host(group, "0615-gpu-b")], gpu=True)
    command = r"""$s=& 'C:\Program Files\Tailscale\tailscale.exe' status --json | ConvertFrom-Json
if($LASTEXITCODE -ne 0 -or $s.BackendState -ne 'Running' -or !$s.Self.Online){exit 1}
$s.Self.DNSName.Split('.')[0]"""
    names = [x.ssh(command, probe="Tailscale") for x in leases]
    ok = (
        len(set(names)) == 2
        and names == [f"{group.project}-{x.host.name}" for x in leases]
        and len({x.host.record()["instance_id"] for x in leases}) == 2
    )
    report.record("GPU", ok, f"Two GPU hosts online under their own Tailscale names = {ok}")


def ninth(report: Report, group: Group) -> None:
    eight = together([Host(group, f"0615-limit-{i}") for i in range(8)])
    host = Host(group, "0615-limit-8")
    group.reserve(host.name, None)
    doc = document(
        group.cli(
            "lease",
            "create",
            "--project",
            group.project,
            "--host",
            host.name,
            "--platform",
            ARM,
            "--size",
            "m",
            "--for",
            "agentspace",
            "--label",
            "0615-check",
        )
    )
    ok = (
        doc["state"] == "unsatisfiable"
        and doc["project"] == group.project
        and doc["host"] == host.name
        and len(doc["reasons"]) == 1
        and doc["reasons"][0]["code"] == "no_capacity"
        and "keeper" in doc["reasons"][0]["message"]
        and "8" in doc["reasons"][0]["message"]
        and set(states(group)) == {x.host.key for x in eight}
    )
    report.record("Ninth", ok, f"Eight hosts ready, ninth refused for project limit = {ok}")


def finish_group(group: Group) -> list[str]:
    try:
        left = group.close()
    except Exception:  # noqa: BLE001  # Each reservation still needs cleanup, without leaking the error's values.
        return [group.project]
    return left


@contextlib.contextmanager
def managed(report: Report, group: Group) -> Generator[Group]:
    try:
        yield group
    finally:
        left = finish_group(group)
        report.left.extend(left)
        require(not left, "Resources remain, no further hosts permitted in this wave")


def twelve(report: Report, lab: Lab) -> None:
    with managed(report, lab.group("many", ARM, limit=12)) as one:
        shared = together([Host(one, f"0615-speed-{i}") for i in range(12)])
        valid = same_second(shared, 12)
        first = elapsed(shared)
    groups: list[Group] = []
    try:
        for i in range(12):
            groups.append(lab.group(f"solo{i}", ARM))
        separate = together([Host(g, f"0615-speed-{i}") for i, g in enumerate(groups)])
        valid &= same_second(separate, 12) and len({g.project for g in groups}) == 12
        second = elapsed(separate)
    finally:
        with concurrent.futures.ThreadPoolExecutor(12) as pool:
            for left in pool.map(finish_group, groups):
                report.left.extend(left)
    require(first > 0 and second > 0, "Nonpositive wave duration")
    delta = 100 * (first - second) / second
    report.record(
        "Twelve",
        valid and 100 * first <= 115 * second,
        f"All ready from same-second starts in each wave = {valid}. One project {first:.2f}s, twelve projects {second:.2f}s. "
        f"One project relative to twelve {delta:+.2f}% (limit +15%)",
    )


def check(report: Report, lab: Lab, trial: str | None) -> None:
    # The idle hour overlaps the independent groups. At most 2 + 12 hosts, 2 GPUs.
    with concurrent.futures.ThreadPoolExecutor(1) as pool:
        legacy = pool.submit(legacy_check, report, lab) if trial == "stop" else None
        with managed(report, lab.group("pair", ARM)) as group:
            a, b = pair(report, group)
            if trial == "pair":
                return
            if trial in (None, "refusals"):
                with point(report, "Status"):
                    status(report, a, b)
                with point(report, "Refusals"):
                    refusals(report, a, b)
                with point(report, "Requests"):
                    requests(report, a, b)
                if trial == "refusals":
                    return
            with point(report, "Linux stop"):
                release_one(report, a, b)
            if legacy is not None:
                legacy.result()
                return
            other = pool.submit(other_groups, report, lab)
            if report.rows["Linux stop"][0]:
                with point(report, "Resize"):
                    resized, before = resize(report, a, b)
                    with point(report, "Idle"):
                        idle_and_retire(report, resized, b, before)
        other.result()


def legacy_check(report: Report, lab: Lab) -> None:
    with managed(report, lab.group("old", ARM, legacy=True)) as group:
        with point(report, "Upgrade"):
            upgrade(report, group)


def other_groups(report: Report, lab: Lab) -> None:
    legacy_check(report, lab)
    with managed(report, lab.group("win", WIN)) as group:
        with point(report, "Windows pair"):
            a, b = pair(report, group)
            with point(report, "Windows stop"):
                release_one(report, a, b)
    with managed(report, lab.group("gpu", WIN, gpu=True)) as group:
        with point(report, "GPU"):
            gpu_pair(report, group)
    with managed(report, lab.group("limit", ARM)) as group:
        with point(report, "Ninth"):
            ninth(report, group)
    twelve(report, lab)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--commit", required=True, help="Pushed program commit. Reuses its complete cached build")
    parser.add_argument(
        "--confirm", required=True, choices=["0615"], help="Create and retire this run's throwaway hosts"
    )
    trials = parser.add_mutually_exclusive_group()
    trials.add_argument(
        "--refusals",
        dest="trial",
        action="store_const",
        const="refusals",
        help="Linux pair and disks, status, refused requests and delivery to the keeper",
    )
    trials.add_argument("--pair", dest="trial", action="store_const", const="pair", help="Linux disks only")
    trials.add_argument(
        "--stop", dest="trial", action="store_const", const="stop", help="Linux pair, release and v1.22 upgrade"
    )
    args = parser.parse_args()
    report = Report()
    try:
        require(os.name == "nt", "Only the keeper's laptop runs this command")
        lab = Lab(args.commit, None if args.trial in ("pair", "refusals") else OLD)
        check(report, lab, args.trial)
    except Failed as exc:
        report.aborted = True
        print(f"Stopped. {exc}")
    except (Exception, KeyboardInterrupt) as exc:  # noqa: BLE001  # No command errors, paths or identifiers in the transcript.
        report.aborted = True
        lines = [
            str(frame.lineno)
            for frame in traceback.extract_tb(exc.__traceback__)
            if pathlib.Path(frame.filename).name in ("several-hosts.py", "several_hosts_lab.py")
        ]
        print(f"Stopped. {type(exc).__name__} during the live check at lines {', '.join(lines)}")
    finally:
        report.record(
            "Cleanup",
            not report.left,
            "Left for the keeper " + ", ".join(report.left) if report.left else "Nothing left on the group lists",
        )
    return report.finish()


if __name__ == "__main__":
    raise SystemExit(main())
