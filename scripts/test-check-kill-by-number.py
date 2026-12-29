#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of scripts/check-kill-by-number.py (#0634, D239 P3).

RFC 2119 keywords; the capitals are load-bearing.

Run with `uv run scripts/test-check-kill-by-number.py -v`. The standard library alone.

Each test writes files of its own into a throwaway folder and runs the check over it. No test starts or ends any other
process. The words the check looks for are written here as `@TK@` and the like and put together as a file is written,
so that this file passes the check.
"""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent
CHECK = ROOT / "scripts" / "check-kill-by-number.py"

WORDS = {
    "@TK@": "task" + "kill",
    "@TS@": "ts" + "kill",
    "@K@": "ki" + "ll",
    "@PK@": "p" + "kill",
    "@KA@": "kill" + "all",
    "@WM@": "wm" + "ic",
    "@SP@": "Stop-" + "Process",
}


def full(text):
    for key, word in WORDS.items():
        text = text.replace(key, word)
    return text


def run(files, check=CHECK):
    """The exit code and output of the check over a folder that holds `files`."""
    with tempfile.TemporaryDirectory() as folder:
        for name, text in files.items():
            path = Path(folder, full(name))
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(text if isinstance(text, bytes) else full(text).encode("utf-8"))
        r = subprocess.run([sys.executable, "-I", str(check), folder], capture_output=True, text=True, timeout=300)
    return r.returncode, r.stdout + r.stderr


def problems(output):
    return [line for line in output.splitlines() if not line.startswith(("Gone: ", "check-kill-by-number: "))]


PY = "import os, signal, subprocess\n"
PS_GOT = "$p = [Diagnostics.Process]::GetProcessById($id)\n"

# A name: the file, a text that MUST fail at a line with these words, and its sound twin, which MUST pass.
PLANTS = {
    "ps-tk": ("a.ps1", "$x = 1\n& @TK@ /T /F /PID $x\n", 2, "`@TK@` finds by number", "$x = 1\n$p.Kill($true)\n"),
    "ps-tk-string": ("a.ps1", "$t = 'System32\\@TK@.exe'\n", 1, "`@TK@` finds", "$t = 'System32\\where.exe'\n"),
    "ps-here-string": (
        "a.ps1",
        "$s = @'\n$p.Start()\n@SP@ -Id 5\n'@\n",
        3,
        "without -InputObject",
        "$s = @'\n$p.Start()\n$p.Kill()\n'@\n",
    ),
    "cmd-tk": ("a.cmd", "@echo off\n@TK@ /F /PID %1\n", 2, "`@TK@` finds", "@echo off\nrem @TK@ /F /PID %1\n"),
    "rust-tk": ("a.rs", 'fn f() { run("@TK@.exe"); }\n', 1, "`@TK@` finds", "/// Never @TK@.\nfn f() {}\n"),
    "py-tk": (
        "a.py",
        PY + "subprocess.run(['@TK@', '/F'])\n",
        2,
        "`@TK@` finds",
        PY + '"""Never @TK@."""\n# Nor @TK@.\n',
    ),
    "sh-tk": ("a.sh", "@TK@.exe /F /PID 4\n", 1, "`@TK@` finds", "# @TK@.exe /F /PID 4\n"),
    "ts": ("a.cmd", "@TS@ 4\n", 1, "`@TS@` ends by number", "echo 4\n"),
    "wm": ("a.cmd", "@WM@ process where ProcessId=4 delete\n", 1, "`@WM@` ends", "@WM@ process list\n"),
    "ps-stop-id": ("a.ps1", "@SP@ -Id $id -Force\n", 1, "without -InputObject", "@SP@ -InputObject $p -Force\n"),
    "ps-stop-pipe": ("a.psm1", "Get-Thing | @SP@ -Force\n", 1, "without -InputObject", "Get-Thing | Stop-Job\n"),
    "ps-kill-alias": ("a.ps1", "if ($x) { @K@ $id }\n", 1, "`@K@` is @SP@", "$h = @{ @K@ = 1 }\n$p.Kill()\n"),
    "ps-spps": ("a.ps1", "spps -Id 4\n", 1, "`spps` is @SP@", "spps -InputObject $p\n"),
    "ps-get-by-id": (
        "a.ps1",
        PS_GOT + "$p.Kill($true)\n",
        2,
        "got by its number",
        PS_GOT + "$null = $p.Handle\n$p.Kill($true)\n",
    ),
    "ps-safe-handle": (
        "a.ps1",
        "$p = Get-Process -Id $id -ErrorAction Stop\nWrite-Output 1\n$p.Kill()\n",
        3,
        "got by its number",
        "$p = Get-Process -Id $id -ErrorAction Stop\n$null = $p.SafeHandle\n$p.Kill()\n",
    ),
    "ps-start-time": (
        "a.ps1",
        "function F {\n  " + PS_GOT + "  $p.Kill()\n}\n",
        3,
        "got by its number",
        "function F {\n  " + PS_GOT + "  if ($p.StartTime -eq $t) { $p.Kill() }\n}\n",
    ),
    "ps-one-line": ("a.ps1", "(Get-Process -Id 4).Kill()\n", 1, "got by its number", "(Start-Job { 1 }).Kill()\n"),
    "ps-one-line-net": (
        "a.ps1",
        "[Diagnostics.Process]::GetProcessById([int]$x).Kill($true)\n",
        1,
        "got by its number",
        "[Diagnostics.Process]::Start($i).Kill($true)\n",
    ),
    "ps-returned": (
        "a.ps1",
        (
            "function Get-It {\n  return [Diagnostics.Process]::GetProcessById(4)\n}\n"
            "function End-It {\n  $s = Get-It\n  $s.Kill()\n}\n"
        ),
        6,
        "got by its number",
        (
            "function Get-It {\n  $q = [Diagnostics.Process]::GetProcessById(4)\n  $null = $q.Handle\n"
            "  return $q\n}\nfunction End-It {\n  $s = Get-It\n  $s.Kill()\n}\n"
        ),
    ),
    "ps-foreach": (
        "a.ps1",
        "foreach ($p in Get-Process -Id $ids) { $p.Kill() }\n",
        1,
        "got by its number",
        "foreach ($p in $started) { $p.Kill() }\n",
    ),
    "ps-list": (
        "a.ps1",
        "$l = @(Get-Process -Id $ids)\nforeach ($p in $l) { $p.Kill() }\n",
        2,
        "got by its number",
        "$l = @(Get-Process -Id $ids)\nforeach ($p in $l) { if ($p.StartTime -eq $t) { $p.Kill() } }\n",
    ),
    "ps-list-pipe": (
        "a.ps1",
        "$l = Get-Process -Id $ids\n$l | ForEach-Object { $_.Kill() }\n",
        2,
        "got by its number",
        "$l = Get-Process -Id $ids\n$l | Out-Null\n$m | ForEach-Object { $_.Kill() }\n",
    ),
    "ps-next-line": (
        "a.ps1",
        "Get-Process -Id $x |\n  ForEach-Object { $_.Kill() }\n",
        2,
        "got by its number",
        "Get-Thing |\n  ForEach-Object { $_.Kill() }\n",
    ),
    "ps-backtick": (
        "a.ps1",
        "$p = Get-Process `\n  -Id $x\n$p.Kill()\n",
        3,
        "got by its number",
        "$p = Get-Thing `\n  -Id $x\n$p.Kill()\n",
    ),
    "ps-where-id": (
        "a.ps1",
        "$p = Get-Process | Where-Object { $_.Id -eq $x }\n$p.Kill()\n",
        2,
        "got by its number",
        "$q = Get-Process | Where-Object { $_.Id -eq $x }\n$p.Kill()\n",
    ),
    "ps-cim": (
        "a.ps1",
        "Invoke-CimMethod -InputObject $c -MethodName Terminate\n",
        1,
        "Terminate",
        "Invoke-CimMethod -InputObject $c -MethodName GetOwner\n",
    ),
    "ps-wmi-method": ("a.ps1", "$c.Terminate()\n", 1, "Terminate", "$c.Dispose()\n"),
    "py-kill": (
        "a.py",
        PY + "os.@K@(pid, signal.SIGKILL)\n",
        2,
        "not a process object's",
        PY + "os.@K@(pid, 0)\nos.@K@(os.getpid(), 9)\nos.@K@(run.pid, 9)\nos.@K@pg(self.child.pid, 9)\n",
    ),
    "py-killpg": ("a.py", PY + "os.@K@pg(group, 9)\n", 2, "not a process object's", PY + "os.@K@pg(group, 0)\n"),
    "py-from": (
        "a.py",
        "from os import @K@ as end\nend(4, 9)\n",
        2,
        "not a process object's",
        "from os import @K@ as end\nend(run.pid, 9)\n",
    ),
    "py-loop": (
        "a.py",
        PY + "for end in (os.@K@pg, os.@K@):\n    end(pid, 9)\n",
        3,
        "not a process object's",
        PY + "for end in (os.@K@pg, os.@K@):\n    end(run.pid, 9)\n",
    ),
    "py-in-string": (
        "a.py",
        PY + "STUB = '''\nimport os\nos.@K@(pid, 9)\n'''\n",
        4,
        "a string holds",
        PY + "STUB = '''\nimport os\nos.@K@(os.getpid(), 9)\n'''\n",
    ),
    "py-run-pkill": (
        "a.py",
        PY + "subprocess.run(['@PK@', '-s', sid])\n",
        2,
        "`@PK@`",
        PY + "subprocess.run(['pgrep', '-s', sid])\n",
    ),
    "py-run-kill": (
        "a.py",
        PY + "subprocess.run(['/bin/@K@', '-9', pid])\n",
        2,
        "run as a program",
        PY + "names = ('@K@', 'SIGKILL')\n",
    ),
    "py-shell-string": (
        "a.py",
        PY + "os.system('@K@ -9 4')\n",
        2,
        "not this shell's own child",
        PY + "os.system('sleep 4 & @K@ $!')\nsay('it will @K@ the run')\n",
    ),
    "py-f-string": (
        "a.py",
        PY + "os.system(f'@K@ -9 {pid}')\n",
        2,
        "not this shell's own child",
        PY + "os.system(f'sleep {n} & @K@ $!')\n",
    ),
    "rust-shell-string": (
        "a.rs",
        'const S: &str = r#"\n@K@ -9 "$pid"\n"#;\n',
        2,
        "not this shell's own child",
        'const S: &str = r#"\np=$!\n@K@ -9 "$!"\n"#;\n',
    ),
    "sh-number": ("a.sh", "@K@ 1234\n", 1, "not this shell's own child", "sleep 9 &\n@K@ $!\n@K@ %1\n@K@ $$\n"),
    "sh-variable": (
        "a.sh",
        'pid=$(cat f)\n@K@ -9 "$pid"\n',
        2,
        "not this shell's own child",
        'sleep 9 &\npid=$!\n@K@ -9 "$pid"\n@K@ -s TERM "${pid}"\n@K@ -0 "$other"\n@K@ -l\n',
    ),
    "sh-second": (
        "a.sh",
        'sleep 9 &\nc=$!\n@K@ "$c" "$d"\n',
        3,
        "not this shell's own child",
        'sleep 9 &\nc=$!\n@K@ "$c" 2>/dev/null || true\n',
    ),
    "sh-trap": (
        "a.sh",
        "trap '@K@ $SERVER' EXIT\n",
        1,
        "not this shell's own child",
        "SERVER=$!\ntrap '@K@ $SERVER' EXIT\n# @K@ 4\necho \"# no comment\" # @K@ 4\n",
    ),
    "sh-xargs": ("a.sh", "pgrep x | xargs @K@\n", 1, "from a pipe", "pgrep x | xargs echo\n"),
    "sh-xargs-signal": ("a.sh", "pgrep x | xargs -r @K@ -9\n", 1, "from a pipe", "pgrep x | xargs -r @K@ -0\n"),
    "sh-case": (
        "a.sh",
        "case $1 in\n  a) @K@ $p ;;\nesac\n",
        2,
        "not this shell's own child",
        "p=$!\ncase $1 in\n  a) @K@ $p ;;\nesac\n",
    ),
    "sh-pkill": ("a.sh", "@PK@ -f server\n", 1, "`@PK@` finds by name", "pgrep -f server\n"),
    "sh-killall": (
        "box/system/tool",
        "#!/bin/sh\nsudo @KA@ server\n",
        2,
        "`@KA@` finds by name",
        "#!/bin/sh\necho server\n",
    ),
    "sh-heredoc": (
        "a.sh",
        "cat <<'EOF' >stub\ndon't\nEOF\n# @K@ 4\n@K@ 4\n",
        5,
        "not this shell's own child",
        "cat <<'EOF' >stub\ndon't\nEOF\n# @K@ 4\n",
    ),
    "no-suffix-python": (
        "box/system/tool",
        "#!/usr/bin/env python3\nimport os\nos.@K@(4, 9)\n",
        3,
        "not a process object's",
        "#!/usr/bin/env python3\nimport os\nos.getpid()\n",
    ),
    "rust-libc": (
        "a.rs",
        "fn f(p: i32) { unsafe { libc::@K@(p, 9) }; }\n",
        1,
        "A signal by number",
        "fn f(p: i32) { unsafe { libc::@K@(p, 0) }; }\n",
    ),
    "rust-extern": (
        "a.rs",
        'unsafe extern "C" { fn @K@(pid: i32, s: i32) -> i32; }\nfn f(p: i32) { @K@(p, 9); }\n',
        2,
        "A signal by number",
        "fn f(mut c: Child) { c.@K@(); }\nfn @K@(x: u32) {}\n",
    ),
    "rust-extern-c-int": (
        "a.rs",
        'unsafe extern "C" { fn @K@(pid: c_int, s: c_int) -> c_int; }\nfn f(p: i32) { @K@(p, 9); }\n',
        2,
        "A signal by number",
        "fn f(p: i32) { @K@(p, 9); }\n",
    ),
    "rust-use": (
        "a.rs",
        "use libc::{@K@, SIGTERM};\nfn f(p: i32) { @K@(p, 9); }\n",
        2,
        "A signal by number",
        "use libc::SIGTERM;\nfn f(p: i32) { @K@(p, 0); }\n",
    ),
    "rust-ps-string": (
        "a.rs",
        'fn f() { ps("@SP@ -Id 4"); }\n',
        1,
        "without -InputObject",
        'fn f() { ps("$p | % { @SP@ -InputObject $_ }"); }\n',
    ),
    "rust-terminate": (
        "a.rs",
        "fn f(p: u32) {\n  let h = OpenProcess(1, 0, p);\n  TerminateProcess(h, 1);\n}\n",
        3,
        "reads no start time",
        "fn f(p: u32) {\n  let h = OpenProcess(1, 0, p);\n  GetProcessTimes(h);\n  TerminateProcess(h, 1);\n}\n",
    ),
    "rust-command": (
        "a.rs",
        'fn f() { Command::new("/bin/@K@").arg("4"); }\n',
        1,
        "run as a program",
        'fn f(mut c: Child) { c.@K@(); Command::new("sleep"); }\n',
    ),
}


class PlantTests(unittest.TestCase):
    def test_each_planted_form_fails_and_its_twin_passes(self):
        for name, (file, bad, line, what, good) in PLANTS.items():
            with self.subTest(name):
                code, out = run({file: bad})
                self.assertEqual(code, 1, out)
                found = problems(out)
                self.assertEqual(len(found), 1, out)
                self.assertTrue(found[0].startswith("%s:%d: " % (file, line)), out)
                self.assertIn(full(what), found[0])
                code, out = run({file: good})
                self.assertEqual(code, 0, out)
                self.assertEqual(problems(out), [], out)


ANSWER = "box/tests/test_agentspace_answer.py"
ENTRY = "os.@K@(pid, signal.SIGKILL)\n"
FILES_TEST = "box/windows/tests/test-agentspace-files.ps1"


class ListTests(unittest.TestCase):
    def test_an_entry_covers_its_count_and_one_more_fails(self):
        code, out = run({ANSWER: PY + ENTRY * 2})
        self.assertEqual(code, 0, out)
        self.assertIn("2 lines on SOUND", out)
        code, out = run({ANSWER: PY + ENTRY * 3})
        self.assertEqual(code, 1, out)
        self.assertEqual(len(problems(out)), 1, out)
        self.assertTrue(problems(out)[0].startswith(ANSWER + ":4: "), out)

    def test_an_entrys_text_in_another_file_fails(self):
        code, out = run({"box/tests/test_other.py": PY + ENTRY})
        self.assertEqual(code, 1, out)

    def test_an_entry_that_is_gone_is_said_and_fails_nothing(self):
        code, out = run({ANSWER: PY})
        self.assertEqual(code, 0, out)
        self.assertIn(full("Gone: SOUND: " + ANSWER + ": " + ENTRY.strip()), out.splitlines())

    def test_a_mended_line_is_covered_and_said_to_be_gone_once_mended(self):
        # The list is empty between turns, so this runs a copy of the check that has one entry.
        file = "box/windows/tests/test-agentspace-planted.ps1"
        line = "foreach ($id in $left) { @SP@ -Id $id -Force }\n"
        text = CHECK.read_text("utf-8")
        self.assertEqual(
            text.count("\nMENDED: tuple[Entry, ...] = ()\n"),
            1,
            "The list of lines to mend is not empty, so this test needs another way",
        )
        with tempfile.TemporaryDirectory() as folder:
            check = Path(folder, "check.py")
            check.write_text(
                text.replace(
                    "\nMENDED: tuple[Entry, ...] = ()\n",
                    "\nMENDED = ((%r, %r, 1, 'Planted'),)\n" % (file, full(line).strip()),
                ),
                "utf-8",
            )
            code, out = run({file: line}, check)
            self.assertEqual(code, 0, out)
            self.assertIn("1 on MENDED", out)
            code, out = run({file: "$x = 1\n"}, check)
            self.assertEqual(code, 0, out)
            self.assertIn("Gone: MENDED: " + file, out)
        code, out = run({file: line})
        self.assertEqual(code, 1, out)

    def test_the_entry_for_quoted_strings_does_not_cover_code(self):
        code, out = run({FILES_TEST: "$a = 'no @TK@ here'\n$b = \"@SP@ -Id 4\"\n"})
        self.assertEqual(code, 0, out)
        for real in (
            "& @TK@ /F\n",
            "& '@TK@' /F\n",
            "Start-Process -FilePath '@TK@.exe'\n",
            "@SP@ -Id 4\n",
            "$s = @'\n@TK@ /F\n'@\n",
            '$a = "x $(@TK@ /F)"\n',
        ):
            with self.subTest(real):
                code, out = run({FILES_TEST: real})
                self.assertEqual(code, 1, out)


class FolderTests(unittest.TestCase):
    def test_a_folder_with_nothing_to_read_is_no_pass(self):
        self.assertEqual(run({})[0], 2)
        self.assertEqual(run({"a.md": "@TK@\n"})[0], 2)
        r = subprocess.run(
            [sys.executable, "-I", str(CHECK), str(ROOT / "no-such-folder")], capture_output=True, timeout=60
        )
        self.assertEqual(r.returncode, 2)

    def test_plants_and_build_folders_are_left_out(self):
        code, out = run({"a.sh": "true\n", "a.patch": "+@TK@ /F\n", "target/b.sh": "@K@ 4\n"})
        self.assertEqual(code, 0, out)
        self.assertIn("1 files read", out)

    def test_a_file_that_is_not_utf8_is_read(self):
        code, out = run({"a.cmd": full("rem caf?\r\n@TK@ /F\r\n").encode().replace(b"?", b"\xe9")})
        self.assertEqual(code, 1, out)
        self.assertIn("a.cmd:2: ", out)
        code, out = run({"a.ps1": full("@TK@ /F\n").encode("utf-16")})
        self.assertEqual(code, 1, out)

    def test_a_file_that_cannot_be_read_is_no_pass(self):
        for name, data in (
            ("a.ps1", full("@TK@ /F\n").encode("utf-16-le")),
            ("a.py", b"def (:\n"),
            ("a.ps1", b"$x = @'\nno end\n"),
        ):
            with self.subTest(data):
                code, out = run({name: data, "b.sh": "true\n"})
                self.assertEqual(code, 2, out)
                self.assertIn(name + ": Could not be read: ", out)

    def test_the_whole_tree_passes(self):
        r = subprocess.run([sys.executable, "-I", str(CHECK), str(ROOT)], capture_output=True, text=True, timeout=600)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)


# A loosened copy of the check: a text of the script, what replaces it, and the plant that MUST catch it. `good` says
# that the copy is widened the other way, so that the plant's sound twin fails.
LOOSENED = {
    "no-word-rule": ('(re.compile(r"\\b%s\\b" % TK, re.I), "`%s` finds by number" % TK),', "", "ps-tk", False),
    "stop-takes-id": (
        'r"-In(?:putObject)?(?![\\w-])", rest, re.I):\n            hits.append(Hit(line_of(text, m.start()), "`%s`',
        'r"-I", rest, re.I):\n            hits.append(Hit(line_of(text, m.start()), "`%s`',
        "ps-stop-id",
        False,
    ),
    "no-handle-needed": ("return bool(by_number) and not held", "return False", "ps-get-by-id", False),
    "no-returned-process": ("sources.append(fname)", "pass", "ps-returned", False),
    "any-python-number": (
        'own = isinstance(target, ast.Attribute) and target.attr == "pid"',
        "own = target is not None",
        "py-kill",
        False,
    ),
    "any-shell-variable": ("if var and var.group(1) in own:", "if var:", "sh-variable", False),
    "any-signal": ('if signal in ("0", "l", "L"):', "if signal is not None:", "sh-variable", False),
    "no-start-time-needed": (
        'if re.search(r"\\bOpenProcess\\s*\\(", code) and not',
        "if False and not",
        "rust-terminate",
        False,
    ),
    "docstrings-are-code": ("blank(chars, a, b)\n    view", "pass\n    view", "py-tk", True),
}


class LoosenedTests(unittest.TestCase):
    def test_a_loosened_copy_is_caught(self):
        source = CHECK.read_text(encoding="utf-8")
        for name, (old, new, plant, good) in LOOSENED.items():
            with self.subTest(name):
                self.assertEqual(source.count(old), 1, "The text to loosen is not in the check once")
                file, bad, _, _, twin = PLANTS[plant]
                with tempfile.TemporaryDirectory() as folder:
                    copy = Path(folder, "check.py")
                    copy.write_text(source.replace(old, new), encoding="utf-8")
                    code, out = run({file: twin if good else bad}, copy)
                self.assertEqual(code, 1 if good else 0, out)


if __name__ == "__main__":
    unittest.main()
