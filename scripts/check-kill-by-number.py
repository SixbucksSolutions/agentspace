# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""Finds code that ends a process by its number alone (#0634, D239 P3). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing.

    uv run scripts/check-kill-by-number.py [<folder>]        (or python3 -I; the default folder is this checkout)

A system gives a process's number again once its program has ended, Windows within seconds, so a kill by a number kept
from before can end a stranger. `taskkill /T` goes by a number too, and misses a program whose own parent has ended. So a
program MUST be ended only through a process object or handle that the same program started, by its number and its start
time together, or by a job object.

It reads the PowerShell, Rust, Python, shell and cmd files that git tracks in the folder, and the files with no suffix
whose first line names python, bash or sh. In a folder with no .git it walks it, and leaves out .git and target.

It prints one line for each problem, then the counts. Exit 0: none. 1: one or more. 2: something could not be read, or
there was nothing to read.

A line that a rule catches and that is sound is on SOUND, with its reason. An entry covers one text in one file, a stated
number of times. A line that another story of the same turn mends is on MENDED. An entry whose line is in the tree no more is
printed as `Gone:` and fails nothing.

It reads text and proves nothing. It does not see:
- A number or a process object passed through a parameter, a field or another function, but for a PowerShell function of
  the same file that returns a process it got by number.
- A process object got in an enclosing scope, or a handle or start time that is read but whose answer is not used.
- `Stop-Process -InputObject` with an object that was got by number.
- A name built from pieces, or kept in a variable (`& $tool`, `Command::new(tool)`).
- PowerShell inside a Python, Rust or shell string but for Stop-Process, C# inside `Add-Type` (its P/Invoke of
  TerminateProcess), and any other language inside a string, but for shell's kill, pkill and killall in Python and Rust
  strings.
- TerminateProcess that Python calls through ctypes, and a `kill` that is another program's argument (sudo with an option,
  setsid, ssh, wsl).
- A Python `.pid` of an object that is no process, or of a Popen that has been waited for.
- A shell variable that is set from `$!` in one place and from something else in another.
- A Rust file that reads a start time somewhere and ends a handle without it.
- A program that ends processes and is none of those named here.
"""

import ast
import io
import os
import re
import subprocess
import sys
import tokenize
from collections.abc import Callable
from pathlib import Path
from typing import NoReturn

# The words are built from pieces, so that this file passes its own check.
K = "ki" + "ll"
TK = "task" + "kill"
TS = "ts" + "kill"
PK = "p" + "kill"
KA = "kill" + "all"
SP = "Stop-" + "Process"

SUFFIXES = {
    ".ps1": "ps",
    ".psm1": "ps",
    ".psd1": "ps",
    ".rs": "rust",
    ".py": "python",
    ".sh": "shell",
    ".bash": "shell",
    ".cmd": "cmd",
    ".bat": "cmd",
}

WORD_RULES = (
    (re.compile(r"\b%s\b" % TK, re.I), "`%s` finds by number" % TK),
    (re.compile(r"\b%s\b" % TS, re.I), "`%s` ends by number" % TS),
    (re.compile(r"\bwmic(\.exe)?\b.*\bprocess\b.*\b(delete|terminate)\b", re.I), "`wmic` ends a process it looked up"),
)

# ---------------------------------------------------------------------------------------------------------------------
# The lists
# ---------------------------------------------------------------------------------------------------------------------

LINUX_NUMBER = (
    "Linux hands process numbers out in order and comes back to one only after the range up to the host's own "
    "pid_max (4,194,304 on agentspace's host), so there it is not given again in a test's few seconds; a "
    "host with a small pid_max comes back sooner. "
)

OWN_SESSION = (
    "The number is that of the wrapper's own session, a throwaway one that the test began, and it is not given to another "
    "process while the wrapper runs."
)

# The word itself, apart, so that the entries that hold it are no finds of their own.
END = "kill"

# An entry of the two lists below.
Entry = tuple[str, str | None, int, str]

# (file, the line's text trimmed, how many times, why). A text of None covers every hit of that file that lies inside an
# ordinary quoted string, and none that is code, a here-string, or a name run by `&`, `.` or Start-Process.
SOUND: tuple[Entry, ...] = (
    (
        "box/windows/agentspace-dcv.ps1",
        "try { $process.Kill() } finally { $process.Dispose() }",
        1,
        (
            "The number is the one `sc queryex` gave a moment before, and neither a handle nor a start time is taken: a "
            "window of milliseconds, and nothing else is known to be wrong. A card is to mend it; no test host has a DCV "
            "server to show a change on."
        ),
    ),
    (
        "conformance/lease-cli/provision-standin.ps1",
        "try { (Get-Process -Id ([int]$c['parent_pid'])).Kill($true) } catch { }",
        1,
        "Test-PvRecordedAlive read the name and start time of this number on the line above.",
    ),
    (
        "conformance/lease-cli/provision-standin.ps1",
        "try { (Get-Process -Id ([int]$c['pid'])).Kill($true) } catch { }",
        1,
        "Test-PvRecordedAlive read the name and start time of this number on the line above.",
    ),
    *(
        ("box/tests/test_agentspace_sshd_cut.py", f'if [ "$at" = "{at}$n" ]; then {END} {what}; fi', 1, OWN_SESSION)
        for at, what in (
            ("b", f"-KILL -- -$run; {END} -KILL 0"),
            ("a", f"-KILL -- -$run; {END} -KILL 0"),
            ("p", "-TERM $run"),
            ("g", "-TERM -- -$run"),
            ("t", "-TERM $PPID"),
        )
    ),
    (
        "box/tests/test_agentspace_answer.py",
        "os.kill(pid, signal.SIGKILL)",
        2,
        LINUX_NUMBER + "The numbers are of this test's own program and its children.",
    ),
    (
        "box/tests/test_agentspace_codex_settings.py",
        "os.killpg(group, signal.SIGKILL)",
        1,
        LINUX_NUMBER + "The group is one that a program of this test's run made.",
    ),
    (
        "box/tests/test_agentspace_disk.py",
        "os.kill(pid, signal.SIGKILL)",
        1,
        (
            "The number is the stand-in's parent, whose command line was just read to be the script under test: it runs and "
            "waits for the stand-in."
        ),
    ),
    (
        "box/tests/test_agentspace_disk.py",
        """'  if [ "$(cat /proc/$p/comm)" = git ]; then %s -9 "$p"; exit 0; fi\\n'""" % K,
        1,
        "The number is an ancestor of the stand-in that runs this line, just read from /proc: it is running and waits.",
    ),
    (
        "box/tests/test_agentspace_disk.py",
        "os.kill(int(pid), signal.SIGKILL)",
        1,
        LINUX_NUMBER + "The number is of a `sleep` that the case's filter started and recorded.",
    ),
    (
        "box/tests/test_agentspace_sample.py",
        "kill(pid, signal.SIGKILL)",
        1,
        LINUX_NUMBER + "The numbers are of the samplers and their burners that this test started.",
    ),
    (
        "box/tests/test_agentspace_sample.py",
        "os.kill(pid, sig)",
        1,
        LINUX_NUMBER + "The number is of a sampler this test started a moment before.",
    ),
    (
        "box/tests/test_agentspace_touch.py",
        'subprocess.run(["%s", "-KILL", "-s", str(sid)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)' % PK,
        1,
        LINUX_NUMBER + "It ends the session that this test made for its own child.",
    ),
    (
        "scripts/test-heavy-gate.sh",
        'for p in $live; do %s -STOP "$p" 2>/dev/null; done' % K,
        1,
        LINUX_NUMBER + "The numbers are of jobs this test started.",
    ),
    (
        "scripts/test-heavy-gate.sh",
        'for p in $live; do %s -KILL "$p" 2>/dev/null; done' % K,
        1,
        LINUX_NUMBER + "The numbers are of jobs this test started.",
    ),
    (
        "scripts/test-heavy-gate.sh",
        '[ -e "$p" ] && %s -KILL "$(cat -- "$p")" 2>/dev/null' % K,
        1,
        LINUX_NUMBER + "The number is one a command of this test wrote.",
    ),
    (
        "scripts/test-heavy-gate.sh",
        'for p in $(live_jobs); do %s -CONT "$p" 2>/dev/null; done' % K,
        1,
        LINUX_NUMBER + "The numbers are of this shell's own jobs.",
    ),
    (
        "scripts/test-heavy-gate.sh",
        '%s -KILL "$victim"' % K,
        1,
        LINUX_NUMBER + "The number is of a gate this test started.",
    ),
    (
        "scripts/test-heavy-gate.sh",
        '%s -KILL "$(cat -- "$m/left.cmdpid")" 2>/dev/null' % K,
        1,
        LINUX_NUMBER
        + "The number is of a process that a command of this test left and wrote, seen to run just before.",
    ),
    (
        "scripts/test-heavy-gate.sh",
        '%s -STOP "$alone"' % K,
        1,
        LINUX_NUMBER + "The number is of a gate this test started.",
    ),
    (
        "scripts/test-heavy-gate.sh",
        '%s -CONT "$alone"' % K,
        1,
        LINUX_NUMBER + "The number is of a gate this test started.",
    ),
    (
        "crates/agentspace-keeper-files/tests/real_ssh.rs",
        "kill(pid, SIGKILL);",
        1,
        "The command line of this number has just been read with the test's random token on it, on Linux.",
    ),
    (
        "crates/agentspace-driver-ec2/tests/common/clients.rs",
        "TerminateProcess(self.handle, 1);",
        1,
        (
            "The handle is opened as soon as a stand-in writes the number of a child it started. Those children run until "
            "they are ended, so each still had its number; neither its image nor its start time is checked."
        ),
    ),
    (
        "crates/agentspace-detach/tests/spec_detach.rs",
        "TerminateProcess(self.0, 1);",
        1,
        "The handle is opened at once after the start, while the helper still waits, and its image is checked first.",
    ),
    (
        "crates/agentspace-keeper/tests/common/guard.rs",
        "win::TerminateProcess(self.handle, 1);",
        2,
        "The handle is opened while the stand-in guard is told to stay, and its command line is checked first.",
    ),
    (
        "box/windows/tests/test-agentspace-guard.ps1",
        "'ssh', 'scp', 'bash', 'sc', 'net', 'tzutil', 'icacls', 'bcdedit', 'wusa', 'usoclient', 'dism', '%s', 'wmic',"
        % TK,
        1,
        "A list of names of programs that the test forbids.",
    ),
    (
        "box/windows/tests/test-agentspace-tailscale.ps1",
        "Assert-Wt ($scriptCode -notmatch '(?i)sshd|NetFirewall|netsh|Restart-Computer|shutdown|advfirewall|%s|"
        "Stop-Service|Restart-Service') 'It MUST leave them alone'" % SP,
        1,
        "A pattern of commands that the script under test MUST NOT hold.",
    ),
    (
        "box/windows/tests/test-agentspace-files.ps1",
        None,
        0,
        "Planted texts, test names and patterns in quoted strings, which the test reads and never runs.",
    ),
)

# The lines that another story of the same turn mends, so that no order of merges can break the check. Each entry has a
# SOUND entry's form, and goes once that story is merged. v1.18-T01's five went on 2026-12-28 (D239 P3).
MENDED: tuple[Entry, ...] = ()


class Unreadable(Exception):
    pass


class Hit:
    def __init__(self, line: int, what: str, quoted: bool = False) -> None:
        self.line, self.what, self.quoted = line, what, quoted


def blank(chars: list[str], start: int, end: int) -> None:
    for i in range(start, min(end, len(chars))):
        if chars[i] != "\n":
            chars[i] = " "


def line_of(text: str, pos: int) -> int:
    return text.count("\n", 0, pos) + 1


def words(view: str, hits: list[Hit]) -> None:
    """The rules of a word, over a file that is no PowerShell: there it stands in a string that PowerShell is given."""
    stop = re.compile(r"\b%s\b(?!.*-In)" % SP, re.I), "`%s` without -InputObject" % SP
    for rule, what in WORD_RULES + (stop,):
        for n, line in enumerate(view.split("\n"), 1):
            if rule.search(line):
                hits.append(Hit(n, what))


# ---------------------------------------------------------------------------------------------------------------------
# Shell's kill, pkill and killall, in shell files and in Python and Rust strings
# ---------------------------------------------------------------------------------------------------------------------

SH_COMMAND = re.compile(
    r"""(?:^|[;&|(){!`'"]|\$\(|(?<![\w-])(?:then|do|else|elif|if|while|until|sudo|exec|command|builtin|env|nohup|-exec|"""
    r"""xargs(?:[ \t]+-\S+)*|timeout(?:[ \t]+-\S+)*[ \t]+[\d.]+[smhd]?)(?![\w-]))[ \t]*(?:/(?:usr/)?bin/)?"""
    r"""(?P<name>kill|%s|%s)(?![\w.=/(-])""" % (PK, KA),
    re.M,
)
BANG = re.compile(r"""(?<![\w$])([A-Za-z_]\w*)=["']?\$\{?!""")


def sh_words(text: str, pos: int, outer: str) -> list[str]:
    """The words of the simple command from `pos`, up to what ends it."""
    out: list[str] = []
    n = len(text)
    while True:
        while pos < n and text[pos] in " \t":
            pos += 1
        if pos >= n or text[pos] in "\n;|&)#" or text[pos] == outer or re.compile(r"\d*[<>]|\\[nrt]").match(text, pos):
            return out
        start, depth, quote = pos, 0, ""
        while pos < n and text[pos] != "\n":
            c = text[pos]
            if quote:
                if c == "\\" and quote == '"':
                    pos += 1
                elif c == quote and not depth:
                    quote = ""
                elif text.startswith("$(", pos):
                    depth += 1
                elif c == ")" and depth:
                    depth -= 1
            elif c == outer and not depth:
                break
            elif c in "\"'`":
                quote = c
            elif text.startswith("$(", pos) or text.startswith("${", pos):
                depth += 1
                pos += 1
            elif c in ")}" and depth:
                depth -= 1
            elif not depth and (c in " \t;|&)<>" or re.compile(r"\\[nrt]").match(text, pos)):
                break
            pos += 1
        if pos == start:
            return out
        out.append(text[start:pos])


def shell_rules(view: str, hits: list[Hit], string: bool = False, line: int = 0) -> None:
    """`view` is a shell text with its comments blanked, or, with `string`, what a Python or Rust string holds. `line`
    is the number of lines before it."""
    own = set(BANG.findall(view))
    for m in SH_COMMAND.finditer(view):
        name, start = m.group("name"), m.start("name")
        before = view[m.start() : start].strip()
        outer = before[:1] if before[:1] in "\"'" else ""
        if before[:1] in ('"', "'", "`") and view[m.end() : m.end() + 1] == before[:1]:
            continue  # A word alone in quotes is no command.
        args = sh_words(view, m.end(), outer)
        if name != "kill":
            # A bare word is a command only where it has arguments or stands in a shell's own line.
            if args or not (outer or string):
                hits.append(Hit(line + line_of(view, start), "`%s` finds by name" % name))
            continue
        if not args:
            if "xargs" in before:
                hits.append(Hit(line + line_of(view, start), "`kill` of numbers from a pipe"))
            continue
        # A word after `kill` that is no option, number or variable is prose.
        if not re.match(r"""["'\\]*[-$%{`\d]""", args[0]):
            continue
        targets: list[str] = []
        signal: str | None = None
        ended, i = False, 0
        while i < len(args):
            word = args[i].strip("\"'\\")
            if not ended and word == "--":
                ended = True
            elif not ended and signal is None and word in ("-s", "-n", "--signal"):
                i += 1
                signal = args[i].strip("\"'\\") if i < len(args) else ""
            elif not ended and signal is None and not targets and word.startswith("-"):
                signal = word[1:]
            else:
                targets.append(word)
            i += 1
        if signal in ("0", "l", "L"):
            continue
        if not targets and "xargs" in before:
            hits.append(Hit(line + line_of(view, start), "`kill` of numbers from a pipe"))
        for target in targets:
            var = re.fullmatch(r"\$\{?([A-Za-z_]\w*)\}?", target)
            if target in ("$!", "${!}", "$$") or re.match(r"%([\d%+?-]|[A-Za-z]{2})", target):
                continue
            if var and var.group(1) in own:
                continue
            hits.append(Hit(line + line_of(view, start), "`kill` of a number that is not this shell's own child"))
            break


def shell_in_string(text: str, start: int, end: int, hits: list[Hit]) -> None:
    """Shell's rules over what the string literal text[start:end] holds."""
    body = re.sub(r"""\A[A-Za-z]*\#*(\"\"\"|'''|"|')|(\"\"\"|'''|"|')\#*\Z""", "", text[start:end])
    shell_rules(body.replace('\\"', '"'), hits, True, line_of(text, start) - 1)


def shell_view(text: str) -> str:
    """The text with its comments blanked. A here-document's body is taken line by line."""
    chars, quote, heredoc, pos = list(text), "", None, 0
    for line in text.split("\n"):
        state = "" if heredoc else quote
        i = 0
        while i < len(line):
            c = line[i]
            if state:
                if c == "\\" and state == '"':
                    i += 1
                elif c == state:
                    state = ""
            elif c == "\\":
                i += 1
            elif c in "\"'":
                state = c
            elif c == "#" and (i == 0 or line[i - 1] in " \t;&|("):
                blank(chars, pos + i, pos + len(line))
                break
            i += 1
        if heredoc:
            if line.strip() == heredoc:
                heredoc = None
        else:
            found = re.search(r"""(?<!<)<<-?[ \t]*(["']?)([A-Za-z_]\w*)\1""", line) if not state else None
            quote = state
            if found:
                heredoc = found.group(2)
        pos += len(line) + 1
    return "".join(chars)


# ---------------------------------------------------------------------------------------------------------------------
# PowerShell
# ---------------------------------------------------------------------------------------------------------------------


def ps_scan(text: str) -> tuple[str, str, bytearray]:
    """Three views of the same length: `plain` has no comments; `code` has no comments and no string's content, but a
    here-string's own code, since one is often a script; `quoted` marks what lies inside an ordinary quoted string."""
    plain, code, quoted = list(text), list(text), bytearray(len(text))
    n = len(text)

    def block(pos: int, depth_end: bool) -> int:
        """Code from `pos`. With `depth_end`, up to the `)` that closes a `$(`."""
        depth = 0
        while pos < n:
            c = text[pos]
            if depth_end and c == "(":
                depth += 1
            elif depth_end and c == ")":
                if not depth:
                    return pos + 1
                depth -= 1
            if c == "`":
                pos += 2
                continue
            if text.startswith("<#", pos):
                end = text.find("#>", pos + 2)
                end = n if end < 0 else end + 2
                blank(plain, pos, end)
                blank(code, pos, end)
                pos = end
                continue
            if c == "#" and (pos == 0 or text[pos - 1] in " \t\r\n;(){}|,="):
                end = text.find("\n", pos)
                end = n if end < 0 else end
                blank(plain, pos, end)
                blank(code, pos, end)
                pos = end
                continue
            if c == "@" and pos + 1 < n and text[pos + 1] in "\"'":
                head = re.compile(r"""@["'][ \t]*\r?\n""").match(text, pos)
                if head:
                    end = text.find("\n" + text[pos + 1] + "@", head.end() - 1)
                    if end < 0:
                        raise Unreadable("A here-string does not end")
                    inner = ps_scan(text[head.end() : end + 1])
                    code[head.end() : end + 1] = inner[1]
                    pos = end + 3
                    continue
            if c == "'":
                end = pos + 1
                while end < n:
                    if text[end] == "'":
                        if text[end + 1 : end + 2] != "'":
                            break
                        end += 1
                    end += 1
                blank(code, pos + 1, end)
                quoted[pos : end + 1] = b"\1" * (min(end + 1, n) - pos)
                pos = end + 1
                continue
            if c == '"':
                pos = string(pos + 1)
                continue
            pos += 1
        return pos

    def string(pos: int) -> int:
        start = pos
        while pos < n:
            if text[pos] == "`" or text.startswith('""', pos):
                pos += 2
                continue
            if text[pos] == '"':
                break
            if text.startswith("$(", pos):
                blank(code, start, pos)
                quoted[start:pos] = b"\1" * (pos - start)
                pos = start = block(pos + 2, True)
                continue
            pos += 1
        blank(code, start, pos)
        quoted[start : min(pos, n)] = b"\1" * (min(pos, n) - start)
        return pos + 1

    block(0, False)
    return "".join(plain), "".join(code), quoted


BY_NUMBER = re.compile(
    r"(?:\bGetProcessById\b|(?<![\w-])(?:Get-Process|gps)\b(?:[^|;\n{}]*?[ \t]-(?:Id|PID)\b"
    r"|[^;\n]*\|[^;\n]*?\bId[ \t]+-(?:eq|in)\b))",
    re.I,
)


def ps_functions(code: str) -> list[tuple[str, int, int]]:
    """The name and body's span of each function."""
    out: list[tuple[str, int, int]] = []
    for m in re.finditer(r"(?<![\w-])(?:function|filter)[ \t]+([\w:-]+)[^{]*\{", code, re.I):
        depth, pos = 1, m.end()
        while pos < len(code) and depth:
            depth += {"{": 1, "}": -1}.get(code[pos], 0)
            pos += 1
        out.append((m.group(1), m.end(), pos))
    return out


def ps_rules(text: str, hits: list[Hit]) -> None:
    plain, code, quoted = ps_scan(text)
    # A statement that goes on in the next line is read as one line.
    plain, code = (re.sub(r"`\n|(?<=\|)[ \t]*\n", lambda m: " " * len(m.group()), view) for view in (plain, code))

    for rule, what in WORD_RULES:
        for m in rule.finditer(plain):
            before = plain[plain.rfind("\n", 0, m.start()) + 1 : m.start()]
            run = re.search(r"""(?:(?<![\w$])[&.]|\bStart-Process\b.*|-FilePath)[ \t]*["'][^"']*$""", before, re.I)
            hits.append(Hit(line_of(text, m.start()), what, bool(quoted[m.start()]) and not run))

    for m in re.finditer(r"(?<![\w$-])%s(?![\w-])" % SP, plain, re.I):
        rest = re.split(r"[;|}\n]", plain[m.end() : m.end() + 400])[0]
        if not re.search(r"-In(?:putObject)?(?![\w-])", rest, re.I):
            hits.append(Hit(line_of(text, m.start()), "`%s` without -InputObject" % SP, bool(quoted[m.start()])))
    for m in re.finditer(r"(?:^|[;|{(&=])[ \t]*(kill|spps)(?=[ \t]+[-$@(\d]|[ \t]*(?:$|[;|}]))", code, re.I | re.M):
        rest = re.split(r"[;|}\n]", code[m.end() : m.end() + 400])[0]
        if not re.search(r"-In(?:putObject)?(?![\w-])", rest, re.I):
            hits.append(Hit(line_of(text, m.start(1)), "`%s` is %s" % (m.group(1), SP)))

    for m in re.finditer(r"\.Terminate[ \t]*\(|(?<![\w-])Invoke-(?:Cim|Wmi)Method\b[^\n|;]*\bTerminate\b", plain, re.I):
        hits.append(Hit(line_of(text, m.start()), "A CIM or WMI Terminate", bool(quoted[m.start()])))

    functions = ps_functions(code)

    def scope(pos: int) -> tuple[int, int]:
        inside = [(a, b) for _, a, b in functions if a <= pos < b]
        return max(inside) if inside else (0, len(code))

    def bare(name: str, start: int, end: int) -> bool:
        """Whether `name`, got in code[start:end], was got by number with no handle or start time taken since."""
        given = None
        for a in re.finditer(
            r"(?<![\w$])%s[ \t]*=(?!=)|\bforeach[ \t]*\([ \t]*%s[ \t]+in\b" % (name, name), code[start:end], re.I
        ):
            given = a
        if given is None:
            return False
        value = code[start + given.end() : end]
        first = re.split(r"[;\n]", value)[0]
        by_number = BY_NUMBER.search(first) or any(
            re.search(r"(?<![\w$-])%s(?![\w-])" % re.escape(f), first, re.I) for f in sources
        )
        # What another variable holds, one by one or whole.
        other = re.match(r"[ \t]*(?:@\()?(\$[\w:]+)[ \t]*[)|;\n]", value)
        if not by_number and other and re.escape(other.group(1)).lower() != name.lower():
            by_number = bare(re.escape(other.group(1)), start, start + given.start())
        held = re.search(r"%s\.(?:Handle|SafeHandle|StartTime)\b" % name, value, re.I)
        return bool(by_number) and not held

    sources: list[str] = []
    for fname, a, b in functions:
        for r in re.finditer(r"(?<![\w$-])return\b([^\n;}]*)", code[a:b], re.I):
            value = r.group(1).strip()
            var = re.fullmatch(r"\$[\w:]+", value)
            direct = BY_NUMBER.search(value) and not re.search(r"\.(?:Handle|SafeHandle|StartTime)\b", value)
            if direct or (var and bare(re.escape(value), a, a + r.start())):
                sources.append(fname)
                break

    for m in re.finditer(r"\.Kill[ \t]*\(", code, re.I):
        line_start = code.rfind("\n", 0, m.start()) + 1
        before = code[line_start : m.start()]
        what = "`.Kill()` on a process got by its number, with no handle or start time taken"
        receiver = re.search(r"\$[\w:]+(?:\.\w+)*$", before)
        if receiver:
            name = re.escape(receiver.group(0))
            if receiver.group(0) in ("$_", "$PSItem"):
                piped = re.search(r"(?:^|[;{(=])[ \t]*(\$[\w:]+)[ \t]*\|[^;]*$", before)
                found = BY_NUMBER.search(before) or (
                    piped and bare(re.escape(piped.group(1)), scope(m.start())[0], m.start())
                )
            else:
                found = bare(name, scope(m.start())[0], m.start())
        else:
            # The receiver is an expression: what stands before it back to its statement's start.
            found = BY_NUMBER.search(re.split(r"[;{}]", before)[-1])
        if found:
            hits.append(Hit(line_of(text, m.start()), what))


# ---------------------------------------------------------------------------------------------------------------------
# Python
# ---------------------------------------------------------------------------------------------------------------------


def python_rules(text: str, hits: list[Hit]) -> None:
    try:
        tree = ast.parse(text)
        tokens = list(tokenize.generate_tokens(io.StringIO(text).readline))
    except (SyntaxError, ValueError, tokenize.TokenError) as error:
        raise Unreadable("It does not parse as Python: %s" % type(error).__name__) from None
    starts = [0]
    for line in text.split("\n"):
        starts.append(starts[-1] + len(line) + 1)
    chars = list(text)
    for token in tokens:
        if token.type == tokenize.COMMENT:
            blank(chars, starts[token.start[0] - 1] + token.start[1], starts[token.end[0] - 1] + token.end[1])
    lines = text.split("\n")
    for node in ast.walk(tree):
        # A string that is a whole statement is documentation and no code.
        if isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant) and isinstance(node.value.value, str):
            a, b = (
                starts[n - 1] + len(lines[n - 1].encode()[:c].decode(errors="ignore"))  # pyright: ignore[reportOptionalOperand]  # ast.parse sets both ends
                for n, c in ((node.lineno, node.col_offset), (node.end_lineno, node.end_col_offset))
            )
            blank(chars, a, b)
    view = "".join(chars)
    words(view, hits)

    spans: list[tuple[int, int]] = []
    depth, begun = 0, 0
    for token in tokens:
        a, b = (starts[row - 1] + col for row, col in (token.start, token.end))
        kind = tokenize.tok_name[token.type]
        if kind == "FSTRING_START":
            begun, depth = (a if not depth else begun), depth + 1
        elif kind == "FSTRING_END":
            depth -= 1
            if not depth:
                spans.append((begun, b))
        elif kind == "STRING" and not depth:
            spans.append((a, b))
    for a, b in spans:
        if not view[a:b].strip():
            continue  # Documentation.
        shell_in_string(text, a, b, hits)
        # A stand-in is often Python in a string, which the tree below does not read.
        for m in re.finditer(r"(?<![\w.\"'])os\.killp?g?\s*\(", view[a:b]):
            args = view[a + m.end() : a + m.end() + 200]
            if not re.match(r"\s*(?:os\.getpid\(\)|[\w.]+\.pid)\s*[,)]|[^,\n]*,\s*0\s*\)", args):
                hits.append(Hit(line_of(text, a + m.start()), "A kill by number in Python that a string holds"))

    modules = {"os"}
    kills: set[str] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            modules.update(a.asname for a in node.names if a.name == "os" and a.asname)
        if isinstance(node, ast.ImportFrom) and node.module == "os":
            kills.update(a.asname or a.name for a in node.names if a.name in ("kill", "killpg"))

    def is_kill(node: ast.expr) -> bool:
        if isinstance(node, ast.Attribute):
            return node.attr in ("kill", "killpg") and isinstance(node.value, ast.Name) and node.value.id in modules
        return isinstance(node, ast.Name) and node.id in kills

    for node in ast.walk(tree):
        if isinstance(node, ast.Assign) and is_kill(node.value):
            kills.update(t.id for t in node.targets if isinstance(t, ast.Name))
        if isinstance(node, (ast.For, ast.comprehension)) and isinstance(node.target, ast.Name):
            if isinstance(node.iter, (ast.Tuple, ast.List)) and any(map(is_kill, node.iter.elts)):
                kills.add(node.target.id)

    def program(node: ast.expr) -> str | None:
        if isinstance(node, ast.Constant) and isinstance(node.value, str):
            name = node.value.rsplit("/", 1)[-1]
            return name if name in ("kill", PK, KA) else None
        return None

    for node in ast.walk(tree):
        argv: list[ast.List] | list[ast.Tuple] = [node] if isinstance(node, ast.List) else []
        if isinstance(node, ast.Call):
            called = node.func.attr if isinstance(node.func, ast.Attribute) else getattr(node.func, "id", "")
            if called in ("run", "Popen", "call", "check_call", "check_output"):
                argv = [a for a in node.args[:1] if isinstance(a, ast.Tuple)]
            if is_kill(node.func):
                target = node.args[0] if node.args else None
                question = len(node.args) > 1 and isinstance(node.args[1], ast.Constant) and node.args[1].value == 0
                own = isinstance(target, ast.Attribute) and target.attr == "pid"
                if isinstance(target, ast.Call) and isinstance(target.func, ast.Attribute):
                    own = target.func.attr == "getpid"
                if not question and not own:
                    hits.append(Hit(node.lineno, "A kill by a number that is not a process object's"))
        for items in argv:
            if items.elts and program(items.elts[0]):
                hits.append(Hit(items.lineno, "`%s` run as a program" % program(items.elts[0])))


# ---------------------------------------------------------------------------------------------------------------------
# Rust and cmd
# ---------------------------------------------------------------------------------------------------------------------

RUST_TOKEN = re.compile(
    r"""(?P<line>//[^\n]*)|(?P<open>/\*)|(?P<raw>\b[bc]?r(?P<h>\#*)".*?"(?P=h))|(?P<str>"(?:\\.|[^"\\])*")"""
    r"""|(?P<char>'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])')""",
    re.S,
)


def rust_views(text: str) -> tuple[str, str]:
    """`plain` has no comments; `code` has no comments and no string's content."""
    plain, code, pos = list(text), list(text), 0
    while True:
        m = RUST_TOKEN.search(text, pos)
        if not m:
            return "".join(plain), "".join(code)
        pos = m.end()
        if m.group("open"):
            depth = 1
            while depth:
                inner = re.compile(r"/\*|\*/").search(text, pos)
                if not inner:
                    pos = len(text)
                    break
                depth += 1 if inner.group() == "/*" else -1
                pos = inner.end()
        if m.group("line") or m.group("open"):
            blank(plain, m.start(), pos)
            blank(code, m.start(), pos)
        else:
            blank(code, m.start() + 1, m.end() - 1)


def rust_rules(text: str, hits: list[Hit]) -> None:
    plain, code = rust_views(text)
    words(plain, hits)
    for m in RUST_TOKEN.finditer(plain):
        if m.group("str") or m.group("raw"):
            shell_in_string(plain, m.start(), m.end(), hits)
    for m in re.finditer(r'\bCommand::new\(\s*"(?:[^"\n]*[/\\])?(kill|%s|%s|%s)(?:\.exe)?"' % (TK, PK, KA), plain):
        if m.group(1) != TK:  # The word rule has that one.
            hits.append(Hit(line_of(text, m.start()), "`%s` run as a program" % m.group(1)))
    external = re.search(
        r"\bfn\s+killp?g?\s*\(\s*\w+\s*:\s*(?:i32|[\w:]*c_int|[\w:]*pid_t)\b"
        r"|\buse\s+libc::[^;]*\bkill",
        code,
    )
    pattern = r"\blibc::killp?g?\s*\(" + (r"|(?<![\w.:])(?<!fn )killp?g?\s*\(" if external else "")
    for m in re.finditer(pattern, code):
        if not re.match(r"[^,()]*(?:\([^()]*\))?[^,()]*,\s*0\s*\)", code[m.end() : m.end() + 200]):
            hits.append(Hit(line_of(text, m.start()), "A signal by number"))
    if re.search(r"\bOpenProcess\s*\(", code) and not re.search(
        r"\bGetProcessTimes\b|\bstart(?:ed)?_(?:at|time)\b", code
    ):
        for m in re.finditer(r"(?<!fn )\bTerminateProcess\s*\(", code):
            hits.append(
                Hit(
                    line_of(text, m.start()),
                    "`TerminateProcess` of a process opened by number, in a file that reads no start time",
                )
            )


def cmd_rules(text: str, hits: list[Hit]) -> None:
    words("\n".join("" if re.match(r"\s*@?\s*(::|rem\b)", line, re.I) else line for line in text.split("\n")), hits)


def sh_file(text: str, hits: list[Hit]) -> None:
    view = shell_view(text)
    words(view, hits)
    shell_rules(view, hits)


RULES: dict[str, Callable[[str, list[Hit]], None]] = {
    "ps": ps_rules,
    "python": python_rules,
    "rust": rust_rules,
    "cmd": cmd_rules,
    "shell": sh_file,
}


# ---------------------------------------------------------------------------------------------------------------------
# The files
# ---------------------------------------------------------------------------------------------------------------------


def tracked(folder: Path) -> list[str]:
    if (folder / ".git").exists():
        r = subprocess.run(["git", "-C", str(folder), "ls-files", "-z"], capture_output=True, check=False)
        if r.returncode:
            raise Unreadable("`git ls-files` failed")
        return sorted(os.fsdecode(p) for p in r.stdout.split(b"\0") if p)

    def failed(error: OSError) -> NoReturn:
        raise Unreadable("A folder could not be listed: %s" % type(error).__name__)

    out: list[str] = []
    for root, dirs, files in os.walk(folder, onerror=failed):
        dirs[:] = [d for d in dirs if d not in (".git", "target")]
        out.extend((Path(root) / f).relative_to(folder).as_posix() for f in files)
    return sorted(out)


def language(path: Path, name: str) -> str | None:
    suffix = os.path.splitext(name)[1].lower()
    if suffix:
        return SUFFIXES.get(suffix)
    with open(path, "rb") as f:
        first = f.readline(200)
    if first.startswith(b"#!"):
        if re.search(rb"\bpython[\d.]*\b", first):
            return "python"
        if re.search(rb"\b(?:ba)?sh\b", first):
            return "shell"
    return None


def read(path: Path) -> str:
    data = path.read_bytes()
    if data.startswith((b"\xff\xfe", b"\xfe\xff")):
        text = data.decode("utf-16", errors="replace")
    elif b"\0" in data:
        raise Unreadable("It holds a zero byte, so it is no text this can read")
    else:
        # A byte that is no UTF-8 is replaced: every word looked for is ASCII.
        text = data.decode("utf-8-sig", errors="replace")
    return text.replace("\r\n", "\n").replace("\r", "\n")


def check(folder: Path, out: Callable[[str], object] = print) -> int:
    problems: list[str] = []
    broken, count = 0, 0
    used: dict[tuple[str, int], int] = {}
    for name in tracked(folder):
        path = folder / name
        try:
            if path.is_symlink():
                continue
            kind = language(path, name)
            if kind is None:
                continue
            count += 1
            text = read(path)
            hits: list[Hit] = []
            RULES[kind](text, hits)
        except (OSError, Unreadable, RecursionError) as error:
            reason = error.args[0] if isinstance(error, Unreadable) else type(error).__name__
            out("%s: Could not be read: %s" % (name, reason))
            broken += 1
            continue
        lines = text.split("\n")
        by_line: dict[int, list[Hit]] = {}
        for hit in hits:
            by_line.setdefault(hit.line, []).append(hit)
        for n in sorted(by_line):
            trimmed = lines[n - 1].strip()
            for which, entries in (("SOUND", SOUND), ("MENDED", MENDED)):
                for i, (file, wanted, times, _) in enumerate(entries):
                    if file != name:
                        continue
                    if wanted is None:
                        covers = all(h.quoted for h in by_line[n])
                    else:
                        covers = wanted == trimmed and used.get((which, i), 0) < times
                    if covers:
                        used[which, i] = used.get((which, i), 0) + 1
                        break
                else:
                    continue
                break
            else:
                for what in dict.fromkeys(h.what for h in by_line[n]):
                    problems.append("%s:%d: %s: %s" % (name, n, what, trimmed))
    for line in problems:
        out(line)
    gone = 0
    for which, entries in (("SOUND", SOUND), ("MENDED", MENDED)):
        for i, (file, wanted, _, _) in enumerate(entries):
            if (which, i) not in used:
                gone += 1
                out("Gone: %s: %s: %s" % (which, file, wanted if wanted is not None else "(its quoted strings)"))
    covered = [sum(v for (w, _), v in used.items() if w == which) for which in ("SOUND", "MENDED")]
    out(
        "check-kill-by-number: %d files read, %d problem lines, %d lines on SOUND, %d on MENDED, %d entries gone, "
        "%d files unread." % (count, len(problems), covered[0], covered[1], gone, broken)
    )
    if broken or not count:
        return 2
    return 1 if problems else 0


def main(argv: list[str]) -> int:
    if len(argv) > 1 or (argv and argv[0].startswith("-")):
        print("Usage: check-kill-by-number.py [<folder>]", file=sys.stderr)
        return 2
    folder = Path(argv[0]) if argv else Path(__file__).resolve().parent.parent
    if not folder.is_dir():
        print("check-kill-by-number: That is no folder.")
        return 2
    try:
        return check(folder)
    except Unreadable as error:
        print("check-kill-by-number: %s." % error.args[0])
        return 2


if __name__ == "__main__":
    try:
        sys.stdout.reconfigure(errors="backslashreplace")  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # A real one has it
    except AttributeError:
        pass
    sys.exit(main(sys.argv[1:]))
