"""Tests for box/system/gh, box/system/git and install.sh's gh step (E1.10-T01-S05, card #0491; D181 G1,
G5, G6; D182 L3, L4; the design's P12 to P14).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_gh.py

Every expectation is written from the design's pins P12 to P14, never from the wrappers' or the
script's code.

The wrappers (P12, P13) are never installed and never run against GitHub. Each case copies one wrapper
into a throwaway folder and rewrites its one `real=/usr/bin/gh` (or `real=/usr/bin/git`) line to point at
a stand-in, after asserting that the line occurs exactly once. The stand-in is a `#!/bin/sh` script that
records, in a file beside it, its argument count, its arguments, whether GH_TOKEN and GITHUB_TOKEN are
unset, empty, equal to the planted token or something else, and how many of its arguments and
environment entries hold the planted token. It prints one fixed line on each of stdout and stderr and
exits with the code a case asks for. A tripwire folder is first on the wrapper's PATH: a `gh`, `git`,
`ssh` or `sshd` in it only records that it ran and exits 99, and each utility in it records whether the
token was in its arguments or its environment before it runs the real one by its full path. One
case puts a folder of tripwires that run nothing alone on PATH, so a child process of any kind shows.
The token is a made-up one, `github_pat_` and a test marker, and a failing assertion reports a name
or a count, never a value.

The step (P14) runs as a subprocess under AGENTSPACE_INSTALL_ONLY=gh, which runs it alone and exits 0
whatever it did, and AGENTSPACE_GH_ROOT, a folder put before /usr/local/bin. The cases run under umask
077, so a mode the step does not set explicitly shows, and skip as root: a step that left the seam
would reach the real /usr/local/bin.
"""

import os
import shutil
import stat
import subprocess
import tempfile
import unittest
from typing import Any, Literal

HERE = os.path.dirname(os.path.abspath(__file__))
SYSTEM = os.path.normpath(os.path.join(HERE, os.pardir, "system"))
SCRIPT = os.environ.get("AGENTSPACE_INSTALL_SH", os.path.join(SYSTEM, "install.sh"))

# The planted token. It is not a real token.
TOKEN = "github_pat_TESTMARKER4c1e9a7b2d_Qw8ZxLm3NvB5tRy6"
OTHER = "preset_value_TESTMARKER0000"

GIT_HELPER_ARGS = [
    "-c",
    "credential.https://github.com.helper=",
    "-c",
    "credential.https://github.com.helper=!/usr/local/bin/gh auth git-credential",
]

ODD_ARGS = [
    "pr",
    "create",
    "--title",
    "a b  c",
    "",
    "--",
    "it's",
    'say "hi"',
    "$HOME",
    "*",
    "-n",
    "-e",
    "back\\slash",
    "two\nlines",
    "--body=x=y",
    "-",
]

LINE_INSTALLED = "Installed: gh and git use the project's GitHub token when the host has one (installed)"
LINE_THERE = "Installed: gh and git use the project's GitHub token when the host has one (already there)"
WARN_HEAD = "install.sh: warning: the gh and git wrappers are not as pinned: "
WARN_TAIL = "; the host is usable, and the next sync tries again"

STANDIN = r"""#!/bin/sh
d=${0%/*}
IFS= read -r expected < "$d/expected"
IFS= read -r code < "$d/exit"
state() {
  if [ "$1" != set ]; then echo unset
  elif [ -z "$2" ]; then echo empty
  elif [ "$2" = "$expected" ]; then echo equal
  else echo other
  fi
}
in_args=0
: > "$d/args"
for a in "$@"; do
  printf '%s\0' "$a" >> "$d/args"
  case "$a" in *"$expected"*) in_args=$((in_args + 1)) ;; esac
done
in_env=$(/usr/bin/env | /usr/bin/grep -c -F -e "$expected")
{
  echo "argc=$#"
  echo "gh_token=$(state "${GH_TOKEN+set}" "${GH_TOKEN-}")"
  echo "github_token=$(state "${GITHUB_TOKEN+set}" "${GITHUB_TOKEN-}")"
  echo "token_in_args=$in_args"
  echo "token_in_env=$in_env"
} > "$d/record"
echo standin-out
echo standin-err >&2
exit "$code"
"""

TRIPWIRE = r"""#!/bin/sh
d=${0%/*}
name=${0##*/}
case $name in
  gh | git | ssh | sshd) echo "ran $name" >> "$d/log"; exit 99 ;;
esac
IFS= read -r expected < "$d/expected"
n=0
for a in "$@"; do
  case "$a" in *"$expected"*) n=$((n + 1)) ;; esac
done
e=$(/usr/bin/env | /usr/bin/grep -c -F -e "$expected")
echo "util $name args=$n env=$e" >> "$d/log"
exec /usr/bin/$name "$@"
"""

# A tripwire that runs nothing: it records its own name and exits 99. It prints nothing, and reads
# neither its arguments nor its environment.
ONLY_TRIPWIRE = r"""#!/bin/sh
echo "ran ${0##*/}" >> "${0%/*}/log"
exit 99
"""

ONLY_TRIPWIRES = [
    "sed",
    "head",
    "grep",
    "awk",
    "cat",
    "cut",
    "tr",
    "env",
    "printenv",
    "tail",
    "gh",
    "git",
    "ssh",
    "sshd",
]

UTILITIES = ["cat", "head", "tail", "sed", "awk", "grep", "cut", "tr", "env", "dirname", "basename", "test"]


def read_bytes(path):
    with open(path, "rb") as fh:
        return fh.read()


def write_exec(path, text):
    with open(path, "w") as fh:
        fh.write(text)
    os.chmod(path, 0o755)


class WrapperBase(unittest.TestCase):
    """One wrapper, copied into a throwaway folder and pointed at the stand-in."""

    WRAPPER: Any = None  # Any: "gh" or "git" in each case's class

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest("MUST NOT run as root: a wrapper that left its stand-in would reach the real program")
        self.root = tempfile.mkdtemp(prefix="gh-wrapper-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.stand = os.path.join(self.root, "standin")
        self.trip = os.path.join(self.root, "trip")
        self.work = os.path.join(self.root, "work")
        self.home = os.path.join(self.root, "home dir")  # A space in it: an unquoted $HOME shows.
        for d in (self.stand, self.trip, self.work, self.home):
            os.mkdir(d)
        self.standin = os.path.join(self.stand, self.WRAPPER)
        write_exec(self.standin, STANDIN)
        self.put_text(os.path.join(self.stand, "expected"), TOKEN + "\n")
        self.put_text(os.path.join(self.stand, "exit"), "0\n")
        self.put_text(os.path.join(self.trip, "expected"), TOKEN + "\n")
        for name in ["gh", "git", "ssh", "sshd"] + UTILITIES:
            write_exec(os.path.join(self.trip, name), TRIPWIRE)
        source = os.path.join(SYSTEM, self.WRAPPER)
        with open(source) as fh:
            text = fh.read()
        line = "real=/usr/bin/%s" % self.WRAPPER
        self.assertEqual(text.count(line), 1, "The wrapper MUST name its real program on exactly one line")
        self.wrapper = os.path.join(self.root, "wrapper", self.WRAPPER)
        os.mkdir(os.path.dirname(self.wrapper))
        write_exec(self.wrapper, text.replace(line, "real=%s" % self.standin))
        self.env_file = os.path.join(self.home, ".config", "agentspace", "github.env")

    def put_text(self, path, text):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as fh:
            fh.write(text)

    def token_file(self, text="GITHUB_TOKEN=%s\n" % TOKEN, mode=0o600):
        self.put_text(self.env_file, text)
        os.chmod(self.env_file, mode)

    def run_wrapper(self, args=(), env=None, home: Literal[True] | str | None = True, code=0, expected=TOKEN):
        """Runs the wrapper with an environment built from nothing. `home` is True for the throwaway
        home, None for HOME unset, or a string for HOME's value. `env` adds variables."""
        self.put_text(os.path.join(self.stand, "exit"), "%d\n" % code)
        self.put_text(os.path.join(self.stand, "expected"), expected + "\n")
        for name in ("record", "args"):
            path = os.path.join(self.stand, name)
            if os.path.exists(path):
                os.remove(path)
        e = {"PATH": "%s:/usr/bin:/bin" % self.trip, "LC_ALL": "C"}
        if home is True:
            e["HOME"] = self.home
        elif home is not None:
            e["HOME"] = home
        e.update(env or {})
        r = subprocess.run(
            [self.wrapper] + list(args),
            env=e,
            cwd=self.work,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def record(self) -> tuple[Any, Any]:  # Any: a dict and a list, or None each when it never ran
        """What the stand-in recorded: a dict, its arguments, or None when it never ran."""
        path = os.path.join(self.stand, "record")
        if not os.path.exists(path):
            return None, None
        rec = {}
        for ln in read_bytes(path).decode().splitlines():
            key, _, value = ln.partition("=")
            rec[key] = value
        raw = read_bytes(os.path.join(self.stand, "args"))
        args = raw.split(b"\0")[:-1] if raw else []
        return rec, [a.decode("utf-8", "replace") for a in args]

    def tripwire_log(self):
        path = os.path.join(self.trip, "log")
        return read_bytes(path).decode().splitlines() if os.path.exists(path) else []

    def assert_ran_with(self, args, rec, got):
        self.assertIsNotNone(rec, "The stand-in MUST have run")
        self.assertEqual(int(rec["argc"]), len(args), "The argument count")
        self.assertEqual(got, list(args), "The arguments, unchanged")

    def assert_no_program_by_bare_name(self):
        ran = [ln for ln in self.tripwire_log() if ln.startswith("ran ")]
        self.assertEqual(len(ran), 0, "The number of real-program names the wrapper started by a bare name")


class GhWrapper(WrapperBase):
    WRAPPER = "gh"

    def test_the_wrapper_parses_under_the_posix_shell(self):
        # Catches: a bash-only construct, and a shebang that is not the POSIX shell (P12).
        with open(os.path.join(SYSTEM, "gh")) as fh:
            first = fh.readline().rstrip("\n")
        self.assertEqual(first, "#!/bin/sh")
        r = subprocess.run(["/bin/sh", "-n", os.path.join(SYSTEM, "gh")], capture_output=True, timeout=30)
        self.assertEqual(r.returncode, 0)

    def test_the_token_in_the_file_becomes_gh_token_and_the_arguments_are_unchanged(self):
        # Catches: the token not exported (the exec line without it), exported as GITHUB_TOKEN too
        # (P12 sets GH_TOKEN alone), an argument changed, and a variable other than GH_TOKEN left
        # exported holding the token (a stray `export`, or `set -a`).
        self.token_file()
        args = ["pr", "list", "--limit", "5"]
        code, _out, _err = self.run_wrapper(args)
        rec, got = self.record()
        self.assert_ran_with(args, rec, got)
        self.assertEqual(rec["gh_token"], "equal")
        self.assertEqual(rec["github_token"], "unset")
        self.assertEqual(rec["token_in_env"], "1", "The number of environment entries with the token")
        self.assertEqual(rec["token_in_args"], "0", "The number of arguments with the token")
        self.assertEqual(code, 0)
        self.assert_no_program_by_bare_name()

    def test_odd_arguments_pass_through_exactly(self):
        # Catches: `$*` or an unquoted `$@` (splitting, globbing, a lost empty argument), a `shift`,
        # `--` or `-n` eaten, a quote or a backslash reinterpreted.
        self.token_file()
        _code, _out, _err = self.run_wrapper(ODD_ARGS)
        rec, got = self.record()
        self.assert_ran_with(ODD_ARGS, rec, got)

    def test_no_arguments_pass_through_as_none(self):
        # Catches: an empty argument added when there are none (`"$@"` written as `"${1-}"`).
        self.token_file()
        self.run_wrapper([])
        rec, got = self.record()
        self.assert_ran_with([], rec, got)
        self.assertEqual(rec["gh_token"], "equal")

    def test_the_wrapper_prints_nothing_of_its_own_and_the_exit_code_passes_through(self):
        # Catches: a message on either stream, an `exec` that became a plain call that loses the
        # status, and a status mapped to 0 or 1.
        self.token_file()
        for code in (0, 1, 3, 42, 127):
            got_code, out, err = self.run_wrapper(["x"], code=code)
            self.assertEqual((got_code, out, err), (code, "standin-out\n", "standin-err\n"), "exit %d" % code)

    def test_the_first_matching_line_is_used_and_other_lines_are_skipped(self):
        # Catches: the first line of the file taken whatever it is, the last matching line used, and
        # a line that only contains the text, or has a space before it, taken for the token.
        self.token_file(
            "# a comment\nOTHER=1\n GITHUB_TOKEN=indented_value\nXGITHUB_TOKEN=x\n"
            "GITHUB_TOKEN=%s\nGITHUB_TOKEN=second_value\n" % TOKEN
        )
        self.run_wrapper(["x"])
        rec, _got = self.record()
        self.assertEqual(rec["gh_token"], "equal")

    def test_a_value_with_equals_signs_backslashes_dollars_and_spaces_is_kept_whole(self):
        # Catches: `read` without -r (the backslash lost), a value cut at the second `=`, and a value
        # expanded or word-split by the shell.
        value = r"github_pat_a=b\c $d  e*"
        self.token_file("GITHUB_TOKEN=%s\n" % value)
        self.run_wrapper(["x"], expected=value)
        rec, _got = self.record()
        self.assertEqual(rec["gh_token"], "equal")
        self.assertEqual(rec["token_in_args"], "0")

    def test_a_file_with_no_token_line_leaves_gh_token_unset(self):
        # Catches: GH_TOKEN set to the whole line or the whole file when nothing matches.
        for name, text in [
            ("another name", "OTHER=1\n"),
            ("a name in lower case", "github_token=%s\n" % TOKEN),
            ("an indented name", " GITHUB_TOKEN=%s\n" % TOKEN),
            ("an empty file", ""),
            ("an empty value", "GITHUB_TOKEN=\n"),
        ]:
            self.token_file(text)
            code, _out, _err = self.run_wrapper(["x"])
            rec, got = self.record()
            self.assert_ran_with(["x"], rec, got)
            self.assertEqual((rec["gh_token"], rec["github_token"], code), ("unset", "unset", 0), name)

    def test_no_file_leaves_gh_token_unset_and_still_runs_the_program(self):
        # Catches: a missing file ending the wrapper (a `.` of it, or `set -e` on the read).
        code, out, err = self.run_wrapper(["x"], code=5)
        rec, got = self.record()
        self.assert_ran_with(["x"], rec, got)
        self.assertEqual((rec["gh_token"], code, out, err), ("unset", 5, "standin-out\n", "standin-err\n"))

    def test_a_folder_where_the_file_belongs_leaves_gh_token_unset(self):
        # Catches: `-e` where P12 says a readable file (`-f` and `-r`).
        os.makedirs(self.env_file)
        code, _out, err = self.run_wrapper(["x"])
        rec, got = self.record()
        self.assert_ran_with(["x"], rec, got)
        self.assertEqual((rec["gh_token"], code, err), ("unset", 0, "standin-err\n"))

    def test_an_unreadable_file_leaves_gh_token_unset_and_prints_no_error(self):
        # Catches: a `read` from a file that cannot be opened, whose shell error would go to stderr.
        self.token_file(mode=0o000)
        code, out, err = self.run_wrapper(["x"])
        rec, got = self.record()
        self.assert_ran_with(["x"], rec, got)
        self.assertEqual((rec["gh_token"], code, out, err), ("unset", 0, "standin-out\n", "standin-err\n"))

    def test_home_unset_or_empty_does_nothing_but_run_the_program(self):
        # Catches: `set -u` and an unbound HOME (the wrapper ends before it runs the program), and a
        # path built from an empty HOME read as /.config/agentspace/github.env.
        for name, home in [("unset", None), ("empty", "")]:
            code, out, err = self.run_wrapper(ODD_ARGS, home=home, code=7)
            rec, got = self.record()
            self.assert_ran_with(ODD_ARGS, rec, got)
            self.assertEqual(
                (rec["gh_token"], code, out, err), ("unset", 7, "standin-out\n", "standin-err\n"), "HOME %s" % name
            )

    def test_a_set_gh_token_is_left_alone(self):
        # Catches: GH_TOKEN overridden by the file's token (P12: set at all counts as set).
        self.token_file()
        self.run_wrapper(["x"], env={"GH_TOKEN": OTHER})
        rec, _got = self.record()
        self.assertEqual((rec["gh_token"], rec["github_token"]), ("other", "unset"))
        self.assertEqual(rec["token_in_env"], "0", "The number of environment entries with the file's token")

    def test_a_set_github_token_is_left_alone_and_gh_token_stays_unset(self):
        # Catches: GH_TOKEN exported from the file beside a GITHUB_TOKEN the caller set, which gh
        # would then read as GH_TOKEN, ahead of the caller's choice.
        self.token_file()
        self.run_wrapper(["x"], env={"GITHUB_TOKEN": OTHER})
        rec, _got = self.record()
        self.assertEqual((rec["gh_token"], rec["github_token"]), ("unset", "other"))
        self.assertEqual(rec["token_in_env"], "0", "The number of environment entries with the file's token")

    def test_an_empty_gh_token_or_github_token_counts_as_set(self):
        # Catches: `[ -z "$GH_TOKEN" ]` where P12 says set at all, empty included.
        self.token_file()
        self.run_wrapper(["x"], env={"GH_TOKEN": ""})
        rec, _got = self.record()
        self.assertEqual((rec["gh_token"], rec["github_token"]), ("empty", "unset"))
        self.run_wrapper(["x"], env={"GITHUB_TOKEN": ""})
        rec, _got = self.record()
        self.assertEqual((rec["gh_token"], rec["github_token"]), ("unset", "empty"))

    def test_both_set_are_left_alone(self):
        self.token_file()
        self.run_wrapper(["x"], env={"GH_TOKEN": OTHER, "GITHUB_TOKEN": OTHER})
        rec, _got = self.record()
        self.assertEqual((rec["gh_token"], rec["github_token"]), ("other", "other"))

    def test_no_utility_the_wrapper_starts_sees_the_token_and_no_program_runs_by_a_bare_name(self):
        # Catches: the token handed to a child (a `sed`, `cut` or `head` that gets it in an argument or
        # an exported variable): P12 reads it with the shell's own `read`. The tripwire's utilities
        # record the count of arguments and environment entries that hold it.
        self.token_file()
        self.run_wrapper(["x"])
        seen = [ln for ln in self.tripwire_log() if ln.startswith("util ")]
        holding = [ln for ln in seen if "args=0 env=0" not in ln]
        self.assertEqual(len(holding), 0, "The number of utilities that saw the token")
        self.assert_no_program_by_bare_name()

    def test_the_wrapper_starts_no_program_but_the_real_one(self):
        # Catches: the token read by any child process, which then holds it on its stdin, its
        # stdout or its arguments (a `$(sed ... "$file" | head -n 1)` where P12 asks for the
        # shell's own `read`). PATH holds only a folder of tripwires: each records its name and
        # exits 99, and none runs the real utility. The real program is the stand-in, named by
        # its full path on the wrapper's `real=` line.
        only = os.path.join(self.root, "only")
        os.mkdir(only)
        for name in ONLY_TRIPWIRES:
            write_exec(os.path.join(only, name), ONLY_TRIPWIRE)
        self.token_file("# a comment\nOTHER=1\nGITHUB_TOKEN=%s\n" % TOKEN)
        code, out, err = self.run_wrapper(["pr", "list"], env={"PATH": only})
        log = os.path.join(only, "log")
        ran = read_bytes(log).decode().splitlines() if os.path.exists(log) else []
        self.assertEqual(len(ran), 0, "The number of programs the wrapper started from PATH")
        rec, got = self.record()
        self.assert_ran_with(["pr", "list"], rec, got)
        self.assertEqual(rec["gh_token"], "equal")
        self.assertEqual((code, out, err), (0, "standin-out\n", "standin-err\n"))


class GitWrapper(WrapperBase):
    WRAPPER = "git"

    def test_the_wrapper_parses_under_the_posix_shell(self):
        # Catches: a bash-only construct, and a shebang that is not the POSIX shell (P13).
        with open(os.path.join(SYSTEM, "git")) as fh:
            first = fh.readline().rstrip("\n")
        self.assertEqual(first, "#!/bin/sh")
        r = subprocess.run(["/bin/sh", "-n", os.path.join(SYSTEM, "git")], capture_output=True, timeout=30)
        self.assertEqual(r.returncode, 0)

    def test_with_the_file_the_two_helper_options_come_first_and_the_arguments_follow_unchanged(self):
        # Catches: a changed option text, the options after the arguments (git reads them as
        # arguments to the subcommand), an argument changed, and the token in git's argv or environment.
        self.token_file()
        args = ["push", "origin", "main"]
        code, out, err = self.run_wrapper(args)
        rec, got = self.record()
        self.assert_ran_with(GIT_HELPER_ARGS + args, rec, got)
        self.assertEqual(rec["token_in_args"], "0", "The number of arguments with the token")
        self.assertEqual(rec["token_in_env"], "0", "The number of environment entries with the token")
        self.assertEqual((rec["gh_token"], rec["github_token"]), ("unset", "unset"))
        self.assertEqual((code, out, err), (0, "standin-out\n", "standin-err\n"))
        self.assert_no_program_by_bare_name()

    def test_odd_arguments_pass_through_exactly_after_the_options(self):
        # Catches: `$*` or an unquoted `$@`, a lost empty argument, a `--` eaten.
        self.token_file()
        self.run_wrapper(ODD_ARGS)
        rec, got = self.record()
        self.assert_ran_with(GIT_HELPER_ARGS + ODD_ARGS, rec, got)

    def test_no_arguments_still_get_the_options_alone(self):
        # Catches: an empty argument added after the options when there are none.
        self.token_file()
        self.run_wrapper([])
        rec, got = self.record()
        self.assert_ran_with(GIT_HELPER_ARGS, rec, got)

    def test_an_empty_file_still_gets_the_options(self):
        # P13 asks only for a readable file, not for a token in it. Catches: the wrapper reading the
        # file's content to decide (the gh wrapper's rule, which P13 does not copy).
        self.token_file("")
        self.run_wrapper(["status"])
        rec, got = self.record()
        self.assert_ran_with(GIT_HELPER_ARGS + ["status"], rec, got)

    def test_without_the_file_the_arguments_are_passed_alone_and_unchanged(self):
        # Catches: the options added whatever the file is (a git that asks gh for a token on a host
        # that has none).
        _code, _out, _err = self.run_wrapper(ODD_ARGS)
        rec, got = self.record()
        self.assert_ran_with(ODD_ARGS, rec, got)

    def test_a_folder_or_an_unreadable_file_gets_no_options(self):
        # Catches: `-e` where P13 says a readable file.
        os.makedirs(self.env_file)
        self.run_wrapper(["status"])
        rec, got = self.record()
        self.assert_ran_with(["status"], rec, got)
        shutil.rmtree(os.path.join(self.home, ".config"))
        self.token_file(mode=0o000)
        self.run_wrapper(["status"])
        rec, got = self.record()
        self.assert_ran_with(["status"], rec, got)

    def test_home_unset_or_empty_gets_the_arguments_alone(self):
        # Catches: `set -u` and an unbound HOME, and a path built from an empty HOME.
        for name, home in [("unset", None), ("empty", "")]:
            code, out, err = self.run_wrapper(["log", "-1"], home=home, code=4)
            rec, got = self.record()
            self.assert_ran_with(["log", "-1"], rec, got)
            self.assertEqual((code, out, err), (4, "standin-out\n", "standin-err\n"), "HOME %s" % name)

    def test_the_exit_code_passes_through_with_and_without_the_file(self):
        # Catches: a status mapped to 0 or 1, and a message of the wrapper's own on either stream.
        for have_file in (True, False):
            if have_file:
                self.token_file()
            elif os.path.exists(self.env_file):
                os.remove(self.env_file)
            for code in (0, 1, 128, 129, 255):
                got_code, out, err = self.run_wrapper(["x"], code=code)
                self.assertEqual(
                    (got_code, out, err),
                    (code, "standin-out\n", "standin-err\n"),
                    "exit %d, file %s" % (code, have_file),
                )

    def test_a_token_in_the_callers_environment_is_not_added_to_or_taken_from(self):
        # Catches: the git wrapper reading or exporting a token (P13 sets only the two options): a
        # GH_TOKEN the caller set reaches git as it was, and none is made when it was not set.
        self.token_file()
        self.run_wrapper(["x"], env={"GH_TOKEN": OTHER})
        rec, _got = self.record()
        self.assertEqual((rec["gh_token"], rec["github_token"]), ("other", "unset"))
        self.run_wrapper(["x"])
        rec, _got = self.record()
        self.assertEqual((rec["gh_token"], rec["github_token"]), ("unset", "unset"))


# The gh step (P14), driven under AGENTSPACE_INSTALL_ONLY=gh.


class StepBase(unittest.TestCase):
    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest("MUST NOT run as root: a step that left the seam would reach the real /usr/local/bin")
        self.root = tempfile.mkdtemp(prefix="gh-step-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.system = os.path.join(self.root, "system")
        self.groot = os.path.join(self.root, "groot")
        self.cwd = os.path.join(self.root, "cwd")
        self.home = os.path.join(self.root, "home")
        self.tmp = os.path.join(self.root, "tmp")
        for d in (self.system, self.groot, self.cwd, self.home, self.tmp):
            os.mkdir(d)
        self.addCleanup(os.chmod, self.groot, 0o755)
        self.warnings = os.path.join(self.root, "warnings", "install-warnings")
        self.script = os.path.join(self.system, "install.sh")
        shutil.copyfile(SCRIPT, self.script)
        for name in ("gh", "git"):
            shutil.copyfile(os.path.join(SYSTEM, name), os.path.join(self.system, name))
        self.bin = os.path.join(self.groot, "usr", "local", "bin")
        self.gh = os.path.join(self.bin, "gh")
        self.git = os.path.join(self.bin, "git")

    def staged(self, name):
        return read_bytes(os.path.join(SYSTEM, name))

    def mode(self, path):
        return stat.S_IMODE(os.stat(path).st_mode)

    def put(self, path, data, mode=0o755):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as fh:
            fh.write(data)
        os.chmod(path, mode)

    def run_step(self):
        env = {
            "PATH": "/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_ONLY": "gh",
            "AGENTSPACE_GH_ROOT": self.groot,
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
        }
        r = subprocess.run(
            ["bash", "-c", 'umask 077; exec bash "$0"', self.script],
            env=env,
            cwd=self.cwd,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def step(self):
        """Runs the step under the seam, which MUST exit 0 whatever the step did (P14)."""
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The seam's run MUST exit 0 whatever the step did")
        return out, err

    def stat_of(self, path):
        st = os.stat(path)
        return (st.st_ino, st.st_mtime_ns)

    def age(self, *paths):
        for p in paths:
            os.utime(p, (1000000000, 1000000000))

    def tree(self):
        found = []
        for d, dirs, files in os.walk(self.groot):
            found.extend(os.path.relpath(os.path.join(d, n), self.groot) for n in dirs + files)
        return sorted(found)

    def new_files(self):
        return [p for p in self.tree() if p.endswith(".agentspace-new")]

    def read_warnings(self):
        return read_bytes(self.warnings).decode("utf-8", "replace")

    def assert_installed_as_staged(self):
        for name, path in (("gh", self.gh), ("git", self.git)):
            self.assertEqual(read_bytes(path), self.staged(name), "%s's bytes" % name)
            self.assertEqual(self.mode(path), 0o755, "%s's mode" % name)


class GhStepFresh(StepBase):
    def test_both_wrappers_are_installed_as_staged_in_mode_0755_with_one_line(self):
        # Catches: a wrapper not installed, installed with the umask's mode (0600 here) or another
        # mode, a change to its bytes, a first line other than the pinned one, anything on stderr,
        # and a file in the folder but the two.
        out, err = self.step()
        self.assertEqual(out.splitlines(), [LINE_INSTALLED])
        self.assertEqual(err, "")
        self.assert_installed_as_staged()
        self.assertEqual(sorted(os.listdir(self.bin)), ["gh", "git"])
        self.assertEqual(self.new_files(), [])
        self.assertEqual(self.read_warnings(), "")

    def test_a_second_run_changes_nothing_and_says_already_there(self):
        # Catches: a rewrite when nothing differs (the mtime moves, and a reader of the wrapper could
        # meet half of it), and a line that does not say so.
        self.step()
        self.age(self.gh, self.git)
        before = (self.stat_of(self.gh), self.stat_of(self.git))
        out, err = self.step()
        self.assertEqual(out.splitlines(), [LINE_THERE])
        self.assertEqual(err, "")
        self.assertEqual((self.stat_of(self.gh), self.stat_of(self.git)), before)
        self.assertEqual(self.new_files(), [])

    def test_the_header_names_the_gh_seam_as_box_tests_alone(self):
        # Catches: a seam variable the header does not mark as for box/tests alone (D63).
        with open(SCRIPT) as fh:
            head = fh.read().split("set -euo pipefail")[0]
        for want in ("AGENTSPACE_GH_ROOT", "AGENTSPACE_INSTALL_ONLY=gh"):
            self.assertIn(want, head)


class GhStepChanged(StepBase):
    def setUp(self):
        super().setUp()
        self.step()
        self.age(self.gh, self.git)

    def test_a_changed_gh_is_replaced_and_git_is_left_alone(self):
        # Catches: a wrapper not replaced when its bytes differ, and one replaced when they do not.
        self.put(self.gh, b"#!/bin/sh\necho an older wrapper\n")
        self.age(self.gh)
        git_before = self.stat_of(self.git)
        out, err = self.step()
        self.assertEqual(out.splitlines(), [LINE_INSTALLED])
        self.assertEqual(err, "")
        self.assert_installed_as_staged()
        self.assertEqual(self.stat_of(self.git), git_before, "git MUST NOT be rewritten")
        self.assertEqual(self.new_files(), [])

    def test_a_changed_git_is_replaced_and_gh_is_left_alone(self):
        self.put(self.git, self.staged("git") + b"# an addition\n")
        self.age(self.git)
        gh_before = self.stat_of(self.gh)
        out, _err = self.step()
        self.assertEqual(out.splitlines(), [LINE_INSTALLED])
        self.assert_installed_as_staged()
        self.assertEqual(self.stat_of(self.gh), gh_before, "gh MUST NOT be rewritten")
        self.assertEqual(self.new_files(), [])

    def test_a_wrapper_in_the_wrong_mode_is_replaced_though_its_bytes_are_right(self):
        # Catches: a comparison of the bytes alone (P14 also asks for mode 0755).
        for mode in (0o644, 0o700, 0o775, 0o777, 0o4755):
            os.chmod(self.git, mode)
            self.age(self.git)
            out, _err = self.step()
            self.assertEqual(out.splitlines(), [LINE_INSTALLED], "mode %o" % mode)
            self.assert_installed_as_staged()

    def test_a_wrapper_that_is_not_there_is_made(self):
        # Catches: an install that assumes the file is there to compare with.
        os.remove(self.gh)
        out, _err = self.step()
        self.assertEqual(out.splitlines(), [LINE_INSTALLED])
        self.assert_installed_as_staged()
        self.assertEqual(sorted(os.listdir(self.bin)), ["gh", "git"])

    def test_the_replacement_is_one_rename_so_no_reader_meets_half_a_wrapper(self):
        # Catches: a write in place (`cp` or `>` over the destination): the old file's inode is kept
        # when it is written in place, and a rename gives the new file another.
        self.put(self.gh, b"#!/bin/sh\necho an older wrapper\n")
        inode = os.stat(self.gh).st_ino
        self.step()
        self.assertNotEqual(os.stat(self.gh).st_ino, inode)


class GhStepFailures(StepBase):
    def warned(self, err):
        lines = err.splitlines()
        self.assertEqual(len(lines), 1, "The number of lines on stderr")
        self.assertTrue(lines[0].startswith(WARN_HEAD), "The warning's start")
        self.assertTrue(lines[0].endswith(WARN_TAIL), "The warning's end")
        why = lines[0][len(WARN_HEAD) : -len(WARN_TAIL)]
        self.assertNotEqual(why.strip(), "", "The warning gives its reason")
        return lines[0]

    def test_a_folder_that_cannot_be_made_is_one_warning_and_the_run_still_exits_0(self):
        # Catches: the failure exiting 1 (P14: it MUST NOT change install.sh's exit status), a
        # warning of another text, two warnings, the Installed line printed anyway, and a warning
        # missing from the warnings file.
        os.makedirs(os.path.join(self.groot, "usr", "local"))
        with open(os.path.join(self.groot, "usr", "local", "bin"), "w") as fh:
            fh.write("a file where the folder belongs\n")
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The exit code")
        self.assertNotIn("Installed:", out)
        line = self.warned(err)
        self.assertEqual(self.read_warnings(), line + "\n", "The warnings file holds the same line")
        self.assertEqual(self.new_files(), [])

    def test_a_staged_wrapper_that_is_missing_is_one_warning_and_leaves_no_new_file(self):
        # Catches: a failure that leaves its `.agentspace-new` file beside the destination, and one
        # that is silent.
        os.remove(os.path.join(self.system, "git"))
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The exit code")
        self.assertNotIn("Installed:", out)
        line = self.warned(err)
        self.assertEqual(self.read_warnings(), line + "\n")
        self.assertEqual(self.new_files(), [])

    def test_a_destination_folder_that_cannot_be_written_is_one_warning(self):
        # Catches: the same, once the folder is there and the new file cannot be made in it.
        os.makedirs(self.bin)
        os.chmod(self.bin, 0o500)
        self.addCleanup(os.chmod, self.bin, 0o755)
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The exit code")
        self.assertNotIn("Installed:", out)
        self.warned(err)
        self.assertEqual(self.new_files(), [])
        self.assertEqual(os.listdir(self.bin), [])

    def test_a_folder_at_the_destination_is_one_warning_and_leaves_no_new_file(self):
        # Catches: a rename refused by a folder where the wrapper belongs (mv -T) that leaves its
        # `.agentspace-new` file beside the destination, that writes the wrapper into the folder,
        # that is silent, or that prints the Installed line anyway. Each wrapper's turn: a folder
        # at gh's place stops the step before git, and one at git's place after gh is installed.
        for name in ("gh", "git"):
            with self.subTest(name=name):
                shutil.rmtree(self.groot)
                os.mkdir(self.groot)
                dest = os.path.join(self.bin, name)
                os.makedirs(dest)
                self.put(os.path.join(dest, "kept"), b"a file in the folder\n", 0o644)
                code, out, err = self.run_step()
                self.assertEqual(code, 0, "The exit code")
                self.assertNotIn("Installed:", out)
                line = self.warned(err)
                self.assertEqual(self.read_warnings(), line + "\n", "The warnings file holds the same line")
                self.assertEqual(self.new_files(), [], "The .agentspace-new files left behind")
                self.assertTrue(os.path.isdir(dest), "The folder at the destination is left as it was")
                self.assertEqual(os.listdir(dest), ["kept"], "The folder's files")

    def test_a_failed_run_is_not_kept_by_the_next_run_that_works(self):
        # Catches: the warnings file not emptied at the start of a run (the header's rule, which the
        # step MUST NOT break), and a step that cannot recover once the cause is gone.
        os.makedirs(self.bin)
        os.chmod(self.bin, 0o500)
        self.run_step()
        os.chmod(self.bin, 0o755)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err, self.read_warnings()), ([LINE_INSTALLED], "", ""))
        self.assert_installed_as_staged()


class GhStepScript(unittest.TestCase):
    """Text checks of install.sh: where the step is called, and nowhere else."""

    def text(self):
        with open(SCRIPT) as fh:
            return fh.read()

    def test_the_step_runs_after_the_alive_step_and_before_the_environment_step(self):
        # Catches: the step called before proof of life or after the PATH edit (P14), called twice in
        # the main body, or not called at all.
        text = self.text()
        self.assertEqual(text.count("\ngh_step\n"), 1)
        self.assertEqual(text.count("\nalive_step\n"), 1)
        self.assertEqual(text.count("\ninstall_environment\n"), 1)
        self.assertLess(text.index("\nalive_step\n"), text.index("\ngh_step\n"))
        self.assertLess(text.index("\ngh_step\n"), text.index("\ninstall_environment\n"))

    def test_the_seam_runs_the_step_alone_and_exits_0(self):
        # Catches: AGENTSPACE_INSTALL_ONLY=gh falling through to the CA check or a later step.
        self.assertEqual(self.text().count('if [ "$install_only" = gh ]; then\n  gh_step\n  exit 0\nfi'), 1)


if __name__ == "__main__":
    unittest.main()
