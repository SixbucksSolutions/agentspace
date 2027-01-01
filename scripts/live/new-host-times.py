# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""Makes new hosts with the programs of a commit, or of two at the same moment, times them, and retires them (#0651, D244 B8
and B9, D245 P5). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing. docs/new-host-times.md is the guide.

On the laptop, by agentspace's keeper:
    uv run scripts\live\new-host-times.py relay --from <ssh-name>        until Ctrl+C
    uv run scripts\live\new-host-times.py here status | retire --all
On agentspace's EC2 host, by a dev lead or the architect:
    uv run scripts/live/new-host-times.py make --card 0647 --system arm --commit <new> --against <old> [--first-work]
    uv run scripts/live/new-host-times.py size | restart | update | sync | first-work | script | times | status | retire ...

- The relay takes jobs from the spool on the EC2 host by the way of windows-fleet.py: its feed, its mask and its lanes. This
  program changes neither of the two files.
- It knows only the hosts that it made, by names of its own form, v<card>-<arm|amd|win|gpu>-<nn><letter>, in a file of its own.
  Any other name is refused. So no job can name a project that somebody works in.
- A project of its own keeps a commit's host apart from every installed host (D260 P8). With --host the name is
  <card>-<system>-<number><letter>-tests. A host made before the flag stays on its original name on an upgrade.
- Each host has a home of its own on the laptop, with its own leases, hosts, projects and CA. No commit's program reads or
  writes the laptop's real ones, and the installed guard and keeper do not know these hosts. SO NOTHING BUT THIS PROGRAM ENDS
  THEM: it retires a host 4 hours after it was made, while its relay runs, and refuses every other work on it from then on.
- That home reaches the AWS sign-in by a link to the real folder. This program never deletes a home: it takes the links away,
  each as a link, and leaves the rest where it is.
- The ssh folder is the real one, since OpenSSH reads no other. The programs write there only files named for the project, and
  they leave `config` alone when it has agentspace's line, so the relay refuses to start without that line, and does no more
  work but status and retire once the file has changed.
- One work at a time on a host, over every run of this program that uses the same folder.
- A build is of a commit that a branch of origin has, from GitHub's archive of it.

Exit 0: all done. 1: a host failed, each named. 2: refused before anything was done. 3: no answer in time.
"""

import argparse
import base64
import concurrent.futures
import contextlib
import datetime
import hashlib
import importlib.util
import io
import json
import os
import pathlib
import re
import shutil
import stat
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
import uuid
import zipfile
from collections.abc import Callable, Generator, Sequence
from decimal import Decimal
from types import ModuleType
from typing import IO, Any, TypeGuard, cast

HERE = pathlib.Path(__file__).resolve().parent


def beside(name: str) -> ModuleType:
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)  # pyright: ignore[reportArgumentType]  # The file is beside this one
    spec.loader.exec_module(module)  # pyright: ignore[reportOptionalMemberAccess]  # So it has a loader
    return module


sys.dont_write_bytecode = True
fleet, spool_of = beside("windows-fleet"), beside("windows-fleet-run")
spool_of.Refused = fleet.Refused  # pyright: ignore[reportAttributeAccessIssue]  # One kind of refusal for both
Refused, Trouble, say, clock, mask = fleet.Refused, fleet.Trouble, fleet.say, fleet.clock, fleet.mask
WINDOWS, END = os.name == "nt", ".exe" if os.name == "nt" else ""
SYSTEMS = {
    "arm": ("linux/arm64", "m"),
    "amd": ("linux/amd64", "m"),
    "win": ("windows/amd64", "xl"),
    "gpu": ("windows/amd64", "xl"),
}
NAME = re.compile(r"v[0-9]{4}-(arm|amd|win|gpu)-[0-9]{2}[a-z]")
SHA = re.compile(r"[0-9a-f]{40}")
DISKS = {
    "linux": re.compile(r"(?=[^:]{3,40}:)[a-z0-9]+(?:-[a-z0-9]+)+:[0-9]{2,3}"),
    "windows": re.compile(r"[D-G]:[0-9]{2,3}"),
}
SIZES = ("xs", "s", "m", "l", "xl", "2xl", "4xl")
REPOSITORY = "SixbucksSolutions/agentspace"
CLONE = f"https://github.com/{REPOSITORY}.git"
MOST_AGE = 4 * 3600
FREE = 200 * 10**9  # AGENTS.md, The laptop's disk.
READY_SECONDS, WORK_SECONDS = 45 * 60, 60 * 60
# A test's seams alone.
ARCHIVE = os.environ.get("NEW_HOSTS_ARCHIVE") or f"https://github.com/{REPOSITORY}/archive/"
CARGO = os.environ.get("NEW_HOSTS_CARGO") or "cargo"
AWS = os.environ.get("NEW_HOSTS_AWS") or (r"C:\Program Files\Amazon\AWSCLIV2\aws.exe" if WINDOWS else "aws")
PAUSE = float(os.environ.get("NEW_HOSTS_PAUSE") or 1)
ROOM = int(os.environ.get("NEW_HOSTS_FREE") or FREE)

# A script goes over ssh's standard input and is run only when it came whole.
BASH = (
    'bash -c \'f=$(mktemp) || exit 97; cat > "$f"; if [ "$(tail -c 10 "$f")" != "#fleet-end" ]; then rm -f "$f"; '
    'echo "The script came cut off, and nothing of it was run"; exit 98; fi; '
    'bash "$f" < /dev/null; c=$?; rm -f "$f"; exit $c\''
)
# A bare host has Windows PowerShell 5.1 alone, which reads a file without a byte order mark in its own code page.
BOOT51 = r"""$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'
[Console]::InputEncoding=New-Object Text.UTF8Encoding($false); [Console]::OutputEncoding=New-Object Text.UTF8Encoding($false)
$t=[Console]::In.ReadToEnd()
if (-not $t.EndsWith('#fleet-end')) { 'The script came cut off, and nothing of it was run'; exit 98 }
$f=[IO.Path]::GetTempPath() + [guid]::NewGuid().ToString('N') + '.ps1'
[IO.File]::WriteAllText($f,$t,(New-Object Text.UTF8Encoding($true))); $c=99
$ErrorActionPreference='Continue'
try {
  & "$PSHOME\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $f 2>&1 |
    ForEach-Object { [Console]::Out.WriteLine([string]$_) }
  $c=$LASTEXITCODE
} finally { [IO.File]::Delete($f) }
"NEW-HOSTS-EXIT $c"; exit $c
"""
POWERSHELL51 = (
    "powershell -NoProfile -NonInteractive -EncodedCommand " + base64.b64encode(BOOT51.encode("utf-16-le")).decode()
)

# A host as the hosts' file holds it, and a host's row of a job's answer: JSON documents.
Record = dict[str, Any]
Row = dict[str, Any]
# What holds a host's work until every host of the job is as far, for at most so many seconds.
Together = Callable[[float], None]
# A host to be made: card, system, letter, commit, size, whether bare, and its data disks.
Wanted = tuple[str, str, str, str, str, bool, list[str]]


def is_list(value: object) -> TypeGuard[list[Any]]:
    return isinstance(value, list)


def is_object(value: object) -> TypeGuard[dict[str, Any]]:
    """A JSON object, whose names are all text."""
    return isinstance(value, dict)


# ---- The first work (D244 B9): each part timed on the host, by a clock that does not jump ------------------------------

FIRST_SH = r"""export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH" GIT_TERMINAL_PROMPT=0
d=$(mktemp -d "$HOME/first-work.XXXXXXXX") || exit 90
trap 'cd /; rm -rf -- "$d"' EXIT
now() { cut -d' ' -f1 /proc/uptime; }
took() { awk -v a="$1" -v b="$(now)" 'BEGIN { printf "%.1f", b - a }'; }
a=$(now)
git -c credential.helper= clone --quiet @REPOSITORY@ "$d/r" || exit 1
git -C "$d/r" checkout --quiet --detach @COMMIT@ || exit 1
echo "FIRST-WORK clone_s $(took "$a")"
cd "$d/r" || exit 1
under=; if command -v agentspace-touch >/dev/null 2>&1; then under="agentspace-touch --"; fi
a=$(now)
if ! $under cargo build --workspace > "$d/build.txt" 2>&1; then tail -n 8 "$d/build.txt"; df -h "$d" | tail -n 1; exit 1; fi
echo "FIRST-WORK build_s $(took "$a")"
"""
# No C++ build tools: their license is not agentspace's to accept. The PATH is read again, since sshd MAY still hold the
# one it started with, from before the bootstrap.
FIRST_PS1 = r"""$ErrorActionPreference='Continue'; $ProgressPreference='SilentlyContinue'
$machine=[Environment]::GetEnvironmentVariable('Path','Machine')
if ($machine) { $env:Path = $machine + ';' + [Environment]::GetEnvironmentVariable('Path','User') }
$env:GIT_TERMINAL_PROMPT='0'
$d=Join-Path ([Environment]::GetFolderPath('UserProfile')) ('first-work-' + [guid]::NewGuid().ToString('N').Substring(0,8))
[void][IO.Directory]::CreateDirectory($d)
$r=Join-Path $d 'r'
function Took($w) { $w.Elapsed.TotalSeconds.ToString('0.0',[Globalization.CultureInfo]::InvariantCulture) }
$c=1
try {
  $w=[Diagnostics.Stopwatch]::StartNew()
  $said=& git -c credential.helper= -c core.longpaths=true clone --quiet @REPOSITORY@ $r 2>&1
  if ($LASTEXITCODE -eq 0) { $said=& git -C $r -c core.longpaths=true checkout --quiet --detach @COMMIT@ 2>&1 }
  if ($LASTEXITCODE -ne 0) { $said | Select-Object -Last 8 | ForEach-Object { [string]$_ } }
  else {
    'FIRST-WORK clone_s ' + (Took $w)
    if (-not (Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue)) { 'FIRST-WORK no-cargo'; $c=0 }
    else {
      Set-Location -LiteralPath $r
      $w=[Diagnostics.Stopwatch]::StartNew()
      if (Get-Command agentspace-touch -ErrorAction SilentlyContinue) { $said=& agentspace-touch -- cargo fetch --locked 2>&1 }
      else { $said=& cargo fetch --locked 2>&1 }
      if ($LASTEXITCODE -eq 0) { 'FIRST-WORK fetch_s ' + (Took $w); $c=0 }
      else { $said | Select-Object -Last 8 | ForEach-Object { [string]$_ } }
    }
  }
} finally {
  Set-Location -LiteralPath ([IO.Path]::GetTempPath())
  Remove-Item -LiteralPath $d -Recurse -Force -ErrorAction SilentlyContinue
}
exit $c
"""


# ---- Links, and nothing else, are taken away from a home --------------------------------------------------------------


def is_link(path: str | os.PathLike[str]) -> bool:
    """A symbolic link or a Windows junction, told from the folder it leads to without following it."""
    try:
        seen = os.lstat(path)
    except FileNotFoundError:
        return False
    junction = getattr(stat, "IO_REPARSE_TAG_MOUNT_POINT", 0xA0000003)
    return stat.S_ISLNK(seen.st_mode) or getattr(seen, "st_reparse_tag", 0) == junction


def make_link(link: pathlib.Path, target: pathlib.Path) -> None:
    if os.path.lexists(link):
        raise Trouble("Its home has something at a link's place already")
    if sys.platform == "win32":
        import _winapi

        _winapi.CreateJunction(str(target), str(link))
    else:
        os.symlink(target, link, target_is_directory=True)
    if not is_link(link):
        raise Trouble("A link to a real folder could not be told as one, so nothing more is done with its home")


def drop_link(link: pathlib.Path) -> None:
    """Takes the link itself away. What is there and is no link is never touched."""
    if not os.path.lexists(link):
        return
    if not is_link(link):
        raise Trouble("Something that is no link is at a link's place in its home, and was left alone")
    if WINDOWS:
        os.rmdir(link)  # RemoveDirectory on a junction removes the junction. It fails on a folder that holds anything.
    else:
        os.unlink(link)


def drop_tree(folder: str | pathlib.Path, inside: str | pathlib.Path) -> None:
    """Deletes a build's sources. It stops at a link of any kind, and at a folder that is not below `inside`."""
    folder, inside = pathlib.Path(folder), pathlib.Path(inside)
    if is_link(folder) or inside.resolve() not in folder.resolve().parents:
        raise Trouble("A build's sources are not where they should be, and were left alone")

    def unread(_error: OSError) -> None:
        raise Trouble("A folder of a build's sources could not be read, so they were left alone")

    for root, folders, _ in os.walk(folder, onerror=unread):
        if any(is_link(os.path.join(root, d)) for d in folders):
            raise Trouble("A build's sources hold a link to another folder, and were left alone")
    shutil.rmtree(folder)


# ---- The programs that are started ------------------------------------------------------------------------------------


def run(
    command: Sequence[object],
    env: dict[str, str] | None = None,
    cwd: pathlib.Path | None = None,
    given: bytes = b"",
    seconds: float = 120,
    low: bool = False,
) -> tuple[int | None, str, str]:
    """windows-fleet.py's run, with an environment and a folder. Output goes to files: a detached program would hold a pipe.
    `low` runs it, and what it starts, below everything else, so that a build does not slow the hosts that are timed."""
    way: dict[str, Any] = {}  # Popen's options, which differ by system.
    if low:
        way = (
            {"creationflags": subprocess.BELOW_NORMAL_PRIORITY_CLASS}
            if sys.platform == "win32"
            else {"preexec_fn": lambda: os.nice(10)}
        )
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        process = cast(
            "subprocess.Popen[bytes]",  # With `**way`, pyright cannot tell that it is opened for bytes.
            subprocess.Popen(
                [str(c) for c in command], stdin=subprocess.PIPE, stdout=out, stderr=err, env=env, cwd=cwd, **way
            ),
        )
        fleet.running.add(process)
        try:
            process.communicate(given, timeout=seconds)
            code = process.returncode
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            code = None
        finally:
            fleet.running.discard(process)
        texts: list[str] = []
        for f in (out, err):
            f.seek(0)
            texts.append(f.read().decode("utf-8", "replace"))
        return code, texts[0], texts[1]


NVME = "--ephemeral-local-nvme"


def nvme_option(help_text: str) -> str:
    """The lease CLI may be from before the rename, including on one side of a comparison."""
    options = re.findall(r"^ +--(ephemeral-local-nvme|fast-scratch)(?=\s|$)", help_text, re.M)
    if NVME[2:] in options:
        return NVME
    if options:
        return "--" + options[0]
    raise Refused("The requested programs cannot read this host's fast scratch leases")


def history(folder: pathlib.Path, env: dict[str, str], home: pathlib.Path) -> list[str]:
    """Older programs list every state by default and refuse --all."""
    code, out, _ = run([folder / f"agentspace{END}", "lease", "list", "--help"], env=env, cwd=home)
    if code != 0 or "--project" not in out:
        raise Trouble("The help of lease list could not be read")
    return ["--all"] if "--all" in out.split() else []


def ended(code: int | None) -> str:
    return "no end in time" if code is None else f"exit {code}"


def last_line(*texts: str) -> str:
    for text in texts:
        lines = [x.strip() for x in text.splitlines() if x.strip()]
        if lines:
            return mask(lines[-1])[:400]
    return "it said nothing"


# ---- The hosts' file --------------------------------------------------------------------------------------------------


def fits(platform: str, disk: object) -> bool | re.Match[str] | None:
    """Whether a disk is told as a host of the platform names it: <two words>:<GiB> on Linux, a letter's on Windows."""
    return (
        isinstance(disk, str)
        and DISKS[platform.split("/", maxsplit=1)[0]].fullmatch(disk)
        and 32 <= int(disk.split(":")[1]) <= 512
    )


def hold(path: pathlib.Path, wait: bool = False) -> IO[bytes] | None:
    """A lock on a file, over every program on this machine, until the file is closed. None when another has it."""
    path.parent.mkdir(exist_ok=True)
    f = open(path, "a+b")
    try:
        if sys.platform == "win32":
            import msvcrt

            f.seek(0)
            msvcrt.locking(f.fileno(), msvcrt.LK_LOCK if wait else msvcrt.LK_NBLCK, 1)
        else:
            import fcntl

            fcntl.flock(f, fcntl.LOCK_EX if wait else fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        f.close()
        return None
    return f


class Hosts:
    """What this program made, in <work>/hosts.json, and nothing else. `hosts` is what the relay of windows-fleet.py asks for."""

    def __init__(self, work: str | pathlib.Path, most: int = 16, most_gpu: int = 2, first: int = 1) -> None:
        self.work, self.most, self.most_gpu = pathlib.Path(work).resolve(), most, most_gpu
        self.first = first  # Two relays at once have a folder each, and their hosts MUST NOT share a name.
        self.path, self.lock = self.work / "hosts.json", threading.RLock()
        self.busy: dict[str, str] = {}
        self.work.mkdir(parents=True, exist_ok=True)

    def hosts(self) -> dict[str, Record]:
        with self.lock:
            try:
                found: Any = json.loads(fleet.text_of(self.path))["hosts"]
                for name, host in found.items():
                    if (
                        not NAME.fullmatch(name)
                        or host["project"] != name
                        or ("host" in host and host["host"] != f"{name[1:]}-tests")
                        or host["platform"] != SYSTEMS[host["system"]][0]
                        or name.split("-", maxsplit=2)[1] != host["system"]
                        or host["state"] not in ("making", "made", "retired")
                        or not SHA.fullmatch(host["commit"])
                        or host["size"] not in SIZES
                        or not isinstance(host["bare"], bool)
                        or any(not fits(host["platform"], d) for d in host.get("disks", []))
                    ):
                        raise ValueError
                    datetime.datetime.fromisoformat(host["made"]).timestamp()
                return found
            except FileNotFoundError:
                return {}
            except OSError, ValueError, KeyError, TypeError, AttributeError:
                raise Refused("The hosts' file is cut off, or names something that this program did not make") from None

    def write(self, hosts: dict[str, Record]) -> None:
        part = self.path.with_name(f"hosts.json.{uuid.uuid4().hex[:8]}.part")
        with open(part, "w", encoding="utf-8") as f:
            json.dump({"hosts": hosts}, f, indent=1)
            f.flush()
            os.fsync(f.fileno())
        for left in range(50, -1, -1):
            try:
                os.replace(part, self.path)
                return
            except PermissionError:
                if not left:
                    raise
                time.sleep(0.1)

    @contextlib.contextmanager
    def alone(self) -> Generator[None]:
        """For a change of the file: the relay and `here` MAY run at once."""
        with self.lock:
            held = hold(self.work / "hosts.lock", wait=True)
            if held is None:
                raise Trouble("The hosts' file is held by another program")
            with held:
                yield

    def change(self, name: str, **what: str) -> Record:
        with self.alone():
            hosts = self.hosts()
            if hosts[name]["state"] == "retired":
                what.pop("state", None)  # A host does not come back.
            hosts[name] |= what
            self.write(hosts)
            return hosts[name]

    def reserve(self, wanted: list[Wanted], rehearsal: str | None = None) -> list[str]:
        """Names for new hosts, `wanted` being (card, system, letter, commit, size, bare, disks), all or none."""
        with self.alone():
            hosts = self.hosts()
            there = [h for h in hosts.values() if h["state"] != "retired"]
            gpus = sum(h["system"] == "gpu" for h in there) + sum(w[1] == "gpu" for w in wanted)
            if len(there) + len(wanted) > self.most or gpus > self.most_gpu:
                raise Refused(
                    f"{len(there)} hosts are there, and at most {self.most} MAY be at a time, "
                    f"{self.most_gpu} of them with a GPU"
                )
            numbers: dict[tuple[str, str], int] = {}
            names: list[str] = []
            for card, system, letter, commit, size, bare, disks in wanted:
                if (card, system) not in numbers:
                    used = [int(n[-3:-1]) for n in hosts if n.startswith(f"v{card}-{system}-")]
                    numbers[card, system] = max(self.first, max(used, default=0) + 1)
                    if numbers[card, system] > 99:
                        raise Refused(f"Card {card} has used all its numbers of {system}")
                name = f"v{card}-{system}-{numbers[card, system]:02d}{letter}"
                now = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
                hosts[name] = {
                    "project": name,
                    "system": system,
                    "platform": SYSTEMS[system][0],
                    "commit": commit,
                    "size": size,
                    "bare": bare,
                    "disks": disks,
                    "state": "making",
                    "made": now,
                }
                if rehearsal:
                    hosts[name]["rehearsal"] = rehearsal
                names.append(name)
            self.write(hosts)
            return names

    def one(self, name: Any, old: bool = False) -> Record:
        host = self.hosts().get(name) if isinstance(name, str) else None
        if not host or host["state"] == "retired":
            raise Refused("This program made no such host, or has retired it")
        if not old and age(host) > MOST_AGE:
            raise Refused(f"{name} is older than 4 hours, so it can only be retired")
        return host

    @contextlib.contextmanager
    def taken(self, name: str, what: str, old: bool = False) -> Generator[None]:
        """One work at a time on a host."""
        with self.lock:
            held = None if name in self.busy else hold(self.work / "locks" / name)
            if held is None:
                raise Refused(f"{name} is at work already: {self.busy.get(name, 'in another run of this program')}")
            self.busy[name] = what
        try:
            with held:
                self.one(name, old)  # Again: the work before this one MAY have retired it.
                yield
        finally:
            with self.lock:
                self.busy.pop(name, None)


def age(host: Record) -> float:
    return time.time() - datetime.datetime.fromisoformat(host["made"]).timestamp()


# ---- A build of a commit ----------------------------------------------------------------------------------------------


class Builds:
    def __init__(self, work: str | pathlib.Path) -> None:
        self.folder, self.lock = pathlib.Path(work).resolve() / "b", threading.Lock()
        self.times: list[
            tuple[float, float | None]
        ] = []  # When each build began and ended, the last one with no end while it runs.

    def ran_since(self, began: float) -> bool:
        return any(end is None or end >= began for _, end in list(self.times))

    def bin(self, sha: Any) -> pathlib.Path:
        """The folder of the commit's programs, built when they are not there. One build at a time."""
        if not isinstance(sha, str) or not SHA.fullmatch(sha):
            raise Refused("A commit is given whole, as 40 digits")
        there = self.folder / sha[:12]
        if (there / "whole").is_file():  # Written last, so one that is there never waits for another's build.
            return there / "bin"
        with self.lock:
            if (there / "whole").is_file():
                return there / "bin"
            spool_of.commit(HERE.parents[1], sha)
            there.mkdir(parents=True, exist_ok=True)
            if shutil.disk_usage(there).free < ROOM:
                raise Refused(f"The disk has less than {ROOM // 10**9} GB free, so nothing is built (AGENTS.md)")
            for old in there.iterdir():
                drop_tree(old, self.folder) if old.is_dir() and not is_link(old) else old.unlink()
            began = time.monotonic()
            say(f"{clock()} {sha[:8]}: Its programs are being built")
            self.times.append((began, None))
            try:
                self.build(sha, there)
            finally:
                self.times[-1] = (began, time.monotonic())
            say(f"{clock()} {sha[:8]}: Built in {time.monotonic() - began:.0f} s")
            return there / "bin"

    def build(self, sha: str, there: pathlib.Path) -> None:
        tree = there / "s"  # A short folder: the build's paths are long on Windows.
        self.sources(sha, tree)
        code, out, err = run([CARGO, "xtask", "dist", "--release"], cwd=tree, seconds=5400, low=True)
        if code != 0:
            raise Trouble(f"The build of {sha[:8]}: {ended(code)}: {last_line(err, out)}")
        shutil.copytree(tree / "target" / "dist", there / "bin")
        for program in ("agentspace", "agentspace-operator", "agentspace-ssh-proxy"):
            if not (there / "bin" / f"{program}{END}").is_file():
                raise Trouble(f"The build of {sha[:8]} gave no {program}")
        (there / "whole").write_text(sha + "\n")
        try:
            drop_tree(tree, self.folder)
        except (
            OSError,
            Trouble,
        ) as e:  # Windows can hold a new file for a moment. The programs are whole all the same.
            say(f"{clock()} {sha[:8]}: Its sources are left there: {type(e).__name__}")

    def sources(self, sha: str, tree: pathlib.Path) -> None:
        url = f"{ARCHIVE}{sha}.zip"
        with urllib.request.urlopen(url, timeout=300) as answer:  # noqa: S310  # https, or a test's own file
            archive = zipfile.ZipFile(io.BytesIO(answer.read()))
        top = f"agentspace-{sha}/"
        for member in archive.infolist():
            if not member.filename.startswith(top):
                raise Trouble(f"The archive of {sha[:8]} is not one of that commit")
            member.filename = member.filename[len(top) :]
            if member.filename:
                archive.extract(member, tree)  # It leaves out `..` and a leading `/`.


# ---- One host ---------------------------------------------------------------------------------------------------------


def real_home() -> pathlib.Path:
    return pathlib.Path(os.path.expanduser("~"))


def has_include(config: pathlib.Path) -> bool:
    """Whether the real ssh configuration has agentspace's line above its first block, so that no program writes the file."""
    try:
        lines = config.read_bytes().removeprefix(b"\xef\xbb\xbf").split(b"\n")
    except OSError:
        return False
    for line in (x.strip(b" \t\r") for x in lines):
        if re.fullmatch(rb"(?i:include)[ \t]+agentspace\.d/\*", line):
            return True
        if re.match(rb"(?i:host|match)([ \t=]|$)", line):
            return False
    return False


class Host:
    LINKS = (".aws", "go")  # The sign-in, and Go's module cache, which each run's build of the board's program reads.
    CLIENT = ".agentspace/tailscale-client.json"  # By it a full run joins a host with a GPU to Tailscale.

    def __init__(self, hosts: Hosts, builds: Builds, name: str) -> None:
        self.hosts, self.name, self.host = hosts, name, hosts.hosts()[name]
        self.home = hosts.work / "h" / name
        self.bin = builds.bin(self.host["commit"])
        self.platform = self.host["platform"]
        self.target = fleet.Target(name, self.platform, self.host.get("host", ""))
        self.helps: dict[pathlib.Path, str] = {}
        self.ssh = real_home() / ".ssh"
        ours = ("AGENTSPACE_", "NEW_HOSTS_", "WINDOWS_FLEET_")
        self.env = {k: v for k, v in os.environ.items() if not k.upper().startswith(ours)}
        self.env |= {"USERPROFILE": str(self.home), "AGENTSPACE_SSH_DIR": str(self.ssh), "AWS_PAGER": ""}
        if not WINDOWS or "HOME" in self.env:
            self.env["HOME"] = str(self.home)

    # -- Its home

    def make_home(self) -> None:
        real = real_home()
        self.home.mkdir(parents=True)
        for link in self.LINKS:
            if (real / link).is_dir():
                make_link(self.home / link, real / link)
            elif link == ".aws":
                raise Trouble("The laptop has no AWS sign-in")
        for part in (
            ".ssh/id_ed25519.pub",
            ".claude/CLAUDE.md",
            ".agentspace/regions.json",
            ".agentspace/stack-parameters.json",
        ):
            (self.home / part).parent.mkdir(exist_ok=True)
            if (real / part).is_file():
                shutil.copyfile(real / part, self.home / part)
        if self.host["system"] == "gpu" and (real / self.CLIENT).is_file():
            # A second name of the one file, never a copy: it keeps the owner-only rules that its reader asks for.
            os.link(real / self.CLIENT, self.home / self.CLIENT)
        # What the lease CLI writes for no lease. A bare host never has one, and its retire refuses to guess without the file.
        (self.home / ".agentspace" / "leases.json").write_bytes(b'{"version":0,"leases":[]}\n')
        self.operator("ca", seconds=120)
        repository = f"SixbucksSolutions/{self.name}"
        self.lease_cli("project", "create", self.name, "--platform", self.platform, "--repository", repository)

    # -- Its programs

    def operator(
        self, *args: str, seconds: float = 300, env: dict[str, str] | None = None, words: str | None = None
    ) -> str:
        program = self.bin / f"agentspace-operator{END}"
        code, out, err = run([program, *args], env=self.env | (env or {}), cwd=self.home, seconds=seconds)
        if code != 0:
            raise Trouble(f"{words or args[0]}: {ended(code)}: {last_line(err, out)}")
        return out + err

    def lease_cli(self, *args: str, seconds: float = 300) -> Any:
        words = " ".join(args[:2])
        code, out, err = run([self.bin / f"agentspace{END}", *args], env=self.env, cwd=self.home, seconds=seconds)
        try:
            if code == 0:
                answer = json.loads(out)
                if (
                    args[:2] in (("lease", "create"), ("lease", "get"))
                    and answer.get("state") in ("pending", "ready")
                    and not self.target.matches(answer)
                ):
                    raise Trouble("The lease answer belongs to a different host")
                return answer
            why = json.loads(err.strip().splitlines()[-1])["error"]["message"]
        except ValueError, KeyError, IndexError, TypeError:
            why = "the answer is no JSON document" if code == 0 else last_line(err, out)
        raise Trouble(f"{words}: {ended(code)}: {mask(why)}")

    def lease_help(self, folder: pathlib.Path) -> str:
        if folder not in self.helps:
            program = folder / f"agentspace{END}"
            self.helps[folder] = fleet.helped(*run([program, "lease", "create", "--help"], env=self.env, cwd=self.home))
        return self.helps[folder]

    def name_for_make(self) -> None:
        """Keep the first build's choice with the reservation before anything can make a host."""
        if fleet.named(self.lease_help(self.bin)):
            self.target = fleet.Target(self.name, self.platform, f"{self.name[1:]}-tests")
            self.host = self.hosts.change(self.name, host=self.target.hostname)

    def whose(self, folder: pathlib.Path, *, named_only: bool = False) -> list[str]:
        """What a lease of this host says it is for, as far as the programs in the folder know it (D248)."""
        card, rest = self.name[1:].split("-", 1)  # This program made the name, from just these.
        help_text = self.lease_help(folder)
        flags = self.target.host_args(help_text)
        if named_only and not flags:  # The waiting-lease probe gave neither label nor owner before --host.
            return []
        return [*flags, *fleet.whose(help_text, card, rest)]

    def refused_by(self, folder: pathlib.Path) -> bool:
        """Whether the programs in the folder are too old for this host. Its leases' file keeps every lease it had, and a program
        that does not know `for` refuses the whole file (docs/state.md, What `for` adds), so it could not even retire the host."""
        try:
            leases: list[Record] = json.loads(fleet.text_of(self.home / ".agentspace" / "leases.json"))["leases"]
        except FileNotFoundError:
            leases = []
        help_text = self.lease_help(folder)  # Before even an older host without optional lease fields is stopped.
        if (self.target.hostname or any("host" in x for x in leases)) and not fleet.named(help_text):
            raise Refused("The requested programs cannot read leases with a host name")
        if any("fast_scratch" in x for x in leases):
            nvme_option(help_text)
        return any("for" in x for x in leases) and "--for" not in self.whose(folder)

    def leases(self) -> list[Any]:
        found: Any = self.lease_cli(
            "lease", "list", "--project", self.name, *history(self.bin, self.env, self.home)
        ).get("leases")
        if not is_list(found):
            raise Trouble("lease list: The answer has no leases in it")
        return [x for x in found if self.target.matches(x)]

    def release(self) -> None:
        for lease in self.leases():
            if lease["state"] in ("ready", "pending", "expired"):
                self.lease_cli("lease", "release", lease["id"])

    def state(self) -> str:
        said = self.operator("status", "-Host", self.target.operator, "-Platform", self.platform, words="status")
        found = re.search(r"^State\s+(\S+)", said, re.M)
        return found[1] if found else "not known"

    def stopped(self, *, keep_lease: bool = False) -> float:
        """Wait for a confirmed stop. The connection check keeps its lease so only ssh can start the host."""
        began = time.monotonic()
        if keep_lease:
            self.operator("down", "-Host", self.target.operator, "-Platform", self.platform)
        else:
            self.release()
        while (state := self.state()) != "stopped":
            if time.monotonic() - began > 15 * 60:
                raise Trouble(f"It is {state} 15 minutes after the stop request")
            time.sleep(5 * PAUSE)
        return round(time.monotonic() - began, 1)

    # -- Its log

    @property
    def log(self) -> pathlib.Path:
        return self.home / ".agentspace" / "hosts" / self.target.key / "provision.log"

    def steps(self, skip: int = 0) -> list[dict[str, Any]]:
        """The log's lines past the first `skip`, each with the seconds since the one before."""
        try:
            lines = fleet.text_of(self.log).split("\n")[:-1]
        except OSError:
            return []
        rows: list[dict[str, Any]] = []
        before: datetime.datetime | None = None
        for line in lines[skip:]:
            m = re.match(r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ) (\S+) (\S+?);?(?: (.*))?$", line)
            if not m:
                continue
            at = datetime.datetime.strptime(m[1], "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.UTC)
            row: dict[str, Any] = {
                "at": m[1],
                "step": m[2],
                "outcome": m[3],
                "more": mask(m[4] or "")[:300],
                "s": round((at - before).total_seconds()) if before else 0,
            }
            part = re.match(r"name=(\S+) seconds=(\d+)", m[4] or "") if m[3] == "part" else None
            own = re.search(r"(?:^| )seconds=(\d+)(?= reason=|$)", m[4] or "")
            if own and m[3] == "done" and m[2] != "run":  # The run's own are the whole run's, and no step's.
                row["s"] = int(own[1])
            if part:  # Parts run beside each other, so each says its own seconds, and the step's own line the whole.
                row |= {"outcome": f"part {part[1]}", "s": int(part[2])}
            else:
                before = at
            rows.append(row)
        return rows

    def log_length(self) -> int:
        try:
            return len(fleet.text_of(self.log).split("\n")) - 1
        except OSError:
            return 0

    # -- Its timings

    def request(self, size: str, gpu: str, fast: bool) -> list[str]:
        args = ["--project", self.name, "--platform", self.platform, "--size", size, "--ttl", "5h", "--wait"]
        disks: list[str] = self.host.get("disks", [])
        for disk in disks:
            args += ["--disk", disk]
        if fast:
            args.append(nvme_option(self.lease_help(self.bin)))
        said = self.whose(self.bin)
        if "--for" not in said:
            say(f"{clock()} {self.name}: {fleet.NOT_WHOLE}")
        return ["lease", "create", *args, *said, *(["--gpu", gpu] if gpu else [])]

    def lease(self, size: str, gpu: str = "", then: Callable[[], Row] | None = None, *, fast: bool = False) -> Row:
        """Seconds from `lease create` to `ready`, and from there to the first command that ssh answers. `then` is work that
        follows at once, and `work_s` is the seconds from `lease create` to its end."""
        skip = self.log_length()
        args = self.request(size, gpu, fast)
        began = time.monotonic()
        lease = self.lease_cli(*args, seconds=READY_SECONDS)
        while lease.get("state") == "pending":
            if time.monotonic() - began > READY_SECONDS:
                raise Trouble("Its lease was not ready within 45 minutes")
            steps = self.steps(skip)
            if any(
                s["step"] == "run" and s["outcome"] == "failed" for s in steps
            ):  # The next try would spoil the time.
                why = next((f"{s['step']}: {s['more']}" for s in steps if s["outcome"] in ("failed", "refused")), "")
                raise Trouble(f"Its set-up failed. {why}".strip())
            asked = time.monotonic()
            lease = self.lease_cli("lease", "get", lease["id"], "--wait", seconds=READY_SECONDS)
            if lease.get("state") == "pending":
                time.sleep(max(0.0, 2 * PAUSE - (time.monotonic() - asked)))
        if lease.get("state") != "ready":
            given: list[Any] = lease.get("reasons") or []
            why = "; ".join(str(r.get("message")) for r in given if is_object(r))
            raise Trouble(f"Its lease is {lease.get('state')}. {mask(why)}".strip())
        ready = time.monotonic()
        code, out, err = self.ssh_run("exit 0", seconds=300)
        if code != 0:
            raise Trouble(f"ssh to a ready host: {ended(code)}: {last_line(err, out)}")
        row: Row = {"ready_s": round(ready - began, 1), "answer_s": round(time.monotonic() - ready, 1)}
        if fast or "fast_scratch" in lease:
            if not fast or lease.get("fast_scratch") is not True:
                raise Trouble("The ready lease does not match the request for fast scratch")
            row["fast_scratch"] = True
        if then:
            row |= then()
            if "error" not in row:
                row["work_s"] = round(time.monotonic() - began, 1)
        for _ in range(60):  # The run writes its end a moment after the lease is ready.
            steps = self.steps(skip)
            if any(s["step"] == "run" and s["outcome"] in ("done", "failed") for s in steps):
                break
            time.sleep(PAUSE)
        return row | {"steps": steps}  # pyright: ignore[reportPossiblyUnboundVariable]  # The loop runs 60 times

    def first_work(self) -> Row:
        """A clone of agentspace at the host's commit, then its first build, on Windows its fetch. Each is timed on the host.
        A failure is in the row beside what was timed, since the host and its other timings stand."""
        script = FIRST_SH if self.platform.startswith("linux/") else FIRST_PS1
        script = script.replace("@REPOSITORY@", CLONE).replace("@COMMIT@", self.host["commit"])
        code, said = self.script(script.encode(), WORK_SECONDS)
        found = re.findall(r"^FIRST-WORK (clone_s|build_s|fetch_s) ([0-9]+\.[0-9])\r?$", said, re.M)
        row: Row = {key: float(value) for key, value in found}
        if re.search(r"^FIRST-WORK no-cargo\r?$", said, re.M):
            row["no_cargo"] = True
        if code != 0 or "clone_s" not in row or not ({"build_s", "fetch_s", "no_cargo"} & row.keys()):
            last = " | ".join([x.strip() for x in said.splitlines() if x.strip()][-5:])
            row["error"] = f"The first work: {ended(code)}: {mask(last)[-600:] or 'it said nothing'}"
        return row

    def bare(self) -> Row:
        """A host on which the template's first boot alone has run: a full run whose ssh and scp fail at once, so that it ends at
        its first copy, with the stack made, the machine answering and the operator's alias written."""
        no = self.home / ("no-ssh.cmd" if WINDOWS else "no-ssh")
        no.write_text("@exit /b 97\r\n" if WINDOWS else "#!/bin/sh\nexit 97\n", newline="")
        no.chmod(0o700)
        # A run that ends stops a host that no live lease holds, and this one is reached right after it. That stop is never
        # made on a guess: with no leases.json in the state folder it is not. To the run itself no file is no leases too.
        state = self.home / "no-leases"
        state.mkdir(exist_ok=True)
        began = time.monotonic()
        try:
            self.operator(
                "provision",
                "-Host",
                self.target.operator,
                "-Platform",
                self.platform,
                seconds=READY_SECONDS,
                env={
                    "AGENTSPACE_SSH_CMD": str(no),
                    "AGENTSPACE_SCP_CMD": str(no),
                    "AGENTSPACE_STATE_DIR": str(state),
                },
            )
        except Trouble:
            steps = self.steps()
            past = any(
                s["step"] in ("bootstrap", "resync", "record")
                or (s["step"] == "sync" and s["outcome"] == "done")
                or (s["step"] == "setup" and s["outcome"].startswith(("done", "part ")))
                for s in steps
            )
            if past or not any(s["step"] == "start" and s["outcome"] == "done" for s in steps):
                raise
        else:
            raise Trouble("Its run did not end at its first copy, so it is not bare")
        ready = time.monotonic()
        code, out, err = self.ssh_run("echo ok", seconds=300)
        if code != 0:
            raise Trouble(f"ssh to a bare host: {ended(code)}: {last_line(err, out)}")
        return {"ready_s": round(ready - began, 1), "answer_s": round(time.monotonic() - ready, 1), "steps": steps}

    def events(self) -> list[list[object]]:
        """What AWS did for its stack: the seconds since the first, the resource and its state. A look, so it fails nothing."""
        try:
            stack, region = next(
                (h["stack"], h.get("region", "us-east-2"))
                for h in self.records()
                if self.target.matches(h, record=True)
            )
            code, out, _ = run(
                [
                    AWS,
                    "cloudformation",
                    "describe-stack-events",
                    "--stack-name",
                    stack,
                    "--region",
                    region,
                    "--output",
                    "json",
                ],
                env=self.env,
                cwd=self.home,
                seconds=120,
            )
            found: list[tuple[datetime.datetime, str, str]] = (
                [
                    (datetime.datetime.fromisoformat(e["Timestamp"]), e["LogicalResourceId"], e["ResourceStatus"])
                    for e in json.loads(out)["StackEvents"]
                ]
                if code == 0
                else []
            )
        except OSError, ValueError, KeyError, TypeError, StopIteration:
            return []
        found.sort(key=lambda e: e[0])
        return [
            [round((at - found[0][0]).total_seconds()), "stack" if what == stack else mask(what), state]
            for at, what, state in found
        ]

    # -- A command on it

    def ssh_run(self, command: str, given: bytes = b"", seconds: float = 600) -> tuple[int | None, str, str]:
        if self.host["bare"]:
            self.operator(
                "status", "-Host", self.target.operator, "-Platform", self.platform, words="status"
            )  # A new certificate.
            alias = f"agentspace-host.{self.target.key}"
        else:
            alias = self.target.alias
        return run(
            [fleet.SSH, *fleet.OPTIONS, alias, command], env=self.env, cwd=self.home, given=given, seconds=seconds
        )

    def script(self, text: bytes, seconds: float) -> tuple[int | None, str]:
        way = BASH if self.platform.startswith("linux/") else POWERSHELL51 if self.host["bare"] else fleet.BOOTSTRAP
        code, out, err = self.ssh_run(way, given=text.rstrip() + b"\n#fleet-end", seconds=seconds)
        if self.host["bare"]:  # Its sshd's own shell makes a 1 of every exit but 0, so the boot says the script's.
            told = re.search(r"^NEW-HOSTS-EXIT (-?\d+)\r?\n?\Z", out, re.M)
            if told:
                code, out = int(told[1]) & 0xFF, out[: told.start()]
        return code, out + ("\n[stderr]\n" + err if err.strip() else "")

    # -- Its end

    def records(self) -> list[Any]:
        try:
            return json.loads(fleet.text_of(self.home / ".agentspace" / "hosts.json"))["hosts"]
        except FileNotFoundError:
            return []

    def patiently(self, *args: str) -> str:
        """An operator command that waits for a run under way: one that a lease started goes on when its relay has ended. A host
        that stops lets go of its disk only when it has stopped."""
        began = time.monotonic()
        while True:
            try:
                return self.operator(*args, seconds=3600)
            except Trouble as e:
                wait = re.search(
                    r"already running|try again once that operation has finished|did not let go of disk", str(e)
                )
                if not wait or time.monotonic() - began > READY_SECONDS:
                    raise
                time.sleep(15 * PAUSE)

    def retire(self) -> None:
        """Its leases, its data disks, its stack with its boot disk, by its own operator, then the links of its home. A host that
        never got a record has no stack."""
        if (self.home / ".agentspace" / "leases.json").exists():
            self.release()
        records = self.records()
        if records and not all(self.target.matches(r, record=True) for r in records):
            raise Trouble("This home's registry has a different host, so it was not retired")
        if records:
            here = ("-Host", self.target.operator, "-Platform", self.platform)
            if self.host.get("disks"):
                try:
                    self.stopped()  # A host that runs or stops may not let go of a disk.
                except Trouble:
                    pass  # It MAY have no instance. The remove says what is wrong.
            disks: list[str] = self.host.get("disks", [])
            for disk in (d.split(":")[0] for d in disks):  # The operator retires no host that has one.
                look = ("-DiscardWork",) if self.platform.startswith("linux/") else ()
                self.patiently("disk", *here, "-Remove", disk, "-Confirm", f"{self.target.key}:{disk}", *look)
            self.patiently("retire", *here, "-Confirm", self.target.key)
        for link in self.LINKS:
            drop_link(self.home / link)
        (self.home / self.CLIENT).unlink(missing_ok=True)  # This name alone. The laptop's own stays.
        self.hosts.change(self.name, state="retired")


# ---- The jobs, on the laptop ------------------------------------------------------------------------------------------


class Work:
    """What the relay does for a job. Every member of a job is looked at before it is used, since the feed MAY hold anything."""

    def __init__(self, work: str | pathlib.Path, most: int = 16, most_gpu: int = 2, first: int = 1) -> None:
        self.all, self.builds = Hosts(work, most, most_gpu, first), Builds(work)
        self.told: dict[str, float] = {}
        self.alarm: Callable[[str, str], None] = lambda _name, _text: None  # The relay gives the way to the EC2 host.

    def each(self, names: list[str], work: Callable[[str, Together], Row]) -> list[Row]:
        """The work for each host at the same moment, and one document a host. A host's failure is in its own. `work` gets the
        host's name and `together`, which holds it until every host of the job is as far."""
        rows: dict[str, Row] = {}
        gate = threading.Barrier(len(names))

        def one(name: str) -> None:
            row: Row = {}
            passed, began = False, time.monotonic()

            def together(seconds: float) -> None:
                nonlocal passed, began
                gate.wait(seconds)
                passed, began = True, time.monotonic()

            try:
                row = work(name, together)
            except (Trouble, Refused) as e:
                row = {"error": str(e)}
            except threading.BrokenBarrierError:
                row = {"error": "Another host of its job failed before the start, so it was not started"}
            except Exception as e:  # noqa: BLE001  # A host's failure is in its own row
                row = {"error": f"{type(e).__name__} in the relay"}
            if "error" in row and not passed:  # One that fails after the start stops no other.
                gate.abort()
            if "ready_s" in row and self.builds.ran_since(began):
                row["build_beside"] = True
            host = self.all.hosts()[name]
            rows[name] = {
                "name": name,
                "system": host["platform"],
                "commit": host["commit"],
                "size": host["size"],
                "bare": host["bare"],
            } | row
            done = f"Ready in {row['ready_s']} s" if "ready_s" in row else "Done"
            say(f"{clock()} {name}: {row.get('error') or done}")

        threads = [threading.Thread(target=one, args=(n,), daemon=True) for n in names]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        return [rows[n] for n in names]

    def named(self, names: Any, old: bool = False) -> None:
        """Every name is a host that this program made. For a retire, one that is retired already is no reason to stop."""
        if not is_list(names) or not names or len(set(map(str, names))) != len(names):
            raise Refused("The job names no hosts")
        hosts = self.all.hosts()
        for name in names:
            if not (old and isinstance(name, str) and hosts.get(name, {}).get("state") == "retired"):
                self.all.one(name, old)

    def on(self, names: Any, what: str, work: Callable[[str, Together], Row]) -> list[Row]:
        """All of the hosts are taken before any work starts, and each is given back when its own part has ended, so that a host
        that is ready can be read, or retired, while another of its job is still on its way."""
        self.named(names)
        taken: dict[str, contextlib.AbstractContextManager[None]] = {}
        try:
            for name in names:
                one = self.all.taken(name, what)
                one.__enter__()
                taken[name] = one

            def own(name: str, together: Together) -> Row:
                try:
                    return work(name, together)
                finally:
                    taken.pop(name).__exit__(None, None, None)

            return self.each(names, own)
        finally:
            for one in taken.values():
                one.__exit__(None, None, None)

    def make(self, job: dict[str, Any]) -> list[Row]:
        card, systems, commits, size = (job.get(k) for k in ("card", "systems", "commits", "size"))
        bare, first = bool(job.get("bare")), bool(job.get("first_work"))
        if not isinstance(card, str) or not re.fullmatch(r"[0-9]{4}", card):
            raise Refused("A card is four digits")
        if (
            not is_list(systems)
            or not systems
            or any(s not in tuple(SYSTEMS) for s in systems)
            or len(set(systems)) != len(systems)
        ):
            raise Refused(f"A system is one of {', '.join(SYSTEMS)}")
        if (
            not is_list(commits)
            or not 1 <= len(commits) <= 12
            or any(not isinstance(c, str) or not SHA.fullmatch(c) for c in commits)
        ):
            raise Refused("A commit is given whole, as 40 digits")
        if size not in (None, *SIZES):
            raise Refused(f"A size is one of {', '.join(SIZES)}")
        fast = job.get("fast_scratch", False)
        if not isinstance(fast, bool) or (bare and fast):
            raise Refused("Only a lease can ask for fast scratch")
        if bare and (any(s != "win" for s in systems) or size or first):
            raise Refused("A bare host is a Windows host with no GPU, and takes no size and no first work")
        disks: Any = job.get("disks") or []
        if (
            not is_list(disks)
            or len(disks) > 4
            or (bare and disks)
            or any(not any(fits(SYSTEMS[s][0], d) for s in systems) for d in disks)
        ):
            raise Refused(
                "A disk is <two words or more>:<GiB> on Linux and D:<GiB> to G:<GiB> on Windows, 32 to 512 GiB, "
                "4 at most"
            )
        for commit in dict.fromkeys(commits):
            self.builds.bin(commit)  # Before any name is taken, so that a build that fails makes no host.
        wanted = [
            (card, s, "abcdefghijkl"[n], c, size or SYSTEMS[s][1], bare, [d for d in disks if fits(SYSTEMS[s][0], d)])
            for s in systems
            for n, c in enumerate(commits)
        ]
        names = self.all.reserve(wanted, job.get("rehearsal"))

        def work(name: str, together: Together) -> Row:
            host = Host(self.all, self.builds, name)
            host.make_home()
            together(600)
            host.name_for_make()
            say(f"{clock()} {name}: " + ("Its bare run starts" if bare else "Its lease is asked for"))
            gpu = "l4" if host.host["system"] == "gpu" else ""
            row = (
                host.bare()
                if bare
                else host.lease(host.host["size"], gpu, host.first_work if first else None, fast=fast)
            )
            try:
                self.all.change(name, state="made")
            except (OSError, Trouble) as e:  # The host and its times stand all the same.
                say(f"{clock()} {name}: The hosts' file does not say that it was made: {type(e).__name__}")
            return row | {"events": host.events()}

        return self.on(names, "it is being made", work)

    def again(self, job: dict[str, Any], act: str) -> list[Row]:
        # Each is used only where it was checked: a size below, and a commit by `bin`, which refuses what is none.
        size, commit = cast("str", job.get("size")), cast("str", job.get("commit"))
        fast = job.get("fast_scratch", False)
        if not isinstance(fast, bool) or (fast and act != "size"):
            raise Refused("Only size can add fast scratch to the next lease")
        # Only the timed comparison uses a mixed pair. Both members belong to this rehearsal
        # (checked by do), so they can share the barrier after both stops, before either start.
        pair = job.get("pair", False)
        if pair is not False and (
            pair is not True
            or not fast
            or "rehearsal" not in job
            or not is_list(job.get("hosts"))
            or len(job["hosts"]) != 2
        ):
            raise Refused("A comparison needs a marked pair of hosts")
        if act == "size" and size not in SIZES:
            raise Refused(f"A size is one of {', '.join(SIZES)}")
        if act in ("update", "sync"):
            self.builds.bin(commit)

        def work(name: str, together: Together) -> Row:
            host = Host(self.all, self.builds, name)
            if host.host["bare"]:
                raise Refused("A bare host has no lease")
            if act in ("scratch-down", "scratch-beside"):
                leases = [x for x in host.leases() if x["state"] in ("ready", "pending")]
                if len(leases) != 1 or leases[0]["state"] != "ready":
                    raise Refused("Expected one ready lease")
                if act == "scratch-down":
                    if leases[0].get("fast_scratch") is not True:
                        raise Refused("Expected a fast scratch lease")
                    return {"stop_s": host.stopped(keep_lease=True)}
                if "fast_scratch" in leases[0] or host.host["system"] == "gpu":
                    raise Refused("Expected a plain host")
                other = host.lease_cli(*host.request(host.host["size"], "", True), seconds=READY_SECONDS)
                if (
                    other.get("state") != "unsatisfiable"
                    or other.get("fast_scratch") is not True
                    or [reason["code"] for reason in other["reasons"]] != ["no_capacity"]
                ):
                    raise Trouble("Expected no_capacity beside a held plain host")
                return {"reason": "no_capacity"}
            if act in ("update", "sync") and host.refused_by(self.builds.bin(commit)):
                raise Refused(
                    f"The programs of {commit[:8]} are older than v1.20 and could not read this host's leases, so it was "
                    "left as it is. Make a new host at that commit"
                )
            if act == "sync":
                # The old pwsh stays in use until restart. Like update, this changes which programs do the next job.
                if host.host["state"] != "made" or host.state() != "running":
                    raise Refused("A sync needs a running host")
                together(600)
                host.bin = self.builds.bin(commit)
                try:
                    said = host.operator(
                        "sync", "-Host", host.target.operator, "-Platform", host.platform, seconds=6000
                    )
                except Trouble:
                    raise Trouble("The operator's sync failed") from None
                self.all.change(name, commit=commit)
                # Only the pinned warning's form can leave the relay. Count every other install warning against it.
                warnings: list[str] = []
                for line in said.splitlines():
                    if line.startswith(("install.ps1: warning:", "setup.ps1: warning:")):
                        match = re.fullmatch(
                            r"install\.ps1: warning: (This host has PowerShell 7\.[0-9]+\.[0-9]+ until its next start, "
                            r"which puts 7\.[0-9]+\.[0-9]+ in its place)",
                            line,
                        )
                        warnings.append(match[1] if match else "Other warning")
                return {"warnings": warnings}
            stop = host.stopped()
            if act == "size":
                self.all.change(name, size=size)
            if act == "update":
                self.all.change(name, commit=commit)
            host = Host(self.all, self.builds, name)
            together(1200)
            return {"stop_s": stop} | host.lease(
                host.host["size"],
                "l4" if host.host["system"] == "gpu" else "",
                fast=fast and (not pair or name == job["hosts"][0]),
            )

        return self.on(job.get("hosts"), act, work)

    def first_work(self, names: Any) -> list[Row]:
        def work(name: str, together: Together) -> Row:
            host = Host(self.all, self.builds, name)
            if host.host["bare"]:
                raise Refused("A bare host has nothing of agentspace on it")
            together(600)
            return host.first_work()

        return self.on(names, "its first work", work)

    def retire(self, names: Any) -> list[Row]:
        """Each host by itself, so that one at work, or one that fails, keeps no other alive."""
        self.named(names, old=True)

        def work(name: str, _together: Together) -> Row:
            try:
                with self.all.taken(name, "it is being retired", old=True):
                    Host(self.all, self.builds, name).retire()
            except Refused:  # The relay itself retires an old one, maybe since the job was asked for.
                if self.all.hosts()[name]["state"] != "retired":
                    raise
            return {}

        return self.each(names, work)

    def status(self) -> list[str]:
        lines: list[str] = []
        for name, host in sorted(self.all.hosts().items()):
            if host["state"] != "retired":
                old = age(host)
                lines.append(
                    f"{name}  {host['commit'][:8]}  {host['size']:<4} {host['state']:<7} "
                    f"{int(old // 3600)}h {int(old % 3600 // 60):02}m  {'bare  ' if host['bare'] else ''}"
                    f"{self.all.busy.get(name, '')}{'  PAST 4 HOURS' if old > MOST_AGE else ''}".rstrip()
                )
        return lines or ["No host is there"]

    def script(self, job: dict[str, Any]) -> tuple[int, str]:
        name = cast("str", job.get("name"))  # `one` refuses what names no host.
        self.all.one(name)
        try:
            text = base64.b64decode(job["script"], validate=True)
            seconds = min(max(float(job.get("timeout", 600)), 1), 3 * 3600)
        except KeyError, ValueError, TypeError:
            raise Refused("The job holds no script that can be read") from None
        with self.all.taken(name, "a script runs on it"):
            code, said = Host(self.all, self.builds, name).script(text, seconds)
        return (
            (-1, said + "\n[No end in time. The script MAY still run on the host]\n") if code is None else (code, said)
        )

    def do(self, job: dict[str, Any]) -> tuple[int, str]:
        """The exit and the text of one job."""
        act = job.get("act")
        # An older relay MUST refuse a new request instead of silently making a plain host.
        if act in ("scratch-make", "scratch-size", "scratch-rehearse-make"):
            act = act.removeprefix("scratch-")
            job = job | {"fast_scratch": True}
        if act in ("scratch-down", "scratch-beside") and "rehearsal" not in job:
            raise Refused("Only a rehearsal can ask for this check")
        if "rehearsal" in job:
            batch = job["rehearsal"]
            if not isinstance(batch, str) or not re.fullmatch("[0-9a-f]{32}", batch):
                raise Refused("The rehearsal mark is invalid")
            # A lost make answer can leave the caller with no names. Retire the marked hosts alone, even then.
            ours = [n for n, h in self.all.hosts().items() if h.get("rehearsal") == batch]
            # A relay from before this command MUST refuse a marked make. It cannot find the hosts after a lost reply.
            if act == "rehearse-make":
                act = "make"
            elif act == "retire":
                if not ours:
                    return 0, 'NEW-HOSTS {"act":"retire","rows":[]}\n'
                job = job | {"hosts": ours}
            else:
                names = [job.get("name")] if act == "script" else job.get("hosts")
                if not is_list(names) or not names or any(n not in ours for n in names):
                    raise Refused("This rehearsal made no such host")
        if act == "status":
            return 0, "\n".join(self.status()) + "\n"
        if act == "script":
            return self.script(job)
        if act == "build":
            self.builds.bin(job.get("commit"))
            return 0, f"The programs of {job['commit'][:8]} are there\n"
        if act == "make":
            rows = self.make(job)
        elif act in ("size", "restart", "update", "sync", "scratch-down", "scratch-beside"):
            rows = self.again(job, act)
        elif act == "first-work":
            rows = self.first_work(job.get("hosts"))
        elif act == "retire":
            rows = self.retire(job.get("hosts"))
        else:
            raise Refused("No such work")
        return int(any("error" in r for r in rows)), "NEW-HOSTS " + json.dumps({"act": act, "rows": rows}) + "\n"

    def old_ones(self) -> None:
        """Retires what is past its 4 hours, each beside the others. One that is at work goes when that work has ended."""

        def end(name: str) -> None:
            try:
                why = self.retire([name])[0].get("error")
            except (Refused, Trouble) as e:
                why = str(e)
            if why:
                text = f"{clock()} {name}: PAST 4 HOURS AND NOT RETIRED. It is tried again every 10 minutes. {why}"
                say(text)
                self.alarm(name, text)

        for name, host in self.all.hosts().items():
            if (
                host["state"] != "retired"
                and age(host) > MOST_AGE
                and name not in self.all.busy
                and time.monotonic() - self.told.get(name, -1e9) > 600 * PAUSE
            ):
                self.told[name] = time.monotonic()
                say(f"{clock()} {name}: It is past 4 hours, and is retired now")
                threading.Thread(target=end, args=(name,), daemon=True).start()


class Relay(fleet.Relay):
    """windows-fleet.py's relay, with this program's jobs."""

    def __init__(self, work: Work, source: str, command: str, config: pathlib.Path) -> None:
        super().__init__(work.all, source, command)  # pyright: ignore[reportUnknownMemberType]  # The same base
        self.jobs, self.config, self.was = work, config, hashlib.sha256(config.read_bytes()).digest()
        work.alarm = self.alarm

    def alarm(self, name: str, text: str) -> None:
        """An answer that nobody asked for, so it stays in the spool's `out`, where every command of the EC2 side tells it."""
        with self.lock:
            if self.feed is not None:
                self.answer({"id": f"alarm-{name}-{time.strftime('%H%M%S')}", "host": name}, 1, 0, text + "\n")

    def do(self, job: dict[str, Any]) -> tuple[int, str]:
        try:
            if hashlib.sha256(self.config.read_bytes()).digest() != self.was and job.get("act") not in (
                "status",
                "retire",
            ):
                return -2, (
                    "The laptop's ssh configuration has changed since the relay started, so it does no more work. "
                    "Start it again\n"
                )
            return self.jobs.do(job)
        except Refused as e:
            return 2, f"Refused: {e}.\n"


def relay(a: argparse.Namespace) -> int:
    config = real_home() / ".ssh" / "config"
    if not has_include(config):
        raise Refused(
            "The laptop's ssh configuration has no `Include agentspace.d/*` line at its top, "
            "so a program would write it"
        )
    if a.source.startswith("-"):
        raise Refused("--from is an ssh name")
    work = Work(a.work, a.most, a.most_gpu, a.first)
    hosts = work.all.hosts()
    for name, host in hosts.items():
        if host["state"] == "making":
            say(f"{clock()} {name}: It was not made to its end, or an earlier relay ended while it was made. Retire it")
    if any(h["state"] != "retired" for h in hosts.values()):
        say("Hosts that are there already:\n" + "\n".join(work.status()))

    def watch() -> None:
        while True:
            try:
                work.old_ones()
            except Exception as e:  # noqa: BLE001  # The look MUST go on
                say(f"{clock()} The look for old hosts failed: {type(e).__name__}")
            time.sleep(60 * PAUSE)

    threading.Thread(target=watch, daemon=True).start()
    try:
        return Relay(work, a.source, a.feed_command or f"python3 -I {a.ec2_script} feed", config).serve()
    except KeyboardInterrupt:
        say("Hosts that are there, and cost until they are retired:\n" + "\n".join(work.status()))
        raise


def here(a: argparse.Namespace) -> int:
    work = Work(a.work)
    if a.what == "status":
        print("\n".join(work.status()))
        return 0
    names = [n for n, h in work.all.hosts().items() if h["state"] != "retired"] if a.all else a.hosts
    if not names:
        raise Refused("No host is named, and --all is not given")
    rows = work.retire(names)
    return int(any("error" in r for r in rows))


# ---- The EC2 side -----------------------------------------------------------------------------------------------------


def ask(spool: pathlib.Path, job: dict[str, Any], timeout: float) -> tuple[int | None, str]:
    """One job, and its answer: the exit, or None when there was none, and the text."""
    name = f"{time.strftime('%H%M%S')}-{job['act']}-{uuid.uuid4().hex[:8]}"
    spool_of.put_json(
        spool / "jobs" / f"{name}.json", job | {"id": name, "host": job.get("name") or job["act"], "lane": name}
    )
    began, taken, out = time.monotonic(), None, spool / "out" / f"{name}.json"
    while not out.exists():
        now = time.monotonic()
        if taken is None and not (spool / "jobs" / f"{name}.json").exists():
            taken = now
        if taken is None and now - began > spool_of.TAKEN_IN:
            try:
                (spool / "jobs" / f"{name}.json").unlink()
                return None, "The laptop's relay did not take this. Does it run?\n"
            except FileNotFoundError:
                continue
        if taken is not None and now - taken > timeout + 90:
            return None, "No answer came. It is not known whether this ran\n"
        time.sleep(0.2)
    code, text = json.loads(out.read_text())["exit"], out.with_suffix(".txt").read_text("utf-8", "replace")
    for left in ("taken/{}.json", "taken/{}.by", "out/{}.json", "out/{}.txt"):
        (spool / left.format(name)).unlink(missing_ok=True)
    return code, text


# ---- The new hosts of a PowerShell rehearsal (#0702) ---------------------------------------------------------------------

# These scripts are only for hosts made by this run. Nothing read there is sent back but the version, the boot's
# event number, the presence of the old folder and the hashes. The changed settings are still valid JSON.
PROBE = r"""$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
try {
    $result = @{ version = $PSVersionTable.PSVersion.ToString() }
    @CHECK@
    'REHEARSAL ' + (ConvertTo-Json -Compress -InputObject $result)
} catch {
    'The PowerShell probe could not finish.'
    exit 2
}
"""
CHECK_FILES = r"""
    $boot = @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-General'; Id = 12 }
    $result.boot = (Get-WinEvent -FilterHashtable $boot -MaxEvents 1).RecordId
    $result.old = Test-Path -LiteralPath (Join-Path (Split-Path -Parent $PSHOME) 'agentspace-old')
    $files = @{
        profile = @((Join-Path $PSHOME 'profile.ps1'), (Join-Path $PSHOME 'Microsoft.PowerShell_profile.ps1'))
        settings = @((Join-Path $PSHOME 'powershell.config.json'))
        data = @('D:\rehearsal-a.bin', 'D:\rehearsal-b.bin')
    }
    @SEED@
    foreach ($key in $files.Keys) {
        $hashes = foreach ($path in $files[$key]) {
            if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
                'REHEARSAL missing ' + $key
                exit 1
            }
            (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash
        }
        $bytes = [Text.Encoding]::ASCII.GetBytes(($hashes -join ''))
        $result[$key] = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
    }
"""
SEED_FILES = r"""
    foreach ($path in $files.profile) {
        [IO.File]::AppendAllText($path, [Environment]::NewLine + '# PowerShell rehearsal ' + [Guid]::NewGuid())
    }
    $settings = $files.settings[0]
    if (-not [IO.File]::Exists($settings)) { [IO.File]::WriteAllText($settings, '{}') }
    [IO.File]::AppendAllText($settings, [Environment]::NewLine + '  ')
    foreach ($path in $files.data) {
        [IO.File]::WriteAllBytes($path, [Security.Cryptography.RandomNumberGenerator]::GetBytes(4096))
    }
"""


def measured(seconds: object) -> bool:
    return isinstance(seconds, int | float) and not isinstance(seconds, bool) and 0 < seconds <= 24 * 3600


class Rehearsal:
    """One make, its checks and its retire. Each has its own mark, including beside another run for the same card."""

    def __init__(self, spool: pathlib.Path, card: str, system: str, label: str) -> None:
        self.spool, self.label = spool, label
        self.card, self.system = card, system
        self.batch = uuid.uuid4().hex
        self.step = "make"
        self.lock, self.code, self.notes = threading.Lock(), 0, list[str]()
        self.names: list[str] = []

    def note(self, text: str, code: int = 0) -> None:
        with self.lock:
            self.code = max(self.code, code)
            self.notes.append(f"{self.label} — {text}")

    def owned_name(self, name: object) -> bool:
        return isinstance(name, str) and bool(NAME.fullmatch(name)) and name.startswith(f"v{self.card}-{self.system}-")

    def rows(self, act: str, **fields: Any) -> list[Row]:
        """Never relay an error's text. The only job data that go in the report are checked names and measurements."""
        self.step = act
        job = {"act": "rehearse-make" if act == "make" else act, "rehearsal": self.batch, **fields}
        if fields.get("fast_scratch") and act in ("make", "size"):
            job["act"] = "scratch-" + job["act"]
        code, text = ask(self.spool, job, 3 * 3600)
        if type(code) is not int or code not in (0, 1) or not text.startswith("NEW-HOSTS "):
            raise ValueError
        document: Any = json.loads(text.removeprefix("NEW-HOSTS "))
        if not is_object(document) or document.get("act") != act or not is_list(document.get("rows")):
            raise ValueError
        rows: list[Row] = document["rows"]
        if not all(is_object(row) and self.owned_name(row.get("name")) for row in rows):
            raise ValueError
        names = [row["name"] for row in rows]
        if len(set(names)) != len(names):
            raise ValueError
        if act == "make":
            self.names = names
        elif act == "retire":
            if not set(self.names) <= set(names):
                raise ValueError
        elif names != self.names:
            raise ValueError
        errors = [r["name"] for r in rows if "error" in r]
        if code and not errors:
            raise ValueError
        if errors:
            message = "Could not retire" if act == "retire" else f"The {act} job failed for"
            self.note(f"{message} {', '.join(errors)}.", 1)
        return rows

    def probe(self, name: str, version: str, stage: str, *, files: bool = False, seed: bool = False) -> Row | None:
        self.step = f"the probe {stage}"
        check = CHECK_FILES.replace("@SEED@", SEED_FILES if seed else "") if files else ""
        script = base64.b64encode(PROBE.replace("@CHECK@", check).encode()).decode()
        job = {"act": "script", "name": name, "script": script, "timeout": 180, "rehearsal": self.batch}
        code, text = ask(self.spool, job, 180)
        what = f"{name} {stage}"
        replies = [line.removeprefix("REHEARSAL ") for line in text.splitlines() if line.startswith("REHEARSAL ")]
        if (
            type(code) is int
            and code == 1
            and len(replies) == 1
            and replies[0] in ("missing profile", "missing settings", "missing data")
        ):
            self.note(f"{what} has a {replies[0]} file.", 1)
            return None
        if type(code) is not int or code != 0 or len(replies) != 1:
            self.note(f"No complete PowerShell probe for {what}.", 2)
            return None
        answer: Any = json.loads(replies[0])
        if not is_object(answer) or not isinstance(answer.get("version"), str) or not answer["version"]:
            raise ValueError
        if answer["version"] != version:
            self.note(f"{what} did not answer PowerShell {version}.", 1)
        else:
            self.note(f"{what} answered PowerShell {version}.")
        if files:
            if (
                type(answer.get("boot")) is not int
                or answer["boot"] <= 0
                or type(answer.get("old")) is not bool
                or not all(
                    isinstance(answer.get(k), str) and re.fullmatch("[0-9a-fA-F]{64}", answer[k])
                    for k in ("profile", "settings", "data")
                )
            ):
                self.note(f"No complete file and boot evidence for {what}.", 2)
                return None
            if answer["old"]:
                self.note(f"The old PowerShell folder is still there on {what}.", 1)
        return answer

    def upgrade(self, candidate: str, old: str, new: str) -> None:
        name = self.names[0]
        before = self.probe(name, old, "before sync", files=True, seed=True)
        if not before:
            return
        sync = self.rows("sync", hosts=self.names, commit=candidate)[0]
        if "error" in sync:
            return
        if sync.get("commit") != candidate or not is_list(sync.get("warnings")):
            raise ValueError
        expected = f"This host has PowerShell {old} until its next start, which puts {new} in its place"
        if sync["warnings"] != [expected]:
            self.note("Sync did not give exactly the one expected PowerShell warning.", 1)
        else:
            self.note(f"One sync warning. {expected}.")
        after = self.probe(name, old, "after sync", files=True)
        if after and after["boot"] != before["boot"]:
            self.note("The host restarted during sync.", 1)
        restart = self.rows("restart", hosts=self.names)[0]
        if "error" in restart:
            return
        if (
            restart.get("commit") != candidate
            or not measured(restart.get("stop_s"))
            or not measured(restart.get("ready_s"))
        ):
            raise ValueError
        final = self.probe(name, new, "after restart", files=True)
        if final and final["boot"] == before["boot"]:
            self.note("The stop and start did not give a new boot.", 1)
        for when, reading in (("sync", after), ("restart", final)):
            if reading:
                for key in ("profile", "settings", "data"):
                    if reading[key] != before[key]:
                        self.note(f"The {key} hash changed after {when}.", 1)
        if not self.code:
            self.note(
                f"The boot changed only at restart. Stop took {restart['stop_s']:g} s and start to ready took "
                f"{restart['ready_s']:g} s. Both profiles, settings and both D: files matched by SHA-256. "
                "The old folder was gone."
            )

    def compare(self, rows: list[Row], old: str, new: str) -> None:
        if any(r.get("build_beside") for r in rows):
            self.note("The laptop ran a build beside the timing, so the comparison is inconclusive.", 2)
        seconds = [Decimal(str(r["ready_s"])) for r in rows]  # A difference of exactly 10% passes.
        candidate, main = statistics.median(seconds[::2]), statistics.median(seconds[1::2])
        self.note(
            f"Median seconds to ready were {candidate:.2f} for the candidate and {main:.2f} for main "
            f"({(candidate / main - 1) * 100:+.2f}%)."
        )
        if candidate * 10 > main * 11:
            self.note("The candidate was more than 10% slower to ready.", 1)
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            list(pool.map(self.probe, self.names, [new, old] * 2, ["at ready"] * 4))

    def make(self, main: str, candidate: str, old: str, new: str, *, upgrade: bool) -> None:
        commits = [main] if upgrade else [candidate] if self.system == "gpu" else [candidate, main] * 2
        rows = self.rows(
            "make", systems=[self.system], card=self.card, commits=commits, disks=["D:32"] if upgrade else []
        )
        if len(rows) != len(commits):
            raise ValueError
        for i, (row, commit) in enumerate(zip(rows, commits, strict=True)):
            if row["name"] != self.names[0][:-1] + "abcd"[i] or row.get("commit") != commit or row.get("bare"):
                raise ValueError
            if "error" not in row:
                if not measured(row.get("ready_s")):
                    raise ValueError
                self.note(f"{row['name']} ({commit[:8]}) was ready in {row['ready_s']:g} s.")
        if self.code:
            return
        if upgrade:
            self.upgrade(candidate, old, new)
        elif self.system == "gpu":
            self.probe(self.names[0], new, "at ready")
        else:
            self.compare(rows, old, new)

    def run(self, main: str, candidate: str, old: str, new: str, *, upgrade: bool) -> tuple[int, list[str]]:
        try:
            self.make(main, candidate, old, new, upgrade=upgrade)
        except Exception:  # noqa: BLE001  # A lost reply or a damaged one is never printed and still needs a retire
            self.note(f"The relay gave no usable evidence for {self.step}.", 2)
        finally:
            try:
                rows = self.rows("retire", hosts=self.names)
                if not any("error" in r for r in rows):
                    if rows:
                        self.note("Retired " + ", ".join(r["name"] for r in rows) + ".")
                    else:
                        self.note("The relay found no marked hosts to retire.")
            except Exception:  # noqa: BLE001  # A damaged reply can itself carry secrets
                which = ", ".join(self.names) or f"any {self.system} hosts made for #{self.card} here"
                self.note(f"Could not confirm retirement of {which}. Check the relay's status.", 2)
        return self.code, self.notes


def rehearse(
    spool: pathlib.Path, card: str, main: str, candidate: str, old: str, new: str, gpu: bool
) -> tuple[int, list[str]]:
    """The two pairs share one start barrier. The upgrade and optional GPU each run and retire independently."""
    if (
        not re.fullmatch("[0-9]{4}", card)
        or not all(SHA.fullmatch(c) for c in (main, candidate))
        or not all(re.fullmatch(r"7\.[0-9]+\.[0-9]+", v) for v in (old, new))
        or main == candidate
        or old == new
    ):
        return 2, ["The rehearsal needs a card and two distinct commits and PowerShell versions."]
    parts = [("win", "New Windows hosts", False), ("win", "Windows upgrade", True)]
    if gpu:
        parts.append(("gpu", "New GPU host", False))
    with concurrent.futures.ThreadPoolExecutor(len(parts)) as pool:
        jobs = [
            pool.submit(Rehearsal(spool, card, system, label).run, main, candidate, old, new, upgrade=upgrade)
            for system, label, upgrade in parts
        ]
        results = [job.result() for job in jobs]
    return max(code for code, _ in results), [note for _, notes in results for note in notes]


# The rows of a table that are not the log's, in their order.
TOP = (
    ("Stop, before the start", "stop_s"),
    ("**`create` to `ready`**", "ready_s"),
    ("`ready` to the first ssh", "answer_s"),
    ("Clone of agentspace", "clone_s"),
    ("First `cargo build --workspace`", "build_s"),
    ("`cargo fetch --locked`", "fetch_s"),
    ("**`create` to the first work done**", "work_s"),
)


def cells(row: Row) -> dict[str, Any]:
    """A host's seconds by the words of their line, in order. A step that comes again in one log is told again."""
    found = {words: row[key] for words, key in TOP if row.get(key) is not None}
    seen: dict[str, int] = {}
    steps: list[dict[str, Any]] = row.get("steps") or []
    for step in steps:
        key = f"{step['step']} {step['outcome']}"
        seen[key] = n = seen.get(key, 0) + 1
        found[f"`{key}`" + (f" ({n})" if n > 1 else "")] = step["s"]
    return found


def table(rows: list[Row]) -> str:
    """The hosts side by side, a line a step."""
    heads = [f"{r['name']} ({r['commit'][:8]}, {r['size']}{', ' + r['act'] if r.get('act') else ''})" for r in rows]
    columns = [cells(r) for r in rows]
    order: list[str] = []
    for column in columns:
        place = 0
        for key in column:
            if key in order:
                place = order.index(key) + 1
            else:
                order.insert(place, key)
                place += 1
    lines = [["Seconds", *heads]] + [[key] + [f"{c[key]:g}" if key in c else "" for c in columns] for key in order]
    text = ["| " + " | ".join(line) + " |" for line in lines]
    text.insert(1, "|" + "---|" * len(lines[0]))
    text += [
        f"{r['name']}: The laptop built a commit's programs meanwhile, so its times MAY be longer"
        for r in rows
        if r.get("build_beside")
    ]
    text += [
        f"{r['name']}: No `cargo` on this host, so its first work is the clone alone."
        for r in rows
        if r.get("no_cargo")
    ]
    text += [f"{r['name']}: FAILED. {r['error']}" for r in rows if r.get("error")]
    return "\n".join(text)


def slower(rows: list[Row]) -> list[str]:
    """A line of one host that took at least 10 seconds and a fifth more than the same line of the host it was made beside."""
    said: list[str] = []
    for one in rows:
        for other in rows:
            if one is other or one["name"][:-1] != other["name"][:-1] or one.get("run") != other.get("run"):
                continue
            a, b = cells(one), cells(other)
            said += [
                f"Slower: {one['name']}, {k}, {a[k]:g} s against {b[k]:g} s of {other['name']}"
                for k in a
                if k in b and a[k] >= max(b[k] + 10, 1.2 * b[k])
            ]
    return said


def told(spool: pathlib.Path, text: str) -> None:
    """Keeps the answer's document and prints its table."""
    line = next((x for x in text.splitlines() if x.startswith("NEW-HOSTS ")), None)
    if not line:
        print(text.rstrip())
        return
    document: Any = json.loads(line[len("NEW-HOSTS ") :])
    rows: list[Row] = document["rows"]
    if document["act"] == "retire":
        print("\n".join(f"{r['name']}: {'NOT RETIRED. ' + r['error'] if r.get('error') else 'Retired'}" for r in rows))
        return
    if document["act"] == "sync":
        for r in rows:
            if "error" in r:
                print(f"{r['name']}: FAILED. {r['error']}")
            else:
                print(f"{r['name']}: Synced. " + (", ".join(r["warnings"]) or "No warnings"))
        return
    stamp, kept = time.strftime("%Y%m%dT%H%M%S"), {"act": document["act"], "run": uuid.uuid4().hex[:8]}
    for r in rows:
        spool_of.put_json(spool / "times" / f"{r['name']}.{document['act']}.{stamp}.json", r | kept, indent=1)
    print("\n".join([table(rows), *slower(rows)]))


def alarms(spool: pathlib.Path) -> None:
    """What the relay said unasked in the last hour, most of all of a host that it could not retire."""
    for path in sorted((spool / "out").glob("alarm-*.txt")):
        if time.time() - path.stat().st_mtime > 3600:
            path.unlink(missing_ok=True)
            path.with_suffix(".json").unlink(missing_ok=True)
        else:
            print(f"ALARM: {path.read_text('utf-8', 'replace').strip()}", file=sys.stderr)


def ec2(a: argparse.Namespace) -> int:
    if a.command == "feed":
        return spool_of.feed(spool_of.open_spool(a.spool))
    spool = spool_of.open_spool(a.spool)
    (spool / "times").mkdir(exist_ok=True)
    alarms(spool)
    job: dict[str, Any] = {"act": a.command}
    timeout = 3 * 3600
    if a.command == "times":
        files = [
            p
            for name in a.hosts
            for p in sorted((spool / "times").glob(f"{name}.*.json"), key=lambda p: p.name.rsplit(".", 2)[1])
        ]
        if not files:
            raise Refused("No timing of these hosts is in the spool")
        rows: list[Row] = [json.loads(p.read_text()) for p in files]
        print("\n".join([table(rows), *slower(rows)]))
        return 0
    if a.command == "make":
        commits = [spool_of.commit(a.repo, a.commit)] + ([spool_of.commit(a.repo, a.against)] if a.against else [])
        job |= {
            "card": a.card,
            "systems": a.system.split(","),
            "commits": commits * a.times,
            "size": a.size,
            "bare": a.bare,
            "first_work": a.first_work,
            "disks": a.disk,
        }
    elif a.command == "script":
        job |= {"name": a.host, "script": base64.b64encode(sys.stdin.buffer.read()).decode(), "timeout": a.timeout}
        timeout = a.timeout
    elif a.command == "build":
        job |= {"commit": spool_of.commit(a.repo, a.commit)}
    elif a.command != "status":
        job |= {"hosts": a.hosts}
        if a.command == "size":
            job["size"] = a.size
        if a.command in ("update", "sync"):
            job["commit"] = spool_of.commit(a.repo, a.commit)
    if a.command in ("make", "size") and a.fast_scratch:
        job["act"] = "scratch-" + a.command
    code, text = ask(spool, job, timeout)
    if a.command == "script":
        sys.stdout.write(text)
        return 3 if code in (None, -1) else 2 if code == -2 else code if code >= 0 else 1
    told(spool, text)
    return 3 if code is None else 2 if code in (2, -2) else min(abs(code), 1)


# ---- The command line -------------------------------------------------------------------------------------------------


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--spool", default="~/.new-hosts", metavar="DIR", help="on the EC2 host: where jobs and times lie")
    ap.add_argument(
        "--repo", default=str(HERE.parents[1]), metavar="DIR", help="on the EC2 host: the checkout with the commits"
    )
    commands = ap.add_subparsers(dest="command", required=True)

    def command(name: str, words: str, hosts: bool = False) -> argparse.ArgumentParser:
        c = commands.add_parser(name, help=words, description=words)
        c.add_argument(
            "--spool", default=argparse.SUPPRESS, help=argparse.SUPPRESS
        )  # It MAY come after the command too.
        if hosts:
            c.add_argument("hosts", nargs="+", metavar="HOST")
        return c

    c = command("relay", "On the laptop: takes jobs until Ctrl+C")
    c.add_argument("--from", dest="source", required=True, metavar="SSH-NAME", help="agentspace's EC2 host")
    c.add_argument("--ec2-script", default="/data/d/agentspace/scripts/live/new-host-times.py", metavar="PATH")
    c.add_argument("--feed-command", metavar="TEXT", help="what is run there (default python3 -I <ec2-script> feed)")
    c.add_argument("--most", type=int, default=16, help="hosts at a time (default 16)")
    c.add_argument("--most-gpu", type=int, default=2, help="of them with a GPU (default 2)")
    c.add_argument(
        "--first", type=int, choices=range(1, 100), default=1, metavar="1-99", help="the lowest number of a host"
    )
    w = command("here", "On the laptop: looks at the hosts, or retires them, with no relay")
    w.add_argument("what", choices=("status", "retire"))
    w.add_argument("hosts", nargs="*", metavar="HOST")
    w.add_argument("--all", action="store_true")
    for x in (c, w):
        x.add_argument("--work", default=str(real_home() / "as-new-hosts"), metavar="DIR", help="this program's folder")
    c = command("make", "Makes hosts and times them; every host of one command starts at the same moment")
    c.add_argument("--card", required=True, help="the card they are for, four digits")
    c.add_argument("--system", required=True, help="arm, amd, win or gpu, or some with commas")
    c.add_argument("--commit", required=True, help="a pushed commit, whose programs make host a")
    c.add_argument("--against", help="another, or the same, whose programs make host b")
    c.add_argument("--times", type=int, choices=range(1, 7), default=1, help="so many of each at once")
    c.add_argument("--size", choices=SIZES)
    c.add_argument(
        "--disk",
        action="append",
        default=[],
        metavar="NAME:GIB",
        help="a data disk, such as size-change-proof:32 on Linux and D:32 on Windows. Each start asks for it again, "
        "and the retire deletes it",
    )
    c.add_argument(
        "--bare", action="store_true", help="Windows: the first boot alone, with nothing of agentspace on it"
    )
    c.add_argument("--first-work", action="store_true", help="after ready: a clone of agentspace and its first build")
    c.add_argument(NVME, dest="fast_scratch", action="store_true", help="Ask for the machine's own scratch disk")
    c = command("size", "Stops hosts, changes their size and times the start", hosts=True)
    c.add_argument("--size", choices=SIZES, required=True)
    c.add_argument(
        NVME, dest="fast_scratch", action="store_true", help="Ask for scratch again, or add it to this lease"
    )
    command("restart", "Stops hosts and times the start", hosts=True)
    command("update", "Stops hosts and times their start with another commit's programs", hosts=True).add_argument(
        "--commit", required=True
    )
    command(
        "sync", "Syncs running hosts with another commit's programs, leaving them running", hosts=True
    ).add_argument("--commit", required=True)
    command("first-work", "Times a clone of agentspace on hosts and its first build (Windows: its fetch)", hosts=True)
    command("retire", "Destroys hosts with their disks", hosts=True)
    command("times", "Prints the kept timings of hosts, side by side", hosts=True)
    command("status", "One line a host")
    c = command(
        "build", "Has the laptop build a pushed commit's programs now, so that a later make need not wait for them"
    )
    c.add_argument("--commit", required=True)
    command("feed", "What the relay runs on the EC2 host")
    c = command("script", "Runs standard input on a host: bash on Linux, PowerShell on Windows, 5.1 on a bare one")
    c.add_argument("host", metavar="HOST")
    c.add_argument("--timeout", type=float, default=600)
    a = ap.parse_args()
    try:
        return relay(a) if a.command == "relay" else here(a) if a.command == "here" else ec2(a)
    except Refused as e:
        print(f"Refused: {e}.", file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        say(
            "Ended by Ctrl+C. Hosts that were made are still there: `here status` names them, "
            "and `here retire --all` ends them"
        )
        return 0 if a.command == "relay" else 1
    finally:
        for process in list(fleet.running):
            if process.poll() is None:
                process.terminate()


if __name__ == "__main__":
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # A real one has it
    sys.exit(main())
