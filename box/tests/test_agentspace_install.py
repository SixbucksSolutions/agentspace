"""Tests for box/system/install.sh's /etc/environment edit (E0.12-T02-S03, card #0252, gap #0193).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux (WSL is enough), from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_install.py

The script is driven as a subprocess and MUST NOT be imported. Its path comes from the
AGENTSPACE_INSTALL_SH environment variable, defaulting to ../system/install.sh relative to this
file. Every expectation is written from docs/operator.md ("What sync installs", its PATH edit and
its messages, and the coverage table's #0166 row) and from D61 in docs/decisions.md, never from
the script's code.

The seam (docs/operator.md, for box/tests alone, D63): AGENTSPACE_ENVIRONMENT_FILE names the file
the edit works on, and AGENTSPACE_INSTALL_ONLY=environment runs that one step, its checks and its
Installed: line, and exits with its status. Each test builds a throwaway tree: a folder that
holds the environment file alone, a folder for the script's working directory (which holds no
agentspace_ca.pub, so a script that ignored the seam would stop at once, before it touched the
real /etc), a home and a temp folder. The real /etc is never read or written, and a test MUST NOT
print the values of the environment it builds.

Every test asserts the exit code, the messages and the file, so a script that crashes early
cannot pass a test that only looks for an unchanged file.

The CloudWatch agent step (E1.0-T00-S03, #0287; D120, D121's pins C-VERSION, C-URL, C-SEAM-LINUX,
C-IDEMPOTENT, C-CONFIG and C-FAIL) is tested by the classes from CloudWatchFresh on. Its seam is
AGENTSPACE_INSTALL_ONLY=cloudwatch, which runs that step alone and exits 0 whatever it did, and
AGENTSPACE_CLOUDWATCH_RECORD, which names the record in place of
/etc/agentspace/cloudwatch-agent.json. A copy of install.sh and of the repository's
box/system/cloudwatch-agent.json run from a throwaway folder that holds no agentspace_ca.pub. Every
program the step starts (dpkg, dpkg-query, curl, sha256sum, apt-get, timeout,
amazon-cloudwatch-agent-ctl and systemctl) is a stand-in first on PATH that appends one line per
call to the stand-in folder's `calls` file, its name and then each argument, joined by a tab, so
each case asserts every call exactly, in order. The timeout stand-in records its own call and then
starts the rest, so the ctl's call is asserted with its `timeout -k 10 120` prefix (D121 as
amended, P4's bound), and answers 124 or 137 when a case asks, as timeout does when the limit runs
out. Nothing is fetched, installed or started. Each case names, in a comment, the
plants of target\\runs\\linux\\plants it is meant to fail on.
"""

import json
import os
import re
import shutil
import stat
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.environ.get(
    "AGENTSPACE_INSTALL_SH",
    os.path.join(HERE, os.pardir, "system", "install.sh"),
)
REPO = os.path.normpath(os.path.join(HERE, os.pardir, os.pardir))

CARGO = "/home/ubuntu/.cargo/bin"
LOCAL = "/home/ubuntu/.local/bin"
FNM = "/home/ubuntu/.local/share/fnm/aliases/default/bin"
TOOLS = [CARGO, LOCAL, FNM]
TOOLS_JOINED = ":".join(TOOLS)

UBUNTU_DEFAULT = ("/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:"
                  "/usr/games:/usr/local/games:/snap/bin")
# N1, architect's to confirm: the added line ends with a line feed, also in a file whose other
# lines end in CR LF (N4), since operator.md says only "added at its end".
DEFAULT_LINE = 'PATH="%s:%s"\n' % (UBUNTU_DEFAULT, TOOLS_JOINED)

INSTALLED_ADDED = "Installed: /etc/environment's PATH holds the ubuntu user's tool folders (added)"
INSTALLED_THERE = ("Installed: /etc/environment's PATH holds the ubuntu user's tool folders "
                   "(already there)")


def refused_message(n):
    return ("install.sh: line %d of /etc/environment sets PATH to a value that is neither plain "
            "nor quoted whole; the file is left as it was, so fix that line by hand and run "
            "agentspace-operator sync again" % n)


# Lines that are not PATH lines and MUST come through byte for byte, a comment that mentions
# PATH, names that only end or start like PATH, a stray byte and trailing blanks included.
OTHER_LINES = (b"# A comment that says PATH=\"/must/not/change\"\n"
               b"LANG=en_US.UTF-8\n"
               b"\n"
               b"XPATH=/x/bin\n"
               b"PATH_EXTRA=/y/bin\n"
               b"export EDITOR=vi   \n"
               b"# caf\xe9 \xff\n")


class InstallBase(unittest.TestCase):

    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="install-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.etc = os.path.join(self.root, "etc")
        self.cwd = os.path.join(self.root, "cwd")
        self.home = os.path.join(self.root, "home")
        self.tmp = os.path.join(self.root, "tmp")
        for d in (self.etc, self.cwd, self.home, self.tmp):
            os.mkdir(d)
        self.envfile = os.path.join(self.etc, "environment")

    def write_env(self, data, mode=0o644):
        with open(self.envfile, "wb") as fh:
            fh.write(data)
        os.chmod(self.envfile, mode)

    def read_env(self):
        with open(self.envfile, "rb") as fh:
            return fh.read()

    def run_install(self):
        env = {
            "PATH": "/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_ENVIRONMENT_FILE": self.envfile,
            "AGENTSPACE_INSTALL_ONLY": "environment",
        }
        argv = [SCRIPT]
        if not os.access(SCRIPT, os.X_OK):
            argv = ["bash", SCRIPT]
        r = subprocess.run(argv, env=env, cwd=self.cwd, stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60)
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def install_ok(self, expect_line):
        """Runs the install, asserts exit 0 and the one Installed line, returns nothing."""
        code, out, err = self.run_install()
        self.assertEqual(err, "", "stderr")
        # The seam's path is read as /etc/environment here, so that one wrong word does not fail
        # every test; test_the_installed_line_names_etc_environment_whatever_the_seam_names
        # holds the exact text.
        out = out.replace(self.envfile, "/etc/environment")
        self.assertEqual(out.splitlines(), [expect_line], "stdout")
        self.assertEqual(code, 0, "exit code")

    def install_refused(self, line_no):
        before = self.read_env()
        code, out, err = self.run_install()
        self.assertEqual(code, 1, "exit code")
        # As in install_ok, the seam's path is read as /etc/environment; the exact text is held
        # by test_a_refusal_names_the_file_as_etc_environment_whatever_the_seam_names.
        err = err.replace(self.envfile, "/etc/environment")
        self.assertEqual(err.splitlines(), [refused_message(line_no)], "stderr")
        self.assertNotIn("Installed:", out)
        self.assertEqual(self.read_env(), before, "the file MUST be left as it was")
        self.assertEqual(os.listdir(self.etc), ["environment"], "no temp file left beside it")

    def assert_only_the_file(self):
        self.assertEqual(os.listdir(self.etc), ["environment"], "no temp file left beside it")


def path_line(value, prefix="", suffix="", eol="\n"):
    return ("%sPATH=%s%s%s" % (prefix, value, suffix, eol)).encode()


class NoPathLine(InstallBase):

    def test_file_without_a_path_line_gets_ubuntus_default_then_the_three_folders(self):
        self.write_env(b"LANG=en_US.UTF-8\n")
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), b"LANG=en_US.UTF-8\n" + DEFAULT_LINE.encode())

    def test_default_line_is_quoted_whole_with_every_folder_in_order(self):
        self.write_env(b"LANG=en_US.UTF-8\n")
        self.install_ok(INSTALLED_ADDED)
        last = self.read_env().decode().splitlines()[-1]
        self.assertEqual(
            last,
            'PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/usr/games:'
            '/usr/local/games:/snap/bin:/home/ubuntu/.cargo/bin:/home/ubuntu/.local/bin:'
            '/home/ubuntu/.local/share/fnm/aliases/default/bin"')

    def test_last_line_without_a_newline_gets_a_line_feed_before_the_added_line(self):
        self.write_env(b"LANG=en_US.UTF-8\nLAST=1")
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), b"LANG=en_US.UTF-8\nLAST=1\n" + DEFAULT_LINE.encode())

    def test_last_line_with_a_newline_gets_no_extra_blank_line(self):
        self.write_env(b"LANG=en_US.UTF-8\n")
        self.install_ok(INSTALLED_ADDED)
        self.assertNotIn(b"\n\n", self.read_env())

    def test_a_missing_file_is_created_holding_the_default_line_alone(self):
        self.assertFalse(os.path.exists(self.envfile))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), DEFAULT_LINE.encode())
        self.assert_only_the_file()

    def test_an_empty_file_gets_the_default_line_alone(self):
        self.write_env(b"")
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), DEFAULT_LINE.encode())

    def test_lines_that_are_not_path_lines_are_left_byte_for_byte_and_in_order(self):
        # A commented PATH, XPATH= and PATH_EXTRA= are not PATH lines, so the file has none.
        self.write_env(OTHER_LINES)
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), OTHER_LINES + DEFAULT_LINE.encode())

    def test_the_changed_file_is_mode_0644_and_nothing_is_left_beside_it(self):
        self.write_env(b"LANG=en_US.UTF-8\n", mode=0o600)
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(stat.S_IMODE(os.stat(self.envfile).st_mode), 0o644)
        self.assert_only_the_file()

    def test_a_second_run_finds_nothing_to_add_and_leaves_the_file_byte_for_byte(self):
        self.write_env(OTHER_LINES)
        self.install_ok(INSTALLED_ADDED)
        first = self.read_env()
        self.install_ok(INSTALLED_THERE)
        self.assertEqual(self.read_env(), first)

    def test_a_second_run_over_a_created_file_says_already_there(self):
        self.install_ok(INSTALLED_ADDED)
        first = self.read_env()
        self.install_ok(INSTALLED_THERE)
        self.assertEqual(self.read_env(), first)


class ExistingPathLine(InstallBase):

    def test_an_existing_path_line_keeps_its_value_and_gains_the_three_folders_in_order(self):
        self.write_env(b"LANG=en_US.UTF-8\n" + path_line('"/usr/local/bin:/usr/bin"') +
                       b"LAST=1\n")
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(
            self.read_env(),
            b"LANG=en_US.UTF-8\n" + path_line('"/usr/local/bin:/usr/bin:%s"' % TOOLS_JOINED) +
            b"LAST=1\n")

    def test_an_existing_path_line_does_not_get_a_default_line_added(self):
        self.write_env(path_line('"/usr/bin"'))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env().count(b"PATH="), 1)

    def test_a_folder_already_present_is_not_added_again(self):
        self.write_env(path_line('"/usr/bin:%s"' % LOCAL))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(),
                         path_line('"/usr/bin:%s:%s:%s"' % (LOCAL, CARGO, FNM)))

    def test_a_missing_folder_goes_after_the_value_and_the_others_keep_their_order(self):
        self.write_env(path_line('"/usr/bin:%s"' % CARGO))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line('"/usr/bin:%s:%s:%s"' % (CARGO, LOCAL, FNM)))

    def test_a_line_holding_every_folder_is_not_changed_and_says_already_there(self):
        data = OTHER_LINES + path_line('"/usr/bin:%s"' % TOOLS_JOINED)
        self.write_env(data)
        self.install_ok(INSTALLED_THERE)
        self.assertEqual(self.read_env(), data)

    def test_the_folders_in_another_order_count_as_present(self):
        data = path_line('"%s:%s:%s:/usr/bin"' % (FNM, LOCAL, CARGO))
        self.write_env(data)
        self.install_ok(INSTALLED_THERE)
        self.assertEqual(self.read_env(), data)

    def test_a_file_the_install_would_not_change_is_not_touched(self):
        data = path_line('"/usr/bin:%s"' % TOOLS_JOINED)
        self.write_env(data, mode=0o640)
        os.utime(self.envfile, (1000000000, 1000000000))
        before = os.stat(self.envfile)
        self.install_ok(INSTALLED_THERE)
        after = os.stat(self.envfile)
        self.assertEqual(self.read_env(), data)
        self.assertEqual((after.st_ino, after.st_mtime_ns, stat.S_IMODE(after.st_mode)),
                         (before.st_ino, before.st_mtime_ns, 0o640))

    def test_a_second_run_over_an_edited_line_changes_nothing(self):
        self.write_env(OTHER_LINES + path_line('"/usr/bin"'))
        self.install_ok(INSTALLED_ADDED)
        first = self.read_env()
        self.install_ok(INSTALLED_THERE)
        self.assertEqual(self.read_env(), first)

    def test_every_other_line_is_left_byte_for_byte_and_in_order(self):
        self.write_env(OTHER_LINES + path_line('"/usr/bin"') + b"TAIL=1\n")
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(
            self.read_env(),
            OTHER_LINES + path_line('"/usr/bin:%s"' % TOOLS_JOINED) + b"TAIL=1\n")

    def test_every_path_line_gains_the_folders(self):
        self.write_env(path_line('"/usr/bin"') + b"MID=1\n" + path_line("/bin"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(
            self.read_env(),
            path_line('"/usr/bin:%s"' % TOOLS_JOINED) + b"MID=1\n" +
            path_line("/bin:%s" % TOOLS_JOINED))

    def test_a_plain_value_gains_the_folders_with_no_quotes_added(self):
        self.write_env(path_line("/usr/bin:/bin"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line("/usr/bin:/bin:%s" % TOOLS_JOINED))

    def test_export_is_kept_on_a_plain_value(self):
        self.write_env(path_line("/usr/bin", prefix="export "))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line("/usr/bin:%s" % TOOLS_JOINED, prefix="export "))

    def test_export_is_kept_on_a_quoted_value(self):
        self.write_env(path_line('"/usr/bin"', prefix="export "))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(),
                         path_line('"/usr/bin:%s"' % TOOLS_JOINED, prefix="export "))

    def test_single_quotes_are_kept_and_the_folders_go_inside_them(self):
        self.write_env(path_line("'/usr/bin'"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line("'/usr/bin:%s'" % TOOLS_JOINED))

    def test_double_quotes_are_kept_and_the_folders_go_inside_them(self):
        self.write_env(path_line('"/usr/bin"'))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line('"/usr/bin:%s"' % TOOLS_JOINED))

    def test_leading_whitespace_before_path_is_kept(self):
        self.write_env(path_line('"/usr/bin"', prefix="  \t"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line('"/usr/bin:%s"' % TOOLS_JOINED, prefix="  \t"))

    def test_leading_whitespace_and_export_are_both_kept(self):
        self.write_env(path_line("/usr/bin", prefix="  export "))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(),
                         path_line("/usr/bin:%s" % TOOLS_JOINED, prefix="  export "))

    def test_a_trailing_comment_after_a_quoted_value_is_kept_with_its_blanks(self):
        self.write_env(path_line('"/usr/bin"', suffix="   # the system's own"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(
            self.read_env(),
            path_line('"/usr/bin:%s"' % TOOLS_JOINED, suffix="   # the system's own"))

    def test_a_trailing_comment_after_a_plain_value_is_kept_with_its_blanks(self):
        self.write_env(path_line("/usr/bin", suffix=" \t# a note"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(),
                         path_line("/usr/bin:%s" % TOOLS_JOINED, suffix=" \t# a note"))

    def test_a_quote_character_inside_the_comment_does_not_refuse_the_line(self):
        # The value is what comes before the first #, so the apostrophe is not in it.
        self.write_env(path_line("/usr/bin", suffix="  # it's mine"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(),
                         path_line("/usr/bin:%s" % TOOLS_JOINED, suffix="  # it's mine"))

    def test_a_line_holding_every_folder_with_a_comment_is_not_changed(self):
        data = path_line('"/usr/bin:%s"' % TOOLS_JOINED, suffix="  # all there")
        self.write_env(data)
        self.install_ok(INSTALLED_THERE)
        self.assertEqual(self.read_env(), data)

    def test_a_cr_line_ending_is_kept_after_a_quoted_value(self):
        self.write_env(b"LANG=en_US.UTF-8\r\n" + path_line('"/usr/bin"', eol="\r\n") +
                       b"LAST=1\r\n")
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(
            self.read_env(),
            b"LANG=en_US.UTF-8\r\n" + path_line('"/usr/bin:%s"' % TOOLS_JOINED, eol="\r\n") +
            b"LAST=1\r\n")

    def test_a_cr_line_ending_is_kept_after_a_plain_value_and_is_not_read_as_part_of_it(self):
        self.write_env(path_line("/usr/bin", eol="\r\n"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line("/usr/bin:%s" % TOOLS_JOINED, eol="\r\n"))

    def test_a_cr_line_ending_is_kept_after_a_comment(self):
        self.write_env(path_line('"/usr/bin"', suffix=" # c", eol="\r\n"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(),
                         path_line('"/usr/bin:%s"' % TOOLS_JOINED, suffix=" # c", eol="\r\n"))

    def test_a_cr_line_holding_every_folder_is_not_changed(self):
        data = path_line('"/usr/bin:%s"' % TOOLS_JOINED, eol="\r\n")
        self.write_env(data)
        self.install_ok(INSTALLED_THERE)
        self.assertEqual(self.read_env(), data)

    def test_a_cr_file_without_a_path_line_gets_the_default_line(self):
        # The added line is the install's own; the file's other lines are left as they were.
        self.write_env(b"LANG=en_US.UTF-8\r\n")
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), b"LANG=en_US.UTF-8\r\n" + DEFAULT_LINE.encode())

    def test_a_path_line_that_is_the_last_line_without_a_newline_is_edited_in_place(self):
        # N2, architect's to confirm: the line keeps its ending, which is none.
        self.write_env(b"LANG=en_US.UTF-8\n" + path_line('"/usr/bin"', eol=""))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(),
                         b"LANG=en_US.UTF-8\n" + path_line('"/usr/bin:%s"' % TOOLS_JOINED, eol=""))

    def test_the_changed_file_is_mode_0644_and_nothing_is_left_beside_it(self):
        self.write_env(path_line('"/usr/bin"'), mode=0o600)
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(stat.S_IMODE(os.stat(self.envfile).st_mode), 0o644)
        self.assert_only_the_file()


class RefusedValue(InstallBase):
    """A PATH value neither plain nor quoted whole fails the install with the file as it was."""

    def refuse(self, value, prefix="", suffix=""):
        self.write_env(b"LANG=en_US.UTF-8\n" + path_line(value, prefix=prefix, suffix=suffix) +
                       b"LAST=1\n")
        self.install_refused(2)

    def test_a_quote_that_is_never_closed_is_refused(self):
        self.refuse('"/usr/bin')

    def test_a_closing_quote_with_no_opening_one_is_refused(self):
        self.refuse('/usr/bin"')

    def test_quotes_that_do_not_match_are_refused(self):
        self.refuse("\"/usr/bin'")

    def test_a_quote_character_inside_a_plain_value_is_refused(self):
        self.refuse('/usr/b"in:/bin')

    def test_a_second_pair_of_quotes_is_refused(self):
        self.refuse('"/usr/bin":"/bin"')

    def test_a_quote_character_inside_a_quoted_value_is_refused(self):
        self.refuse("\"/usr/b'in\"")

    def test_a_refused_value_with_export_is_refused(self):
        self.refuse('"/usr/bin', prefix="export ")

    def test_a_hash_inside_quotes_cuts_the_value_and_leaves_an_unclosed_quote(self):
        # N3, architect's to confirm: the value is what comes before the first #, so
        # "/a#b" reads as "/a, which is neither plain nor quoted whole.
        self.refuse('"/usr/b#in"')

    def test_the_line_number_counts_from_1_for_a_first_line(self):
        self.write_env(path_line('"/usr/bin') + b"LAST=1\n")
        self.install_refused(1)

    def test_the_line_number_is_the_refused_lines_among_blank_and_comment_lines(self):
        self.write_env(b"# one\n\nLANG=en_US.UTF-8\n" + path_line("'/usr/bin"))
        self.install_refused(4)

    def test_a_file_with_a_good_line_before_the_refused_one_is_left_wholly_as_it_was(self):
        self.write_env(path_line('"/usr/bin"') + b"MID=1\n" + path_line('"/bin') + b"LAST=1\n")
        self.install_refused(3)

    def test_a_refused_file_ending_without_a_newline_is_left_as_it_was(self):
        self.write_env(b"LANG=en_US.UTF-8\n" + path_line('"/usr/bin', eol=""))
        self.install_refused(2)

    def test_a_refused_cr_line_is_refused_with_its_number(self):
        self.write_env(b"A=1\r\n" + path_line('"/usr/bin', eol="\r\n"))
        self.install_refused(2)

    def test_a_refusal_names_the_file_as_etc_environment_whatever_the_seam_names(self):
        self.write_env(path_line('"/usr/bin'))
        code, out, err = self.run_install()
        self.assertEqual(code, 1)
        self.assertIn("of /etc/environment sets PATH", err)
        self.assertNotIn(self.root, err)


class NothingElse(InstallBase):

    def snapshot(self):
        tree = []
        for d, dirs, files in os.walk(self.root):
            dirs.sort()
            for f in sorted(files):
                tree.append(os.path.relpath(os.path.join(d, f), self.root))
        return tree

    def check_only_the_file_changed(self, data):
        if data is not None:
            self.write_env(data)
        self.install_ok(INSTALLED_ADDED)
        # The environment file is the only file anywhere in the throwaway tree, and the working
        # directory, home and temp folders hold nothing.
        self.assertEqual(self.snapshot(), [os.path.join("etc", "environment")])
        for d in (self.cwd, self.home, self.tmp):
            self.assertEqual(os.listdir(d), [], "folder MUST stay empty")

    def test_an_edit_writes_only_the_environment_file(self):
        self.check_only_the_file_changed(path_line('"/usr/bin"'))

    def test_adding_a_line_writes_only_the_environment_file(self):
        self.check_only_the_file_changed(b"LANG=en_US.UTF-8\n")

    def test_creating_the_file_writes_only_the_environment_file(self):
        self.check_only_the_file_changed(None)

    def test_a_run_that_changes_nothing_writes_nothing(self):
        self.write_env(path_line('"/usr/bin:%s"' % TOOLS_JOINED))
        self.install_ok(INSTALLED_THERE)
        self.assertEqual(self.snapshot(), [os.path.join("etc", "environment")])
        for d in (self.cwd, self.home, self.tmp):
            self.assertEqual(os.listdir(d), [], "folder MUST stay empty")

    def test_a_refused_run_writes_nothing_but_leaves_the_file(self):
        self.write_env(path_line('"/usr/bin'))
        code, out, err = self.run_install()
        self.assertEqual(code, 1)
        # The refusal itself, so a run that stops for any other reason does not pass.
        self.assertEqual(err.splitlines(), [refused_message(1)], "stderr")
        self.assertEqual(self.snapshot(), [os.path.join("etc", "environment")])
        for d in (self.cwd, self.home, self.tmp):
            self.assertEqual(os.listdir(d), [], "folder MUST stay empty")

    def test_the_installed_line_names_etc_environment_whatever_the_seam_names(self):
        # N5, architect's to confirm: the seam changes where the file is, never a message's text.
        self.write_env(b"LANG=en_US.UTF-8\n")
        code, out, err = self.run_install()
        self.assertEqual(out.splitlines(), [INSTALLED_ADDED])
        self.assertEqual(err, "")
        self.assertEqual(code, 0)

    def test_the_run_prints_one_installed_line_and_no_other_step_s_line(self):
        self.write_env(b"LANG=en_US.UTF-8\n")
        code, out, err = self.run_install()
        self.assertEqual(len(out.splitlines()), 1)
        self.assertTrue(out.startswith("Installed: "))


CA_MISSING = ("install.sh: agentspace_ca.pub is missing; run agentspace-operator sync, which "
              "sends it")


class WithNoSeam(unittest.TestCase):
    """P5: with neither seam variable set, install.sh takes a host's full install path.

    A copy of the script runs from a throwaway folder that holds it alone, so its first check,
    operator.md's "Fails at once if agentspace_ca.pub is missing or empty", stops it before any
    step that writes /etc.
    """

    def test_with_neither_seam_variable_the_install_stops_at_the_ca_check(self):
        # As root, a script whose CA check were broken would go on to write /etc; as any other
        # user it cannot, so the real /etc stays out of reach however the script behaves.
        if os.geteuid() == 0:
            self.skipTest("MUST NOT run as root: a broken CA check would reach the real /etc")
        root = tempfile.mkdtemp(prefix="install-noseam-")
        self.addCleanup(shutil.rmtree, root, ignore_errors=True)
        folder = os.path.join(root, "system")
        home = os.path.join(root, "home")
        tmp = os.path.join(root, "tmp")
        for d in (folder, home, tmp):
            os.mkdir(d)
        copy = os.path.join(folder, "install.sh")
        shutil.copyfile(SCRIPT, copy)
        # The guard that keeps the real /etc out of reach: the script's folder has no CA key.
        self.assertFalse(os.path.exists(os.path.join(folder, "agentspace_ca.pub")),
                         "the folder MUST hold no CA key")
        self.assertEqual(os.listdir(folder), ["install.sh"])
        env = {"PATH": "/usr/local/bin:/usr/bin:/bin", "HOME": home, "TMPDIR": tmp, "LC_ALL": "C"}
        before = sorted(os.path.relpath(os.path.join(d, f), root)
                        for d, _, files in os.walk(root) for f in files)
        r = subprocess.run(["bash", copy], env=env, cwd=root, stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60)
        after = sorted(os.path.relpath(os.path.join(d, f), root)
                       for d, _, files in os.walk(root) for f in files)
        self.assertEqual(r.stderr.decode("utf-8", "replace").splitlines(), [CA_MISSING], "stderr")
        self.assertEqual(r.stdout, b"", "stdout")
        self.assertEqual(r.returncode, 1, "exit code")
        self.assertEqual(after, before, "the run MUST write nothing")


# The CloudWatch agent step (E1.0-T00-S03, #0287). Every expected value below is written from
# D121 and operator.md ("What sync installs" and "Which CloudWatch agent a host gets"), never from
# the script's code.

CW_VERSION = "1.300075.0b2061"
CW_DEB_VERSION = CW_VERSION + "-1"
CW_BASE = "https://amazoncloudwatch-agent.s3.amazonaws.com"
CW_SHA256 = {
    "arm64": "05ab93819738c616baf7680693e56de0107225edb5371586b1b4d4d7042054db",
    "amd64": "7b22430a255ebdeae68398f83b1e36d10194c5dc8824526c0d4f26ce3b6ea696",
}
CW_PINNED_LINE = "install ok installed\t" + CW_DEB_VERSION
CW_UNIT = "amazon-cloudwatch-agent.service"
CW_CONFIG = os.path.join(REPO, "box", "system", "cloudwatch-agent.json")
OPERATOR_MD = os.path.join(REPO, "docs", "operator.md")

VERSION_SHAPE = re.compile(r"^1\.[0-9]+\.[0-9]+b[0-9]+$")
DEB_VERSION_SHAPE = re.compile(r"^1\.[0-9]+\.[0-9]+b[0-9]+-[0-9]+$")
HASH_SHAPE = re.compile(r"^[0-9a-f]{64}$")


def cw_url(arch):
    return "%s/ubuntu/%s/%s/amazon-cloudwatch-agent.deb" % (CW_BASE, arch, CW_VERSION)


def cw_installed(state):
    return ("Installed: CloudWatch agent %s sends memory and disk to CWAgent every 60 seconds (%s)"
            % (CW_VERSION, state))


def cw_warning(reason):
    return ("install.sh: warning: the CloudWatch agent was not set up: %s; memory is not "
            "reported, the host is usable, and the next sync tries again" % reason)


def cw_mismatch(arch, actual):
    return cw_warning("amazon-cloudwatch-agent.deb from %s has SHA-256 %s, not the pinned %s; it "
                      "was removed and nothing was installed"
                      % (cw_url(arch), actual, CW_SHA256[arch]))


# The calls, as the stand-ins record them: the program's name, then each argument.
CALL_QUERY = ("dpkg-query", "-W", "-f", "${Status}\\t${Version}\\n", "amazon-cloudwatch-agent")
CALL_ENABLED_Q = ("systemctl", "is-enabled", "--quiet", CW_UNIT)
CALL_ACTIVE_Q = ("systemctl", "is-active", "--quiet", CW_UNIT)
CALL_ENABLED = ("systemctl", "is-enabled", CW_UNIT)
CALL_ACTIVE = ("systemctl", "is-active", CW_UNIT)
CALL_ARCH = ("dpkg", "--print-architecture")
READINGS = [CALL_QUERY, CALL_ENABLED_Q, CALL_ACTIVE_Q]
CHECK_AFTER = [CALL_QUERY, CALL_ENABLED, CALL_ACTIVE]


def call_curl(deb, url):
    return ("curl", "-fsSL", "--proto", "=https", "--tlsv1.2", "--connect-timeout", "20",
            "--max-time", "600", "-o", deb, url)


def call_sha(deb):
    return ("sha256sum", deb)


def call_apt(deb):
    return ("apt-get", "DEBIAN_FRONTEND=noninteractive", "install", "-y", "-q",
            "--allow-downgrades", "-o", "DPkg::Lock::Timeout=300", deb)


def call_ctl(system):
    return ("amazon-cloudwatch-agent-ctl", "-a", "fetch-config", "-m", "ec2", "-c",
            "file:" + os.path.join(system, "cloudwatch-agent.json"), "-s")


def calls_apply(system):
    """The apply as D121 (as amended) rules it: timeout's own call, `timeout -k 10 120` and then
    the ctl's call exactly, and the ctl's call as timeout starts it."""
    return [("timeout", "-k", "10", "120") + call_ctl(system), call_ctl(system)]


CTL_TIMED_OUT = ("amazon-cloudwatch-agent-ctl did not finish applying cloudwatch-agent.json within "
                 "120 seconds and was stopped")


# The stand-ins. Each appends its call to `calls` in its own folder and answers from files there,
# printing on the stream the real program prints to.
STANDIN_HEAD = r"""#!/bin/bash
d="$(cd "$(dirname "$0")" && pwd)"
record() { { printf '%s' "$1"; shift; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/calls"; }
"""

STANDINS = {
    # `dpkg --print-architecture` prints the folder's `arch`.
    "dpkg": r"""record dpkg "$@"
if [ "$*" = "--print-architecture" ]; then cat "$d/arch"; exit 0; fi
echo "dpkg: the stand-in takes --print-architecture alone" >&2
exit 2
""",
    # Prints `installed`, or fails as dpkg-query does for a package it does not know.
    "dpkg-query": r"""record dpkg-query "$@"
if [ -e "$d/installed" ]; then cat "$d/installed"; exit 0; fi
echo "dpkg-query: no packages found matching amazon-cloudwatch-agent" >&2
exit 1
""",
    # Copies `package` to the file after -o, or fails with `curl-exit` as curl does. It writes only
    # inside the case's temp folder (`tmp-root`): any other file is refused as curl refuses a file
    # it cannot write (exit 23), so a planted step that lost its folder writes nothing outside the
    # case's tree.
    "curl": r"""record curl "$@"
out=""
while [ $# -gt 0 ]; do
  case "$1" in -o) out="$2"; shift 2; continue ;; esac
  shift
done
if [ -e "$d/curl-exit" ]; then
  echo "curl: (22) The requested URL returned error: 404" >&2
  exit "$(cat "$d/curl-exit")"
fi
case "$out" in
  "$(cat "$d/tmp-root")"/*) ;;
  *) echo "curl: (23) Failure writing output to destination" >&2; exit 23 ;;
esac
cp "$d/package" "$out"
""",
    # Prints the folder's `sha256` as the file's hash, and keeps the bytes it was given.
    "sha256sum": r"""record sha256sum "$@"
cp "$1" "$d/hashed"
printf '%s  %s\n' "$(cat "$d/sha256")" "$1"
""",
    # Records DEBIAN_FRONTEND as its first field, keeps the bytes it was given, and on success
    # leaves `apt-installs`'s version installed.
    "apt-get": r"""{ printf 'apt-get\tDEBIAN_FRONTEND=%s' "${DEBIAN_FRONTEND-unset}"; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/calls"
echo "Reading package lists..."
last=""
for a in "$@"; do last=$a; done
cp "$last" "$d/apt-got" 2>/dev/null || true
code=0
if [ -e "$d/apt-exit" ]; then code=$(cat "$d/apt-exit"); fi
if [ "$code" = 0 ]; then printf 'install ok installed\t%s\n' "$(cat "$d/apt-installs")" > "$d/installed"; fi
exit "$code"
""",
    # Prints the real ctl's opening line, exits `ctl-exit`, and with -s on success leaves the
    # unit enabled and active unless the folder holds `ctl-no-start`.
    "amazon-cloudwatch-agent-ctl": r"""record amazon-cloudwatch-agent-ctl "$@"
echo "****** processing amazon-cloudwatch-agent ******"
code=0
if [ -e "$d/ctl-exit" ]; then code=$(cat "$d/ctl-exit"); fi
if [ "$code" = 0 ] && [ ! -e "$d/ctl-no-start" ]; then
  for a in "$@"; do
    if [ "$a" = -s ]; then : > "$d/enabled"; : > "$d/active"; fi
  done
fi
exit "$code"
""",
    # Records its own call, then skips its options (-k and -s with their values, the long ones)
    # and the duration, and starts the rest of its arguments as the real timeout does. It exits
    # with that program's status, or with `timeout-exit` when the folder holds it (124 as the real
    # timeout answers when the limit ran out, 137 when -k's kill was needed). Like the real one, it
    # prints nothing of its own.
    "timeout": r"""record timeout "$@"
while [ $# -gt 0 ]; do
  case "$1" in
    -k | -s) if [ $# -lt 3 ]; then break; fi; shift 2 ;;
    --*) shift ;;
    *) break ;;
  esac
done
if [ $# -lt 2 ]; then echo "timeout: the stand-in takes a duration and a command" >&2; exit 125; fi
shift
code=0
"$@" || code=$?
if [ -e "$d/timeout-exit" ]; then code=$(cat "$d/timeout-exit"); fi
exit "$code"
""",
    # is-enabled and is-active answer from `enabled` and `active`, printing nothing with --quiet.
    "systemctl": r"""record systemctl "$@"
quiet=0
verb=""
for a in "$@"; do
  case "$a" in --quiet) quiet=1 ;; -*) ;; *) if [ -z "$verb" ]; then verb=$a; fi ;; esac
done
case "$verb" in
  is-active)
    if [ -e "$d/active" ]; then [ "$quiet" = 1 ] || echo active; exit 0; fi
    [ "$quiet" = 1 ] || echo inactive
    exit 3 ;;
  is-enabled)
    if [ -e "$d/enabled" ]; then [ "$quiet" = 1 ] || echo enabled; exit 0; fi
    [ "$quiet" = 1 ] || echo disabled
    exit 1 ;;
esac
exit 0
""",
}


class CloudWatchBase(unittest.TestCase):
    """A throwaway tree: the script and the config, the stand-ins, the record's folder, a working
    directory, a home and a temp folder. The stand-ins start as an arm64 host with no agent,
    whose download is a stand-in package that sha256sum gives the pinned hash."""

    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="install-cw-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.system = os.path.join(self.root, "system")
        self.stubs = os.path.join(self.root, "stubs")
        self.etc = os.path.join(self.root, "etc")
        self.cwd = os.path.join(self.root, "cwd")
        self.home = os.path.join(self.root, "home")
        self.tmp = os.path.join(self.root, "tmp")
        for d in (self.system, self.stubs, self.etc, self.cwd, self.home, self.tmp):
            os.mkdir(d)
        self.record = os.path.join(self.etc, "agentspace", "cloudwatch-agent.json")
        self.script = os.path.join(self.system, "install.sh")
        shutil.copyfile(SCRIPT, self.script)
        shutil.copyfile(CW_CONFIG, os.path.join(self.system, "cloudwatch-agent.json"))
        with open(CW_CONFIG, "rb") as fh:
            self.config = fh.read()
        for name, body in STANDINS.items():
            p = os.path.join(self.stubs, name)
            with open(p, "w") as fh:
                fh.write(STANDIN_HEAD + body)
            os.chmod(p, 0o755)
        self.package = b"A stand-in amazon-cloudwatch-agent.deb\n"
        self.stub_file("package", self.package)
        self.set_arch("arm64")
        self.stub_file("apt-installs", CW_DEB_VERSION + "\n")
        self.stub_file("tmp-root", self.tmp)
        # The folder TMPDIR names for the run: the case's temp folder unless a case names another.
        self.tmpdir = self.tmp

    # Scenario helpers.
    def stub_file(self, name, data):
        with open(os.path.join(self.stubs, name), "wb" if isinstance(data, bytes) else "w") as fh:
            fh.write(data)

    def set_arch(self, arch, sha256=None):
        """The host's architecture, and the hash sha256sum gives: that arch's pin by default."""
        self.stub_file("arch", arch + "\n")
        self.stub_file("sha256", sha256 if sha256 is not None else CW_SHA256.get(arch, "0" * 64))

    def set_installed(self, line):
        self.stub_file("installed", line + "\n")

    def set_running(self, enabled=True, active=True):
        for name, on in (("enabled", enabled), ("active", active)):
            p = os.path.join(self.stubs, name)
            if on:
                open(p, "w").close()
            elif os.path.exists(p):
                os.remove(p)

    def set_record(self, data):
        os.makedirs(os.path.dirname(self.record), exist_ok=True)
        with open(self.record, "wb") as fh:
            fh.write(data)

    def set_already_there(self):
        self.set_installed(CW_PINNED_LINE)
        self.set_record(self.config)
        self.set_running()

    def calls(self):
        p = os.path.join(self.stubs, "calls")
        if not os.path.exists(p):
            return []
        with open(p) as fh:
            return [tuple(ln.rstrip("\n").split("\t")) for ln in fh if ln.strip()]

    def run_step(self, only="cloudwatch"):
        env = {
            "PATH": self.stubs + ":/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmpdir,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_ONLY": only,
            "AGENTSPACE_CLOUDWATCH_RECORD": self.record,
        }
        r = subprocess.run(["bash", self.script], env=env, cwd=self.cwd, stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60)
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def step(self):
        """Runs the step under the seam, which MUST exit 0 whatever the step did (C-FAIL)."""
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The seam's run MUST exit 0 whatever the step did")
        return out, err

    def downloaded(self):
        """The file curl was told to write: a file in a folder mktemp -d made in the temp folder."""
        curls = [c for c in self.calls() if c[0] == "curl"]
        self.assertEqual(len(curls), 1, "One curl call")
        deb = curls[0][curls[0].index("-o") + 1]
        self.assertEqual(os.path.basename(deb), "amazon-cloudwatch-agent.deb")
        self.assertEqual(os.path.dirname(os.path.dirname(deb)), self.tmp,
                         "The download MUST be in a folder mktemp -d made in the temp folder")
        return deb

    def fresh_calls(self, arch, deb):
        return (READINGS + [CALL_ARCH, call_curl(deb, cw_url(arch)), call_sha(deb), call_apt(deb)]
                + calls_apply(self.system) + CHECK_AFTER)

    def read_record(self):
        with open(self.record, "rb") as fh:
            return fh.read()


class CloudWatchFresh(CloudWatchBase):
    """A host with no agent: the pinned package for its architecture fetched, checked, installed
    and applied."""

    def test_arm64_every_call_exactly_in_order(self):
        # Plants: L-LATEST, L-ORDER, L-NOS, L-CTLWAIT, L-CTLSECS, L-NOKILL, L-APTWAIT.
        self.step()
        self.assertEqual(self.calls(), self.fresh_calls("arm64", self.downloaded()))

    def test_amd64_every_call_exactly_in_order(self):
        # Plant: L-ARCH (the two hashes swapped refuse the amd64 package).
        self.set_arch("amd64")
        self.step()
        self.assertEqual(self.calls(), self.fresh_calls("amd64", self.downloaded()))

    def test_amd64_prints_its_installed_line_alone(self):
        # Plant: L-ARCH.
        self.set_arch("amd64")
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([cw_installed("installed")], ""))

    def test_arm64_prints_its_installed_line_alone(self):
        # Plant: L-QUIET (the programs' own output let through to stdout).
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([cw_installed("installed")], ""))

    def test_the_file_hashed_and_installed_is_the_one_downloaded(self):
        # Plant: L-HASHFILE (another file hashed than the one downloaded).
        self.step()
        with open(os.path.join(self.stubs, "hashed"), "rb") as fh:
            hashed = fh.read()
        with open(os.path.join(self.stubs, "apt-got"), "rb") as fh:
            installed = fh.read()
        self.assertEqual((hashed, installed), (self.package, self.package))

    def test_the_record_is_the_config_byte_for_byte_after_success(self):
        # Plant: L-RECORD-NEVER (the record never written).
        self.step()
        self.assertEqual(self.read_record(), self.config)

    def test_the_unit_is_enabled_and_active_after_the_apply(self):
        # Plant: L-NOS (without -s the ctl stand-in, as the real ctl, starts nothing).
        self.step()
        self.assertEqual(sorted(n for n in os.listdir(self.stubs) if n in ("enabled", "active")),
                         ["active", "enabled"])

    def test_the_download_and_its_folder_are_removed_after_success(self):
        # Plant: L-KEEP.
        self.step()
        self.assertEqual(os.listdir(self.tmp), [])

    def test_nothing_is_written_but_the_record(self):
        # Plant: L-SEAM (a run that went on past the step would fail at the CA check).
        self.step()
        written = sorted(os.path.relpath(os.path.join(d, f), self.root)
                         for d, _, files in os.walk(self.root) for f in files
                         if not d.startswith(self.stubs))
        self.assertEqual(written, [os.path.join("etc", "agentspace", "cloudwatch-agent.json"),
                                   os.path.join("system", "cloudwatch-agent.json"),
                                   os.path.join("system", "install.sh")])

    def test_an_architecture_with_no_pinned_package_is_warned_and_fetches_nothing(self):
        # Plants: L-EXIT, L-STREAM.
        self.set_arch("armhf")
        out, err = self.step()
        self.assertEqual((out, err.splitlines(), self.calls()),
                         ("", [cw_warning("no pinned package for architecture armhf")],
                          READINGS + [CALL_ARCH]))


class CloudWatchHashRefused(CloudWatchBase):
    """A package whose SHA-256 differs from the pin: refused before anything installs."""

    WRONG = "f" * 64

    def setUp(self):
        super().setUp()
        self.set_arch("arm64", sha256=self.WRONG)

    def test_no_apt_get_and_no_ctl_are_started(self):
        # Plants: L-HASH, L-ORDER.
        self.step()
        deb = self.downloaded()
        self.assertEqual(self.calls(),
                         READINGS + [CALL_ARCH, call_curl(deb, cw_url("arm64")), call_sha(deb)])

    def test_the_warning_is_d103s_refusal_alone_on_stderr(self):
        # Plants: L-HASH, L-STREAM.
        out, err = self.step()
        self.assertEqual((out, err.splitlines()), ("", [cw_mismatch("arm64", self.WRONG)]))

    def test_the_download_and_its_folder_are_removed(self):
        # Plant: L-KEEP.
        self.step()
        self.assertEqual(os.listdir(self.tmp), [])

    def test_no_record_is_written(self):
        # Plant: L-HASH.
        self.step()
        self.assertFalse(os.path.exists(self.record))

    def test_the_seams_run_exits_0(self):
        # Plant: L-EXIT.
        code, out, err = self.run_step()
        self.assertEqual(code, 0)

    def test_the_other_architectures_pin_is_refused_too(self):
        # Plant: L-ARCH (an arm64 host given the amd64 package's hash).
        self.set_arch("arm64", sha256=CW_SHA256["amd64"])
        out, err = self.step()
        self.assertEqual((out, err.splitlines()),
                         ("", [cw_mismatch("arm64", CW_SHA256["amd64"])]))

    def test_a_hash_in_capitals_is_refused(self):
        # Plant: L-HASH (sha256sum prints lower case; the pin is compared exactly).
        upper = CW_SHA256["arm64"].upper()
        self.set_arch("arm64", sha256=upper)
        out, err = self.step()
        self.assertEqual((out, err.splitlines()), ("", [cw_mismatch("arm64", upper)]))


class CloudWatchAlreadyThere(CloudWatchBase):
    """The pinned version installed, its config applied and the unit enabled and active."""

    def setUp(self):
        super().setUp()
        self.set_already_there()

    def test_only_the_three_readings_are_taken(self):
        # Plant: L-AGAIN.
        self.step()
        self.assertEqual(self.calls(), READINGS)

    def test_it_says_already_there(self):
        # Plant: L-AGAIN.
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([cw_installed("already there")], ""))

    def test_the_record_is_not_touched(self):
        # Plant: L-AGAIN.
        os.utime(self.record, (1000000000, 1000000000))
        before = os.stat(self.record)
        self.step()
        after = os.stat(self.record)
        self.assertEqual((after.st_ino, after.st_mtime_ns), (before.st_ino, before.st_mtime_ns))



class CloudWatchConfigApplied(CloudWatchBase):
    """The pinned version installed, but the config not as recorded or the unit not running:
    applied again, with no download and no install."""

    def setUp(self):
        super().setUp()
        self.set_already_there()

    def applied_calls(self):
        return READINGS + calls_apply(self.system) + CHECK_AFTER

    def test_a_record_that_differs_is_applied_again_with_no_download(self):
        # Plant: L-CONFIG.
        self.set_record(self.config.replace(b"60", b"30"))
        self.step()
        self.assertEqual(self.calls(), self.applied_calls())

    def test_a_record_that_differs_is_replaced_by_the_config(self):
        # Plant: L-CONFIG.
        self.set_record(self.config.replace(b"60", b"30"))
        self.step()
        self.assertEqual(self.read_record(), self.config)

    def test_a_missing_record_is_applied_and_says_config_applied(self):
        # Plant: L-CONFIG.
        os.remove(self.record)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err, self.calls()),
                         ([cw_installed("config applied")], "", self.applied_calls()))

    def test_a_stopped_unit_is_applied_again(self):
        # Plant: L-STOPPED (the unit's state not acted on).
        self.set_running(enabled=True, active=False)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err, self.calls()),
                         ([cw_installed("config applied")], "", self.applied_calls()))

    def test_a_disabled_unit_is_applied_again(self):
        # Plant: L-STOPPED.
        self.set_running(enabled=False, active=True)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err, self.calls()),
                         ([cw_installed("config applied")], "", self.applied_calls()))


class CloudWatchOtherVersion(CloudWatchBase):
    """Another version, or a removed package's config files, is replaced by the pinned one, its
    config applied though the record and the unit already hold."""

    def replaced(self, line, state):
        self.set_installed(line)
        self.set_record(self.config)
        self.set_running()
        out, err = self.step()
        self.assertEqual((out.splitlines(), err, self.calls()),
                         ([cw_installed(state)], "", self.fresh_calls("arm64", self.downloaded())))

    def test_an_older_version_is_replaced(self):
        # Plant: L-OTHER.
        self.replaced("install ok installed\t1.300074.0b1-1", "replaced 1.300074.0b1-1")

    def test_a_newer_version_is_replaced(self):
        # Plant: L-OTHER (and --allow-downgrades in the exact apt-get call).
        self.replaced("install ok installed\t1.300080.0b9-1", "replaced 1.300080.0b9-1")

    def test_the_pinned_version_without_its_debian_revision_is_replaced(self):
        # Plant: L-OTHER.
        self.replaced("install ok installed\t" + CW_VERSION, "replaced " + CW_VERSION)

    def test_a_removed_package_with_config_files_is_installed(self):
        # Plant: L-STATUS (the version compared and the status not).
        self.replaced("deinstall ok config-files\t" + CW_DEB_VERSION, "installed")


class CloudWatchFailures(CloudWatchBase):
    """C-FAIL: each failure stops the step with its one warning on stderr, nothing on stdout, and
    the seam's run exits 0."""

    def outcome(self):
        out, err = self.step()
        return out, err.splitlines(), self.calls()

    def test_a_download_that_fails_is_warned(self):
        # Plants: L-EXIT, L-STREAM.
        self.stub_file("curl-exit", "22\n")
        got = self.outcome()
        deb = self.downloaded()
        self.assertEqual(got, ("", [cw_warning("%s could not be downloaded (curl exited 22)"
                                               % cw_url("arm64"))],
                               READINGS + [CALL_ARCH, call_curl(deb, cw_url("arm64"))]))

    def test_a_download_that_fails_leaves_no_folder(self):
        # Plant: L-KEEP.
        self.stub_file("curl-exit", "7\n")
        self.step()
        self.assertEqual(os.listdir(self.tmp), [])

    def test_an_apt_get_that_fails_is_warned_and_starts_no_ctl(self):
        # Plants: L-EXIT, L-STREAM.
        self.stub_file("apt-exit", "100\n")
        got = self.outcome()
        deb = self.downloaded()
        self.assertEqual(got, ("", [cw_warning("apt-get exited 100 installing "
                                               "amazon-cloudwatch-agent %s" % CW_VERSION)],
                               READINGS + [CALL_ARCH, call_curl(deb, cw_url("arm64")),
                                           call_sha(deb), call_apt(deb)]))

    def test_an_apt_get_that_fails_leaves_no_folder(self):
        # Plant: L-KEEP.
        self.stub_file("apt-exit", "100\n")
        self.step()
        self.assertEqual(os.listdir(self.tmp), [])

    def test_a_ctl_that_fails_is_warned(self):
        # Plants: L-EXIT, L-STREAM.
        self.set_already_there()
        os.remove(self.record)
        self.stub_file("ctl-exit", "1\n")
        self.assertEqual(self.outcome(),
                         ("", [cw_warning("amazon-cloudwatch-agent-ctl exited 1 applying "
                                          "cloudwatch-agent.json")],
                          READINGS + calls_apply(self.system)))

    def test_a_ctl_that_outlasts_the_limit_is_warned_as_stopped(self):
        # Plants: L-CTLWAIT, L-CTLSECS, L-NOKILL, L-CTLREASON, L-EXIT. The timeout stand-in
        # answers 124, as timeout does when the 120 seconds ran out.
        self.set_already_there()
        os.remove(self.record)
        self.stub_file("timeout-exit", "124\n")
        self.assertEqual(self.outcome(),
                         ("", [cw_warning(CTL_TIMED_OUT)], READINGS + calls_apply(self.system)))

    def test_a_ctl_killed_at_the_limit_is_warned_as_stopped(self):
        # Plants: L-CTLWAIT, L-NOKILL, L-CTLREASON. 137 is a program killed by SIGKILL, as
        # timeout's -k 10 kills a ctl that ignored TERM.
        self.set_already_there()
        os.remove(self.record)
        self.stub_file("timeout-exit", "137\n")
        self.assertEqual(self.outcome(),
                         ("", [cw_warning(CTL_TIMED_OUT)], READINGS + calls_apply(self.system)))

    def test_a_ctl_that_outlasts_the_limit_leaves_the_record_unwritten(self):
        # Plants: L-CTLWAIT, L-RECORD.
        self.stub_file("timeout-exit", "124\n")
        self.step()
        self.assertFalse(os.path.exists(self.record))

    def test_a_ctl_that_outlasts_the_limit_leaves_the_seams_exit_0(self):
        # Plant: L-EXIT.
        self.stub_file("timeout-exit", "124\n")
        code, out, err = self.run_step()
        self.assertEqual(code, 0)

    def test_a_ctl_that_fails_leaves_the_record_unwritten(self):
        # Plant: L-RECORD.
        self.stub_file("ctl-exit", "1\n")
        self.step()
        self.assertFalse(os.path.exists(self.record))

    def test_a_ctl_that_fails_leaves_a_differing_record_as_it_was(self):
        # Plant: L-RECORD.
        self.set_already_there()
        old = self.config.replace(b"60", b"30")
        self.set_record(old)
        self.stub_file("ctl-exit", "1\n")
        self.step()
        self.assertEqual(self.read_record(), old)

    def test_a_temp_folder_that_cannot_be_made_is_warned_and_fetches_nothing(self):
        # Plant: L-MKTEMP (mktemp's status not checked, so the step goes on to fetch into no
        # folder). TMPDIR names a folder that is not there, so mktemp -d exits 1.
        self.tmpdir = os.path.join(self.root, "no-such-folder")
        self.assertEqual(self.outcome(),
                         ("", [cw_warning("%s could not be downloaded (mktemp exited 1)"
                                          % cw_url("arm64"))],
                          READINGS + [CALL_ARCH]))

    def test_a_record_that_cannot_be_written_is_warned(self):
        # Plant: L-RECORD-RC (install's status not checked, so the step reports installed with no
        # record). The record's folder would be under a regular file, so install -D exits 1.
        blocker = os.path.join(self.root, "blocker")
        with open(blocker, "w") as fh:
            fh.write("A regular file where the record's folder would be\n")
        self.record = os.path.join(blocker, "agentspace", "cloudwatch-agent.json")
        got = self.outcome()
        deb = self.downloaded()
        self.assertEqual(got, ("", [cw_warning("/etc/agentspace/cloudwatch-agent.json could not "
                                               "be written (install exited 1)")],
                               self.fresh_calls("arm64", deb)[:-3]))

    def test_a_package_not_as_pinned_after_the_install_is_warned(self):
        # Plants: L-CHECK (no check after the install), L-EXIT.
        self.stub_file("apt-installs", "1.300074.0b1-1\n")
        got = self.outcome()
        deb = self.downloaded()
        self.assertEqual(got, ("", [cw_warning("after the install, amazon-cloudwatch-agent is "
                                               "'install ok installed 1.300074.0b1-1' where "
                                               "'install ok installed %s' was expected"
                                               % CW_DEB_VERSION)],
                               self.fresh_calls("arm64", deb)[:-2]))

    def test_a_unit_not_running_after_the_apply_is_warned(self):
        # Plants: L-CHECK, L-EXIT.
        self.stub_file("ctl-no-start", "")
        got = self.outcome()
        deb = self.downloaded()
        self.assertEqual(got, ("", [cw_warning("after the install, %s is 'disabled inactive' "
                                               "where 'enabled active' was expected" % CW_UNIT)],
                               self.fresh_calls("arm64", deb)))


class CloudWatchSeam(CloudWatchBase):
    """AGENTSPACE_INSTALL_ONLY=cloudwatch runs the step alone; any other value is refused."""

    def test_the_seam_runs_the_step_with_no_ca_check(self):
        # Plant: L-SEAM. The script's folder holds no agentspace_ca.pub, so a run that went on to
        # the CA check would exit 1 with its message.
        self.assertFalse(os.path.exists(os.path.join(self.system, "agentspace_ca.pub")))
        code, out, err = self.run_step()
        self.assertEqual((code, out.splitlines(), err), (0, [cw_installed("installed")], ""))

    def test_the_seam_writes_nothing_in_the_working_directory_or_home(self):
        # Plant: L-SEAM.
        self.step()
        self.assertEqual((os.listdir(self.cwd), os.listdir(self.home)), ([], []))

    def test_any_other_value_is_refused_naming_both_steps(self):
        # Plant: L-SEAM-REFUSAL (the refusal's text not updated).
        code, out, err = self.run_step(only="sshd")
        self.assertEqual(
            (code, out, err.splitlines(), self.calls()),
            (1, "", ["install.sh: AGENTSPACE_INSTALL_ONLY names no step it can run alone; the "
                     "ones it takes are environment and cloudwatch"], []))


def script_text():
    with open(SCRIPT) as fh:
        return fh.read()


PACKAGE_TOOLS = ("apt-get", "dpkg")


def timeouts_on_package_tools(text):
    """Each command line of a script on which a `timeout` word precedes apt-get or dpkg (D121: the
    package install MUST NOT be killed). Continued lines are joined first and comment lines
    dropped; a word is a run of characters between blanks and shell punctuation, so
    `--connect-timeout` and `DPkg::Lock::Timeout=300` are not the word `timeout`."""
    found = []
    for line in text.replace("\\\n", " ").split("\n"):
        if line.lstrip().startswith("#"):
            continue
        words = re.split(r"[\s;&|()<>`'\"$]+", line)
        if "timeout" not in words:
            continue
        if any(w in PACKAGE_TOOLS for w in words[words.index("timeout") + 1:]):
            found.append(line.strip())
    return found


def operator_section(heading):
    """The text of operator.md's section `heading`, to the next heading of its level or higher."""
    with open(OPERATOR_MD, encoding="utf-8") as fh:
        lines = fh.read().split("\n")
    start = lines.index(heading)
    level = len(heading) - len(heading.lstrip("#"))
    end = len(lines)
    for i in range(start + 1, len(lines)):
        m = re.match(r"^(#+) ", lines[i])
        if m and len(m.group(1)) <= level:
            end = i
            break
    return "\n".join(lines[start:end])


def operator_table(section):
    """operator.md's version, Debian version, and each .deb's URL and hash, as the page gives them."""
    version = re.search(r"\*\*The pinned version is `([^`]*)`\*\*", section).group(1)
    deb_version = re.search(r"dpkg records the \.deb as version `([^`]*)`", section).group(1)
    rows = {}
    for arch in ("arm64", "amd64"):
        row = [ln for ln in section.split("\n") if ln.startswith("| Ubuntu %s .deb |" % arch)]
        if len(row) != 1:
            raise AssertionError("operator.md's table MUST have one Ubuntu %s .deb row" % arch)
        cells = [c.strip().strip("`") for c in row[0].strip().strip("|").split("|")]
        rows[arch] = (cells[1], cells[3])
    return version, deb_version, rows


def script_pins(text):
    """install.sh's five pins, each of which MUST be assigned exactly once."""
    pins = {}
    for name in ("cloudwatch_version", "cloudwatch_deb_version", "cloudwatch_base",
                 "cloudwatch_sha256_arm64", "cloudwatch_sha256_amd64"):
        found = re.findall(r"^\s*%s=(.*)$" % name, text, re.M)
        if len(found) != 1:
            raise AssertionError("%s MUST be assigned exactly once, not %d times"
                                 % (name, len(found)))
        pins[name] = found[0]
    return pins


def pins_match_table(pins, table):
    """None when install.sh's pins are operator.md's table, each matched by shape first; else
    why not."""
    version, deb_version, rows = table
    for what, value, shape in (
            ("version", pins["cloudwatch_version"], VERSION_SHAPE),
            ("Debian version", pins["cloudwatch_deb_version"], DEB_VERSION_SHAPE),
            ("arm64 hash", pins["cloudwatch_sha256_arm64"], HASH_SHAPE),
            ("amd64 hash", pins["cloudwatch_sha256_amd64"], HASH_SHAPE),
            ("page's version", version, VERSION_SHAPE),
            ("page's Debian version", deb_version, DEB_VERSION_SHAPE),
            ("page's arm64 hash", rows["arm64"][1], HASH_SHAPE),
            ("page's amd64 hash", rows["amd64"][1], HASH_SHAPE)):
        if not shape.match(value):
            return "The %s %r is not the shape %s" % (what, value, shape.pattern)
    if pins["cloudwatch_version"] != version:
        return "The version differs from the page's"
    if pins["cloudwatch_deb_version"] != deb_version:
        return "The Debian version differs from the page's"
    for arch in ("arm64", "amd64"):
        url = "%s/ubuntu/%s/%s/amazon-cloudwatch-agent.deb" % (
            pins["cloudwatch_base"], arch, pins["cloudwatch_version"])
        if rows[arch][0] != url:
            return "The %s URL differs from the page's" % arch
        if pins["cloudwatch_sha256_" + arch] != rows[arch][1]:
            return "The %s hash differs from the page's" % arch
    return None


def config_block(section):
    """The fenced json block that follows box/system/cloudwatch-agent.json's sentence."""
    at = section.index("**`box/system/cloudwatch-agent.json` holds exactly these bytes**")
    start = section.index("```json\n", at) + len("```json\n")
    end = section.index("\n```", start)
    return section[start:end] + "\n"


SECTION = "### Which CloudWatch agent a host gets"


def seam_scan_files():
    """Every file sync installs or runs on a Linux host but install.sh, and the operator's source."""
    out = []
    system = os.path.join(REPO, "box", "system")
    for name in sorted(os.listdir(system)):
        if name != "install.sh":
            out.append(os.path.join(system, name))
    out.append(os.path.join(REPO, "box", "bootstrap.sh"))
    crates = os.path.join(REPO, "crates")
    for d, dirs, files in os.walk(crates):
        dirs.sort()
        rel = os.path.relpath(d, crates).split(os.sep)
        if len(rel) >= 2 and rel[1] == "src":
            out += [os.path.join(d, f) for f in sorted(files) if f.endswith(".rs")]
    return out


class CloudWatchScript(unittest.TestCase):
    """install.sh's text, its pins and its config, against operator.md and D121."""

    def test_the_pins_are_operator_mds_table(self):
        # Plant: L-PIN.
        self.assertIsNone(pins_match_table(script_pins(script_text()),
                                           operator_table(operator_section(SECTION))))

    def test_the_pins_are_d121s(self):
        # Plant: L-PIN-SCRIPT (a hash in install.sh one digit off, the page left as it is).
        self.assertEqual(script_pins(script_text()), {
            "cloudwatch_version": CW_VERSION,
            "cloudwatch_deb_version": CW_DEB_VERSION,
            "cloudwatch_base": CW_BASE,
            "cloudwatch_sha256_arm64": CW_SHA256["arm64"],
            "cloudwatch_sha256_amd64": CW_SHA256["amd64"],
        })

    def test_the_pin_check_refuses_planted_values(self):
        # Proof of the checker: each planted value, a shape or an equality broken, is refused.
        pins = script_pins(script_text())
        table = operator_table(operator_section(SECTION))
        self.assertIsNone(pins_match_table(pins, table), "The real values MUST pass first")
        version, deb_version, rows = table
        plants = [
            dict(pins, cloudwatch_version=CW_VERSION + "x"),
            dict(pins, cloudwatch_version="1.300075.0"),
            dict(pins, cloudwatch_deb_version=CW_VERSION),
            dict(pins, cloudwatch_sha256_arm64=CW_SHA256["arm64"].upper()),
            dict(pins, cloudwatch_sha256_arm64=CW_SHA256["arm64"][:-1]),
            dict(pins, cloudwatch_sha256_amd64=CW_SHA256["amd64"] + "0"),
            dict(pins, cloudwatch_sha256_arm64=CW_SHA256["amd64"]),
            dict(pins, cloudwatch_base=CW_BASE + "/latest"),
        ]
        for planted in plants:
            self.assertIsNotNone(pins_match_table(planted, table), planted)
        bad_row = dict(rows, arm64=(rows["arm64"][0], rows["arm64"][1][:-1] + "0"))
        self.assertIsNotNone(pins_match_table(pins, (version, deb_version, bad_row)))
        self.assertIsNotNone(pins_match_table(pins, ("1.300074.0b1", deb_version, rows)))

    def test_the_shapes_refuse_planted_values(self):
        # Proof of each shape on planted values, and on the real one.
        self.assertTrue(VERSION_SHAPE.match(CW_VERSION))
        self.assertTrue(DEB_VERSION_SHAPE.match(CW_DEB_VERSION))
        self.assertTrue(HASH_SHAPE.match(CW_SHA256["arm64"]))
        for bad in ("1.300075.0b2061 ", "1.300075.0", "v1.300075.0b2061", "latest"):
            self.assertIsNone(VERSION_SHAPE.match(bad), bad)
        for bad in (CW_VERSION, CW_DEB_VERSION + "-"):
            self.assertIsNone(DEB_VERSION_SHAPE.match(bad), bad)
        for bad in (CW_SHA256["arm64"].upper(), CW_SHA256["arm64"][:-1],
                    CW_SHA256["arm64"] + "0", "g" * 64):
            self.assertIsNone(HASH_SHAPE.match(bad), bad)

    def test_the_config_file_is_operator_mds_block_byte_for_byte(self):
        # Plant: L-JSON.
        with open(CW_CONFIG, "rb") as fh:
            data = fh.read()
        self.assertEqual(data, config_block(operator_section(SECTION)).encode("utf-8"))

    def test_the_config_collects_memory_swap_and_root_disk_alone(self):
        # Plant: L-JSON. Written from D120 and C-CONFIG, apart from operator.md's block.
        with open(CW_CONFIG, "rb") as fh:
            data = fh.read()
        self.assertEqual(json.loads(data.decode("utf-8")), {
            "agent": {"metrics_collection_interval": 60},
            "metrics": {
                "namespace": "CWAgent",
                "append_dimensions": {"InstanceId": "${aws:InstanceId}"},
                "metrics_collected": {
                    "mem": {"measurement": ["mem_used_percent"]},
                    "swap": {"measurement": ["swap_used_percent"]},
                    "disk": {"resources": ["/"], "measurement": ["used_percent"],
                             "drop_device": True},
                },
            },
        })

    def test_the_step_runs_after_the_ssh_steps_and_before_the_patch_run(self):
        # Plant: L-PLACE.
        lines = script_text().split("\n")
        calls = [i for i, ln in enumerate(lines) if ln == "cloudwatch_step"]
        self.assertEqual(len(calls), 1, "One call of the step on the host's path, unindented")
        last_ssh = max(i for i, ln in enumerate(lines)
                       if ln.startswith('echo "Installed: a session whose client has gone'))
        patch = lines.index("if [ -e /run/agentspace/patched ]; then")
        self.assertTrue(last_ssh < calls[0] < patch,
                        "The step MUST come after the SSH steps' last line and before the patch run")

    def test_the_step_is_run_so_its_failure_never_fails_the_install(self):
        # Plant: L-EXIT (the host's path and the seam share this one call).
        body = re.search(r"^cloudwatch_step\(\) \{\n(.*?)\n\}$", script_text(), re.S | re.M)
        self.assertEqual(body.group(1).strip() if body else None, "install_cloudwatch || true")

    def test_no_timeout_precedes_apt_get_or_dpkg(self):
        # Plant: L-APTWAIT (a timeout put around apt-get). D121: the package install MUST NOT be
        # killed; it is bounded only by apt's 300-second lock wait.
        self.assertEqual(timeouts_on_package_tools(script_text()), [])

    def test_the_timeout_check_finds_planted_lines(self):
        # Proof of the checker: each planted line, a timeout before apt-get or dpkg, is found.
        planted = [
            "timeout 600 apt-get install -y x\n",
            "    DEBIAN_FRONTEND=noninteractive timeout 600 apt-get install -y -q --allow-downgrades \\\n"
            "      -o DPkg::Lock::Timeout=300 \"$deb\" </dev/null >/dev/null 2>&1 || rc=$?\n",
            "timeout -k 5 300 dpkg -i x.deb\n",
            "arch=$(timeout 5 dpkg --print-architecture 2>/dev/null) || arch=\"\"\n",
        ]
        self.assertEqual([len(timeouts_on_package_tools(p)) for p in planted], [1, 1, 1, 1])

    def test_the_timeout_check_passes_lines_without_one(self):
        # Proof of the checker: curl's --connect-timeout, apt's lock Timeout, a comment, and the
        # ctl's own limit are not a timeout on apt-get or dpkg.
        clean = [
            "curl -fsSL --connect-timeout 20 --max-time 600 -o x y\n",
            "apt-get install -y -o DPkg::Lock::Timeout=300 x\n",
            "# timeout 600 apt-get install, never\n",
            "timeout -k 10 120 amazon-cloudwatch-agent-ctl -a fetch-config -s\n",
        ]
        self.assertEqual([timeouts_on_package_tools(c) for c in clean], [[], [], [], []])

    def test_the_header_names_both_new_seam_variables_as_box_tests_alone(self):
        # Plant: L-D63-HEADER.
        header = script_text().split("\nset -euo pipefail\n")[0]
        flat = " ".join(header.replace("#", " ").split())
        self.assertEqual([w in flat for w in ("AGENTSPACE_CLOUDWATCH_RECORD",
                                              "AGENTSPACE_INSTALL_ONLY=cloudwatch",
                                              "are for box/tests alone (D63)")],
                         [True, True, True])

    def test_no_file_sync_installs_or_runs_sets_the_seam_variables(self):
        # Plant: L-D63. D63: no unit, script or file that sync installs or runs sets a seam.
        names = ("AGENTSPACE_INSTALL_ONLY", "AGENTSPACE_CLOUDWATCH_RECORD")
        found = []
        for path in seam_scan_files():
            with open(path, encoding="utf-8", errors="replace") as fh:
                text = fh.read()
            found += [(os.path.relpath(path, REPO), n) for n in names if n in text]
        self.assertEqual(found, [])

    def test_the_seam_scan_reads_the_units_bootstrap_and_the_operator(self):
        # Proof of the scan: it reads the files a planted name would be in.
        files = [os.path.relpath(p, REPO).replace(os.sep, "/") for p in seam_scan_files()]
        self.assertEqual(["box/system/agentspace-patch.service" in files,
                          "box/bootstrap.sh" in files,
                          "box/system/install.sh" in files,
                          any(f.startswith("crates/agentspace-sync/src/") for f in files)],
                         [True, True, False, True])


if __name__ == "__main__":
    unittest.main()
