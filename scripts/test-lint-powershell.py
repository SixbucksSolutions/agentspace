# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of scripts/lint-powershell.py, its settings and its rules (#0667, D250).

RFC 2119 keywords; the capitals are load-bearing.

    uv run scripts/test-lint-powershell.py --module <folder of PSScriptAnalyzer 1.25.0> [-v] [<test> ...]

Each test writes files of its own into a throwaway folder. No file that is linted here is ever run. The one other program
that is started, but for the linter, is a stand-in for pwsh that this file writes, and it is ended by the object that holds it.
"""

import argparse
import importlib.util
import pathlib
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from typing import Any

sys.dont_write_bytecode = True

SCRIPTS = pathlib.Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("lint_powershell", SCRIPTS / "lint-powershell.py")
assert SPEC and SPEC.loader
lint = importlib.util.module_from_spec(SPEC)
sys.modules["lint_powershell"] = lint
SPEC.loader.exec_module(lint)

MODULE = pathlib.Path()

UNREAD, NEVER_NULL, SILENCED = "AgentspaceUnreadParameter", "AgentspaceStringNeverNull", "AgentspaceSilencedRead"
UNSET, REASON = "AgentspaceUnsetVariable", "AgentspaceExemptionReason"


def exempt(rule: str, reason: str = "Justification = 'A test'") -> str:
    """An exemption, as a script writes it."""
    return f"[Diagnostics.CodeAnalysis.SuppressMessageAttribute('{rule}', ''{', ' if reason else ''}{reason})]"


# A name: the file, its text, and each find that it MUST give, as a line and a rule. A right form gives none.
PLANTS: dict[str, tuple[str, str, list[tuple[int, str]]]] = {
    # ---- Our own rules
    "a parameter that nothing reads": ("a/unread.ps1", "function Get-A([string]$One, $Two) { $One }\n", [(1, UNREAD)]),
    "the same in a param block": (
        "a/unread-block.ps1",
        "function Get-A {\n  param($One,\n    $Two)\n  $One\n}\n",
        [(3, UNREAD)],
    ),
    "read in a nested block": (
        "a/read-nested.ps1",
        "function Get-A($One) { 1..3 | ForEach-Object { $_ + $One } }\n",
        [],
    ),
    "read in a text": ("a/read-text.ps1", 'function Get-A($One) { "It is $One" }\n', []),
    "read by a splat": ("a/read-splat.ps1", "function Get-A($One) { Get-Date @One }\n", []),
    "read by another's default": ("a/read-default.ps1", "function Get-A($One, $Two = $One) { $Two }\n", []),
    "taken from $PSBoundParameters": ("a/bound.ps1", "function Get-A($One) { $PSBoundParameters.Keys }\n", []),
    "taken from $MyInvocation": ("a/invocation.ps1", "function Get-A($One) { $MyInvocation.Line }\n", []),
    "a method's parameter": ("a/method.ps1", "class A { [int] Get([int]$One) { return 1 } }\n[A]::new()\n", []),
    "a [string] compared with $null": (
        "a/null.ps1",
        "function Get-A([string]$One) { if ($null -eq $One) { 1 } }\n",
        [(1, NEVER_NULL)],
    ),
    "the same for a script": (
        "a/null-script.ps1",
        "param([string]$One = $null)\nif ($null -ne $One) { 1 }\n",
        [(2, NEVER_NULL)],
    ),
    "a parameter without a type": ("a/null-any.ps1", "function Get-A($One) { if ($null -eq $One) { 1 } }\n", []),
    "a [string] compared with a text": (
        "a/null-text.ps1",
        "function Get-A([string]$One) { if ('' -eq $One) { 1 } }\n",
        [],
    ),
    "another function's variable": (
        "a/null-other.ps1",
        "function Get-A([string]$One) { $One }\nfunction Get-B { $One = Get-Date; if ($null -eq $One) { 1 } }\n",
        [],
    ),
    "a variable that nothing sets": ("a/unset.ps1", "$One = 1\n$One + $Onee\n", [(2, UNSET)]),
    "a question mark behind a name in a text": (
        "a/unset-text.ps1",
        '$One = 1\n"/a/$One?view=1"\n',
        [(1, "PSUseDeclaredVarsMoreThanAssignments"), (2, UNSET)],
    ),
    "each way to set one": (
        "a/set.ps1",
        (
            "param($A)\n$B, $C = 1, 2\nforeach ($D in $A) { $D }\nGet-Date -ErrorVariable E -OutVariable +F | Out-Null\n"
            "Set-Variable -Name G -Value 1\nNew-Variable H 1\n$null = [int]::TryParse('1', [ref]$I)\n$B + $C\n$E, $F, $G, $H, $I, $env:PATH\n"
        ),
        [],
    ),
    "set in a script that it dot-sources": (
        "b/user.ps1",
        ". (Join-Path $PSScriptRoot 'shared-common.ps1')\n$FromUser = 1\n$FromShared\n",
        [(2, "PSUseDeclaredVarsMoreThanAssignments")],
    ),
    "a shared script, set by its user": (
        "b/shared-common.ps1",
        "$FromShared = 1\n$FromUser\n",
        [(1, "PSUseDeclaredVarsMoreThanAssignments")],
    ),
    "dot-sourced by a variable": (
        "b/user-by-name.ps1",
        "param($Common = (Join-Path $PSScriptRoot 'shared-common.ps1'))\n. $Common\n$FromShared\n",
        [],
    ),
    "not dot-sourced": ("b/stranger.ps1", "$FromShared\n", [(1, UNSET)]),
    "set in a script that it takes a piece of": (
        "b/taker.ps1",
        ". ([scriptblock]::Create((Get-Piece 'taken.ps1' 'FromTaken')))\n$FromTaken\n$FromTaker = 1\n$FromTaker\n",
        [],
    ),
    "that script does not know its taker": ("b/taken.ps1", "$FromTaken = 1\n$FromTaken\n$FromTaker\n", [(3, UNSET)]),
    # ---- A silenced command
    "silenced, and kept": (
        "box/windows/silent-kept.ps1",
        "$a = Get-Item 'x' -ErrorAction SilentlyContinue\n$a\n",
        [(1, SILENCED)],
    ),
    "silenced by -EA": ("box/windows/silent-ea.ps1", "$a = Get-Item 'x' -EA Ignore\n$a\n", [(1, SILENCED)]),
    "silenced with a colon": (
        "box/windows/silent-colon.ps1",
        "$a = Get-Item 'x' -ErrorAction:Ignore\n$a\n",
        [(1, SILENCED)],
    ),
    "silenced, and counted": (
        "box/windows/silent-count.ps1",
        "if (@(Get-Process 'x' -ErrorAction Ignore).Count -gt 0) { 1 }\n",
        [(1, SILENCED)],
    ),
    "silenced, and asked": (
        "box/windows/silent-if.ps1",
        "if (Get-Process 'x' -ErrorAction Ignore) { 1 }\n",
        [(1, SILENCED)],
    ),
    "silenced, and piped on": (
        "box/windows/silent-pipe.ps1",
        "Get-Process 'x' -ErrorAction Ignore | ForEach-Object { $_.Id }\n",
        [(1, SILENCED)],
    ),
    "silenced, and given back": (
        "box/windows/silent-back.ps1",
        "function Get-A { Get-Item 'x' -ErrorAction Ignore }\n",
        [(1, SILENCED)],
    ),
    "silenced, and thrown away": (
        "box/windows/silent-away.ps1",
        "Remove-Item 'x' -ErrorAction Ignore\nNew-Item 'x' -ErrorAction Ignore | Out-Null\n$null = Get-Item 'x' -ErrorAction Ignore\n[void](Get-Item 'x' -ErrorAction Ignore)\n",
        [],
    ),
    "silenced, with a reason above": (
        "box/windows/silent-above.ps1",
        "# None is right: the caller asks again.\n$a = Get-Item 'x' -ErrorAction Ignore\n$a\n",
        [],
    ),
    "silenced, with a reason on its line": (
        "box/windows/silent-beside.ps1",
        "$a = Get-Item 'x' -ErrorAction Ignore # None is right.\n$a\n",
        [],
    ),
    "a comment two lines above": (
        "box/windows/silent-far.ps1",
        "# Something else.\n$b = 1\n$a = Get-Item 'x' -ErrorAction Ignore\n$a + $b\n",
        [(3, SILENCED)],
    ),
    "a comment behind the line above": (
        "box/windows/silent-behind.ps1",
        "$b = 1 # Of b.\n$a = Get-Item 'x' -ErrorAction Ignore\n$a + $b\n",
        [(2, SILENCED)],
    ),
    "silenced, with -ErrorVariable": (
        "box/windows/silent-variable.ps1",
        "$a = Get-Item 'x' -ErrorAction Ignore -ErrorVariable no\nif ($no) { throw }\n$a\n",
        [],
    ),
    "silenced, with $? after it": (
        "box/windows/silent-asked.ps1",
        "$a = Get-Item 'x' -ErrorAction Ignore\nif (-not $?) { throw }\n$a\n",
        [],
    ),
    "not silenced": ("box/windows/loud.ps1", "$a = Get-Item 'x' -ErrorAction Stop\n$a\n", []),
    "silenced in a test": ("box/windows/tests/silent.ps1", "$a = Get-Item 'x' -ErrorAction Ignore\n$a\n", []),
    "silenced elsewhere": ("a/silent.ps1", "$a = Get-Item 'x' -ErrorAction Ignore\n$a\n", []),
    # ---- Exemptions
    "exempt from a rule of the linter": (
        "a/exempt.ps1",
        f"function Get-A {{\n  {exempt('PSUseDeclaredVarsMoreThanAssignments')}\n  param()\n  $a = 1\n}}\n",
        [],
    ),
    "exempt from our own": (
        "box/windows/exempt-own.ps1",
        (
            f"function Get-A {{\n  {exempt(UNREAD)}\n  {exempt(NEVER_NULL)}\n  {exempt(SILENCED)}\n  {exempt(UNSET)}\n  param($One, [string]$Two)\n"
            "  $a = Get-Item 'x' -ErrorAction Ignore\n  if ($null -eq $Two) { $a + $Nowhere }\n}\n$Nowhere\n"
        ),
        [(10, UNSET)],
    ),
    "a script's own exemption": ("a/exempt-script.ps1", f"{exempt(UNSET)}\nparam()\n$Nowhere\n", []),
    "a bare exemption": (
        "a/bare.ps1",
        f"function Get-A {{\n  {exempt(UNREAD, '')}\n  param($One)\n  1\n}}\n",
        [(2, REASON)],
    ),
    "an exemption with an empty reason": (
        "a/empty.ps1",
        f"""function Get-A {{\n  {exempt(UNREAD, "Justification = ' '")}\n  param($One)\n  1\n}}\n""",
        [(2, REASON)],
    ),
    # ---- The linter's rules that found something, and what the settings say of them
    "set and never read": (
        "a/PSUseDeclaredVars.ps1",
        "function Get-A { $before = 1 }\n",
        [(1, "PSUseDeclaredVarsMoreThanAssignments")],
    ),
    "letters without a mark": ("a/letters.ps1", "# Zürich\n1\n", [(1, "PSUseBOMForUnicodeEncodedFile")]),
    "a command's name taken": (
        "a/taken-name.ps1",
        "function Get-Alias { 1 }\n",
        [(1, "PSAvoidOverwritingBuiltInCmdlets")],
    ),
    "a plain secret": (
        "a/plain.ps1",
        "ConvertTo-SecureString 'x' -AsPlainText -Force\n",
        [(1, "PSAvoidUsingConvertToSecureStringWithPlainText")],
    ),
    "an alias": ("a/alias.ps1", "gci\n", [(1, "PSAvoidUsingCmdletAliases")]),
    "$null on the right": (
        "a/right.ps1",
        "$a = @(1)\nif ($a -eq $null) { 1 }\n",
        [(2, "PSPossibleIncorrectComparisonWithNull")],
    ),
    "Invoke-Expression": ("a/expression.ps1", "Invoke-Expression '1'\n", [(1, "PSAvoidUsingInvokeExpression")]),
    "a file whose name is a pattern": ("a/one[1].ps1", "gci\n", [(1, "PSAvoidUsingCmdletAliases")]),
    "a space at a line's end": ("a/space.ps1", "1 \n", [(1, "PSAvoidTrailingWhitespace")]),
    "a global variable": (
        "scripts/global.ps1",
        "$global:a = 1\n$global:a\n",
        [(1, "PSAvoidGlobalVars"), (2, "PSAvoidGlobalVars")],
    ),
    "a global variable of a test": ("conformance/x/global.ps1", "$global:a = 1\n$global:a\n", []),
    "a test's, by its name": ("scripts/test-global.ps1", "$global:a = 1\n$global:a\n", []),
    "7's words in a script for 5.1": (
        "box/windows/powershell-7.ps1",
        "$a = 1 ?? 2\n$a | ConvertFrom-Json -Depth 2\n",
        [(1, "PSUseCompatibleSyntax"), (2, "PSUseCompatibleCommands")],
    ),
    "7's words elsewhere": ("box/windows/agentspace-x.ps1", "$a = 1 ?? 2\n$a | ConvertFrom-Json -Depth 2\n", []),
    "no PowerShell at all": ("a/broken.ps1", "function Get-A {\n", [(1, "MissingEndCurlyBrace")]),
    "what is off": ("a/off.ps1", 'function Do-As([string]$x) { try { Write-Host "a" } catch { } ; $x }\nDo-As 1\n', []),
}

# It acts as pwsh does for the runner. What it does with a file is in the file's name, and it counts each time in the folder.
STAND_IN = """
import json, pathlib, sys, time
print("a line that is no answer", flush=True)
if pathlib.Path(__file__).with_name("no-start").exists():
    sys.exit("the linter's folder is broken")
print(json.dumps({"ready": True}), flush=True)
for line in sys.stdin:
    job = json.loads(line)
    path = pathlib.Path(job["path"])
    count = path.with_suffix(".count")
    times = int(count.read_text()) if count.exists() else 0
    count.write_text(str(times + 1))
    how = path.stem.split("-")
    bad = times < {"once": 1, "twice": 2, "always": 99}.get(how[-1], 0)
    if bad and how[0] == "stand":
        time.sleep(600)
    if bad and how[0] == "end":
        sys.exit(3)
    crash = "Object reference not set" if bad else ""
    names = None if crash else {"set": [], "used": [], "dots": [], "takes": [], "exempt": []}
    print(json.dumps({"name": job["name"], "finds": [[1, "Rule", "Read"]] if job["lint"] and not crash else [], "crash": crash, "names": names}), flush=True)
"""


def write(folder: pathlib.Path, files: dict[str, str]) -> None:
    """Writes each file as it is given, on every system."""
    for name, text in files.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode("utf-8"))


class Folder(unittest.TestCase):
    """A test with a throwaway folder."""

    def setUp(self) -> None:
        """Makes the folder."""
        self.root = pathlib.Path(tempfile.mkdtemp(prefix="lint-powershell-"))
        self.addCleanup(shutil.rmtree, self.root)


class RuleTests(Folder):
    """What the real linter says of each plant."""

    def test_each_plant(self) -> None:
        """Each wrong form is found at its line, and each right form gives nothing."""
        write(self.root, {file: text for file, text, _ in PLANTS.values()})
        self.assertEqual(len(PLANTS), len({file for file, _, _ in PLANTS.values()}), "Two plants have one file")
        report = lint.run(self.root, lint.every_script(self.root), MODULE)
        self.assertEqual(report.files, len(PLANTS))
        for name, (file, _, wanted) in PLANTS.items():
            with self.subTest(name):
                said = [line.split(": ", 2) for line in report.lines if line.startswith(file + ":")]
                self.assertEqual([(int(place.rsplit(":", 1)[1]), rule) for place, rule, _ in said], wanted, said)

    def test_a_file_alone(self) -> None:
        """One file that is asked for gives its own finds alone, and still knows what it dot-sources."""
        write(self.root, {file: text for file, text, _ in PLANTS.values() if file.startswith("b/")})
        lines = lint.problems(self.root, ["b/user.ps1"], MODULE)
        self.assertEqual([line.split(": ")[1] for line in lines], ["PSUseDeclaredVarsMoreThanAssignments"], lines)

    def lint_with_rules(self, old: str, new: str) -> list[str]:
        """The finds of one file, by a copy of our rules with a fault planted in it."""
        write(self.root, {"a.ps1": "'Planted'\n"})
        copy = self.root / "lint"
        shutil.copytree(lint.LINT, copy, dirs_exist_ok=True)
        rules = copy / "rules.psm1"
        text = rules.read_text(encoding="utf-8")
        self.assertEqual(text.count(old), 1)
        rules.write_text(text.replace(old, new), encoding="utf-8")
        real, lint.LINT = lint.LINT, copy  # pyright: ignore[reportAttributeAccessIssue]  # The module's own, put aside
        try:
            return lint.problems(self.root, ["a.ps1"], MODULE)
        finally:
            lint.LINT = real  # pyright: ignore[reportAttributeAccessIssue]  # And put back

    def test_rules_that_do_not_load(self) -> None:
        """Our rules with a mistake in them that the linter passes over in silence are no clean run."""
        exported = "Export-ModuleMember -Function Measure-AgentspaceRule"
        for name, new in {"a mistake": exported + "\n}", "another name": exported + "s"}.items():
            with (
                self.subTest(name),
                self.assertRaisesRegex(lint.CannotRunError, "did not start.*AgentspaceUnreadParameter did not find"),
            ):
                self.lint_with_rules(exported, new)

    def test_a_rule_that_fails(self) -> None:
        """A rule of our own that throws is no clean file."""
        old = "  $file = $TestToken[0].Extent.File\n"
        lines = self.lint_with_rules(
            old, old + "  if ($TestToken[0].Text -eq \"'Planted'\") { throw 'A planted fault' }\n"
        )
        self.assertEqual(len(lines), 1, lines)
        self.assertIn("NoAnswer", lines[0])
        self.assertIn("A planted fault", lines[0])


class RunnerTests(Folder):
    """What the runner does when its processes fail, shown with a stand-in for pwsh."""

    def setUp(self) -> None:
        """Writes the stand-in, and keeps each process that the runner starts."""
        super().setUp()
        write(self.root, {"tool/pwsh.py": STAND_IN, "tool/PSScriptAnalyzer.psd1": "@{\nModuleVersion = '1.25.0'\n}\n"})
        self.started: list[subprocess.Popen[Any]] = []  # Any: bytes or text
        real = subprocess.Popen

        def keep(*words: Any, **options: Any) -> subprocess.Popen[Any]:  # Any: whatever Popen takes
            self.started.append(real(*words, **options))
            return self.started[-1]

        lint.subprocess.Popen = keep
        self.addCleanup(setattr, lint.subprocess, "Popen", real)

    def run_over(self, *names: str, patience: float = 5.0) -> tuple[Any, dict[str, int]]:  # Any: the module's report
        """Runs over empty files of these names, and gives the report and how often each was read."""
        write(self.root, {f"f/{name}.ps1": "" for name in names})
        files = [f"f/{name}.ps1" for name in names]
        report = lint.run(
            self.root / ".", files, self.root / "tool", [sys.executable, str(self.root / "tool" / "pwsh.py")], patience
        )
        counts = {name: int((self.root / f"f/{name}.count").read_text()) for name in names}
        for process in self.started:
            self.assertIsNotNone(process.poll(), "A process was left")
        return report, counts

    def test_all_is_well(self) -> None:
        """Each file is read once."""
        report, counts = self.run_over("a", "b", "c")
        self.assertEqual((report.files, len(report.lines), report.again), (3, 3, {}))
        self.assertEqual(set(counts.values()), {1})

    def test_a_crash(self) -> None:
        """A file that failed once or twice is read again, and its finds are there."""
        report, counts = self.run_over("crash-once", "crash-twice", "end-once", "a")
        self.assertEqual(counts, {"crash-once": 2, "crash-twice": 3, "end-once": 2, "a": 1})
        self.assertEqual(sorted(report.again), ["f/crash-once.ps1", "f/crash-twice.ps1", "f/end-once.ps1"])
        self.assertEqual(
            report.lines, [f"f/{name}.ps1:1: Rule: Read" for name in ("a", "crash-once", "crash-twice", "end-once")]
        )

    def test_a_stand_still(self) -> None:
        """A process that says nothing is ended, and its file is read again by another."""
        report, counts = self.run_over("stand-once", "a")
        self.assertEqual(counts, {"stand-once": 2, "a": 1})
        self.assertIn("said nothing for 5 seconds", report.again["f/stand-once.ps1"])
        self.assertEqual(len(report.lines), 2)

    def test_no_answer(self) -> None:
        """A file that never gave an answer fails by its name, after three times, and the others are still read."""
        report, counts = self.run_over("crash-always", "stand-always", "a", patience=3.0)
        self.assertEqual(counts, {"crash-always": 3, "stand-always": 3, "a": 1})
        self.assertEqual(report.lines[0], "f/a.ps1:1: Rule: Read")
        self.assertRegex(report.lines[1], r"^f/crash-always.ps1:1: NoAnswer: .*3 times.*Object reference")
        self.assertRegex(report.lines[2], r"^f/stand-always.ps1:1: NoAnswer: .*3 times.*said nothing")

    def test_no_start(self) -> None:
        """A linter that never starts is no clean run."""
        write(self.root, {"tool/no-start": ""})
        with self.assertRaisesRegex(lint.CannotRunError, "did not start.*folder is broken"):
            self.run_over("a", "b")


class CommandTests(Folder):
    """The command itself."""

    def command(self, *words: str) -> tuple[int, list[str]]:
        """Its exit code and its lines."""
        done = subprocess.run(
            [sys.executable, str(SCRIPTS / "lint-powershell.py"), "--root", str(self.root), *words],
            capture_output=True,
            check=False,
        )
        return done.returncode, done.stdout.decode("utf-8").splitlines()

    def test_exit_codes(self) -> None:
        """0 is clean, 1 a find, 2 that nothing was checked."""
        module = ["--module", str(MODULE)]
        self.assertEqual(self.command(*module), (2, ["Nothing was checked: There is no PowerShell file to read"]))
        write(self.root, {"a.ps1": "1\n", "sub/b.ps1": "gci # Zürich\n"})
        code, lines = self.command(*module, "a.ps1")
        self.assertEqual((code, lines[-1].split(", in")[0]), (0, "1 files, 0 finds, 0 files were read again"), lines)
        code, lines = self.command(*module)
        self.assertEqual(code, 1)
        self.assertRegex(lines[0], r"^sub/b\.ps1:1: PS\w+: ")
        self.assertRegex(lines[-1], r"^2 files, 2 finds, ")
        self.assertEqual(self.command(*module, "none.ps1")[0], 2)
        self.assertEqual(self.command(*module, "../x.ps1")[0], 2)
        self.assertEqual(self.command("--module", str(self.root))[0], 2)
        write(self.root, {"other/PSScriptAnalyzer.psd1": "@{\nModuleVersion = '1.24.0'\n}\n"})
        code, lines = self.command("--module", str(self.root / "other"), "a.ps1")
        self.assertEqual(
            (code, lines),
            (2, ["Nothing was checked: The folder that --module names holds PSScriptAnalyzer 1.24.0, and not 1.25.0"]),
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=textwrap.dedent(__doc__ or "").splitlines()[0])
    parser.add_argument(
        "--module", type=pathlib.Path, required=True, help="the unpacked folder of PSScriptAnalyzer 1.25.0"
    )
    known, rest = parser.parse_known_args()
    MODULE = known.module.resolve()  # pyright: ignore[reportConstantRedefinition]  # The command line says where it is
    unittest.main(argv=[sys.argv[0], *rest])
