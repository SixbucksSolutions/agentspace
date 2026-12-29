"""Tests for Terry's global rules reaching Codex on a Linux host (E1.14-T02-S01, #0530; D197 R1 to R3):
box/system/agentspace-codex-rules, box/system/codex-rules.md and install.sh's two lines for them.

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_codex_rules.py

Every expectation is written from the story's contract, never from the program's code.
AGENTSPACE_CODEX_RULES_PROGRAM names a copy to test in place of ../system/agentspace-codex-rules, which is
how a planted copy is tried. A case that a plant MUST fail names it in a comment of its body, as
`(plant cpN-<name>)`.

The program runs as a subprocess with an environment built from nothing: a throwaway HOME, a PATH of the
case's stand-ins and then /usr/bin and /bin, and AGENTSPACE_CODEX_RULES_ROOT naming a throwaway folder that
holds the preface (the seam, D63: box/tests alone). No real ~/.codex or ~/.claude is read or written, and no Codex
is run. The stand-ins are bash scripts the test writes in place of `sync`, `mv` and the other tools the
program calls, so that one step fails, waits, or finds that somebody has just written a file.

The classes that run the program skip as root, for whom no file is unreadable.
"""

import os
import re
import shlex
import signal
import stat
import subprocess
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SYSTEM = os.path.normpath(os.path.join(HERE, os.pardir, "system"))
NAME = "agentspace-codex-rules"
PROGRAM = os.path.abspath(os.environ.get("AGENTSPACE_CODEX_RULES_PROGRAM", os.path.join(SYSTEM, NAME)))
SHIPPED_PREFACE = os.path.join(SYSTEM, "codex-rules.md")
INSTALL_SH = os.path.join(SYSTEM, "install.sh")
SEAM = "AGENTSPACE_CODEX_RULES_ROOT"
PREFACE_PATH = "usr/local/share/agentspace/codex-rules.md"
AS_ROOT = os.geteuid() == 0

MARK = "agentspace-codex-rules-marker"
MARK_LINE = b"<!-- " + MARK.encode() + b": a test's preface -->\n"
PREFACE = MARK_LINE + b"The preface.\n"
RULES = b"# Made-up rules\n\nA rule.\n"
OLD = MARK_LINE + b"What an earlier sync wrote.\n"
FOREIGN = b"# Somebody's own rules\n"

WRITTEN = "~/.codex/AGENTS.md is written: the preface and ~/.claude/CLAUDE.md"
ALONE = "~/.codex/AGENTS.md is written: the preface alone, since there is no ~/.claude/CLAUDE.md"
UP_TO_DATE = "~/.codex/AGENTS.md is already up to date"
OVERRIDDEN = "; Codex reads ~/.codex/AGENTS.override.md in its place, and so none of these rules"
NOT_OURS = "~/.codex/AGENTS.md is not agentspace's, so it was left as it is"
SIGNALLED = "a signal ended the run, so ~/.codex/AGENTS.md was not written"
NO_CLAUDE_READ = "~/.claude/CLAUDE.md could not be read"
NO_CLAUDE_LOOK = "~/.claude/CLAUDE.md could not be looked for in ~/.claude"
NO_PREFACE = "/usr/local/share/agentspace/codex-rules.md could not be read"
NO_PREFACE_MARK = "/usr/local/share/agentspace/codex-rules.md does not have agentspace's mark on its first line"
SECONDS = 30


def read_bytes(path):
    with open(path, "rb") as fh:
        return fh.read()


def write(path, data, mode=None):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as fh:
        fh.write(data)
    if mode is not None:
        os.chmod(path, mode)


def tree(top):
    """Everything under top: each path's kind, mode, inode, modification time, and bytes or target."""
    found = {}
    for folder, folders, files in os.walk(top):
        for name in folders + files:
            path = os.path.join(folder, name)
            st = os.lstat(path)
            held = None
            if stat.S_ISLNK(st.st_mode):
                held = os.readlink(path)
            elif stat.S_ISREG(st.st_mode) and os.access(path, os.R_OK):
                held = read_bytes(path)
            found[os.path.relpath(path, top)] = (st.st_mode, st.st_ino, st.st_mtime_ns, held)
    return found


def fresh_signals():
    # A caller that ignores a signal hands that on, and bash cannot trap one it was started ignoring.
    for number in (signal.SIGHUP, signal.SIGINT, signal.SIGTERM, signal.SIGXFSZ):
        signal.signal(number, signal.SIG_DFL)


@unittest.skipIf(AS_ROOT, "Root reads every file, so the refusals cannot be shown")
class Case(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="codex-rules-")
        self.addCleanup(tmp.cleanup)
        self.top = tmp.name
        # A name that would split or expand if it were ever left unquoted.
        self.home = os.path.join(self.top, "a home *")
        self.root = os.path.join(self.top, "root")
        self.stubs = os.path.join(self.top, "stubs")
        for folder in (self.home, self.root, self.stubs):
            os.mkdir(folder)
        self.codex = os.path.join(self.home, ".codex")
        self.rules = os.path.join(self.codex, "AGENTS.md")
        self.claude = os.path.join(self.home, ".claude", "CLAUDE.md")
        self.preface = os.path.join(self.root, PREFACE_PATH)
        self.override = os.path.join(self.codex, "AGENTS.override.md")
        write(self.preface, PREFACE)

    def stub(self, name, text):
        path = os.path.join(self.stubs, name)
        write(path, ("#!/bin/bash\n" + text).encode(), 0o755)

    def env(self, **changes):
        env: dict[str, str | None] = {"HOME": self.home, SEAM: self.root, "PATH": self.stubs + ":/usr/bin:/bin"}
        env.update(changes)
        return {k: v for k, v in env.items() if v is not None}

    def start(self, args=(), command=None, umask=0o022, **changes):
        return subprocess.Popen(
            command or [PROGRAM, *args],
            env=self.env(**changes),
            cwd=self.top,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            umask=umask,
            preexec_fn=fresh_signals,
        )

    def finish(self, proc):
        try:
            out, err = proc.communicate(timeout=SECONDS)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.communicate()
            self.fail("The program did not end")
        return proc.returncode, out.decode(), err.decode()

    def run_it(self, *args, **options):
        return self.finish(self.start(args, **options))

    def says(self, line, result=None):
        """The run succeeded with this one line on stdout and nothing on stderr."""
        self.assertEqual(result or self.run_it(), (0, "%s: %s\n" % (NAME, line), ""))

    def refuses(self, line, code=1, result=None):
        """The run failed with this one line on stderr and nothing on stdout."""
        self.assertEqual(result or self.run_it(), (code, "", "%s: %s\n" % (NAME, line)))

    def refuses_and_changes_nothing(self, line, code=1, **options):
        before = tree(self.home)
        self.refuses(line, code, self.run_it(**options))
        self.assertEqual(tree(self.home), before)

    def names(self):
        return sorted(os.listdir(self.codex))


class Joining(Case):
    def test_the_file_is_the_preface_and_then_claude_md(self):
        # (plant cp1-no-preface)
        write(self.claude, RULES)
        self.says(WRITTEN)
        self.assertEqual(read_bytes(self.rules), PREFACE + RULES)
        self.assertEqual(self.names(), ["AGENTS.md"])

    def test_with_no_claude_md_the_file_is_the_preface_alone(self):
        # (plant cp2-no-claude-md-fails)
        self.says(ALONE)
        self.assertEqual(read_bytes(self.rules), PREFACE)
        self.assertEqual(self.names(), ["AGENTS.md"])

    def test_with_a_claude_folder_and_no_claude_md_the_file_is_the_preface_alone(self):
        os.mkdir(os.path.dirname(self.claude))
        self.says(ALONE)
        self.assertEqual(read_bytes(self.rules), PREFACE)

    def test_the_disk_is_asked_for_the_new_file_alone(self):
        # (plant cp13-whole-machine-sync)
        # The stand-in keeps the words it is given and what the file named last holds by then.
        given = os.path.join(self.top, "given")
        held = os.path.join(self.top, "held")
        self.stub(
            "sync", 'printf \'%%s\\0\' "$@" >>%s\ncat -- "${@: -1}" >>%s\n' % (shlex.quote(given), shlex.quote(held))
        )
        write(self.claude, RULES)
        self.says(WRITTEN)
        words = os.fsdecode(read_bytes(given)).split("\0")
        self.assertEqual(words[:2], ["-d", "--"])
        self.assertEqual(len(words), 4, "One call for one file, and no more")
        self.assertEqual(os.path.dirname(words[2]), self.codex)
        self.assertNotEqual(words[2], self.rules)
        self.assertEqual(read_bytes(held), PREFACE + RULES)

    def test_the_shipped_preface_is_taken(self):
        shipped = read_bytes(SHIPPED_PREFACE)
        write(self.preface, shipped)
        write(self.claude, RULES)
        self.says(WRITTEN)
        self.assertEqual(read_bytes(self.rules), shipped + RULES)
        self.says(UP_TO_DATE)

    def test_whatever_claude_md_holds_reaches_the_file_unchanged(self):
        held = {
            "empty": b"",
            "no final newline": b"One line",
            "CRLF": b"One\r\nTwo\r\n",
            "NUL": b"One\0Two\n\0",
            "not UTF-8": b"\xff\xfe\x80\n",
            "blank lines at its end": b"One\n\n\n",
            "text that a shell would expand": b"$HOME `id` \\n %s *\n",
        }
        for what, data in held.items():
            with self.subTest(what):
                write(self.claude, data)
                self.assertEqual(self.run_it()[0], 0)
                self.assertEqual(read_bytes(self.rules), PREFACE + data)

    def test_a_preface_with_no_final_newline_is_joined_as_it_is(self):
        write(self.preface, MARK_LINE + b"No newline")
        write(self.claude, RULES)
        self.says(WRITTEN)
        self.assertEqual(read_bytes(self.rules), MARK_LINE + b"No newline" + RULES)

    def test_a_file_on_each_side_of_32_kib_is_whole(self):
        for size in (32767, 32768, 32769, 300000):
            with self.subTest(size):
                data = (b"0123456789abcde\n" * (size // 16 + 1))[: size - len(PREFACE)]
                write(self.claude, data)
                self.says(WRITTEN)
                self.assertEqual(os.path.getsize(self.rules), size)
                self.assertEqual(read_bytes(self.rules), PREFACE + data)

    def test_a_change_of_either_part_reaches_the_file(self):
        # (plant cp8-old-text-kept)
        write(self.claude, RULES)
        self.says(WRITTEN)
        write(self.claude, RULES.replace(b"A rule", b"B rule"))
        self.says(WRITTEN)
        self.assertEqual(read_bytes(self.rules), PREFACE + RULES.replace(b"A rule", b"B rule"))
        write(self.preface, PREFACE + b"More of it.\n")
        self.says(WRITTEN)
        self.assertEqual(read_bytes(self.rules), PREFACE + b"More of it.\n" + RULES.replace(b"A rule", b"B rule"))
        os.unlink(self.claude)
        self.says(ALONE)
        self.assertEqual(read_bytes(self.rules), PREFACE + b"More of it.\n")

    def test_the_same_bytes_are_not_written_again(self):
        # (plant cp10-always-rewrites)
        for what, data in (("both", RULES), ("the preface alone", None)):
            with self.subTest(what):
                if data is None:
                    os.unlink(self.claude)
                else:
                    write(self.claude, data)
                self.assertEqual(self.run_it()[0], 0)
                before = tree(self.home)
                folder = os.stat(self.codex).st_mtime_ns
                self.says(UP_TO_DATE)
                self.assertEqual(tree(self.home), before)
                self.assertEqual(os.stat(self.codex).st_mtime_ns, folder)

    def test_a_claude_md_that_is_a_symlink_to_a_file_is_read(self):
        write(os.path.join(self.home, "dotfiles", "rules.md"), RULES)
        os.mkdir(os.path.dirname(self.claude))
        os.symlink("../dotfiles/rules.md", self.claude)
        self.says(WRITTEN)
        self.assertEqual(read_bytes(self.rules), PREFACE + RULES)
        self.assertTrue(os.path.islink(self.claude))

    def test_what_is_made_follows_the_umask(self):
        write(self.claude, RULES)
        for umask, folder, file in ((0o002, 0o775, 0o664), (0o022, 0o755, 0o644), (0o077, 0o700, 0o600)):
            with self.subTest(oct(umask)):
                self.says(WRITTEN, self.run_it(umask=umask))
                self.assertEqual(stat.S_IMODE(os.stat(self.codex).st_mode), folder)
                self.assertEqual(stat.S_IMODE(os.stat(self.rules).st_mode), file)
                os.unlink(self.rules)
                os.rmdir(self.codex)

    def test_a_codex_folder_that_is_there_keeps_its_mode(self):
        for mode in (0o700, 0o755, 0o775):
            with self.subTest(oct(mode)):
                write(self.rules, OLD)
                os.chmod(self.codex, mode)
                self.says(ALONE)
                self.assertEqual(stat.S_IMODE(os.stat(self.codex).st_mode), mode)

    def test_a_codex_folder_that_is_a_symlink_to_a_folder_is_used(self):
        real = os.path.join(self.home, "elsewhere")
        os.mkdir(real)
        os.symlink("elsewhere", self.codex)
        self.says(ALONE)
        self.assertEqual(read_bytes(os.path.join(real, "AGENTS.md")), PREFACE)
        self.assertTrue(os.path.islink(self.codex))


class SomebodyElses(Case):
    def setUp(self):
        super().setUp()
        write(self.claude, RULES)
        os.mkdir(self.codex)

    def test_a_file_without_the_mark_is_left(self):
        # (plant cp3-foreign-overwritten)
        for what, data in (("other text", FOREIGN), ("empty", b""), ("a blank first line", b"\n" + OLD)):
            with self.subTest(what):
                write(self.rules, data)
                self.refuses_and_changes_nothing(NOT_OURS, 3)

    def test_the_mark_on_a_later_line_is_not_the_mark(self):
        # (plant cp7-mark-on-any-line)
        write(self.rules, FOREIGN + MARK_LINE)
        self.refuses_and_changes_nothing(NOT_OURS, 3)

    def test_a_symlink_is_left_whatever_it_leads_to(self):
        # (plant cp4-symlink-followed)
        marked = os.path.join(self.home, "marked.md")
        write(marked, OLD)
        for what, target in (
            ("a marked file", marked),
            ("nothing", os.path.join(self.home, "nothing")),
            ("a folder", self.home),
        ):
            if os.path.lexists(self.rules):
                os.unlink(self.rules)
            os.symlink(target, self.rules)
            with self.subTest(what):
                self.refuses_and_changes_nothing(NOT_OURS, 3)

    def test_a_folder_a_pipe_and_a_file_nobody_can_read_are_left(self):
        os.mkdir(self.rules)
        self.refuses_and_changes_nothing(NOT_OURS, 3)
        os.rmdir(self.rules)
        os.mkfifo(self.rules)
        self.refuses_and_changes_nothing(NOT_OURS, 3)
        os.unlink(self.rules)
        write(self.rules, OLD, 0o000)
        self.refuses_and_changes_nothing(NOT_OURS, 3)

    def test_a_file_that_is_not_ours_is_said_first(self):
        write(self.rules, FOREIGN)
        os.unlink(self.preface)
        self.refuses_and_changes_nothing(NOT_OURS, 3)

    def test_a_file_that_arrives_during_the_run_is_left(self):
        # (plant cp9-no-second-look)
        for what, old in (("over nothing", None), ("over agentspace's", OLD)):
            for kind in ("a file", "a symlink"):
                with self.subTest(what + ", " + kind):
                    if os.path.lexists(self.rules):
                        os.unlink(self.rules)
                    if old:
                        write(self.rules, old)
                    q = shlex.quote(self.rules)
                    make = ("printf 'Mine\\n' >%s" % q) if kind == "a file" else "ln -s nowhere %s" % q
                    self.stub("sync", 'rm -f -- %s\n%s\nexec /usr/bin/sync "$@"\n' % (q, make))
                    self.refuses(NOT_OURS, 3)
                    if kind == "a file":
                        self.assertEqual(read_bytes(self.rules), b"Mine\n")
                    else:
                        self.assertEqual(os.readlink(self.rules), "nowhere")
                    self.assertEqual(self.names(), ["AGENTS.md"])


class OtherFiles(Case):
    def test_every_other_file_is_left_and_none_is_opened(self):
        # (plant cp11-override-touched)
        write(self.claude, RULES)
        write(self.rules, OLD)
        write(self.override, b"Somebody's override\n")
        write(os.path.join(self.codex, "rules", "default.rules"), b"A rule of Codex's\n")
        # A program that opened one of these would wait for ever.
        for name in ("auth.json", "config.toml", "history.jsonl"):
            os.mkfifo(os.path.join(self.codex, name), 0o600)
        before = tree(self.home)
        self.says(WRITTEN + OVERRIDDEN)
        after = tree(self.home)
        for held in (before, after):
            del held[".codex/AGENTS.md"]
            # The folder's own time moves with the rename in it.
            del held[".codex"]
        self.assertEqual(after, before)

    def test_the_override_is_said_after_each_line(self):
        write(self.override, b"Somebody's override\n")
        self.says(ALONE + OVERRIDDEN)
        write(self.claude, RULES)
        self.says(WRITTEN + OVERRIDDEN)
        self.says(UP_TO_DATE + OVERRIDDEN)

    def test_an_override_that_codex_does_not_read_is_not_said(self):
        for what, data in (("empty", b""), ("blank", b" \t\r\n\n")):
            with self.subTest(what):
                write(self.override, data)
                self.assertEqual(self.run_it()[1].count(OVERRIDDEN), 0)
                self.says(UP_TO_DATE)
                self.assertEqual(read_bytes(self.override), data)
        os.unlink(self.override)
        os.symlink("nowhere", self.override)
        self.says(UP_TO_DATE)
        os.unlink(self.override)
        os.mkdir(self.override)
        self.says(UP_TO_DATE)

    def test_an_override_that_is_a_symlink_to_a_file_is_said(self):
        write(os.path.join(self.home, "mine.md"), b"\n\nx")
        os.mkdir(self.codex)
        os.symlink("../mine.md", self.override)
        self.says(ALONE + OVERRIDDEN)


class CannotRead(Case):
    def setUp(self):
        super().setUp()
        write(self.rules, OLD)

    def test_a_claude_md_that_cannot_be_read_fails_and_keeps_the_old_file(self):
        folder = os.path.dirname(self.claude)
        write(self.claude, RULES, 0o000)
        self.refuses_and_changes_nothing(NO_CLAUDE_READ)
        os.unlink(self.claude)
        os.symlink("nowhere", self.claude)
        self.refuses_and_changes_nothing(NO_CLAUDE_READ)
        os.unlink(self.claude)
        os.mkdir(self.claude)
        self.refuses_and_changes_nothing(NO_CLAUDE_READ)
        os.rmdir(self.claude)
        os.mkfifo(self.claude)
        self.refuses_and_changes_nothing(NO_CLAUDE_READ)
        os.unlink(self.claude)
        os.rmdir(folder)

    def test_a_claude_folder_that_cannot_be_searched_is_not_taken_for_no_claude_md(self):
        folder = os.path.dirname(self.claude)
        write(self.claude, RULES)
        os.chmod(folder, 0o600)
        self.addCleanup(os.chmod, folder, 0o700)
        self.refuses(NO_CLAUDE_LOOK)
        self.assertEqual(read_bytes(self.rules), OLD)
        self.assertEqual(self.names(), ["AGENTS.md"])

    def test_a_claude_folder_that_is_no_folder_fails(self):
        folder = os.path.dirname(self.claude)
        write(folder, b"")
        self.refuses_and_changes_nothing(NO_CLAUDE_LOOK)
        os.unlink(folder)
        os.symlink("nowhere", folder)
        self.refuses_and_changes_nothing(NO_CLAUDE_LOOK)

    def test_a_preface_that_cannot_be_used_fails_and_keeps_the_old_file(self):
        os.chmod(self.preface, 0o000)
        self.refuses_and_changes_nothing(NO_PREFACE)
        os.unlink(self.preface)
        self.refuses_and_changes_nothing(NO_PREFACE)
        os.mkdir(self.preface)
        self.refuses_and_changes_nothing(NO_PREFACE)
        os.rmdir(self.preface)
        for data in (b"", b"No mark\n", b"No mark\n" + MARK_LINE):
            write(self.preface, data)
            self.refuses_and_changes_nothing(NO_PREFACE_MARK)

    def test_a_preface_that_cannot_be_used_makes_no_codex_folder(self):
        os.unlink(self.rules)
        os.rmdir(self.codex)
        os.unlink(self.preface)
        self.refuses_and_changes_nothing(NO_PREFACE)
        self.assertFalse(os.path.lexists(self.codex))


class CannotWrite(Case):
    """Each step that writes, failing: the old file whole, or none where there was none, and nothing of
    the program's left behind."""

    def setUp(self):
        super().setUp()
        write(self.claude, b"0123456789abcde\n" * 4096)

    def each_start(self):
        """With agentspace's file there, and then with none."""
        write(self.rules, OLD)
        yield "with an old file", {"AGENTS.md": OLD}
        os.unlink(self.rules)
        yield "with none", {}

    def left(self, expected):
        self.assertEqual({n: read_bytes(os.path.join(self.codex, n)) for n in self.names()}, expected)

    def test_a_write_that_fails_part_way(self):
        # (plant cp5-written-in-place) (plant cp6-write-not-checked)
        # A real failure: the file may grow to 16 KiB and no further. With SIGXFSZ ignored the write
        # itself fails, as on a full disk; without that the signal ends the program that writes.
        for ignored, code in ((True, 1), (False, 128 + signal.SIGXFSZ)):
            for what, expected in self.each_start():
                with self.subTest(what, ignored=ignored):
                    limited = "%sulimit -f 16; exec %s" % ('trap "" XFSZ; ' if ignored else "", shlex.quote(PROGRAM))
                    self.refuses(
                        "~/.codex/AGENTS.md could not be written (cat exited %d)" % code,
                        result=self.run_it(command=["/bin/bash", "-c", limited]),
                    )
                    self.left(expected)

    def test_a_step_that_fails(self):
        # (plant cp12-leaves-temporary)
        steps = {
            "chmod": "~/.codex/AGENTS.md could not be written (chmod exited 7)",
            "sync": "~/.codex/AGENTS.md could not be written (sync exited 7)",
            "mv": "~/.codex/AGENTS.md could not be replaced (mv exited 7)",
            "mktemp": "no temporary file could be made in ~/.codex (mktemp exited 7)",
        }
        for name, line in steps.items():
            self.stub(name, "echo NOISE\necho NOISE >&2\nexit 7\n")
            for what, expected in self.each_start():
                with self.subTest(name + ", " + what):
                    self.refuses(line)
                    self.left(expected)
            os.unlink(os.path.join(self.stubs, name))

    def test_a_codex_folder_that_cannot_be_made_or_written(self):
        write(self.codex, b"A file")
        self.refuses_and_changes_nothing("~/.codex could not be made (mkdir exited 1)")
        os.unlink(self.codex)
        write(self.rules, OLD)
        os.chmod(self.codex, 0o500)
        self.addCleanup(os.chmod, self.codex, 0o700)
        self.refuses_and_changes_nothing("no temporary file could be made in ~/.codex (mktemp exited 1)")

    def test_a_codex_folder_that_somebody_makes_first_is_used(self):
        self.stub("mkdir", '/usr/bin/mkdir "$@"\nexec /usr/bin/mkdir "$@"\n')
        self.says(WRITTEN)
        self.assertEqual(read_bytes(self.rules), PREFACE + read_bytes(self.claude))

    def held_at(self, name):
        """Starts the program with a stand-in that waits in place of `name`, and returns it once the
        stand-in is waiting, with the file that lets it go on."""
        here, go = os.path.join(self.top, "here"), os.path.join(self.top, "go")
        for path in (here, go):
            if os.path.exists(path):
                os.unlink(path)
        self.stub(
            name,
            "touch %s\nfor _ in {1..600}; do [ -e %s ] && break; sleep 0.05; done\n"
            'exec /usr/bin/%s "$@"\n' % (shlex.quote(here), shlex.quote(go), name),
        )
        proc = self.start()
        end = time.monotonic() + SECONDS
        while not os.path.exists(here):
            if time.monotonic() > end or proc.poll() is not None:
                write(go, b"")
                self.finish(proc)
                self.fail("The stand-in for %s was never reached" % name)
            time.sleep(0.01)
        return proc, go

    def test_a_signal_leaves_the_old_file_and_no_temporary_one(self):
        # (plant cp12-leaves-temporary)
        for number in (signal.SIGHUP, signal.SIGINT, signal.SIGTERM):
            for what, expected in self.each_start():
                with self.subTest(signal.Signals(number).name + ", " + what):
                    proc, go = self.held_at("sync")
                    # A temporary file is there while it waits, so its going is shown.
                    self.assertEqual(len(self.names()), len(expected) + 1)
                    proc.send_signal(number)
                    write(go, b"")
                    self.refuses(SIGNALLED, result=self.finish(proc))
                    self.left(expected)

    def test_a_signal_during_the_rename_is_too_late_and_the_line_says_what_was_done(self):
        write(self.rules, OLD)
        proc, go = self.held_at("mv")
        proc.send_signal(signal.SIGTERM)
        write(go, b"")
        self.says(WRITTEN, self.finish(proc))
        self.left({"AGENTS.md": PREFACE + read_bytes(self.claude)})

    def test_the_new_file_replaces_the_old_one_whole(self):
        # (plant cp5-written-in-place)
        write(self.rules, OLD)
        with open(self.rules, "rb") as reader:
            self.says(WRITTEN)
            self.assertEqual(reader.read(), OLD, "A reader of the old file sees it whole")


class Usage(Case):
    def test_any_argument_is_refused(self):
        for args in (("--help",), ("",), ("a", "b")):
            with self.subTest(args):
                self.refuses("Usage: agentspace-codex-rules, with no arguments", 2, self.run_it(*args))
                self.assertEqual(os.listdir(self.home), [])

    def test_with_no_home_it_fails(self):
        for home in (None, ""):
            with self.subTest(home):
                self.refuses_and_changes_nothing("HOME is not set, so ~ is not known", HOME=home)


class Preface(unittest.TestCase):
    def setUp(self):
        self.text = read_bytes(SHIPPED_PREFACE).decode("utf-8")
        self.lines = self.text.splitlines()

    def test_the_mark_is_on_line_1_in_a_comment_that_says_what_the_file_is(self):
        first = self.lines[0]
        self.assertRegex(first, r"\A<!-- .*%s.* -->\Z" % MARK)
        for words in ("made by agentspace at each sync", "lost at the next sync"):
            self.assertIn(words, first)
        self.assertEqual(self.text.count(MARK), 1)

    def test_it_is_under_60_lines_with_no_link_and_ends_with_one_newline(self):
        self.assertLess(len(self.lines), 60)
        self.assertNotRegex(self.text, r"\]\(|https?://")
        self.assertTrue(self.text.endswith(".\n"))
        self.assertNotIn("\r", self.text)

    def test_it_names_what_codex_needs_in_order(self):
        at = -1
        for words in (
            "You are Codex, on a Linux host",
            "Terry's own global rules come after",
            "Claude Code",
            "`AGENTS.md` still holds, whole",
            "`Monitor`",
            "at most every 30 seconds",
            "MUST NOT say that a watch is armed",
            "`SendMessage` and `ListAgents`",
            "`codex queue --thread <id> --message <text>`",
            "MUST NOT claim that a step was done",
            "`agentspace-ask < request.txt`",
            "16 KiB",
            "main session",
            "A subagent MUST NOT",
            "never Terry's word",
            "MUST NOT hold a secret, a lease ID or an alias",
            "an hour",
            "MUST be run as `agentspace-touch -- <command>`",
            "Terry's global rules follow",
            "If the file ends here",
        ):
            with self.subTest(words):
                found = self.text.find(words, at + 1)
                self.assertGreater(found, at, "Missing, or out of order")
                at = found

    def test_it_says_once_that_it_uses_rfc_2119(self):
        self.assertEqual(self.text.count("RFC 2119"), 1)

    def test_every_line_starts_with_a_capital_or_an_identifier(self):
        starts = re.compile(r"\A(#+ |\s*- )?([A-Z`]|agentspace's )")
        self.assertIsNone(starts.match("- a planted line"), "The check sees a small letter")
        for line in self.lines[1:]:
            if line:
                self.assertRegex(line, starts)


class Installed(unittest.TestCase):
    def setUp(self):
        with open(INSTALL_SH, encoding="utf-8") as fh:
            self.lines = [" ".join(line.split()) for line in fh]

    def test_install_sh_installs_both_files_beside_agentspace_answer(self):
        at = self.lines.index("install -D -m 0755 agentspace-answer /usr/local/bin/agentspace-answer")
        code = [line for line in self.lines[at + 1 :] if not line.startswith("#")]
        self.assertEqual(
            code[:2],
            [
                "install -D -m 0755 agentspace-codex-rules /usr/local/bin/agentspace-codex-rules",
                "install -D -m 0644 codex-rules.md /usr/local/share/agentspace/codex-rules.md",
            ],
        )

    def test_install_sh_does_not_run_the_program(self):
        naming = [line for line in self.lines if NAME in line and not line.startswith("#")]
        self.assertEqual(len(naming), 1, "Its install line is the only one that names it")

    def test_the_program_is_executable(self):
        self.assertTrue(os.stat(os.path.join(SYSTEM, NAME)).st_mode & stat.S_IXUSR)


if __name__ == "__main__":
    unittest.main()
