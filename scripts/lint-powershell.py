# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Lints the PowerShell of agentspace, as strictly as is worth it (#0667, D250). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing.

    uv run scripts/lint-powershell.py --module <folder of PSScriptAnalyzer> [--root <folder>] [<file> ...]

With no file it reads every .ps1, .psm1 and .psd1 under the root. It changes no file, and runs none of those it reads.

What it runs:
- PSScriptAnalyzer 1.25.0 with PSScriptAnalyzerSettings.psd1, which names each rule that is off and why.
- Our own rules, in scripts/lint/rules.psm1.
- AgentspaceUnsetVariable, here, since it needs more than one file: a variable that nothing sets, neither in its file nor in
  the scripts that this one dot-sources. For a shared script, what the scripts that dot-source it set counts too.

The linter fails by chance on a file now and then, and sometimes stands still for good. So each file's answer is counted. A
file without one is read again, three times in all, and one that never gave an answer fails the check by its name. A process
that says nothing for 60 seconds is ended.

An exemption is PowerShell's own, above a param block, and MUST say why:
    [Diagnostics.CodeAnalysis.SuppressMessageAttribute('<rule>', '', Justification = '<why>')]

Exit 0: clean. 1: a rule found something, or a file gave no answer. 2: it could not run, or there was nothing to read.
"""

import argparse
import collections
import concurrent.futures
import contextlib
import dataclasses
import itertools
import json
import os
import pathlib
import queue
import re
import shutil
import subprocess
import sys
import threading
import time
from typing import Any, TypedDict

HOME = pathlib.Path(__file__).resolve().parent.parent
LINT = HOME / "scripts" / "lint"
VERSION = "1.25.0"
SUFFIXES = {".ps1", ".psm1", ".psd1"}
# These run under Windows PowerShell 5.1: before PowerShell 7 is there, or in whichever PowerShell calls them.
OLD_POWERSHELL = {
    f"box/windows/{name}.ps1" for name in ("bootstrap", "install", "setup", "localswim", "agentspace-touch")
}
# The tests keep their counts in global variables, so this rule is for all that is no test.
NOT_FOR_TESTS = {"PSAvoidGlobalVars"}
TEST = re.compile(r"(^|/)(tests|conformance)/|(^|/)test-[^/]*$")
MOST_PROCESSES = 8
TRIES = 3
PATIENCE = 60.0

# What PowerShell sets by itself.
AUTOMATIC: set[str] = set(
    """
    _ psitem args input null true false this matches error lastexitcode pid psscriptroot pscommandpath psboundparameters
    pscmdlet myinvocation host home iswindows islinux ismacos iscoreclr psversiontable pwd shellid stacktrace
    executioncontext erroractionpreference progresspreference warningpreference verbosepreference debugpreference
    informationpreference confirmpreference whatifpreference outputencoding psnativecommanduseerroractionpreference
    psnativecommandargumentpassing psdefaultparametervalues psstyle foreach switch ? $ ^ profile psedition pshome
    nestedpromptlevel enabledexperimentalfeatures psmoduleautoloadingpreference ofs psculture psuiculture event
    eventsubscriber eventargs sender psdebugcontext pssenderinfo maximumhistorycount errorview formatenumerationlimit
    """.split()  # noqa: SIM905  # A block of words is easier to read than a list of 70 lines
)


class CannotRunError(Exception):
    """The linter could not run at all, and why."""


@dataclasses.dataclass
class Report:
    """What a run found: a line for each find, and the files that had to be read again, each with its reason."""

    lines: list[str]
    files: int
    again: dict[str, str]
    seconds: float


class Job(TypedDict):
    """One file, as a process is asked for it."""

    name: str
    path: str
    old: bool
    lint: bool


# ---- The processes ----------------------------------------------------------------------------------------------------


class Process:
    """One pwsh that lints one file after another."""

    def __init__(self, command: list[str], patience: float) -> None:
        """Starts it, and waits until it says that it is ready."""
        self.patience = patience
        self.said: queue.Queue[str | None] = queue.Queue()
        self.last = ""
        self.program = subprocess.Popen(
            command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
        )
        threading.Thread(target=self.listen, daemon=True).start()

    def listen(self) -> None:
        """Takes each line as it comes. Nothing at all says that the program has ended."""
        assert self.program.stdout  # noqa: S101  # It was started with a pipe
        with self.program.stdout as lines:
            for line in lines:
                self.said.put(line.decode("utf-8", "replace").strip())
        self.said.put(None)

    def answer(self) -> dict[str, Any]:
        """The next answer. Any other line is kept, as the reason if the program ends."""
        end = time.monotonic() + self.patience
        while True:
            try:
                line = self.said.get(timeout=max(0.0, end - time.monotonic()))
            except queue.Empty:
                raise TimeoutError(f"it said nothing for {self.patience:.0f} seconds") from None
            if line is None:
                raise EOFError(f"its process ended{': ' + self.last if self.last else ''}")
            if line.startswith("{"):
                return json.loads(line)
            self.last = line or self.last

    def ask(self, job: Job) -> dict[str, Any]:
        """Gives it one file, and waits for the answer."""
        assert self.program.stdin  # noqa: S101  # It was started with a pipe
        try:
            self.program.stdin.write(json.dumps(job).encode("ascii") + b"\n")
            self.program.stdin.flush()
        except OSError:
            raise EOFError("its process ended") from None
        return self.answer()

    def end(self) -> None:
        """Ends the program, by the object that started it."""
        self.program.kill()
        self.program.wait()
        assert self.program.stdin  # noqa: S101  # It was started with a pipe
        with contextlib.suppress(OSError):
            self.program.stdin.close()


@dataclasses.dataclass
class Pool:
    """The processes, and the files that wait for one."""

    command: list[str]
    patience: float
    jobs: collections.deque[Job]
    again: dict[str, str] = dataclasses.field(default_factory=dict[str, str])
    failed: dict[str, str] = dataclasses.field(default_factory=dict[str, str])

    def start(self) -> Process:
        """A process that is ready. When none gets that far, nothing can be checked."""
        why = ""
        for _ in range(TRIES):
            process = Process(self.command, self.patience)
            try:
                process.answer()
            except (TimeoutError, EOFError) as error:
                process.end()
                why = str(error)
            else:
                return process
        self.jobs.clear()
        raise CannotRunError(f"PowerShell's linter did not start: {why}")

    def work(self) -> list[dict[str, Any]]:
        """Lints files until none waits."""
        answers: list[dict[str, Any]] = []
        process: Process | None = None
        try:
            while self.jobs:
                try:
                    job = self.jobs.popleft()
                except IndexError:  # Another thread took the last one.
                    break
                why = ""
                for number in range(TRIES):
                    if number and job["lint"]:
                        self.again[job["name"]] = why
                    process = process or self.start()
                    try:
                        answer = process.ask(job)
                        why = answer["crash"]
                    except (TimeoutError, EOFError) as error:
                        why = str(error)
                    if not why:
                        answers.append(answer)  # pyright: ignore[reportPossiblyUnboundVariable]  # `why` is set when it is
                        break
                    process.end()
                    process = None
                else:
                    self.failed[job["name"]] = why
        finally:
            if process:
                process.end()
        return answers


# ---- A variable that nothing sets -------------------------------------------------------------------------------------


def dot_sourced(name: str, words: list[str], every: set[str]) -> set[str]:
    """The files that a script's dot-sourced names mean: that beside it, else each file whose path ends so."""
    found: set[str] = set()
    for word in words:
        steps = [step for step in re.split(r"[\\/]+", word) if step not in {".", ".."} and "$" not in step]
        path = "/".join(steps)
        beside = (pathlib.PurePosixPath(name).parent / path).as_posix()
        if beside in every and ".." not in word:
            found.add(beside)
        else:
            found |= {other for other in every if other == path or other.endswith("/" + path)}
    return found - {name}


def unset_variables(answers: dict[str, dict[str, Any]], asked: set[str]) -> list[tuple[str, int, str, str]]:
    """A find for each use of a variable that nothing sets."""
    names = {name: answer["names"] for name, answer in answers.items()}
    direct = {name: dot_sourced(name, found["dots"], set(names)) for name, found in names.items()}
    pieces = {name: dot_sourced(name, found["takes"], set(names)) for name, found in names.items()}
    shared = set[str]().union(*direct.values())

    reach: dict[str, set[str]] = {}
    for name in names:
        reach[name] = {name}
        rest = [name]
        while rest:
            new = direct[rest.pop()] - reach[name]
            reach[name] |= new
            rest += new

    finds: list[tuple[str, int, str, str]] = []
    for name in sorted(asked & set(names)):
        around = set(reach[name])
        if name in shared:
            around = around.union(*(files for files in reach.values() if name in files))
        # A script that a test takes a piece of is known to that test, and is not itself shared.
        known = AUTOMATIC.union(*(names[file]["set"] for file in around | pieces[name]))
        for line, variable in names[name]["used"]:
            if variable.lower() in known or any(first <= line <= last for first, last in names[name]["exempt"]):
                continue
            finds.append(
                (
                    name,
                    line,
                    "AgentspaceUnsetVariable",
                    f"Nothing sets ${variable}, here or in a script that this one dot-sources",
                )
            )
    return finds


# ---- The run ----------------------------------------------------------------------------------------------------------


def every_script(root: pathlib.Path) -> list[str]:
    """The scripts that git knows or would add, or in a folder without git every one but those of a build."""
    if (root / ".git").exists():
        command = ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"]
        said = subprocess.run(command, cwd=root, stdin=subprocess.DEVNULL, capture_output=True, check=False)
        if said.returncode:
            raise CannotRunError(f"git ls-files ended with {said.returncode}")
        found = [name for name in said.stdout.decode("utf-8").split("\0") if name]
    else:
        found = [path.relative_to(root).as_posix() for path in root.rglob("*")]
        found = [name for name in found if name.split("/")[0] not in {"target", ".claude"}]
    return sorted(
        {name for name in found if pathlib.PurePosixPath(name).suffix.lower() in SUFFIXES and (root / name).is_file()}
    )


def run(
    root: pathlib.Path,
    files: list[str],
    module: pathlib.Path,
    pwsh: list[str] | None = None,
    patience: float = PATIENCE,
    processes: int = 0,
) -> Report:
    """Lints the files, given by their path under the root. `pwsh` is another program in its place, for the tests."""
    began = time.monotonic()
    root = root.resolve()
    asked = {pathlib.PurePath(name).as_posix() for name in files}
    if not asked:
        raise CannotRunError("There is no PowerShell file to read")
    manifest = module.resolve() / "PSScriptAnalyzer.psd1"
    if not manifest.is_file():
        raise CannotRunError("PSScriptAnalyzer is not in the folder that --module names")
    version = re.search(
        r"^\s*ModuleVersion\s*=\s*['\"]([^'\"]*)", manifest.read_text(encoding="utf-8", errors="replace"), re.MULTILINE
    )
    if not version or version[1] != VERSION:
        raise CannotRunError(
            f"The folder that --module names holds PSScriptAnalyzer {version[1] if version else 'of no version'}, and not {VERSION}"
        )
    if not pwsh:
        found = shutil.which("pwsh")
        if not found:
            raise CannotRunError("pwsh is not on this machine")
        pwsh = [found]
    # The rule for a variable that nothing sets needs the scripts around those that were asked for.
    every = sorted(asked | set(every_script(root)), key=lambda name: (name not in asked, -(root / name).stat().st_size))
    jobs: list[Job] = [
        {"name": n, "path": str(root / n), "old": n in OLD_POWERSHELL, "lint": n in asked} for n in every
    ]
    command = [
        *pwsh, "-NoProfile", "-NonInteractive", "-File", str(LINT / "worker.ps1"),
        "-Module", str(manifest),
        "-Settings", str(HOME / "PSScriptAnalyzerSettings.psd1"),
        "-OldSettings", str(LINT / "windows-powershell.psd1"),
        "-Rules", str(LINT / "rules.psm1"),
    ]  # fmt: skip
    pool = Pool(command, patience, collections.deque(jobs))
    count = min(processes or MOST_PROCESSES, os.cpu_count() or 1, len(jobs))
    with concurrent.futures.ThreadPoolExecutor(count) as threads:
        parts = [threads.submit(pool.work) for _ in range(count)]
    answers = {answer["name"]: answer for answer in itertools.chain.from_iterable(part.result() for part in parts)}

    finds = unset_variables(answers, asked)
    for name, answer in answers.items():
        for line, rule, message in answer["finds"]:
            if not (rule in NOT_FOR_TESTS and TEST.search(name)):
                # Of a whole file the linter says line 0, or none.
                finds.append((name, max(line, 1), rule, " ".join(message.split())))
    for name in every:
        if name not in answers:
            why = pool.failed.get(name, "nothing says why")
            finds.append(
                (
                    name,
                    1,
                    "NoAnswer",
                    f"This file was read {TRIES} times and never gave an answer, the last time because {why}",
                )
            )
    lines = [f"{name}:{line}: {rule}: {message}" for name, line, rule, message in sorted(set(finds))]
    return Report(lines, len(asked), pool.again, time.monotonic() - began)


def problems(root: pathlib.Path, files: list[str], module: pathlib.Path) -> list[str]:
    """A line for each find, for check.py. How many files were read again is said at once, since a growing number is a warning."""
    report = run(root, files, module)
    if report.again:
        print(
            f"PSScriptAnalyzer failed by chance, and {len(report.again)} of {report.files} files were read again",
            flush=True,
        )
    return report.lines


def main() -> int:
    """Lints what was asked for, and says how it went."""
    parser = argparse.ArgumentParser(description="Lints the PowerShell of agentspace.")
    parser.add_argument("files", nargs="*", help="files under the root; every script when none is given")
    parser.add_argument(
        "--root", type=pathlib.Path, default=HOME, help="the folder whose files are read (default: this repository)"
    )
    parser.add_argument(
        "--module", type=pathlib.Path, required=True, help="the unpacked folder of PSScriptAnalyzer 1.25.0"
    )
    asked = parser.parse_args()
    # A console's code page MUST NOT stop a message that holds another letter.
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # A real one has it
    root = asked.root.resolve()
    try:
        for name in asked.files:
            if not (root / name).is_file() or not (root / name).resolve().is_relative_to(root):
                raise CannotRunError(f"There is no file {name} under the root")
        files = [(root / name).resolve().relative_to(root).as_posix() for name in asked.files]
        report = run(root, files or every_script(root), asked.module)
    except CannotRunError as error:
        print(f"Nothing was checked: {error}")
        return 2
    for line in report.lines:
        print(line)
    for name, why in sorted(report.again.items()):
        print(f"Read again: {name}, because {' '.join(why.split())}")
    print(
        f"{report.files} files, {len(report.lines)} finds, {len(report.again)} files were read again, in {report.seconds:.0f} seconds"
    )
    return 1 if report.lines else 0


if __name__ == "__main__":
    sys.exit(main())
