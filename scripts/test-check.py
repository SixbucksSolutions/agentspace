# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of check.py (#0670, D250 K5). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing.

    uv run scripts/test-check.py [<word> ...]        the tests whose name holds one of these words; every test when none is given

For each entry of CHECKS a small tree, or a copy of ours, is clean, and the same tree with one mistake planted in it fails for
that mistake. **An entry that is added to CHECKS MUST get its plant here**, in PLANTS, or in WHOLE when it needs all of our
files: test_every_entry_has_a_plant fails without it.

The tests run side by side, and each has a throwaway folder of its own. They fetch nothing: a tool that check.py fetches is
copied from where `uv run check.py` has put it, and its tests are skipped, and say so, when it is not there. They write nothing
outside their folders but check-test in the target folder, where Cargo builds xtask for the copies.
"""

import concurrent.futures
import functools
import hashlib
import io
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import unittest
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
CHECK = ROOT / "check.py"
TARGET = pathlib.Path(ROOT, os.environ.get("CARGO_TARGET_DIR") or "target")
TOOLS = pathlib.Path(
    os.environ.get("AGENTSPACE_DEV_TOOLS") or pathlib.Path.home() / ".local/share/agentspace-dev-tools"
)

# Words that a check of ours counts wherever they stand are put together here.
OLD_NAME = "agent" + "box"
END = "Stop-" + "Process"
OLD_SHELL = "power" + "shell"
PS51_CHECK = OLD_SHELL + " 5.1"
PS51_LIST = "scripts/windows-powershell-5.1.txt"

NVME_GUIDE = "docs/using-agentspace.md"
NVME_NOTE = (
    "From the v1.25 install, `--ephemeral-local-nvme` replaces `--fast-scratch`. "
    "Earlier installs accept only the old spelling, which also works throughout v1.25."
)

TEMPLATE = """AWSTemplateFormatVersion: "2010-09-09"
Resources:
  Topic:
    Type: AWS::SNS::Topic
    Properties:
      TopicName: one
"""
OLD_HOST = """  Host:
    Type: AWS::EC2::Instance
    Properties:
      InstanceType: m3.large
      ImageId: "{{resolve:ssm:/one}}"
"""
UNIT = """[Unit]
Description=One

[Service]
Type=oneshot
ExecStart=/usr/local/bin/one
TimeoutStartSec=20min
"""
SCHEMA = '{"$schema": "https://json-schema.org/draft/2020-12/schema", "type": "object", "required": ["a"]}'
TOMBI_SETTINGS = {name: (ROOT / name).read_text(encoding="utf-8") for name in ("tombi.toml", ".tombi-any.json")}

# A workspace of one crate. Our own, linted for two systems, would take 4 GB (#0673).
CARGO_TOML = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
RUST = {
    "Cargo.toml": '[workspace]\nmembers = ["one"]\nresolver = "3"\n\n'
    + CARGO_TOML[CARGO_TOML.index("[workspace.lints.rust]") :],
    "Cargo.lock": 'version = 4\n\n[[package]]\nname = "one"\nversion = "0.1.0"\n',
    "rust-toolchain.toml": (ROOT / "rust-toolchain.toml").read_text(encoding="utf-8"),
    "one/Cargo.toml": (
        '[package]\nname = "one"\nversion = "0.1.0"\nedition = "2024"\npublish = false\n\n[lints]\nworkspace = true\n'
    ),
    "one/src/lib.rs": "//! One.\n",
}
PYTHONS = {
    "check.py": '# requires-python = ">=3.15"\n',
    "ruff.toml": 'target-version = "py314"\n',
    "pyrightconfig.json": '{"pythonVersion": "3.14"}',
}

# For each entry its plants: the files of a clean tree, the file that is changed and what it then holds, and what the check
# MUST say.
PLANTS = {
    "shell lint": [
        ({"a.sh": "#!/bin/bash\necho one\n"}, "a.sh", "#!/bin/bash\necho one | read -r x\necho $y\n", "SC2086")
    ],
    "shell format": [
        ({"a.sh": "if true; then\n  echo one\nfi\n"}, "a.sh", "if true; then\necho one\nfi\n", "shfmt ended with 1")
    ],
    "yaml lint": [
        ({"a.yaml": "a: 1\nb: 2\n"}, "a.yaml", "a: 1\na: 2\n", "key-duplicates"),
        # A warning by yamllint's own measure.
        ({"a.yaml": "a: true\n"}, "a.yaml", "a: yes\n", "truthy"),
    ],
    "cloudformation lint": [
        ({"a.yaml": TEMPLATE}, "a.yaml", TEMPLATE.replace("TopicName", "TopicNme"), "E3002"),
        # Informational by cfn-lint's own measure.
        ({"a.yaml": TEMPLATE}, "a.yaml", TEMPLATE.replace("one", "!Join ['', [one, two]]"), "I1022"),
        # A type that us-east-1 has and us-east-2 has not.
        ({"a.yaml": TEMPLATE + OLD_HOST.replace("m3", "m5")}, "a.yaml", TEMPLATE + OLD_HOST, "in 'us-east-2'"),
    ],
    "toml lint": [
        ({**TOMBI_SETTINGS, "a.toml": "a = 1\nb = 2\n"}, "a.toml", "a = 1\na = 2\n", "duplicate key"),
        (
            {**TOMBI_SETTINGS, "rust/Cargo.toml": '[workspace]\nmembers = []\nresolver = "3"\n'},
            "rust/Cargo.toml",
            '[workspace]\nmembers = []\nresolvr = "3"\n',
            "resolvr",
        ),
    ],
    "toml format": [({**TOMBI_SETTINGS, "a.toml": "a = 1\n"}, "a.toml", "a    =    1\n", "is not formatted")],
    "json lint": [
        ({"a.json": '{"a": 1, "b": 2}'}, "a.json", '{"a": 1, "b": 2', "a.json: Expecting"),
        ({"a.json": '{"a": 1, "b": 2}'}, "a.json", '{"a": 1, "a": 2}', "Twice in one object: a"),
        ({"a.json": '{"a": 1, "b": 2}'}, "a.json", '{"a": NaN, "b": 2}', "NaN is no JSON"),
        ({"a.schema.json": SCHEMA}, "a.schema.json", SCHEMA.replace("required", "requird"), "'requird' was unexpected"),
        (
            {"docs/plans/one.json": '{"a": 1}', "schemas/plan.input.schema.json": SCHEMA},
            "docs/plans/one.json",
            "{}",
            "docs/plans/one.json: $: 'a' is a required property",
        ),
        (
            {"s/samples/one.input.case.json": '{"a": 1}', "s/one.input.schema.json": SCHEMA},
            "s/samples/one.input.case.json",
            "{}",
            "'a' is a required property",
        ),
        (
            {"s/samples/invalid/one.input.case.json": "{}", "s/one.input.schema.json": SCHEMA},
            "s/samples/invalid/one.input.case.json",
            '{"a": 1}',
            "Its schema accepts it",
        ),
        (
            {"s/samples/one.input.case.json": '{"a": 1}', "s/one.input.schema.json": SCHEMA},
            "s/samples/two.input.case.json",
            "{}",
            "s/two.input.schema.json, is not there",
        ),
    ],
    "markdown lint": [
        ({"a.md": "# One\n\n1. One\n2. Two\n"}, "a.md", "# One\n\n1. One\n3. Two\n", "MD029"),
        ({"a.md": "# One\n\n[Two](a.md)\n"}, "a.md", "# One\n\n[Two](b.md)\n", "MD057"),
    ],
    "nvme option": [
        ({NVME_GUIDE: NVME_NOTE}, NVME_GUIDE, NVME_NOTE + "\n" + NVME_NOTE, f"{NVME_GUIDE}:2: Use"),
        ({NVME_GUIDE: NVME_NOTE}, NVME_GUIDE, NVME_NOTE + " Run --fast-scratch.", f"{NVME_GUIDE}:1: Use"),
        ({NVME_GUIDE: NVME_NOTE}, NVME_GUIDE, "A guide.\n", f"{NVME_GUIDE}: Missing"),
        ({NVME_GUIDE: NVME_NOTE}, NVME_GUIDE, f"<!--\n{NVME_NOTE}\n-->", f"{NVME_GUIDE}: Missing"),
        ({NVME_GUIDE: NVME_NOTE}, "README.md", NVME_NOTE, "README.md:1: Use"),
    ],
    "markdown shown": [
        (
            {"a.md": "Written as `<date>, for you`.\n"},
            "a.md",
            "Written as <date>, for you.\n",
            "Not shown, since it reads as HTML: <date>",
        ),
        (
            {"a.md": "Seen.\n\n<!-- A note -->\n\nSeen too.\n"},
            "a.md",
            "Seen.\n\n<!-- A note\n\nNot seen any more.\n",
            "Not shown, since it reads as HTML: <!-- A note",
        ),
        ({"a.md": "**One.** Two.\n"}, "a.md", "**One. Two.\n", "`**` with no partner"),
    ],
    "unit lint": [
        (
            {"one.service": UNIT, "one": "#!/bin/sh\n"},
            "one.service",
            UNIT.replace("TimeoutStartSec", "TimeoutStrtSec"),
            "TimeoutStrtSec",
        ),
        (
            {"one.service": UNIT, "one": "#!/bin/sh\n"},
            "one.service",
            UNIT.replace("[Unit]", "[Unit]\nRequires=nowhere.service"),
            "nowhere.service",
        ),
        (
            {"one.service": UNIT, "one": "#!/bin/sh\n"},
            "one.service",
            UNIT.replace("bin/one", "bin/two"),
            "two is not executable",
        ),
    ],
    "python format": [
        ({"a.py": "a = 1\n"}, "a.py", "a  = 1\n", "ruff ended with 1"),
        # A program with no ending, known by its first line.
        (
            {"box/system/a": "#!/usr/bin/python3\na = 1\n"},
            "box/system/a",
            "#!/usr/bin/python3\na  = 1\n",
            "ruff ended with 1",
        ),
    ],
    "python lint": [
        ({"a.py": '"""One."""\n'}, "a.py", '"""One."""\n\nimport os\n', "F401"),
        # A test may assert, and a program may not.
        ({"test_a.py": '"""One."""\n\nassert 1\n'}, "a.py", '"""One."""\n\nassert 1\n', "S101"),
        # An exemption that nothing needs any more.
        ({"a.py": '"""One."""\n'}, "a.py", '"""One."""\n\nA = 1  # noqa: S110  # It was needed\n', "RUF100"),
    ],
    "python reads": [
        (
            {"a.py": "a = 1  # noqa: S110  # It is meant\n"},
            "a.py",
            "a = 1  # noqa: S110\n",
            "a.py:1: An exemption with no",
        ),
        ({"a.py": "a = '# noqa: S110'\n"}, "a.py", "a = 1  # pyright: ignore[a]\n", "a.py:1: An exemption with no"),
        ({"a.py": "a = 1\n"}, "a.py", "a = 1  # pyright:ignore[a]\n", "a.py:1: An exemption with no"),
        ({"a.py": "a = 1\n"}, "a.py", "# ruff: noqa: F401\n", "a.py:1: An exemption for a whole file"),
        ({"a.py": "a = 1\n"}, "a.py", "# pyright: basic\n", "a.py:1: An exemption for a whole file"),
        ({"a.py": "a = 1\n"}, "a.py", "a = 1  # NOQA\n", "a.py:1: An exemption for a whole file"),
        ({"a.py": "a = 1\n"}, "a.py", "a = '\\d'\n", "invalid escape sequence"),
    ],
    "python versions": [
        (
            {**PYTHONS, "a.py": PYTHONS["check.py"]},
            "a.py",
            '# requires-python = ">=3.11"\n',
            "a.py:1: It names Python 3.11",
        ),
        (
            PYTHONS,
            "check.py.md",
            "x\n`uv run --no-project --python 3.1 python a`\n",
            "check.py.md:2: It names Python 3.1,",
        ),
        (
            {**PYTHONS, "a.ps1": "$pythonVersion = '3.15'\n"},
            "a.ps1",
            "$pythonVersion='3.13'\n",
            "a.ps1:1: It names Python 3.13",
        ),
        (
            PYTHONS,
            "check.py",
            "# requires-python = \">=3.16\"\n\n$pythonVersion='3.15'\n",
            "check.py:3: It names Python 3.15",
        ),
        (
            PYTHONS,
            "pyrightconfig.json",
            '{"pythonVersion": "3.15"}',
            "is 3.15, and ruff.toml's target-version is py314",
        ),
        (PYTHONS, "a.py", '# requires-python = "==3.11.*"\n', "a.py:1: It names Python ==3.11.*,"),
        (PYTHONS, "a.ps1", "$x = & $uv python install --no-bin 3.13 2>&1\n", "a.ps1:1: It names Python 3.13,"),
        (PYTHONS, "a.md", "`uv run -p 3.13 a`\n", "a.md:1: It names Python 3.13,"),
    ],
    "rust lint": [(RUST, "one/src/lib.rs", "//! One.\n\nfn planted() {}\n", "function `planted` is never used")],
    "rust format": [({"a.rs": "fn main() {}\n"}, "a.rs", "fn  main() {}\n", "rustfmt ended with 1")],
    PS51_CHECK: [({PS51_LIST: "", "one.ps1": "pwsh"}, "one.ps1", OLD_SHELL, "one.ps1:1: Unlisted")],
    "powershell lint": [
        (
            {"a.ps1": "function Get-One { 1 }\n"},
            "a.ps1",
            "function Get-One { gci }\n",
            "a.ps1:1: PSAvoidUsingCmdletAliases",
        ),
        # A rule of our own.
        (
            {"a.ps1": "function Get-One { 1 }\n"},
            "a.ps1",
            "function Get-One($Two) { 1 }\n",
            "a.ps1:1: AgentspaceUnreadParameter",
        ),
    ],
    "powershell aliases": [({"a.ps1": "function Get-One { 1 }\n"}, "a.ps1", "function Rd { 1 }\n", "a.ps1:1")],
}

# The entries that need all of our files: what is planted in a copy of them, and what the check MUST say. The text takes
# the place of the one before it, or is added at the end of the file when that is empty.
WHOLE = {
    "decisions index": (
        "docs/decisions-index.md",
        "- [D1] **Changed by [D187], [D206].**",
        "- [D1] Changed by [D187], [D206].",
        "This entry is not in the form",
    ),
    "markdown links": ("docs/vision.md", "", "\n[One](#no-such-heading)\n", "#no-such-heading"),
    "powershell line counts": (
        "scripts/planted.ps1",
        "",
        "function Get-Planted { $lines = @(1, 2); , $lines }\nGet-Planted | Where-Object { $_ }\n",
        "scripts/planted.ps1:2",
    ),
    "plants apply": (
        "conformance/keeper/plants/patches/planted.patch",
        "",
        "diff --git a/LICENSE b/LICENSE\n--- a/LICENSE\n+++ b/LICENSE\n@@ -1 +1 @@\n-No such line\n+One\n",
        "STALE conformance/keeper/plants/patches/planted.patch",
    ),
    # A program of a host with no ending. test_types_are_read_everywhere has the other places.
    "python types": ("box/system/agentspace-answer", "", "\nPLANTED: int = 'one'\n", "box/system/agentspace-answer:"),
    "ends by number": ("scripts/planted.ps1", "", f"{END} -Id 5\n", "without -InputObject"),
    # Each of its tests that starts from a clean copy then ends at once.
    "aws sign-in age": (
        "scripts/live/aws-calls.json",
        '"ec2 create-tags"',
        '"ec2 create-taggs"',
        "'ec2 create-tags' is made by",
    ),
    "old names": ("docs/vision.md", "", f"\nThe {OLD_NAME} is gone.\n", "docs/vision.md:"),
}

# Runs check.py with some of its values changed. A path in the change is written with `/`, on Windows too.
CHANGED = """import importlib.util, sys
spec = importlib.util.spec_from_file_location("check", {path!r})
check = importlib.util.module_from_spec(spec)
sys.modules["check"] = check
spec.loader.exec_module(check)
Check, Fetched = check.Check, check.Fetched
{change}
sys.exit(check.main())
"""


@functools.cache
def python() -> str:
    """The Python of check.py's own environment, in which its tools are."""
    subprocess.run(["uv", "sync", "--quiet", "--script", str(CHECK)], check=True, stdin=subprocess.DEVNULL)
    found = subprocess.run(["uv", "python", "find", "--script", str(CHECK)], check=True, capture_output=True, text=True)
    return found.stdout.strip()


def ended(command: list[str], tools: pathlib.Path, **more: str) -> tuple[int, str]:
    """The exit code and the output of a run whose fetched tools are in `tools`."""
    done = subprocess.run(
        command,
        env=dict(os.environ, AGENTSPACE_DEV_TOOLS=str(tools), **more),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        check=False,
    )
    return done.returncode, done.stdout.decode("utf-8", "replace")


def write(root: pathlib.Path, files: dict[str, str]) -> None:
    """Writes files, each as it is, whatever the system's line ends are."""
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode())


def git(root: pathlib.Path, *words: str) -> None:
    """Runs git with no settings of this machine."""
    subprocess.run(
        ["git", "-c", "user.name=One", "-c", "user.email=one@example.com", *words],
        cwd=root,
        env=dict(os.environ, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1"),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        check=True,
    )


class Base(unittest.TestCase):
    """A throwaway folder, and check.py run on a tree in it."""

    def setUp(self) -> None:
        """Makes the folder."""
        folder = tempfile.TemporaryDirectory(prefix="check-test-", ignore_cleanup_errors=True)
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name).resolve()
        self.tools = self.folder / "tools"
        self.root = self.folder / "root"
        self.root.mkdir()

    def check(self, *words: str, **more: str) -> tuple[int, str]:
        """Runs check.py as it is on the tree."""
        more = {"CARGO_TARGET_DIR": str(self.root / "target"), **more}  # Two trees MUST NOT share one
        return ended([python(), str(CHECK), "--root", str(self.root), *words], self.tools, **more)

    def changed(self, change: str, *words: str) -> tuple[int, str]:
        """Runs check.py on the tree with a change of its values."""
        text = CHANGED.format(path=str(CHECK), change=change)
        return ended([python(), "-c", text, "--root", str(self.root), *words], self.tools)

    def says(self, result: tuple[int, str], code: int, *texts: str) -> None:
        """The run ended with `code` and said each text."""
        self.assertEqual(result[0], code, result[1][-3000:])
        for text in texts:
            self.assertIn(text, result[1])


class PlantTests(Base):
    """Each entry finds its mistake, and nothing where there is none. The tests are added below, one for each entry."""

    def test_nvme_pages_and_help(self) -> None:
        """The disk name and history stay. Check the pages, embedded help and both hosts' commands."""
        write(
            self.root,
            {
                NVME_GUIDE: f"{NVME_NOTE}\r\n\r\nUse /data/fast-scratch with --ephemeral-local-nvme.",
                "docs/runs/then.md": "--fast-scratch",
                "docs/decisions.md": "--fast-scratch",
                "docs/handoff-v1.25.md": "--fast-scratch",
            },
        )
        self.says(self.check("nvme option"), 0)
        names = (
            "docs/lease-api.md",
            "docs/on-a-windows-host.md",
            "docs/codex-on-a-host.md",
            "crates/agentspace-cli/src/help.rs",
            "box/system/agentspace",
            "box/system/agentspace-touch",
            "box/windows/agentspace.ps1",
            "box/windows/agentspace-touch.ps1",
        )
        write(self.root, dict.fromkeys(names, "Examples\n  agentspace lease create --fast-scratch"))
        write(self.root, {NVME_GUIDE: NVME_NOTE + "\nUse --FAST-SCRATCH"})
        self.says(self.check("nvme option"), 1, *(f"{name}:2: Use" for name in (*names, NVME_GUIDE)))

    def test_nvme_loosened(self) -> None:
        """The same assertion fails in a copy that skips the CLI's help."""
        help_file = "crates/agentspace-cli/src/help.rs"
        write(self.root, {NVME_GUIDE: NVME_NOTE, help_file: "  --fast-scratch"})
        expect = (1, f"{help_file}:1: Use")
        self.says(self.check("nvme option"), *expect)
        loose = self.changed(
            f"check.CHECKS = (Check('nvme option', 'every', check.nvme_option, {{{help_file!r}: 'Skipped'}}),)",
            "nvme option",
        )
        self.says(loose, 0)
        with self.assertRaises(AssertionError):
            self.says(loose, *expect)

    def test_ps51_languages(self) -> None:
        """Each form is caught in each language, including embedded code, a CMD file and a file with no suffix."""
        suffixes = (
            ".rs",
            ".ps1",
            ".psm1",
            ".psd1",
            ".cmd",
            ".bat",
            ".py",
            ".sh",
            ".toml",
            ".json",
            ".yaml",
            ".yml",
            ".md",
            ".service",
            ".timer",
            ".swap",
            ".conf",
        )
        names = ["runner", *("runner" + suffix for suffix in suffixes)]
        forms = (
            f'Command::new("{OLD_SHELL}")',
            f"{OLD_SHELL} -File run.ps1",
            f"@{OLD_SHELL.upper()}.EXE",
            f"run: {OLD_SHELL}",
            f"run: {OLD_SHELL} Get-Date",
            f"Start-Process -FilePath {OLD_SHELL}",
            f"cmd /c {OLD_SHELL}",
            f"$({OLD_SHELL} Get-Date)",
            rf"C:\Windows\System32\Windows{OLD_SHELL}\v1.0",
            "#Requires -Version 5.1",
            f"# Runs under Windows {OLD_SHELL} 5.1",
            f"# Written for {OLD_SHELL} 5.1",
        )
        clean = {
            PS51_LIST: "",
            "modern.ps1": r"& 'C:\Program Files\PowerShell\7\pwsh.exe' -File script.ps1",
            "guide.md": "PowerShell 7 and Windows PowerShell 5.1.\n\n```powershell\npwsh -File one.ps1\n```\n",
            "tool.py": 'name = "powershell-7"',
            "docs/decisions.md": f"Then `{OLD_SHELL}` ran.",
            "docs/decisions-index.md": f"Then `{OLD_SHELL}` ran.",
            "docs/runs/old.md": f"Then `{OLD_SHELL}` ran.",
            "docs/handoff-v1.20.md": f"Then `{OLD_SHELL}` ran.",
        }
        write(self.root, clean)
        self.says(self.check(PS51_CHECK), 0)
        for name in names:
            content = "\r\n".join(forms)
            if name.endswith(".md"):
                content = f"```powershell\n{content}\n```\n"
            write(self.root, {name: content})
        self.says(
            self.check(PS51_CHECK),
            1,
            *(f"{name}:{i + int(name.endswith('.md'))}: Unlisted" for name in names for i in range(1, len(forms) + 1)),
        )

    def test_ps51_more_sources(self) -> None:
        """A double-byte script, an added line of a patch, Run Command and first boot."""
        files = {
            PS51_LIST: "",
            "one.patch": "-" + OLD_SHELL + "\n+" + OLD_SHELL,
            "two.yaml": "<" + OLD_SHELL + ">",
            "three.rs": '"AWS-Run' + OLD_SHELL + 'Script"',
            "four.ps1": "#Requires -PSEdition Desktop",
            "docs/runs/active.cmd": OLD_SHELL,
        }
        write(self.root, files)
        (self.root / "five.ps1").write_bytes(OLD_SHELL.encode("utf-16"))
        result = self.check(PS51_CHECK)
        self.says(result, 1, "one.patch:2: Unlisted", "two.yaml:1:", "three.rs:1:", "four.ps1:1:", "five.ps1:1:")
        self.assertNotIn("one.patch:1:", result[1])
        self.assertIn("docs/runs/active.cmd:1: Unlisted", result[1])

    def test_ps51_list(self) -> None:
        """A second identical use, a changed use, a stale exemption or a duplicate fails independently."""
        source = f"{OLD_SHELL} -File one.ps1"
        key = f"demo.cmd:{hashlib.sha256(source.encode()).hexdigest()[:16]}:1"
        row = f"{key}  The first boot has no other shell.\n"
        write(self.root, {PS51_LIST: row, "demo.cmd": "\n  " + source + "\r\n"})
        self.says(self.check(PS51_CHECK), 0)
        write(self.root, {"demo.cmd": source + "\n" + source})
        self.says(self.check(PS51_CHECK), 1, "demo.cmd:2: Unlisted")
        write(self.root, {"demo.cmd": source.replace("one", "two")})
        self.says(self.check(PS51_CHECK), 1, "demo.cmd:1: Unlisted", f"{PS51_LIST}:1: Stale")
        write(self.root, {"demo.cmd": "pwsh -File one.ps1"})
        self.says(self.check(PS51_CHECK), 1, f"{PS51_LIST}:1: Stale")
        write(self.root, {"demo.cmd": source, PS51_LIST: row * 2})
        self.says(self.check(PS51_CHECK), 1, f"{PS51_LIST}:2: Duplicate")
        write(self.root, {PS51_LIST: key + "  \n"})
        self.says(self.check(PS51_CHECK), 1, f"{PS51_LIST}:1: Expected")

    def test_ps51_loosened(self) -> None:
        """The same test that catches a folder fails when the check only sees an executable."""
        write(self.root, {PS51_LIST: "", "probe.md": f"Run `Windows{OLD_SHELL}\\v1.0`."})
        expect = (1, "probe.md:1: Unlisted")
        self.says(self.check(PS51_CHECK), *expect)
        loose = self.changed("import re; check.PS51_NAME = re.compile(r'PowerShell\\.exe', re.I)", PS51_CHECK)
        self.says(loose, 0)
        with self.assertRaises(AssertionError):
            self.says(loose, *expect)

    def test_every_entry_has_a_plant(self) -> None:
        """An entry without one would never have been seen to fail."""
        code, said = self.changed("print(*[c.name for c in check.CHECKS], sep='\\n'); sys.exit(0)")
        self.assertEqual(code, 0, said)
        self.assertEqual(sorted(said.splitlines()), sorted([*PLANTS, *WHOLE]))

    def finds(self, entry: str) -> None:
        """Each plant of an entry."""
        if entry == "unit lint" and sys.platform != "linux":
            self.skipTest("Its tool exists for linux alone")
        tool = "tombi" if entry.startswith("toml") else "PSScriptAnalyzer" if entry == "powershell lint" else ""
        if tool:
            there = sorted(TOOLS.glob(f"{tool}-*"))
            if not there:
                self.skipTest(
                    f"{tool} is not on this machine. `uv run check.py {entry.split(maxsplit=1)[0]}` fetches it"
                )
            for folder in there:
                shutil.copytree(folder, self.tools / folder.name)
        for files, name, planted, text in PLANTS[entry]:
            shutil.rmtree(self.root)
            write(self.root, files)
            self.says(self.check(entry), 0, f"  {entry}, ")
            write(self.root, {name: planted})
            self.says(self.check(entry), 1, "FAIL ", text)


for each in PLANTS:
    setattr(PlantTests, f"test_{each.replace(' ', '_')}", functools.partialmethod(PlantTests.finds, each))


class WholeTests(Base):
    """The entries that read all of our files, on a copy of them."""

    def copy(self) -> None:
        """A copy of what git knows or would add here, in a repository of its own."""
        said = subprocess.run(
            ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
            cwd=ROOT,
            capture_output=True,
            check=True,
        )
        for name in said.stdout.decode().split("\0"):
            if name and (ROOT / name).is_file():
                (self.root / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy(ROOT / name, self.root / name)
        git(self.root, "init", "--quiet")
        git(self.root, "add", "--all")
        for folder in TOOLS.glob("pyright-*"):  # Else it is fetched anew
            shutil.copytree(folder, self.tools / folder.name)

    def run_whole(self) -> tuple[int, str]:
        """Runs the entries of WHOLE."""
        return self.check(*WHOLE, CARGO_TARGET_DIR=str(TARGET / "check-test"))

    def test_our_files_are_clean(self) -> None:
        """The copy with nothing planted."""
        self.copy()
        self.says(self.run_whole(), 0, f"\n{len(WHOLE)} passed, 0 failed")

    def test_each_finds_its_mistake(self) -> None:
        """One copy holds every plant, and each entry says its own."""
        self.copy()
        for name, old, new, _ in WHOLE.values():
            path = self.root / name
            before = path.read_bytes().decode() if path.exists() else ""
            if old:
                self.assertEqual(before.count(old), 1, f"The text to change is not in {name} once")
            write(self.root, {name: before.replace(old, new) if old else before + new})
        git(self.root, "add", "--all")
        code, said = self.run_whole()
        self.assertEqual(code, 1, said[-3000:])
        # What each entry said, by its name.
        parts = dict(re.findall(r"^FAIL +[\d.]+s  (.+), \d+ files\n((?: {4}.*\n)*)", said, re.MULTILINE))
        for entry, (_, _, _, text) in WHOLE.items():
            with self.subTest(entry):
                self.assertIn(entry, parts, said[-3000:])
                self.assertIn(text, parts[entry])

    def test_types_are_read_everywhere(self) -> None:
        """A place that pyright passes over in silence would pass."""
        self.copy()
        wrong = "\nPLANTED: int = 'one'\n"
        write(self.root, {"tools/new.py": f'"""One."""\n{wrong}'})
        git(self.root, "add", "--all")
        said = self.check("python types")
        self.says(said, 1, "FAIL ", "tools/new.py: A program that is not on", "`include` leaves some out")
        shutil.rmtree(self.root / "tools")
        for name, old, new in (
            (".claude/skills/language-servers/hook.py", "", wrong),
            # For Windows alone, which pyright does not look at when it reads for Linux.
            ("scripts/live/windows-fleet-host.py", "        k = kernel()\n", "        k = kernel() + no_such_name\n"),
        ):
            before = (self.root / name).read_bytes().decode()
            self.assertEqual(before.count(old), 1 if old else len(before) + 1, name)
            write(self.root, {name: before.replace(old, new) if old else before + new})
        self.says(self.check("python types"), 1, "hook.py:", "windows-fleet-host.py:", "no_such_name")
        settings = self.root / "pyrightconfig.json"
        write(self.root, {"pyrightconfig.json": settings.read_text().replace("typeCheckingMode", "typeCheckinMode")})
        self.says(self.check("python types"), 2, "CANNOT RUN", "typeCheckinMode")


class FrameTests(Base):
    """What check.py does around its checks."""

    # An entry that gives the names of the files it got.
    TELL = "lambda root, files: ['Got ' + ' '.join(files)]"
    # A fetched tool: a Python program that ends with 1 for each file with the word `bad` in it.
    TOOL = "import sys\nbad = [n for n in sys.argv[1:] if 'bad' in open(n).read()]\nprint('Bad:', *bad)\nsys.exit(bool(bad))\n"

    def setUp(self) -> None:
        """Two clean files."""
        super().setUp()
        write(self.root, {"a.toml": "a = 1\n", "b.toml": "b = 1\n"})

    def archive(self, *, inner: str = "", tar: bool = False) -> tuple[pathlib.Path, str]:
        """An archive with the tool in it, and its SHA-256."""
        path = self.folder / "tool.archive"
        data = self.TOOL.encode()
        if tar:
            with tarfile.open(path, "w:gz") as made:
                entry = tarfile.TarInfo(f"{inner}tool.py")
                entry.size = len(data)
                made.addfile(entry, io.BytesIO(data))
        else:
            with zipfile.ZipFile(path, "w") as made:
                made.writestr(f"{inner}tool.py", data)
        return path, hashlib.sha256(path.read_bytes()).hexdigest()

    def fetched(self, path: pathlib.Path, digest: str, *names: str, system: str = "any") -> str:
        """The change that has checks by a fetched tool alone."""
        entries = "".join(
            f"Check({name!r}, 'toml', 'python {{tool}}/tool.py {{files}}'), " for name in names or ("one",)
        )
        tool = f"Fetched('1.2', {{{system!r}: ({path.as_uri()!r}, {digest!r})}})"
        return f"check.FETCHED = {{'tool': {tool}}}\ncheck.CHECKS = ({entries})"

    def test_a_fetched_tool(self) -> None:
        """It is unpacked as it is, runs, and is fetched once. Its folder is what the archive holds, or its one folder."""
        for inner, tar in (("", False), ("tool-1.2-linux/", False), ("tool-1.2-linux/", True)):
            with self.subTest(inner=inner, tar=tar):
                shutil.rmtree(self.tools, ignore_errors=True)
                path, digest = self.archive(inner=inner, tar=tar)
                change = self.fetched(path, digest, "one", "two", "three")
                self.says(self.changed(change), 0, "\n3 passed")
                self.assertEqual([p.name for p in self.tools.iterdir()], ["tool-1.2"])
                self.assertTrue((self.tools / "tool-1.2" / inner / "tool.py").is_file())
                path.unlink()
                write(self.root, {"b.toml": "b = 'bad'\n"})
                self.says(self.changed(change), 1, "Bad: b.toml", "python ended with 1", "\n0 passed, 3 failed")
                write(self.root, {"b.toml": "b = 1\n"})

    def test_a_wrong_digest(self) -> None:
        """Nothing is unpacked, and nothing runs."""
        path, _ = self.archive()
        self.says(
            self.changed(self.fetched(path, "0" * 64)), 2, "CANNOT RUN", "its SHA-256 differs. Nothing of it was used"
        )
        self.assertFalse(self.tools.exists())

    def test_a_tool_that_is_not_to_be_had(self) -> None:
        """Not at its address, not for this system, and not on this machine."""
        path, digest = self.archive()
        path.unlink()
        self.says(self.changed(self.fetched(path, digest)), 2, "CANNOT RUN", "tool could not be fetched")
        self.says(
            self.changed(self.fetched(path, digest, system="none-none")), 2, "CANNOT RUN", "tool is not pinned for"
        )
        change = "check.CHECKS = (Check('one', 'toml', 'no-such-tool {files}'), Check('two', 'toml', lambda root, files: []))"
        self.says(
            self.changed(change), 2, "no-such-tool is not on this machine", "\n1 passed, 0 failed, 1 could not run"
        )

    def test_a_check_that_breaks_harms_no_other(self) -> None:
        """What goes wrong in one is that one's alone, and is no pass."""
        change = "check.CHECKS = (Check('one', 'toml', lambda root, files: 1 // 0), Check('two', 'toml', lambda root, files: []))"
        self.says(self.changed(change), 2, "ZeroDivisionError", "\n1 passed, 0 failed, 1 could not run")

    def test_nothing_to_read_is_no_pass(self) -> None:
        """No file of a check's language, and no check of a name."""
        self.says(self.check("yaml lint"), 2, "CANNOT RUN", "There is no yaml file to read")
        self.says(self.check("nothing"), 2, "No check begins with: nothing")

    def test_git_that_fails(self) -> None:
        """A folder that says it is a repository, and is none."""
        write(self.root, {".git": "gitdir: nowhere\n"})
        self.says(self.check(), 2, "Nothing was checked: git ls-files ended with")

    def test_another_system(self) -> None:
        """It is told and fails nothing."""
        change = "check.CHECKS = (Check('one', 'toml', 'no-such-tool', only='plan9'),)"
        self.says(self.changed(change), 0, "Not run", "Its tool exists for plan9 alone", "1 not run")

    def test_a_pattern_that_fits_nothing_any_more(self) -> None:
        """It is told, and one that fits a file is not."""
        change = "check.CHECKS = (Check('one', 'toml', {}, {{{!r}: 'Why'}}),)"
        said = self.changed(change.format("lambda root, files: []", "gone/*"))
        self.says(said, 0, "Leaves out gone/*, and no toml file is there any more")
        said = self.changed(change.format(self.TELL, "a.*"))
        self.says(said, 1, "Got b.toml")
        self.assertNotIn("any more", said[1])

    def test_a_long_list_goes_in_parts(self) -> None:
        """Each file is read once, and no part is longer than it may be."""
        names = [f"file-{number:03}.toml" for number in range(40)]
        shutil.rmtree(self.root)
        write(self.root, dict.fromkeys(names, "a = 'bad'\n"))
        path, digest = self.archive()
        code, said = self.changed(self.fetched(path, digest) + "\ncheck.MOST_TEXT = 200")
        self.assertEqual(code, 1, said)
        parts = [line.split("Bad: ")[1] for line in said.splitlines() if "Bad: " in line]
        self.assertGreater(len(parts), 3)
        self.assertLessEqual(max(map(len, parts)), 200)
        self.assertEqual([name for part in parts for name in part.split()], names)

    def test_changed(self) -> None:
        """What differs from origin/main, or is new, is read, and every file where the entry sees a project."""
        git(self.root, "init", "--quiet")
        git(self.root, "add", "--all")
        git(self.root, "commit", "--quiet", "--message", "One")
        git(self.root, "update-ref", "refs/remotes/origin/main", "HEAD")
        change = f"check.CHECKS = (Check('some', 'toml', {self.TELL}), Check('whole', 'toml', {self.TELL}, whole=True))"
        self.says(
            self.changed(change, "--changed"),
            0,
            "None of its files changed",
            "2 not run",
            "MUST NOT stand for the whole run",
        )
        write(self.root, {"b.toml": "b = 2\n", "c.toml": "c = 1\n", "d.md": "One\n"})
        self.says(self.changed(change, "--changed", "some"), 1, "Got b.toml c.toml\n")
        self.says(self.changed(change, "--changed", "whole"), 1, "Got a.toml b.toml c.toml\n")
        git(self.root, "add", "--all")
        git(self.root, "commit", "--quiet", "--message", "Two")
        self.says(self.changed(change, "--changed", "some"), 1, "Got b.toml c.toml\n")
        self.says(self.changed(change, "some"), 1, "Got a.toml b.toml c.toml\n")

    def test_a_file_with_no_suffix(self) -> None:
        """Its first line says its language."""
        write(
            self.root,
            {"one": "#!/usr/bin/env bash\n", "two": "#!/bin/sh\n", "three": "#!/usr/bin/python3 -I\n", "four": "sh\n"},
        )
        change = f"check.CHECKS = (Check('sh', 'shell', {self.TELL}), Check('py', 'python', {self.TELL}))"
        self.says(self.changed(change), 1, "Got one two\n", "Got three\n")


def main() -> int:
    """Runs the tests side by side, the slow ones first."""
    began = time.monotonic()
    load = unittest.defaultTestLoader
    found = [part(name) for part in (PlantTests, WholeTests, FrameTests) for name in load.getTestCaseNames(part)]
    asked = [test for test in found if not sys.argv[1:] or any(word in test.id() for word in sys.argv[1:])]
    if not asked:
        print("No test has such a name")
        return 2
    python()

    def run(test: unittest.TestCase) -> unittest.TestResult:
        result = unittest.TestResult()
        test.run(result)
        return result

    bad = skipped = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        waiting = {pool.submit(run, test): test for test in sorted(asked, key=lambda test: "Whole" not in test.id())}
        for future in concurrent.futures.as_completed(waiting):
            result, name = future.result(), waiting[future].id().removeprefix("__main__.")
            wrong = [text for _, text in [*result.failures, *result.errors]]
            bad += bool(wrong)
            skipped += bool(result.skipped)
            print(
                f"{'FAIL' if wrong else 'Skip' if result.skipped else 'Pass'}  {name}",
                *[why for _, why in result.skipped],
                flush=True,
            )
            for text in wrong:
                print(text)
    print(
        f"{len(asked) - bad - skipped} passed, {bad} failed, {skipped} skipped, in {time.monotonic() - began:.0f} seconds"
    )
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
