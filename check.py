# /// script
# requires-python = ">=3.11"
# dependencies = [
#   "shellcheck-py==0.12.0.1",
#   "shfmt-py==4.3.0",
#   "yamllint==1.38.0",
# ]
# ///
"""Runs every linter, formatter and type checker of agentspace, side by side (#0670, D250 K5). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing.

    uv run check.py                     every check
    uv run check.py shell toml          the checks whose name begins with one of these words
    uv run check.py --changed           the files that differ from origin/main, for the time between two edits
    uv run check.py --list              the checks, and what each reads
    uv run check.py --root <folder>     the files of another folder, with this folder's settings

It MUST be run whole before every push: --changed MUST NOT stand for that. It changes no file.

How a check is added: one entry in CHECKS, and its tool in one of two places.
- A tool that PyPI has: one line in this file's header, with its exact version, then `uv lock --script check.py`, which
  writes its digest into check.py.lock.
- Any other: an entry in FETCHED, with its address and its SHA-256 for each system.
- `run` is a command, or a function that takes the files and gives a line for each problem. In a command `{files}` is the
  files' paths, `{home}` this folder, where the settings are, and `{name}` a fetched tool's folder. A command that would be
  too long for Windows runs in parts.
- A tool MUST end with another exit code than 0 for a warning too. Say so in the command, if it needs an option for that.
- `kind` is a name of KINDS, `skip` is a pattern of paths and the reason why they are left out.
- `whole` is for a tool that sees a project and not a file, such as Clippy: with --changed it still gets every file, when
  one of its language changed. The kind `every` is each file of the repository.
- A function that has much to do MAY start several processes itself.
- `only` names the one system that a tool exists for. On another system the check is told as not run, and fails nothing.

Exit 0: clean. 1: a check found something. 2: a check could not run, or there was nothing to read.
"""

import argparse
import concurrent.futures
import dataclasses
import fnmatch
import hashlib
import io
import os
import pathlib
import platform
import shlex
import shutil
import subprocess
import sys
import tarfile
import time
import urllib.request
import zipfile
from collections.abc import Callable, Mapping

HOME = pathlib.Path(__file__).resolve().parent
SYSTEM = {"linux": "linux", "win32": "windows"}.get(sys.platform, sys.platform)
MOST_TEXT = 24_000  # Windows takes a command of 32,767 characters.

# What a file is: by its suffix, or by its first line when it has none.
KINDS: Mapping[str, tuple[tuple[str, ...], tuple[str, ...]]] = {
    "shell": ((".sh",), ("bash", "sh")),
    "python": ((".py",), ("python3", "python")),
    "powershell": ((".ps1", ".psm1", ".psd1"), ("pwsh",)),
    "rust": ((".rs",), ()),
    "toml": ((".toml",), ()),
    "yaml": ((".yaml", ".yml"), ()),
    "json": ((".json",), ()),
    "markdown": ((".md",), ()),
    "unit": ((".service", ".timer", ".swap"), ()),
}


@dataclasses.dataclass(frozen=True)
class Check:
    """One check. See this file's first lines for each field."""

    name: str
    kind: str
    run: str | Callable[[pathlib.Path, list[str]], list[str]]
    skip: Mapping[str, str] = dataclasses.field(default_factory=dict)
    only: str = ""
    whole: bool = False


@dataclasses.dataclass(frozen=True)
class Fetched:
    """A tool that PyPI has not: for each system its address, its SHA-256 and the name of its program."""

    systems: Mapping[str, tuple[str, str]]


class CannotRunError(Exception):
    """A check could not run, and why."""


# Keyed by the name that a command uses. A system is `linux-aarch64`, `linux-x86_64`, `windows-amd64` or `any`.
FETCHED: Mapping[str, Fetched] = {}

CHECKS: tuple[Check, ...] = (
    Check("shell lint", "shell", "shellcheck --rcfile {home}/.shellcheckrc --external-sources {files}"),
    Check("shell format", "shell", "shfmt --diff {files}"),
    Check("yaml lint", "yaml", "yamllint --strict --config-file {home}/.yamllint.yaml {files}"),
)


# ---- The files --------------------------------------------------------------------------------------------------------


def ask_git(root: pathlib.Path, *words: str) -> list[str]:
    """The names or the one line that git gives."""
    said = subprocess.run(["git", *words], cwd=root, stdin=subprocess.DEVNULL, capture_output=True, check=False)
    if said.returncode:
        raise CannotRunError(f"git {words[0]} ended with {said.returncode}")
    return [name for name in said.stdout.decode().replace("\n", "\0").split("\0") if name]


def changed_files(root: pathlib.Path) -> set[str]:
    """The files that differ from where this branch left origin/main, those that are not committed among them."""
    base = ask_git(root, "merge-base", "origin/main", "HEAD")[0]
    return {
        *ask_git(root, "diff", "--name-only", "-z", "--no-renames", "--relative", base),
        *ask_git(root, "ls-files", "-z", "--others", "--exclude-standard"),
    }


def every_file(root: pathlib.Path) -> list[str]:
    """The files that git knows or would add, or in a folder without git every file but those of a build."""
    if (root / ".git").exists():
        found = ask_git(root, "ls-files", "-z", "--cached", "--others", "--exclude-standard")
        return sorted({name for name in found if (root / name).is_file()})
    return sorted(
        path.relative_to(root).as_posix()
        for path in root.rglob("*")
        if path.is_file() and path.relative_to(root).parts[0] not in {"target", ".claude"}
    )


def kind_of(root: pathlib.Path, name: str) -> str:
    """The language of a file, or nothing."""
    suffix = pathlib.PurePosixPath(name).suffix
    for kind, (suffixes, _) in KINDS.items():
        if suffix in suffixes:
            return kind
    if suffix:
        return ""
    with (root / name).open("rb") as file:
        first = file.readline(200)
    if not first.startswith(b"#!"):
        return ""
    words = first[2:].decode("utf-8", "replace").replace("/", " ").split()
    return next((kind for kind, (_, programs) in KINDS.items() if set(programs) & set(words)), "")


# ---- The tools --------------------------------------------------------------------------------------------------------


def fetched_folder(name: str) -> pathlib.Path:
    """The folder of a fetched tool, which is fetched when it is not there. Nothing is unpacked before its digest is right."""
    machine = platform.machine().lower()
    systems = FETCHED[name].systems
    address, digest = systems.get("any") or systems.get(f"{SYSTEM}-{machine}") or ("", "")
    if not address:
        raise CannotRunError(f"{name} is not pinned for {SYSTEM}-{machine}")
    base = os.environ.get("LOCALAPPDATA") if SYSTEM == "windows" else os.environ.get("XDG_CACHE_HOME")
    folder = pathlib.Path(base or pathlib.Path.home() / ".cache") / "agentspace-check" / f"{name}-{digest[:16]}"
    if folder.is_dir():
        return folder
    try:
        with urllib.request.urlopen(address, timeout=60) as answer:
            data = answer.read()
    except OSError as error:
        raise CannotRunError(f"{name} could not be fetched: {error}") from None
    if hashlib.sha256(data).hexdigest() != digest:
        raise CannotRunError(f"{name} is not what was pinned: its SHA-256 differs. Nothing of it was used")
    part = folder.with_name(f"{folder.name}.{os.getpid()}")
    part.mkdir(parents=True)
    if zipfile.is_zipfile(io.BytesIO(data)):
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            archive.extractall(part)
    else:
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            archive.extractall(part, filter="data")
    try:
        part.rename(folder)
    except OSError:  # Another run was first.
        shutil.rmtree(part)
    return folder


def parts_of(files: list[str], room: int) -> list[list[str]]:
    """The files in parts, none longer than a command may be."""
    parts: list[list[str]] = [[]]
    size = 0
    for name in files:
        if parts[-1] and size + len(name) + 3 > room:
            parts.append([])
            size = 0
        parts[-1].append(name)
        size += len(name) + 3
    return parts


def run_command(root: pathlib.Path, text: str, files: list[str]) -> list[str]:
    """Runs a command, and gives what it said when it did not end with 0."""
    words = shlex.split(text)
    for name in FETCHED:
        words = [word.replace("{" + name + "}", str(fetched_folder(name))) if "{" + name + "}" in word else word for word in words]
    words = [word.replace("{home}", str(HOME)) for word in words]
    # The tools of this program's own environment come first, so that no other version on the machine is used.
    path = os.pathsep.join([str(pathlib.Path(sys.executable).parent), os.environ.get("PATH", "")])
    program = shutil.which(words[0], path=path)
    if not program:
        raise CannotRunError(f"{words[0]} is not on this machine")
    said: list[str] = []
    for part in parts_of(files, MOST_TEXT) if "{files}" in words else [[]]:
        command = [program]
        for word in words[1:]:
            command += part if word == "{files}" else [word]
        done = subprocess.run(
            command,
            cwd=root,
            env=dict(os.environ, PATH=path, NO_COLOR="1"),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            check=False,
        )
        if done.returncode:
            text = done.stdout.decode("utf-8", "replace").rstrip()
            said += [*text.splitlines(), f"{words[0]} ended with {done.returncode}"]
    return said


# ---- The run ----------------------------------------------------------------------------------------------------------


@dataclasses.dataclass(frozen=True)
class Result:
    """How a check went. `state` is `Pass`, `FAIL`, `CANNOT RUN` or `Not run`."""

    check: Check
    state: str
    seconds: float
    count: int
    lines: list[str]


def run_check(check: Check, root: pathlib.Path, kinds: Mapping[str, list[str]], changed: set[str] | None) -> Result:
    """Runs one check. Whatever goes wrong in it fails it, and never the others."""
    files = [name for name in kinds.get(check.kind, []) if not any(fnmatch.fnmatch(name, p) for p in check.skip)]
    if check.only and check.only != SYSTEM:
        return Result(check, "Not run", 0, len(files), [f"Its tool exists for {check.only} alone"])
    if not files:
        return Result(check, "CANNOT RUN", 0, 0, [f"There is no {check.kind} file to read"])
    if changed is not None:
        differ = [name for name in files if name in changed]
        if not differ:
            return Result(check, "Not run", 0, 0, ["None of its files changed"])
        files = files if check.whole else differ
    began = time.monotonic()
    try:
        said = run_command(root, check.run, files) if isinstance(check.run, str) else check.run(root, files)
        state = "FAIL" if said else "Pass"
    except CannotRunError as error:
        said, state = [str(error)], "CANNOT RUN"
    except Exception as error:
        said, state = [f"{type(error).__name__}: {error}"], "CANNOT RUN"
    return Result(check, state, time.monotonic() - began, len(files), said)


def main() -> int:
    """Runs the checks that were asked for, and says how each went."""
    parser = argparse.ArgumentParser(description="Runs every linter, formatter and type checker of agentspace.")
    parser.add_argument("names", nargs="*", help="the first word or words of a check's name; every check when none is given")
    parser.add_argument("--changed", action="store_true", help="read only the files that differ from origin/main")
    parser.add_argument("--list", action="store_true", help="say the checks and run none")
    parser.add_argument("--root", type=pathlib.Path, default=HOME, help="the folder whose files are read (default: this file's)")
    asked = parser.parse_args()
    checks = [c for c in CHECKS if not asked.names or any(c.name.startswith(n) for n in asked.names)]
    unknown = [n for n in asked.names if not any(c.name.startswith(n) for c in CHECKS)]
    if unknown:
        print(f"No check begins with: {', '.join(unknown)}. The checks: {', '.join(c.name for c in CHECKS)}")
        return 2
    root = asked.root.resolve()
    kinds: dict[str, list[str]] = {}
    try:
        for name in every_file(root):
            kinds.setdefault(kind_of(root, name), []).append(name)
            kinds.setdefault("every", []).append(name)
        changed = changed_files(root) if asked.changed else None
    except (CannotRunError, OSError) as error:
        print(f"Nothing was checked: {error}")
        return 2
    if asked.list:
        for check in checks:
            print(f"{check.name}: {len(kinds.get(check.kind, []))} {check.kind} files{f', on {check.only} alone' if check.only else ''}")
            for pattern, why in check.skip.items():
                print(f"    Without {pattern}: {why}")
        return 0
    began = time.monotonic()
    results = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=os.cpu_count()) as pool:
        for future in concurrent.futures.as_completed([pool.submit(run_check, c, root, kinds, changed) for c in checks]):
            result = future.result()
            results.append(result)
            print(f"{result.state:<10} {result.seconds:5.1f}s  {result.check.name}, {result.count} files", flush=True)
            for line in result.lines:
                print(f"    {line}")
    states = [r.state for r in results]
    print(
        f"\n{states.count('Pass')} passed, {states.count('FAIL')} failed, {states.count('CANNOT RUN')} could not run, "
        f"{states.count('Not run')} not run, in {time.monotonic() - began:.0f} seconds"
        f"{'. This read what changed, and MUST NOT stand for the whole run' if asked.changed else ''}"
    )
    return 2 if "CANNOT RUN" in states else 1 if "FAIL" in states else 0


if __name__ == "__main__":
    sys.exit(main())
