r"""Tests for box/system/install.sh's /etc/environment edit (E0.12-T02-S03, card #0252, gap #0193).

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
plants of target\runs\linux\plants it is meant to fail on.

The CA check (E1.10-T01-S01, #0487; D181 H2) is tested by CaCheck. Its seam is
AGENTSPACE_INSTALL_ONLY=ca, which runs that check alone in the script's own folder, prints nothing
when the key is sound, and exits with its status; a file that is not one ssh-ed25519 key on one
line is refused with exit 1.

The swap file step (E1.0-T01-S03, #0302; D127, part 3; the architect's pins 1 to 11 and ruling R3)
is tested by the classes from SwapBase on. Its seam is AGENTSPACE_INSTALL_ONLY=swap, which runs that
step alone and exits 0 whatever it did, and AGENTSPACE_SWAP_ROOT, a folder put before the step's
five paths, the bootstrap's marker among them (D132). The swap programs it starts (df, fallocate, mkswap, swapon, swapoff, timeout, systemctl
and sysctl) are stand-ins first on PATH, each recording its call to the stand-in folder's `calls`
file and refusing any path outside the swap root; stat, chmod, rm, cmp and install are the real ones
on the throwaway tree, apart from a stat stand-in that answers 0 for an owner where R3's A2 needs a
file root owns. The swap classes skip as root. Each case names, in a comment, the plants of the
story's S- table that it is meant to fail on.

The bootstrap's marker (E1.0-T05-S02, #0303; D132's pins P3 and P4) is tested by SwapBeforeBootstrap,
which runs the swap step with no /var/lib/agentspace/bootstrapped under the swap root, and by
BootstrapMarker, text checks of box/bootstrap.sh. SwapBase puts the marker in every case unless the
case removes it. Each of their cases names, in a comment, the plant of the story's ds table it MUST
fail on, as `(plant <id>-<name>)`, the form scripts\plant-verdict.ps1 reads once
conformance/new-host/plants/tag-results.ps1 has put the tag on the case's result line.

The sshd step (E1.10-T01-S02, #0488; D181 H3, H4, H5 and H7) is tested by the classes from
SshdLoginsFiles on: text checks of the repository's two drop-ins (the one AllowUsers line), and
the classes built on SshdBase, which run the step alone. Its seam is AGENTSPACE_INSTALL_ONLY=sshd,
which runs that step, a to g, and exits with its status, and AGENTSPACE_SSHD_ROOT, a folder put
before each of the step's paths: the three sshd files, the kept set in /var/lib/agentspace/sshd-previous,
the restore program in /usr/local/sbin and /proc/<pid>/cmdline. A copy of install.sh runs from a
throwaway folder that holds the repository's 50-agentspace-ca.conf and 51-agentspace-logins.conf, its
agentspace-sshd-restore and a throwaway agentspace_ca.pub made by ssh-keygen. The programs the step
starts (sshd, systemctl, dpkg-query and apt-get) are stand-ins first on PATH that append one line per
call to the stand-in folder's `calls` file, as the CloudWatch ones do, and never call the real
program; sshd answers `-T` with the lines a case sets when -C is among its arguments, and with lines
that pass every check when it is not, so that only the calls tell the two forms apart (every check MUST
go through `sshd -T -C user=ubuntu,host=localhost,addr=127.0.0.1`). A timeout stand-in and guards for
curl, dpkg, sysctl, swapon, the CloudWatch ctl and sudo record a call and refuse, so a step that left
the seam shows in the calls. The classes skip as root. A failed sshd -T -C check, when a kept set
is there, runs the restore program the step installed, and so its own sshd -t and `systemctl
reload-or-restart ssh.service` through the same stand-ins (SshdBadCheckRestore; the architect's
ruling 3); the sshd stand-in's -t answer MAY be set for the nth call alone. The running sshd's
title is read too (SshdListener; ruling 2). A plant a case is shown to fail on is named in a comment
of its body as `(plant ssNN-<name>)`, by the reviewer who builds the plant. The restore program,
agentspace-sshd-restore, has its own file, test_agentspace_sshd_restore.py.

The journal's step (E1.15-T02-S10, #0568; D209 X16) is tested by the classes from JournalFresh on. Its
seam is AGENTSPACE_INSTALL_ONLY=journal, which runs that step alone and exits 0 whatever it did, and
AGENTSPACE_JOURNAL_ROOT, a folder put before the step's one path. A copy of install.sh and of the
repository's 60-agentspace-journal.conf run from a throwaway folder. install, mv, timeout, systemctl
and journalctl are stand-ins first on PATH that record each call and each start with a stdin that is
not /dev/null, and write on both their outputs; install and mv then run the real program unless a
case tells them to fail, and systemctl and journalctl never do. The classes that run the step skip
as root. The plants are js01 to js06 of conformance/new-host/plants, tagged as the others are.
"""

import fcntl
import json
import os
import re
import shlex
import shutil
import stat
import subprocess
import tempfile
import time
import unittest
from typing import IO
from unittest import mock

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

UBUNTU_DEFAULT = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/usr/games:/usr/local/games:/snap/bin"
# N1, architect's to confirm: the added line ends with a line feed, also in a file whose other
# lines end in CR LF (N4), since operator.md says only "added at its end".
DEFAULT_LINE = 'PATH="%s:%s"\n' % (UBUNTU_DEFAULT, TOOLS_JOINED)

INSTALLED_ADDED = "Installed: /etc/environment's PATH holds the ubuntu user's tool folders (added)"
INSTALLED_THERE = "Installed: /etc/environment's PATH holds the ubuntu user's tool folders (already there)"


def refused_message(n):
    return (
        "install.sh: line %d of /etc/environment sets PATH to a value that is neither plain "
        "nor quoted whole; the file is left as it was, so fix that line by hand and run "
        "agentspace-operator sync again" % n
    )


# Lines that are not PATH lines and MUST come through byte for byte, a comment that mentions
# PATH, names that only end or start like PATH, a stray byte and trailing blanks included.
OTHER_LINES = (
    b'# A comment that says PATH="/must/not/change"\n'
    b"LANG=en_US.UTF-8\n"
    b"\n"
    b"XPATH=/x/bin\n"
    b"PATH_EXTRA=/y/bin\n"
    b"export EDITOR=vi   \n"
    b"# caf\xe9 \xff\n"
)


def throwaway_warnings(case):
    """A path for install.sh's warnings file (AGENTSPACE_INSTALL_WARNINGS, D138 S1) in a throwaway
    folder of its own, outside the case's tree: every run sets it, so no case touches /var/lib, and
    no snapshot of the case's tree sees the file."""
    folder = tempfile.mkdtemp(prefix="install-warnings-")
    case.addCleanup(shutil.rmtree, folder, ignore_errors=True)
    return os.path.join(folder, "install-warnings")


class InstallBase(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="install-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.warnings = throwaway_warnings(self)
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
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
        }
        argv = [SCRIPT]
        if not os.access(SCRIPT, os.X_OK):
            argv = ["bash", SCRIPT]
        r = subprocess.run(
            argv,
            env=env,
            cwd=self.cwd,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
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
            "/usr/local/games:/snap/bin:/home/ubuntu/.cargo/bin:/home/ubuntu/.local/bin:"
            '/home/ubuntu/.local/share/fnm/aliases/default/bin"',
        )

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
        self.write_env(b"LANG=en_US.UTF-8\n" + path_line('"/usr/local/bin:/usr/bin"') + b"LAST=1\n")
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(
            self.read_env(),
            b"LANG=en_US.UTF-8\n" + path_line('"/usr/local/bin:/usr/bin:%s"' % TOOLS_JOINED) + b"LAST=1\n",
        )

    def test_an_existing_path_line_does_not_get_a_default_line_added(self):
        self.write_env(path_line('"/usr/bin"'))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env().count(b"PATH="), 1)

    def test_a_folder_already_present_is_not_added_again(self):
        self.write_env(path_line('"/usr/bin:%s"' % LOCAL))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line('"/usr/bin:%s:%s:%s"' % (LOCAL, CARGO, FNM)))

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
        self.assertEqual(
            (after.st_ino, after.st_mtime_ns, stat.S_IMODE(after.st_mode)), (before.st_ino, before.st_mtime_ns, 0o640)
        )

    def test_a_second_run_over_an_edited_line_changes_nothing(self):
        self.write_env(OTHER_LINES + path_line('"/usr/bin"'))
        self.install_ok(INSTALLED_ADDED)
        first = self.read_env()
        self.install_ok(INSTALLED_THERE)
        self.assertEqual(self.read_env(), first)

    def test_every_other_line_is_left_byte_for_byte_and_in_order(self):
        self.write_env(OTHER_LINES + path_line('"/usr/bin"') + b"TAIL=1\n")
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), OTHER_LINES + path_line('"/usr/bin:%s"' % TOOLS_JOINED) + b"TAIL=1\n")

    def test_every_path_line_gains_the_folders(self):
        self.write_env(path_line('"/usr/bin"') + b"MID=1\n" + path_line("/bin"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(
            self.read_env(),
            path_line('"/usr/bin:%s"' % TOOLS_JOINED) + b"MID=1\n" + path_line("/bin:%s" % TOOLS_JOINED),
        )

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
        self.assertEqual(self.read_env(), path_line('"/usr/bin:%s"' % TOOLS_JOINED, prefix="export "))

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
        self.assertEqual(self.read_env(), path_line("/usr/bin:%s" % TOOLS_JOINED, prefix="  export "))

    def test_a_trailing_comment_after_a_quoted_value_is_kept_with_its_blanks(self):
        self.write_env(path_line('"/usr/bin"', suffix="   # the system's own"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line('"/usr/bin:%s"' % TOOLS_JOINED, suffix="   # the system's own"))

    def test_a_trailing_comment_after_a_plain_value_is_kept_with_its_blanks(self):
        self.write_env(path_line("/usr/bin", suffix=" \t# a note"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line("/usr/bin:%s" % TOOLS_JOINED, suffix=" \t# a note"))

    def test_a_quote_character_inside_the_comment_does_not_refuse_the_line(self):
        # The value is what comes before the first #, so the apostrophe is not in it.
        self.write_env(path_line("/usr/bin", suffix="  # it's mine"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line("/usr/bin:%s" % TOOLS_JOINED, suffix="  # it's mine"))

    def test_a_line_holding_every_folder_with_a_comment_is_not_changed(self):
        data = path_line('"/usr/bin:%s"' % TOOLS_JOINED, suffix="  # all there")
        self.write_env(data)
        self.install_ok(INSTALLED_THERE)
        self.assertEqual(self.read_env(), data)

    def test_a_cr_line_ending_is_kept_after_a_quoted_value(self):
        self.write_env(b"LANG=en_US.UTF-8\r\n" + path_line('"/usr/bin"', eol="\r\n") + b"LAST=1\r\n")
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(
            self.read_env(),
            b"LANG=en_US.UTF-8\r\n" + path_line('"/usr/bin:%s"' % TOOLS_JOINED, eol="\r\n") + b"LAST=1\r\n",
        )

    def test_a_cr_line_ending_is_kept_after_a_plain_value_and_is_not_read_as_part_of_it(self):
        self.write_env(path_line("/usr/bin", eol="\r\n"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line("/usr/bin:%s" % TOOLS_JOINED, eol="\r\n"))

    def test_a_cr_line_ending_is_kept_after_a_comment(self):
        self.write_env(path_line('"/usr/bin"', suffix=" # c", eol="\r\n"))
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(self.read_env(), path_line('"/usr/bin:%s"' % TOOLS_JOINED, suffix=" # c", eol="\r\n"))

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
        self.assertEqual(self.read_env(), b"LANG=en_US.UTF-8\n" + path_line('"/usr/bin:%s"' % TOOLS_JOINED, eol=""))

    def test_the_changed_file_is_mode_0644_and_nothing_is_left_beside_it(self):
        self.write_env(path_line('"/usr/bin"'), mode=0o600)
        self.install_ok(INSTALLED_ADDED)
        self.assertEqual(stat.S_IMODE(os.stat(self.envfile).st_mode), 0o644)
        self.assert_only_the_file()


class RefusedValue(InstallBase):
    """A PATH value neither plain nor quoted whole fails the install with the file as it was."""

    def refuse(self, value, prefix="", suffix=""):
        self.write_env(b"LANG=en_US.UTF-8\n" + path_line(value, prefix=prefix, suffix=suffix) + b"LAST=1\n")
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
        self.refuse('"/usr/b\'in"')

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
        code, _out, err = self.run_install()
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
        code, _out, err = self.run_install()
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
        _code, out, _err = self.run_install()
        self.assertEqual(len(out.splitlines()), 1)
        self.assertTrue(out.startswith("Installed: "))


CA_MISSING = "install.sh: agentspace_ca.pub is missing; run agentspace-operator sync, which sends it"


class WithNoSeam(unittest.TestCase):
    """P5: with neither seam variable set, install.sh takes a host's full install path.

    A copy of the script runs from a throwaway folder that holds it alone, so its first check,
    operator.md's "Fails at once if agentspace_ca.pub is missing or empty", stops it before any
    step that writes /etc.
    """

    def test_with_neither_seam_variable_the_install_stops_at_the_ca_check(self):
        # (plant is-not-emptied; its last check alone) As root, a script whose CA check were
        # broken would go on to write /etc; as any other user it cannot, so the real /etc stays
        # out of reach however the script behaves.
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
        self.assertFalse(os.path.exists(os.path.join(folder, "agentspace_ca.pub")), "the folder MUST hold no CA key")
        self.assertEqual(os.listdir(folder), ["install.sh"])
        # The warnings file's seam alone is set, to a throwaway path outside the tree, so the run
        # never reaches /var/lib (D138 S1); it is emptied before the CA check, as the first action.
        warnings = throwaway_warnings(self)
        env = {
            "PATH": "/usr/local/bin:/usr/bin:/bin",
            "HOME": home,
            "TMPDIR": tmp,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_WARNINGS": warnings,
        }
        before = sorted(os.path.relpath(os.path.join(d, f), root) for d, _, files in os.walk(root) for f in files)
        r = subprocess.run(
            ["bash", copy],
            env=env,
            cwd=root,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        after = sorted(os.path.relpath(os.path.join(d, f), root) for d, _, files in os.walk(root) for f in files)
        self.assertEqual(r.stderr.decode("utf-8", "replace").splitlines(), [CA_MISSING], "stderr")
        self.assertEqual(r.stdout, b"", "stdout")
        self.assertEqual(r.returncode, 1, "exit code")
        self.assertEqual(after, before, "the run MUST write nothing")
        with open(warnings, "rb") as fh:
            self.assertEqual(fh.read(), b"", "the warnings file MUST be made empty")


CA_REFUSED = (
    "install.sh: agentspace_ca.pub is not one ssh-ed25519 key on one line; run "
    "agentspace-operator sync, which sends the CA's key alone"
)


def keygen(case, folder, name, kind, comment="a comment"):
    """Makes a key pair named `name` in `folder` with the real ssh-keygen, as the user this runs
    as, with no passphrase, and returns the private key's path. Every key is a throwaway's; the
    real CA is never read."""
    path = os.path.join(folder, name)
    args = ["ssh-keygen", "-q", "-t", kind, "-N", "", "-C", comment, "-f", path]
    if kind == "rsa":
        args[4:4] = ["-b", "2048"]
    r = subprocess.run(args, stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
    case.assertEqual(r.returncode, 0, "ssh-keygen MUST make the throwaway key")
    return path


def key_words(public):
    """The type and the base64 of a public key line, with its comment dropped."""
    words = public.split()
    return words[0], words[1]


class CaCheck(unittest.TestCase):
    """D181 H2: install.sh accepts agentspace_ca.pub only as the CA's one key (operator.md, What
    sync installs). Its seam, AGENTSPACE_INSTALL_ONLY=ca, runs that check alone, in the script's
    own folder.

    A copy of install.sh runs from a throwaway folder that holds it and the file under test, as the
    user this runs as, with the real ssh-keygen first on a PATH of `/usr/local/bin:/usr/bin:/bin`,
    which reads only that throwaway file. The case runs from another folder, so a script that
    ignored the folder it is in would not find the file. The warnings file's seam is set to a
    throwaway path, so no run reaches /var/lib. Each case asserts the exit code, stderr line by
    line and stdout, and a test MUST NOT print a key. Each names, in a comment, the plant it is
    meant to fail on: `today` is install.sh as it was before D181, whose whole check was
    `[ ! -s agentspace_ca.pub ]`.
    """

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest("MUST NOT run as root: the check runs under the seam, as a user")
        self.root = tempfile.mkdtemp(prefix="install-ca-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.folder = os.path.join(self.root, "system")
        self.elsewhere = os.path.join(self.root, "elsewhere")
        self.home = os.path.join(self.root, "home")
        self.tmp = os.path.join(self.root, "tmp")
        self.keys = os.path.join(self.root, "keys")
        for d in (self.folder, self.elsewhere, self.home, self.tmp, self.keys):
            os.mkdir(d)
        self.copy = os.path.join(self.folder, "install.sh")
        shutil.copyfile(SCRIPT, self.copy)
        self.warnings = throwaway_warnings(self)
        private = keygen(self, self.keys, "ca", "ed25519")
        r = subprocess.run(
            ["ssh-keygen", "-y", "-f", private],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        self.assertEqual(r.returncode, 0)
        kind, blob = key_words(r.stdout.decode())
        # The derived line, as `ssh-keygen -y` prints it with its comment dropped.
        self.derived = ("%s %s" % (kind, blob)).encode()
        other = keygen(self, self.keys, "other", "ed25519")
        with open(other + ".pub") as fh:
            kind, blob = key_words(fh.read())
        self.other = ("%s %s" % (kind, blob)).encode()

    def write_ca(self, data):
        with open(os.path.join(self.folder, "agentspace_ca.pub"), "wb") as fh:
            fh.write(data)

    def env(self):
        return {
            "PATH": "/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_ONLY": "ca",
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
        }

    def run_check(self):
        r = subprocess.run(
            ["bash", self.copy],
            env=self.env(),
            cwd=self.elsewhere,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def assert_refused(self, data, message=CA_REFUSED):
        self.write_ca(data)
        code, out, err = self.run_check()
        self.assertEqual((code, out, err.splitlines()), (1, "", [message]))

    def assert_accepted(self, data):
        self.write_ca(data)
        code, out, err = self.run_check()
        self.assertEqual((code, out, err), (0, "", ""))

    def test_the_derived_line_and_one_line_feed_is_accepted(self):
        # Plants: none; the accepted case, so a script that refuses everything fails it.
        self.assert_accepted(self.derived + b"\n")

    def test_two_key_lines_are_refused(self):
        # Plant: today (exit 0).
        self.assert_refused(self.derived + b"\n" + self.other + b"\n")

    def test_two_key_lines_with_a_blank_line_between_are_refused(self):
        # Plant: today.
        self.assert_refused(self.derived + b"\n\n" + self.other + b"\n")

    def test_a_second_line_that_is_not_a_key_is_refused(self):
        # Plant: today.
        self.assert_refused(self.derived + b"\n# a comment\n")

    def test_a_blank_line_after_the_key_is_refused(self):
        # Plant: today.
        self.assert_refused(self.derived + b"\n\n")

    def test_a_carriage_return_line_feed_is_refused(self):
        # Plant: today.
        self.assert_refused(self.derived + b"\r\n")

    def test_a_carriage_return_inside_the_line_is_refused(self):
        # Plant: today.
        self.assert_refused(self.derived.replace(b" ", b"\r", 1) + b"\n")

    def test_a_key_with_a_comment_is_refused(self):
        # Plant: today.
        self.assert_refused(self.derived + b" agentspace-ca HOST 2026-12-17\n")

    def test_a_key_with_no_line_feed_is_refused(self):
        # Plant: today.
        self.assert_refused(self.derived)

    def test_a_key_after_a_blank_first_line_is_refused(self):
        # Plant: today.
        self.assert_refused(b"\n" + self.derived + b"\n")

    def test_a_second_space_between_the_words_is_refused(self):
        # Plant: today.
        kind, blob = self.derived.split(b" ")
        self.assert_refused(kind + b"  " + blob + b"\n")

    def test_a_word_that_is_not_base64_is_refused(self):
        # Plant: today.
        self.assert_refused(b"ssh-ed25519 notbase64!!\n")

    def test_plain_text_is_refused(self):
        # Plant: today.
        self.assert_refused(b"This is not a key at all\n")

    def test_a_base64_word_that_is_not_a_key_is_refused(self):
        # Plant: today. The line has the right shape, so only `ssh-keygen -l` can refuse it.
        self.assert_refused(b"ssh-ed25519 AAAAAAAAAAAAAAAA\n")

    def test_a_truncated_key_is_refused(self):
        # Plant: today. The shape is right and the base64 holds the key's start alone.
        self.assert_refused(self.derived[:-12] + b"\n")

    def test_an_rsa_key_is_refused(self):
        # Plant: today.
        path = keygen(self, self.keys, "rsa", "rsa")
        with open(path + ".pub") as fh:
            kind, blob = key_words(fh.read())
        self.assertEqual(kind, "ssh-rsa")
        self.assert_refused(("%s %s\n" % (kind, blob)).encode())

    def test_an_ecdsa_key_is_refused(self):
        # Plant: today.
        path = keygen(self, self.keys, "ecdsa", "ecdsa")
        with open(path + ".pub") as fh:
            kind, blob = key_words(fh.read())
        self.assertTrue(kind.startswith("ecdsa-"))
        self.assert_refused(("%s %s\n" % (kind, blob)).encode())

    def test_another_types_key_named_ssh_ed25519_is_refused(self):
        # Plant: today, and a copy of the check with no `ssh-keygen -l`. The line has the right
        # shape and its base64 is a whole key, an rsa one, so only `ssh-keygen -l` can refuse it.
        path = keygen(self, self.keys, "rsa", "rsa")
        with open(path + ".pub") as fh:
            kind, blob = key_words(fh.read())
        self.assertEqual(kind, "ssh-rsa")
        self.assert_refused(("ssh-ed25519 %s\n" % blob).encode())

    def test_a_missing_file_keeps_its_message(self):
        code, out, err = self.run_check()
        self.assertFalse(os.path.exists(os.path.join(self.folder, "agentspace_ca.pub")))
        self.assertEqual((code, out, err.splitlines()), (1, "", [CA_MISSING]))

    def test_an_empty_file_keeps_its_message(self):
        self.assert_refused(b"", CA_MISSING)

    def test_a_refusal_never_shows_the_files_content(self):
        # Plant: none; a script that echoed the file would show its words.
        self.write_ca(b"ssh-ed25519 notbase64!! marker-comment-must-not-print\n")
        code, out, err = self.run_check()
        self.assertEqual(code, 1)
        self.assertNotIn("marker-comment-must-not-print", out + err)
        self.assertNotIn("notbase64", out + err)

    def snapshot(self):
        """Every name under the throwaway tree, with its bytes and its modification time, but the
        warnings file's."""
        tree = {}
        for d, dirs, files in os.walk(self.root):
            dirs.sort()
            for name in dirs + files:
                path = os.path.join(d, name)
                key = os.path.relpath(path, self.root)
                if os.path.isdir(path) and not os.path.islink(path):
                    tree[key] = ("dir", os.stat(path).st_mtime_ns)
                else:
                    with open(path, "rb") as fh:
                        tree[key] = ("file", fh.read(), os.stat(path).st_mtime_ns)
        return tree

    def test_the_ca_seam_writes_and_touches_nothing_outside_the_scripts_folder(self):
        # Plant: none of today's; a run that wrote a temporary file, or made a folder in the home,
        # the temp folder or the working folder, fails it. The warnings file alone is emptied,
        # as every one-step run empties it (operator.md, What sync installs).
        for name in (self.home, self.tmp, self.elsewhere):
            with open(os.path.join(name, "marker"), "wb") as fh:
                fh.write(b"a marker\n")
        os.makedirs(os.path.dirname(self.warnings), exist_ok=True)
        for data, want in (
            (self.derived + b"\n", (0, "", [])),
            (self.derived + b"\n" + self.other + b"\n", (1, "", [CA_REFUSED])),
        ):
            self.write_ca(data)
            with open(self.warnings, "wb") as fh:
                fh.write(b"an old warning\n")
            time.sleep(0.05)
            before = self.snapshot()
            before_warnings = os.path.relpath(self.warnings, self.root)
            code, out, err = self.run_check()
            self.assertEqual((code, out, err.splitlines()), want)
            with open(self.warnings, "rb") as fh:
                self.assertEqual(fh.read(), b"", "the warnings file MUST be made empty")
            after = self.snapshot()
            # The warnings file lies outside the tree, so the snapshot never held it.
            self.assertNotIn(before_warnings, before)
            self.assertEqual(after, before, "nothing under the tree MUST change or appear")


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
    return "Installed: CloudWatch agent %s sends memory and disk to CWAgent every 60 seconds (%s)" % (CW_VERSION, state)


def cw_warning(reason):
    return (
        "install.sh: warning: the CloudWatch agent was not set up: %s; memory is not "
        "reported, the host is usable, and the next sync tries again" % reason
    )


def cw_mismatch(arch, actual):
    return cw_warning(
        "amazon-cloudwatch-agent.deb from %s has SHA-256 %s, not the pinned %s; it "
        "was removed and nothing was installed" % (cw_url(arch), actual, CW_SHA256[arch])
    )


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
    return (
        "curl",
        "-fsSL",
        "--proto",
        "=https",
        "--tlsv1.2",
        "--connect-timeout",
        "20",
        "--max-time",
        "600",
        "-o",
        deb,
        url,
    )


def call_sha(deb):
    return ("sha256sum", deb)


def call_apt(deb):
    return (
        "apt-get",
        "DEBIAN_FRONTEND=noninteractive",
        "install",
        "-y",
        "-q",
        "--allow-downgrades",
        "-o",
        "DPkg::Lock::Timeout=300",
        deb,
    )


def call_ctl(system):
    return (
        "amazon-cloudwatch-agent-ctl",
        "-a",
        "fetch-config",
        "-m",
        "ec2",
        "-c",
        "file:" + os.path.join(system, "cloudwatch-agent.json"),
        "-s",
    )


def calls_apply(system):
    """The apply as D121 (as amended) rules it: timeout's own call, `timeout -k 10 120` and then
    the ctl's call exactly, and the ctl's call as timeout starts it."""
    return [("timeout", "-k", "10", "120") + call_ctl(system), call_ctl(system)]


CTL_TIMED_OUT = (
    "amazon-cloudwatch-agent-ctl did not finish applying cloudwatch-agent.json within 120 seconds and was stopped"
)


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
    # unit enabled and active, or enabled and crashing with `ctl-no-start`, for which the real one exits 0 too.
    "amazon-cloudwatch-agent-ctl": r"""record amazon-cloudwatch-agent-ctl "$@"
echo "****** processing amazon-cloudwatch-agent ******"
code=0
if [ -e "$d/ctl-exit" ]; then code=$(cat "$d/ctl-exit"); fi
if [ "$code" = 0 ]; then
  for a in "$@"; do
    if [ "$a" = -s ]; then : > "$d/enabled"; date +%s%N > "$d/started"; if [ -e "$d/ctl-no-start" ]; then : > "$d/crashes"; else : > "$d/active"; fi; fi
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
    # is-enabled and is-active answer from `enabled` and `active`, printing nothing with --quiet. With no
    # package there is no unit, which both end with 4 for. A unit that crashes and is started again is `activating`, and
    # so is one that `dies-soon`, from 300 ms after its start on (about 60 on a host, #0672).
    "systemctl": r"""record systemctl "$@"
quiet=0
verb=""
for a in "$@"; do
  case "$a" in --quiet) quiet=1 ;; -*) ;; *) if [ -z "$verb" ]; then verb=$a; fi ;; esac
done
case "$verb" in
  is-active)
    if [ -e "$d/dies-soon" ] && [ -e "$d/started" ] && [ $(( $(date +%s%N) - $(< "$d/started") )) -gt 300000000 ]; then
      [ "$quiet" = 1 ] || echo activating
      exit 3
    fi
    if [ -e "$d/active" ]; then [ "$quiet" = 1 ] || echo active; exit 0; fi
    if [ -e "$d/crashes" ]; then [ "$quiet" = 1 ] || echo activating; exit 3; fi
    [ "$quiet" = 1 ] || echo inactive
    if [ ! -e "$d/installed" ]; then exit 4; fi
    exit 3 ;;
  is-enabled)
    if [ -e "$d/enabled" ]; then [ "$quiet" = 1 ] || echo enabled; exit 0; fi
    if [ ! -e "$d/installed" ]; then [ "$quiet" = 1 ] || echo not-found; exit 4; fi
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
        self.warnings = throwaway_warnings(self)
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
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
        }
        r = subprocess.run(
            ["bash", self.script],
            env=env,
            cwd=self.cwd,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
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
        self.assertEqual(
            os.path.dirname(os.path.dirname(deb)),
            self.tmp,
            "The download MUST be in a folder mktemp -d made in the temp folder",
        )
        return deb

    def fresh_calls(self, arch, deb):
        return (
            READINGS
            + [CALL_ARCH, call_curl(deb, cw_url(arch)), call_sha(deb), call_apt(deb)]
            + calls_apply(self.system)
            + CHECK_AFTER
        )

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
        self.assertEqual(sorted(n for n in os.listdir(self.stubs) if n in ("enabled", "active")), ["active", "enabled"])

    def test_the_download_and_its_folder_are_removed_after_success(self):
        # Plant: L-KEEP.
        self.step()
        self.assertEqual(os.listdir(self.tmp), [])

    def test_nothing_is_written_but_the_record(self):
        # Plant: L-SEAM (a run that went on past the step would fail at the CA check).
        self.step()
        written = sorted(
            os.path.relpath(os.path.join(d, f), self.root)
            for d, _, files in os.walk(self.root)
            for f in files
            if not d.startswith(self.stubs)
        )
        self.assertEqual(
            written,
            [
                os.path.join("etc", "agentspace", "cloudwatch-agent.json"),
                os.path.join("system", "cloudwatch-agent.json"),
                os.path.join("system", "install.sh"),
            ],
        )

    def test_an_architecture_with_no_pinned_package_is_warned_and_fetches_nothing(self):
        # Plants: L-EXIT, L-STREAM.
        self.set_arch("armhf")
        out, err = self.step()
        self.assertEqual(
            (out, err.splitlines(), self.calls()),
            ("", [cw_warning("no pinned package for architecture armhf")], READINGS + [CALL_ARCH]),
        )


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
        self.assertEqual(self.calls(), READINGS + [CALL_ARCH, call_curl(deb, cw_url("arm64")), call_sha(deb)])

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
        code, _out, _err = self.run_step()
        self.assertEqual(code, 0)

    def test_the_other_architectures_pin_is_refused_too(self):
        # Plant: L-ARCH (an arm64 host given the amd64 package's hash).
        self.set_arch("arm64", sha256=CW_SHA256["amd64"])
        out, err = self.step()
        self.assertEqual((out, err.splitlines()), ("", [cw_mismatch("arm64", CW_SHA256["amd64"])]))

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
        self.assertEqual(
            (out.splitlines(), err, self.calls()), ([cw_installed("config applied")], "", self.applied_calls())
        )

    def test_a_stopped_unit_is_applied_again(self):
        # Plant: L-STOPPED (the unit's state not acted on).
        self.set_running(enabled=True, active=False)
        out, err = self.step()
        self.assertEqual(
            (out.splitlines(), err, self.calls()), ([cw_installed("config applied")], "", self.applied_calls())
        )

    def test_a_disabled_unit_is_applied_again(self):
        # Plant: L-STOPPED.
        self.set_running(enabled=False, active=True)
        out, err = self.step()
        self.assertEqual(
            (out.splitlines(), err, self.calls()), ([cw_installed("config applied")], "", self.applied_calls())
        )


class CloudWatchOtherVersion(CloudWatchBase):
    """Another version, or a removed package's config files, is replaced by the pinned one, its
    config applied though the record and the unit already hold."""

    def replaced(self, line, state):
        self.set_installed(line)
        self.set_record(self.config)
        self.set_running()
        out, err = self.step()
        self.assertEqual(
            (out.splitlines(), err, self.calls()),
            ([cw_installed(state)], "", self.fresh_calls("arm64", self.downloaded())),
        )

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
        self.assertEqual(
            got,
            (
                "",
                [cw_warning("%s could not be downloaded (curl exited 22)" % cw_url("arm64"))],
                READINGS + [CALL_ARCH, call_curl(deb, cw_url("arm64"))],
            ),
        )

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
        self.assertEqual(
            got,
            (
                "",
                [cw_warning("apt-get exited 100 installing amazon-cloudwatch-agent %s" % CW_VERSION)],
                READINGS + [CALL_ARCH, call_curl(deb, cw_url("arm64")), call_sha(deb), call_apt(deb)],
            ),
        )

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
        self.assertEqual(
            self.outcome(),
            (
                "",
                [cw_warning("amazon-cloudwatch-agent-ctl exited 1 applying cloudwatch-agent.json")],
                READINGS + calls_apply(self.system),
            ),
        )

    def test_a_ctl_that_outlasts_the_limit_is_warned_as_stopped(self):
        # Plants: L-CTLWAIT, L-CTLSECS, L-NOKILL, L-CTLREASON, L-EXIT. The timeout stand-in
        # answers 124, as timeout does when the 120 seconds ran out.
        self.set_already_there()
        os.remove(self.record)
        self.stub_file("timeout-exit", "124\n")
        self.assertEqual(self.outcome(), ("", [cw_warning(CTL_TIMED_OUT)], READINGS + calls_apply(self.system)))

    def test_a_ctl_killed_at_the_limit_is_warned_as_stopped(self):
        # Plants: L-CTLWAIT, L-NOKILL, L-CTLREASON. 137 is a program killed by SIGKILL, as
        # timeout's -k 10 kills a ctl that ignored TERM.
        self.set_already_there()
        os.remove(self.record)
        self.stub_file("timeout-exit", "137\n")
        self.assertEqual(self.outcome(), ("", [cw_warning(CTL_TIMED_OUT)], READINGS + calls_apply(self.system)))

    def test_a_ctl_that_outlasts_the_limit_leaves_the_record_unwritten(self):
        # Plants: L-CTLWAIT, L-RECORD.
        self.stub_file("timeout-exit", "124\n")
        self.step()
        self.assertFalse(os.path.exists(self.record))

    def test_a_ctl_that_outlasts_the_limit_leaves_the_seams_exit_0(self):
        # Plant: L-EXIT.
        self.stub_file("timeout-exit", "124\n")
        code, _out, _err = self.run_step()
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
        self.assertEqual(
            self.outcome(),
            (
                "",
                [cw_warning("%s could not be downloaded (mktemp exited 1)" % cw_url("arm64"))],
                READINGS + [CALL_ARCH],
            ),
        )

    def test_a_record_that_cannot_be_written_is_warned(self):
        # Plant: L-RECORD-RC (install's status not checked, so the step reports installed with no
        # record). The record's folder would be under a regular file, so install -D exits 1.
        blocker = os.path.join(self.root, "blocker")
        with open(blocker, "w") as fh:
            fh.write("A regular file where the record's folder would be\n")
        self.record = os.path.join(blocker, "agentspace", "cloudwatch-agent.json")
        got = self.outcome()
        deb = self.downloaded()
        self.assertEqual(
            got,
            (
                "",
                [cw_warning("/etc/agentspace/cloudwatch-agent.json could not be written (install exited 1)")],
                self.fresh_calls("arm64", deb)[:-3],
            ),
        )

    def test_a_package_not_as_pinned_after_the_install_is_warned(self):
        # Plants: L-CHECK (no check after the install), L-EXIT.
        self.stub_file("apt-installs", "1.300074.0b1-1\n")
        got = self.outcome()
        deb = self.downloaded()
        self.assertEqual(
            got,
            (
                "",
                [
                    cw_warning(
                        "after the install, amazon-cloudwatch-agent is "
                        "'install ok installed 1.300074.0b1-1' where "
                        "'install ok installed %s' was expected" % CW_DEB_VERSION
                    )
                ],
                self.fresh_calls("arm64", deb)[:-2],
            ),
        )

    def test_an_agent_that_ends_soon_after_its_start_is_warned(self):
        # It is active for the first look, and activating a moment later (#0672).
        self.stub_file("dies-soon", "")
        out, err = self.outcome()[:2]
        self.assertEqual(
            (out, err),
            (
                "",
                [
                    cw_warning(
                        "after the install, %s is 'enabled activating' where 'enabled active' was expected" % CW_UNIT
                    )
                ],
            ),
        )

    def test_a_unit_not_running_after_the_apply_is_warned(self):
        # Plants: L-CHECK, L-EXIT.
        self.stub_file("ctl-no-start", "")
        got = self.outcome()
        deb = self.downloaded()
        self.assertEqual(
            got,
            (
                "",
                [
                    cw_warning(
                        "after the install, %s is 'enabled activating' where 'enabled active' was expected" % CW_UNIT
                    )
                ],
                self.fresh_calls("arm64", deb),
            ),
        )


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

    def test_any_other_value_is_refused_naming_every_step(self):
        # Plants: L-SEAM-REFUSAL (the refusal's text not updated), S-SEAM-REFUSAL (the text not
        # naming swap, E1.0-T01-S03). E1.10-T01-S02 made sshd a step the seam runs, so the unknown
        # value is now one no step has, and the list names sshd too. E1.15-T02-S09 made disk the last
        # one it names (its step's own cases are test_agentspace_disk.py's).
        code, out, err = self.run_step(only="nosuchstep")
        self.assertEqual(
            (code, out, err.splitlines(), self.calls()),
            (
                1,
                "",
                [
                    (
                        "install.sh: AGENTSPACE_INSTALL_ONLY names no step it can run alone; the "
                        "ones it takes are environment, cloudwatch, swap, alive, ca, sshd, gh, forwards, "
                        "codex, disk and journal"
                    )
                ],
                [],
            ),
        )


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
        if any(w in PACKAGE_TOOLS for w in words[words.index("timeout") + 1 :]):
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
    version = re.search(r"\*\*The pinned version is `([^`]*)`\*\*", section).group(1)  # pyright: ignore[reportOptionalMemberAccess]  # A page without it fails here
    deb_version = re.search(r"dpkg records the \.deb as version `([^`]*)`", section).group(1)  # pyright: ignore[reportOptionalMemberAccess]  # The same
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
    for name in (
        "cloudwatch_version",
        "cloudwatch_deb_version",
        "cloudwatch_base",
        "cloudwatch_sha256_arm64",
        "cloudwatch_sha256_amd64",
    ):
        found = re.findall(r"^\s*%s=(.*)$" % name, text, re.M)
        if len(found) != 1:
            raise AssertionError("%s MUST be assigned exactly once, not %d times" % (name, len(found)))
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
        ("page's amd64 hash", rows["amd64"][1], HASH_SHAPE),
    ):
        if not shape.match(value):
            return "The %s %r is not the shape %s" % (what, value, shape.pattern)
    if pins["cloudwatch_version"] != version:
        return "The version differs from the page's"
    if pins["cloudwatch_deb_version"] != deb_version:
        return "The Debian version differs from the page's"
    for arch in ("arm64", "amd64"):
        url = "%s/ubuntu/%s/%s/amazon-cloudwatch-agent.deb" % (
            pins["cloudwatch_base"],
            arch,
            pins["cloudwatch_version"],
        )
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
        self.assertIsNone(pins_match_table(script_pins(script_text()), operator_table(operator_section(SECTION))))

    def test_the_pins_are_d121s(self):
        # Plant: L-PIN-SCRIPT (a hash in install.sh one digit off, the page left as it is).
        self.assertEqual(
            script_pins(script_text()),
            {
                "cloudwatch_version": CW_VERSION,
                "cloudwatch_deb_version": CW_DEB_VERSION,
                "cloudwatch_base": CW_BASE,
                "cloudwatch_sha256_arm64": CW_SHA256["arm64"],
                "cloudwatch_sha256_amd64": CW_SHA256["amd64"],
            },
        )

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
        for bad in (CW_SHA256["arm64"].upper(), CW_SHA256["arm64"][:-1], CW_SHA256["arm64"] + "0", "g" * 64):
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
        self.assertEqual(
            json.loads(data.decode("utf-8")),
            {
                "agent": {"metrics_collection_interval": 60},
                "metrics": {
                    "namespace": "CWAgent",
                    "append_dimensions": {"InstanceId": "${aws:InstanceId}"},
                    "metrics_collected": {
                        "mem": {"measurement": ["mem_used_percent"]},
                        "swap": {"measurement": ["swap_used_percent"]},
                        "disk": {"resources": ["/"], "measurement": ["used_percent"], "drop_device": True},
                    },
                },
            },
        )

    def test_the_step_runs_after_the_ssh_steps_and_before_the_patch_run(self):
        # Plant: L-PLACE.
        lines = script_text().split("\n")
        calls = [i for i, ln in enumerate(lines) if ln == "cloudwatch_step"]
        self.assertEqual(len(calls), 1, "One call of the step on the host's path, unindented")
        # E1.10-T01-S02 put the SSH steps in one function, install_sshd, called once unindented on
        # the host's path; its call is the SSH steps' place.
        ssh_calls = [i for i, ln in enumerate(lines) if ln == "install_sshd"]
        self.assertEqual(len(ssh_calls), 1, "One call of the SSH steps on the host's path, unindented")
        last_ssh = ssh_calls[0]
        patch = lines.index("if [ -e /run/agentspace/patched ]; then")
        self.assertTrue(
            last_ssh < calls[0] < patch, "The step MUST come after the SSH steps' last line and before the patch run"
        )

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
            (
                "    DEBIAN_FRONTEND=noninteractive timeout 600 apt-get install -y -q --allow-downgrades \\\n"
                '      -o DPkg::Lock::Timeout=300 "$deb" </dev/null >/dev/null 2>&1 || rc=$?\n'
            ),
            "timeout -k 5 300 dpkg -i x.deb\n",
            'arch=$(timeout 5 dpkg --print-architecture 2>/dev/null) || arch=""\n',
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
        self.assertEqual(
            [
                w in flat
                for w in (
                    "AGENTSPACE_CLOUDWATCH_RECORD",
                    "AGENTSPACE_INSTALL_ONLY=cloudwatch",
                    "are for box/tests alone (D63)",
                )
            ],
            [True, True, True],
        )

    def test_no_file_sync_installs_or_runs_sets_the_seam_variables(self):
        # Plants: L-D63, S-D63 (a file that sync installs naming AGENTSPACE_SWAP_ROOT). D63: no
        # unit, script or file that sync installs or runs sets a seam.
        names = (
            "AGENTSPACE_INSTALL_ONLY",
            "AGENTSPACE_CLOUDWATCH_RECORD",
            "AGENTSPACE_SWAP_ROOT",
            "AGENTSPACE_INSTALL_WARNINGS",
            "AGENTSPACE_ALIVE_ROOT",
            "AGENTSPACE_CODEX_ROOT",
            "AGENTSPACE_CODEX_RULES_ROOT",
        )
        found = []
        for path in seam_scan_files():
            with open(path, encoding="utf-8", errors="replace") as fh:
                text = fh.read()
            found += [(os.path.relpath(path, REPO).replace(os.sep, "/"), n) for n in names if n in text]
        # The two programs that each read a seam of their own, which they MUST NOT set for anything they run.
        readers = [
            ("box/system/agentspace-codex-settings", "AGENTSPACE_CODEX_ROOT"),
            ("box/system/agentspace-codex-rules", "AGENTSPACE_CODEX_RULES_ROOT"),
        ]
        found = [f for f in found if f not in readers]
        self.assertEqual(found, [])

    def test_the_seam_scan_reads_the_units_bootstrap_and_the_operator(self):
        # Proof of the scan: it reads the files a planted name would be in.
        files = [os.path.relpath(p, REPO).replace(os.sep, "/") for p in seam_scan_files()]
        self.assertEqual(
            [
                "box/system/agentspace-patch.service" in files,
                "box/bootstrap.sh" in files,
                "box/system/install.sh" in files,
                any(f.startswith("crates/agentspace-sync/src/") for f in files),
            ],
            [True, True, False, True],
        )


# The swap file step (E1.0-T01-S03, #0302; D127, part 3). Every expected value below is written from
# the architect's pins 1 to 11 and ruling R3 and from operator.md ("What sync installs"), never from
# the script's code. The step is driven as a subprocess under AGENTSPACE_INSTALL_ONLY=swap and
# AGENTSPACE_SWAP_ROOT, which puts a throwaway folder before the step's five paths. The classes that
# run it skip as root, as WithNoSeam does: no case touches the host's real swap, disk or /etc, and
# every stand-in that takes a path refuses one outside the case's folder.

GIB = 1 << 30
SW_PIN = 2 * GIB
SW_UNIT = "swapfile.swap"
SW_SYSTEM_DIR = os.path.join(REPO, "box", "system")
SW_STAGED_UNIT = os.path.join(SW_SYSTEM_DIR, "swapfile.swap")
SW_STAGED_CONF = os.path.join(SW_SYSTEM_DIR, "60-agentspace-swap.conf")
SW_HEADER_LINE = "# Installed by agentspace-operator sync (box/system/install.sh, D127); every sync puts it back.\n"
SW_UNIT_BYTES = (
    SW_HEADER_LINE + "[Unit]\nDescription=agentspace swap file (D127)\n\n[Swap]\n"
    "What=/swapfile\n\n[Install]\nWantedBy=swap.target\n"
).encode()
SW_CONF_BYTES = (SW_HEADER_LINE + "vm.swappiness = 10\n").encode()
SW_PROC_HEADER = "Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n"
SW_DF_HEADER = "         Used         Avail"


def sw_installed(state):
    return "Installed: a 2 GiB swap file at /swapfile, on at every boot, swappiness 10 (%s)" % state


def sw_warning(reason):
    return (
        "install.sh: warning: the swap file is not as pinned: %s; the host is usable, and "
        "the next sync tries again" % reason
    )


def sw_over(percent):
    return (
        "the root filesystem would be %d%% used with the swap file, past the 80%% grow "
        "line, so nothing was made; grow the root volume and sync again" % percent
    )


# The calls, as the stand-ins record them: the program's name, then each argument.
CALL_SW_ENABLED_Q = ("systemctl", "is-enabled", "--quiet", SW_UNIT)
CALL_SW_SYSCTL_N = ("sysctl", "-n", "vm.swappiness")
SW_READINGS = [CALL_SW_ENABLED_Q, CALL_SW_SYSCTL_N]
CALL_SW_DF = ("df", "-B1", "--output=used,avail", "/")
CALL_SW_RELOAD = ("systemctl", "daemon-reload")
CALL_SW_ENABLE = ("systemctl", "enable", "--quiet", SW_UNIT)
CALL_SW_SYSCTL_W = ("sysctl", "-q", "-w", "vm.swappiness=10")
SW_CHECK = [("systemctl", "is-enabled", SW_UNIT), CALL_SW_SYSCTL_N]


def sw_making(path):
    """The making as operator.md gives it: fallocate, mkswap and swapon, each as timeout starts it
    where it is bounded, and chmod, which is a real program and records nothing."""
    return [
        ("timeout", "-k", "10", "60", "fallocate", "-l", str(SW_PIN), path),
        ("fallocate", "-l", str(SW_PIN), path),
        ("timeout", "-k", "10", "60", "mkswap", path),
        ("mkswap", path),
        ("swapon", path),
    ]


def sw_unswap(path):
    return [("timeout", "-k", "10", "60", "swapoff", path), ("swapoff", path)]


def sw_stat_calls(path):
    """The calls the stat stand-in records: the size and mode, and the owner of a file not listed."""
    return ("stat", "-c", "%s %a", "--", path), ("stat", "-c", "%u", "--", path)


# The stand-ins. Each appends its call to `calls` in its own folder, answers from files there, and
# prints on the stream the real program prints to. Each that takes a path refuses one outside the
# swap root (`swap-root`), as the real program refuses a path it may not use.
SW_HEAD = r"""#!/bin/bash
d="$(cd "$(dirname "$0")" && pwd)"
record() { { printf '%s' "$1"; shift; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/calls"; }
root="$(cat "$d/swap-root")"
inside() { case "$1" in "$root"/*) return 0 ;; esac; return 1; }
"""

SW_STANDINS = {
    # Prints its header, then the `df-line` file's line, or `df-with`'s while the swap file is still
    # there, so a case can show that a file was removed before df was read. `df-exit` fails it.
    "df": r"""record df "$@"
if [ "$*" != "-B1 --output=used,avail /" ]; then echo "df: the stand-in takes -B1 --output=used,avail / alone" >&2; exit 2; fi
if [ -e "$d/df-exit" ]; then
  echo "df: cannot read table of mounted file systems: No such file or directory" >&2
  exit "$(cat "$d/df-exit")"
fi
echo "         Used         Avail"
if [ -e "$d/df-with" ] && [ -e "$root/swapfile" ]; then cat "$d/df-with"; else cat "$d/df-line"; fi
""",
    # Makes a sparse file of the length with truncate. `fallocate-exit` leaves a part of the file, as the
    # real one does on a full disk, whose last bytes it has taken by then, and fails; `fallocate-makes-nothing` exits 0 and
    # makes no file.
    "fallocate": r"""record fallocate "$@"
if [ "$1" != -l ] || [ $# -ne 3 ]; then echo "fallocate: the stand-in takes -l <length> <path> alone" >&2; exit 2; fi
if ! inside "$3"; then echo "fallocate: cannot open $3: Permission denied" >&2; exit 1; fi
if [ -e "$d/fallocate-exit" ]; then
  truncate -s 57180160 "$3"
  echo "fallocate: fallocate failed: No space left on device" >&2
  exit "$(cat "$d/fallocate-exit")"
fi
if [ -e "$d/fallocate-makes-nothing" ]; then exit 0; fi
truncate -s "$2" "$3"
""",
    # Records the path in `mkswapped` and prints the real program's two lines, or exits `mkswap-exit`.
    "mkswap": r"""record mkswap "$@"
if [ $# -ne 1 ]; then echo "mkswap: the stand-in takes a path alone" >&2; exit 2; fi
if ! inside "$1"; then echo "mkswap: cannot open $1: Permission denied" >&2; exit 1; fi
if [ ! -f "$1" ]; then echo "mkswap: cannot open $1: No such file or directory" >&2; exit 1; fi
if [ -e "$d/mkswap-exit" ]; then
  echo "mkswap: $1: warning: the stand-in was told to fail" >&2
  exit "$(cat "$d/mkswap-exit")"
fi
echo "$1" >> "$d/mkswapped"
echo "Setting up swapspace version 1, size = 2 GiB (2147479552 bytes)"
echo "no label, UUID=00000000-0000-0000-0000-000000000000"
""",
    # Refuses a path outside the root, a missing one, one mkswap did not set up, and one already
    # listed (as the kernel does); `swapon-exit` fails it. On success it lists the path in the
    # root's proc/swaps unless the folder holds `swapon-no-list`; `swapon-removes-file` and
    # `swapon-removes-proc` then take the file, or proc/swaps, away.
    "swapon": r"""record swapon "$@"
if [ $# -ne 1 ]; then echo "swapon: the stand-in takes a path alone" >&2; exit 2; fi
if ! inside "$1"; then echo "swapon: cannot open $1: Permission denied" >&2; exit 255; fi
if [ ! -f "$1" ]; then echo "swapon: cannot open $1: No such file or directory" >&2; exit 255; fi
if ! grep -qxF -- "$1" "$d/mkswapped" 2>/dev/null; then echo "swapon: $1: read swap header failed" >&2; exit 255; fi
proc="$root/proc/swaps"
if awk -v p="$1" 'NR > 1 && $1 == p && $2 != "(deleted)" { f = 1 } END { exit !f }' "$proc"; then
  echo "swapon: $1: swapon failed: Device or resource busy" >&2
  exit 255
fi
if [ -e "$d/swapon-exit" ]; then
  echo "swapon: $1: swapon failed: Invalid argument" >&2
  exit "$(cat "$d/swapon-exit")"
fi
if [ ! -e "$d/swapon-no-list" ]; then printf '%-39s file\t\t2097148\t\t0\t\t-1\n' "$1" >> "$proc"; fi
if [ -e "$d/swapon-removes-file" ]; then rm -f -- "$1"; fi
if [ -e "$d/swapon-removes-proc" ]; then rm -f -- "$proc"; fi
exit 0
""",
    # Takes the path's line out of the root's proc/swaps, or every line for -a. It refuses a file
    # that is gone, as the real one does; `swapoff-exit` fails it.
    "swapoff": r"""record swapoff "$@"
proc="$root/proc/swaps"
if [ "$*" = "-a" ]; then
  head -n 1 "$proc" > "$proc.new" && mv -f "$proc.new" "$proc"
  exit 0
fi
if [ $# -ne 1 ]; then echo "swapoff: the stand-in takes a path or -a alone" >&2; exit 2; fi
if ! inside "$1"; then echo "swapoff: Not superuser." >&2; exit 16; fi
if [ ! -f "$1" ]; then echo "swapoff: $1: swapoff failed: No such file or directory" >&2; exit 4; fi
if [ -e "$d/swapoff-exit" ]; then
  echo "swapoff: $1: swapoff failed: Cannot allocate memory" >&2
  exit "$(cat "$d/swapoff-exit")"
fi
awk -v p="$1" 'NR == 1 || $1 != p' "$proc" > "$proc.new" && mv -f "$proc.new" "$proc"
""",
    # The CloudWatch stand-in's, with one more file: `timeout-exit-<program>` replaces the status of
    # that program alone, and `timeout-exit` that of any. Like the real one, it prints nothing.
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
prog=$(basename "$1")
code=0
"$@" || code=$?
if [ -e "$d/timeout-exit-$prog" ]; then code=$(cat "$d/timeout-exit-$prog")
elif [ -e "$d/timeout-exit" ]; then code=$(cat "$d/timeout-exit"); fi
exit "$code"
""",
    # is-enabled answers from `swap-enabled`; enable makes it unless `enable-no-effect`; `enable-exit`
    # and `daemon-reload-exit` fail those verbs. Any unit but swapfile.swap is refused.
    "systemctl": r"""record systemctl "$@"
quiet=0
verb=""
unit=""
for a in "$@"; do
  case "$a" in --quiet) quiet=1 ;; -*) ;; *) if [ -z "$verb" ]; then verb=$a; else unit=$a; fi ;; esac
done
case "$verb" in
  is-enabled)
    if [ "$unit" != swapfile.swap ] || [ ! -e "$root/etc/systemd/system/$unit" ]; then [ "$quiet" = 1 ] || echo not-found; exit 4; fi
    if [ -e "$d/swap-enabled" ]; then [ "$quiet" = 1 ] || echo enabled; exit 0; fi
    [ "$quiet" = 1 ] || echo disabled
    exit 1 ;;
  enable)
    if [ "$unit" != swapfile.swap ]; then echo "Failed to enable unit: Unit $unit does not exist" >&2; exit 1; fi
    if [ -e "$d/enable-exit" ]; then echo "Failed to enable unit: Access denied" >&2; exit "$(cat "$d/enable-exit")"; fi
    if [ ! -e "$d/enable-no-effect" ]; then : > "$d/swap-enabled"; fi
    exit 0 ;;
  daemon-reload)
    if [ -e "$d/daemon-reload-exit" ]; then echo "Reload daemon failed: Access denied" >&2; exit "$(cat "$d/daemon-reload-exit")"; fi
    exit 0 ;;
esac
echo "systemctl: the stand-in takes is-enabled, enable and daemon-reload alone" >&2
exit 2
""",
    # -n vm.swappiness prints the `swappiness` file (60 without one); -q -w vm.swappiness=10 writes
    # 10 to it, unless the folder holds `sysctl-exit` (which fails it) or `sysctl-no-effect`.
    "sysctl": r"""record sysctl "$@"
case "$*" in
  "-n vm.swappiness")
    if [ -e "$d/swappiness" ]; then cat "$d/swappiness"; else echo 60; fi
    exit 0 ;;
  "-q -w vm.swappiness=10")
    if [ -e "$d/sysctl-exit" ]; then
      echo "sysctl: setting key \"vm.swappiness\": Invalid argument" >&2
      exit "$(cat "$d/sysctl-exit")"
    fi
    if [ ! -e "$d/sysctl-no-effect" ]; then echo 10 > "$d/swappiness"; fi
    exit 0 ;;
esac
echo "sysctl: the stand-in takes -n vm.swappiness or -q -w vm.swappiness=10 alone" >&2
exit 2
""",
}

# The one stand-in for a real program, put first on PATH only where R3's A2 needs a file owned by
# root, which a test running as another user cannot make: `stat -c %u` answers 0 for a path inside
# the root, and `stat-exit` and `stat-owner-exit` fail the size read and the owner read. It records
# to `stat-calls`, not `calls`, and passes every other call to the real stat.
SW_STAT_STANDIN = (
    SW_HEAD
    + r"""{ printf 'stat'; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/stat-calls"
path=""
for a in "$@"; do path=$a; done
if ! inside "$path"; then echo "stat: cannot statx '$path': Permission denied" >&2; exit 1; fi
case "$*" in
  "-c %u -- "*)
    if [ -e "$d/stat-owner-exit" ]; then echo "stat: cannot statx '$path': Input/output error" >&2; exit "$(cat "$d/stat-owner-exit")"; fi
    echo 0
    exit 0 ;;
  "-c %s %a -- "*)
    if [ -e "$d/stat-exit" ]; then echo "stat: cannot statx '$path': Input/output error" >&2; exit "$(cat "$d/stat-exit")"; fi ;;
esac
command -p stat "$@"
exit $?
"""
)

# The one stand-in for chmod, put first on PATH only where a case needs the in-place chmod of a
# listed file to fail, which the real chmod does not do on a file the test owns. It takes `0600
# <path>` alone, refuses a path outside the swap root, prints on stderr as the real chmod does, and
# fails with the status in `chmod-exit`.
SW_CHMOD_STANDIN = (
    SW_HEAD
    + r"""record chmod "$@"
if [ $# -ne 2 ] || [ "$1" != 0600 ]; then echo "chmod: the stand-in takes 0600 <path> alone" >&2; exit 2; fi
if ! inside "$2"; then echo "chmod: cannot access '$2': Permission denied" >&2; exit 1; fi
echo "chmod: changing permissions of '$2': Operation not permitted" >&2
exit "$(cat "$d/chmod-exit")"
"""
)


class SwapBase(unittest.TestCase):
    """A throwaway tree: the script and the two files it stages, the stand-ins, the swap root with
    its proc, systemd and sysctl.d folders, a working directory, a home and a temp folder. It starts
    as a host with no swap, no unit, no sysctl file, swappiness 60 and a roomy root disk (4 GiB used
    and 16 GiB available), whose stand-ins make the file a stand-in swapon lists."""

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest("MUST NOT run as root: a step that left the seam would reach the real swap and /etc")
        self.root = tempfile.mkdtemp(prefix="install-swap-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.warnings = throwaway_warnings(self)
        self.system = os.path.join(self.root, "system")
        self.stubs = os.path.join(self.root, "stubs")
        self.sroot = os.path.join(self.root, "sroot")
        self.cwd = os.path.join(self.root, "cwd")
        self.home = os.path.join(self.root, "home")
        self.tmp = os.path.join(self.root, "tmp")
        for d in (self.system, self.stubs, self.sroot, self.cwd, self.home, self.tmp):
            os.mkdir(d)
        self.proc_dir = os.path.join(self.sroot, "proc")
        self.systemd_dir = os.path.join(self.sroot, "etc", "systemd", "system")
        self.sysctl_dir = os.path.join(self.sroot, "etc", "sysctl.d")
        for d in (self.proc_dir, self.systemd_dir, self.sysctl_dir):
            os.makedirs(d)
        # Runs before the tree is removed (last in, first out): a case may have made a folder
        # read-only.
        self.addCleanup(os.chmod, self.sroot, 0o755)
        self.swapfile = os.path.join(self.sroot, "swapfile")
        self.proc = os.path.join(self.proc_dir, "swaps")
        self.unit = os.path.join(self.systemd_dir, "swapfile.swap")
        self.conf = os.path.join(self.sysctl_dir, "60-agentspace-swap.conf")
        self.script = os.path.join(self.system, "install.sh")
        shutil.copyfile(SCRIPT, self.script)
        shutil.copyfile(SW_STAGED_UNIT, os.path.join(self.system, "swapfile.swap"))
        shutil.copyfile(SW_STAGED_CONF, os.path.join(self.system, "60-agentspace-swap.conf"))
        for name, body in SW_STANDINS.items():
            self.put_program(name, SW_HEAD + body)
        self.stub_file("swap-root", self.sroot)
        with open(self.proc, "w") as fh:
            fh.write(SW_PROC_HEADER)
        self.set_df(4 * GIB, 16 * GIB)
        # The bootstrap's marker (D132), there by default: a host whose bootstrap has finished.
        self.marker = os.path.join(self.sroot, "var", "lib", "agentspace", "bootstrapped")
        self.put_marker()

    # Scenario helpers.
    def put_marker(self):
        """Writes the bootstrap's marker as box/bootstrap.sh does: an empty file, mode 0644."""
        os.makedirs(os.path.dirname(self.marker), exist_ok=True)
        with open(self.marker, "w"):
            pass
        os.chmod(self.marker, 0o644)

    def no_marker(self):
        """Removes the bootstrap's marker: a host whose toolchain bootstrap has not finished."""
        os.remove(self.marker)

    def put_program(self, name, text):
        p = os.path.join(self.stubs, name)
        with open(p, "w") as fh:
            fh.write(text)
        os.chmod(p, 0o755)

    def stat_standin(self):
        """Puts the stat stand-in first on PATH: files read as owned by root (R3, A2)."""
        self.put_program("stat", SW_STAT_STANDIN)

    def chmod_standin(self, status):
        """Puts the chmod stand-in first on PATH: it fails with this status."""
        self.put_program("chmod", SW_CHMOD_STANDIN)
        self.stub_file("chmod-exit", "%d\n" % status)

    def stub_file(self, name, data=""):
        with open(os.path.join(self.stubs, name), "w") as fh:
            fh.write(data)

    def set_df(self, used, avail, name="df-line"):
        self.stub_file(name, "%d %d\n" % (used, avail))

    def put_swapfile(self, size=SW_PIN, mode=0o600, listed=True, stale=False):
        with open(self.swapfile, "wb") as fh:
            if stale:
                fh.write(b"STALE\n")
            fh.truncate(size)
        os.chmod(self.swapfile, mode)
        if listed:
            self.list_swap(self.swapfile)

    def list_swap(self, path, kind="file", name=None):
        with open(self.proc, "a") as fh:
            fh.write("%-39s %s\t\t2097148\t\t0\t\t-1\n" % (name or path, kind))

    def put_unit_and_conf(self, unit=True, conf=True):
        if unit:
            shutil.copyfile(SW_STAGED_UNIT, self.unit)
        if conf:
            shutil.copyfile(SW_STAGED_CONF, self.conf)

    def set_swappiness(self, value):
        self.stub_file("swappiness", "%d\n" % value)

    def set_enabled(self):
        self.stub_file("swap-enabled")

    def already_there(self):
        """The host as pinned: the file listed at 2147483648 bytes, mode 0600, the unit as shipped
        and enabled, the sysctl file as shipped, swappiness 10."""
        self.put_swapfile()
        self.put_unit_and_conf()
        self.set_enabled()
        self.set_swappiness(10)

    def age_files(self):
        """Gives every file in the swap root an old modification time, so a rewrite shows."""
        for d, _, files in os.walk(self.sroot):
            for f in files:
                os.utime(os.path.join(d, f), (1000000000, 1000000000), follow_symlinks=False)

    def snapshot(self):
        """Every file in the swap root: its path, inode, modification time, size and mode."""
        rows = []
        for d, _, files in os.walk(self.sroot):
            for f in files:
                p = os.path.join(d, f)
                s = os.lstat(p)
                rows.append(
                    (os.path.relpath(p, self.sroot), s.st_ino, s.st_mtime_ns, s.st_size, stat.S_IMODE(s.st_mode))
                )
        return sorted(rows)

    def read_bytes(self, path):
        with open(path, "rb") as fh:
            return fh.read()

    def proc_lines(self):
        with open(self.proc) as fh:
            return [ln.rstrip("\n") for ln in fh.readlines()[1:]]

    def _recorded(self, name):
        p = os.path.join(self.stubs, name)
        if not os.path.exists(p):
            return []
        with open(p) as fh:
            return [tuple(ln.rstrip("\n").split("\t")) for ln in fh if ln.strip()]

    def calls(self):
        return self._recorded("calls")

    def stat_calls(self):
        return self._recorded("stat-calls")

    def forget_calls(self):
        p = os.path.join(self.stubs, "calls")
        if os.path.exists(p):
            os.remove(p)

    def fresh_calls(self, check=True):
        """Every call of a host with none, in order: the readings, df, the making, the unit, the
        sysctl file and the checks after it."""
        return (
            SW_READINGS
            + [CALL_SW_DF]
            + sw_making(self.swapfile)
            + [CALL_SW_RELOAD, CALL_SW_ENABLE, CALL_SW_SYSCTL_W]
            + (SW_CHECK if check else [])
        )

    def run_step(self, only="swap"):
        env = {
            "PATH": self.stubs + ":/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_ONLY": only,
            "AGENTSPACE_SWAP_ROOT": self.sroot,
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
        }
        r = subprocess.run(
            ["bash", self.script],
            env=env,
            cwd=self.cwd,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def step(self):
        """Runs the step under the seam, which MUST exit 0 whatever the step did (P4)."""
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The seam's run MUST exit 0 whatever the step did")
        return out, err

    def outcome(self):
        """Stdout, stderr's lines and the calls, for one assertion on what the step did."""
        out, err = self.step()
        return out, err.splitlines(), self.calls()

    def warned(self, reason, calls):
        """What a failure MUST be: no stdout, the one warning alone on stderr, and these calls."""
        return ("", [sw_warning(reason)], calls)


class SwapFresh(SwapBase):
    """A host with no swap file: made at the pin, on, enabled at boot, with swappiness 10."""

    def test_every_call_exactly_in_order(self):
        # Plants: S-NONE, S-SIZE, S-SIZE-4G, S-UNIT, S-UNIT-ENABLE, S-SYSCTL, S-BOUND, S-BOUND-MKSWAP,
        # S-BOUND-SWAPON, S-BOUND-LIMIT, S-BARE, S-MODE, S-CHECK, S-ROOT, S-DISK-DENOM.
        self.step()
        self.assertEqual(self.calls(), self.fresh_calls())

    def test_the_file_is_listed_at_the_pin(self):
        # Plants: S-NONE, S-SIZE, S-ROOT.
        self.step()
        self.assertEqual(
            (os.stat(self.swapfile).st_size, self.proc_lines()),
            (SW_PIN, [self.swapfile + " file\t\t2097148\t\t0\t\t-1"]),
        )

    def test_the_file_is_0600(self):
        # Plants: S-NONE, S-MODE.
        self.step()
        self.assertEqual(stat.S_IMODE(os.stat(self.swapfile).st_mode), 0o600)

    def test_prints_made_alone(self):
        # Plants: S-NONE, S-QUIET, S-MODE, S-SYSCTL, S-UNIT-ENABLE, S-ROOT.
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([sw_installed("made")], ""))

    def test_swappiness_is_set(self):
        # Plants: S-NONE, S-SYSCTL.
        self.step()
        self.assertEqual(self.read_bytes(os.path.join(self.stubs, "swappiness")), b"10\n")

    def test_the_unit_is_installed_as_shipped(self):
        # Plants: S-NONE, S-UNIT, S-ROOT.
        self.step()
        self.assertEqual(self.read_bytes(self.unit), SW_UNIT_BYTES)

    def test_the_sysctl_file_is_installed_as_shipped(self):
        # Plants: S-NONE, S-CONF, S-ROOT.
        self.step()
        self.assertEqual(self.read_bytes(self.conf), SW_CONF_BYTES)

    def test_the_unit_and_the_sysctl_file_are_mode_0644(self):
        # Plants: S-NONE, S-INSTALL-MODE.
        self.step()
        self.assertEqual(
            (stat.S_IMODE(os.stat(self.unit).st_mode), stat.S_IMODE(os.stat(self.conf).st_mode)), (0o644, 0o644)
        )

    def test_the_unit_is_enabled(self):
        # Plants: S-NONE, S-UNIT-ENABLE.
        self.step()
        self.assertTrue(os.path.exists(os.path.join(self.stubs, "swap-enabled")))

    def test_the_tree_holds_the_five_files_and_nothing_else(self):
        # Plants: S-NONE, S-ROOT. The fifth is the bootstrap's marker the case put (D132).
        self.step()
        found = sorted(
            os.path.relpath(os.path.join(d, f), self.root)
            for d, _, files in os.walk(self.root)
            for f in files
            if not d.startswith(self.stubs)
        )
        self.assertEqual(
            found,
            sorted(
                [
                    os.path.join("system", "install.sh"),
                    os.path.join("system", "swapfile.swap"),
                    os.path.join("system", "60-agentspace-swap.conf"),
                    os.path.join("sroot", "swapfile"),
                    os.path.join("sroot", "proc", "swaps"),
                    os.path.join("sroot", "etc", "systemd", "system", "swapfile.swap"),
                    os.path.join("sroot", "etc", "sysctl.d", "60-agentspace-swap.conf"),
                    os.path.join("sroot", "var", "lib", "agentspace", "bootstrapped"),
                ]
            ),
        )


class SwapAlreadyThere(SwapBase):
    """The file listed at 2147483648 bytes and mode 0600, the unit as shipped and enabled, the
    sysctl file as shipped, swappiness 10: the step reads and changes nothing."""

    def test_only_the_readings_are_taken(self):
        # Plants: S-TWICE, S-DISK-ALWAYS, S-SIZE.
        self.already_there()
        self.step()
        self.assertEqual(self.calls(), SW_READINGS)

    def test_it_says_already_there(self):
        # Plants: S-TWICE, S-SIZE, S-NONE.
        self.already_there()
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([sw_installed("already there")], ""))

    def test_nothing_is_written(self):
        # Plants: S-TWICE.
        self.already_there()
        self.age_files()
        before = self.snapshot()
        self.step()
        self.assertEqual(self.snapshot(), before)

    def test_a_second_run_changes_nothing(self):
        # Plants: S-TWICE, S-NONE, S-DISK-ALWAYS. The first run makes the file; the second reads.
        self.step()
        self.age_files()
        before = self.snapshot()
        self.forget_calls()
        out, err = self.step()
        self.assertEqual(
            (out.splitlines(), err, self.calls(), self.snapshot()),
            ([sw_installed("already there")], "", SW_READINGS, before),
        )


class SwapRepair(SwapBase):
    """What the step does with what it finds at the path, in the unit and in the sysctl file."""

    def test_a_0644_file_is_chmodded_in_place(self):
        # Plants: S-MODE-INPLACE, S-MODE-READ.
        self.already_there()
        os.chmod(self.swapfile, 0o644)
        ino = os.stat(self.swapfile).st_ino
        out, err, calls = self.outcome()
        self.assertEqual(
            (out.splitlines(), err, calls, stat.S_IMODE(os.stat(self.swapfile).st_mode), os.stat(self.swapfile).st_ino),
            ([sw_installed("settings applied")], [], SW_READINGS + SW_CHECK, 0o600, ino),
        )

    def test_a_unit_not_as_shipped_is_put_right(self):
        # Plants: S-UNIT, S-LAZY.
        self.already_there()
        with open(self.unit, "w") as fh:
            fh.write("[Swap]\nWhat=/other\n")
        out, err, calls = self.outcome()
        self.assertEqual(
            (out.splitlines(), err, calls, self.read_bytes(self.unit)),
            ([sw_installed("settings applied")], [], SW_READINGS + [CALL_SW_RELOAD] + SW_CHECK, SW_UNIT_BYTES),
        )

    def test_a_disabled_unit_is_enabled(self):
        # Plants: S-UNIT-ENABLE, S-LAZY.
        self.already_there()
        os.remove(os.path.join(self.stubs, "swap-enabled"))
        out, err, calls = self.outcome()
        self.assertEqual(
            (out.splitlines(), err, calls),
            ([sw_installed("settings applied")], [], SW_READINGS + [CALL_SW_ENABLE] + SW_CHECK),
        )

    def test_a_sysctl_file_not_as_shipped_is_put_right(self):
        # Plants: S-CONF, S-LAZY. Swappiness is 10, so the value is not set again.
        self.already_there()
        with open(self.conf, "w") as fh:
            fh.write("vm.swappiness = 60\n")
        out, err, calls = self.outcome()
        self.assertEqual(
            (out.splitlines(), err, calls, self.read_bytes(self.conf)),
            ([sw_installed("settings applied")], [], SW_READINGS + SW_CHECK, SW_CONF_BYTES),
        )

    def test_a_swappiness_not_10_is_set(self):
        # Plants: S-SYSCTL, S-LAZY.
        self.already_there()
        self.set_swappiness(60)
        out, err, calls = self.outcome()
        self.assertEqual(
            (out.splitlines(), err, calls),
            ([sw_installed("settings applied")], [], SW_READINGS + [CALL_SW_SYSCTL_W] + SW_CHECK),
        )

    def test_a_sysctl_file_put_right_does_not_set_swappiness_again(self):
        # Plant: S-SYSCTL-ALWAYS (sysctl -w run though swappiness already reads 10).
        self.already_there()
        os.remove(self.conf)
        _out, _err, calls = self.outcome()
        self.assertEqual(calls, SW_READINGS + SW_CHECK)

    def test_a_unit_put_right_leaves_the_sysctl_file_alone(self):
        # Plant: S-REWRITE (the sysctl file written without its cmp).
        self.already_there()
        os.remove(self.unit)
        self.age_files()
        before = [r for r in self.snapshot() if r[0].startswith(os.path.join("etc", "sysctl.d"))]
        self.step()
        after = [r for r in self.snapshot() if r[0].startswith(os.path.join("etc", "sysctl.d"))]
        self.assertEqual(after, before)

    def test_a_sysctl_file_put_right_leaves_the_unit_alone(self):
        # Plant: S-REWRITE-UNIT (the unit written without its cmp, and daemon-reload run).
        self.already_there()
        os.remove(self.conf)
        _out, _err, calls = self.outcome()
        self.assertEqual(calls, SW_READINGS + SW_CHECK)

    def test_an_unlisted_file_at_the_pin_is_made_again(self):
        # Plants: S-STALE. A file not listed is not swap, whatever its size and mode: it is
        # removed, so the stale bytes are gone, and made again.
        self.stat_standin()
        self.put_swapfile(listed=False, stale=True)
        out, err, calls = self.outcome()
        self.assertEqual(
            (out.splitlines(), err, calls, self.read_bytes(self.swapfile)[:6], self.proc_lines()),
            (
                [sw_installed("made")],
                [],
                self.fresh_calls(),
                b"\0" * 6,
                [self.swapfile + " file\t\t2097148\t\t0\t\t-1"],
            ),
        )

    def test_an_unlisted_file_of_another_size_is_removed_and_made(self):
        # Plants: S-UNLISTED-KEEP (the file left where it is: the stale bytes stay).
        self.stat_standin()
        self.put_swapfile(size=GIB, mode=0o644, listed=False, stale=True)
        out, err, calls = self.outcome()
        self.assertEqual(
            (out.splitlines(), err, calls, self.read_bytes(self.swapfile)[:6], os.stat(self.swapfile).st_size),
            ([sw_installed("made")], [], self.fresh_calls(), b"\0" * 6, SW_PIN),
        )

    def test_a_listed_file_of_another_size_is_replaced(self):
        # Plants: S-WRONGSIZE, S-SWAPOFF, S-BOUND-SWAPOFF.
        self.put_swapfile(size=GIB)
        out, err, calls = self.outcome()
        expected = (
            SW_READINGS
            + [CALL_SW_DF]
            + sw_unswap(self.swapfile)
            + sw_making(self.swapfile)[:]
            + [CALL_SW_RELOAD, CALL_SW_ENABLE, CALL_SW_SYSCTL_W]
            + SW_CHECK
        )
        self.assertEqual(
            (out.splitlines(), err, calls, os.stat(self.swapfile).st_size, self.proc_lines()),
            ([sw_installed("replaced")], [], expected, SW_PIN, [self.swapfile + " file\t\t2097148\t\t0\t\t-1"]),
        )

    def test_another_swap_area_is_left_alone(self):
        # Plant: S-OTHER (swapoff -a, which turns every area off).
        other = [self.sroot + "/zram0\tpartition\t2097148\t0\t100", self.sroot + "/other-swap\tfile\t1024\t0\t-3"]
        for line in other:
            with open(self.proc, "a") as fh:
                fh.write(line + "\n")
        self.put_swapfile(size=GIB)
        self.step()
        self.assertEqual(sorted(self.proc_lines()), sorted(other + [self.swapfile + " file\t\t2097148\t\t0\t\t-1"]))

    def test_replacing_with_another_swap_area_on_turns_off_the_file_alone(self):
        # Plant: S-OTHER.
        self.list_swap(self.sroot + "/zram0", kind="partition")
        self.put_swapfile(size=GIB)
        calls = self.outcome()[2]
        self.assertEqual([c for c in calls if c[0] == "swapoff"], [("swapoff", self.swapfile)])

    def test_a_swap_area_with_a_similar_name_is_not_the_file(self):
        # Plant: S-OTHER-COUNT (a prefix of the path counted as the path).
        self.stat_standin()
        self.list_swap(self.swapfile + "2")
        self.put_swapfile(listed=False)
        out, err, calls = self.outcome()
        self.assertEqual((out.splitlines(), err, calls), ([sw_installed("made")], [], self.fresh_calls()))

    def test_a_deleted_line_does_not_list_the_file(self):
        # Plant: S-DELETED (the type field not read). /proc/swaps prints `/swapfile (deleted)` for
        # a file that was removed while on.
        self.stat_standin()
        self.list_swap(self.swapfile, name=self.swapfile + " (deleted)")
        self.put_swapfile(listed=False)
        out, err, calls = self.outcome()
        self.assertEqual((out.splitlines(), err, calls), ([sw_installed("made")], [], self.fresh_calls()))

    def test_a_listed_file_is_not_asked_its_owner(self):
        # Plant: S-OWNER-LISTED (stat -c %u run for a listed file too).
        self.stat_standin()
        self.already_there()
        self.step()
        self.assertEqual(self.stat_calls(), [sw_stat_calls(self.swapfile)[0]])

    def test_an_unlisted_file_is_asked_its_owner_after_its_size(self):
        # Plant: S-FOREIGN.
        self.stat_standin()
        self.put_swapfile(listed=False)
        self.step()
        size_call, owner_call = sw_stat_calls(self.swapfile)
        self.assertEqual(self.stat_calls(), [size_call, owner_call, size_call])


class SwapForeign(SwapBase):
    """R3, A2: an unlisted regular file is removed only when it is not a symlink and root owns it.
    These cases run as another user, so the file's owner is not root."""

    def foreign_file(self):
        self.put_swapfile(listed=False, stale=True)
        self.age_files()
        return self.snapshot()

    def reason(self):
        return "/swapfile is owned by user %d, not root, and is not on as swap, so it was left as it is" % os.getuid()

    def test_a_file_owned_by_another_user_is_left_and_warned(self):
        # Plants: S-FOREIGN, S-FOREIGN-DROP.
        self.foreign_file()
        self.assertEqual(self.outcome(), self.warned(self.reason(), SW_READINGS))

    def test_a_file_owned_by_another_user_is_left_untouched(self):
        # Plants: S-FOREIGN, S-FOREIGN-DROP.
        before = self.foreign_file()
        self.step()
        self.assertEqual((self.snapshot(), self.read_bytes(self.swapfile)[:6]), (before, b"STALE\n"))

    def test_a_file_owned_by_another_user_is_not_counted_against_the_disk(self):
        # Plant: S-FOREIGN-DROP (the disk read, and the file replaced, for a file left alone).
        self.foreign_file()
        self.step()
        self.assertEqual([c for c in self.calls() if c[0] in ("df", "fallocate", "swapon")], [])

    def test_a_file_owned_by_root_is_removed_and_made(self):
        # Plants: S-FOREIGN (owner test inverted). The stat stand-in answers 0 for the owner.
        self.stat_standin()
        self.foreign_file()
        out, err, calls = self.outcome()
        self.assertEqual(
            (out.splitlines(), err, calls, self.read_bytes(self.swapfile)[:6]),
            ([sw_installed("made")], [], self.fresh_calls(), b"\0" * 6),
        )


class SwapDisk(SwapBase):
    """The small-root-disk rule (pin 3): made only at or under 80% of used plus available."""

    TOTAL = 10 * GIB

    def disk(self, used):
        self.set_df(used, self.TOTAL - used)

    def test_past_the_line_makes_nothing(self):
        # Plants: S-DISK. 7 GiB used of 10 is 90% with the 2 GiB file.
        self.disk(7 * GIB)
        out, _err, calls = self.outcome()
        self.assertEqual(
            (
                out,
                calls,
                os.path.lexists(self.swapfile),
                self.proc_lines(),
                os.path.exists(self.unit),
                os.path.exists(self.conf),
            ),
            ("", SW_READINGS + [CALL_SW_DF], False, [], False, False),
        )

    def test_past_the_line_warns_with_its_percent(self):
        # Plants: S-DISK, S-DISK-PERCENT (the percent rounded down). One byte past 90% reads 91.
        self.set_df(7 * GIB + 1, 3 * GIB - 1)
        out, err = self.step()
        self.assertEqual((out, err.splitlines()), ("", [sw_warning(sw_over(91))]))

    def test_exactly_80_percent_is_made(self):
        # Plant: S-DISK-EDGE (the line read as under 80%, not at or under).
        self.disk(6 * GIB)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([sw_installed("made")], ""))

    def test_one_byte_past_is_refused(self):
        # Plants: S-DISK, S-DISK-EDGE-HIGH (the line at 81%), S-DISK-PERCENT (80.0000001% reads 81).
        self.set_df(6 * GIB + 1, 4 * GIB - 1)
        out, err = self.step()
        self.assertEqual((out, err.splitlines()), ("", [sw_warning(sw_over(81))]))

    def test_the_base_is_used_plus_available(self):
        # Plant: S-DISK-DENOM (used, or available, alone as the base). 3 GiB of 4.5 GiB is 66.7%;
        # as a share of used alone it would be 300%.
        self.set_df(GIB, 3 * GIB + GIB // 2)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([sw_installed("made")], ""))

    def test_the_percent_is_of_used_plus_available(self):
        # Plant: S-DISK-DENOM. 7 GiB of 7 GiB is 100%.
        self.set_df(5 * GIB, 2 * GIB)
        out, err = self.step()
        self.assertEqual((out, err.splitlines()), ("", [sw_warning(sw_over(100))]))

    def test_a_listed_file_replaced_counts_its_bytes_as_freed(self):
        # Plant: S-DISK-CREDIT. 6.5 GiB used with the 1 GiB file is 7.5 GiB with the new one, 75%;
        # without the credit it would be 8.5 GiB, 85%.
        self.put_swapfile(size=GIB)
        self.set_df(6 * GIB + GIB // 2, 3 * GIB + GIB // 2)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([sw_installed("replaced")], ""))

    def test_a_listed_file_of_another_size_stays_on_when_it_would_cross(self):
        # Plants: S-DISK. 9 GiB used less the 1 GiB file, plus 2 GiB, is 10 GiB: 100%.
        self.put_swapfile(size=GIB)
        self.disk(9 * GIB)
        out, err, calls = self.outcome()
        self.assertEqual(
            (out, err, calls, os.stat(self.swapfile).st_size, self.proc_lines()),
            (
                "",
                [sw_warning(sw_over(100))],
                SW_READINGS + [CALL_SW_DF],
                GIB,
                [self.swapfile + " file\t\t2097148\t\t0\t\t-1"],
            ),
        )

    def test_a_bigger_listed_file_is_replaced_past_the_line(self):
        # Plant: S-DISK-SHRINK (swap_bytes at or under the credit not allowed). 9.5 GiB used, less
        # the 3 GiB file and plus 2 GiB, is 85%, but the new file is the smaller.
        self.put_swapfile(size=3 * GIB)
        self.set_df(9 * GIB + GIB // 2, GIB // 2)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([sw_installed("replaced")], ""))

    def test_an_unlisted_file_is_removed_before_df(self):
        # Plant: S-DISK-UNLISTED. df reads 95% while the 2 GiB unlisted file is there and 75%
        # once it is gone.
        self.stat_standin()
        self.put_swapfile(listed=False, stale=True)
        self.set_df(7 * GIB + GIB // 2, 2 * GIB + GIB // 2, name="df-with")
        self.set_df(5 * GIB + GIB // 2, 4 * GIB + GIB // 2)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([sw_installed("made")], ""))

    def test_an_unlisted_file_is_removed_though_the_disk_has_no_room(self):
        # Plants: S-DISK-UNLISTED, S-UNLISTED-KEEP. The removal is the one change a refusal leaves.
        self.stat_standin()
        self.put_swapfile(listed=False, stale=True)
        self.disk(9 * GIB)
        self.set_df(9 * GIB, GIB, name="df-with")
        out, err = self.step()
        self.assertEqual(
            (out, err.splitlines(), os.path.lexists(self.swapfile)), ("", [sw_warning(sw_over(110))], False)
        )


class SwapFailures(SwapBase):
    """P4: each failure stops the step with its one warning on stderr, nothing on stdout, and the
    seam's run exits 0. The program that fails is a stand-in told to, or a real one on a file
    whose shape makes it fail."""

    # The proc/swaps and file states a failure leaves are asserted by their own cases below.

    def test_an_unreadable_proc_swaps_touches_nothing(self):
        # Plants: S-PROC, S-EXIT, S-STREAM. A stale file that root owns is there to be removed.
        self.stat_standin()
        self.put_swapfile(listed=False, stale=True)
        os.chmod(self.proc, 0)
        self.assertEqual(self.outcome(), self.warned("/proc/swaps could not be read", []))

    def test_a_missing_proc_swaps_touches_nothing(self):
        # Plants: S-PROC, S-EXIT, S-STREAM.
        self.stat_standin()
        self.put_swapfile(listed=False, stale=True)
        os.remove(self.proc)
        self.assertEqual(self.outcome(), self.warned("/proc/swaps could not be read", []))

    def test_an_unreadable_proc_swaps_leaves_the_file_as_it_was(self):
        # Plant: S-PROC.
        self.stat_standin()
        self.put_swapfile(listed=False, stale=True)
        os.chmod(self.proc, 0)
        self.step()
        self.assertEqual(self.read_bytes(self.swapfile)[:6], b"STALE\n")

    def test_a_stat_that_fails_is_warned(self):
        # Plants: S-STAT, S-EXIT, S-STREAM.
        self.stat_standin()
        self.put_swapfile()
        self.stub_file("stat-exit", "3\n")
        self.assertEqual(self.outcome(), self.warned("stat exited 3 reading /swapfile", []))

    def test_an_owner_stat_that_fails_is_warned(self):
        # Plants: S-STAT-OWNER, S-EXIT, S-STREAM.
        self.stat_standin()
        self.put_swapfile(listed=False)
        self.stub_file("stat-owner-exit", "4\n")
        self.assertEqual(self.outcome(), self.warned("stat exited 4 reading /swapfile", []))

    def test_a_directory_at_the_path_is_left_and_warned(self):
        # Plants: S-NOTFILE, S-EXIT, S-STREAM.
        os.mkdir(self.swapfile)
        self.assertEqual(
            self.outcome(), self.warned("/swapfile is not a regular file, so it was left as it is", SW_READINGS)
        )
        self.assertTrue(os.path.isdir(self.swapfile) and os.listdir(self.swapfile) == [])

    def test_a_symlink_at_the_path_is_left_and_warned(self):
        # Plants: S-NOTFILE, S-EXIT, S-STREAM. Its target is a file that MUST NOT be changed.
        target = os.path.join(self.sroot, "target")
        with open(target, "wb") as fh:
            fh.write(b"TARGET\n")
        os.symlink(target, self.swapfile)
        self.assertEqual(
            self.outcome(), self.warned("/swapfile is not a regular file, so it was left as it is", SW_READINGS)
        )
        self.assertEqual((os.readlink(self.swapfile), self.read_bytes(target)), (target, b"TARGET\n"))

    def test_a_dangling_symlink_at_the_path_is_left_and_warned(self):
        # Plants: S-NOTFILE, S-EXIT, S-STREAM.
        target = os.path.join(self.sroot, "nowhere")
        os.symlink(target, self.swapfile)
        self.assertEqual(
            self.outcome(), self.warned("/swapfile is not a regular file, so it was left as it is", SW_READINGS)
        )
        self.assertEqual((os.readlink(self.swapfile), os.path.lexists(target)), (target, False))

    def test_a_rm_that_fails_on_an_unlisted_file_is_warned(self):
        # Plants: S-RC-RM, S-EXIT, S-STREAM. The folder is read-only, so rm cannot remove the file.
        self.stat_standin()
        self.put_swapfile(listed=False, stale=True)
        os.chmod(self.sroot, 0o555)
        self.assertEqual(self.outcome(), self.warned("rm exited 1 removing /swapfile", SW_READINGS))

    def test_a_df_that_fails_is_warned(self):
        # Plants: S-RC-DF, S-EXIT, S-STREAM.
        self.stub_file("df-exit", "7\n")
        self.assertEqual(
            self.outcome(),
            self.warned("the root filesystem's use could not be read (df exited 7)", SW_READINGS + [CALL_SW_DF]),
        )

    def df_shape(self, text, shown):
        self.stub_file("df-line", text)
        self.assertEqual(
            self.outcome(),
            self.warned(
                "df printed '%s' where the root filesystem's used and available bytes were expected" % shown,
                SW_READINGS + [CALL_SW_DF],
            ),
        )

    def test_a_df_line_that_is_not_two_integers_is_warned(self):
        # Plants: S-DFZERO, S-EXIT, S-STREAM.
        self.df_shape("garbage\n", "garbage")

    def test_a_df_header_alone_is_warned(self):
        # Plants: S-DFZERO, S-EXIT, S-STREAM.
        self.df_shape("", SW_DF_HEADER)

    def test_a_df_line_of_zero_bytes_is_warned(self):
        # Plants: S-DFZERO, S-EXIT, S-STREAM.
        self.df_shape("0 0\n", "0 0")

    def test_a_df_line_with_a_third_field_is_warned(self):
        # Plants: S-DFSHAPE, S-EXIT, S-STREAM.
        self.df_shape("100 200 300\n", "100 200 300")

    def test_a_df_line_with_a_word_before_the_numbers_is_warned(self):
        # Plants: S-DFSHAPE, S-EXIT, S-STREAM.
        self.df_shape("x 100 200\n", "x 100 200")

    def test_a_df_number_of_19_digits_is_warned(self):
        # Plants: S-DFSHAPE, S-EXIT, S-STREAM.
        self.df_shape("1234567890123456789 5\n", "1234567890123456789 5")

    def test_a_df_number_of_16_digits_is_warned(self):
        # Plant: S-DFBOUND (the digit bound back to 18, where need * 100 can overflow). A 16-digit
        # field MUST be read as no number, so the line is df's unexpected shape.
        self.df_shape("1234567890123456 5\n", "1234567890123456 5")

    def test_a_failed_swapoff_leaves_the_file_on(self):
        # Plants: S-SWAPOFF, S-RC-SWAPOFF, S-EXIT, S-STREAM.
        self.put_swapfile(size=GIB)
        self.stub_file("swapoff-exit", "9\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "swapoff exited 9 turning off /swapfile to replace it; it is left on",
                SW_READINGS + [CALL_SW_DF] + sw_unswap(self.swapfile),
            ),
        )
        self.assertEqual(
            (os.stat(self.swapfile).st_size, self.proc_lines()), (GIB, [self.swapfile + " file\t\t2097148\t\t0\t\t-1"])
        )

    def test_a_swapoff_stopped_at_its_limit_is_warned(self):
        # Plants: S-BOUND-SWAPOFF (no timeout, so the stand-in's 124 is never read), S-EXIT.
        self.put_swapfile(size=GIB)
        self.stub_file("timeout-exit-swapoff", "124\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "swapoff did not finish within 60 seconds and was stopped turning off /swapfile to "
                "replace it; it is left on",
                SW_READINGS + [CALL_SW_DF] + sw_unswap(self.swapfile),
            ),
        )

    def test_a_swapoff_killed_at_its_limit_is_warned_as_stopped(self):
        # Plant: S-STOPPED-REASON (only 124 read as the limit's). 137 is SIGKILL, timeout's -k.
        self.put_swapfile(size=GIB)
        self.stub_file("timeout-exit-swapoff", "137\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "swapoff did not finish within 60 seconds and was stopped turning off /swapfile to "
                "replace it; it is left on",
                SW_READINGS + [CALL_SW_DF] + sw_unswap(self.swapfile),
            ),
        )

    def test_a_rm_that_fails_on_a_listed_file_is_warned(self):
        # Plants: S-RC-RM-LISTED, S-EXIT, S-STREAM. Once swapoff succeeded, rm cannot remove it.
        self.put_swapfile(size=GIB)
        os.chmod(self.sroot, 0o555)
        self.assertEqual(
            self.outcome(),
            self.warned("rm exited 1 removing /swapfile", SW_READINGS + [CALL_SW_DF] + sw_unswap(self.swapfile)),
        )

    def test_a_fallocate_that_fails_is_warned(self):
        # Plants: S-RC-FALLOCATE, S-EXIT, S-STREAM.
        self.stub_file("fallocate-exit", "28\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "fallocate exited 28 making /swapfile", SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile)[:2]
            ),
        )

    def test_a_failed_fallocate_leaves_no_file(self):
        # Plant: S-PARTIAL. The stand-in leaves an empty file, as the real one creates it first.
        self.stub_file("fallocate-exit", "28\n")
        self.step()
        self.assertFalse(os.path.lexists(self.swapfile))

    def test_a_fallocate_stopped_at_its_limit_is_warned(self):
        # Plants: S-BOUND (no timeout, so the stand-in's 124 is never read), S-BOUND-LIMIT, S-EXIT.
        self.stub_file("timeout-exit-fallocate", "124\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "fallocate did not finish within 60 seconds and was stopped making /swapfile",
                SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile)[:2],
            ),
        )

    def test_a_fallocate_stopped_at_its_limit_leaves_no_file(self):
        # Plants: S-PARTIAL, S-BOUND.
        self.stub_file("timeout-exit-fallocate", "124\n")
        self.step()
        self.assertFalse(os.path.lexists(self.swapfile))

    def test_a_fallocate_killed_at_its_limit_is_warned_as_stopped(self):
        # Plants: S-STOPPED-REASON (only 124 read as the limit's), S-BOUND.
        self.stub_file("timeout-exit-fallocate", "137\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "fallocate did not finish within 60 seconds and was stopped making /swapfile",
                SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile)[:2],
            ),
        )

    def test_a_chmod_that_fails_is_warned(self):
        # Plants: S-RC-CHMOD, S-EXIT, S-STREAM. The stand-in fallocate makes no file, so chmod
        # finds none.
        self.stub_file("fallocate-makes-nothing")
        self.assertEqual(
            self.outcome(),
            self.warned("chmod exited 1 on /swapfile", SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile)[:2]),
        )

    def test_an_in_place_chmod_that_fails_is_warned(self):
        # Plant: S-CHMODFAIL (the in-place chmod's status test dropped). The file is listed at the
        # pin with mode 0644, so only the readings and the chmod run; the stand-in chmod fails.
        self.already_there()
        os.chmod(self.swapfile, 0o644)
        self.chmod_standin(4)
        self.assertEqual(
            self.outcome(), self.warned("chmod exited 4 on /swapfile", SW_READINGS + [("chmod", "0600", self.swapfile)])
        )

    def test_a_mkswap_that_fails_is_warned(self):
        # Plants: S-RC-MKSWAP, S-EXIT, S-STREAM.
        self.stub_file("mkswap-exit", "5\n")
        self.assertEqual(
            self.outcome(),
            self.warned("mkswap exited 5 on /swapfile", SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile)[:4]),
        )

    def test_a_failed_mkswap_leaves_no_file(self):
        # Plant: S-PARTIAL.
        self.stub_file("mkswap-exit", "5\n")
        self.step()
        self.assertFalse(os.path.lexists(self.swapfile))

    def test_a_mkswap_stopped_at_its_limit_is_warned(self):
        # Plants: S-BOUND-MKSWAP (no timeout, so the stand-in's 124 is never read), S-EXIT.
        self.stub_file("timeout-exit-mkswap", "124\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "mkswap did not finish within 60 seconds and was stopped on /swapfile",
                SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile)[:4],
            ),
        )

    def test_a_swapon_that_fails_is_warned(self):
        # Plants: S-RC-SWAPON, S-BOUND-SWAPON, S-EXIT, S-STREAM.
        self.stub_file("swapon-exit", "6\n")
        self.assertEqual(
            self.outcome(),
            self.warned("swapon exited 6 on /swapfile", SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile)),
        )

    def test_a_failed_swapon_leaves_no_file(self):
        # Plant: S-PARTIAL.
        self.stub_file("swapon-exit", "6\n")
        self.step()
        self.assertFalse(os.path.lexists(self.swapfile))

    def test_a_failed_swapon_installs_no_unit(self):
        # Plants: S-UNIT-EARLY. The unit is written, reloaded and enabled only once swapon succeeds.
        self.stub_file("swapon-exit", "6\n")
        self.step()
        self.assertEqual(
            (
                os.path.exists(self.unit),
                [c for c in self.calls() if c[:2] in (("systemctl", "daemon-reload"), ("systemctl", "enable"))],
            ),
            (False, []),
        )

    def test_a_unit_that_cannot_be_written_is_warned(self):
        # Plants: S-RC-UNIT, S-EXIT, S-STREAM. A file is where its folder belongs, so install exits 1.
        os.rmdir(self.systemd_dir)
        with open(self.systemd_dir, "w"):
            pass
        self.assertEqual(
            self.outcome(),
            self.warned(
                "/etc/systemd/system/swapfile.swap could not be written (install exited 1); swap is "
                "on until the next boot",
                SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile),
            ),
        )

    def test_a_unit_that_cannot_be_written_leaves_swap_on(self):
        # No plant: it states what the failure leaves (operator.md, "What each failure leaves").
        os.rmdir(self.systemd_dir)
        with open(self.systemd_dir, "w"):
            pass
        self.step()
        self.assertEqual(
            (os.stat(self.swapfile).st_size, self.proc_lines()),
            (SW_PIN, [self.swapfile + " file\t\t2097148\t\t0\t\t-1"]),
        )

    def test_a_daemon_reload_that_fails_is_warned(self):
        # Plants: S-RC-RELOAD, S-EXIT, S-STREAM.
        self.stub_file("daemon-reload-exit", "4\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "systemctl daemon-reload exited 4",
                SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile) + [CALL_SW_RELOAD],
            ),
        )

    def test_an_enable_that_fails_is_warned(self):
        # Plants: S-RC-ENABLE, S-EXIT, S-STREAM.
        self.stub_file("enable-exit", "5\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "systemctl enable swapfile.swap exited 5; swap is on until the next boot",
                SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile) + [CALL_SW_RELOAD, CALL_SW_ENABLE],
            ),
        )

    def test_a_sysctl_file_that_cannot_be_written_is_warned(self):
        # Plants: S-RC-CONF, S-EXIT, S-STREAM. Its folder is gone, so install exits 1.
        os.rmdir(self.sysctl_dir)
        self.assertEqual(
            self.outcome(),
            self.warned(
                "/etc/sysctl.d/60-agentspace-swap.conf could not be written (install exited 1)",
                SW_READINGS + [CALL_SW_DF] + sw_making(self.swapfile) + [CALL_SW_RELOAD, CALL_SW_ENABLE],
            ),
        )

    def test_a_sysctl_that_fails_is_warned(self):
        # Plants: S-RC-SYSCTL, S-EXIT, S-STREAM.
        self.stub_file("sysctl-exit", "7\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "sysctl exited 7 setting vm.swappiness to 10",
                SW_READINGS
                + [CALL_SW_DF]
                + sw_making(self.swapfile)
                + [CALL_SW_RELOAD, CALL_SW_ENABLE, CALL_SW_SYSCTL_W],
            ),
        )

    def test_a_swapon_that_lists_nothing_is_warned(self):
        # Plants: S-CHECK, S-EXIT, S-STREAM.
        self.stub_file("swapon-no-list")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "after the step, /swapfile is '2147483648 600 not listed' where '2147483648 600 listed' was expected",
                self.fresh_calls(check=False),
            ),
        )

    def test_a_file_gone_after_the_step_reads_missing(self):
        # Plants: S-CHECK, S-EXIT, S-STREAM.
        self.stub_file("swapon-removes-file")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "after the step, /swapfile is 'missing listed' where '2147483648 600 listed' was expected",
                self.fresh_calls(check=False),
            ),
        )

    def test_a_stat_that_fails_after_the_step_reads_missing(self):
        # Plant: S-AFTER-STAT (the after-check's `|| size=missing` fallback dropped). On a host
        # with no file, the only size read is the one after the step, and it fails while the file
        # is there and listed.
        self.stat_standin()
        self.stub_file("stat-exit", "3\n")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "after the step, /swapfile is 'missing listed' where '2147483648 600 listed' was expected",
                self.fresh_calls(check=False),
            ),
        )

    def test_a_proc_swaps_gone_after_the_step_is_warned(self):
        # Plants: S-CHECK, S-EXIT, S-STREAM.
        self.stub_file("swapon-removes-proc")
        self.assertEqual(self.outcome(), self.warned("/proc/swaps could not be read", self.fresh_calls(check=False)))

    def test_a_unit_not_enabled_after_the_step_is_warned(self):
        # Plants: S-CHECK, S-UNIT-ENABLE, S-EXIT, S-STREAM.
        self.stub_file("enable-no-effect")
        self.assertEqual(
            self.outcome(),
            self.warned(
                "after the step, swapfile.swap is 'disabled' where 'enabled' was expected", self.fresh_calls()[:-1]
            ),
        )

    def test_a_swappiness_not_10_after_the_step_is_warned(self):
        # Plants: S-CHECK, S-SYSCTL, S-EXIT, S-STREAM.
        self.stub_file("sysctl-no-effect")
        self.assertEqual(
            self.outcome(),
            self.warned("after the step, vm.swappiness is '60' where '10' was expected", self.fresh_calls()),
        )


class SwapSeam(SwapBase):
    """AGENTSPACE_INSTALL_ONLY=swap runs the step alone; AGENTSPACE_SWAP_ROOT names its folder."""

    def test_the_seam_runs_the_step_with_no_ca_check(self):
        # Plants: S-SEAM, S-NONE. The script's folder holds no agentspace_ca.pub, so a run that
        # went on to the CA check would exit 1 with its message.
        self.assertFalse(os.path.exists(os.path.join(self.system, "agentspace_ca.pub")))
        code, out, err = self.run_step()
        self.assertEqual((code, out.splitlines(), err), (0, [sw_installed("made")], ""))


SW_MARKER_NAME = "/var/lib/agentspace/bootstrapped"
SW_NOT_BOOTSTRAPPED = (
    "the toolchain bootstrap has not finished on this host (no %s), so nothing was made" % SW_MARKER_NAME
)


class SwapBeforeBootstrap(SwapBase):
    """D132, pins P3 and P4: with no /var/lib/agentspace/bootstrapped, the step makes and replaces
    nothing, and warns once; what needs no making (the readings, the refusals, "already there" and
    "settings applied") is as it was. Written from the pins, never from the script's code."""

    def test_no_marker_starts_only_the_readings(self):
        # (plant ds04-wait-removed) The gate is the making's first act, so no df is read.
        self.no_marker()
        self.step()
        self.assertEqual(self.calls(), SW_READINGS)

    def test_no_marker_warns_once_on_stderr(self):
        # (plants ds04-wait-removed, ds07-wait-stdout)
        self.no_marker()
        out, err = self.step()
        self.assertEqual((out.splitlines(), err.splitlines()), ([], [sw_warning(SW_NOT_BOOTSTRAPPED)]))

    def test_no_marker_writes_nothing(self):
        # (plant ds04-wait-removed)
        self.no_marker()
        self.age_files()
        before = self.snapshot()
        self.step()
        self.assertEqual(self.snapshot(), before)

    def test_no_marker_leaves_an_unlisted_root_file(self):
        # (plants ds04-wait-removed, ds06-wait-after-rm) A root-owned file not on as swap would be
        # removed before df on a host whose bootstrap has finished; here it MUST be left whole.
        self.stat_standin()
        self.put_swapfile(size=GIB, listed=False, stale=True)
        self.no_marker()
        before = self.file_state()
        self.step()
        self.assertEqual(self.file_state(), before)

    def test_no_marker_replaces_no_listed_file_of_another_size(self):
        # (plant ds04-wait-removed) No swapoff, no rm, and the 1 GiB file stays listed.
        self.put_swapfile(size=GIB)
        self.no_marker()
        before = self.file_state()
        self.step()
        self.assertEqual(
            (self.calls(), self.file_state(), self.proc_lines()),
            (SW_READINGS, before, [self.swapfile + " file\t\t2097148\t\t0\t\t-1"]),
        )

    def file_state(self):
        """The swap file's inode, size and first 6 bytes, or None when there is no file: a case
        that compares it never throws on a file a plant removed."""
        try:
            st = os.lstat(self.swapfile)
            with open(self.swapfile, "rb") as fh:
                head = fh.read(6)
        except FileNotFoundError:
            return None
        return (st.st_ino, st.st_size, head)

    def test_no_marker_with_swap_as_pinned_says_already_there(self):
        # (plant ds05-wait-always)
        self.already_there()
        self.no_marker()
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([sw_installed("already there")], ""))

    def test_no_marker_puts_a_listed_files_settings_right(self):
        # (plant ds05-wait-always) A 0644 file at the pin is chmodded in place, as with the marker.
        self.already_there()
        os.chmod(self.swapfile, 0o644)
        self.no_marker()
        out, err = self.step()
        self.assertEqual(
            (out.splitlines(), err, stat.S_IMODE(os.stat(self.swapfile).st_mode)),
            ([sw_installed("settings applied")], "", 0o600),
        )

    def test_a_folder_at_the_marker_is_not_the_marker(self):
        # (plants ds04-wait-removed, ds07-wait-stdout, ds08-marker-e) The marker is a regular
        # file; a folder of its name is not one.
        self.no_marker()
        os.mkdir(self.marker)
        out, err = self.step()
        self.assertEqual((out, err.splitlines(), self.calls()), ("", [sw_warning(SW_NOT_BOOTSTRAPPED)], SW_READINGS))

    def test_the_marker_lets_the_next_run_make_it(self):
        # (plants ds04-wait-removed, ds07-wait-stdout) The run before the bootstrap warns; the one
        # after it makes the file, as the set-up's step `swap` does (D132).
        self.no_marker()
        first_out, first_err = self.step()
        self.put_marker()
        self.forget_calls()
        out, err = self.step()
        self.assertEqual(
            (first_out, first_err.splitlines(), out.splitlines(), err, self.calls()),
            ("", [sw_warning(SW_NOT_BOOTSTRAPPED)], [sw_installed("made")], "", self.fresh_calls()),
        )


def swap_bytes_in(text):
    """install.sh's swap_bytes, which MUST be assigned exactly once."""
    found = re.findall(r"^swap_bytes=(.*)$", text, re.M)
    if len(found) != 1:
        raise AssertionError("swap_bytes MUST be assigned exactly once, not %d times" % len(found))
    return found[0]


def operator_swap_bytes():
    with open(OPERATOR_MD, encoding="utf-8") as fh:
        found = re.findall(r"`swap_bytes=([^`]*)`", fh.read())
    if not found or len(set(found)) != 1:
        raise AssertionError("operator.md MUST name swap_bytes, always the same")
    return found[0]


def swap_size_problem(value, page_value):
    """None when value is a decimal integer equal to the page's and inside D127's 2 to 4 GiB; else
    why not."""
    if not re.match(r"^[0-9]+$", value):
        return "The size %r is not a decimal integer" % value
    if value != page_value:
        return "The size %s differs from operator.md's %s" % (value, page_value)
    if not 2 * GIB <= int(value) <= 4 * GIB:
        return "The size %s is outside D127's 2 to 4 GiB" % value
    return None


def operator_block(marker):
    """The fenced block that follows `marker` in operator.md, its list indentation removed."""
    with open(OPERATOR_MD, encoding="utf-8") as fh:
        text = fh.read()
    at = text.index(marker)
    fence = text.index("```", at)
    indent = text[text.rfind("\n", 0, fence) + 1 : fence]
    start = text.index("\n", fence) + 1
    end = text.index("\n" + indent + "```", start)
    lines = text[start:end].split("\n")
    return "\n".join(ln[len(indent) :] if ln.startswith(indent) else ln.strip() for ln in lines) + "\n"


SWAP_PROGRAMS = (
    "df",
    "fallocate",
    "mkswap",
    "swapon",
    "swapoff",
    "timeout",
    "systemctl",
    "sysctl",
    "stat",
    "chmod",
    "rm",
    "cmp",
    "install",
)


def swap_step_region(text):
    """The swap step's text: its paths, helpers and install_swap, to the swap_step wrapper."""
    return text[text.index("swap_root=${AGENTSPACE_SWAP_ROOT:-}") : text.index("swap_step() {")]


def absolute_program_uses(code):
    """Each command line of `code` that starts a swap program by an absolute path. Continued lines
    are joined first and comment lines dropped; a path ends at a blank or shell punctuation, so
    /etc/sysctl.d/x and /etc/systemd/system/swapfile.swap are not /sysctl or /system."""
    found = []
    pattern = re.compile(r"(?:^|[\s;&|(`$!\"'=])/(?:[\w.+-]+/)*(?:%s)(?=[\s;&|)`\"']|$)" % "|".join(SWAP_PROGRAMS))
    for line in code.replace("\\\n", " ").split("\n"):
        if line.lstrip().startswith("#"):
            continue
        if pattern.search(line):
            found.append(line.strip())
    return found


# The swap step's call on the host's path, which --no-swap leaves out (#0647).
SW_HOST_CALL = 'if [ "$run_mode" != no-swap ]; then swap_step; fi'


class SwapScript(unittest.TestCase):
    """install.sh's swap text and the two files it ships, against operator.md and the pins."""

    def test_the_size_is_operator_mds_and_inside_d127(self):
        # Plants: S-SIZE, S-SIZE-4G (1 or 4 GiB in the constant).
        self.assertIsNone(swap_size_problem(swap_bytes_in(script_text()), operator_swap_bytes()))

    def test_the_size_is_2_gib_exactly(self):
        # Plants: S-SIZE, S-SIZE-4G (written from pin 1, apart from operator.md).
        self.assertEqual(swap_bytes_in(script_text()), str(SW_PIN))

    def test_the_size_check_refuses_planted_values(self):
        # Proof of the checker: each planted value, a shape or a bound or an equality broken, is
        # refused, and the real one passes first.
        page = operator_swap_bytes()
        self.assertIsNone(swap_size_problem(str(SW_PIN), str(SW_PIN)))
        for value in ("1073741824", "4294967297", "2147483648 ", "$((2 * 1024 * 1024 * 1024))", "0x80000000", ""):
            self.assertIsNotNone(swap_size_problem(value, value), value)
        self.assertIsNotNone(swap_size_problem(str(4 * GIB), page))
        self.assertIsNotNone(swap_size_problem(page, str(4 * GIB)))

    def test_the_size_scan_finds_a_second_assignment(self):
        # Proof of the extractor: two assignments, and none, are refused.
        for planted in ("swap_bytes=1\nswap_bytes=2\n", "echo none\n"):
            with self.assertRaises(AssertionError):
                swap_bytes_in(planted)

    def test_the_unit_is_operator_mds_block(self):
        # Plants: S-UNIT-FILE. Written from pin 5, and from operator.md's block.
        with open(SW_STAGED_UNIT, "rb") as fh:
            data = fh.read()
        block = operator_block("**`box/system/swapfile.swap` holds exactly these bytes**")
        self.assertEqual((data, block.encode("utf-8")), (SW_UNIT_BYTES, SW_UNIT_BYTES))

    def test_the_conf_is_operator_mds_block(self):
        # Plants: S-CONF-FILE. Written from pin 4, and from operator.md's block.
        with open(SW_STAGED_CONF, "rb") as fh:
            data = fh.read()
        block = operator_block("**`box/system/60-agentspace-swap.conf` holds exactly these bytes**")
        self.assertEqual((data, block.encode("utf-8")), (SW_CONF_BYTES, SW_CONF_BYTES))

    def test_the_block_reader_finds_a_planted_block_and_keeps_its_blank_line(self):
        # Proof of the reader: the unit's block has a blank line, which MUST come through empty.
        block = operator_block("**`box/system/swapfile.swap` holds exactly these bytes**")
        self.assertEqual(block.split("\n")[3], "")
        self.assertTrue(block.endswith("WantedBy=swap.target\n"))

    def test_every_swap_program_is_named_bare(self):
        # Plant: S-BARE (df named by an absolute path). A stand-in first on PATH can stand for a
        # program only when the step names it bare.
        region = swap_step_region(script_text())
        self.assertEqual(absolute_program_uses(region), [])

    def test_the_absolute_check_finds_planted_lines(self):
        # Proof of the checker: each planted line, a swap program by an absolute path, is found.
        planted = [
            "  df_out=$(/usr/bin/df -B1 --output=used,avail / </dev/null 2>/dev/null) || rc=$?\n",
            '  /usr/sbin/swapon "$swap_file" </dev/null >/dev/null 2>&1 || rc=$?\n',
            '  timeout -k 10 60 /usr/bin/fallocate -l "$swap_bytes" "$swap_file"\n',
            "  if ! /usr/bin/systemctl is-enabled --quiet x; then :; fi\n",
            "  size=$(/usr/bin/stat -c '%s %a' -- \"$f\")\n",
            '  /bin/rm -f -- "$swap_file"\n',
            '  x="$(/usr/sbin/sysctl -n vm.swappiness)"\n',
            "  /usr/bin/install -m 0644 a b\n",
        ]
        self.assertEqual([len(absolute_program_uses(p)) for p in planted], [1] * len(planted))

    def test_the_absolute_check_passes_lines_without_one(self):
        # Proof of the checker: the step's own paths, strings and comments are not a program by an
        # absolute path.
        clean = [
            "  df_out=$(df -B1 --output=used,avail / </dev/null 2>/dev/null) || rc=$?\n",
            "swap_conf_file_name=/etc/sysctl.d/60-agentspace-swap.conf\n",
            "swap_unit_file_name=/etc/systemd/system/swapfile.swap\n",
            "swap_proc=$swap_root/proc/swaps\n",
            '  rm -f -- "$swap_file" </dev/null >/dev/null 2>&1 || rc=$?\n',
            "# /usr/bin/df is not named here, never\n",
            '  swap_warn "stat exited $rc reading $swap_file_name"\n',
        ]
        self.assertEqual([absolute_program_uses(c) for c in clean], [[]] * len(clean))

    def test_the_step_never_fails_the_install(self):
        # Plant: S-EXIT. The host's path and the seam share this one call (P4).
        body = re.search(r"^swap_step\(\) \{(.*?)\}$", script_text(), re.S | re.M)
        self.assertEqual(body.group(1).strip().rstrip(";").strip() if body else None, "install_swap || true")

    def test_the_step_runs_after_cloudwatch_and_before_the_patch_run(self):
        # Plant: S-PLACE.
        lines = script_text().split("\n")
        cloudwatch = [i for i, ln in enumerate(lines) if ln == "cloudwatch_step"]
        swap = [i for i, ln in enumerate(lines) if ln == SW_HOST_CALL]
        self.assertEqual((len(cloudwatch), len(swap)), (1, 1), "One call of each step on the host's path, unindented")
        patch = lines.index("if [ -e /run/agentspace/patched ]; then")
        self.assertTrue(
            cloudwatch[0] < swap[0] < patch,
            "The swap step MUST come after the CloudWatch agent's and before the patch run",
        )

    def test_the_step_is_called_once_under_the_seam_too(self):
        # Plant: S-SEAM-CALL (the seam running install_swap itself, so a warning exits 1). The seam and
        # --swap-only each have a line of their own; the host's path has SW_HOST_CALL.
        lines = [ln.strip() for ln in script_text().split("\n")]
        self.assertEqual((lines.count("swap_step"), lines.count(SW_HOST_CALL)), (2, 1))

    def test_the_header_names_the_swap_seam_as_box_tests_alone(self):
        # Plant: S-D63-HEADER.
        header = script_text().split("\nset -euo pipefail\n")[0]
        flat = " ".join(header.replace("#", " ").split())
        self.assertEqual(
            [
                w in flat
                for w in (
                    "AGENTSPACE_SWAP_ROOT and AGENTSPACE_INSTALL_ONLY are for box/tests alone (D63)",
                    "AGENTSPACE_INSTALL_ONLY=swap",
                )
            ],
            [True, True],
        )


# The warnings file (D138 S1, "Ruled a third time for #0350"; pins P1 to P3 of E1.2-T03-S01): each
# install.sh: warning: line is also appended to a file on the host, emptied as the run's first act,
# which box/setup.sh sends to the laptop. Written from the ruling and the pins, never from
# the script's code. Each case's tag names the plants of docs/conformance.md that MUST fail it.


def warnings_snippet():
    """install.sh's own warnings-file lines, from its assignment to the end of warn(), run alone
    to show warn()'s order and bytes with more than one warning in one run."""
    text = script_text()
    start = text.index("install_warnings=${AGENTSPACE_INSTALL_WARNINGS")
    end = text.index("\n}\n", text.index("warn() {", start)) + 3
    return text[start:end]


class InstallWarnings(SwapBase):
    """install.sh's warnings file, through AGENTSPACE_INSTALL_WARNINGS."""

    def read_warnings(self):
        with open(self.warnings, "rb") as fh:
            return fh.read()

    def test_a_warning_is_appended_byte_for_byte_as_printed(self):
        # (plant is-not-appended)
        self.no_marker()
        code, out, err = self.run_step()
        self.assertEqual((code, out, err), (0, "", sw_warning(SW_NOT_BOOTSTRAPPED) + "\n"))
        self.assertEqual(self.read_warnings(), err.encode())

    def test_two_warnings_are_appended_in_order_byte_for_byte(self):
        # (plant is-not-appended) warn() alone, from the script's own text, given two lines.
        first = "install.sh: warning: one  with  two spaces, a \\ and a %s"
        second = "install.sh: warning: two"
        script = (
            "set -euo pipefail\nrun_mode=with-swap\n"
            + warnings_snippet()
            + "\nwarn %s\nwarn %s\n" % (shlex.quote(first), shlex.quote(second))
        )
        r = subprocess.run(
            ["bash", "-c", script],
            env={"PATH": "/usr/local/bin:/usr/bin:/bin", "LC_ALL": "C", "AGENTSPACE_INSTALL_WARNINGS": self.warnings},
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        want = (first + "\n" + second + "\n").encode()
        self.assertEqual((r.returncode, r.stdout, r.stderr), (0, b"", want))
        self.assertEqual(self.read_warnings(), want)

    def test_a_pre_filled_file_is_emptied_by_a_run_with_no_warning(self):
        # (plant is-not-emptied)
        with open(self.warnings, "wb") as fh:
            fh.write(b"install.sh: warning: an earlier run's\n")
        code, _out, err = self.run_step()
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(self.read_warnings(), b"")

    def test_the_file_is_made_mode_0644_with_its_folder(self):
        # (plant is-not-emptied) A folder that does not exist yet, as /var/lib/agentspace on a host
        # whose bootstrap has not run.
        self.warnings = os.path.join(os.path.dirname(self.warnings), "var", "lib", "install-warnings")
        self.assertFalse(os.path.exists(os.path.dirname(self.warnings)))
        code, _, err = self.run_step()
        self.assertEqual((code, err), (0, ""))
        self.assertTrue(os.path.isdir(os.path.dirname(self.warnings)), "Its folder is made")
        self.assertEqual((self.read_warnings(), stat.S_IMODE(os.stat(self.warnings).st_mode)), (b"", 0o644))

    def test_an_environment_run_empties_it_too(self):
        # (plant is-not-emptied) Whatever AGENTSPACE_INSTALL_ONLY says: environment here, its file
        # in this case's tree; swap above, and cloudwatch in InstallWarningsCloudWatch.
        with open(self.warnings, "wb") as fh:
            fh.write(b"install.sh: warning: an earlier run's\n")
        env = {
            "PATH": "/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_ONLY": "environment",
            "AGENTSPACE_ENVIRONMENT_FILE": os.path.join(self.tmp, "environment"),
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
        }
        r = subprocess.run(
            ["bash", self.script],
            env=env,
            cwd=self.cwd,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        self.assertEqual((r.returncode, r.stderr), (0, b""))
        self.assertEqual(self.read_warnings(), b"")

    def test_a_file_that_cannot_be_written_changes_neither_the_exit_nor_stderr(self):
        # (plant is-write-fatal) The seam names a path under a regular file, so neither the
        # emptying nor the append can make it; the run is as it would be with a writable file.
        self.no_marker()
        code, out, err = self.run_step()
        blocker = os.path.join(os.path.dirname(self.warnings), "a-file")
        with open(blocker, "w") as fh:
            fh.write("not a folder\n")
        self.warnings = os.path.join(blocker, "install-warnings")
        self.assertEqual(self.run_step(), (code, out, err))
        self.assertEqual((code, err), (0, sw_warning(SW_NOT_BOOTSTRAPPED) + "\n"))
        self.assertFalse(os.path.exists(self.warnings))


class SwapArguments(SwapBase):
    """--no-swap, --swap-only and --codex-only, with which box/setup.sh runs the script around the bootstrap
    (E1.19-T01-S02, #0647; D244 B3), and any other argument."""

    EARLIER = b"install.sh: warning: an earlier step's\n"
    extra = {}

    def run_with(self, *args, only=None):
        env = {
            "PATH": self.stubs + ":/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_SWAP_ROOT": self.sroot,
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
            **self.extra,
        }
        if only is not None:
            env["AGENTSPACE_INSTALL_ONLY"] = only
        r = subprocess.run(
            ["bash", self.script, *args],
            env=env,
            cwd=self.cwd,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        return r.returncode, r.stdout.decode(), r.stderr.decode()

    def warned(self):  # pyright: ignore[reportIncompatibleMethodOverride]  # What its base asks for is not used here
        with open(self.warnings, "rb") as fh:
            return fh.read()

    def test_swap_only_makes_the_file_and_leaves_the_warnings_there(self):
        # (plant in01-swap-only-empties)
        with open(self.warnings, "wb") as fh:
            fh.write(self.EARLIER)
        self.assertEqual(self.run_with("--swap-only"), (0, sw_installed("made") + "\n", ""))
        self.assertEqual(self.warned(), self.EARLIER)

    def test_swap_only_adds_its_warning_and_exits_0(self):
        with open(self.warnings, "wb") as fh:
            fh.write(self.EARLIER)
        self.no_marker()
        line = sw_warning(SW_NOT_BOOTSTRAPPED) + "\n"
        self.assertEqual(self.run_with("--swap-only"), (0, "", line))
        self.assertEqual(self.warned(), self.EARLIER + line.encode())

    def test_codex_only_is_that_step_alone_and_adds_to_the_warnings(self):
        # (plant in04-codex-only-empties) A stand-in for the step's program: what it says goes with its status.
        beside = os.path.join(os.path.dirname(self.script), "agentspace-codex-settings")
        root = os.path.join(self.tmp, "codex")
        for code, said, out, err in (
            (0, "already there", "Installed: Codex's settings in /etc/codex/config.toml (already there)\n", ""),
            (
                1,
                "refused",
                "",
                (
                    "install.sh: warning: Codex's settings are not as pinned: refused; the host is "
                    "usable, and the next sync tries again\n"
                ),
            ),
        ):
            with self.subTest(code):
                with open(beside, "w") as fh:
                    fh.write("#!/bin/sh\n[ \"$1\" = install ] || exit 9\necho '%s'\nexit %d\n" % (said, code))
                with open(self.warnings, "wb") as fh:
                    fh.write(self.EARLIER)
                before = self.snapshot()
                with mock.patch.dict(self.extra, {"AGENTSPACE_CODEX_ROOT": root}):
                    self.assertEqual(self.run_with("--codex-only"), (0, out, err))
                self.assertEqual(self.warned(), self.EARLIER + err.encode())
                self.assertEqual(self.snapshot(), before, "No swap file's step ran")

    def test_any_other_argument_is_a_usage_error_before_anything_is_done(self):
        # (plant in02-arguments-ignored) The seam is set too, so a script that went on would show it.
        with open(self.warnings, "wb") as fh:
            fh.write(self.EARLIER)
        before = self.snapshot()
        for args in (
            ["x"],
            [""],
            ["--swap"],
            ["--no-swap=1"],
            ["--help"],
            ["--no-swap", "--swap-only"],
            ["--swap-only", "--swap-only"],
            ["--no-swap", ""],
            ["", "--no-swap"],
            ["--codex"],
            ["--codex-only", "--swap-only"],
        ):
            for only in (None, "swap"):
                with self.subTest(args=args, only=only):
                    self.assertEqual(
                        self.run_with(*args, only=only),
                        (
                            2,
                            "",
                            (
                                "install.sh: Usage: install.sh, install.sh --no-swap, install.sh --swap-only "
                                "or install.sh --codex-only\n"
                            ),
                        ),
                    )
        self.assertEqual(self.warned(), self.EARLIER)
        self.assertEqual(self.snapshot(), before)

    def test_no_swap_is_a_run_from_its_start(self):
        # It empties the warnings file and then stops at the CA check, since the folder has no key.
        with open(self.warnings, "wb") as fh:
            fh.write(self.EARLIER)
        self.assertFalse(os.path.exists(os.path.join(self.system, "agentspace_ca.pub")))
        self.assertEqual(self.run_with("--no-swap"), (1, "", CA_MISSING + "\n"))
        self.assertEqual(self.warned(), b"")

    def test_the_hosts_path_differs_by_the_swap_step_alone(self):
        # (plant in03-no-swap-ignored) The script's own text from the CA check to its end, run with each
        # step, install and systemctl as a function that says its name.
        path = script_text().split("\nca_check_step\n")
        self.assertEqual(len(path), 2)
        steps = [
            "alive_step",
            "gh_step",
            "forwards_step",
            "codex_step",
            "disk_step",
            "journal_step",
            "install_environment",
            "install_sshd",
            "cloudwatch_step",
            "swap_step",
            "look_now",
        ]
        says = "".join("%s() { echo %s; }\n" % (name, name) for name in steps)
        says += "install() { :; }\nput_file() { :; }\nsystemctl() { case $1 in is-*) echo a-state ;; esac; }\n"
        said = {}
        for mode in ("with-swap", "no-swap"):
            r = subprocess.run(
                ["bash", "-c", "set -euo pipefail\nrun_mode=%s\n%s%s" % (mode, says, path[1])],
                env={"PATH": self.stubs + ":/usr/bin:/bin", "LC_ALL": "C"},
                cwd=self.cwd,
                stdin=subprocess.DEVNULL,
                capture_output=True,
                timeout=60,
            )
            self.assertEqual((r.returncode, r.stderr), (0, b""), mode)
            said[mode] = r.stdout.decode().splitlines()
        self.assertEqual([ln for ln in said["with-swap"] if ln in steps], steps)
        self.assertEqual(said["with-swap"][-1], "look_now", "The steps before it give the services their second")
        self.assertEqual(said["no-swap"], [ln for ln in said["with-swap"] if ln != "swap_step"])


class LooksAtTheEnd(unittest.TestCase):
    """A service that a step started is looked at once a second has gone since the last start, and no sooner (#0672)."""

    def looks(self, *times):
        """The script's own functions, with an uptime that gives the times in turn, a start at each but the last."""
        text = script_text()
        own = text[text.index("\nlooks=()\n") : text.index("\n}\n", text.index("\nlook_now() {")) + 3]
        steps = "".join(
            "look_later look_%d\nlook_%d() { echo look_%d; return 1; }\n" % (i, i, i) for i in range(len(times) - 1)
        )
        given = (
            'times=(%s)\nturn=$(mktemp)\nuptime_hundredths() { local n; n=$(wc -l <"$turn"); echo >>"$turn"; '
            'echo "${times[$n]}"; }\nsleep() { echo "sleep $1"; }\n' % " ".join(map(str, times))
        )
        r = subprocess.run(
            ["bash", "-c", "set -euo pipefail\n" + own + given + steps + 'look_now\nrm -f "$turn"\n'],
            env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"},
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        self.assertEqual((r.returncode, r.stderr), (0, b""))
        return r.stdout.decode().splitlines()

    def test_the_wait_is_what_is_left_of_one_second_since_the_last_start(self):
        for now, wait in ((500, ["sleep 1.00"]), (537, ["sleep 0.63"]), (599, ["sleep 0.01"]), (600, []), (9000, [])):
            with self.subTest(now):
                self.assertEqual(self.looks(200, 500, now), [*wait, "look_0", "look_1"])

    def test_nothing_started_waits_for_nothing(self):
        self.assertEqual(self.looks(500), [])

    def test_the_uptime_is_the_hosts_in_hundredths(self):
        text = script_text()
        own = text[text.index("\nuptime_hundredths() {") : text.index("\nlook_later() {")]
        before = time.clock_gettime(time.CLOCK_BOOTTIME)
        said = subprocess.run(["bash", "-c", own + "\nuptime_hundredths"], stdout=subprocess.PIPE, check=True).stdout
        self.assertTrue(before - 0.02 <= int(said) / 100 <= time.clock_gettime(time.CLOCK_BOOTTIME) + 0.02, said)


class InstallWarningsCloudWatch(CloudWatchBase):
    """The CloudWatch agent step's warning goes to the warnings file too, and its one-step run
    empties the file first, as every run does."""

    def read_warnings(self):
        with open(self.warnings, "rb") as fh:
            return fh.read()

    def test_a_cloudwatch_warning_is_appended_byte_for_byte_as_printed(self):
        # (plant is-not-appended)
        self.stub_file("curl-exit", "22\n")
        out, err = self.step()
        self.assertEqual((out, len(err.splitlines())), ("", 1))
        self.assertTrue(err.startswith("install.sh: warning: "), err)
        self.assertEqual(self.read_warnings(), err.encode())

    def test_a_cloudwatch_run_with_no_warning_empties_it(self):
        # (plant is-not-emptied)
        with open(self.warnings, "wb") as fh:
            fh.write(b"install.sh: warning: an earlier run's\n")
        self.set_already_there()
        _, err = self.step()
        self.assertEqual(err, "")
        self.assertEqual(self.read_warnings(), b"")


# The bootstrap's marker (D132, pin P3), written from the pin, never from box/bootstrap.sh's text.
BOOTSTRAP_SH = os.path.join(REPO, "box", "bootstrap.sh")
MARKER_COMMAND = "sudo install -D -m 0644 /dev/null " + SW_MARKER_NAME


def bootstrap_text():
    with open(BOOTSTRAP_SH, encoding="utf-8") as fh:
        return fh.read()


def shell_commands(text):
    """Each line of `text` that is neither blank nor a comment, stripped, in order."""
    return [ln.strip() for ln in text.split("\n") if ln.strip() and not ln.strip().startswith("#")]


def marker_last_problem(text):
    """None when the bootstrap's last command is the marker's, exactly as pinned; else why not."""
    found = shell_commands(text)
    if not found:
        return "The bootstrap has no command"
    if found[-1] != MARKER_COMMAND:
        return "The bootstrap's last command is %r, not the marker's" % found[-1]
    return None


def marker_written_problem(text):
    """None when the bootstrap holds the marker's command once, exactly as pinned; else why not."""
    n = shell_commands(text).count(MARKER_COMMAND)
    if n != 1:
        return "The bootstrap holds the marker's command %d times, not once" % n
    return None


def marker_path_problem(bootstrap, install):
    """None when install.sh's swap_marker_name, assigned once, is the path the bootstrap's last
    command writes and the pinned path; else why not."""
    names = re.findall(r"^swap_marker_name=(.*)$", install, re.M)
    if len(names) != 1:
        return "install.sh assigns swap_marker_name %d times, not once" % len(names)
    found = shell_commands(bootstrap)
    written = found[-1].split()[-1] if found else ""
    if names[0] != written:
        return "install.sh reads %s and the bootstrap writes %s" % (names[0], written)
    if names[0] != SW_MARKER_NAME:
        return "The marker is %s, not %s" % (names[0], SW_MARKER_NAME)
    return None


# Planted bootstraps, each a fault a check below MUST refuse.
PLANTED_EARLY = (
    "set -euo pipefail\n" + MARKER_COMMAND + '\necho "== Rust"\nrustup default stable\n# The end.\n\ndf -h /\n'
)
PLANTED_NO_SUDO = "set -euo pipefail\ndf -h /\ninstall -D -m 0644 /dev/null " + SW_MARKER_NAME + "\n"
PLANTED_OTHER_PATH = "set -euo pipefail\ndf -h /\nsudo install -D -m 0644 /dev/null /var/lib/agentspace/done\n"


class BootstrapMarker(unittest.TestCase):
    """box/bootstrap.sh's last act writes the marker install.sh's swap step reads (D132, pin P3).
    Each check is proven first on a planted text that it MUST refuse, with its reason."""

    def test_the_marker_is_the_bootstraps_last_command(self):
        # (plants ds09-marker-early, ds10-marker-path, ds11-marker-nosudo)
        self.assertEqual(
            (marker_last_problem(PLANTED_EARLY), marker_last_problem(bootstrap_text())),
            ("The bootstrap's last command is 'df -h /', not the marker's", None),
        )

    def test_the_marker_is_written_exactly_as_pinned(self):
        # (plants ds10-marker-path, ds11-marker-nosudo)
        self.assertEqual(
            (marker_written_problem(PLANTED_NO_SUDO), marker_written_problem(bootstrap_text())),
            ("The bootstrap holds the marker's command 0 times, not once", None),
        )

    def test_install_sh_reads_the_path_the_bootstrap_writes(self):
        # (plants ds09-marker-early, ds10-marker-path) The path is the last command's last word, so
        # a marker that is not last names no path here.
        self.assertEqual(
            (
                marker_path_problem(PLANTED_OTHER_PATH, script_text()),
                marker_path_problem(bootstrap_text(), script_text()),
            ),
            ("install.sh reads %s and the bootstrap writes /var/lib/agentspace/done" % SW_MARKER_NAME, None),
        )


# The proof-of-life step (E1.05-T01-S02, #0431; D153 F11, F12; D156 T9, T11). Every expectation below is
# written from the story's contract (operator.md, "What sync installs", "The proof of life"), never from
# the script's code. The step is driven as a subprocess under AGENTSPACE_INSTALL_ONLY=alive, which runs
# it alone and exits 0 whatever it did, and AGENTSPACE_ALIVE_ROOT, a folder put before its four paths.
# Its one program, systemctl, is a stand-in first on PATH that records each call to `calls`, its
# arguments joined by a tab, and keeps whether the unit is enabled in a file. install, cmp, stat, chmod
# and grep are the real ones on the throwaway tree. The cases run under umask 077, so a mode the step
# does not set explicitly shows. They skip as root: a step that left the seam would reach the real /etc.

AL_UNIT = "agentspace-alive.service"
AL_LINE_FRESH = (
    "Installed: proof of life, agentspace-touch and the proof file (mode 0666), stamped at "
    "boot (enabled) and by every SSH connection (installed)"
)
AL_LINE_THERE = (
    "Installed: proof of life, agentspace-touch and the proof file (mode 0666), stamped at "
    "boot (enabled) and by every SSH connection (already there)"
)
AL_LINE_REPLACED = (
    "Installed: proof of life, agentspace-touch and the proof file (mode 0666), stamped at "
    "boot (enabled) and by every SSH connection (replaced)"
)
AL_LINE_FOREIGN = (
    "Installed: proof of life, agentspace-touch and the proof file (mode 0666), stamped at "
    "boot (enabled) but not by SSH connections (another sshrc is there)"
)
AL_WARN_FOREIGN = (
    "install.sh: warning: proof of life is not as pinned: /etc/ssh/sshrc is not agentspace's, "
    "so it was left as it is and SSH connections do not stamp the proof file; the boot stamp "
    "and agentspace-touch still do; the host is usable, and the next sync tries again"
)
AL_SYSTEM = os.path.join(REPO, "box", "system")

AL_SYSTEMCTL = r"""#!/bin/bash
d="$(cd "$(dirname "$0")" && pwd)"
record() { { printf '%s' "$1"; shift; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/calls"; }
record "$@"
case "$1" in
  daemon-reload)
    [ -e "$d/daemon-reload-fails" ] && exit 1
    exit 0 ;;
  enable)
    [ -e "$d/enable-fails" ] && exit 1
    : > "$d/enabled"
    exit 0 ;;
  is-enabled)
    quiet=0
    for a in "$@"; do case "$a" in --quiet | -q) quiet=1 ;; esac; done
    if [ -e "$d/enabled" ]; then
      [ "$quiet" = 1 ] || echo enabled
      exit 0
    fi
    [ "$quiet" = 1 ] || echo disabled
    exit 1 ;;
esac
exit 0
"""


class AliveBase(unittest.TestCase):
    """A throwaway tree: the script and the four files it stages, the stand-in, the alive root, a working
    directory, a home and a temp folder."""

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest("MUST NOT run as root: a step that left the seam would reach the real /etc")
        self.root = tempfile.mkdtemp(prefix="install-alive-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.warnings = throwaway_warnings(self)
        self.system = os.path.join(self.root, "system")
        self.stubs = os.path.join(self.root, "stubs")
        self.aroot = os.path.join(self.root, "aroot")
        self.cwd = os.path.join(self.root, "cwd")
        self.home = os.path.join(self.root, "home")
        self.tmp = os.path.join(self.root, "tmp")
        for d in (self.system, self.stubs, self.aroot, self.cwd, self.home, self.tmp):
            os.mkdir(d)
        self.addCleanup(os.chmod, self.aroot, 0o755)
        self.script = os.path.join(self.system, "install.sh")
        shutil.copyfile(SCRIPT, self.script)
        for name in ("agentspace-touch", "agentspace-alive.service", "sshrc"):
            shutil.copyfile(os.path.join(AL_SYSTEM, name), os.path.join(self.system, name))
        with open(os.path.join(self.stubs, "systemctl"), "w") as fh:
            fh.write(AL_SYSTEMCTL)
        os.chmod(os.path.join(self.stubs, "systemctl"), 0o755)
        self.bin = os.path.join(self.aroot, "usr", "local", "bin", "agentspace-touch")
        self.dir = os.path.join(self.aroot, "var", "lib", "agentspace")
        self.alive = os.path.join(self.dir, "alive")
        self.unit = os.path.join(self.aroot, "etc", "systemd", "system", AL_UNIT)
        self.sshrc = os.path.join(self.aroot, "etc", "ssh", "sshrc")

    def staged(self, name):
        with open(os.path.join(AL_SYSTEM, name), "rb") as fh:
            return fh.read()

    def read_bytes(self, path):
        with open(path, "rb") as fh:
            return fh.read()

    def mode(self, path):
        return stat.S_IMODE(os.stat(path).st_mode)

    def put(self, path, data, mode=0o644):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as fh:
            fh.write(data)
        os.chmod(path, mode)

    def run_step(self, only="alive"):
        env = {
            "PATH": self.stubs + ":/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_ONLY": only,
            "AGENTSPACE_ALIVE_ROOT": self.aroot,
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
        """Runs the step under the seam, which MUST exit 0 whatever the step did (P4)."""
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The seam's run MUST exit 0 whatever the step did")
        return out, err

    def calls(self):
        p = os.path.join(self.stubs, "calls")
        if not os.path.exists(p):
            return []
        with open(p) as fh:
            return [tuple(ln.rstrip("\n").split("\t")) for ln in fh if ln.strip()]

    def forget_calls(self):
        p = os.path.join(self.stubs, "calls")
        if os.path.exists(p):
            os.remove(p)

    def snapshot(self):
        rows = []
        for d, _, files in os.walk(self.aroot):
            for f in files:
                p = os.path.join(d, f)
                st = os.lstat(p)
                rows.append(
                    (os.path.relpath(p, self.aroot), st.st_ino, st.st_mtime_ns, st.st_size, stat.S_IMODE(st.st_mode))
                )
        return sorted(rows)

    def age_files(self):
        for d, _, files in os.walk(self.aroot):
            for f in files:
                os.utime(os.path.join(d, f), (1000000000, 1000000000), follow_symlinks=False)

    def read_warnings(self):
        with open(self.warnings, "rb") as fh:
            return fh.read().decode("utf-8", "replace")


AL_CALLS_FRESH = [
    ("daemon-reload",),
    ("is-enabled", "--quiet", AL_UNIT),
    ("enable", "--quiet", AL_UNIT),
    ("is-enabled", AL_UNIT),
]
AL_CALLS_THERE = [("is-enabled", "--quiet", AL_UNIT), ("is-enabled", AL_UNIT)]


class AliveFresh(AliveBase):
    """A host with none of it: every file is put in place, as pinned, whatever the umask."""

    def test_the_files_are_put_in_place_with_their_modes_and_bytes(self):
        # Plants: A-BIN-MODE (the program 0644), A-FILE-MODE (the proof file 0644), A-DIR-MODE (the
        # folder 0700), A-UNIT-BYTES, A-SSHRC-MODE.
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([AL_LINE_FRESH], ""))
        self.assertEqual((self.read_bytes(self.bin), self.mode(self.bin)), (self.staged("agentspace-touch"), 0o755))
        self.assertEqual((self.read_bytes(self.unit), self.mode(self.unit)), (self.staged(AL_UNIT), 0o644))
        self.assertEqual((self.read_bytes(self.sshrc), self.mode(self.sshrc)), (self.staged("sshrc"), 0o644))
        self.assertEqual((self.read_bytes(self.alive), self.mode(self.alive)), (b"", 0o666))
        self.assertEqual(self.mode(self.dir), 0o755)

    def test_the_calls_are_the_reload_the_enable_and_the_check(self):
        # Plants: A-NO-RELOAD, A-NO-ENABLE.
        self.step()
        self.assertEqual(self.calls(), AL_CALLS_FRESH)

    def test_the_seam_writes_nothing_in_the_working_directory_or_home(self):
        self.step()
        self.assertEqual((os.listdir(self.cwd), os.listdir(self.home)), ([], []))

    def test_the_proof_file_is_made_with_a_time_of_now(self):
        t0 = time.time()
        self.step()
        self.assertLess(abs(os.stat(self.alive).st_mtime - t0), 60)

    def test_the_boot_unit_is_a_oneshot_that_runs_the_program_at_multi_user_target(self):
        # Plant: A-UNIT-TYPE.
        text = self.staged(AL_UNIT).decode()
        lines = [ln.strip() for ln in text.splitlines()]
        for want in ("Type=oneshot", "ExecStart=/usr/local/bin/agentspace-touch", "WantedBy=multi-user.target"):
            self.assertIn(want, lines)

    def test_the_header_names_the_alive_seam_as_box_tests_alone(self):
        # Plant: A-D63-HEADER.
        header = script_text().split("\nset -euo pipefail\n")[0]
        flat = " ".join(header.replace("#", " ").split())
        for want in ("AGENTSPACE_ALIVE_ROOT", "AGENTSPACE_INSTALL_ONLY=alive", "for box/tests alone too (D63)"):
            self.assertIn(want, flat)


class AliveAlreadyThere(AliveBase):
    """A second run changes nothing and starts nothing."""

    def test_a_second_run_writes_nothing_and_only_reads(self):
        # Plants: A-REWRITE (the files put again), A-RELOAD-ALWAYS.
        self.step()
        self.age_files()
        self.forget_calls()
        before = self.snapshot()
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([AL_LINE_THERE], ""))
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(self.calls(), AL_CALLS_THERE)

    def test_a_proof_file_already_there_keeps_its_time_and_content(self):
        # Plant: A-STAMP-ON-INSTALL (the install stamping the file).
        self.put(self.alive, b"kept\n", 0o666)
        os.utime(self.alive, (1000000000, 1000000000))
        self.step()
        st = os.stat(self.alive)
        self.assertEqual((st.st_mtime, self.read_bytes(self.alive)), (1000000000, b"kept\n"))

    def test_a_proof_file_with_another_mode_is_put_right_and_keeps_its_time(self):
        # Plant: A-MODE-KEPT.
        self.put(self.alive, b"", 0o644)
        os.utime(self.alive, (1000000000, 1000000000))
        self.step()
        self.assertEqual((self.mode(self.alive), os.stat(self.alive).st_mtime), (0o666, 1000000000))

    def test_a_changed_unit_is_written_again_and_reloaded(self):
        self.step()
        self.put(self.unit, b"[Unit]\nDescription=old\n")
        self.forget_calls()
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([AL_LINE_THERE], ""))
        self.assertEqual(self.read_bytes(self.unit), self.staged(AL_UNIT))
        self.assertEqual(self.calls(), [("daemon-reload",)] + AL_CALLS_THERE)

    def test_a_disabled_unit_is_enabled_again(self):
        self.step()
        os.remove(os.path.join(self.stubs, "enabled"))
        self.forget_calls()
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([AL_LINE_THERE], ""))
        self.assertEqual(
            self.calls(), [("is-enabled", "--quiet", AL_UNIT), ("enable", "--quiet", AL_UNIT), ("is-enabled", AL_UNIT)]
        )


class AliveSshrc(AliveBase):
    """/etc/ssh/sshrc: agentspace's own is put in place and kept current; any other MUST NOT be
    overwritten (D156 T9)."""

    FOREIGN = b"#!/bin/sh\n# The host's own: set up the AFS token.\ntokens 2>/dev/null\n"

    def test_a_file_that_is_not_agentspaces_is_left_as_it_is_with_one_warning(self):
        # Plants: A-OVERWRITE (a foreign file replaced), A-WARN-LOST.
        self.put(self.sshrc, self.FOREIGN, 0o755)
        os.utime(self.sshrc, (1000000000, 1000000000))
        out, err = self.step()
        self.assertEqual((out.splitlines(), err.splitlines()), ([AL_LINE_FOREIGN], [AL_WARN_FOREIGN]))
        self.assertEqual(
            (self.read_bytes(self.sshrc), self.mode(self.sshrc), os.stat(self.sshrc).st_mtime),
            (self.FOREIGN, 0o755, 1000000000),
        )
        self.assertEqual(self.read_warnings(), AL_WARN_FOREIGN + "\n")

    def test_the_rest_of_the_step_is_done_beside_a_foreign_sshrc(self):
        self.put(self.sshrc, self.FOREIGN)
        self.step()
        self.assertEqual(
            (self.read_bytes(self.bin), self.mode(self.alive), self.read_bytes(self.unit)),
            (self.staged("agentspace-touch"), 0o666, self.staged(AL_UNIT)),
        )
        self.assertEqual(self.calls(), AL_CALLS_FRESH)

    def test_a_symlink_at_the_path_is_left_as_it_is(self):
        target = os.path.join(self.root, "target-sshrc")
        self.put(target, self.FOREIGN)
        os.makedirs(os.path.dirname(self.sshrc))
        os.symlink(target, self.sshrc)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err.splitlines()), ([AL_LINE_FOREIGN], [AL_WARN_FOREIGN]))
        self.assertTrue(os.path.islink(self.sshrc))
        self.assertEqual(self.read_bytes(target), self.FOREIGN)

    def test_a_folder_at_the_path_is_left_as_it_is(self):
        os.makedirs(self.sshrc)
        out, err = self.step()
        self.assertEqual((out.splitlines(), err.splitlines()), ([AL_LINE_FOREIGN], [AL_WARN_FOREIGN]))
        self.assertTrue(os.path.isdir(self.sshrc))

    def test_an_older_agentspace_sshrc_is_replaced(self):
        # Plant: A-NO-REPLACE (an agentspace file left as it was).
        self.put(self.sshrc, b"#!/bin/sh\n# agentspace-sshrc-marker\n/usr/local/bin/agentspace-touch\n")
        out, err = self.step()
        self.assertEqual((out.splitlines(), err), ([AL_LINE_REPLACED], ""))
        self.assertEqual((self.read_bytes(self.sshrc), self.mode(self.sshrc)), (self.staged("sshrc"), 0o644))

    def test_the_shipped_sshrc_holds_the_marker_the_step_looks_for(self):
        # Plant: A-MARKER (the marker removed from the file, so a later run would call it foreign).
        self.assertIn(b"agentspace-sshrc-marker", self.staged("sshrc"))
        self.assertIn("alive_marker=agentspace-sshrc-marker", script_text())


class AliveFailures(AliveBase):
    """P4: a failure is one warning on stderr and nothing else; the exit status stays 0."""

    def warned(self, reason):
        return (
            "install.sh: warning: proof of life is not as pinned: %s; the host is usable, and the next sync tries again"
            % reason
        )

    def test_a_program_that_cannot_be_installed_is_one_warning_and_nothing_more(self):
        # Plant: A-FAIL-FATAL (the failure exiting 1).
        os.makedirs(os.path.join(self.aroot, "usr", "local"))
        with open(os.path.join(self.aroot, "usr", "local", "bin"), "w") as fh:
            fh.write("a file where the folder belongs\n")
        code, out, err = self.run_step()
        self.assertEqual((code, out), (0, ""))
        self.assertEqual(err.splitlines(), [self.warned("agentspace-touch could not be installed (install exited 1)")])
        self.assertFalse(os.path.exists(self.unit))
        self.assertEqual(self.calls(), [])

    def test_an_unreloadable_unit_is_one_warning(self):
        open(os.path.join(self.stubs, "daemon-reload-fails"), "w").close()
        code, out, err = self.run_step()
        self.assertEqual((code, out), (0, ""))
        self.assertEqual(err.splitlines(), [self.warned("systemctl daemon-reload exited 1")])

    def test_a_unit_that_cannot_be_enabled_is_one_warning_and_no_installed_line(self):
        open(os.path.join(self.stubs, "enable-fails"), "w").close()
        code, out, err = self.run_step()
        self.assertEqual((code, out), (0, ""))
        self.assertEqual(err.splitlines(), [self.warned("systemctl enable agentspace-alive.service exited 1")])
        self.assertFalse(os.path.exists(self.sshrc), "The step stops at its first failure")

    def test_a_warning_is_also_in_the_warnings_file(self):
        open(os.path.join(self.stubs, "enable-fails"), "w").close()
        _code, _out, err = self.run_step()
        self.assertEqual(self.read_warnings(), err)

    def test_a_warning_of_a_run_is_not_kept_by_the_next_run(self):
        open(os.path.join(self.stubs, "enable-fails"), "w").close()
        self.run_step()
        os.remove(os.path.join(self.stubs, "enable-fails"))
        code, _out, err = self.run_step()
        self.assertEqual((code, err, self.read_warnings()), (0, "", ""))


class AliveScript(unittest.TestCase):
    """install.sh's text and the drop-in it ships, against D156 T11."""

    def test_the_drop_in_accepts_agentspace_no_proof_once(self):
        # Plant: E-ACCEPTENV (the keyword removed from 51-agentspace-logins.conf).
        with open(os.path.join(AL_SYSTEM, "51-agentspace-logins.conf")) as fh:
            lines = [ln.strip() for ln in fh if ln.strip() and not ln.lstrip().startswith("#")]
        self.assertEqual(lines.count("AcceptEnv AGENTSPACE_NO_PROOF"), 1)

    def test_sshd_lists_the_variable_beside_the_hosts_own_acceptenv(self):
        # Plant: E-ACCEPTENV. The shipped drop-in, read by a real sshd -T on a throwaway config with a
        # throwaway host key, lists the new name and keeps the host's own (AcceptEnv accumulates).
        sshd = shutil.which("sshd", path="/usr/sbin:/usr/local/sbin:/usr/bin:/bin")
        keygen = shutil.which("ssh-keygen", path="/usr/bin:/bin")
        if not sshd or not keygen:
            self.skipTest("No sshd or ssh-keygen to read the config with")
        root = tempfile.mkdtemp(prefix="install-sshd-test-")
        self.addCleanup(shutil.rmtree, root, ignore_errors=True)
        confd = os.path.join(root, "conf.d")
        os.mkdir(confd)
        key = os.path.join(root, "hostkey")
        r = subprocess.run(
            [keygen, "-q", "-t", "ed25519", "-N", "", "-f", key],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        self.assertEqual(r.returncode, 0)
        shutil.copyfile(
            os.path.join(AL_SYSTEM, "51-agentspace-logins.conf"), os.path.join(confd, "51-agentspace-logins.conf")
        )
        with open(os.path.join(confd, "60-host.conf"), "w") as fh:
            fh.write("AcceptEnv LANG LC_*\n")
        cfg = os.path.join(root, "sshd_config")
        with open(cfg, "w") as fh:
            fh.write("HostKey %s\nInclude %s/*.conf\n" % (key, confd))
        r = subprocess.run(
            [sshd, "-T", "-f", cfg],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        if r.returncode != 0:
            self.skipTest("This sshd cannot read a throwaway config as this user")
        accept = [ln for ln in r.stdout.decode().splitlines() if ln.lower().startswith("acceptenv ")]
        self.assertEqual(sorted(accept), ["acceptenv AGENTSPACE_NO_PROOF", "acceptenv LANG", "acceptenv LC_*"])

    def test_the_effective_check_reads_the_variable_and_exits_1_without_it(self):
        # Plant: E-CHECK (the check removed).
        # E1.10-T01-S02 (D181 H5): every effective check reads one `sshd -T -C` answer, so the check
        # greps that answer; the -C form itself is asserted by the Sshd classes.
        text = script_text()
        check = "grep -Eiq '^acceptenv agentspace_no_proof$' <<<\"$settings\""
        self.assertIn(check, text)
        self.assertIn('settings=$(timeout -s KILL 3 sshd -T -C "$sshd_settings_for")', text)
        i = text.index(check)
        after = text[i : i + 400]
        # A failed check goes through sshd_check_failed, which ends the run with exit 1 (D181 H5 and
        # the architect's ruling on a failed check after the reload).
        self.assertIn("sshd_check_failed ", after)
        body = re.search(r"^sshd_check_failed\(\) \{\n(.*?)\n\}$", text, re.S | re.M)
        self.assertIsNotNone(body)
        self.assertEqual(body.group(1).rstrip().splitlines()[-1].strip(), "exit 1")  # pyright: ignore[reportOptionalMemberAccess]  # Asserted above

    def test_the_drop_ins_are_still_one_transaction_with_the_new_keyword_in_the_same_file(self):
        # The keyword is in 51-agentspace-logins.conf, one of the three files that install.sh hands over as one set and
        # that agentspace-sshd-restore changes and puts back together (#0672).
        text = script_text()
        self.assertIn(
            'install -m 0644 agentspace_ca.pub 50-agentspace-ca.conf 51-agentspace-logins.conf "$sshd_new/"', text
        )
        self.assertEqual(text.count('"$sshd_restore" --change "$sshd_new" || exit 1'), 1)
        with open(SSHD_RESTORE) as fh:
            files = re.search(r"^files=\((.*)\)$", fh.read(), re.M)
        self.assertIsNotNone(files)
        self.assertEqual(
            re.findall(r"[^/\"]+(?=\")", files.group(1))[::2],  # pyright: ignore[reportOptionalMemberAccess]  # Asserted above
            ["agentspace_ca.pub", "50-agentspace-ca.conf", "51-agentspace-logins.conf"],
        )

    def test_the_proof_step_is_called_under_the_seam_and_once_in_the_main_flow_after_the_idle_timer(self):
        # Plant: A-ORDER.
        text = script_text()
        lines = [ln.strip() for ln in text.split("\n")]
        self.assertEqual(lines.count("alive_step"), 2)
        self.assertEqual(text.count("\nalive_step\n"), 1)
        self.assertEqual(text.count('if [ "$install_only" = alive ]; then\n  alive_step\n  exit 0\nfi'), 1)
        idle = text.index("systemctl enable --now agentspace-idle.timer")
        main_call = text.index("\nalive_step\n")
        env_step = text.index("\ninstall_environment\n")
        self.assertTrue(idle < main_call < env_step)

    def test_the_main_flow_installs_no_proof_file_by_hand(self):
        # Every file of the step goes through the step, so the seam's cases cover the host's.
        text = script_text()
        for word in ("/usr/local/bin/agentspace-touch", "/etc/ssh/sshrc", "/var/lib/agentspace/alive"):
            outside = [
                ln
                for ln in text.split("\n")
                if word in ln
                and not ln.lstrip().startswith("#")
                and "alive_" not in ln
                and "_name=" not in ln
                and "warn" not in ln
            ]
            self.assertEqual(outside, [], word)


class PutFile(unittest.TestCase):
    """install.sh's put_file, which every file goes through that a unit or sshd reads or runs (#0672)."""

    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="install-put-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.staged, self.dest = os.path.join(self.root, "staged"), os.path.join(self.root, "etc", "a.service")
        with open(self.staged, "w") as fh:
            fh.write("the new one\n")
        body = re.search(r"^put_failed=.*?^}$", script_text(), re.S | re.M)
        assert body is not None
        self.function = "set -euo pipefail\n" + body.group(0) + "\n"

    def put(self, before="", mode="0755"):
        """The exit status, the program that failed, and what is in the destination's folder."""
        r = subprocess.run(
            [
                "bash",
                "-c",
                self.function
                + before
                + """
rc=0
put_file "$1" "$2" "$3" || rc=$?
echo "$rc $put_failed" """,
                "put",
                mode,
                self.staged,
                self.dest,
            ],
            env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"},
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            timeout=60,
            check=True,
        )
        folder = os.path.dirname(self.dest)
        files = {}
        for name in sorted(os.listdir(folder)):
            with open(os.path.join(folder, name)) as fh:
                files[name] = fh.read()
        return r.stdout.decode().split(), files

    def test_a_file_is_put_in_place_with_its_mode_and_nothing_is_left_beside_it(self):
        for old in (None, "the old one\n"):
            with self.subTest(old):
                if old:
                    with open(self.dest, "w") as fh:
                        fh.write(old)
                got, files = self.put()
                self.assertEqual((got[0], files), ("0", {"a.service": "the new one\n"}))
                self.assertEqual(stat.S_IMODE(os.stat(self.dest).st_mode), 0o755)

    def test_a_program_that_fails_is_named_and_the_old_file_stays_whole(self):
        os.mkdir(os.path.dirname(self.dest))
        with open(self.dest, "w") as fh:
            fh.write("the old one\n")
        for name, body in (("install", 'printf "the" > "${!#}"; return 5'), ("sync", "return 5"), ("mv", "return 5")):
            with self.subTest(name):
                self.assertEqual(self.put("%s() { %s; }" % (name, body)), (["5", name], {"a.service": "the old one\n"}))

    def test_a_folder_at_the_destination_or_beside_it_is_refused_and_never_written_into(self):
        for path, name in ((self.dest, "mv"), (self.dest + ".agentspace-new", "install")):
            with self.subTest(name):
                os.makedirs(path)
                rc, failed = self.put_status()
                self.assertEqual((rc != "0", failed, os.listdir(path)), (True, name, []))
                os.rmdir(path)

    def put_status(self):
        r = subprocess.run(
            ["bash", "-c", self.function + 'rc=0\nput_file 0755 "$1" "$2" || rc=$?\necho "$rc $put_failed"']
            + ["put", self.staged, self.dest],
            env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"},
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            timeout=60,
            check=True,
        )
        return r.stdout.decode().split()

    def test_what_a_unit_or_sshd_reads_or_runs_goes_through_it(self):
        # Each of the others is a program that a person or a session starts, or a file whose half does no harm. The three
        # sshd files are agentspace-sshd-restore's to change, and its own tests hold that.
        text = script_text()
        whole = set(re.findall(r"^\s*(?:if ! )?put_file [0-7]{4} (\S+)", text, re.M))
        self.assertEqual(
            whole,
            {
                "idle.conf",
                "agentspace-idle-check",
                "agentspace-patch",
                "agentspace-sshd-restore",
                "agentspace-tools",
                "agentspace",
                "agentspace-idle.service",
                "agentspace-idle.timer",
                "agentspace-patch.service",
                '"$staged_unit"',
                '"$staged_touch"',
                '"$staged_sshrc"',
            },
        )
        in_place = [ln for ln in text.split("\n") if re.match(r"\s*install -", ln) and "$new" not in ln]
        self.assertEqual(
            [ln for ln in in_place if ".service" in ln or ".timer" in ln or "sbin" in ln or "unit" in ln],
            [],
        )


class MainFlow(unittest.TestCase):
    """The files that install.sh puts in place outside its steps, by the script's own text (#0672)."""

    def setUp(self):
        self.files = re.findall(r"^(?:put_file|install -D -m) (0[0-7]{3}) (\S+) +(/\S+)$", script_text(), re.M)
        self.system = os.path.join(REPO, "box", "system")

    def test_each_file_goes_to_a_path_of_its_own_name(self):
        self.assertGreater(len(self.files), 12)
        self.assertEqual([f for f in self.files if f[1] != os.path.basename(f[2])], [])
        self.assertEqual(len({f[2] for f in self.files}), len(self.files))

    def test_each_program_that_a_unit_or_the_patch_run_starts_may_be_run(self):
        started = {"/usr/local/bin/agentspace-tools"}
        for _, name, path in self.files:
            if name.endswith(".service"):
                self.assertEqual(os.path.dirname(path), "/etc/systemd/system")
                with open(os.path.join(self.system, name)) as fh:
                    started.update(re.findall(r"^ExecStart=(\S+)", fh.read(), re.M))
        self.assertEqual(len(started), 3)
        self.assertEqual(dict.fromkeys(started, "0755"), {f[2]: f[0] for f in self.files if f[2] in started})


# The sshd step (E1.10-T01-S02, #0488; D181 H3, H4, H5 and H7). Every expectation is written from the
# story's contract and docs/operator.md, never from install.sh's code. RFC 2119 keywords; the
# capitals are load-bearing. A case names, in a comment of its body, a plant it is shown to fail on
# as `(plant ssNN-<name>)`.
SSHD_STAGED_DIR = os.path.join(REPO, "box", "system")
SSHD_CA_CONF = os.path.join(SSHD_STAGED_DIR, "50-agentspace-ca.conf")
SSHD_LOGINS_CONF = os.path.join(SSHD_STAGED_DIR, "51-agentspace-logins.conf")
SSHD_RESTORE = os.environ.get(
    "AGENTSPACE_SSHD_RESTORE",
    os.path.join(HERE, os.pardir, "system", "agentspace-sshd-restore"),
)
# The three files the transaction saves and installs, by basename.
SSHD_PUB, SSHD_CA, SSHD_LOGINS = "agentspace_ca.pub", "50-agentspace-ca.conf", "51-agentspace-logins.conf"
SSHD_NAMES = (SSHD_PUB, SSHD_CA, SSHD_LOGINS)
SSHD_C_ARG = "user=ubuntu,host=localhost,addr=127.0.0.1"
SSHD_PID = "4242"
SSHD_TITLE = "sshd: /usr/sbin/sshd -D [listener] 0 of 10-100 startups"
SSHD_EXEC_PLAIN = (
    "{ path=/usr/sbin/sshd ; argv[]=/usr/sbin/sshd -D $SSHD_OPTS ; ignore_errors=no ; "
    "start_time=[n/a] ; stop_time=[n/a] ; pid=0 ; code=(null) ; status=0/0 }"
)
SSHD_ARGV_PLAIN = "/usr/sbin/sshd -D $SSHD_OPTS"
# EC2 Instance Connect's own form (contract 2g): its AuthorizedKeysCommand options between -D and
# $SSHD_OPTS.
SSHD_ARGV_EIC = (
    "/usr/sbin/sshd -D -o AuthorizedKeysCommand "
    "/usr/share/ec2-instance-connect/eic_run_authorized_keys %u %f "
    "-o AuthorizedKeysCommandUser ec2-instance-connect $SSHD_OPTS"
)
SSHD_EXEC_EIC = (
    "{ path=/usr/sbin/sshd ; argv[]=" + SSHD_ARGV_EIC + " ; ignore_errors=no ; "
    "start_time=[n/a] ; stop_time=[n/a] ; pid=0 ; code=(null) ; status=0/0 }"
)
SSHD_TC_HEALTHY = [
    "permitrootlogin no",
    "trustedusercakeys /etc/ssh/agentspace_ca.pub",
    "clientalivecountmax 5",
    "clientaliveinterval 15",
    "logingracetime 30",
    "persourcepenaltyexemptlist 127.0.0.1",
    "acceptenv LANG",
    "acceptenv AGENTSPACE_NO_PROOF",
    "allowusers ubuntu",
]

# What agentspace-sshd-restore says when sshd -t refuses the new files, and when ssh.service does not take them.
SSHD_REFUSED = (
    "agentspace-sshd-restore: sshd -t rejected the new sshd files; put back the files that were there and did not reload "
    "ssh.service"
)
SSHD_NOT_RELOADED = (
    "agentspace-sshd-restore: systemctl exited 1 reloading ssh.service with the new sshd files; the files from right "
    "before the last change are back, and ssh.service is reloaded"
)
SSHD_ONLY_REFUSED = (
    "install.sh: AGENTSPACE_INSTALL_ONLY names no step it can run alone; the ones "
    "it takes are environment, cloudwatch, swap, alive, ca, sshd, gh, forwards, codex, "
    "disk and journal"
)
SSHD_L_CA = "Installed: 127.0.0.1 exempt from sshd penalties, login grace time 30 seconds"
SSHD_L_ALIVE = (
    "Installed: a session whose client has gone is dropped about 90 seconds after it goes "
    "quiet (probe every 15 seconds, 5 unanswered)"
)
SSHD_L_ENV = (
    "Installed: sshd accepts AGENTSPACE_NO_PROOF from a client, which keeps a session from stamping the proof of life"
)
SSHD_L_USERS = "Installed: only ubuntu may log in over SSH (AllowUsers ubuntu)"
SSHD_IC_PURGED = "Installed: EC2 Instance Connect removed (purged)"
SSHD_IC_GONE = "Installed: EC2 Instance Connect is not on this host (already gone)"
# The closing line of step g (contract 2g): the running sshd is checked too (ruling 2). When the purge
# warned and EC2 Instance Connect's own form passed, the second line is printed in its place.
SSHD_L_G = "Installed: ssh.service starts sshd with -D alone, and so does the running sshd"
SSHD_L_G_EIC = (
    "Installed: ssh.service starts sshd with EC2 Instance Connect's options until its purge succeeds at a later sync"
)
# A failed sshd -T -C check (contract 2e, ruling 3): the line install.sh prints after the restore.
SSHD_PUT_BACK = "install.sh: put the sshd files back, as the line above says, and reloaded ssh.service"
# A failed check on a run that changed no sshd file puts nothing back, whether a set is kept or not.
SSHD_NO_CHANGE = "install.sh: this run changed no sshd file, so nothing was put back"
# The restore program's own lines: the files from right before this run, or the kept set.
SSHD_RESTORED = (
    "Restored: the sshd files from right before the last change, which was cut off or failed; ssh.service reloaded"
)
SSHD_RESTORED_KEPT = "Restored: the sshd files from before the last install that changed them; ssh.service reloaded"
SSHD_BOTH_REJECTED = (
    "agentspace-sshd-restore: sshd -t rejected the kept sshd files; the files from right before the last change are back, "
    "and ssh.service is reloaded"
)
SSHD_RESTORE_T_REJECTED = (
    "agentspace-sshd-restore: sshd -t rejected the kept sshd files; put back the "
    "files that were there and did not reload ssh.service"
)


def sshd_reports(text, conf):
    return "install.sh: sshd reports '%s'; another setting overrides %s" % (text, conf)


def sshd_exec_refused(argv):
    return (
        "install.sh: ssh.service starts sshd as '%s', not '/usr/sbin/sshd -D $SSHD_OPTS'; an "
        "option there is one sshd -T cannot see" % argv
    )


def sshd_listener_refused(text):
    return (
        "install.sh: the running sshd was started as '%s', not '/usr/sbin/sshd -D'; an option "
        "there is one sshd -T cannot see" % text
    )


def sshd_purge_warning(rc):
    return (
        "install.sh: warning: EC2 Instance Connect was not removed: apt-get exited %d purging "
        "ec2-instance-connect; it is a second way in until the next sync tries again" % rc
    )


SSHD_RESTORE_FAILED = (
    "install.sh: agentspace-sshd-restore failed; its own line above says which sshd files are in place"
)


def sshd_tc_exited(rc):
    return "install.sh: sshd -T -C exited %d; sshd's effective settings could not be read" % rc


def sshd_kept_line(state):
    return (
        "Installed: agentspace-sshd-restore, with the sshd files from before the last change kept "
        "in /var/lib/agentspace/sshd-previous (%s)" % state
    )


def sshd_locked_by(pid):
    return (
        "install.sh: process %d has had the lock /run/agentspace-sshd.lock for 60 seconds, so no sshd file was changed; "
        "look at it with: ps -fp %d, end it with kill -KILL if it hangs, and sync again" % (pid, pid)
    )


def sshd_exec_text(argv):
    return (
        "{ path=/usr/sbin/sshd ; argv[]=" + argv + " ; ignore_errors=no ; start_time=[n/a] ; "
        "stop_time=[n/a] ; pid=0 ; code=(null) ; status=0/0 }"
    )


CALL_SSHD_T = ("sshd", "-t")
CALL_SSHD_TC = ("sshd", "-T", "-C", SSHD_C_ARG)
CALL_SSHD_DPKG = ("dpkg-query", "-W", "-f", "${Status}\\n", "ec2-instance-connect")
CALL_SSHD_PURGE = (
    "apt-get",
    "DEBIAN_FRONTEND=noninteractive",
    "purge",
    "-y",
    "-q",
    "-o",
    "DPkg::Lock::Timeout=300",
    "ec2-instance-connect",
)
CALL_SSHD_EXEC = ("systemctl", "show", "-p", "ExecStart", "--value", "ssh.service")
CALL_SSHD_PID = ("systemctl", "show", "-p", "MainPID", "--value", "ssh.service")
CALL_SSHD_RESET = ("systemctl", "reset-failed", "ssh.service")
CALL_SSHD_RESTART = ("systemctl", "reload-or-restart", "ssh.service")
# A change's calls (#0672): sshd -t of the files that are there, then of the new ones, and the reload. A run that changes
# nothing puts the same files in place, asks once, and reloads.
SSHD_CHANGE_CALLS = [CALL_SSHD_T, CALL_SSHD_T, CALL_SSHD_RESET, CALL_SSHD_RESTART]
SSHD_NO_CHANGE_CALLS = [CALL_SSHD_T, CALL_SSHD_RESET, CALL_SSHD_RESTART]
# A put back's calls.
SSHD_BACK_CALLS = [CALL_SSHD_T, CALL_SSHD_RESET, CALL_SSHD_RESTART]
# A healthy host's calls, the listener's reading apart (sshd_main_calls drops it) and the effective
# checks squeezed to one: the step MAY make one sshd -T -C call or one for each check.
SSHD_HEALTHY_CALLS = [*SSHD_CHANGE_CALLS, CALL_SSHD_TC, CALL_SSHD_DPKG, CALL_SSHD_PURGE, CALL_SSHD_EXEC]


def sshd_squeezed(calls):
    """The calls with each run of identical sshd -T -C calls made one, and the listener's reading
    (SshdListener's) left out."""
    out = []
    for c in calls:
        if c == CALL_SSHD_PID:
            continue
        if c == CALL_SSHD_TC and out and out[-1] == CALL_SSHD_TC:
            continue
        out.append(c)
    return out


SSHD_HEAD = STANDIN_HEAD
SSHD_STANDINS = {
    # A key is looked at by the real one. Any other text passes for a key here, but not an empty file or one that says NOKEY.
    "ssh-keygen": r"""f=${@: -1}
if grep -qs '^ssh-ed25519 ' "$f"; then exec /usr/bin/ssh-keygen "$@"; fi
if [ ! -s "$f" ] || grep -qs NOKEY "$f"; then echo "$f is not a public key file." >&2; exit 255; fi
exit 0
""",
    # -t exits `sshd-t-exit-<n>` for the nth -t call when that file is there, else `sshd-t-exit`,
    # and prints nothing. -T prints `sshd-TC` when -C is among its arguments and `sshd-T` when it is
    # not: the plain -T always prints lines that pass every check, so only the calls file can tell
    # the two forms apart. With -C it then exits as `sshd-TC-exit` says, 0 when that file is not
    # there. As the real one, it takes nothing without /run/sshd.
    "sshd": r"""record sshd "$@"
if [ ! -d "$AGENTSPACE_SSHD_ROOT/run/sshd" ]; then echo "Missing privilege separation directory: /run/sshd" >&2; exit 255; fi
case "${1-}" in
  -t)
    n=$(grep -c -x -F "$(printf 'sshd\t-t')" "$d/calls")
    if [ -e "$d/sshd-t-exit-$n" ]; then exit "$(cat "$d/sshd-t-exit-$n")"; fi
    exit "$(cat "$d/sshd-t-exit")"
    ;;
  -T)
    withc=
    for a in "$@"; do if [ "$a" = -C ]; then withc=1; fi; done
    if [ -z "$withc" ]; then cat "$d/sshd-T"; exit 0; fi
    cat "$d/sshd-TC"
    if [ -e "$d/sshd-TC-exit" ]; then exit "$(cat "$d/sshd-TC-exit")"; fi
    exit 0
    ;;
esac
echo "sshd: the stand-in takes -t and -T alone" >&2
exit 2
""",
    # reload-or-restart exits as its file says, or as the one of its nth call; show prints the file of its property.
    "systemctl": r"""record systemctl "$@"
case "$*" in
  "reset-failed ssh.service") exit 0 ;;
  "reload-or-restart ssh.service")
    n=$(grep -c -x -F "$(printf 'systemctl\treload-or-restart\tssh.service')" "$d/calls")
    if [ -e "$d/reload-or-restart-exit-$n" ]; then exit "$(cat "$d/reload-or-restart-exit-$n")"; fi
    exit "$(cat "$d/reload-or-restart-exit")"
    ;;
  "show -p ExecStart --value ssh.service") cat "$d/execstart"; exit 0 ;;
  "show -p MainPID --value ssh.service") cat "$d/mainpid"; exit 0 ;;
esac
echo "systemctl: the stand-in takes reset-failed, reload-or-restart and show -p ExecStart or MainPID alone" >&2
exit 2
""",
    # Prints the status line, or fails as dpkg-query does for a package it does not know.
    "dpkg-query": r"""record dpkg-query "$@"
if [ -e "$d/dpkg-fail" ]; then echo "dpkg-query: no packages found matching ec2-instance-connect" >&2; exit 1; fi
cat "$d/dpkg-status"
exit 0
""",
    # Records DEBIAN_FRONTEND's value (by name and value, never the environment) as its first
    # field, where its standard input points, then makes noise on both streams.
    "apt-get": r"""{ printf 'apt-get\tDEBIAN_FRONTEND=%s' "${DEBIAN_FRONTEND-unset}"; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/calls"
readlink "/proc/$$/fd/0" > "$d/apt-stdin" 2>/dev/null || true
echo "Reading package lists..."
echo "E: a stand-in complaint" >&2
code=0
if [ -e "$d/apt-exit" ]; then code=$(cat "$d/apt-exit"); fi
exit "$code"
""",
    # A time limit on sshd or systemctl is the step's own, and is passed on. One around the purge (D121: a package step
    # MUST NOT be killed), or anything else, is recorded, and runs nothing.
    "timeout": r"""case "${4-}" in sshd | systemctl) exec /usr/bin/timeout "$@" ;; esac
record timeout "$@"
exit 99
""",
}
# Programs another step would call: each records its call and refuses, so a step that left the seam
# is seen in the calls and never reaches the network or the host.
SSHD_GUARDS = ("curl", "dpkg", "sysctl", "swapon", "amazon-cloudwatch-agent-ctl", "sudo")
SSHD_GUARD = r"""record "$(basename "$0")" "$@"
echo "$(basename "$0"): the sshd step MUST NOT call this program" >&2
exit 97
"""


class SshdBase(unittest.TestCase):
    """A throwaway tree: the script, the repository's two drop-ins, the restore program and a
    throwaway CA public key in one folder; the stand-ins; the sshd root with its sshd_config.d,
    var/lib/agentspace, run/sshd and proc/4242 (the listener's title); a working directory, a home and a temp
    folder. It starts as a healthy host with no older sshd files and EC2 Instance Connect installed,
    whose purge succeeds."""

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest(
                "MUST NOT run as root: a step that left the seam would reach the real sshd files and ssh.service"
            )
        self.root = tempfile.mkdtemp(prefix="install-sshd-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.warnings = throwaway_warnings(self)
        self.system = os.path.join(self.root, "system")
        self.stubs = os.path.join(self.root, "stubs")
        self.sroot = os.path.join(self.root, "sroot")
        self.cwd = os.path.join(self.root, "cwd")
        self.home = os.path.join(self.root, "home")
        self.tmp = os.path.join(self.root, "tmp")
        keys = os.path.join(self.root, "keys")
        for d in (self.system, self.stubs, self.sroot, self.cwd, self.home, self.tmp, keys):
            os.mkdir(d)
        self.ssh_dir = os.path.join(self.sroot, "etc", "ssh")
        self.dropins = os.path.join(self.ssh_dir, "sshd_config.d")
        self.state = os.path.join(self.sroot, "var", "lib", "agentspace")
        self.kept = os.path.join(self.state, "sshd-previous")
        self.restore_path = os.path.join(self.sroot, "usr", "local", "sbin", "agentspace-sshd-restore")
        for d in (
            self.dropins,
            self.state,
            os.path.join(self.sroot, "run", "sshd"),
            os.path.join(self.sroot, "proc", SSHD_PID),
            os.path.dirname(self.restore_path),
        ):
            os.makedirs(d)
        self.script = os.path.join(self.system, "install.sh")
        shutil.copyfile(SCRIPT, self.script)
        shutil.copyfile(SSHD_CA_CONF, os.path.join(self.system, SSHD_CA))
        shutil.copyfile(SSHD_LOGINS_CONF, os.path.join(self.system, SSHD_LOGINS))
        shutil.copyfile(SSHD_RESTORE, os.path.join(self.system, "agentspace-sshd-restore"))
        # A throwaway key, never a real one: the step reads its fingerprint.
        subprocess.run(
            ["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", os.path.join(keys, "throwaway")],
            check=True,
            stdin=subprocess.DEVNULL,
            env={"PATH": "/usr/bin:/bin", "HOME": self.home},
        )
        shutil.copyfile(os.path.join(keys, "throwaway.pub"), os.path.join(self.system, SSHD_PUB))
        self.staged_pub = os.path.join(self.system, SSHD_PUB)
        r = subprocess.run(
            ["ssh-keygen", "-l", "-f", self.staged_pub],
            stdout=subprocess.PIPE,
            check=True,
            stdin=subprocess.DEVNULL,
            env={"PATH": "/usr/bin:/bin"},
        )
        self.fingerprint = r.stdout.decode().split()[1]
        for name, body in SSHD_STANDINS.items():
            self.put_program(name, SSHD_HEAD + body)
        for name in SSHD_GUARDS:
            self.put_program(name, SSHD_HEAD + SSHD_GUARD)
        self.stub_file("sshd-t-exit", "0\n")
        self.set_tc(SSHD_TC_HEALTHY)
        self.stub_file("sshd-T", "\n".join(SSHD_TC_HEALTHY) + "\n")
        self.stub_file("reload-or-restart-exit", "0\n")
        self.set_exec(SSHD_EXEC_PLAIN)
        self.stub_file("mainpid", SSHD_PID + "\n")
        self.set_title(SSHD_TITLE)
        self.stub_file("dpkg-status", "install ok installed\n")

    # Scenario helpers.
    def put_program(self, name, text):
        p = os.path.join(self.stubs, name)
        with open(p, "w") as fh:
            fh.write(text)
        os.chmod(p, 0o755)

    def stub_file(self, name, data=""):
        with open(os.path.join(self.stubs, name), "w") as fh:
            fh.write(data)

    def set_tc(self, lines):
        """What sshd -T -C user=ubuntu,... prints."""
        self.stub_file("sshd-TC", "".join(ln + "\n" for ln in lines))

    def tc_with(self, key, *new):
        """The healthy -T -C lines with each line that starts `key ` replaced by the new ones."""
        self.set_tc([ln for ln in SSHD_TC_HEALTHY if not ln.startswith(key + " ")] + list(new))

    def set_exec(self, text):
        self.stub_file("execstart", text + "\n")

    def set_title(self, title, pid=SSHD_PID):
        """The listener's process title, as sshd leaves it in /proc/<pid>/cmdline: NUL-padded."""
        d = os.path.join(self.sroot, "proc", pid)
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, "cmdline"), "wb") as fh:
            fh.write(title.encode() + b"\0" * 40)

    def set_dpkg(self, status):
        """The status line dpkg-query prints; None makes it fail, as for an unknown package."""
        if status is None:
            self.stub_file("dpkg-fail")
        else:
            self.stub_file("dpkg-status", status + "\n")

    def set_purge_exit(self, code):
        self.stub_file("apt-exit", "%d\n" % code)

    def set_sshd_tc_exit(self, code):
        """The sshd stand-in's exit for -T -C, after it prints its lines."""
        self.stub_file("sshd-TC-exit", "%d\n" % code)

    def set_sshd_t_exit(self, code, call=None):
        """The sshd stand-in's -t exit: for every call, or for the nth -t call alone."""
        self.stub_file("sshd-t-exit" if call is None else "sshd-t-exit-%d" % call, "%d\n" % code)

    def path_of(self, name):
        return os.path.join(self.ssh_dir if name == SSHD_PUB else self.dropins, name)

    def staged(self, name):
        return self.read(os.path.join(self.system, name))

    def put_old(self, names=SSHD_NAMES, modes=None):
        """Writes older, distinct bytes into the named files of the root, a stray byte among them;
        returns their paths' bytes by name."""
        modes = modes or {SSHD_PUB: 0o644, SSHD_CA: 0o640, SSHD_LOGINS: 0o600}
        old = {}
        for name in names:
            old[name] = b"older " + name.encode() + b"\n\xff\x00 kept as it was\n"
            with open(self.path_of(name), "wb") as fh:
                fh.write(old[name])
            os.chmod(self.path_of(name), modes[name])
        return old

    def put_installed(self, names=SSHD_NAMES):
        """Puts the staged bytes into the named files of the root: a host that already has them."""
        for name in names:
            shutil.copyfile(os.path.join(self.system, name), self.path_of(name))
            os.chmod(self.path_of(name), 0o644)

    def put_kept(self, files, absent=()):
        """Makes a kept set: the files, byte for byte, and `absent` naming those absent."""
        os.makedirs(self.kept, mode=0o700)
        os.chmod(self.kept, 0o700)
        for name, data in files.items():
            with open(os.path.join(self.kept, name), "wb") as fh:
                fh.write(data)
        with open(os.path.join(self.kept, "absent"), "w") as fh:
            fh.write("".join(n + "\n" for n in absent))

    def read(self, path):
        with open(path, "rb") as fh:
            return fh.read()

    def kept_files(self):
        """The kept set's files by name, bytes; {} when the folder is not there."""
        if not os.path.isdir(self.kept):
            return {}
        return {n: self.read(os.path.join(self.kept, n)) for n in sorted(os.listdir(self.kept))}

    def kept_snapshot(self):
        """The kept set's folder and files: name, inode, modification time, mode and bytes."""
        if not os.path.isdir(self.kept):
            return None
        rows = []
        for n in sorted(os.listdir(self.kept)):
            p = os.path.join(self.kept, n)
            s = os.lstat(p)
            rows.append((n, s.st_ino, s.st_mtime_ns, stat.S_IMODE(s.st_mode), self.read(p)))
        s = os.lstat(self.kept)
        return (s.st_ino, stat.S_IMODE(s.st_mode), rows)

    def age_kept(self):
        for n in os.listdir(self.kept):
            os.utime(os.path.join(self.kept, n), (1000000000, 1000000000))

    def tree(self, folder):
        """Every file under the folder: its path from there, mode and bytes."""
        rows = []
        for d, _, files in os.walk(folder):
            for f in files:
                p = os.path.join(d, f)
                rows.append((os.path.relpath(p, folder), stat.S_IMODE(os.lstat(p).st_mode), self.read(p)))
        return sorted(rows)

    def calls(self):
        p = os.path.join(self.stubs, "calls")
        if not os.path.exists(p):
            return []
        with open(p) as fh:
            return [tuple(ln.rstrip("\n").split("\t")) for ln in fh if ln.strip()]

    def main_calls(self):
        return sshd_squeezed(self.calls())

    def forget_calls(self):
        p = os.path.join(self.stubs, "calls")
        if os.path.exists(p):
            os.remove(p)

    def warnings_text(self):
        return self.read(self.warnings)

    def run_step(self, only="sshd", stdin: int | IO[str] = subprocess.DEVNULL):
        env = {
            "PATH": self.stubs + ":/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_ONLY": only,
            "AGENTSPACE_SSHD_ROOT": self.sroot,
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
        }
        r = subprocess.run(
            ["bash", self.script],
            env=env,
            cwd=self.cwd,
            stdin=stdin,
            capture_output=True,
            timeout=60,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def step_ok(self):
        """Runs the step and asserts it passed: exit 0 and nothing on stderr. Returns stdout's lines."""
        code, out, err = self.run_step()
        self.assertEqual((code, err), (0, ""), "exit code and stderr")
        return out.splitlines()

    def step_fails(self, message):
        """Runs the step and asserts exit 1, the message among stderr's lines and no Installed: line
        on stdout; returns stderr's lines."""
        code, out, err = self.run_step()
        self.assertEqual(code, 1, "exit code")
        self.assertIn(message, err.splitlines(), "stderr")
        self.assertEqual(
            [ln for ln in out.splitlines() if ln.startswith("Installed:")],
            [],
            "no Installed: line before a failed check",
        )
        return err.splitlines()

    def lines(self, kept="kept now", ic=SSHD_IC_PURGED, last=SSHD_L_G):
        """Every line of a healthy run's stdout, in order."""
        return [
            "Installed: SSH trusts the agentspace CA (%s), root login closed" % self.fingerprint,
            SSHD_L_CA,
            SSHD_L_ALIVE,
            SSHD_L_ENV,
            SSHD_L_USERS,
            sshd_kept_line(kept),
            ic,
            last,
        ]


class SshdLoginsFiles(unittest.TestCase):
    """Text checks of the repository's two drop-ins (contract 1): the only AllowUsers is the one
    line in 51-agentspace-logins.conf, and the CA drop-in is not changed."""

    def text(self, path):
        with open(path, "rb") as fh:
            return fh.read().decode()

    def allowusers(self, text):
        return [ln.strip() for ln in text.split("\n") if re.match(r"(?i)\s*allowusers\b", ln)]

    def test_the_logins_file_holds_exactly_one_allowusers_line_and_it_names_ubuntu(self):
        # (plant ss02-no-allowusers-in-51)
        self.assertEqual(self.allowusers(self.text(SSHD_LOGINS_CONF)), ["AllowUsers ubuntu"])

    def test_the_ca_file_holds_no_allowusers(self):
        # Its first boot carries the file byte for byte.
        self.assertEqual(self.allowusers(self.text(SSHD_CA_CONF)), [])

    def test_the_logins_file_comment_names_the_way_back_in(self):
        # A comment says why, and that the way back is the restore program.
        comments = [ln for ln in self.text(SSHD_LOGINS_CONF).split("\n") if ln.startswith("#")]
        self.assertTrue(any("agentspace-sshd-restore" in ln for ln in comments), comments)


class SshdAllowUsers(SshdBase):
    """The AllowUsers check: sshd -T -C prints one allowusers line for each user, and exactly one,
    `allowusers ubuntu`, passes."""

    def test_one_allowusers_ubuntu_passes_and_the_step_says_so(self):
        out = self.step_ok()
        self.assertIn(SSHD_L_USERS, out)

    def test_no_allowusers_line_fails_with_the_message(self):
        # (plants ss06-plain-sshd-T, ss16-no-allowusers-check)
        self.set_tc([ln for ln in SSHD_TC_HEALTHY if not ln.startswith("allowusers ")])
        self.step_fails(sshd_reports("", SSHD_LOGINS))

    def test_a_different_user_fails_with_the_message(self):
        # (plants ss06-plain-sshd-T, ss16-no-allowusers-check)
        self.tc_with("allowusers", "allowusers daemon")
        self.step_fails(sshd_reports("allowusers daemon ", SSHD_LOGINS))

    def test_ubuntu_with_another_user_fails_with_both_lines_in_the_message(self):
        # (plants ss06-plain-sshd-T, ss16-no-allowusers-check)
        # Exactly one line passes: ubuntu among others does not.
        self.tc_with("allowusers", "allowusers ubuntu", "allowusers daemon")
        self.step_fails(sshd_reports("allowusers daemon allowusers ubuntu ", SSHD_LOGINS))

    def test_a_failed_allowusers_check_never_reaches_the_purge(self):
        # (plants ss06-plain-sshd-T, ss16-no-allowusers-check)
        self.tc_with("allowusers", "allowusers daemon")
        self.run_step()
        self.assertNotIn(CALL_SSHD_PURGE, self.calls())
        self.assertNotIn("apt-get", [c[0] for c in self.calls()])


class SshdMatch(SshdBase):
    """Every effective check goes through sshd -T -C user=ubuntu,host=localhost,addr=127.0.0.1, so
    a Match block is seen; plain sshd -T, which the stand-in answers with passing lines, MUST NOT be
    used."""

    def sshd_t_calls(self):
        return [c for c in self.calls() if c[0] == "sshd" and "-T" in c]

    def test_every_sshd_T_call_carries_the_connection_spec(self):
        # (plant ss06-plain-sshd-T)
        self.step_ok()
        got = self.sshd_t_calls()
        self.assertGreaterEqual(len(got), 1, "at least one effective check")
        self.assertEqual(got, [CALL_SSHD_TC] * len(got))

    def test_a_match_block_that_opens_root_login_fails_the_ca_check(self):
        # (plant ss06-plain-sshd-T)
        # Plain sshd -T, as the stand-in answers it, would pass.
        self.tc_with("permitrootlogin", "permitrootlogin yes")
        self.step_fails(sshd_reports("permitrootlogin yes trustedusercakeys /etc/ssh/agentspace_ca.pub ", SSHD_CA))

    def test_a_match_block_that_changes_a_keepalive_fails_the_logins_check(self):
        # (plant ss06-plain-sshd-T)
        self.tc_with("clientaliveinterval", "clientaliveinterval 300")
        self.step_fails(
            sshd_reports(
                "clientalivecountmax 5 clientaliveinterval 300 logingracetime 30 persourcepenaltyexemptlist 127.0.0.1 ",
                SSHD_LOGINS,
            )
        )

    def test_a_match_block_that_drops_acceptenv_fails_its_check(self):
        # (plant ss06-plain-sshd-T)
        self.set_tc([ln for ln in SSHD_TC_HEALTHY if ln != "acceptenv AGENTSPACE_NO_PROOF"])
        self.step_fails(
            "install.sh: sshd does not list AcceptEnv AGENTSPACE_NO_PROOF; another "
            "setting overrides 51-agentspace-logins.conf"
        )

    def test_no_plain_sshd_T_call_is_made_in_a_failing_run_either(self):
        # (plant ss06-plain-sshd-T)
        self.tc_with("permitrootlogin", "permitrootlogin yes")
        self.run_step()
        self.assertEqual([c for c in self.sshd_t_calls() if c != CALL_SSHD_TC], [])


class SshdHealthy(SshdBase):
    """A healthy host, no older sshd files: every line, every call, the files and the kept set."""

    def test_stdout_is_the_eight_installed_lines_in_order_and_stderr_is_empty(self):
        self.assertEqual(self.step_ok(), self.lines())

    def test_the_calls_are_the_transaction_the_checks_the_purge_and_the_unit_in_order(self):
        # (plant ss03-purge-skipped)
        self.step_ok()
        self.assertEqual(self.main_calls(), SSHD_HEALTHY_CALLS)

    def test_the_three_files_are_installed_as_staged_mode_0644(self):
        self.step_ok()
        for name in SSHD_NAMES:
            self.assertEqual(
                (self.read(self.path_of(name)), stat.S_IMODE(os.stat(self.path_of(name)).st_mode)),
                (self.staged(name), 0o644),
                name,
            )

    def test_the_logins_file_installed_holds_the_allowusers_line(self):
        # (plant ss02-no-allowusers-in-51)
        # The staged copy is the repository's, installed as it is.
        self.step_ok()
        self.assertIn(b"\nAllowUsers ubuntu\n", self.read(self.path_of(SSHD_LOGINS)))

    def test_the_restore_program_is_installed_first_with_mode_0755(self):
        # Byte for byte the staged one.
        self.step_ok()
        self.assertEqual(
            (self.read(self.restore_path), stat.S_IMODE(os.stat(self.restore_path).st_mode)),
            (self.read(os.path.join(self.system, "agentspace-sshd-restore")), 0o755),
        )

    def test_the_warnings_file_is_empty_after_a_healthy_run(self):
        with open(self.warnings, "wb") as fh:
            fh.write(b"stale\n")
        self.step_ok()
        self.assertEqual(self.warnings_text(), b"")


class SshdTransaction(SshdBase):
    """The change of the three files, and its way back: when sshd -t refuses the new files, which is its second call of the
    run, every file is put back and nothing is reloaded."""

    def test_a_failed_sshd_t_puts_every_older_file_back_with_its_mode(self):
        # (plant ss12-no-txn-rollback)
        old = self.put_old()
        before = self.tree(self.ssh_dir)
        self.set_sshd_t_exit(1, call=2)
        self.run_step()
        self.assertEqual(self.tree(self.ssh_dir), before)
        for name, data in old.items():
            self.assertEqual(self.read(self.path_of(name)), data, name)

    def test_a_failed_sshd_t_removes_a_file_that_was_not_there(self):
        # (plant ss12-no-txn-rollback)
        # Only the CA key and 50 are older; 51 was missing.
        self.put_old((SSHD_PUB, SSHD_CA))
        self.set_sshd_t_exit(1, call=2)
        self.run_step()
        self.assertEqual(sorted(os.listdir(self.dropins)), [SSHD_CA])
        self.assertEqual(os.listdir(self.ssh_dir).count(SSHD_PUB), 1)
        self.assertFalse(os.path.exists(self.path_of(SSHD_LOGINS)))

    def test_a_failed_sshd_t_on_a_bare_root_leaves_no_file_of_the_three(self):
        # (plant ss12-no-txn-rollback)
        self.set_sshd_t_exit(1, call=2)
        self.run_step()
        self.assertEqual([n for n in SSHD_NAMES if os.path.exists(self.path_of(n))], [])

    def test_a_failed_sshd_t_prints_its_message_and_exits_1(self):
        self.set_sshd_t_exit(1, call=2)
        code, out, err = self.run_step()
        self.assertEqual((code, out, err.splitlines()), (1, "", [SSHD_REFUSED]))

    def test_a_failed_sshd_t_calls_nothing_after_it(self):
        # No reload, no effective check, no purge, no unit reading.
        self.put_old()
        self.set_sshd_t_exit(1, call=2)
        self.run_step()
        self.assertEqual(self.calls(), [CALL_SSHD_T, CALL_SSHD_T])

    def test_a_failed_sshd_t_writes_no_kept_set_and_leaves_an_earlier_one(self):
        # (plant ss11-kept-before-sshd-t)
        # The kept set of an earlier run stays, byte for byte.
        self.put_old()
        good = {SSHD_PUB: b"good pub\n", SSHD_CA: b"good ca\n", SSHD_LOGINS: b"good logins\n"}
        self.put_kept(good)
        self.age_kept()
        before = self.kept_snapshot()
        self.set_sshd_t_exit(1, call=2)
        self.run_step()
        self.assertEqual(self.kept_snapshot(), before)

    def test_a_failed_sshd_t_with_no_earlier_kept_set_writes_none(self):
        # (plant ss11-kept-before-sshd-t)
        self.put_old()
        self.set_sshd_t_exit(1, call=2)
        self.run_step()
        self.assertEqual(os.listdir(self.state), [])

    def test_the_restore_program_is_installed_even_when_sshd_t_fails(self):
        # Contract 2a: installed before the transaction.
        self.set_sshd_t_exit(1, call=2)
        self.run_step()
        self.assertEqual(self.read(self.restore_path), self.read(os.path.join(self.system, "agentspace-sshd-restore")))

    def test_a_failed_reload_stops_the_step_before_any_check_or_purge(self):
        self.stub_file("reload-or-restart-exit", "1\n")
        code, _out, _err = self.run_step()
        self.assertNotEqual(code, 0)
        self.assertEqual([c[0] for c in self.calls() if c[0] in ("apt-get", "dpkg-query")], [])
        self.assertNotIn(CALL_SSHD_TC, self.calls())

    def test_a_failed_reload_puts_the_files_back_reloads_them_and_keeps_nothing(self):
        self.put_old((SSHD_PUB, SSHD_CA))
        before = self.tree(self.ssh_dir)
        self.stub_file("reload-or-restart-exit-1", "1\n")
        code, out, err = self.run_step()
        self.assertEqual((code, out, err.splitlines()), (1, "", [SSHD_NOT_RELOADED]))
        self.assertEqual((self.tree(self.ssh_dir), os.listdir(self.state)), (before, []))
        self.assertEqual(self.calls(), [*SSHD_CHANGE_CALLS, CALL_SSHD_RESET, CALL_SSHD_RESTART])


class SshdKeptSet(SshdBase):
    """The kept set (H7): /var/lib/agentspace/sshd-previous, the three files from before the last run
    that changed one, and `absent` naming those that were missing."""

    def test_a_first_run_on_older_files_keeps_them_byte_for_byte_with_an_empty_absent(self):
        old = self.put_old()
        self.step_ok()
        want = dict(old)
        want["absent"] = b""
        self.assertEqual(self.kept_files(), want)

    def test_the_kept_folder_is_mode_0700(self):
        self.put_old()
        self.step_ok()
        self.assertEqual(stat.S_IMODE(os.stat(self.kept).st_mode), 0o700)

    def test_the_kept_folder_is_mode_0700_when_every_file_was_missing(self):
        self.step_ok()
        self.assertEqual(stat.S_IMODE(os.stat(self.kept).st_mode), 0o700)

    def test_a_first_run_says_kept_now(self):
        self.put_old()
        self.assertEqual(self.step_ok(), self.lines(kept="kept now"))

    def test_a_run_on_a_root_with_none_of_the_three_keeps_an_absent_naming_all_three(self):
        self.step_ok()
        self.assertEqual(sorted(self.kept_files()), ["absent"])
        self.assertEqual(sorted(self.read(os.path.join(self.kept, "absent")).decode().splitlines()), sorted(SSHD_NAMES))

    def test_a_run_on_a_root_with_one_older_file_keeps_it_and_the_others_named_absent(self):
        old = self.put_old((SSHD_CA,))
        self.step_ok()
        got = self.kept_files()
        self.assertEqual(sorted(got), ["50-agentspace-ca.conf", "absent"])
        self.assertEqual(got[SSHD_CA], old[SSHD_CA])
        self.assertEqual(sorted(got["absent"].decode().splitlines()), sorted([SSHD_PUB, SSHD_LOGINS]))

    def test_an_unchanged_file_is_kept_with_the_changed_ones(self):
        # The set is replaced whole by the saved files: the CA key is already as staged, 50 is older
        # and 51 is missing, and the set holds both that are there.
        self.put_installed((SSHD_PUB,))
        old = self.put_old((SSHD_CA,))
        self.step_ok()
        got = self.kept_files()
        self.assertEqual(sorted(got), ["50-agentspace-ca.conf", "absent", "agentspace_ca.pub"])
        self.assertEqual(
            (got[SSHD_PUB], got[SSHD_CA], got["absent"]),
            (self.staged(SSHD_PUB), old[SSHD_CA], (SSHD_LOGINS + "\n").encode()),
        )

    def test_the_kept_files_are_not_the_installed_ones(self):
        # The older bytes are kept, never the ones this run installed.
        old = self.put_old()
        self.step_ok()
        self.assertNotEqual(self.read(os.path.join(self.kept, SSHD_LOGINS)), self.staged(SSHD_LOGINS))
        self.assertEqual(self.read(os.path.join(self.kept, SSHD_LOGINS)), old[SSHD_LOGINS])

    def test_a_second_run_with_the_same_staged_files_leaves_the_kept_set_untouched(self):
        # (plants ss10-kept-on-no-change, ss11-kept-before-sshd-t)
        # A bad set synced twice never overwrites the good set kept by the first sync.
        self.put_old()
        self.step_ok()
        self.age_kept()
        before = self.kept_snapshot()
        self.forget_calls()
        self.step_ok()
        self.assertEqual(self.kept_snapshot(), before)

    def test_a_second_run_says_kept_earlier(self):
        # (plant ss10-kept-on-no-change)
        self.put_old()
        self.step_ok()
        self.assertEqual(self.step_ok(), self.lines(kept="kept earlier"))

    def test_a_second_run_still_changes_nothing_in_the_three_files(self):
        self.put_old()
        self.step_ok()
        self.age_kept()
        before = self.tree(self.ssh_dir)
        self.step_ok()
        self.assertEqual(self.tree(self.ssh_dir), before)

    def test_a_run_that_changes_one_file_replaces_the_set_whole_with_the_files_from_before(self):
        # After a first run on a bare root the set held only `absent`, naming all three; a staged 51
        # that differs now replaces it whole: the three files as the first run installed them, and
        # an empty absent.
        self.step_ok()
        first = {n: self.read(self.path_of(n)) for n in SSHD_NAMES}
        with open(os.path.join(self.system, SSHD_LOGINS), "ab") as fh:
            fh.write(b"# A later change\n")
        self.age_kept()
        self.assertEqual(self.step_ok(), self.lines(kept="kept now"))
        want = dict(first)
        want["absent"] = b""
        self.assertEqual(self.kept_files(), want)

    def test_a_run_that_changes_one_file_says_kept_now(self):
        self.put_installed()
        self.put_kept({SSHD_PUB: b"a\n"}, absent=[SSHD_CA, SSHD_LOGINS])
        with open(os.path.join(self.system, SSHD_CA), "ab") as fh:
            fh.write(b"# A later change\n")
        self.assertEqual(self.step_ok(), self.lines(kept="kept now"))

    def test_a_run_that_changes_one_file_keeps_the_new_set_alone_in_the_folder(self):
        # (plant ss15-kept-not-replaced)
        # The older set is replaced, never added to: after a first run over older files and a second
        # that changes the CA file, the folder holds the three files and `absent` alone, each as the
        # first run installed it, and nothing of the older set or a folder of the new one.
        self.put_old()
        self.step_ok()
        first = {n: self.read(self.path_of(n)) for n in SSHD_NAMES}
        with open(os.path.join(self.system, SSHD_CA), "ab") as fh:
            fh.write(b"# A later change\n")
        self.step_ok()
        self.assertEqual(sorted(os.listdir(self.kept)), sorted(list(SSHD_NAMES) + ["absent"]))
        self.assertEqual({n: self.read(os.path.join(self.kept, n)) for n in SSHD_NAMES}, first)

    def test_a_run_on_a_root_that_has_the_staged_files_and_no_kept_set_says_none_kept_yet(self):
        # (plants ss10-kept-on-no-change, ss11-kept-before-sshd-t)
        # Nothing changed, so nothing is kept.
        self.put_installed()
        self.assertEqual(self.step_ok(), self.lines(kept="none kept yet"))
        self.assertFalse(os.path.exists(self.kept))

    def test_no_sshd_previous_new_is_left_after_a_run(self):
        self.put_old()
        self.step_ok()
        self.assertEqual(os.listdir(self.state), ["sshd-previous"])

    def test_no_sshd_previous_new_is_left_after_a_second_run(self):
        # (plant ss19-kept-old-left)
        self.put_old()
        self.step_ok()
        with open(os.path.join(self.system, SSHD_CA), "ab") as fh:
            fh.write(b"# A later change\n")
        self.step_ok()
        self.assertEqual(os.listdir(self.state), ["sshd-previous"])

    def test_a_run_that_replaces_a_set_leaves_no_old_and_no_new_folder(self):
        # (plant ss19-kept-old-left)
        # The old set is renamed aside to sshd-previous.old, the new one renamed in, and the old one
        # removed: neither sshd-previous.old nor sshd-previous.new is left beside the new set.
        self.put_old()
        self.step_ok()
        first = {n: self.read(self.path_of(n)) for n in SSHD_NAMES}
        with open(os.path.join(self.system, SSHD_CA), "ab") as fh:
            fh.write(b"# A later change\n")
        self.assertEqual(self.step_ok(), self.lines(kept="kept now"))
        self.assertFalse(os.path.lexists(self.kept + ".old"), "sshd-previous.old")
        self.assertFalse(os.path.lexists(self.kept + ".new"), "sshd-previous.new")
        want = dict(first)
        want["absent"] = b""
        self.assertEqual(self.kept_files(), want)

    def test_a_leftover_old_folder_is_gone_after_a_run_that_keeps_a_set(self):
        # (plant ss19-kept-old-left)
        # A crash after the new set came in leaves sshd-previous.old beside it; it is no kept set then, and a run that
        # keeps a set removes it, and the one it makes, and keeps the files it replaced.
        old = self.put_old()
        self.put_kept({SSHD_PUB: b"an earlier key\n"}, absent=[SSHD_CA, SSHD_LOGINS])
        leftover = self.kept + ".old"
        os.mkdir(leftover, 0o700)
        with open(os.path.join(leftover, "junk"), "wb") as fh:
            fh.write(b"left by a crash\n")
        self.assertEqual(self.step_ok(), self.lines(kept="kept now"))
        self.assertEqual(os.listdir(self.state), ["sshd-previous"])
        want = dict(old)
        want["absent"] = b""
        self.assertEqual(self.kept_files(), want)

    def test_a_failed_effective_check_leaves_no_folder_named_new(self):
        # The check fails before anything is kept (#0672): no set, no open change and no folder on its way is left.
        self.put_old()
        self.tc_with("permitrootlogin", "permitrootlogin yes")
        self.run_step()
        self.assertEqual(os.listdir(self.state), [])


class SshdInstanceConnect(SshdBase):
    """EC2 Instance Connect (H4): purged where installed, after the reload and every effective
    check."""

    def test_an_installed_package_is_purged_with_the_exact_call(self):
        # (plant ss03-purge-skipped)
        self.step_ok()
        self.assertIn(CALL_SSHD_PURGE, self.calls())

    def test_the_purge_is_called_once(self):
        # (plant ss03-purge-skipped)
        self.step_ok()
        self.assertEqual(self.calls().count(CALL_SSHD_PURGE), 1)

    def test_the_status_is_read_with_the_exact_dpkg_query_call(self):
        self.step_ok()
        self.assertEqual([c for c in self.calls() if c[0] == "dpkg-query"], [CALL_SSHD_DPKG])

    def test_a_purge_prints_the_purged_line_and_no_other_instance_connect_line(self):
        out = self.step_ok()
        self.assertEqual([ln for ln in out if "EC2 Instance Connect" in ln], [SSHD_IC_PURGED])

    def test_the_purge_is_silenced_and_reads_no_standard_input(self):
        # The stand-in prints on both streams; the case gives the run a regular file for its
        # standard input, which the purge MUST NOT keep.
        stdin_file = os.path.join(self.root, "stdin-file")
        with open(stdin_file, "w") as fh:
            fh.write("a line a prompt would read\n")
        with open(stdin_file) as fh:
            code, out, err = self.run_step(stdin=fh)
        self.assertEqual((code, err), (0, ""))
        self.assertNotIn("Reading package lists", out)
        self.assertEqual(self.read(os.path.join(self.stubs, "apt-stdin")), b"/dev/null\n")

    def test_the_purge_is_not_wrapped_in_a_timeout(self):
        # D121: a package step MUST NOT be killed.
        self.step_ok()
        self.assertNotIn("timeout", [c[0] for c in self.calls()])

    def test_the_purge_comes_after_the_reload_and_every_effective_check(self):
        self.step_ok()
        calls = self.calls()
        last_check = max(i for i, c in enumerate(calls) if c == CALL_SSHD_TC)
        self.assertGreater(calls.index(CALL_SSHD_PURGE), last_check)
        self.assertGreater(calls.index(CALL_SSHD_PURGE), calls.index(CALL_SSHD_RESTART))

    def test_a_failed_sshd_t_never_reaches_the_purge_or_the_package_reading(self):
        self.set_sshd_t_exit(1)
        self.run_step()
        self.assertEqual([c for c in self.calls() if c[0] in ("apt-get", "dpkg-query")], [])

    def test_a_failed_effective_check_never_reaches_the_purge(self):
        self.tc_with("permitrootlogin", "permitrootlogin yes")
        self.run_step()
        self.assertEqual([c for c in self.calls() if c[0] in ("apt-get", "dpkg-query")], [])

    def test_a_package_that_is_not_known_calls_no_apt_get_and_says_already_gone(self):
        # (plant ss04-purge-when-absent)
        # dpkg-query fails with a message on stderr, which the step silences, and its failure reads
        # as empty.
        self.set_dpkg(None)
        code, out, err = self.run_step()
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(out.splitlines(), self.lines(ic=SSHD_IC_GONE))
        self.assertEqual(self.main_calls(), [*SSHD_CHANGE_CALLS, CALL_SSHD_TC, CALL_SSHD_DPKG, CALL_SSHD_EXEC])

    def test_a_package_with_status_not_installed_calls_no_apt_get_and_says_already_gone(self):
        # (plant ss04-purge-when-absent)
        self.set_dpkg("unknown ok not-installed")
        code, out, err = self.run_step()
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(out.splitlines(), self.lines(ic=SSHD_IC_GONE))
        self.assertNotIn("apt-get", [c[0] for c in self.calls()])

    def test_an_empty_status_calls_no_apt_get_and_says_already_gone(self):
        # (plant ss04-purge-when-absent)
        self.set_dpkg("")
        code, out, err = self.run_step()
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(out.splitlines(), self.lines(ic=SSHD_IC_GONE))
        self.assertNotIn("apt-get", [c[0] for c in self.calls()])

    def test_a_package_whose_configuration_files_remain_is_purged(self):
        # (plant ss03-purge-skipped)
        # `deinstall ok config-files` does not end in not-installed.
        self.set_dpkg("deinstall ok config-files")
        out = self.step_ok()
        self.assertIn(CALL_SSHD_PURGE, self.calls())
        self.assertIn(SSHD_IC_PURGED, out)

    def test_a_purge_that_exits_100_warns_on_stderr_and_leaves_the_exit_status_0(self):
        self.set_purge_exit(100)
        code, _out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (0, [sshd_purge_warning(100)]))

    def test_a_failed_purge_prints_no_purged_line_and_every_other_line(self):
        self.set_purge_exit(100)
        _code, out, _err = self.run_step()
        want = self.lines()
        want.remove(SSHD_IC_PURGED)
        self.assertEqual(out.splitlines(), want)

    def test_a_failed_purge_puts_the_warning_in_the_warnings_file(self):
        # Through warn(), so the file holds what stderr got.
        self.set_purge_exit(100)
        self.run_step()
        self.assertEqual(self.warnings_text(), (sshd_purge_warning(100) + "\n").encode())

    def test_the_warning_names_the_exit_status_it_got(self):
        self.set_purge_exit(7)
        code, _out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (0, [sshd_purge_warning(7)]))

    def test_a_failed_purge_does_not_skip_the_unit_check(self):
        # The reading of the unit follows the warning.
        self.set_purge_exit(100)
        self.run_step()
        self.assertIn(CALL_SSHD_EXEC, self.calls())

    def test_a_clean_run_leaves_the_warnings_file_empty(self):
        self.step_ok()
        self.assertEqual(self.warnings_text(), b"")


class SshdExecStart(SshdBase):
    """The sshd that ssh.service starts (H5): its ExecStart holds exactly one entry, whose argv is
    `/usr/sbin/sshd -D $SSHD_OPTS`; an option there is one sshd -T cannot see."""

    def test_the_unit_is_read_with_the_exact_systemctl_call(self):
        self.step_ok()
        self.assertIn(CALL_SSHD_EXEC, self.calls())

    def test_the_healthy_unit_prints_the_closing_line(self):
        self.assertEqual(self.step_ok()[-1], SSHD_L_G)

    def test_instance_connects_form_fails_when_the_purge_succeeded(self):
        # (plant ss05-execstart-takes-o)
        self.set_exec(SSHD_EXEC_EIC)
        code, out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (1, [sshd_exec_refused(SSHD_ARGV_EIC)]))
        self.assertNotIn(SSHD_L_G, out.splitlines())

    def test_an_extra_option_after_dash_D_fails(self):
        # (plants ss05-execstart-takes-o, ss14-execstart-fail-restores)
        argv = "/usr/sbin/sshd -D -o Foo=bar $SSHD_OPTS"
        self.set_exec(sshd_exec_text(argv))
        code, out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (1, [sshd_exec_refused(argv)]))
        self.assertNotIn(SSHD_L_G, out.splitlines())

    def test_an_argv_without_sshd_opts_fails(self):
        # (plant ss14-execstart-fail-restores)
        # Exactly `/usr/sbin/sshd -D $SSHD_OPTS`.
        argv = "/usr/sbin/sshd -D"
        self.set_exec(sshd_exec_text(argv))
        code, _out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (1, [sshd_exec_refused(argv)]))

    def test_an_argv_with_a_different_path_fails(self):
        # (plant ss14-execstart-fail-restores)
        argv = "/opt/sshd -D $SSHD_OPTS"
        self.set_exec(sshd_exec_text(argv))
        code, _out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (1, [sshd_exec_refused(argv)]))

    def test_two_entries_fail(self):
        # A second ExecStart= line, as a drop-in adds, shows as a second { ... } entry; the case
        # does not ask which message, only that the step refuses it in the message's form.
        self.set_exec(SSHD_EXEC_PLAIN + "\n" + sshd_exec_text("/usr/sbin/sshd -D -o Foo=bar $SSHD_OPTS"))
        code, out, err = self.run_step()
        self.assertEqual(code, 1)
        # The contract names no argv for two entries, so the message's two ends are held, and the
        # text between them MAY span lines.
        self.assertTrue(err.startswith("install.sh: ssh.service starts sshd as '"), err)
        self.assertTrue(
            err.endswith("', not '/usr/sbin/sshd -D $SSHD_OPTS'; an option there is one sshd -T cannot see\n"), err
        )
        self.assertNotIn(SSHD_L_G, out.splitlines())

    def test_two_entries_on_one_line_fail(self):
        # systemd prints `ExecStart={ ... } { ... }` entries separated by a line each; a reader that
        # takes every argv on a line MUST still refuse two.
        self.set_exec(SSHD_EXEC_PLAIN + " " + SSHD_EXEC_PLAIN)
        code, out, _err = self.run_step()
        self.assertEqual(code, 1)
        self.assertNotIn(SSHD_L_G, out.splitlines())

    def test_an_empty_answer_fails(self):
        # No entry is not exactly one.
        self.set_exec("")
        code, out, _err = self.run_step()
        self.assertEqual(code, 1)
        self.assertNotIn(SSHD_L_G, out.splitlines())

    def test_the_failed_unit_check_is_after_the_purge(self):
        # The purge is step f, the unit step g.
        self.set_exec(SSHD_EXEC_EIC)
        self.run_step()
        calls = self.calls()
        self.assertLess(calls.index(CALL_SSHD_PURGE), calls.index(CALL_SSHD_EXEC))


class SshdSeam(SshdBase):
    """The seam (D63; box/tests alone): AGENTSPACE_INSTALL_ONLY=sshd runs the step alone."""

    def test_nothing_but_the_sshd_step_runs(self):
        # (plant ss03-purge-skipped)
        # No other step's Installed: line, no CA check message, and no call of any program of
        # another step.
        code, out, err = self.run_step()
        self.assertEqual((code, err, out.splitlines()), (0, "", self.lines()))
        self.assertEqual(sorted({c[0] for c in self.calls()}), ["apt-get", "dpkg-query", "sshd", "systemctl"])

    def test_nothing_is_written_outside_the_root_and_the_warnings_file(self):
        # The working directory, the home, the temp folder and the staged folder are as they were.
        def snap():
            return {d: self.tree(d) for d in (self.cwd, self.home, self.tmp, self.system)}

        before = snap()
        self.put_old()
        self.step_ok()
        self.assertEqual(snap(), before)

    def test_the_warnings_file_is_emptied_first(self):
        with open(self.warnings, "wb") as fh:
            fh.write(b"stale\n")
        self.set_sshd_t_exit(1)
        self.run_step()
        self.assertEqual(self.warnings_text(), b"")

    def test_an_unknown_value_is_refused_and_the_list_names_sshd(self):
        code, out, err = self.run_step(only="ssh")
        self.assertEqual((code, out, err.splitlines()), (1, "", [SSHD_ONLY_REFUSED]))
        self.assertEqual(self.calls(), [])

    def test_a_refused_value_touches_nothing_in_the_root(self):
        before = self.tree(self.sroot)
        self.run_step(only="sshdx")
        self.assertEqual(self.tree(self.sroot), before)

    def test_the_tree_holds_the_installed_files_the_kept_set_and_the_listener_title_alone(self):
        # Under the root: the three files, the restore program, the kept set (only `absent` on a
        # bare root), the lock and the listener's title.
        self.step_ok()
        found = sorted(
            os.path.relpath(os.path.join(d, f), self.sroot) for d, _, files in os.walk(self.sroot) for f in files
        )
        self.assertEqual(
            found,
            sorted(
                [
                    os.path.join("etc", "ssh", SSHD_PUB),
                    os.path.join("etc", "ssh", "sshd_config.d", SSHD_CA),
                    os.path.join("etc", "ssh", "sshd_config.d", SSHD_LOGINS),
                    os.path.join("usr", "local", "sbin", "agentspace-sshd-restore"),
                    os.path.join("var", "lib", "agentspace", "sshd-previous", "absent"),
                    os.path.join("proc", SSHD_PID, "cmdline"),
                    os.path.join("run", "agentspace-sshd.lock"),
                ]
            ),
        )


class SshdListener(SshdBase):
    """The running sshd (contract 2g; the architect's ruling 2): its title is read after the purge's
    restart. `systemctl show -p MainPID --value ssh.service` gives the pid, `$R/proc/<pid>/cmdline`
    (NULs read as spaces, trailing blanks dropped) MUST start `sshd: `, and the text between that
    and ` [listener]` MUST be exactly `/usr/sbin/sshd -D`, or EC2 Instance Connect's own form when the
    purge warned, which then prints its own closing line."""

    def test_the_pid_is_read_after_the_unit(self):
        # The pid is read once, after the unit's ExecStart.
        self.step_ok()
        calls = self.calls()
        self.assertEqual(calls.count(CALL_SSHD_PID), 1)
        self.assertGreater(calls.index(CALL_SSHD_PID), calls.index(CALL_SSHD_EXEC))

    def test_a_listener_started_with_an_option_fails_with_the_listener_message(self):
        # (plant ss13-no-listener-check)
        # An option on the running sshd's command line fails with the listener's message alone.
        self.set_title("sshd: /usr/sbin/sshd -D -o Foo=bar [listener] 0 of 10-100 startups")
        code, out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (1, [sshd_listener_refused("/usr/sbin/sshd -D -o Foo=bar")]))
        self.assertNotIn(SSHD_L_G, out.splitlines())

    def test_the_title_of_the_pid_systemctl_names_is_the_one_read(self):
        # (plant ss13-no-listener-check)
        # Another pid whose title is bad, while 4242's is good.
        self.stub_file("mainpid", "4343\n")
        self.set_title("sshd: /usr/sbin/sshd -D -o Foo=bar [listener] 0 of 10-100 startups", "4343")
        code, _out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (1, [sshd_listener_refused("/usr/sbin/sshd -D -o Foo=bar")]))

    def test_a_listener_that_is_exactly_dash_D_passes_with_a_different_count_of_startups(self):
        # Only the text before ` [listener]` counts.
        self.set_title("sshd: /usr/sbin/sshd -D [listener] 3 of 10-100 startups")
        self.assertEqual(self.step_ok(), self.lines())

    def test_a_purge_that_warned_lets_instance_connects_own_form_pass_in_both_places(self):
        # Step f warned, so the form EC2 Instance Connect starts sshd with is the one the unit and
        # the running sshd may show; its title has no $SSHD_OPTS.
        self.set_purge_exit(100)
        self.set_exec(SSHD_EXEC_EIC)
        self.set_title("sshd: " + SSHD_ARGV_EIC.replace(" $SSHD_OPTS", "") + " [listener] 0 of 10-100 startups")
        code, out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (0, [sshd_purge_warning(100)]))
        self.assertEqual(out.splitlines()[-1], SSHD_L_G_EIC)

    def test_instance_connects_form_prints_its_closing_line_and_not_the_usual_one(self):
        # The purge warned and EC2 Instance Connect's own form passed both checks: "-D alone" is not
        # true, so the closing line says the sshd keeps its options until a later sync purges it.
        self.set_purge_exit(100)
        self.set_exec(SSHD_EXEC_EIC)
        self.set_title("sshd: " + SSHD_ARGV_EIC.replace(" $SSHD_OPTS", "") + " [listener] 0 of 10-100 startups")
        code, out, _err = self.run_step()
        want = self.lines(last=SSHD_L_G_EIC)
        want.remove(SSHD_IC_PURGED)
        self.assertEqual((code, out.splitlines()), (0, want))
        self.assertNotIn(SSHD_L_G, out.splitlines())

    def test_a_purge_that_warned_with_the_plain_form_running_prints_the_usual_closing_line(self):
        # The purge warned but the unit and the running sshd are the plain form: "-D alone" holds.
        self.set_purge_exit(100)
        code, out, err = self.run_step()
        want = self.lines()
        want.remove(SSHD_IC_PURGED)
        self.assertEqual((code, err.splitlines(), out.splitlines()), (0, [sshd_purge_warning(100)], want))
        self.assertNotIn(SSHD_L_G_EIC, out.splitlines())

    def test_a_purge_that_warned_does_not_pass_instance_connects_form_with_an_extra_option(self):
        # (plant ss05-execstart-takes-o)
        # Only its own form passes, not that form with an option added.
        self.set_purge_exit(100)
        argv = SSHD_ARGV_EIC.replace(" $SSHD_OPTS", " -o Foo=bar $SSHD_OPTS")
        self.set_exec(sshd_exec_text(argv))
        code, _out, err = self.run_step()
        self.assertEqual(code, 1)
        self.assertIn(sshd_exec_refused(argv), err.splitlines())

    def test_a_purge_that_warned_still_refuses_the_plain_form_with_an_option(self):
        # (plant ss05-execstart-takes-o)
        # A purge that warned does not loosen the plain form's check.
        self.set_purge_exit(100)
        argv = "/usr/sbin/sshd -D -o Foo=bar $SSHD_OPTS"
        self.set_exec(sshd_exec_text(argv))
        code, _out, err = self.run_step()
        self.assertEqual(code, 1)
        self.assertIn(sshd_exec_refused(argv), err.splitlines())


class SshdBadCheckRestore(SshdBase):
    """A failed sshd -T -C check after the reload (contract 2e; the architect's ruling 3): after the check's message, the
    restore program the step installed puts back the files from right before this run (sshd -t, then `systemctl
    reload-or-restart ssh.service`), its lines on stderr, then one line of install.sh's own, then exit 1. The kept set
    stays as it was before the run, since it is written only once every check has passed (#0672). A run that changed no
    sshd file puts nothing back and says so. An sshd -T -C that exits non-zero fails the same way. A failed ExecStart
    or listener check restores nothing."""

    def good_run_then_bad_staged_allowusers(self):
        """A first, healthy run over older files; then the staged 51 says `AllowUsers daemon`, which
        the stand-in's sshd -t passes, and -T -C reports `allowusers daemon`. Returns the three files
        as the first run installed them, bytes and mode."""
        self.put_old()
        self.step_ok()
        good = {n: (self.read(self.path_of(n)), stat.S_IMODE(os.stat(self.path_of(n)).st_mode)) for n in SSHD_NAMES}
        staged = os.path.join(self.system, SSHD_LOGINS)
        text = self.read(staged)
        self.assertEqual(text.count(b"\nAllowUsers ubuntu\n"), 1)
        with open(staged, "wb") as fh:
            fh.write(text.replace(b"\nAllowUsers ubuntu\n", b"\nAllowUsers daemon\n"))
        # The staged 51 now differs from the one installed, so the next run changes a file, the only
        # state whose failed check puts files back.
        self.assertNotEqual(self.read(staged), good[SSHD_LOGINS][0])
        self.tc_with("allowusers", "allowusers daemon")
        self.age_kept()
        self.forget_calls()
        return good

    def good_run_then_same_staged_files(self):
        """A first, healthy run over older files, which keeps them; the staged files are left as they
        are, so the next run changes no sshd file (`kept earlier`). Returns the kept set's snapshot."""
        self.put_old()
        self.assertEqual(self.step_ok(), self.lines(kept="kept now"))
        self.age_kept()
        self.forget_calls()
        return self.kept_snapshot()

    def fresh_tree(self):
        """Starts the sshd root and the stand-ins' state over, for a subTest of its own."""
        for d in (os.path.join(self.sroot, "etc"), os.path.join(self.sroot, "var"), os.path.join(self.sroot, "usr")):
            shutil.rmtree(d, ignore_errors=True)
        for d in (self.dropins, self.state, os.path.dirname(self.restore_path)):
            os.makedirs(d)
        shutil.copyfile(SSHD_LOGINS_CONF, os.path.join(self.system, SSHD_LOGINS))
        self.set_tc(SSHD_TC_HEALTHY)
        self.forget_calls()

    def root_files(self):
        return {
            n: (self.read(self.path_of(n)), stat.S_IMODE(os.stat(self.path_of(n)).st_mode))
            if os.path.exists(self.path_of(n))
            else None
            for n in SSHD_NAMES
        }

    def test_a_bad_allowusers_that_passes_sshd_t_is_undone_with_the_files_from_before_the_run(self):
        # (plants ss01-no-restore-on-bad-check, ss09-restore-no-reload, ss16-no-allowusers-check)
        # The second run's AllowUsers check fails, and the restore puts the first run's files back and reloads. The kept
        # set is still the one that the first run kept.
        good = self.good_run_then_bad_staged_allowusers()
        kept = self.kept_snapshot()
        code, out, err = self.run_step()
        self.assertEqual(code, 1, "exit code")
        self.assertEqual(
            err.splitlines(), [sshd_reports("allowusers daemon ", SSHD_LOGINS), SSHD_RESTORED, SSHD_PUT_BACK]
        )
        self.assertEqual(out, "")
        self.assertEqual((self.kept_snapshot(), os.listdir(self.state)), (kept, ["sshd-previous"]))
        self.assertEqual(self.root_files(), good)
        self.assertEqual(self.main_calls(), [*SSHD_CHANGE_CALLS, CALL_SSHD_TC, *SSHD_BACK_CALLS])
        self.assertEqual([c[0] for c in self.calls() if c[0] in ("apt-get", "dpkg-query")], [])

    def test_each_of_the_other_three_checks_also_puts_the_files_back(self):
        # (plant ss01-no-restore-on-bad-check)
        # The CA check, the keepalive check and the AcceptEnv check, each in a fresh tree.
        cases = [
            (
                ("permitrootlogin", "permitrootlogin yes"),
                sshd_reports("permitrootlogin yes trustedusercakeys /etc/ssh/agentspace_ca.pub ", SSHD_CA),
            ),
            (
                ("clientaliveinterval", "clientaliveinterval 300"),
                sshd_reports(
                    "clientalivecountmax 5 clientaliveinterval 300 logingracetime 30 "
                    "persourcepenaltyexemptlist 127.0.0.1 ",
                    SSHD_LOGINS,
                ),
            ),
            (
                ("acceptenv", "acceptenv LANG"),
                (
                    "install.sh: sshd does not list AcceptEnv "
                    "AGENTSPACE_NO_PROOF; another setting overrides 51-agentspace-logins.conf"
                ),
            ),
        ]
        for (key, line), message in cases:
            with self.subTest(key=key):
                self.fresh_tree()
                good = self.good_run_then_bad_staged_allowusers()
                self.tc_with(key, line)
                code, _out, err = self.run_step()
                self.assertEqual((code, err.splitlines()), (1, [message, SSHD_RESTORED, SSHD_PUT_BACK]))
                self.assertEqual(self.root_files(), good)
                self.assertEqual(self.calls().count(CALL_SSHD_RESTART), 2, "the change, and the way back")

    def test_a_failed_check_on_a_run_that_changed_no_file_puts_nothing_back(self):
        # (plant ss17-restore-on-no-change)
        # D1: a kept set is there, but this run changed none of the three files, so they are not the
        # change; a check broken by something else (here a foreign AllowUsers) MUST NOT put back the
        # older set, which could undo a CA rotation.
        kept = self.good_run_then_same_staged_files()
        found = self.root_files()
        self.tc_with("allowusers", "allowusers daemon")
        code, out, err = self.run_step()
        self.assertEqual((code, out), (1, ""))
        self.assertEqual(err.splitlines(), [sshd_reports("allowusers daemon ", SSHD_LOGINS), SSHD_NO_CHANGE])
        self.assertEqual(self.main_calls(), [*SSHD_NO_CHANGE_CALLS, CALL_SSHD_TC])
        self.assertEqual(self.root_files(), found)
        self.assertEqual(self.kept_snapshot(), kept)

    def test_a_failed_check_after_a_ca_rotation_leaves_the_rotated_key_and_the_kept_set(self):
        # (plant ss17-restore-on-no-change)
        # The architect's ruling on D1, its scenario exactly: a first run installs CA key A; a
        # second run rotates it to key B, which keeps the set holding A; a third run changes no file
        # and its check fails (a foreign AllowUsers). Set A MUST NOT be put back: key B stays in
        # place, and the kept set and the three files are unchanged.
        self.put_old()
        self.step_ok()
        key_a = self.read(self.path_of(SSHD_PUB))
        keys = os.path.join(self.root, "keys-b")
        os.mkdir(keys)
        subprocess.run(
            ["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", os.path.join(keys, "throwaway")],
            check=True,
            stdin=subprocess.DEVNULL,
            env={"PATH": "/usr/bin:/bin", "HOME": self.home},
        )
        shutil.copyfile(os.path.join(keys, "throwaway.pub"), self.staged_pub)
        key_b = self.staged(SSHD_PUB)
        self.assertNotEqual(key_a, key_b)
        self.step_ok()
        self.assertEqual(self.read(self.path_of(SSHD_PUB)), key_b)
        self.assertEqual(self.kept_files()[SSHD_PUB], key_a, "the rotation keeps set A")
        self.age_kept()
        kept = self.kept_snapshot()
        found = self.root_files()
        self.tc_with("allowusers", "allowusers daemon")
        self.forget_calls()
        code, out, err = self.run_step()
        self.assertEqual((code, out), (1, ""))
        self.assertEqual(err.splitlines(), [sshd_reports("allowusers daemon ", SSHD_LOGINS), SSHD_NO_CHANGE])
        self.assertEqual(self.main_calls(), [*SSHD_NO_CHANGE_CALLS, CALL_SSHD_TC])
        self.assertEqual(self.read(self.path_of(SSHD_PUB)), key_b, "the rotated key stays")
        self.assertEqual(self.root_files(), found)
        self.assertEqual(self.kept_snapshot(), kept)

    def test_a_failing_sshd_T_C_on_a_run_that_changed_files_puts_them_back(self):
        # (plant ss18-tc-exit-silent)
        # D2: sshd -T -C exits 3; set -e alone would end the step silently after the reload. It
        # fails with its exit status, and this run changed a file, so the files from before it come back.
        good = self.good_run_then_bad_staged_allowusers()
        self.set_tc(SSHD_TC_HEALTHY)
        self.set_sshd_tc_exit(3)
        code, out, err = self.run_step()
        self.assertEqual((code, out), (1, ""))
        self.assertEqual(err.splitlines(), [sshd_tc_exited(3), SSHD_RESTORED, SSHD_PUT_BACK])
        self.assertEqual(self.root_files(), good)
        self.assertEqual(self.main_calls(), [*SSHD_CHANGE_CALLS, CALL_SSHD_TC, *SSHD_BACK_CALLS])
        self.assertEqual([c[0] for c in self.calls() if c[0] in ("apt-get", "dpkg-query")], [])

    def test_a_failing_sshd_T_C_on_a_run_that_changed_no_file_puts_nothing_back(self):
        # (plants ss18-tc-exit-silent, ss17-restore-on-no-change)
        # D2 with D1: the same exit after a run that changed no sshd file says so and restores nothing.
        kept = self.good_run_then_same_staged_files()
        found = self.root_files()
        self.set_sshd_tc_exit(3)
        code, out, err = self.run_step()
        self.assertEqual((code, out), (1, ""))
        self.assertEqual(err.splitlines(), [sshd_tc_exited(3), SSHD_NO_CHANGE])
        self.assertEqual(self.main_calls(), [*SSHD_NO_CHANGE_CALLS, CALL_SSHD_TC])
        self.assertEqual(self.root_files(), found)
        self.assertEqual(self.kept_snapshot(), kept)

    def test_a_failing_sshd_T_C_with_no_kept_set_puts_nothing_back(self):
        # (plant ss18-tc-exit-silent)
        # The host has the staged files already, so this run changes none.
        self.put_installed()
        self.set_sshd_tc_exit(3)
        code, out, err = self.run_step()
        self.assertEqual((code, out, err.splitlines()), (1, "", [sshd_tc_exited(3), SSHD_NO_CHANGE]))
        self.assertEqual(self.main_calls(), [*SSHD_NO_CHANGE_CALLS, CALL_SSHD_TC])
        self.assertFalse(os.path.exists(self.kept))

    def test_no_kept_set_puts_nothing_back_and_says_so(self):
        # (plant ss10-kept-on-no-change)
        # The root already has the staged files and no kept set, so this run changes and keeps
        # nothing, and the failed check puts nothing back: no restore and no second reload.
        self.put_installed()
        self.tc_with("allowusers", "allowusers daemon")
        code, out, err = self.run_step()
        self.assertEqual(
            (code, out, err.splitlines()), (1, "", [sshd_reports("allowusers daemon ", SSHD_LOGINS), SSHD_NO_CHANGE])
        )
        self.assertEqual(self.main_calls(), [*SSHD_NO_CHANGE_CALLS, CALL_SSHD_TC])
        self.assertFalse(os.path.exists(self.kept))
        for name in SSHD_NAMES:
            self.assertEqual(self.read(self.path_of(name)), self.staged(name), name)

    def test_a_kept_folder_with_no_absent_file_is_never_put_back(self):
        # Contract 2e: a kept set is the folder with its `absent` file. The root holds the staged
        # files, so this run keeps nothing, and the folder there holds a file but no `absent`.
        self.put_installed()
        self.put_kept({SSHD_LOGINS: b"older logins\n"})
        os.remove(os.path.join(self.kept, "absent"))
        self.tc_with("allowusers", "allowusers daemon")
        code, _out, err = self.run_step()
        self.assertEqual(
            (code, err.splitlines()), (1, [sshd_reports("allowusers daemon ", SSHD_LOGINS), SSHD_NO_CHANGE])
        )
        self.assertEqual(self.main_calls(), [*SSHD_NO_CHANGE_CALLS, CALL_SSHD_TC])
        self.assertEqual(self.read(self.path_of(SSHD_LOGINS)), self.staged(SSHD_LOGINS))

    def test_a_restore_that_fails_says_so_and_exits_1(self):
        # (plants ss01-no-restore-on-bad-check, ss08-restore-reload-bad-t)
        # The restore's own sshd -t, the third and the fourth of the run, refuses the files from before the run and the
        # kept set: the files from before the run stay, ssh.service is reloaded with them, and install.sh says that it failed.
        good = self.good_run_then_bad_staged_allowusers()
        kept = self.kept_snapshot()
        for call in (3, 4):
            self.set_sshd_t_exit(1, call=call)
        code, out, err = self.run_step()
        self.assertEqual((code, out), (1, ""))
        self.assertEqual(
            err.splitlines(),
            [sshd_reports("allowusers daemon ", SSHD_LOGINS), SSHD_BOTH_REJECTED, SSHD_RESTORE_FAILED],
        )
        restore = [CALL_SSHD_T, CALL_SSHD_T, CALL_SSHD_RESET, CALL_SSHD_RESTART]
        self.assertEqual(self.main_calls(), [*SSHD_CHANGE_CALLS, CALL_SSHD_TC, *restore])
        self.assertEqual((self.root_files(), self.kept_snapshot()), (good, kept))

    def test_files_from_before_that_sshd_refuses_give_way_to_the_kept_set(self):
        # The third sshd -t of the run refuses the files from right before it, and the kept set is good.
        self.good_run_then_bad_staged_allowusers()
        kept = self.kept_files()
        self.set_sshd_t_exit(1, call=3)
        code, _out, err = self.run_step()
        self.assertEqual(code, 1)
        self.assertEqual(
            err.splitlines(),
            [sshd_reports("allowusers daemon ", SSHD_LOGINS), SSHD_RESTORED_KEPT, SSHD_PUT_BACK],
        )
        self.assertEqual({n: self.read(self.path_of(n)) for n in SSHD_NAMES}, {n: kept[n] for n in SSHD_NAMES})

    def test_a_failed_execstart_check_restores_nothing_and_leaves_the_new_files(self):
        # (plants ss05-execstart-takes-o, ss14-execstart-fail-restores)
        # Ruling 2: the files are not at fault, so no restore runs, though a kept set is there.
        self.put_old()
        argv = "/usr/sbin/sshd -D -o Foo=bar $SSHD_OPTS"
        self.set_exec(sshd_exec_text(argv))
        code, _out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (1, [sshd_exec_refused(argv)]))
        self.assertTrue(os.path.isfile(os.path.join(self.kept, "absent")))
        self.assertEqual(self.calls()[:5], [*SSHD_CHANGE_CALLS, CALL_SSHD_TC])
        self.assertEqual(self.calls().count(CALL_SSHD_RESTART), 1)
        self.assertEqual(self.calls().count(CALL_SSHD_T), 2)
        for name in SSHD_NAMES:
            self.assertEqual(self.read(self.path_of(name)), self.staged(name), name)

    def test_a_failed_listener_check_restores_nothing_and_leaves_the_new_files(self):
        # (plant ss13-no-listener-check)
        # Ruling 2, for the running sshd's title.
        self.put_old()
        self.set_title("sshd: /usr/sbin/sshd -D -o Foo=bar [listener] 0 of 10-100 startups")
        code, _out, err = self.run_step()
        self.assertEqual((code, err.splitlines()), (1, [sshd_listener_refused("/usr/sbin/sshd -D -o Foo=bar")]))
        self.assertEqual(self.calls()[:5], [*SSHD_CHANGE_CALLS, CALL_SSHD_TC])
        self.assertEqual(self.calls().count(CALL_SSHD_RESTART), 1)
        self.assertEqual(self.calls().count(CALL_SSHD_T), 2)
        for name in SSHD_NAMES:
            self.assertEqual(self.read(self.path_of(name)), self.staged(name), name)


class SshdOpenChange(SshdBase):
    """What a run finds that an earlier one left (#0672): an open change, or the files and the program of main's form."""

    def setUp(self):
        super().setUp()
        self.open = os.path.join(self.state, "sshd-open")

    def put_open(self):
        """A change that was cut off half way: the CA key is new, 50 is old and 51, which was missing, is new. Returns what
        the kept set MUST be once a run has passed."""
        old = self.put_old((SSHD_PUB, SSHD_CA))
        os.mkdir(self.open, 0o700)
        for name, data in {**old, "absent": (SSHD_LOGINS + "\n").encode()}.items():
            with open(os.path.join(self.open, name), "wb") as fh:
                fh.write(data)
        for name in (SSHD_PUB, SSHD_LOGINS):
            with open(self.path_of(name), "wb") as fh:
                fh.write(b"half of a change\n")
        return {**old, "absent": (SSHD_LOGINS + "\n").encode()}

    def kept_set(self):
        return {n: data for n, data in self.kept_files().items() if n in (*SSHD_NAMES, "absent")}

    def live(self):
        return {n: self.read(self.path_of(n)) for n in SSHD_NAMES if os.path.exists(self.path_of(n))}

    def test_an_open_change_is_settled_and_its_files_become_the_kept_set(self):
        want = self.put_open()
        self.assertEqual(self.step_ok(), self.lines(kept="kept now"))
        self.assertEqual((self.kept_set(), os.listdir(self.state)), (want, ["sshd-previous"]))
        self.assertEqual(self.live(), {n: self.staged(n) for n in SSHD_NAMES})

    def test_an_open_change_and_a_failed_check_end_with_the_files_from_before_both(self):
        want = self.put_open()
        self.tc_with("allowusers", "allowusers daemon")
        err = self.step_fails(sshd_reports("allowusers daemon ", SSHD_LOGINS))
        self.assertEqual(err[1:], [SSHD_RESTORED, SSHD_PUT_BACK])
        del want["absent"]
        self.assertEqual((self.live(), os.listdir(self.state)), (want, []))

    def test_an_open_change_back_to_the_staged_files_keeps_nothing(self):
        # The files from before the cut are the staged ones, so once they are back nothing is left to change.
        self.put_installed()
        os.mkdir(self.open, 0o700)
        for name in SSHD_NAMES:
            shutil.copyfile(self.path_of(name), os.path.join(self.open, name))
        with open(os.path.join(self.open, "absent"), "w"):
            pass
        os.remove(self.path_of(SSHD_CA))
        self.assertEqual(self.step_ok(), self.lines(kept="none kept yet"))
        self.assertEqual((self.live(), os.listdir(self.state)), ({n: self.staged(n) for n in SSHD_NAMES}, []))

    def test_a_host_of_main_gets_the_new_program_first_and_a_new_kept_set(self):
        # Main's program is at its place, and its kept set is there with no mark in it.
        with open(self.restore_path, "w") as fh:
            fh.write("#!/bin/bash\necho main has one of its own >&2\nexit 9\n")
        os.chmod(self.restore_path, 0o755)
        old = self.put_old()
        self.put_kept({SSHD_PUB: b"older still\n"}, absent=[SSHD_CA, SSHD_LOGINS])
        self.assertEqual(self.step_ok(), self.lines(kept="kept now"))
        self.assertEqual(self.read(self.restore_path), self.read(os.path.join(self.system, "agentspace-sshd-restore")))
        self.assertEqual((self.kept_set(), os.listdir(self.state)), ({**old, "absent": b""}, ["sshd-previous"]))

    def test_a_kept_set_of_main_that_is_a_mix_never_goes_live_on_a_failed_check(self):
        # Main's program could keep a mix that sshd refuses. The files from right before the run come back, not that.
        old = self.put_old()
        self.put_kept({SSHD_PUB: b"of one run\n", SSHD_CA: b"of another\n"})
        kept = self.kept_snapshot()
        self.tc_with("allowusers", "allowusers daemon")
        err = self.step_fails(sshd_reports("allowusers daemon ", SSHD_LOGINS))
        self.assertEqual(err[1:], [SSHD_RESTORED, SSHD_PUT_BACK])
        self.assertEqual((self.live(), self.kept_snapshot()), (old, kept))

    def test_files_that_sshd_refused_are_replaced_and_never_kept(self):
        # The run's first sshd -t is of the files that are there.
        self.put_old()
        self.put_kept({SSHD_PUB: b"a good one\n"}, absent=[SSHD_CA, SSHD_LOGINS])
        kept = self.kept_snapshot()
        self.set_sshd_t_exit(1, call=1)
        code, out, err = self.run_step()
        self.assertEqual((code, out.splitlines()), (0, self.lines(kept="kept earlier")))
        self.assertEqual(
            err,
            "agentspace-sshd-restore: the files that this change replaced are not kept: sshd -t refused them, one is empty, or a restore had replaced them\n",
        )
        self.assertEqual((self.live(), self.kept_snapshot()), ({n: self.staged(n) for n in SSHD_NAMES}, kept))

    def test_a_wrong_mode_of_an_unchanged_file_is_put_right_and_the_kept_set_stays(self):
        self.put_installed()
        os.chmod(self.path_of(SSHD_LOGINS), 0o600)
        self.put_kept({SSHD_PUB: b"a good one\n"}, absent=[SSHD_CA, SSHD_LOGINS])
        kept = self.kept_snapshot()
        self.assertEqual(self.step_ok(), self.lines(kept="kept earlier"))
        self.assertEqual(stat.S_IMODE(os.stat(self.path_of(SSHD_LOGINS)).st_mode), 0o644)
        self.assertEqual((self.kept_snapshot(), os.listdir(self.state)), (kept, ["sshd-previous"]))

    def test_a_host_whose_ssh_service_is_down_gets_the_folder_that_sshd_needs(self):
        os.rmdir(os.path.join(self.sroot, "run", "sshd"))
        self.assertEqual(self.step_ok(), self.lines())


class SshdLock(SshdBase):
    """The step holds /run/agentspace-sshd.lock from before its change until the change has ended (#0672)."""

    def setUp(self):
        super().setUp()
        self.lock = os.path.join(self.sroot, "run", "agentspace-sshd.lock")

    def lock_is_free(self):
        with open(self.lock) as fh:
            try:
                fcntl.flock(fh, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                return False
        return True

    def test_a_lock_that_another_process_has_ends_the_step_with_its_id_and_no_change(self):
        # The stand-in gives up at once, as flock does after its 60 seconds.
        self.put_program("flock", SSHD_HEAD + 'record flock "$@"\nexit 1\n')
        with open(self.lock, "w") as fh:
            fh.write("%d\n" % os.getpid())
        self.put_old()
        before = self.tree(self.ssh_dir)
        code, out, err = self.run_step()
        self.assertEqual((code, out, err), (1, "", sshd_locked_by(os.getpid()) + "\n"))
        self.assertEqual((self.tree(self.ssh_dir), os.listdir(self.state)), (before, []))
        self.assertEqual(self.calls(), [("flock", "-w", "60", "9")])

    def test_the_lock_is_held_through_the_checks_and_neither_held_nor_given_on_after_them(self):
        # The stand-ins ask for the lock as another process would, and look for the descriptor that they were given.
        look = """
if /usr/bin/flock -n "$AGENTSPACE_SSHD_ROOT/run/agentspace-sshd.lock" true; then held=free; else held=held; fi
if [ -e /proc/$$/fd/9 ]; then given=given; else given=none; fi
echo "${0##*/} ${1-} $held $given" >>"$d/looks"
"""
        for name in ("sshd", "systemctl", "dpkg-query", "apt-get"):
            self.put_program(name, SSHD_HEAD + look + SSHD_STANDINS[name])
        self.step_ok()
        with open(os.path.join(self.stubs, "looks")) as fh:
            looks = [ln.split() for ln in fh]
        change = [ln for ln in looks if ln[0] == "sshd" or ln[1] in ("reset-failed", "reload-or-restart")]
        self.assertEqual((len(change), {ln[2] for ln in change}), (5, {"held"}))
        after = [ln for ln in looks if ln not in change]
        self.assertEqual([ln[:2] for ln in after][:2], [["dpkg-query", "-W"], ["apt-get", "purge"]])
        self.assertEqual({tuple(ln[2:]) for ln in after}, {("free", "none")})

    def test_the_lock_is_free_after_a_failed_run(self):
        self.tc_with("allowusers", "allowusers daemon")
        self.step_fails(sshd_reports("allowusers daemon ", SSHD_LOGINS))
        self.assertTrue(self.lock_is_free())
        self.set_sshd_t_exit(1)
        self.assertEqual(self.run_step()[0], 1)
        self.assertTrue(self.lock_is_free())

    def test_an_sshd_that_hangs_at_the_check_ends_it_and_the_files_come_back(self):
        old = self.put_old()
        body = SSHD_HEAD + SSHD_STANDINS["sshd"]
        self.put_program(
            "sshd", body.replace('case "${1-}" in\n', 'if [ "$1" = -T ]; then exec sleep 40; fi\ncase "${1-}" in\n')
        )
        started = time.monotonic()
        code, _out, said = self.run_step()
        self.assertLess(time.monotonic() - started, 9)
        # The timeout of GNU and the one of uutils end with different numbers.
        err = said.splitlines()
        self.assertIn((code, err[0]), [(1, sshd_tc_exited(n)) for n in (124, 137)])
        self.assertEqual(err[1:], [SSHD_RESTORED, SSHD_PUT_BACK])
        self.assertEqual({n: self.read(self.path_of(n)) for n in SSHD_NAMES}, old)


# The journal's step (E1.15-T02-S10, #0568; D209 X16). Every expectation is written from the story's
# contract, never from install.sh's code. The step is driven as a subprocess under
# AGENTSPACE_INSTALL_ONLY=journal and AGENTSPACE_JOURNAL_ROOT, which puts a throwaway folder before
# its one path. No case reads or writes the real /etc, restarts journald or deletes a journal entry.

JN_SYSTEM = os.path.join(REPO, "box", "system")
JN_CONF_NAME = "60-agentspace-journal.conf"
JN_STAGED = os.path.join(JN_SYSTEM, JN_CONF_NAME)
JN_CONF_BYTES = (
    b"# Installed by agentspace-operator sync (box/system/install.sh, D209 X16); every sync puts it back.\n"
    b"# The systemd journal takes 200 MiB at most; systemd's own default is 10% of the file system.\n"
    b"[Journal]\n"
    b"SystemMaxUse=200M\n"
)
JN_OLD_BYTES = b"[Journal]\nSystemMaxUse=2G\n"
JN_PATH_NAME = "/etc/systemd/journald.conf.d/60-agentspace-journal.conf"
JN_INSTALLED = "Installed: the systemd journal takes 200 MiB at most (installed)"
JN_THERE = "Installed: the systemd journal takes 200 MiB at most (already there)"

JN_RESTART = [
    ("timeout", "-k", "10", "60", "systemctl", "restart", "systemd-journald.service"),
    ("systemctl", "restart", "systemd-journald.service"),
]
JN_VACUUM = [
    ("timeout", "-k", "10", "60", "journalctl", "--rotate", "--vacuum-size=200M"),
    ("journalctl", "--rotate", "--vacuum-size=200M"),
]


def jn_warning(reason):
    return "install.sh: warning: the systemd journal's limit is not as pinned: %s" % reason


def jn_not_written(n):
    return jn_warning(
        "%s could not be written (install exited %d); the host is usable, and the next "
        "sync tries again" % (JN_PATH_NAME, n)
    )


def jn_not_replaced(n):
    return jn_warning(
        "%s could not be replaced (mv exited %d); the host is usable, and the next sync tries again" % (JN_PATH_NAME, n)
    )


def jn_not_restarted(n):
    return jn_warning(
        "systemctl restart systemd-journald.service exited %d; the file is in place, so "
        "the limit holds from the next boot" % n
    )


def jn_not_vacuumed(n):
    return jn_warning(
        "journalctl exited %d deleting the oldest entries; the limit holds, and journald "
        "deletes them itself as it writes" % n
    )


JN_STANDIN = r"""#!/bin/bash
d="$(cd "$(dirname "$0")" && pwd)"
name="${0##*/}"
real=@REAL@
# install.sh makes its warnings file before any step: that one call is passed on, not recorded.
if [ "$name" = install ] && [ "${@: -1}" = "$AGENTSPACE_INSTALL_WARNINGS" ]; then exec "$real" "$@"; fi
{ printf '%s' "$name"; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/calls"
[ "$(readlink /proc/$$/fd/0)" = /dev/null ] || printf '%s\n' "$name" >> "$d/stdin-not-null"
echo "noise from $name"
echo "noise from $name" >&2
case "$name" in
  timeout)
    # $4 is the program timeout was given, after -k 10 60; a case sets what timeout answers in its place.
    [ -e "$d/timeout-exits-$4" ] && exit "$(cat "$d/timeout-exits-$4")"
    if [ "$1" = -k ]; then shift 2; fi
    shift
    exec "$@" ;;
  install)
    # A failing install has written a part of its file first, as on a full disk.
    if [ -e "$d/install-exits" ]; then
      printf 'half a fi' > "${@: -1}"
      exit "$(cat "$d/install-exits")"
    fi
    exec "$real" "$@" ;;
  mv)
    [ -e "$d/mv-exits" ] && exit "$(cat "$d/mv-exits")"
    exec "$real" "$@" ;;
esac
[ -e "$d/$name-exits" ] && exit "$(cat "$d/$name-exits")"
exit 0
"""


class JournalBase(unittest.TestCase):
    """A throwaway tree: the script and the file it stages, the stand-ins, the journal root, a working
    directory, a home and a temp folder."""

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest("MUST NOT run as root: a step that left the seam would reach the real /etc")
        self.root = tempfile.mkdtemp(prefix="install-journal-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.warnings = throwaway_warnings(self)
        self.system = os.path.join(self.root, "system")
        self.stubs = os.path.join(self.root, "stubs")
        self.jroot = os.path.join(self.root, "jroot")
        self.cwd = os.path.join(self.root, "cwd")
        self.home = os.path.join(self.root, "home")
        self.tmp = os.path.join(self.root, "tmp")
        for d in (self.system, self.stubs, self.jroot, self.cwd, self.home, self.tmp):
            os.mkdir(d)
        self.script = os.path.join(self.system, "install.sh")
        shutil.copyfile(SCRIPT, self.script)
        self.staged_conf = os.path.join(self.system, JN_CONF_NAME)
        shutil.copyfile(JN_STAGED, self.staged_conf)
        for name in ("install", "mv", "timeout", "systemctl", "journalctl"):
            real = shutil.which(name, path="/usr/bin:/bin") if name in ("install", "mv") else None
            stand_in = os.path.join(self.stubs, name)
            with open(stand_in, "w") as fh:
                fh.write(JN_STANDIN.replace("@REAL@", shlex.quote(real or "/bin/false")))
            os.chmod(stand_in, 0o755)
        self.path = self.jroot + JN_PATH_NAME
        self.new = self.path + ".agentspace-new"

    def staged(self):
        with open(JN_STAGED, "rb") as fh:
            return fh.read()

    def read_bytes(self, path):
        with open(path, "rb") as fh:
            return fh.read()

    def mode(self, path):
        return stat.S_IMODE(os.lstat(path).st_mode)

    def put(self, path, data, mode=0o644):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as fh:
            fh.write(data)
        os.chmod(path, mode)

    def answer(self, name, code):
        with open(os.path.join(self.stubs, name), "w") as fh:
            fh.write("%d\n" % code)

    def forget(self, name):
        p = os.path.join(self.stubs, name)
        if os.path.exists(p):
            os.remove(p)

    def run_step(self, only="journal"):
        env = {
            "PATH": self.stubs + ":/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_ONLY": only,
            "AGENTSPACE_JOURNAL_ROOT": self.jroot,
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
        }
        # The script's own stdin holds a line, so a program the step starts without </dev/null shows.
        r = subprocess.run(
            ["bash", "-c", 'umask 077; exec bash "$0"', self.script],
            env=env,
            cwd=self.cwd,
            input=b"a line no program may be handed\n",
            capture_output=True,
            timeout=60,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def step(self):
        """Runs the step under the seam, which MUST exit 0 whatever the step did; its lines."""
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The seam's run MUST exit 0 whatever the step did")
        return out.splitlines(), err.splitlines()

    def calls(self):
        p = os.path.join(self.stubs, "calls")
        if not os.path.exists(p):
            return []
        with open(p) as fh:
            return [tuple(ln.rstrip("\n").split("\t")) for ln in fh if ln.strip()]

    def calls_after_the_file(self):
        """The calls less those that put the file in place."""
        return [c for c in self.calls() if c[0] not in ("install", "mv")]

    def fresh_calls(self):
        return (
            [("install", "-D", "-m", "0644", self.staged_conf, self.new), ("mv", "-fT", "--", self.new, self.path)]
            + JN_RESTART
            + JN_VACUUM
        )

    def entries(self):
        """Every file and symlink under the journal root, as paths from it."""
        rows = []
        for d, dirs, files in os.walk(self.jroot):
            rows += [os.path.relpath(os.path.join(d, f), self.jroot) for f in files]
            rows += [
                os.path.relpath(os.path.join(d, f), self.jroot) for f in dirs if os.path.islink(os.path.join(d, f))
            ]
        return sorted(rows)

    def identity(self, path):
        st = os.lstat(path)
        return st.st_ino, st.st_mtime_ns, st.st_size, stat.S_IMODE(st.st_mode)

    def read_warnings(self):
        with open(self.warnings, "rb") as fh:
            return fh.read().decode("utf-8", "replace")

    def assert_the_file_is_in_place(self):
        self.assertTrue(
            os.path.isfile(self.path) and not os.path.islink(self.path), "A regular file MUST be at the path"
        )
        self.assertEqual((self.read_bytes(self.path), self.mode(self.path)), (self.staged(), 0o644))
        self.assertFalse(os.path.lexists(self.new), "No .agentspace-new may be left")

    def assert_one_warning(self, warning):
        """One warning, on stderr and in the warnings file, no Installed: line and no new file."""
        self.assertEqual(self.step(), ([], [warning]))
        self.assertEqual(self.read_warnings(), warning + "\n")
        self.assertFalse(os.path.lexists(self.new), "No .agentspace-new may be left")


class JournalFresh(JournalBase):
    """A host without the file."""

    def test_a_new_file_is_written_with_the_pinned_bytes_and_mode_644(self):
        # (plant js01-limit-2g)
        self.assertEqual(self.step(), ([JN_INSTALLED], []))
        self.assertTrue(os.path.isfile(self.path) and not os.path.islink(self.path))
        self.assertEqual((self.read_bytes(self.path), self.mode(self.path)), (JN_CONF_BYTES, 0o644))
        self.assertEqual(self.entries(), [JN_PATH_NAME.lstrip("/")])

    def test_the_calls_are_the_write_the_rename_the_restart_and_the_vacuum(self):
        # (plants js02-no-restart, js03-no-vacuum, js06-half-file)
        self.step()
        self.assertEqual(self.calls(), self.fresh_calls())

    def test_no_program_is_handed_the_scripts_stdin_and_none_of_their_output_shows(self):
        self.assertEqual(self.step(), ([JN_INSTALLED], []))
        names = [c[0] for c in self.calls()]
        self.assertIn("install", names)
        self.assertIn("timeout", names)
        handed = os.path.join(self.stubs, "stdin-not-null")
        with open(handed if os.path.exists(handed) else os.devnull) as fh:
            self.assertEqual(fh.read().split(), [], "Every program MUST be started with stdin from /dev/null")

    def test_the_seam_writes_nothing_in_the_working_directory_home_or_warnings_file(self):
        self.step()
        self.assertEqual((os.listdir(self.cwd), os.listdir(self.home), self.read_warnings()), ([], [], ""))


class JournalAlreadyThere(JournalBase):
    """A second run starts nothing; a file that is not as pinned is put right."""

    def test_a_second_run_starts_nothing_and_prints_the_already_there_line(self):
        # (plant js04-always-restarts)
        self.step()
        os.utime(self.path, (1000000000, 1000000000))
        self.forget("calls")
        before = self.identity(self.path)
        self.assertEqual(self.step(), ([JN_THERE], []))
        self.assertEqual(self.calls(), [])
        self.assertEqual((self.identity(self.path), self.entries()), (before, [JN_PATH_NAME.lstrip("/")]))

    def test_a_changed_file_is_put_right(self):
        # (plants js02-no-restart, js03-no-vacuum, js06-half-file)
        self.put(self.path, JN_OLD_BYTES)
        self.assertEqual(self.step(), ([JN_INSTALLED], []))
        self.assert_the_file_is_in_place()
        self.assertEqual(self.calls(), self.fresh_calls())

    def test_a_file_with_another_mode_is_put_right(self):
        # (plants js02-no-restart, js03-no-vacuum, js06-half-file)
        for mode in (0o600, 0o664):
            self.put(self.path, self.staged(), mode)
            self.forget("calls")
            self.assertEqual(self.step(), ([JN_INSTALLED], []), oct(mode))
            self.assert_the_file_is_in_place()
            self.assertEqual(self.calls(), self.fresh_calls(), oct(mode))

    def test_a_symlink_at_the_path_is_replaced_and_its_target_left(self):
        # (plants js02-no-restart, js03-no-vacuum, js06-half-file)
        # The target holds the pinned bytes at mode 644, so only its being a link tells it apart.
        target = os.path.join(self.root, "target.conf")
        self.put(target, self.staged())
        os.utime(target, (1000000000, 1000000000))
        before = self.identity(target)
        os.makedirs(os.path.dirname(self.path))
        os.symlink(target, self.path)
        self.assertEqual(self.step(), ([JN_INSTALLED], []))
        self.assert_the_file_is_in_place()
        self.assertEqual((self.identity(target), self.read_bytes(target)), (before, self.staged()))
        self.assertEqual(self.calls(), self.fresh_calls())


class JournalFailures(JournalBase):
    """A failure is one warning, the step stops there, and the exit status stays 0 (P4)."""

    def test_an_install_that_fails_part_way_leaves_the_old_file_whole(self):
        # (plants js05-failure-ends-install, js06-half-file)
        self.put(self.path, JN_OLD_BYTES)
        self.answer("install-exits", 3)
        self.assert_one_warning(jn_not_written(3))
        self.assertEqual(self.read_bytes(self.path), JN_OLD_BYTES)
        self.assertEqual([c[0] for c in self.calls()], ["install"])

    def test_a_folder_that_cannot_be_made_is_the_real_installs_warning(self):
        # (plant js05-failure-ends-install)
        # The real install, not told to fail: a file is where the drop-in's folder belongs.
        self.put(os.path.dirname(self.path), b"a file where the folder belongs\n")
        self.assert_one_warning(jn_not_written(1))
        self.assertEqual(self.calls_after_the_file(), [])

    def test_a_mv_that_fails_is_one_warning_and_no_new_file_is_left(self):
        # (plants js05-failure-ends-install, js06-half-file)
        self.put(self.path, JN_OLD_BYTES)
        self.answer("mv-exits", 4)
        self.assert_one_warning(jn_not_replaced(4))
        self.assertEqual(self.read_bytes(self.path), JN_OLD_BYTES)
        self.assertEqual([c[0] for c in self.calls()], ["install", "mv"])

    def test_a_folder_at_the_path_is_refused_and_nothing_is_written_into_it(self):
        # (plants js05-failure-ends-install, js06-half-file)
        os.makedirs(self.path)
        self.assert_one_warning(jn_not_replaced(1))
        self.assertTrue(os.path.isdir(self.path))
        self.assertEqual((os.listdir(self.path), self.entries()), ([], []))
        self.assertEqual(self.calls_after_the_file(), [])

    def test_a_restart_that_fails_is_one_warning_with_the_file_in_place(self):
        # (plants js02-no-restart, js05-failure-ends-install)
        self.answer("systemctl-exits", 5)
        self.assert_one_warning(jn_not_restarted(5))
        self.assert_the_file_is_in_place()
        self.assertEqual(self.calls_after_the_file(), JN_RESTART)

    def test_a_restart_stopped_at_its_limit_is_the_same_warning(self):
        # (plants js02-no-restart, js05-failure-ends-install)
        for code in (124, 137):
            if os.path.exists(self.path):
                os.remove(self.path)
            self.forget("calls")
            self.answer("timeout-exits-systemctl", code)
            self.assert_one_warning(jn_not_restarted(code))
            self.assertEqual(self.calls_after_the_file(), JN_RESTART[:1])

    def test_a_vacuum_that_fails_is_one_warning_with_the_file_in_place(self):
        # (plants js03-no-vacuum, js05-failure-ends-install)
        self.answer("journalctl-exits", 2)
        self.assert_one_warning(jn_not_vacuumed(2))
        self.assert_the_file_is_in_place()
        self.assertEqual(self.calls_after_the_file()[-2:], JN_VACUUM)

    def test_a_vacuum_stopped_at_its_limit_is_the_same_warning(self):
        # (plants js03-no-vacuum, js05-failure-ends-install)
        for code in (124, 137):
            if os.path.exists(self.path):
                os.remove(self.path)
            self.forget("calls")
            self.answer("timeout-exits-journalctl", code)
            self.assert_one_warning(jn_not_vacuumed(code))
            self.assertEqual(self.calls_after_the_file()[-1:], JN_VACUUM[:1])

    def test_the_run_after_a_failed_write_tries_again(self):
        # (plant js05-failure-ends-install)
        self.answer("install-exits", 1)
        self.assertEqual(self.step(), ([], [jn_not_written(1)]))
        self.forget("install-exits")
        self.assertEqual(self.step(), ([JN_INSTALLED], []))
        self.assert_the_file_is_in_place()
        self.assertEqual(self.read_warnings(), "")

    def test_the_run_after_a_failed_rename_tries_again(self):
        # (plants js05-failure-ends-install, js06-half-file)
        self.answer("mv-exits", 1)
        self.assertEqual(self.step(), ([], [jn_not_replaced(1)]))
        self.forget("mv-exits")
        self.assertEqual(self.step(), ([JN_INSTALLED], []))
        self.assert_the_file_is_in_place()

    def test_the_run_after_a_failed_restart_finds_the_file_and_does_nothing(self):
        # (plants js02-no-restart, js04-always-restarts, js05-failure-ends-install)
        # A known limit, which operator.md gives: the file alone says what is left to do.
        self.answer("systemctl-exits", 1)
        self.assertEqual(self.step(), ([], [jn_not_restarted(1)]))
        self.forget("systemctl-exits")
        self.forget("calls")
        self.assertEqual(self.step(), ([JN_THERE], []))
        self.assertEqual(self.calls(), [])

    def test_the_run_after_a_failed_vacuum_finds_the_file_and_does_nothing(self):
        # (plants js03-no-vacuum, js04-always-restarts, js05-failure-ends-install)
        self.answer("journalctl-exits", 1)
        self.assertEqual(self.step(), ([], [jn_not_vacuumed(1)]))
        self.forget("journalctl-exits")
        self.forget("calls")
        self.assertEqual(self.step(), ([JN_THERE], []))
        self.assertEqual(self.calls(), [])


class JournalScript(unittest.TestCase):
    """The shipped file, install.sh's text and the operator's page, against D209 X16."""

    def test_the_shipped_file_holds_exactly_these_bytes(self):
        # (plant js01-limit-2g)
        with open(JN_STAGED, "rb") as fh:
            self.assertEqual(fh.read(), JN_CONF_BYTES)

    def test_the_limit_is_the_one_the_installed_lines_and_operator_md_say(self):
        # (plant js01-limit-2g)
        with open(JN_STAGED, encoding="utf-8") as fh:
            limits = re.findall(r"(?m)^SystemMaxUse=(\S*)$", fh.read())
        with open(OPERATOR_MD, encoding="utf-8") as fh:
            page = " ".join(fh.read().split())
        said_by_the_page = set(re.findall(r"systemd journal takes (\d+) MiB at most", page))
        said_by_the_script = set(re.findall(r"systemd journal takes (\d+) MiB at most \(", script_text()))
        self.assertEqual((said_by_the_page, said_by_the_script), ({"200"}, {"200"}))
        self.assertEqual(limits, ["200M"])

    def test_journal_step_is_called_right_after_disk_step(self):
        lines = script_text().split("\n")
        self.assertEqual((lines.count("disk_step"), lines.count("journal_step")), (1, 1))
        after = [ln for ln in lines[lines.index("disk_step") + 1 :] if ln.strip() and not ln.startswith("#")]
        self.assertEqual(after[0], "journal_step")
        self.assertEqual(
            script_text().count('if [ "$install_only" = journal ]; then\n  journal_step\n  exit 0\nfi\n'), 1
        )

    def test_the_step_is_run_so_its_failure_never_fails_the_install(self):
        # (plant js05-failure-ends-install)
        self.assertEqual(script_text().count("\njournal_step() { install_journal || true; }\n"), 1)

    def test_the_header_names_the_journal_seams_as_box_tests_alone(self):
        header = script_text().split("\nset -euo pipefail\n")[0]
        flat = " ".join(header.replace("#", " ").split())
        for want in ("AGENTSPACE_JOURNAL_ROOT", "AGENTSPACE_INSTALL_ONLY=journal", "for box/tests alone too (D63)"):
            self.assertIn(want, flat)

    def test_no_file_sync_installs_or_runs_sets_the_journal_seams(self):
        # D63. AGENTSPACE_INSTALL_ONLY is scanned for by the CloudWatch step's case too.
        names = ("AGENTSPACE_JOURNAL_ROOT", "AGENTSPACE_INSTALL_ONLY")
        files = seam_scan_files()
        self.assertIn(JN_STAGED, files)
        found = []
        for path in files:
            with open(path, encoding="utf-8", errors="replace") as fh:
                text = fh.read()
            found += [(os.path.relpath(path, REPO).replace(os.sep, "/"), n) for n in names if n in text]
        self.assertEqual(found, [])
        # install.sh reads them and sets neither.
        code = [ln for ln in script_text().split("\n") if not ln.lstrip().startswith("#")]
        self.assertEqual([ln for ln in code for n in names if n + "=" in ln and "echo " not in ln], [])

    def test_the_operator_embeds_the_file_and_lists_it_before_the_swap_conf(self):
        with open(os.path.join(REPO, "crates", "agentspace-platforms", "box_system.files")) as fh:
            names = [ln.strip() for ln in fh if ln.strip() and not ln.startswith("#")]
        self.assertEqual(names.count(JN_CONF_NAME), 1)
        self.assertEqual(names[names.index(JN_CONF_NAME) + 1], "60-agentspace-swap.conf")


if __name__ == "__main__":
    unittest.main()
