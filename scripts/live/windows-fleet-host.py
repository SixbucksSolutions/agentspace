# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""On a Windows test host, runs the tests as its plain local user (#0629, D238). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing. Standard library alone, since a host has nothing else.

    python -I C:\t\windows-fleet-host.py [--root C:\t] serve | say <tag> | log <name>
    python -I C:\t\windows-fleet-host.py tree --name <tree> --sha <40 digits> [--patch <file>]
    python3 -I windows-fleet-host.py crates --tree <dir> --target <dir> --out <file.json> [--most 10] [-p <crate>].. [--test <part>]

- serve is the test user's resident program, started by its scheduled task. It takes the queue's entries, `q\<name>.json`,
  strictly in name order, each with its number of slots: the first that does not fit waits, and nothing passes it. Each
  piece's log is `out\<name>.log` and its result `out\<name>.json`, which is written whole or not at all.
- It ends a piece at the piece's limit, with everything the piece started, through a handle it holds and never by a number.
  An entry that it finds in `run\` when it starts had no end: "host stopped". A piece whose result is there never runs again.
- One serve works in a root. A newer one takes the root over: the older sees that, ends its pieces and leaves.
- While it has work it stamps the host's proof of life every 5 minutes, and MUST NOT when it has none.
- tree fetches the archive of one pushed commit from GitHub, unpacks it, applies a patch and builds the programs.
- Before that it clears old build folders, `target-<tree>`, the oldest first, for as long as C: has less than 60 GB free. It
  MUST NOT clear one that an entry of the queue names, or that was used in the last hour, and it says each that it cleared.
- A compiler's warning stops a build (D250 K4), but not of a tree made with --patch: a plant is judged by its tests.
- crates builds every test program of a tree and runs each once, several at a time, with what `cargo test` gives it. It
  runs no documentation tests, of which agentspace has none. It is also run by itself on agentspace's EC2 host.
- say prints one line, `FLEET-JSON {..}`: the results of one tag, and how many of its pieces wait and run. log prints a log.
- It reads no credential, prints no environment value and writes nowhere but its root, the target folder and --out.

Exit 0: clean. 1: a build or a test failed. 2: refused, or nothing to run. serve ends with 0 when a newer one took over.
"""

import argparse
import base64
import collections
import concurrent.futures
import ctypes
import hashlib
import json
import os
import pathlib
import re
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import time
import uuid
import zipfile
from collections.abc import Sequence
from typing import IO, Any, TypedDict, TypeGuard, cast

WINDOWS = os.name == "nt"
EXE = ".exe" if WINDOWS else ""
NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,150}")
SUMMARY = re.compile(r"(\d+) passed, (\d+) failed, (\d+) skipped\s*")
RUST_RESULT = re.compile(r"test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored")
COLORS = re.compile(r"\x1b\[[0-9;]*m")
WANTED = ("FAIL ", "SKIPPED ", "Not run: ")
PROGRAMS = {
    "AGENTSPACE_CMD": "agentspace",
    "AGENTSPACE_OPERATOR_CMD": "agentspace-operator",
    "AGENTSPACE_SSH_PROXY_CMD": "agentspace-ssh-proxy",
    "AGENTSPACE_KEEPER_CMD": "agentspace-keeper",
}
STAMP_SECONDS = 300
NO_PATCH = hashlib.sha256(b"").hexdigest()
PROGRAM_LIMIT = 1800  # One test program that has not ended by then is ended and named, so the others still count.
ROOM = 60  # GB that C: is to have free before a tree is built. The architect's figure (#0672).
LEAST_ROOM = 8
KEPT_SECONDS = 3600  # A run waits for its slowest host before it queues its pieces, half an hour at most.
MOST_LINES = 200
MOST_SAID = 2_000_000  # The relay cuts a longer text in the middle, and a cut line is no JSON.


class Refused(Exception):
    """Something that is not run, with the words for it."""


class Piece(TypedDict):
    """A piece that runs."""

    entry: dict[str, Any]
    process: subprocess.Popen[bytes]
    job: int | None
    since: float
    slots: int


class Program(TypedDict):
    """A test program that was built."""

    name: str
    path: str
    folder: pathlib.Path
    env: dict[str, str]


def is_object(value: object) -> TypeGuard[dict[str, Any]]:
    """A JSON object, whose names are all text."""
    return isinstance(value, dict)


def put(path: pathlib.Path, data: bytes) -> None:
    """Writes a file whole or not at all, also when the power goes. On Windows a reader can hold the old one for a moment."""
    part = path.with_name(path.name + ".part")
    with open(part, "wb") as f:
        f.write(data)
        f.flush()
        os.fsync(f.fileno())
    move(part, path)


def move(source: pathlib.Path, target: pathlib.Path) -> None:
    for left in range(50, -1, -1):
        try:
            os.replace(source, target)
            return
        except PermissionError:
            if not left:
                raise
            time.sleep(0.1)


def put_json(path: pathlib.Path, value: object) -> None:
    put(path, json.dumps(value).encode())


def cut(line: str) -> str:
    return line if len(line) <= 600 else line[:597] + "..."


# ---- A process with everything it starts ------------------------------------------------------------------------------


def kernel() -> ctypes.CDLL:
    if sys.platform != "win32":
        raise OSError("Windows alone has this")
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateJobObjectW.restype = ctypes.c_void_p
    k.CreateJobObjectW.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    k.SetInformationJobObject.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32]
    k.AssignProcessToJobObject.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    k.TerminateJobObject.argtypes = [ctypes.c_void_p, ctypes.c_uint32]
    k.CloseHandle.argtypes = [ctypes.c_void_p]
    return k


def start(
    command: list[str],
    cwd: pathlib.Path,
    env: dict[str, str],
    out: IO[bytes],
    err: int | IO[bytes] = subprocess.STDOUT,
    group: bool = True,
) -> tuple[subprocess.Popen[bytes], int | None]:
    """The process and, on Windows, a job object that holds it and what it starts, and ends them when it is closed. The
    process is made suspended and goes on once it is in the job, so nothing it starts is outside. A program that asks to
    break away MAY, as agentspace's own do: a job that forbids it would change what the tests see."""
    # Popen's options, which differ by system. No window; suspended.
    more: dict[str, Any] = {"creationflags": 0x08000000 | 0x4} if WINDOWS else {"start_new_session": group}
    process = cast(
        "subprocess.Popen[bytes]",  # With `**more`, pyright cannot tell that it is opened for bytes.
        subprocess.Popen(command, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=err, **more),
    )
    if sys.platform != "win32":
        return process, None
    job = None
    try:
        k = kernel()
        job = k.CreateJobObjectW(None, None)
        limits = (ctypes.c_ubyte * 144)()  # JOBOBJECT_EXTENDED_LIMIT_INFORMATION; its LimitFlags are at byte 16.
        struct.pack_into("<I", limits, 16, 0x2000 | 0x800)  # Ended when the job is closed; breaking away is allowed.
        handle = ctypes.c_void_p(int(process._handle))  # noqa: SLF001  # Popen gives no other  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType, reportUnknownArgumentType]  # The same
        if not (job and k.SetInformationJobObject(job, 9, limits, 144) and k.AssignProcessToJobObject(job, handle)):
            raise OSError(f"Windows gave no job object, error {ctypes.get_last_error()}")
        resume = ctypes.WinDLL("ntdll").NtResumeProcess
        resume.argtypes = [ctypes.c_void_p]
        if resume(handle) != 0:
            raise OSError("Windows did not let the process go on")
    except BaseException:
        process.kill()
        process.wait()
        if job:
            kernel().CloseHandle(job)
        raise
    return process, job


def end(process: subprocess.Popen[bytes], job: int | None, group: bool = True) -> None:
    """Ends a process that has not ended, with its tree. On Linux its group has its number, which is its own for as long as
    this program has not read its end, and poll() has just said that it has not."""
    if sys.platform == "win32":
        kernel().TerminateJobObject(job, 1)
    elif process.poll() is None:
        if group:
            os.killpg(process.pid, signal.SIGKILL)
        else:
            process.kill()
    process.wait()


def close(job: int | None) -> None:
    if job:
        kernel().CloseHandle(job)


# ---- serve ------------------------------------------------------------------------------------------------------------


def encrypts() -> bool:
    """Whether Windows encrypts for this user, which the credential tests need. It never does for a user with no password."""
    if sys.platform != "win32":
        return False

    class Blob(ctypes.Structure):
        _fields_ = [("size", ctypes.c_uint32), ("data", ctypes.c_void_p)]

    text = ctypes.create_string_buffer(b"made up")
    given, got = Blob(7, ctypes.cast(text, ctypes.c_void_p)), Blob()
    done = ctypes.windll.crypt32.CryptProtectData(ctypes.byref(given), None, None, None, None, 1, ctypes.byref(got))
    return bool(done)


def claim(root: pathlib.Path) -> tuple[str, IO[bytes]]:
    """Takes the root: names itself in runner.id, which makes an older serve leave, then waits for that one's lock."""
    me = uuid.uuid4().hex
    put(root / "runner.id", me.encode())
    lock = locked(root / "runner.lock", 60)
    if not lock:
        raise Refused("Another serve holds this root and did not leave in 60 seconds")
    return me, lock


def locked(path: pathlib.Path, seconds: float) -> IO[bytes] | None:
    """The open file, which nobody else holds until it is closed or this program ends. None when it was not free in time."""
    lock = open(path, "a+b")
    until = time.monotonic() + seconds
    while True:
        try:
            if sys.platform == "win32":
                import msvcrt

                lock.seek(0)
                msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl

                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return lock
        except OSError:
            if time.monotonic() > until:
                lock.close()
                return None
            time.sleep(0.2)


def owns(root: pathlib.Path, me: str) -> bool:
    try:
        return (root / "runner.id").read_bytes() == me.encode()
    except FileNotFoundError:
        return False
    except OSError:
        return True  # Somebody writes it at this moment; the next look says.


def stamp(root: pathlib.Path) -> None:
    alive = pathlib.Path(r"C:\ProgramData\agentspace\alive") if WINDOWS else root / "alive"
    try:
        alive.touch()
    except OSError as e:
        print(f"The proof of life could not be stamped: {type(e).__name__}", flush=True)


def cargo_env(root: pathlib.Path) -> dict[str, str]:
    env = dict(os.environ)
    if (root / "cargo").is_dir():
        env.update(
            CARGO_HOME=str(root / "cargo"),
            RUSTUP_HOME=str(root / "rustup"),
            PATH=str(root / "cargo" / "bin") + os.pathsep + env.get("PATH", ""),
        )
    env.setdefault("CARGO_PROFILE_DEV_DEBUG", "0")
    env.setdefault("CARGO_PROFILE_TEST_DEBUG", "0")
    return env


def the_tree(root: pathlib.Path, entry: dict[str, Any]) -> pathlib.Path:
    name = str(entry.get("tree", ""))
    if not NAME.fullmatch(name):
        raise Refused("The entry names no tree")
    tree = root / "src" / name
    if not tree.is_dir():
        raise Refused(f"No tree {name} is on this host")
    return tree


def warnings_allowed(patch_hash: str) -> dict[str, str]:
    """For a build of a tree. A plant often leaves a warning, such as a constant that nothing reads any more, and MUST
    still be built, since a build that stops says nothing of its tests. A tree with no patch gets nothing."""
    return {} if patch_hash == NO_PATCH else {"CARGO_BUILD_WARNINGS": "allow"}


def patch_of(tree_folder: pathlib.Path) -> str:
    """The hash of the patch that `tree` made this folder with. A folder that it did not make has none."""
    try:
        return json.loads((tree_folder.parent / f"{tree_folder.name}.json").read_text("utf-8"))["patch"]
    except FileNotFoundError:
        return NO_PATCH


def pwsh() -> str:
    found = shutil.which("pwsh")
    if not found:
        raise Refused("PowerShell 7 is not on this host's PATH")
    return found


def shell_folder(root: pathlib.Path, version: str, digest: str, run: str) -> pathlib.Path:
    if not (
        re.fullmatch(r"7[.][0-9]+[.][0-9]+", version)
        and re.fullmatch(r"[0-9a-f]{64}", digest)
        and re.fullmatch(r"[0-9a-f]{32}", run)
    ):
        raise Refused("The PowerShell release, zip digest or run name is invalid")
    return root / f"pwsh-{run}"


def prepare_shell(root: pathlib.Path, version: str, digest: str, run: str) -> None:
    """Only the plain test user runs this. A separate folder per run keeps other pieces on their own version."""
    folder = shell_folder(root, version, digest, run)
    folder.mkdir()
    url = f"https://github.com/PowerShell/PowerShell/releases/download/v{version}/PowerShell-{version}-win-x64.zip"
    with tempfile.TemporaryDirectory(dir=root) as temp:
        archive = pathlib.Path(temp) / "release.zip"
        fetch = f"$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; Invoke-WebRequest '{url}' -OutFile $env:FLEET_ZIP -MaximumRetryCount 3 -RetryIntervalSec 5"
        subprocess.run(
            [pwsh(), "-NoProfile", "-NonInteractive", "-Command", fetch],
            env=dict(os.environ, FLEET_ZIP=str(archive)),
            stdin=subprocess.DEVNULL,
            check=True,
        )
        with archive.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
                raise Refused("The PowerShell zip has the wrong SHA-256")
            stream.seek(0)
            with zipfile.ZipFile(stream) as release:
                release.extractall(folder)
    reply = subprocess.run(
        [str(folder / "pwsh.exe"), "-Version"], capture_output=True, stdin=subprocess.DEVNULL, check=True
    )
    if reply.stdout.strip() != f"PowerShell {version}".encode():
        raise Refused("The PowerShell zip runs a different version")
    put_json(folder / "verified.json", [version, digest, run])


def piece_command(
    root: pathlib.Path, name: str, entry: dict[str, Any]
) -> tuple[list[str], pathlib.Path, dict[str, str]]:
    """What an entry runs: the command, its folder and its environment."""
    kind, myself = entry.get("kind"), [sys.executable, "-I", str(pathlib.Path(__file__).resolve()), "--root", str(root)]
    env = cargo_env(root) if kind != "file" else dict(os.environ)
    private = None
    if kind in ("file", "crates") and "pwsh_pin" in entry:
        version, digest, run = entry["pwsh_pin"]
        private = shell_folder(root, version, digest, run)
        if entry["run"] != run or json.loads((private / "verified.json").read_bytes()) != entry["pwsh_pin"]:
            raise Refused("This run has no verified PowerShell")
        env["PATH"] = str(private) + os.pathsep + env.get("PATH", "")
        entry["verified"] = version
    if kind == "file":
        tree = the_tree(root, entry)
        for variable, program in PROGRAMS.items():
            path = tree / "target" / "dist" / (program + EXE)
            if not path.is_file():
                raise Refused(f"The tree has no {program}, so nothing was run")
            env[variable] = str(path)
        file = tree / str(entry["file"])
        if ".." in file.parts or not file.is_file():
            raise Refused("The tree has no such file")
        return (
            [
                str(private / "pwsh.exe") if private else pwsh(),
                "-NoProfile",
                "-NonInteractive",
                "-File",
                str(file),
                *map(str, entry.get("args") or []),
            ],
            tree,
            env,
        )
    if kind == "crates":
        tree = the_tree(root, entry)
        command = myself + [
            "crates",
            "--tree",
            str(tree),
            "--target",
            str(build_target(root, tree.name)),
            "--out",
            str(root / "out" / f"{name}.programs"),
            "--most",
            str(int(entry.get("most") or 10)),
        ]
        if "shard" in entry:
            command += ["--split", str(root / "run" / f"{name}.json")]
        packages: list[Any] = entry.get("packages") or []
        for package in packages:
            command += ["-p", str(package)]
        return command + (["--test", str(entry["test"])] if entry.get("test") else []), root, env
    if kind == "tree":
        command = myself + ["tree", "--name", str(entry["tree"]), "--sha", str(entry["sha"])]
        if "pwsh_pin" in entry:
            command += ["--powershell", *entry["pwsh_pin"]]
        if entry.get("patch"):
            patch = root / "run" / f"{name}.patch"
            patch.write_bytes(base64.b64decode(entry["patch"], validate=True))
            command += ["--patch", str(patch)]
        return command, root, cargo_env(root)
    if kind == "script":
        script = root / "run" / f"{name}.ps1"
        script.write_bytes(b"\xef\xbb\xbf" + base64.b64decode(entry["script"], validate=True))
        folder = the_tree(root, entry) if entry.get("tree") else root
        return (
            [pwsh(), "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", str(script)],
            folder,
            cargo_env(root),
        )
    raise Refused("The entry's kind is not one this program knows")


def result_of(
    root: pathlib.Path,
    name: str,
    entry: dict[str, Any],
    code: int | None,
    ended: str,
    seconds: float,
    refusal: str | None = None,
) -> dict[str, Any]:
    """A piece's result, from what it left. A piece that was cut off never has a summary."""
    result: dict[str, Any] = {  # A JSON document that is written
        "name": name,
        "kind": entry.get("kind"),
        "exit": code,
        "ended": ended,
        "seconds": round(seconds, 1),
        "passed": 0,
        "failed": 0,
        "skipped": 0,
        "summary": False,
        "lines": [],
    }
    if entry.get("verified") and not refusal:
        result["pwsh_version"] = entry["verified"]
    if entry.get("run"):
        result["run"] = entry["run"]  # The run that asked for it, so that no other run of the same tag counts it.
    try:
        text = (root / "out" / f"{name}.log").read_text("utf-8", "replace").splitlines()
    except OSError:
        text = []
    text = [COLORS.sub("", x) for x in text]
    lines: list[str] = [x for x in text if x.startswith(WANTED)] if entry.get("kind") in ("file", "script") else []
    found = [m for m in map(SUMMARY.fullmatch, text) if m]
    if entry.get("kind") == "file" and found:
        result.update(zip(("passed", "failed", "skipped"), map(int, found[-1].groups()), strict=True), summary=True)
    if entry.get("kind") == "crates":
        try:
            said = json.loads((root / "out" / f"{name}.programs").read_text("utf-8"))
            result.update({k: said[k] for k in ("passed", "failed", "ignored", "summary", "programs")})
            if "shard" in entry:
                result["inventory"] = said["inventory"]
            lines = said["lines"]
        except OSError, ValueError, KeyError:
            result["programs"] = []
    if entry.get("kind") == "tree":
        result["build_disk"] = next((x.removeprefix("Build disk: ") for x in text if x.startswith("Build disk: ")), "")
        result["cleared"] = [x for x in text if x.startswith("Cleared ")]
    if entry.get("kind") == "tree" and code == 0:
        try:
            result["hashes"] = json.loads((root / "src" / f"{entry['tree']}.json").read_text("utf-8"))["hashes"]
        except OSError, ValueError, KeyError:
            result["hashes"] = {}
    if refusal:
        lines = [refusal, *lines]
    elif ended == "limit":
        lines = [f"Ended at its limit of {entry.get('limit')} seconds", *lines]
    elif ended == "itself" and code != 0 and not any(x.startswith(("FAIL", "SKIPPED")) for x in lines):
        lines = [
            *lines,
            *[x for x in text if x.strip()][-10:],
        ]  # It says nothing of its own, so its last words are given.
    if ended != "itself":
        result["summary"] = False
    if len(lines) > MOST_LINES:
        lines = lines[:MOST_LINES] + [f"And {len(lines) - MOST_LINES} more lines, in the log"]
    result["lines"] = [cut(x) for x in lines]
    return result


def record(root: pathlib.Path, name: str, result: dict[str, Any]) -> None:
    put_json(root / "out" / f"{name}.json", result)
    for end_of_name in (".json", ".ps1", ".patch"):
        (root / "run" / f"{name}{end_of_name}").unlink(missing_ok=True)


def read_entry(path: pathlib.Path) -> dict[str, Any]:
    try:
        entry: Any = json.loads(path.read_text("utf-8"))
        return entry if is_object(entry) else {}
    except ValueError:
        return {}  # Cut off by a power cut, or not an entry. It is refused by name and holds nothing up.


def whole_number(value: Any, otherwise: int) -> int:
    try:
        return max(1, int(value))
    except TypeError, ValueError:
        return otherwise


def begin(root: pathlib.Path, name: str, entry: dict[str, Any], slots: int) -> Piece | None:
    r"""Starts one piece that is in run\ already. None when it was refused, with its result written."""
    try:
        if not NAME.fullmatch(name):
            raise Refused("The entry's name is not one this program takes")
        command, folder, env = piece_command(root, name, entry)
        with open(root / "out" / f"{name}.log", "wb") as log:
            process, job = start(command, folder, env, log)
    except (Refused, OSError, ValueError, KeyError, TypeError) as e:
        text = str(e) if isinstance(e, Refused) else f"It could not be started: {type(e).__name__}: {e}"
        record(root, name, result_of(root, name, entry, 2, "itself", 0, text))
        return None
    return {"entry": entry, "process": process, "job": job, "since": time.monotonic(), "slots": slots}


def serve(root: pathlib.Path) -> int:
    if sys.platform == "win32":
        ctypes.windll.kernel32.SetErrorMode(0x8001)  # No window that waits for a click when a test program breaks.
    for folder in ("q", "run", "out", "src", "bin"):
        (root / folder).mkdir(parents=True, exist_ok=True)
    me, lock = claim(root)
    admin = bool(ctypes.windll.shell32.IsUserAnAdmin()) if sys.platform == "win32" else os.geteuid() == 0
    program = hashlib.sha256(pathlib.Path(__file__).read_bytes()).hexdigest()
    user = os.environ.get("USERNAME") or os.environ.get("USER") or "unknown"
    started = time.strftime("%Y-%m-%dT%H:%M:%S%z")
    put(
        root / "out" / "runner.txt",
        f"user={user} admin={admin} encrypts={encrypts()} started={started}\nprogram={program}\n".encode(),
    )
    for path in sorted((root / "run").glob("*.json")):
        if (root / "out" / path.name).exists():
            path.unlink()
        else:
            record(root, path.stem, result_of(root, path.stem, read_entry(path), None, "host stopped", 0))
    live: dict[str, Piece] = {}
    stamped = 0.0
    while owns(root, me):
        for name, piece in list(live.items()):
            seconds, code = time.monotonic() - piece["since"], piece["process"].poll()
            ended = "itself"
            if code is None:
                if seconds < whole_number(piece["entry"].get("limit"), 1200):
                    continue
                end(piece["process"], piece["job"])
                code, ended = piece["process"].returncode, "limit"
            close(piece["job"])
            del live[name]
            record(root, name, result_of(root, name, piece["entry"], code, ended, seconds))
        take(root, live)
        if not live:
            stamped = 0.0
        elif not stamped or time.monotonic() - stamped > STAMP_SECONDS:
            stamped = time.monotonic()
            stamp(root)
        time.sleep(0.2)
    for piece in live.values():  # A newer serve has the root. What ran here has no result, and that one says so.
        end(piece["process"], piece["job"])
        close(piece["job"])
    lock.close()
    return 0


def take(root: pathlib.Path, live: dict[str, Piece]) -> None:
    """Starts what fits, in name order. The first that does not fit stops the look."""
    try:
        most = whole_number((root / "most.txt").read_text("utf-8").strip(), 8)
    except OSError, ValueError:
        most = 8
    used = sum(piece["slots"] for piece in live.values())
    for path in sorted((root / "q").glob("*.json"), key=lambda p: p.stem):
        try:
            if (root / "out" / path.name).exists():
                path.unlink()  # Its result is there. Evidence is never overwritten.
                continue
            entry = read_entry(path)
            slots = min(whole_number(entry.get("slots"), 1), most)
            if live and used + slots > most:
                return
            move(path, root / "run" / path.name)
        except OSError:
            return  # Whoever writes it still holds it; the next look takes it.
        piece = begin(root, path.stem, entry, slots)
        if piece:
            used += slots
            live[path.stem] = piece


# ---- tree -------------------------------------------------------------------------------------------------------------


def build_target(root: pathlib.Path, name: str) -> pathlib.Path:
    """Only Cargo output goes on the test host's ephemeral volume. The queue and evidence stay on C:."""
    if sys.platform == "win32" and pathlib.Path("S:/").is_dir():
        label = ctypes.create_unicode_buffer(256)
        if not ctypes.windll.kernel32.GetVolumeInformationW("S:\\", label, len(label), None, None, None, None, 0):
            raise Refused("The label of S: could not be checked")
        if label.value != "fast-scratch":
            raise Refused("S: is not the test host's fast scratch disk")
        return pathlib.Path("S:/t") / f"target-{name}"
    return root / f"target-{name}"


def make_room(root: pathlib.Path, name: str) -> None:
    """Clears old build folders until C: has room for the tree of that name. The tree itself stays, and builds again."""

    def free() -> float:
        return shutil.disk_usage(root).free / 2**30

    for left in root.glob("clearing-*"):
        shutil.rmtree(left, ignore_errors=True)  # Of a run that did not end.
    used = {name}
    for folder in ("q", "run"):  # In the order in which an entry moves, so that none is missed.
        for path in (root / folder).glob("*.json"):
            try:
                used.add(str(read_entry(path).get("tree")))
            except OSError:
                continue  # It went on to the next folder, or it ended.
    for folder in sorted(root.glob("target-*"), key=lambda p: p.stat().st_mtime):
        before = free()
        if before >= ROOM:
            return
        if folder.name.removeprefix("target-") in used or time.time() - folder.stat().st_mtime < KEPT_SECONDS:
            continue
        aside = root / folder.name.replace("target-", "clearing-", 1)
        try:
            folder.rename(aside)  # Windows refuses it while a program has a file open there.
            shutil.rmtree(aside)
        except OSError as e:
            print(f"{folder.name} could not be cleared: {type(e).__name__}")
            continue
        print(f"Cleared {folder.name}, {free() - before:.0f} GB. C: has {free():.0f} GB free")
    if free() < LEAST_ROOM:
        raise Refused(f"C: has only {free():.0f} GB free, and no old build is left to clear")


def touched(folder: pathlib.Path) -> None:
    """Notes that a build folder is in use now."""
    folder.mkdir(parents=True, exist_ok=True)
    os.utime(folder)


def hashes_of(dist: pathlib.Path) -> dict[str, str]:
    files = sorted(p for p in dist.iterdir() if p.is_file())
    programs = [p for p in files if p.suffix == ".exe"] or files
    return {p.name: hashlib.sha256(p.read_bytes()).hexdigest().upper() for p in programs}


def unpack(archive: pathlib.Path, sha: str, into: pathlib.Path) -> None:
    """GitHub's archive has one folder, agentspace-<sha>. Its files go straight into the tree."""
    top = f"agentspace-{sha}/"
    with zipfile.ZipFile(archive) as z:
        for info in z.infolist():
            name = info.filename.removeprefix(top)
            if (
                (name == info.filename and info.filename != top)
                or "\\" in name
                or ".." in name.split("/")
                or name.startswith("/")
            ):
                raise Refused("The archive is not the one that GitHub makes of this commit")
            if name and not name.endswith("/"):
                target = into / name
                target.parent.mkdir(parents=True, exist_ok=True)
                with z.open(info) as source, open(target, "wb") as f:
                    shutil.copyfileobj(source, f)


def tree(root: pathlib.Path, a: argparse.Namespace) -> int:
    if not NAME.fullmatch(a.name) or not re.fullmatch(r"[0-9a-f]{40}", a.sha) or not a.name.startswith(a.sha[:8]):
        raise Refused("The tree's name begins with its commit's first 8 digits, and the commit is given whole")
    (root / "src").mkdir(parents=True, exist_ok=True)
    lock = locked(
        root / "src" / f"{a.name}.lock", 1500
    )  # Two runs MAY ask for one commit at once. The second finds it built.
    if not lock:
        raise Refused("Another piece builds that tree and did not end")
    target = build_target(root, a.name)
    print(f"Build disk: {target.drive or 'local'}", flush=True)
    touched(target)
    make_room(root, a.name)
    if a.powershell:
        prepare_shell(root, *a.powershell)
    patch = pathlib.Path(a.patch).read_bytes() if a.patch else b""
    whole, made_of = root / "src" / f"{a.name}.json", {"sha": a.sha, "patch": hashlib.sha256(patch).hexdigest()}
    folder = root / "src" / a.name
    if whole.is_file():
        said: Any = json.loads(whole.read_text("utf-8"))
        if {k: said.get(k) for k in made_of} != made_of:
            raise Refused(f"A tree {a.name} is there, made with another patch of that name. Give this one another name")
        if (folder / "target" / "dist").is_dir() and hashes_of(folder / "target" / "dist") == said["hashes"]:
            print("The tree is there already")
            return show_hashes(said["hashes"])
        whole.unlink()
    if folder.exists():
        shutil.rmtree(folder)  # Left by a run that did not end: with an end it has its .json beside it.
    folder.mkdir(parents=True)
    archive = root / "src" / f"{a.name}.zip"
    url = f"https://github.com/SixbucksSolutions/agentspace/archive/{a.sha}.zip"
    # By PowerShell, since Windows fetches a missing root certificate for it and not for Python.
    fetch = f"$ProgressPreference='SilentlyContinue'; Invoke-WebRequest '{url}' -OutFile '{archive}' -MaximumRetryCount 3 -RetryIntervalSec 5"
    subprocess.run(
        [pwsh(), "-NoProfile", "-NonInteractive", "-Command", "$ErrorActionPreference='Stop'; " + fetch],
        stdin=subprocess.DEVNULL,
        check=True,
    )
    unpack(archive, a.sha, folder)
    archive.unlink()
    if a.patch:
        # Git looks for a repository above the tree and would then skip the whole patch without a word.
        env = dict(os.environ, GIT_CEILING_DIRECTORIES=str(folder.parent))
        subprocess.run(
            ["git", "apply", "--ignore-whitespace", "-p1", str(pathlib.Path(a.patch).resolve())],
            cwd=folder,
            env=env,
            check=True,
        )
    subprocess.run(
        [shutil.which("cargo") or "cargo", "xtask", "dist"],
        cwd=folder,
        stdin=subprocess.DEVNULL,
        check=True,
        env=dict(os.environ, CARGO_TARGET_DIR=str(target), **warnings_allowed(made_of["patch"])),
    )
    touched(target)
    hashes = hashes_of(folder / "target" / "dist")
    if not {p + EXE for p in PROGRAMS.values()} <= set(hashes):
        raise Refused("The build ended well and a program is missing")
    put_json(whole, made_of | {"hashes": hashes})
    return show_hashes(hashes)


def show_hashes(hashes: dict[str, str]) -> int:
    for name, digest in hashes.items():
        print(f"{digest} {name}")
    return 0


# ---- crates -----------------------------------------------------------------------------------------------------------


def test_programs(
    tree_folder: pathlib.Path, target: pathlib.Path, packages: list[str], part: str
) -> tuple[list[Program] | None, list[str]]:
    """Builds, and gives a row for each test program: name, path, folder and what cargo adds to its environment."""
    cargo = shutil.which("cargo")
    if not cargo:
        raise Refused("Cargo is not on this machine's PATH")
    which = [x for p in packages for x in ("-p", p)] or ["--workspace"]
    built = subprocess.run(
        [cargo, "test", *which, "--locked", "--no-run", "--message-format=json"],
        cwd=tree_folder,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        check=False,
    )
    said: list[dict[str, Any]] = []  # Cargo's messages, a JSON document each
    for line in built.stdout.decode("utf-8", "replace").splitlines():
        if line.startswith("{"):
            said.append(json.loads(line))
    if built.returncode:
        errors = [
            m["message"]["rendered"] or ""
            for m in said
            if m["reason"] == "compiler-message" and m["message"]["level"] == "error"
        ]
        print("\n".join(errors))
        return None, [
            f"FAILED to build, exit {built.returncode}",
            *[x for x in "\n".join(errors).splitlines() if x.strip()][:14],
        ]

    def ask(*c: str) -> str:
        done = subprocess.run(c, cwd=tree_folder, stdin=subprocess.DEVNULL, capture_output=True, check=True)
        return done.stdout.decode("utf-8")

    known: dict[str, dict[str, Any]] = {
        p["id"]: p
        for p in json.loads(ask(cargo, "metadata", "--no-deps", "--locked", "--format-version", "1"))["packages"]
    }
    sysroot, libraries = ask(shutil.which("rustc") or "rustc", "--print", "sysroot", "--print", "target-libdir").split(
        "\n"
    )[:2]
    sysroot = pathlib.Path(sysroot.strip())
    scripts = {m["package_id"]: m for m in said if m["reason"] == "build-script-executed"}
    search: list[str] = [p.split("=", 1)[-1] for m in scripts.values() for p in m["linked_paths"]]
    search += [
        str(target / "debug"),
        libraries.strip(),
        str(sysroot / ("bin" if WINDOWS else "lib")),
    ]
    binaries: collections.defaultdict[str, dict[str, str]] = collections.defaultdict(dict)
    for m in said:
        if (
            m["reason"] == "compiler-artifact"
            and m["executable"]
            and m["target"]["kind"] == ["bin"]
            and not m["profile"]["test"]
        ):
            binaries[m["package_id"]][f"CARGO_BIN_EXE_{m['target']['name']}"] = m["executable"]
    rows: list[Program] = []
    for m in said:
        if m["reason"] != "compiler-artifact" or not m["executable"] or not m["profile"]["test"]:
            continue
        package, kind = known[m["package_id"]], m["target"]["kind"][0]
        name = f"{package['name']}/{m['target']['name']}" + ("" if kind == "test" else f" ({kind})")
        if part.lower() not in name.lower():
            continue
        env = cargo_gives(package, sysroot, scripts.get(m["package_id"]), search)
        if name == "agentspace-cli/isolation_guard":
            env["AGENTSPACE_CARGO_TEST_PACKAGES"] = ",".join(packages) or "--workspace"
        rows.append(
            {
                "name": name,
                "path": m["executable"],
                "folder": pathlib.Path(package["manifest_path"]).parent,
                "env": env | (binaries[m["package_id"]] if kind == "test" else {}),
            }
        )
    return rows, []


def cargo_gives(
    package: dict[str, Any], sysroot: pathlib.Path, script: dict[str, Any] | None, libraries: Sequence[str]
) -> dict[str, str]:
    """What `cargo test` puts in a test program's environment. Compared by name with a real `cargo test` of 1.101:
    that has four more, and they are rustup's own."""
    core, _, rest = package["version"].partition("-")
    pre = rest.split("+")[0]
    major, minor, patch = core.split("+")[0].split(".")
    texts = {
        k: package.get(k) or ""
        for k in ("description", "homepage", "repository", "license", "license_file", "rust_version", "readme")
    }
    env = {
        "CARGO": str(sysroot / "bin" / ("cargo" + EXE)),
        "CARGO_MANIFEST_DIR": str(pathlib.Path(package["manifest_path"]).parent),
        "CARGO_MANIFEST_PATH": package["manifest_path"],
        "CARGO_PKG_NAME": package["name"],
        "CARGO_PKG_VERSION": package["version"],
        "CARGO_PKG_VERSION_MAJOR": major,
        "CARGO_PKG_VERSION_MINOR": minor,
        "CARGO_PKG_VERSION_PATCH": patch,
        "CARGO_PKG_VERSION_PRE": pre,
        "CARGO_PKG_AUTHORS": ":".join(package.get("authors") or []),
    }
    env.update({f"CARGO_PKG_{k.upper()}": v for k, v in texts.items()})
    if script:
        env.update(dict(script["env"]))
    if sysroot.parent.name == "toolchains":
        env["RUSTUP_TOOLCHAIN"] = (
            sysroot.name
        )  # As rustup's own `cargo` does, so a compiler that a test starts is the same one.
    search = "PATH" if WINDOWS else "LD_LIBRARY_PATH"
    before = [os.environ[search]] if os.environ.get(search) else []
    env[search] = os.pathsep.join([*libraries, *before])
    return env


def run_program(row: Program) -> tuple[dict[str, Any], list[str]]:
    """One test program, once. Its words go to files and not to pipes, which a program that it leaves behind would hold open."""
    since = time.monotonic()
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        process, job = start([row["path"]], row["folder"], dict(os.environ, **row["env"]), out, err, group=False)
        try:
            process.wait(PROGRAM_LIMIT)
            late = False
        except subprocess.TimeoutExpired:
            end(process, job, group=False)
            late = True
        close(job)
        seconds = round(time.monotonic() - since, 1)
        texts: list[str] = []
        for f in (out, err):
            f.seek(0)
            texts.append(f.read().decode("utf-8", "replace"))
    found = [] if late else RUST_RESULT.findall(texts[0])
    passed, failed, ignored = map(int, found[-1]) if found else (0, 0, 0)
    said = {
        "name": row["name"],
        "exit": process.returncode,
        "seconds": seconds,
        "passed": passed,
        "failed": failed,
        "ignored": ignored,
        "result": bool(found),
        "late": late,
    }
    return said, texts


def own_words(said: dict[str, Any], texts: list[str]) -> tuple[list[str], str]:
    """A program that is not clean: its lines for the result, and its text for the log."""
    out, err = texts
    first = re.search(r"^failures:\s*$", out, re.M)
    text = out[first.start() :] if first else out[-20000:] + "\n" + err[-20000:]
    if said["late"]:
        head = f"FAILED {said['name']}: no end in {PROGRAM_LIMIT // 60} minutes, so it was ended"
    elif not said["result"]:
        head = f"FAILED {said['name']}: no `test result:` line, exit {said['exit']}"
    else:
        head = f"FAILED {said['name']}: {said['failed']} failed, exit {said['exit']}"
    lines = [x for x in text.splitlines() if x.strip() and x.strip() != "failures:"]
    if first:  # The words of each failure end where the list of names begins.
        names = [i for i, x in enumerate(lines) if x.startswith("test result:")]
        shown = [
            x for x in lines[: names[0] if names else None] if not x.startswith(("note: run with", "stack backtrace:"))
        ][:12]
    else:
        shown = lines[-10:]
    return [head, *["  " + x for x in shown]], f"{head}\n{text[:40000]}"


def share(rows: list[Program], entry: dict[str, Any]) -> list[Program]:
    """All hosts use the same timing record and Cargo names, independent of each build's order and disk cache."""
    index, count = entry["shard"]
    seconds: dict[str, float] = entry["durations"]
    if not 0 <= index < count <= len(rows):
        raise Refused("There are too few programs for this split")
    # Give the longest remaining program to the least loaded host. Small programs still cost a process start.
    loads = [0.0] * count
    selected: list[Program] = []
    for row in sorted(rows, key=lambda r: (-seconds.get(r["name"], 1), r["name"])):
        host = min(range(count), key=loads.__getitem__)
        loads[host] += max(0.1, seconds.get(row["name"], 1))
        if host == index:
            selected.append(row)
    return selected


def crates(a: argparse.Namespace) -> int:
    tree_folder, target = pathlib.Path(a.tree).resolve(), pathlib.Path(a.target).resolve()
    if not (tree_folder / "Cargo.toml").is_file():
        raise Refused("The tree has no Cargo.toml")
    touched(target)
    os.environ["CARGO_TARGET_DIR"] = str(target)
    # Cargo 1.101 lets a warning pass by itself when it answers in JSON, as below. A test that starts cargo needs this.
    os.environ.update(warnings_allowed(patch_of(tree_folder)))
    since = time.monotonic()
    rows, lines = test_programs(tree_folder, target, a.package, a.test)
    inventory = sorted(row["name"] for row in rows or [])
    if rows and a.split:
        rows = share(rows, read_entry(pathlib.Path(a.split)))
    done: list[dict[str, Any]] = []  # Each as run_program says it, and written as JSON
    if rows:
        print(f"Built {len(rows)} test programs in {time.monotonic() - since:.0f} s", flush=True)
        times = target / "windows-fleet-seconds.json"
        known: dict[str, float]
        try:
            known = json.loads(times.read_text("utf-8"))
        except OSError, ValueError:
            known = {}
        if not a.split:
            rows.sort(key=lambda r: -known.get(r["name"], 1e9))  # A new one MAY be the longest.
        since = time.monotonic()
        with concurrent.futures.ThreadPoolExecutor(max(1, a.most)) as pool:
            for said, texts in pool.map(run_program, rows):
                done.append(said)
                if said["exit"] != 0 or said["failed"] or not said["result"]:
                    short, whole = own_words(said, texts)
                    lines += short
                    print(whole, flush=True)
        put_json(times, known | {d["name"]: d["seconds"] for d in done})
    elif rows is not None:
        lines = ["FAILED: no test program has that name"]
    total: collections.Counter[str] = collections.Counter()
    for d in done:
        total.update({k: d[k] for k in ("passed", "failed", "ignored")})
    bad = sum(d["exit"] != 0 or d["failed"] > 0 or not d["result"] for d in done)
    summary = bool(done) and all(d["result"] for d in done)
    put_json(
        pathlib.Path(a.out).resolve(),
        {
            "passed": total["passed"],
            "failed": total["failed"],
            "ignored": total["ignored"],
            "summary": summary,
            "programs": done,
            "inventory": inventory,
            "lines": [cut(x) for x in lines],
        },
    )
    if done:
        longest = sorted(done, key=lambda d: -d["seconds"])[:5]
        print("Longest: " + ", ".join(f"{d['name']} {d['seconds']} s" for d in longest))
    print(
        f"TOTAL {len(done)} programs in {time.monotonic() - since:.0f} s: {total['passed']} passed, {total['failed']} failed, "
        f"{total['ignored']} ignored; not clean: {bad}"
        if done
        else "\n".join(lines)
    )
    return 2 if rows == [] else 0 if done and not bad and total["passed"] else 1


# ---- say, log and the command line ------------------------------------------------------------------------------------


def say(root: pathlib.Path, tag: str) -> int:
    def named(folder: str) -> list[pathlib.Path]:
        return [p for p in sorted((root / folder).glob("*.json")) if p.stem.startswith(tag + "-")]

    waiting, running = len(named("q")), len(named("run"))
    results: list[dict[str, Any]] = []
    for path in named("out"):
        try:
            results.append(json.loads(path.read_text("utf-8")))
        except OSError:
            running += 1  # Windows holds it at this moment. The next look reads it.
        except ValueError:
            results.append(
                {
                    "name": path.stem,
                    "ended": "host stopped",
                    "exit": None,
                    "summary": False,
                    "lines": ["Its result on the host cannot be read"],
                }
            )
    if len(json.dumps(results)) > MOST_SAID:
        for r in results:
            lines: list[str] = r.get("lines") or []
            if len(lines) > 5:
                r["lines"] = lines[:5] + [f"And {len(lines) - 5} more lines, in the log"]
    print("FLEET-JSON " + json.dumps({"tag": tag, "results": results, "queued": waiting, "running": running}))
    return 0


def log(root: pathlib.Path, name: str) -> int:
    if not NAME.fullmatch(name):
        raise Refused("That is no piece's name")
    try:
        data = (root / "out" / f"{name}.log").read_bytes()
    except FileNotFoundError:
        raise Refused("That piece has no log here") from None
    sys.stdout.buffer.write(data.decode("utf-8", "replace").encode("utf-8"))
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root", default="C:\\t", help="the fleet's folder on the host (default C:\\t)")
    commands = ap.add_subparsers(dest="command", required=True)
    commands.add_parser("serve", help="the test user's resident program")
    commands.add_parser("say", help="one line with a tag's results").add_argument("tag")
    commands.add_parser("log", help="a piece's whole log").add_argument("name")
    t = commands.add_parser("tree", help="fetches and builds a pushed commit")
    t.add_argument("--name", required=True)
    t.add_argument("--sha", required=True)
    t.add_argument("--patch")
    t.add_argument("--powershell", nargs=3, metavar=("VERSION", "SHA256", "RUN"))
    c = commands.add_parser("crates", help="builds and runs every crate's test programs")
    for flag in ("--tree", "--target", "--out"):
        c.add_argument(flag, required=True)
    c.add_argument("--split", help="the queue entry with this host's share of the workspace")
    c.add_argument("--most", type=int, default=10, help="programs at a time (default 10)")
    c.add_argument(
        "-p", "--package", action="append", default=[], metavar="CRATE", help="a crate; with none, the whole workspace"
    )
    c.add_argument("--test", default="", metavar="PART", help="only programs whose <crate>/<program> holds this")
    a = ap.parse_args()
    root = pathlib.Path(a.root)
    try:
        if a.command == "serve":
            return serve(root.resolve())
        if a.command == "tree":
            return tree(root.resolve(), a)
        return crates(a) if a.command == "crates" else say(root, a.tag) if a.command == "say" else log(root, a.name)
    except Refused as e:
        print(f"{e}.", file=sys.stderr)
        return 2
    except subprocess.CalledProcessError as e:
        print(f"A step ended with exit {e.returncode}.", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace", line_buffering=True)  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # A real one has it
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # A real one has it
    sys.exit(main())
