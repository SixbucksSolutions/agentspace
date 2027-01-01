# /// script
# requires-python = ">=3.15"
# dependencies = [
#   "cfn-lint==1.64.0",
#   "jsonschema==4.26.0",
#   "markdown-it-py==4.4.0",
#   "ruff==0.17.8",
#   "rumdl==0.4.4",
#   "shellcheck-py==0.12.0.1",
#   "shfmt-py==4.3.0",
#   "yamllint==1.38.0",
# ]
# ///
"""Runs agentspace's linters, formatters and type checkers, side by side (#0670, D250 K5). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing.

    uv run check.py                     every check
    uv run check.py shell toml          the checks whose name begins with one of these words
    uv run check.py --changed           the files that differ from origin/main, for the time between two edits
    uv run check.py --list              the checks, and what each reads
    uv run check.py --root <folder>     the files of another folder, with this folder's settings, Tombi's apart: Tombi takes
                                        the tombi.toml of the folder that it reads

It MUST be run whole before every push, with nothing left to commit, since it reads the folder and not the commit:
--changed MUST NOT stand for that. It changes no file.

How a check is added: one entry in CHECKS, and its tool in one of two places.
- A tool that PyPI has: one line in this file's header, with its exact version, then `uv lock --script check.py`, which
  writes its digest into check.py.lock.
- Any other: an entry in FETCHED, with its version, and its address and SHA-256 for each system. It is unpacked once, into
  $AGENTSPACE_DEV_TOOLS or ~/.local/share/agentspace-dev-tools, where the language servers' tools are too (#0666).
- `run` is a command, or a function that takes the files and gives a line for each problem. In a command `{files}` is the
  files' paths, `{home}` this folder, where the settings are, and `{name}` a fetched tool's folder: what its archive holds,
  or the one folder that the archive holds. A command that would be too long for Windows runs in parts. `python` is this
  program's own.
- A tool MUST end with another exit code than 0 for a warning too. Say so in the command, if it needs an option for that.
- `kind` is a name of KINDS, `skip` is a pattern of paths and the reason why they are left out. A pattern that no file has any
  more is told, and fails nothing.
- `whole` is for a tool that sees a project and not a file, such as Clippy: with --changed it still gets every file, when
  one of its language changed. The kind `every` is each file of the repository.
- A function that has much to do MAY start several processes itself.
- `only` names the one system that a tool exists for. On another system the check is told as not run, and fails nothing.

Exit 0: clean. 1: a check found something. 2: a check could not run, or there was nothing to read.
"""

import argparse
import collections
import concurrent.futures
import dataclasses
import fnmatch
import hashlib
import importlib.util
import io
import json
import os
import pathlib
import platform
import re
import shlex
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import tokenize
import tomllib
import urllib.request
import zipfile
from collections.abc import Callable, Mapping
from typing import Any

import jsonschema
import markdown_it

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
    skip: Mapping[str, str] = dataclasses.field(default_factory=dict[str, str])
    only: str = ""
    whole: bool = False


@dataclasses.dataclass(frozen=True)
class Fetched:
    """A tool that PyPI has not: its version, and for each system its address and its SHA-256."""

    version: str
    systems: Mapping[str, tuple[str, str]]


class CannotRunError(Exception):
    """A check could not run, and why."""


# ---- The checks that are no program of their own ----------------------------------------------------------------------


def json_lint(root: pathlib.Path, files: list[str]) -> list[str]:
    """Every file parses, with no name twice in one object. Every schema is sound, and every file with a schema fits it.

    A sample under `invalid` is wrong on purpose, and by its schema alone: it MUST parse, and its schema MUST refuse it. The
    conformance suite shows more of the samples (conformance/schemas).
    """
    said: list[str] = []
    read: dict[str, Any] = {}

    def once(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
        found = dict(pairs)
        if len(found) != len(pairs):
            names = [name for name, _ in pairs]
            raise ValueError(f"Twice in one object: {', '.join(sorted({n for n in names if names.count(n) > 1}))}")
        return found

    def no_number(word: str) -> None:
        raise ValueError(f"{word} is no JSON")

    for name in files:
        try:
            read[name] = json.loads(
                (root / name).read_bytes().decode(), object_pairs_hook=once, parse_constant=no_number
            )
        except ValueError as error:
            said.append(f"{name}: {error}")
    # The draft's own schema lets a word pass that it does not know, such as `propertis`. This one refuses it at any depth.
    draft = "https://json-schema.org/draft/2020-12/schema"
    strict = jsonschema.Draft202012Validator(
        {"$schema": draft, "$id": "urn:strict", "$dynamicAnchor": "meta", "$ref": draft, "unevaluatedProperties": False}
    )
    for name, document in read.items():
        folder, _, sample = name.partition("/samples/")
        if name.endswith(".schema.json"):
            # An object with a fault is a fault of each object around it too, so the deepest is the one to read.
            errors = sorted(strict.iter_errors(document), key=lambda error: len(error.absolute_path))  # pyright: ignore[reportUnknownMemberType]  # jsonschema leaves one of its types out
            said += [f"{name}: {error.json_path}: {error.message}" for error in errors[-1:]]
            continue
        if sample:
            schema = f"{folder}/{'.'.join(sample.removeprefix('invalid/').split('.')[:2])}.schema.json"
        elif name.startswith("docs/plans/"):
            schema = "schemas/plan.input.schema.json"
        elif name == "infra/stack-parameters.example.json":
            schema = "schemas/state/stack-parameters.state.schema.json"
        else:
            continue
        if schema not in read:
            said.append(f"{name}: Its schema, {schema}, is not there")
            continue
        errors = list(jsonschema.Draft202012Validator(read[schema]).iter_errors(document))  # pyright: ignore[reportUnknownMemberType]  # jsonschema leaves one of its types out
        if sample.startswith("invalid/"):
            said += [] if errors else [f"{name}: Its schema accepts it, and it is a sample of what MUST be refused"]
        else:
            said += [f"{name}: {error.json_path}: {error.message}" for error in errors]
    return said


def markdown_shown(root: pathlib.Path, files: list[str]) -> list[str]:
    """Nothing that a page says is lost or raw where GitHub shows it. No rule of rumdl sees either.

    `<date>` outside of code is taken for HTML and is not shown, and `**` with no partner is shown as it is.
    """
    said: list[str] = []
    reader = markdown_it.MarkdownIt("commonmark").enable("table")
    for name in files:
        for block in reader.parse((root / name).read_text(encoding="utf-8")):
            for part in [block] if block.type == "html_block" else block.children or []:
                line = (block.map or [0])[0] + 1
                if part.type in {"html_block", "html_inline"} and not re.match(
                    r"(?s)<!--.*-->|<a id=|</a>", part.content
                ):
                    said.append(f"{name}:{line}: Not shown, since it reads as HTML: {part.content.strip()[:80]}")
                if part.type == "text" and "**" in part.content:
                    said.append(f"{name}:{line}: `**` with no partner: {part.content[:80]}")
    return said


def unit_lint(root: pathlib.Path, files: list[str]) -> list[str]:
    """What systemd says of our units. Each program that a unit starts is looked for beside it, and not on this machine."""
    with tempfile.TemporaryDirectory() as folder:
        for name in files:
            text = (root / name).read_text(encoding="utf-8")
            for program in re.findall(r"/usr/local/s?bin/([\w.-]+)", text):
                beside = (root / name).with_name(program)
                if beside.is_file():  # When it is not there, systemd says so.
                    shutil.copyfile(beside, pathlib.Path(folder, program))
                    pathlib.Path(folder, program).chmod(0o755)  # As install.sh makes it. It is not run.
            text = re.sub(r"/usr/local/s?bin/", f"{folder}/", text)
            pathlib.Path(folder, pathlib.PurePath(name).name).write_text(text, encoding="utf-8")
        # Without --recursive-errors a warning, such as a setting that it does not know, ends with 0.
        names = " ".join(f"./{pathlib.PurePath(name).name}" for name in files)
        return run_command(pathlib.Path(folder), f"systemd-analyze verify --recursive-errors=one {names}", [])


NVME_GUIDE = "docs/using-agentspace.md"
NVME_NOTE = (
    "From the v1.25 install, `--ephemeral-local-nvme` replaces `--fast-scratch`. "
    "Earlier installs accept only the old spelling, which also works throughout v1.25."
)


def nvme_option(root: pathlib.Path, files: list[str]) -> list[str]:
    """D264 O1a. Check literal options in current pages and help sources, including the scripts on each host.

    The CLI embeds the three guide pages. A spelling built at run time is outside this check.
    """
    said: list[str] = []
    note_seen = False
    paragraphs: set[int] = set()
    for name in files:
        # Decisions, runs, handoffs and the notice sent before the install record the words of their day.
        if name.startswith(("docs/runs/", "docs/handoff-")) or name in {
            "docs/decisions.md",
            "docs/decisions-index.md",
            "docs/v1.25-keeper-message.md",
        }:
            continue
        product = name.startswith(("box/system/", "box/windows/")) or fnmatch.fnmatch(name, "crates/*/src/*.rs")
        if not (name.endswith(".md") or (product and "/tests/" not in name)):
            continue
        text = (root / name).read_text(encoding="utf-8-sig")
        if name == NVME_GUIDE:
            # A comment or a code fence can hide the right words. Only a paragraph in the guide counts.
            paragraphs = {
                block.map[0] + 1
                for block in markdown_it.MarkdownIt("commonmark").parse(text)
                if block.type == "inline" and block.level == 1 and block.content == NVME_NOTE and block.map
            }
        for number, line in enumerate(text.splitlines(), 1):
            if "--fast-scratch" not in line.lower():
                continue
            if name == NVME_GUIDE and line == NVME_NOTE and number in paragraphs and not note_seen:
                note_seen = True
                continue
            # The v1.22 release record, and the stderr warning for the old switch (D265 H27), are not help.
            if (
                name == "AGENTS.md"
                and line.startswith("  **`agentspace lease create --fast-scratch` gives a host an SSD of its own,**")
                and "v1.22 is in Completed" in line
                and line.lower().count("--fast-scratch") == 1
            ):
                continue
            if name == "crates/agentspace-cli/src/parse.rs" and line.strip() == (
                '"--fast-scratch is now called --ephemeral-local-nvme. The old word works for this release alone."'
            ):
                continue
            said.append(f"{name}:{number}: Use --ephemeral-local-nvme for local NVMe")
    if not note_seen:
        said.append(f"{NVME_GUIDE}: Missing the v1.25 NVMe migration note")
    return said


def old_names(root: pathlib.Path, files: list[str]) -> list[str]:
    """The box's old name is nowhere outside history (D128, D144 C1).

    The script counts its own name wherever that stands, so it is found by a pattern here. It reads every file under its
    folder, so it gets a copy of ours alone: a checkout has other sessions' worktrees in it.
    """
    script = next(HOME.glob("scripts/check-no-*.ps1"))
    with tempfile.TemporaryDirectory() as folder:
        for name in files:
            copy = pathlib.Path(folder, name)
            copy.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(root / name, copy)
        quoted = [shlex.quote(path.as_posix()) for path in (script, pathlib.Path(folder))]
        return run_command(root, f"pwsh -NoProfile -File {quoted[0]} -Root {quoted[1]}", [])


def plants_apply(root: pathlib.Path, _files: list[str]) -> list[str]:
    """Every plant still fits the text that it was cut from. The hundreds that do are not said."""
    said = run_command(root, "pwsh -NoProfile -File {home}/scripts/check-plants-apply.ps1 -Root .", [])
    return [line for line in said if not line.startswith(("FOUND ", "APPLIES "))]


# D255 H8. Count literal commands in any language, including embedded scripts, plus known
# runner names and explicit 5.1 declarations. This cannot follow dynamically constructed names.
PS51_LIST = "scripts/windows-powershell-5.1.txt"
PS51_NAME = re.compile(
    r"""(?ix)
    \b(?:windowspowershell|winpowershell|powershell51path|windows_powershell)\b
    | ^<powershell> | (?:^"|--document-name\s+|document:\s*")AWS-RunPowerShellScript\b
    | (?:\b|\\[nrA])powershell(?:\\?\.exe\b|(?=\s+(?:-|[./\\]|\S+\.ps1\b)))
    | (?: ^@? | [;|=]\s* | &\s+ | \$\(\s* | \b(?:run|shell|command|script|entrypoint):\s*
          | (?:\b(?:call|exec|start|start-process|command|env)|-filepath|/[ck])\s+ | [\\/])
        powershell(?=$|[;|&)]|\s+(?![67]\b))
    | :\s*powershell$
    | (["'])powershell\\?\1(?!\w)
    | (?:\b(?:powershell|ps|under|for|version|requires|needs)\s*|[#!]\s*)v?5\.1\b
    | \bPSEdition\s+desktop\b
    """
)


def ps51_lines(name: str, source: str) -> dict[str, int]:
    """Each matching line, keyed by its file, text and occurrence. An unrelated insertion moves no key."""
    found: dict[str, int] = {}
    counts: collections.Counter[str] = collections.Counter()
    examples: set[int] = set()
    markdown = name.lower().endswith(".md")
    if markdown:
        # Read code blocks (including indented ones), never a fence's language tag.
        for block in markdown_it.MarkdownIt().parse(source):
            if block.type in {"fence", "code_block"} and block.map:
                first = block.map[0] + (block.type == "fence")
                examples.update(range(first, first + len(block.content.splitlines())))
    for at, line in enumerate(source.splitlines()):
        if markdown and at not in examples:
            # Inline examples, without the surrounding prose.
            line = " ".join(re.findall(r"`([^`]+)`", line))
        if name.endswith(".patch"):
            if not line.startswith("+"):
                continue  # Only added lines run when the plant is applied.
            line = line[1:]
        line = line.strip()
        if not PS51_NAME.search(line):
            continue
        digest = hashlib.sha256(line.encode()).hexdigest()[:16]
        counts[digest] += 1
        found[f"{name}:{digest}:{counts[digest]}"] = at + 1
    return found


def check_ps51(root: pathlib.Path, files: list[str]) -> list[str]:
    """D255 H8. A new use and a listed one that is gone both fail. Never print source lines."""
    said: list[str] = []
    listed: dict[str, int] = {}
    for at, line in enumerate((root / PS51_LIST).read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        key, _, reason = line.partition("  ")
        if not reason.strip() or not re.fullmatch(r".+:[0-9a-f]{16}:[1-9][0-9]*", key):
            said.append(f"{PS51_LIST}:{at}: Expected a key, two spaces and the reason")
        elif key in listed:
            said.append(f"{PS51_LIST}:{at}: Duplicate of line {listed[key]}")
        else:
            listed[key] = at
    if not (root / ".git").exists():
        # every_file skips .claude outside git. The checked-in plugin is part of an archive too.
        files = [*files, *(p.relative_to(root).as_posix() for p in (root / ".claude/skills").rglob("*") if p.is_file())]
    for name in files:
        # These records preserve the commands of their day. Current guides are still checked.
        if (
            name == PS51_LIST
            or (name.startswith("docs/runs/") and name.endswith(".md"))
            or re.fullmatch(r"docs/(?:decisions[^/]*|handoff-[^/]*)\.md", name)
        ):
            continue
        data = (root / name).read_bytes()
        if data.startswith((b"\xff\xfe", b"\xfe\xff")):
            source = data.decode("utf-16")
        elif b"\0" in data:
            continue
        else:
            source = data.decode("utf-8-sig", errors="replace")
        if not re.search(r"powershell|5\.1|psedition", source, re.I):
            continue
        for key, number in ps51_lines(name, source).items():
            if listed.pop(key, None) is None:
                said.append(f"{name}:{number}: Unlisted Windows shell use. Key {key}")
    return [*said, *(f"{PS51_LIST}:{at}: Stale Windows shell use. Key {key}" for key, at in listed.items())]


def powershell_lint(root: pathlib.Path, files: list[str]) -> list[str]:
    """PSScriptAnalyzer and our own rules (#0667). It starts up to 8 processes, and reads a file again when one of them fails."""
    spec = importlib.util.spec_from_file_location("lint_powershell", HOME / "scripts/lint-powershell.py")
    if not spec or not spec.loader:
        raise CannotRunError("scripts/lint-powershell.py is not there")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module.problems(root, files, fetched_folder("PSScriptAnalyzer"))


def python_types(root: pathlib.Path, files: list[str]) -> list[str]:
    """pyright, by the settings in pyrightconfig.json. Every program is held to its strictest, and is on the list there.

    In the tests six of its rules are off, which only say that there is no type: a test runs in seconds, and says itself
    when a type is wrong. pyright passes over a folder whose name begins with a dot, so the language servers' one has a
    settings file of its own. It reads what is for Windows alone only when it is told so, which is the last run.
    """
    strict = json.loads((root / "pyrightconfig.json").read_bytes())["strict"]
    said = [
        f"{name}: A program that is not on pyrightconfig.json's `strict` list"
        for name in files
        if name not in strict and not PYTHON_TEST.search(name)
    ]
    seen, finds = pyright(root, "--project", ".")
    here = [name for name in files if name.startswith(".claude/")]
    if here:
        more, found = pyright(root, "--project", ".claude/skills/language-servers")
        seen, finds = seen + more, finds + found
    if seen != len(files):
        said.append(f"pyright read {seen} of the {len(files)} files: pyrightconfig.json's `include` leaves some out")
    if both := [name for name in files if name in ON_WINDOWS]:
        _, found = pyright(root, "--pythonplatform", "Windows", *both)
        finds += found
    for find in finds:
        name = pathlib.Path(find["file"]).relative_to(root.resolve()).as_posix()
        line = find.get("range", {"start": {"line": 0}})["start"]["line"] + 1
        said.append(f"{name}:{line}: {' '.join(find['message'].split())} [{find.get('rule', find['severity'])}]")
    return list(dict.fromkeys(said))


def pyright(root: pathlib.Path, *words: str) -> tuple[int, list[dict[str, Any]]]:
    """How many files one run read, and what it found."""
    main = fetched_folder("pyright") / "index.js"
    command = ["node", main, "--pythonpath", sys.executable, "--threads", "4", "--outputjson", *words]
    done = subprocess.run(command, cwd=root, stdin=subprocess.DEVNULL, capture_output=True, check=False)
    # It tells of a setting that it does not know there alone, and goes on without it.
    wrong = done.stderr.decode(errors="replace").strip()
    if done.returncode not in {0, 1} or wrong:
        raise CannotRunError(f"pyright ended with {done.returncode}: {wrong[-300:]}")
    answer = json.loads(done.stdout)
    return answer["summary"]["filesAnalyzed"], answer["generalDiagnostics"]


def python_reads(root: pathlib.Path, files: list[str]) -> list[str]:
    """Python itself reads each file with no warning, and an exemption says why it is there: `# noqa: S110  # <reason>`."""
    # In a process of its own: what is done with a warning holds for the whole of one, and other checks run in this one.
    command = [sys.executable, "-I", "-W", "error", "-c", COMPILE, *files]
    done = subprocess.run(command, cwd=root, stdin=subprocess.DEVNULL, capture_output=True, check=False)
    if done.returncode:
        raise CannotRunError(f"Python ended with {done.returncode}: {done.stderr.decode(errors='replace')[-300:]}")
    wrong: dict[str, str] = json.loads(done.stdout)
    said = list(wrong.values())
    for name in files:
        if name in wrong:
            continue
        for word in tokenize.tokenize(io.BytesIO((root / name).read_bytes()).readline):
            if word.type == tokenize.COMMENT and EXEMPTION.search(word.string):
                if FOR_A_FILE.search(word.string):
                    said.append(f"{name}:{word.start[0]}: An exemption for a whole file, or for every rule")
                elif not EXEMPTION_WITH_REASON.search(word.string):
                    said.append(f"{name}:{word.start[0]}: An exemption with no reason after it")
    return said


def python_versions(root: pathlib.Path, files: list[str]) -> list[str]:
    """One Python for all that uv starts, which is the one in this program's header, and one oldest that the code is read for.

    A host's own programs run under the host's Python, so Ruff and pyright read our code for that one, and MUST name the same.
    """
    ours = re.findall(PYTHON_NAMED[".py"][0], (root / "check.py").read_text(encoding="utf-8"), re.M)[0]
    said: list[str] = []
    for name in files:
        named = PYTHON_NAMED.get(pathlib.PurePath(name).suffix, ())
        if not named:
            continue
        for at, line in enumerate((root / name).read_text(encoding="utf-8").splitlines(), 1):
            said += [
                f"{name}:{at}: It names Python {version}, and check.py's header {ours}"
                for pattern in named
                for version in re.findall(pattern, line)
                if version != ours
            ]
    ruff = tomllib.loads((root / "ruff.toml").read_text(encoding="utf-8"))["target-version"]
    pyrights = json.loads((root / "pyrightconfig.json").read_bytes())["pythonVersion"]
    if ruff != f"py{pyrights.replace('.', '')}":
        said.append(f"pyrightconfig.json: pythonVersion is {pyrights}, and ruff.toml's target-version is {ruff}")
    return said


# ---- The lists --------------------------------------------------------------------------------------------------------

# Keyed by the name that a command uses. A system is `linux-aarch64`, `linux-x86_64`, `windows-amd64` or `any`.
FETCHED: Mapping[str, Fetched] = {
    "PSScriptAnalyzer": Fetched(
        "1.25.0",
        {
            "any": (
                "https://www.powershellgallery.com/api/v2/package/PSScriptAnalyzer/1.25.0",
                "14e634c828eb98efb9f40b2918ba90f139ed5eccdf663a2a747736d996995d60",
            )
        },
    ),
    # npm's own package, and npm's SHA-512 of it is right too. The language server has the same version.
    "pyright": Fetched(
        "1.1.414",
        {
            "any": (
                "https://registry.npmjs.org/pyright/-/pyright-1.1.414.tgz",
                "bf5f473f6167c0d14175492c3263d783b4489a6956e1c06c18e15228e3a3fa42",
            )
        },
    ),
    # Its digests are also the ones that GitHub gives for the release.
    "tombi": Fetched(
        "1.12.11",
        {
            "linux-aarch64": (
                "https://github.com/tombi-toml/tombi/releases/download/v1.12.11/tombi-cli-1.12.11-aarch64-unknown-linux-musl.tar.gz",
                "2fa68baebde8f731a87d0e897cb8fc305945674855adb41275a6f42c190ef639",
            ),
            "linux-x86_64": (
                "https://github.com/tombi-toml/tombi/releases/download/v1.12.11/tombi-cli-1.12.11-x86_64-unknown-linux-musl.tar.gz",
                "526c5f97d356a40d0d242b9c8c967065918f8a9d62a2a88285ca68052a51a2a3",
            ),
            "windows-amd64": (
                "https://github.com/tombi-toml/tombi/releases/download/v1.12.11/tombi-cli-1.12.11-x86_64-pc-windows-msvc.zip",
                "4b8efb030559909f8026e9b49877be899492ca8b067c9657e7470edb08dbbb4b",
            ),
        },
    ),
}

# The files under box/ that shfmt would lay out anew. The other nine are read.
AS_THEY_ARE: Mapping[str, str] = dict.fromkeys(
    (
        "box/bootstrap.sh",
        "box/system/agentspace-codex-rules",
        "box/system/agentspace-codex-settings",
        "box/system/agentspace-idle-check",
        "box/system/agentspace-patch",
        "box/system/git",
        "box/system/install.sh",
        "box/windows/agentspace-desktop",
    ),
    "It goes to hosts and changes for a mistake alone, and most of them have plants cut from them (D250 K6)",
)
# Offline and without its cache, Tombi has the schemas that are built into it, on every machine the same.
TOMBI = "{tombi}/tombi %s --offline --no-cache --error-on-warnings {files}"

# What the laptop runs. aws-age-check.py is not here: it asks its own WINDOWS, which a test sets, and pyright cannot follow.
ON_WINDOWS = {
    "check.py",
    "scripts/check-kill-by-number.py",
    "scripts/lint-powershell.py",
    "scripts/lint-rust.py",
    "scripts/live/boot-timing.py",
    "scripts/live/compare-hosts.py",
    "scripts/live/first-setup-timing.py",
    "scripts/live/boot-away-numbers.py",
    "scripts/live/boot-away.py",
    "scripts/live/kept-numbers.py",
    "scripts/live/disks-end.py",
    "scripts/live/disks_end_files.py",
    "scripts/live/new-host-times.py",
    "scripts/live/secret-places.py",
    "scripts/live/self-service.py",
    "scripts/live/self_service_copy.py",
    "scripts/live/self_service_lab.py",
    "scripts/live/several-hosts.py",
    "scripts/live/several_hosts_lab.py",
    "scripts/live/windows-fleet-host.py",
    "scripts/live/windows-fleet-run.py",
    "scripts/live/windows-fleet.py",
    "scripts/move-powershell.py",
    "scripts/sign-in-hosts.py",
    "scripts/versions.py",
    "scripts/watch-versions.py",
}
COMPILE = """import json, sys
wrong = {}
for name in sys.argv[1:]:
    try:
        compile(open(name, "rb").read(), name, "exec", dont_inherit=True)
    except SyntaxError as error:
        wrong[name] = f"{name}:{error.lineno}: {error.msg}"
print(json.dumps(wrong))"""
# A script's header, the line of a PowerShell script that gets Python by uv, and a command in a text.
PYTHON_NAMED = {
    ".py": (r'^# requires-python = "(?:>=)?([^"]*)"', r"^\$pythonVersion ?= ?'([0-9.]+)"),
    ".ps1": (r"^ *\$pythonVersion ?= ?'([0-9.]+)", r"\buv python install [^#]*?\b(3\.[0-9.]+)"),
    ".md": (r"uv run [^`]*?(?:-p |--python[ =])([0-9.]+)",),
}
PYTHON_TEST = re.compile(r"(^|/)(test[-_][^/]*|stand_in)\.py$")
EXEMPTION = re.compile(r"(?i)#\s*(noqa\b|ruff\s*:|pyright\s*:|type\s*:\s*ignore)")
FOR_A_FILE = re.compile(r"(?i)#\s*(ruff\s*:|pyright\s*:(?!\s*ignore\s*\[)|type\s*:\s*ignore|noqa\b(?!\s*:))")
EXEMPTION_WITH_REASON = re.compile(r"#\s*(noqa: [A-Z0-9, ]+[0-9]|pyright: ignore\[[^\]]+\])\s+# \S")

CHECKS: tuple[Check, ...] = (
    Check("python format", "python", "ruff format --no-cache --check --diff --config {home}/ruff.toml {files}"),
    Check("shell lint", "shell", "shellcheck --rcfile {home}/.shellcheckrc --external-sources {files}"),
    Check(
        "shell format",
        "shell",
        "shfmt --indent 2 --case-indent --diff {files}",
        AS_THEY_ARE,
    ),
    Check("yaml lint", "yaml", "yamllint --strict --config-file {home}/.yamllint.yaml {files}"),
    Check(
        "cloudformation lint",
        "yaml",
        "cfn-lint --config-file {home}/.cfnlintrc --non-zero-exit-code informational -- {files}",
        {".yamllint.yaml": "Settings, and no template"},
    ),
    Check(
        "python lint",
        "python",
        "ruff check --no-cache --quiet --output-format concise --config {home}/ruff.toml {files}",
    ),
    Check("python types", "python", python_types, whole=True),
    Check("python reads", "python", python_reads),
    Check("python versions", "every", python_versions, whole=True),
    Check("toml lint", "toml", TOMBI % "lint"),
    Check("toml format", "toml", TOMBI % "format --check --diff"),
    Check("json lint", "json", json_lint, whole=True),
    Check(
        "markdown lint",
        "markdown",
        "rumdl check --no-cache --deny-config-warnings --config {home}/.rumdl.toml {files}",
        whole=True,
    ),
    Check("markdown shown", "markdown", markdown_shown),
    Check("markdown links", "markdown", "cargo xtask anchors", whole=True),
    Check("decisions index", "markdown", "cargo xtask decisions", whole=True),
    Check("unit lint", "unit", unit_lint, only="linux", whole=True),
    # Not `cargo fmt --all`, whose one command is too long for Windows in a deep folder (#0288).
    Check("rust format", "rust", "rustfmt --check --edition 2024 {files}"),
    Check("rust lint", "rust", "python -I {home}/scripts/lint-rust.py --root .", whole=True),
    Check("powershell 5.1", "every", check_ps51, whole=True),
    Check("powershell lint", "powershell", powershell_lint),
    Check("powershell aliases", "powershell", "pwsh -NoProfile -File {home}/scripts/check-alias-names.ps1 {files}"),
    Check(
        "powershell line counts",
        "powershell",
        "pwsh -NoProfile -File {home}/scripts/test-line-checks.ps1 -Root . -Work target/line-checks-test",
        whole=True,
    ),
    Check("plants apply", "every", plants_apply, whole=True),
    Check("ends by number", "every", "python -I {home}/scripts/check-kill-by-number.py .", whole=True),
    Check(
        "aws sign-in age",
        "every",
        "python -I scripts/test-aws-age-check.py --jobs 8 ListTests SourceTests PlantedSourceTests",
        whole=True,
    ),
    Check("nvme option", "every", nvme_option, whole=True),
    Check("old names", "every", old_names, whole=True),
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
    base = os.environ.get("AGENTSPACE_DEV_TOOLS") or pathlib.Path.home() / ".local/share/agentspace-dev-tools"
    folder = pathlib.Path(base) / f"{name}-{FETCHED[name].version}"
    if not folder.is_dir():
        unpack(name, address, digest, folder)
    held = list(folder.iterdir())
    return held[0] if len(held) == 1 and held[0].is_dir() else folder


def unpack(name: str, address: str, digest: str, folder: pathlib.Path) -> None:
    """Fetches an archive, and unpacks it into a folder that is there whole or not at all."""
    try:
        with urllib.request.urlopen(address, timeout=60) as answer:  # noqa: S310  # The address is one of FETCHED, all https
            data = answer.read()
    except OSError as error:
        raise CannotRunError(f"{name} could not be fetched: {error}") from None
    if hashlib.sha256(data).hexdigest() != digest:
        raise CannotRunError(f"{name} is not what was pinned: its SHA-256 differs. Nothing of it was used")
    folder.parent.mkdir(parents=True, exist_ok=True)
    part = pathlib.Path(tempfile.mkdtemp(prefix=f".{folder.name}.", dir=folder.parent))
    if zipfile.is_zipfile(io.BytesIO(data)):
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            archive.extractall(part)  # noqa: S202  # Its SHA-256 was checked above
    else:
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            archive.extractall(part, filter="data")
    try:
        part.rename(folder)
    except OSError:  # Another check or another run was first.
        shutil.rmtree(part)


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
        words = [
            word.replace("{" + name + "}", str(fetched_folder(name))) if "{" + name + "}" in word else word
            for word in words
        ]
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
    names = kinds.get(check.kind, [])
    files = [name for name in names if not any(fnmatch.fnmatch(name, p) for p in check.skip)]
    stale = [
        f"Leaves out {p}, and no {check.kind} file is there any more"
        for p in check.skip
        if not fnmatch.filter(names, p)
    ]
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
    except Exception as error:  # noqa: BLE001  # Whatever goes wrong fails this check, and never the others
        said, state = [f"{type(error).__name__}: {error}"], "CANNOT RUN"
    return Result(check, state, time.monotonic() - began, len(files), [*said, *stale])


def main() -> int:
    """Runs the checks that were asked for, and says how each went."""
    parser = argparse.ArgumentParser(description="Runs every linter, formatter and type checker of agentspace.")
    parser.add_argument(
        "names", nargs="*", help="the first word or words of a check's name; every check when none is given"
    )
    parser.add_argument("--changed", action="store_true", help="read only the files that differ from origin/main")
    parser.add_argument("--list", action="store_true", help="say the checks and run none")
    parser.add_argument(
        "--root", type=pathlib.Path, default=HOME, help="the folder whose files are read (default: this file's)"
    )
    asked = parser.parse_args()
    if isinstance(sys.stdout, io.TextIOWrapper):  # The same on Windows, which has other line ends and fewer letters.
        sys.stdout.reconfigure(encoding="utf-8", newline="\n")  # pyright: ignore[reportUnknownMemberType]  # isinstance drops the buffer's type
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
            alone = f", on {check.only} alone" if check.only else ""
            print(f"{check.name}: {len(kinds.get(check.kind, []))} {check.kind} files{alone}")
            for pattern, why in check.skip.items():
                print(f"    Without {pattern}: {why}")
        read = {c.kind for c in CHECKS}
        unread = [name for kind, names in kinds.items() if kind not in read for name in names]
        ends = collections.Counter(pathlib.PurePosixPath(name).suffix or "no suffix" for name in unread)
        print(f"\n{len(unread)} files are of no language that a check reads: ", end="")
        print(", ".join(f"{count} {end}" for end, count in ends.most_common()))
        return 0
    began = time.monotonic()
    results: list[Result] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=os.cpu_count()) as pool:
        for future in concurrent.futures.as_completed(
            [pool.submit(run_check, c, root, kinds, changed) for c in checks]
        ):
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
