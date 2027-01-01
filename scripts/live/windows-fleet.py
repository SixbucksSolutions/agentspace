# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""On the laptop, makes, wakes, puts to sleep and retires the Windows test fleet, and passes its work on (#0629, D238).

RFC 2119 keywords; the capitals are load-bearing. Process tool, not product. docs/windows-tests.md is the guide.

    uv run scripts\live\windows-fleet.py <command> --fleet <file> ...

- Only <card>-win-<nn>-tests of agentspace-tests or, on older builds, the project v<card>-win-<nn> is a fleet host.
  Every action MUST use the same name for the lease, its release, ssh and the operator.
- It starts ssh, `agentspace` and, in retire alone, `agentspace-operator`. No scp, no aws and no shell.
- relay passes PowerShell scripts from agentspace's EC2 host to the fleet's hosts, and wakes and puts them to sleep. It
  runs nothing on the laptop for it, copies no key, and masks every answer before it leaves. Nothing that comes over it
  can make or retire a host.
- make takes --license-accepted, which says that the owner accepted Microsoft's license of the C++ Build Tools for these
  hosts (D211 R6). An agent MUST NOT give it without that word.
- retire destroys each host with its disk, one at a time (#0628). It takes the fleet's card in --confirm.
- It reads no credential and prints no ID. It ends only what it started itself. Ctrl+C ends it.

Exit 0: all done. 1: some host failed, each named. 2: refused before anything was done.
"""

import argparse
import base64
import collections
import datetime
import json
import os
import pathlib
import queue
import re
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from collections.abc import Callable, Iterable
from typing import Any, TypeGuard

WINDOWS = os.name == "nt"
HERE = pathlib.Path(__file__).resolve().parent
INSTALLED = pathlib.Path.home() / ".agentspace" / "bin"
SSH = os.environ.get("WINDOWS_FLEET_SSH") or (r"C:\Windows\System32\OpenSSH\ssh.exe" if WINDOWS else "ssh")
AGENTSPACE = os.environ.get("WINDOWS_FLEET_AGENTSPACE") or str(INSTALLED / ("agentspace" + ".exe" * WINDOWS))
OPERATOR = os.environ.get("WINDOWS_FLEET_OPERATOR") or str(INSTALLED / ("agentspace-operator" + ".exe" * WINDOWS))
PAUSE = float(os.environ.get("WINDOWS_FLEET_PAUSE") or 15)  # Seconds between polls. The tests set it.
OPTIONS = [
    "-T",
    "-o",
    "BatchMode=yes",
    "-o",
    "ClearAllForwardings=yes",
    "-o",
    "ServerAliveInterval=15",
    "-o",
    "ConnectTimeout=60",
]
PLATFORM = "windows/amd64"
TEST_PROJECT = "agentspace-tests"
TEST_PLATFORMS = (PLATFORM, "linux/arm64")
READY_SECONDS, ANSWER_SECONDS, TOO_OLD = 30 * 60, 8 * 60, 4 * 3600
STATES = ("named", "made", "set up", "retired")
MOST_TEXT = 3_000_000
# What each script goes through on a host: it is read whole from standard input, so a connection that is cut off before
# the end runs nothing of it unless the host took the cut for the end. The first line stamps the host's proof of life.
BOOT = r"""$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'
try { [IO.File]::SetLastWriteTimeUtc('C:\ProgramData\agentspace\alive',[DateTime]::UtcNow) } catch { }
[Console]::InputEncoding=[Text.UTF8Encoding]::new($false); [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$t=[Console]::In.ReadToEnd(); $end="#fleet-end"
if (-not $t.EndsWith($end)) { 'The script came cut off, and nothing of it was run'; exit 98 }
$d='C:\relay'; [void][IO.Directory]::CreateDirectory($d)
$f=$d + '\' + [guid]::NewGuid().ToString('N') + '.ps1'; [IO.File]::WriteAllText($f,$t,[Text.UTF8Encoding]::new($false))
$c=99
try { & (Get-Process -Id $PID).Path -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $f 2>&1 | ForEach-Object { [Console]::Out.WriteLine([string]$_) }; $c=$LASTEXITCODE } finally { [IO.File]::Delete($f) }
exit $c
"""
# The service accepting this connection can still have its PATH from before PowerShell was installed (D255 H4).
BOOTSTRAP = (
    "C:/Progra~1/PowerShell/7/pwsh.exe -NoProfile -NonInteractive -EncodedCommand "
    + base64.b64encode(BOOT.encode("utf-16-le")).decode()
)
print_lock = threading.Lock()


class Refused(Exception):
    """Nothing was done, and why."""


class Trouble(Exception):
    """One host's failure, in words that hold no ID."""


def say(text: str) -> None:
    with print_lock:
        print(text, flush=True)


def clock() -> str:
    return time.strftime("%I:%M%p").lstrip("0").lower()


# ---- The mask ---------------------------------------------------------------------------------------------------------

BEFORE, AFTER = r"(?<![0-9A-Za-z])", r"(?![0-9A-Za-z])"
UUID = r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}"
# In this order. No value's pattern takes a quote or a backslash, so a JSON line that is masked is still JSON. A quote after
# `token:` that ends a JSON text, with `, "` or a bracket after it, opens no value. A key that holds one of the five words
# MUST NOT have a value without quotes, since that value is taken out.
MASKS = [
    (re.compile(p, f), to)
    for p, f, to in (
        (r"-----BEGIN [A-Z ]*PRIVATE KEY-----[^\"]*?-----END [A-Z ]*PRIVATE KEY-----", 0, "<private key>"),
        (r"-----BEGIN [A-Z ]*PRIVATE KEY-----(?:[A-Za-z0-9+/=\s]|\\[rn])*", 0, "<private key>"),
        (
            r"\b(?:ssh-(?:rsa|dss|ed25519)|ecdsa-sha2-nistp\d+|sk-[a-z0-9-]+@openssh\.com)(?:-cert-v01@openssh\.com)?\s+[A-Za-z0-9+/=]{20,}",
            0,
            "<ssh key>",
        ),
        (BEFORE + r"AAAA[BCE][A-Za-z0-9+/=]{40,}", 0, "<ssh key>"),
        (BEFORE + r"agentspace-[a-z0-9-]+-[0-9a-f]{8}" + AFTER, re.I, "<alias>"),
        (BEFORE + r"[a-z0-9-]+\.[a-z0-9-]+\.project\.agentspace" + AFTER, re.I, "<alias>"),
        (BEFORE + r"agentspace-host\.[a-z0-9.-]+" + AFTER, re.I, "<alias>"),
        (BEFORE + r"host-\d+(?:\.[a-z0-9-]+)+\.agentspace" + AFTER, re.I, "<alias>"),
        (r"\barn:aws[a-z-]*:[^\s\"'\\<>]+", re.I, "<arn>"),
        (BEFORE + r"(?:AKIA|ASIA|AROA|AIDA|AGPA|ANPA|AIPA|ABIA|ACCA)[A-Z0-9]{12,}" + AFTER, 0, "<access key>"),
        (
            r"((?:token|secret|password|passwd|api_?key)[\w-]*\\?[\"']?\s*[=:]\s*\\?[\"'])(?!, ?\"|[\]}])[^\"'\\]+",
            re.I,
            r"\1<secret>",
        ),
        (
            r"((?:token|secret|password|passwd|api_?key)[\w-]*\\?[\"']?\s*[=:]\s*\\?[\"']?)[^\s\"'\\,;}\]]+",
            re.I,
            r"\1<secret>",
        ),
        (BEFORE + UUID + AFTER, re.I, "<uuid>"),
        (r"S-1-5-21-[\d-]+", re.I, "<sid>"),
        (BEFORE + r"(i|vpc|subnet|sg|ami|vol|eni|snap|igw|rtb)-[0-9a-f]{8,17}" + AFTER, re.I, r"<\1>"),
        (BEFORE + r"EC2AMAZ-[A-Z0-9]+", re.I, "<computer>"),
        (BEFORE + r"WIN-[A-Z0-9]{8,12}" + AFTER, 0, "<computer>"),
        (BEFORE + r"(?:ip|ec2)-\d+-\d+-\d+-\d+(?:\.[a-z0-9.-]*internal)?", re.I, "<computer>"),
        (r"(?<!\d)(?<!\d\.)(?!127\.)\d{1,3}(?:\.\d{1,3}){3}(?!\d)", 0, "<address>"),
        (BEFORE + r"\d{12}" + AFTER, 0, "<account>"),
    )
]


def mask(text: str, names: Iterable[str] = ()) -> str:
    """Every answer goes through this before it leaves the laptop. A SHA-256 and a git SHA are left as they are."""
    for name in names:
        text = re.sub(re.escape(name), "<alias>", text, flags=re.I)
    for variable, to in (("USERPROFILE", "<profile>"), ("COMPUTERNAME", "<laptop>"), ("USERNAME", "<user>")):
        value = os.environ.get(variable, "")
        if len(value) > 1:
            for form in {value, value.replace("\\", "/"), value.replace("\\", "\\\\")}:
                text = re.sub(BEFORE + re.escape(form) + AFTER, lambda _, to=to: to, text, flags=re.I)
    for pattern, to in MASKS:
        text = pattern.sub(to, text)
    return text


# ---- The fleet file ---------------------------------------------------------------------------------------------------


def is_list(value: object) -> TypeGuard[list[Any]]:
    return isinstance(value, list)


def is_object(value: object) -> TypeGuard[dict[str, Any]]:
    """A JSON object, whose names are all text."""
    return isinstance(value, dict)


def text_of(path: pathlib.Path) -> str:
    """On Windows a file cannot be opened at the moment that another program puts a new one in its place."""
    for _ in range(20):
        try:
            return path.read_text("utf-8")
        except PermissionError:
            time.sleep(0.1)
    return path.read_text("utf-8")


def named(help_text: str) -> bool:
    """Whether this build takes the flag, as a word of its own."""
    return bool(re.search(r"(?:^|[\s\[])--host(?=[\s\]]|$)", help_text))


class Target:
    """One test host, known by the same three names from its first lease to its retire (D259 H4, H5, H7, H12)."""

    def __init__(self, project: str, platform: str, hostname: str = "") -> None:
        if hostname and not re.fullmatch(r"[0-9]{4}-[a-z0-9]+(?:-[a-z0-9]+)*", hostname):
            raise Refused("A test host's name must start with a ticket and a hyphen")
        if project == "agentspace":
            raise Refused("The project agentspace cannot be used for test hosts")
        if project == TEST_PROJECT and not hostname:
            raise Refused("A host of agentspace-tests needs a test name")
        self.project, self.platform, self.hostname = project, platform, hostname
        self.original = {"linux/arm64": "architect", "linux/amd64": "architect-amd64", "windows/amd64": "gpu-desktop"}[
            platform
        ]
        self.key = project
        if hostname or platform != "linux/arm64":
            self.key += "." + platform.replace("/", "-")
        if hostname:
            self.key += "." + hostname
        self.operator = f"{project}.{hostname}" if hostname else project
        first = f"{project}-{hostname}" if hostname else "host-001"
        self.alias = f"{first}.{project}.project.agentspace"

    def matches(self, entry: dict[str, Any], *, record: bool = False) -> bool:
        """An older record with no host belongs to H5 alone. It can never identify a ticket host."""
        return (
            entry.get("project") == self.project
            and entry.get("platform", "linux/arm64" if record else None) == self.platform
            and entry.get("host", self.original) == (self.hostname or self.original)
        )

    def host_args(self, help_text: str) -> list[str]:
        if named(help_text):
            return ["--host", self.hostname or self.original]
        if self.hostname:
            raise Refused("These programs cannot address a host with a name")
        return []


def read_fleet(path: pathlib.Path) -> dict[str, Any]:
    try:
        fleet: Any = json.loads(text_of(path))
        card: Any = fleet["card"]
        hosts: Any = fleet["hosts"]
        if not (isinstance(card, str) and re.fullmatch(r"[0-9]{4}", card)) or not is_object(hosts):
            raise ValueError
        for number, host in hosts.items():
            if (
                not re.fullmatch(r"[0-9]{2,3}", number)
                or (host["project"], host.get("host"))
                not in (
                    (f"v{card}-win-{number}", None),
                    (TEST_PROJECT, f"{card}-win-{number}-tests"),
                )
                or host["state"] not in STATES
                or not isinstance(host.get("nvme", False), bool)
            ):
                raise ValueError
            if host["made"] is not None and datetime.datetime.fromisoformat(host["made"]).tzinfo is None:
                raise ValueError
    except FileNotFoundError:
        raise Refused("There is no such fleet file") from None
    except OSError, ValueError, KeyError, TypeError, AttributeError:
        raise Refused(
            "The fleet file is cut off, or names something that is no host of a fleet, so nothing was done"
        ) from None
    return fleet


def numbers_of(text: str) -> list[str]:
    numbers: list[str] = []
    for part in text.split(","):
        m = re.fullmatch(r"([0-9]{2,3})(?:-([0-9]{2,3}))?", part.strip())
        first, last = (m[1], m[2] or m[1]) if m else ("1", "0")
        if len(first) != len(last) or int(last) < int(first):
            raise Refused(f"Hosts are given as 11-14,20, and '{part}' is not that")
        numbers += [str(n).zfill(len(first)) for n in range(int(first), int(last) + 1)]
    return list(dict.fromkeys(numbers))


class Fleet:
    """The fleet file. Two programs MAY hold it at once, a make and a relay among them, so a change reads it again."""

    def __init__(self, path: str | pathlib.Path, new_card: str | None = None) -> None:
        self.path, self.lock = pathlib.Path(path).resolve(), threading.Lock()
        if new_card is not None:
            if not re.fullmatch(r"[0-9]{4}", new_card):
                raise Refused("A card is four digits")
            if not self.path.exists():
                self.write({"card": new_card, "hosts": {}})
        initial = read_fleet(self.path)
        self.card = initial["card"]
        self.known: dict[str, tuple[str, str | None]] = {}
        self.check(initial)
        if new_card not in (None, self.card):
            raise Refused(f"This fleet file is card {self.card}'s")

    def check(self, fleet: dict[str, Any]) -> None:
        """Another process can add numbers. It cannot redirect a running relay's jobs for a number it knows."""
        if fleet["card"] != self.card:
            raise Refused("The fleet file's card has changed")
        for number, entry in fleet["hosts"].items():
            if entry["state"] != "retired":
                pair = (entry["project"], entry.get("host"))
                if self.known.setdefault(number, pair) != pair:
                    raise Refused(f"Host {number} has changed identity in the fleet file")

    def hosts(self) -> dict[str, Any]:
        with self.lock:
            fleet = read_fleet(self.path)
            self.check(fleet)
            return fleet["hosts"]

    def write(self, fleet: dict[str, Any]) -> None:
        part = self.path.with_name(f"{self.path.name}.{uuid.uuid4().hex[:8]}.part")
        with open(part, "w", encoding="utf-8") as f:
            json.dump(fleet, f, indent=1)
            f.flush()
            os.fsync(f.fileno())
        for left in range(50, -1, -1):
            try:
                os.replace(part, self.path)
                return
            except PermissionError:  # On Windows, somebody reads it at this moment.
                if not left:
                    raise
                time.sleep(0.1)

    def change(self, number: str, **what: str | bool | None) -> None:
        with self.lock, open(self.path.with_name(self.path.name + ".lock"), "a+b") as other:
            if sys.platform == "win32":
                import msvcrt

                other.seek(0)
                msvcrt.locking(other.fileno(), msvcrt.LK_LOCK, 1)  # Closing the file gives it back.
            else:
                import fcntl

                fcntl.flock(other, fcntl.LOCK_EX)
            fleet = read_fleet(self.path)
            self.check(fleet)
            before = fleet["hosts"].get(number)
            if not before or before["state"] == "retired":
                if what.get("state") != "named":
                    raise Refused(f"Host {number} is no longer in the fleet")
                before = {"project": self.project(number), "made": None, "state": "named"}
            elif what.get("state") == "named":
                raise Refused(f"Host {number} has already been added")
            fleet["hosts"][number] = before | what
            self.check(fleet)
            self.write(fleet)

    def project(self, number: str) -> str:
        return f"v{self.card}-win-{number}"

    def target(self, number: str) -> Target:
        """The recorded identity survives a change of programs. A v1.22 host is always H5's."""
        entry = self.hosts().get(number)
        if not entry or entry["state"] == "retired":
            raise Refused(f"Host {number} is no longer in the fleet")
        return Target(entry["project"], PLATFORM, entry.get("host") or "")

    def add(self, number: str, help_text: str) -> None:
        """Write the identity before another process (including a relay) can see even a reservation."""
        if named(help_text):
            self.change(number, state="named", made=None, project=TEST_PROJECT, host=f"{self.card}-win-{number}-tests")
        else:
            self.change(number, state="named", made=None)

    def refuse_strangers(self, numbers: Iterable[str]) -> None:
        """One that is not in the file, or is retired, refuses them all."""
        hosts = self.hosts()
        for number in numbers:
            if number not in hosts or hosts[number]["state"] == "retired":
                raise Refused(f"Host {number} is {'retired' if number in hosts else 'not in the fleet file'}")


# ---- The three programs -----------------------------------------------------------------------------------------------

running: set[subprocess.Popen[bytes]] = (
    set()
)  # The processes this program started and has not seen end, so that Ctrl+C ends them.


def run(command: list[str], given: bytes = b"", seconds: float = 120) -> tuple[int | None, str, str]:
    """The exit code, or None when it did not end in time, its output and its errors. The output goes to files: a program
    that agentspace leaves at work in the background would hold a pipe open."""
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=out, stderr=err)
        running.add(process)
        try:
            process.communicate(given, timeout=seconds)
            code = process.returncode
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            code = None
        finally:
            running.discard(process)
        texts: list[str] = []
        for f in (out, err):
            f.seek(0)
            texts.append(f.read().decode("utf-8", "replace"))
        return code, texts[0], texts[1]


def agentspace(what: str, *args: str, seconds: float = 120) -> Any:
    """The document that the lease CLI answers. An answer that is none is a failure and never taken for an empty one."""
    code, out, err = run([AGENTSPACE, *args], seconds=seconds)
    if code == 0:
        try:
            return json.loads(out)
        except ValueError:
            raise Trouble(f"{what}: The answer is no JSON document") from None
    try:
        why = json.loads(err.strip().splitlines()[-1])["error"]["message"]
    except ValueError, KeyError, IndexError, TypeError:
        why = " ".join(err.split())[-300:] or "it said nothing"
    raise Trouble(f"{what}: {'No end in time' if code is None else f'Exit {code}'}: {mask(why)}")


def check_test_project(cli: str) -> None:
    """D211 R4. Check before every make or wake, even when a lease is ready. No console can ask for a token.
    A token that cannot be used also gives "missing", but with a different warning (D191 P7). Fail closed.
    """
    code, out, err = run(
        [
            cli,
            "project",
            "create",
            TEST_PROJECT,
            *[value for system in TEST_PLATFORMS for value in ("--platform", system)],
            "--repository",
            f"SixbucksSolutions/{TEST_PROJECT}",
        ]
    )
    try:
        entry = json.loads(out)
    except ValueError:
        entry = None
    if (
        code != 0
        or not is_object(entry)
        or entry.get("name") != TEST_PROJECT
        or entry.get("github_token") != "missing"
        # Our own tool alone checks this warning (D260 P6). Unreadable also says "missing", so changed words MUST refuse.
        or err.splitlines()
        != [
            (
                f"agentspace project create: The GitHub token of {TEST_PROJECT} is not stored. A lease works without it; "
                "gh and git over https on the project's hosts wait for it. To store it, a person runs this "
                f"at a console: agentspace-operator github-token -Project {TEST_PROJECT}"
            )
        ]
    ):
        raise Refused("Cannot confirm that agentspace-tests has no GitHub token. No test host was requested")


def leases(target: Target, *, for_release: bool = False) -> list[dict[str, Any]]:
    # From v1.25 the plain list omits expired and unsatisfiable leases. Both still have to be released.
    states = ["--state", "ready,pending,expired,unsatisfiable"] if for_release else []
    document = agentspace("Lease list", "lease", "list", "--project", target.project, *states)
    found: Any = document.get("leases") if is_object(document) else None
    if not is_list(found) or any(not is_object(x) or not x.get("id") or not x.get("state") for x in found):
        raise Trouble("Lease list: The answer has no leases in it")
    return [x for x in found if target.matches(x)]


NOT_WHOLE = "The programs that ask for its lease are older than v1.20, so its name in EC2 will not be whole"


def helped(code: int | None, out: str, err: str) -> str:
    """The text that `lease create --help` gave. One that cannot be read is a failure, and never taken for an old CLI's."""
    if code != 0 or "--project <" not in out:
        words = " ".join((err.strip() or out.strip()).split())[-300:] or "it said nothing"
        raise Trouble(
            f"The help of lease create could not be read: {'No end in time' if code is None else f'Exit {code}'}: {mask(words)}"
        )
    return out


def whose(help_text: str, card: str, host: str) -> list[str]:
    """The arguments that say whom a lease's host is for and what it is, as far as the CLI with this help knows them, so that
    its name in EC2 reads `agentspace - project: agentspace - Win/amd64 - #0660-win-11` (D248). new-host-times.py uses it too."""
    if re.search(r"^ *--for <", help_text, re.M):
        return ["--for", "agentspace", "--label", f"{card}-{host}"]
    return ["--label", card] if re.search(r"^ *--label <", help_text, re.M) else []


def leased(target: Target, help_text: str, ttl: str, *, nvme: bool = False) -> None:
    """A ready lease of this host only: one that is there, on its way, or new."""
    until = time.monotonic() + READY_SECONDS
    said = target.host_args(help_text)
    there = leases(target)
    lease = next((x for state in ("ready", "pending") for x in there if x["state"] == state), None)
    if lease is None:
        stem = target.hostname.removesuffix("-tests") or target.project[1:]
        card, rest = stem.split("-", 1)
        said += whose(help_text, card, rest)
        if nvme:
            for option in ("--ephemeral-local-nvme", "--fast-scratch"):
                if re.search(rf"^ *{option}(?:\s|$)", help_text, re.M):
                    said.append(option)
                    break
            else:
                raise Refused("This CLI has no option for a local NVMe disk")
        if "--for" not in said:
            say(f"{clock()} {rest.removeprefix('win-')}: {NOT_WHOLE}")
        lease = agentspace(
            "Lease create",
            "lease",
            "create",
            "--project",
            target.project,
            "--platform",
            PLATFORM,
            "--size",
            "xl",
            "--ttl",
            ttl,
            *said,
            "--wait",
            seconds=READY_SECONDS + 300,
        )
    while True:
        if not target.matches(lease):
            raise Trouble("The lease answer belongs to a different host")
        if lease.get("state") != "pending":
            break
        if time.monotonic() > until:
            raise Trouble("Its lease was not ready within 30 minutes")
        time.sleep(PAUSE)
        lease = agentspace("Lease get", "lease", "get", lease["id"])
    if lease.get("state") == "ready" and nvme and lease.get("fast_scratch") is not True:
        raise Trouble("The ready lease does not have the requested NVMe disk")
    if lease.get("state") != "ready":
        given: list[Any] = lease.get("reasons") or []
        reasons = "; ".join(str(r.get("message", r)) if is_object(r) else str(r) for r in given)
        raise Trouble(f"Its lease is {lease.get('state')}. {mask(reasons)}".strip())


def on_host(alias: str, script: bytes, seconds: float) -> tuple[int | None, str]:
    """A PowerShell script on a host, as agent: its exit code, or None, and its text, not masked yet."""
    code, out, err = run([SSH, *OPTIONS, alias, BOOTSTRAP], given=script.rstrip() + b"\n#fleet-end", seconds=seconds)
    return code, out + ("\n[stderr]\n" + err if err.strip() else "")


def answers(alias: str) -> None:
    until = time.monotonic() + ANSWER_SECONDS
    while True:
        code, _, _ = run([SSH, *OPTIONS, alias, "echo ok"], seconds=150)
        if code == 0:
            return
        if time.monotonic() > until:
            raise Trouble("It did not answer ssh within 8 minutes")
        time.sleep(min(3, PAUSE))


def wake(fleet: Fleet, number: str, ttl: str = "8h") -> str:
    target = fleet.target(number)
    if target.hostname:
        check_test_project(AGENTSPACE)
    leased(
        target,
        helped(*run([AGENTSPACE, "lease", "create", "--help"])),
        ttl,
        nvme=fleet.hosts()[number].get("nvme", False),
    )
    if target.hostname:
        check_test_project(AGENTSPACE)
    answers(target.alias)
    return "Awake"


def release(target: Target) -> str:
    for lease in leases(target, for_release=True):
        if lease["state"] != "released":
            agentspace("Lease release", "lease", "release", lease["id"], seconds=300)
    return "Its leases are released, so it stops"


def set_up(fleet: Fleet, number: str, target: Target, *, wait: bool = False) -> str:
    if target.hostname:  # Direct setup, and the first connection after a possibly long make.
        check_test_project(AGENTSPACE)
    if wait:
        answers(target.alias)
    for name, seconds in (("windows-fleet-tools.ps1", 3000), ("windows-fleet-user.ps1", 600)):
        code, text = on_host(target.alias, (HERE / name).read_bytes(), seconds)
        if code != 0:
            last = " | ".join([x.strip() for x in text.splitlines() if x.strip()][-4:])
            raise Trouble(
                f"{name}: {'No end in time' if code is None else f'Exit {code}'}: {mask(last, [target.alias])[:600]}"
            )
    fleet.change(number, state="set up")
    return "Set up"


def make(fleet: Fleet, number: str, ttl: str, awake: bool, *, nvme: bool = False) -> str:
    host = fleet.hosts().get(number)
    if host and host["state"] == "set up":
        if nvme and not host.get("nvme"):
            raise Refused("This host is already set up without NVMe. Use adopt to record a change made by hand")
        return "It is set up already, and was left alone"
    help_text = helped(*run([AGENTSPACE, "lease", "create", "--help"]))
    if not host or host["state"] == "retired":
        if named(help_text):
            check_test_project(AGENTSPACE)
        fleet.add(number, help_text)
        host = fleet.hosts()[number]
    elif host.get("host"):
        check_test_project(AGENTSPACE)
    target = fleet.target(number)
    if host["state"] == "named":
        if not target.hostname:
            agentspace(
                "Project create",
                "project",
                "create",
                target.project,
                "--platform",
                PLATFORM,
                "--repository",
                f"SixbucksSolutions/{target.project}",
            )
        if not host["made"]:  # It costs from here on, whatever becomes of it.
            fleet.change(number, made=datetime.datetime.now().astimezone().isoformat(timespec="seconds"))
    if nvme:
        fleet.change(number, nvme=True)
    leased(target, help_text, ttl, nvme=nvme or host.get("nvme", False))
    fleet.change(number, state="made")
    say(f"{clock()} {number}: Made")
    try:
        set_up(fleet, number, target, wait=True)
    except (Trouble, Refused) as e:
        raise Trouble(f"{e}. It is still awake: run make again, or put it to sleep") from None
    if awake:
        return "Set up, and awake"
    release(target)
    return "Set up, and asleep"


def retire(fleet: Fleet, number: str) -> str:
    target = fleet.target(number)
    release(target)
    code, out, err = run(
        [OPERATOR, "retire", "-Host", target.operator, "-Platform", PLATFORM, "-Confirm", target.key],
        seconds=3600,
    )
    if code != 0:
        words = " ".join((err.strip() or out.strip()).splitlines()[-2:])
        raise Trouble(f"Retire: {'No end in time' if code is None else f'Exit {code}'}: {mask(words)[-500:]}")
    fleet.change(number, state="retired")
    return "Retired"


def every(
    fleet: Fleet, numbers: list[str], work: Callable[[str], str], at_once: int | None = None, gap: float = 0.0
) -> int:
    """The work for each host, in waves of at_once, each start a gap after the one before. A failure is named and holds
    nothing up. The threads are daemons, so that Ctrl+C ends the program at once."""
    failed: list[str] = []

    def one(number: str) -> None:
        try:
            done = work(number)
            say(f"{clock()} {number}: {done}")  # The time that it ended, not the time that it began.
        except (Trouble, Refused) as e:
            failed.append(number)
            say(f"{clock()} {number}: FAILED. {e}")
        except Exception as e:  # noqa: BLE001  # It is named, and holds nothing up
            failed.append(number)
            say(f"{clock()} {number}: FAILED. {type(e).__name__}: {mask(str(e))}")

    size = at_once or len(numbers)
    for start in range(0, len(numbers), size):
        threads: list[threading.Thread] = []
        for number in numbers[start : start + size]:
            if threads and gap:
                time.sleep(gap)
            threads.append(threading.Thread(target=one, args=(number,), daemon=True))
            threads[-1].start()
        while any(t.is_alive() for t in threads):
            time.sleep(0.05)
    if failed:
        names = [fleet.known.get(n, ("", None))[1] or fleet.project(n) for n in numbers if n in failed]
        say(f"Failed: {', '.join(names)}. Done: {len(numbers) - len(failed)} of {len(numbers)}")
    return 1 if failed else 0


def status(fleet: Fleet) -> int:
    hosts = fleet.hosts()
    lines: dict[str, str] = {}
    bad: list[str] = []

    def look(number: str) -> None:
        host, age = hosts[number], None
        if host["made"]:
            age = int(
                (datetime.datetime.now().astimezone() - datetime.datetime.fromisoformat(host["made"])).total_seconds()
            )
        lease = "-"
        if host["state"] != "retired":
            try:
                states = {x["state"] for x in leases(fleet.target(number))}
                lease = "ready" if "ready" in states else "pending" if "pending" in states else "asleep"
            except (Trouble, Refused, OSError) as e:
                bad.append(number)
                lease = f"not known ({mask(str(e))})"
        old = "  PAST 4 HOURS" if age is not None and age > TOO_OLD and host["state"] != "retired" else ""
        how_old = f"{age // 3600}h {age % 3600 // 60:02}m" if age is not None else "age not known"
        lines[number] = f"{number}  {host['state']:<8} {lease:<8} {how_old}{old}"

    threads = [threading.Thread(target=look, args=(n,), daemon=True) for n in hosts]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    for number in sorted(hosts, key=lambda n: (len(n), n)):
        say(lines[number])
    return 1 if bad else 0


# ---- The relay --------------------------------------------------------------------------------------------------------


class Relay:
    def __init__(self, fleet: Fleet, source: str, feed_command: str) -> None:
        self.fleet, self.source, self.command = fleet, source, feed_command
        self.me, self.connection = uuid.uuid4().hex, 0
        self.feed: subprocess.Popen[bytes] | None = None
        self.lock = threading.RLock()
        self.lanes: dict[tuple[str, str], queue.Queue[dict[str, Any]]] = {}
        self.seen: set[str] = set()
        # The newest answers, each with the connection it went over: a pair of the document and that number.
        self.answered: collections.OrderedDict[str, list[Any]] = collections.OrderedDict()

    def write(self, document: dict[str, Any]) -> int | None:
        with self.lock:
            try:
                self.feed.stdin.write((json.dumps(document) + "\n").encode())  # pyright: ignore[reportOptionalMemberAccess]  # With no connection, the AttributeError is caught below
                self.feed.stdin.flush()  # pyright: ignore[reportOptionalMemberAccess]  # The same
                return self.connection
            except OSError, ValueError, AttributeError:
                return None  # The connection is gone. The next one sends it.

    def answer(self, job: dict[str, Any], code: int, seconds: float, text: str) -> None:
        text = mask(text, [self.source])
        if len(text) > MOST_TEXT:
            text = f"{text[: MOST_TEXT // 2]}\n[Cut: {len(text) - MOST_TEXT} characters are left out here]\n{text[-MOST_TEXT // 2 :]}"
        document = {
            "id": job["id"],
            "host": job.get("host"),
            "exit": code,
            "seconds": round(seconds, 1),
            "done": 1,
            "out": base64.b64encode(text.encode("utf-8", "replace")).decode(),
        }
        with self.lock:
            self.answered[job["id"]] = [document, self.write(document)]
            while len(self.answered) > 100 and next(iter(self.answered.values()))[1] is not None:
                self.answered.popitem(last=False)
        say(f"{clock()} {mask(str(job.get('host')))} {job['id']}: exit {code} after {seconds:.0f} s")

    def take(self, job: Any) -> None:
        """One line of the feed. It MAY hold anything, so each thing in it is looked at before it is used."""
        name: Any = job.get("id") if is_object(job) else None
        if not isinstance(name, str) or not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", name):
            return
        with self.lock:
            if name in self.seen:  # It never runs twice. An answer that went over an earlier connection MAY be lost.
                done = self.answered.get(name)
                if done and done[1] != self.connection:
                    done[1] = self.write(done[0])
                return
            self.seen.add(name)
            key = (str(job.get("host")), str(job.get("lane", "")))
            if key in self.lanes:
                self.lanes[key].put(job)
                return
            self.lanes[key] = queue.Queue()
            self.lanes[key].put(job)
        threading.Thread(target=self.work, args=(key,), daemon=True).start()

    def work(self, key: tuple[str, str]) -> None:
        """One lane of one host, until it has nothing left."""
        while True:
            with self.lock:
                try:
                    job = self.lanes[key].get_nowait()
                except queue.Empty:
                    del self.lanes[key]
                    return
            began = time.monotonic()
            try:
                code, text = self.do(job)
            except (Trouble, Refused) as e:
                code, text = 1 if isinstance(e, Trouble) else -2, f"{e}\n"
            except Exception as e:  # noqa: BLE001  # A job MUST be answered, whatever becomes of it
                code, text = -2, f"The relay failed: {type(e).__name__}\n"
            self.answer(job, code, time.monotonic() - began, text)

    def do(self, job: dict[str, Any]) -> tuple[int, str]:
        number, act = job.get("host"), job.get("act")
        host = self.fleet.hosts().get(number) if isinstance(number, str) else None
        if not isinstance(number, str) or not host or host["state"] == "retired":
            return -3, "No such host here\n"
        if act is not None:
            if act not in ("wake", "sleep"):
                return -2, "The relay runs a script, a wake or a sleep, and nothing else\n"
            return 0, (wake(self.fleet, number) if act == "wake" else release(self.fleet.target(number))) + "\n"
        try:
            script = base64.b64decode(job["script"], validate=True)
            seconds = min(max(float(job.get("timeout", 600)), 1), 6 * 3600)
        except KeyError, ValueError, TypeError:
            return -2, "The job holds no script that can be read\n"
        target = self.fleet.target(number)
        if target.hostname:  # SSH itself can refresh credentials, even without a wake.
            check_test_project(AGENTSPACE)
        code, text = on_host(target.alias, script, seconds)
        if code is None:
            return -1, text + "\n[No end in time. The script MAY still run on the host]\n"
        return code, text

    def serve(self) -> int:
        """Opens the feed again whenever it ends, until Ctrl+C or until another relay has taken the spool over."""
        while True:
            with self.lock:
                self.feed = subprocess.Popen(
                    [SSH, *OPTIONS, self.source, self.command], stdin=subprocess.PIPE, stdout=subprocess.PIPE
                )
                self.connection += 1
                running.add(self.feed)
            say(f"{clock()} The feed is open")
            self.write(
                {
                    "id": "status",
                    "status": sorted(n for n, h in self.fleet.hosts().items() if h["state"] != "retired"),
                    "relay": self.me,
                }
            )
            with self.lock:
                for done in self.answered.values():
                    if done[1] is None:
                        done[1] = self.write(done[0])
            for line in self.feed.stdout:  # pyright: ignore[reportOptionalIterable]  # It was opened with a pipe
                try:
                    job: Any = json.loads(line)
                except ValueError:
                    continue
                if is_object(job) and job.get("note") == "Another feed serves this spool now":
                    say(f"{clock()} Another relay took this spool over, so this one ends")
                    return 1
                self.take(job)
            try:
                self.feed.stdin.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was opened with a pipe
            except OSError:
                pass
            code = self.feed.wait()
            running.discard(self.feed)
            say(f"{clock()} The feed ended with exit {code}; it is opened again")
            time.sleep(min(5, PAUSE))


# ---- The command line -------------------------------------------------------------------------------------------------


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = ap.add_subparsers(dest="command", required=True)

    def command(name: str, words: str, hosts: bool = True, card: bool = False) -> argparse.ArgumentParser:
        c = commands.add_parser(name, help=words, description=words)
        c.add_argument("--fleet", required=True, metavar="FILE", help="the fleet file")
        if card:
            c.add_argument("--card", required=True, help="the fleet's card, four digits")
        if hosts:
            c.add_argument("--hosts", required=True, help="such as 11-14,20")
        if card:
            c.add_argument("--nvme-hosts", help="numbers from --hosts that get local NVMe on every lease")
        return c

    c = command("make", "Makes hosts, sets them up and puts them to sleep", card=True)
    c.add_argument("--wave", type=int, default=16, help="hosts at once (default 16)")
    c.add_argument("--ttl", default="8h", help="the lease's length (default 8h)")
    c.add_argument("--awake", action="store_true", help="leave them awake")
    c.add_argument(
        "--license-accepted", action="store_true", help="the owner accepted Microsoft's license for these hosts"
    )
    command("adopt", "Names hosts that were made and set up by hand", card=True)
    command("setup", "Sets awake hosts up: the build tools, Rust and the test user")
    command("wake", "Leases each host and waits until it answers")
    command("sleep", "Releases each host's leases, so it stops")
    command("retire", "Destroys hosts, one at a time").add_argument(
        "--confirm", required=True, metavar="CARD", help="the fleet's card"
    )
    command("status", "One line a host", hosts=False)
    c = command("relay", "Passes scripts from agentspace's EC2 host to the fleet, until Ctrl+C", hosts=False)
    c.add_argument("--from", dest="source", required=True, metavar="SSH-NAME", help="agentspace's EC2 host")
    c.add_argument("--ec2-script", default="/data/d/agentspace/scripts/live/windows-fleet-run.py", metavar="PATH")
    c.add_argument("--feed-command", metavar="TEXT", help="what is run there (default python3 -I <ec2-script> feed)")
    a = ap.parse_args()
    try:
        if a.command == "make" and not a.license_accepted:
            raise Refused(
                "make installs Microsoft's build tools, so it takes --license-accepted, on the owner's word for these hosts"
            )
        if a.command == "make" and a.wave < 1:
            raise Refused("--wave is 1 or more")
        adding = a.command in ("make", "adopt")
        numbers = numbers_of(a.hosts) if "hosts" in a else []  # Read before a new fleet file is written.
        nvme = numbers_of(a.nvme_hosts) if adding and a.nvme_hosts else []
        if set(nvme) - set(numbers):
            raise Refused("--nvme-hosts must be a subset of --hosts")
        fleet = Fleet(a.fleet, new_card=a.card if adding else None)
        if a.command == "status":
            return status(fleet)
        if a.command == "relay":
            if a.source.startswith("-"):
                raise Refused("--from is an ssh name")
            return Relay(fleet, a.source, a.feed_command or f"python3 -I {a.ec2_script} feed").serve()
        if not adding:
            fleet.refuse_strangers(numbers)
        if a.command == "adopt":
            adopt_help = helped(*run([AGENTSPACE, "lease", "create", "--help"]))
            there = fleet.hosts()
            for number in numbers:
                if number not in there or there[number]["state"] == "retired":
                    fleet.add(number, adopt_help)
                if number in nvme:
                    fleet.change(number, nvme=True)
                fleet.change(number, state="set up")
            say(f"Named {len(numbers)} hosts as set up")
            return 0
        if a.command == "make":
            return every(
                fleet,
                numbers,
                lambda n: make(fleet, n, a.ttl, a.awake, nvme=n in nvme),
                at_once=a.wave,
                gap=min(5, PAUSE),
            )
        if a.command == "retire":
            if a.confirm != fleet.card:
                raise Refused(f"--confirm is not this fleet's card, {fleet.card}, and nothing was retired")
            return every(fleet, numbers, lambda n: retire(fleet, n), at_once=1)
        if a.command == "setup":
            return every(fleet, numbers, lambda n: set_up(fleet, n, fleet.target(n)))
        if a.command == "wake":
            return every(fleet, numbers, lambda n: wake(fleet, n))
        return every(fleet, numbers, lambda n: release(fleet.target(n)))
    except Trouble as e:
        print(f"Failed: {e}.", file=sys.stderr)
        return 1
    except Refused as e:
        print(f"Refused: {e}.", file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        say("Ended by Ctrl+C. What was under way on a host MAY still run there")
        return 0 if a.command == "relay" else 1
    finally:
        for process in list(running):
            if process.poll() is None:
                process.terminate()


if __name__ == "__main__":
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # A real one has it
    sys.exit(main())
