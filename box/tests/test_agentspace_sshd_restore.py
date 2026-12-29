r"""Tests for box/system/agentspace-sshd-restore (E1.10-T01-S02, card #0488; D181 H7).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux (WSL is enough), from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_sshd_restore.py

The program is driven as a subprocess and MUST NOT be imported. Its path comes from the
AGENTSPACE_SSHD_RESTORE environment variable, defaulting to ../system/agentspace-sshd-restore relative
to this file. Every expectation is written from the story's contract (its section 4) and from
docs/operator.md ("When sshd refuses every login"), never from the program's code.

The program puts back the sshd files that box/system/install.sh kept in
/var/lib/agentspace/sshd-previous when the last install changed one: each kept file byte for byte
with its mode, each name in `absent` removed, then `sshd -t`, then `systemctl reset-failed` and
`systemctl reload-or-restart` of ssh.service. If sshd -t refuses, every file is put back as it was before the run. The kept set is
left as it is, so a second run does the same again. Without the seam and not as root it refuses.

The seam (for box/tests alone, D63): AGENTSPACE_SSHD_ROOT names a folder put before each of the
program's paths, the three sshd files, the kept set and /run/sshd. Each test builds a throwaway tree: the sshd
root with etc/ssh/sshd_config.d, var/lib/agentspace and run/sshd, a stand-in folder first on PATH, a working
directory, a home and a temp folder. The stand-ins, sshd and systemctl, append one line per call to the
stand-in folder's `calls` file, its name and then each argument joined by a tab, and never call the
real program; sshd answers -t with an exit code a case sets, and with 255 when run/sshd is not there, as the
real one does; systemctl answers reload-or-restart with one, and refuses a start after too many until
reset-failed. The real /etc and ssh.service are never read or touched, the classes skip as root, and a
test MUST NOT print the values of the environment it builds.

Every test asserts the exit code, stdout, stderr and the calls. A plant a test is shown to fail on is
named in a comment of its body as `(plant ssNN-<name>)`, the form scripts\plant-verdict.ps1 reads,
by the reviewer who builds the plant; the numbers continue those of test_agentspace_install.py's sshd
classes.
"""

import os
import shutil
import stat
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
PROGRAM = os.environ.get(
    "AGENTSPACE_SSHD_RESTORE",
    os.path.join(HERE, os.pardir, "system", "agentspace-sshd-restore"),
)

PUB, CA, LOGINS = "agentspace_ca.pub", "50-agentspace-ca.conf", "51-agentspace-logins.conf"
NAMES = (PUB, CA, LOGINS)
CALL_T = ("sshd", "-t")
CALL_RESET = ("systemctl", "reset-failed", "ssh.service")
CALL_RESTART = ("systemctl", "reload-or-restart", "ssh.service")
NO_KEPT = "agentspace-sshd-restore: no sshd files are kept in /var/lib/agentspace/sshd-previous; nothing was changed"
NOT_ROOT = "agentspace-sshd-restore: run it as root, through Run Command or sudo"
NO_RUN_DIR = "agentspace-sshd-restore: the folder /run/sshd, which sshd needs, could not be made; nothing was changed"
T_REJECTED = (
    "agentspace-sshd-restore: sshd -t rejected the kept sshd files; put back the files that "
    "were there and did not reload ssh.service"
)
RESTORED = "Restored: the sshd files from before the last install that changed them; ssh.service reloaded"


NOT_WHOLE = "agentspace-sshd-restore: the kept set is not whole; what it holds is in place and ssh.service reloaded"


def says_nothing_of(name):
    return "agentspace-sshd-restore: %s is neither kept nor named in absent, so it stays as it is" % name


def systemctl_failed(rc):
    return "agentspace-sshd-restore: systemctl exited %d reloading ssh.service; the kept files are in place" % rc


STANDIN_HEAD = r"""#!/bin/bash
d="$(cd "$(dirname "$0")" && pwd)"
record() { { printf '%s' "$1"; shift; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/calls"; }
"""
STANDINS = {
    "sshd": r"""record sshd "$@"
if [ ! -d "$AGENTSPACE_SSHD_ROOT/run/sshd" ]; then echo "Missing privilege separation directory: /run/sshd" >&2; exit 255; fi
if [ "$*" = "-t" ]; then exit "$(cat "$d/sshd-t-exit")"; fi
echo "sshd: the stand-in takes -t alone" >&2
exit 2
""",
    "systemctl": r"""record systemctl "$@"
if [ "$*" = "reset-failed ssh.service" ]; then
  if [ -e "$d/reset-fails" ]; then exit 1; fi
  rm -f "$d/too-many-starts"
  exit 0
fi
if [ "$*" = "reload-or-restart ssh.service" ]; then
  if [ -e "$d/too-many-starts" ]; then exit 1; fi
  exit "$(cat "$d/restart-exit")"
fi
echo "systemctl: the stand-in takes reset-failed and reload-or-restart of ssh.service alone" >&2
exit 2
""",
}


class RestoreBase(unittest.TestCase):
    """A throwaway tree: the sshd root with its sshd_config.d and var/lib/agentspace, the stand-ins,
    a working directory, a home and a temp folder. It starts with the three sshd files as the last
    install left them, `current`, and a kept set of two older ones, the third named in `absent`."""

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest(
                "MUST NOT run as root: a program that left the seam would reach the real sshd files and ssh.service"
            )
        self.root = tempfile.mkdtemp(prefix="sshd-restore-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.stubs = os.path.join(self.root, "stubs")
        self.sroot = os.path.join(self.root, "sroot")
        self.cwd = os.path.join(self.root, "cwd")
        self.home = os.path.join(self.root, "home")
        self.tmp = os.path.join(self.root, "tmp")
        for d in (self.stubs, self.sroot, self.cwd, self.home, self.tmp):
            os.mkdir(d)
        self.ssh_dir = os.path.join(self.sroot, "etc", "ssh")
        self.dropins = os.path.join(self.ssh_dir, "sshd_config.d")
        self.state = os.path.join(self.sroot, "var", "lib", "agentspace")
        self.kept = os.path.join(self.state, "sshd-previous")
        # As it is while ssh.service runs. systemd takes it away when the service stops or fails.
        self.run_dir = os.path.join(self.sroot, "run", "sshd")
        for d in (self.dropins, self.state, self.run_dir):
            os.makedirs(d)
        for name, body in STANDINS.items():
            p = os.path.join(self.stubs, name)
            with open(p, "w") as fh:
                fh.write(STANDIN_HEAD + body)
            os.chmod(p, 0o755)
        self.stub_file("sshd-t-exit", "0\n")
        self.stub_file("restart-exit", "0\n")
        # The files the last install left, and the older ones it kept (a stray byte in each).
        self.current = {n: b"current " + n.encode() + b"\n\xff\x00\n" for n in NAMES}
        self.older = {PUB: b"older pub\n\xfe\n", CA: b"older ca\n\x00\x01\n"}
        for n in NAMES:
            self.write(self.path_of(n), self.current[n], 0o644)
        self.put_kept(self.older, absent=[LOGINS], modes={PUB: 0o600, CA: 0o640})

    # Scenario helpers.
    def stub_file(self, name, data=""):
        with open(os.path.join(self.stubs, name), "w") as fh:
            fh.write(data)

    def write(self, path, data, mode):
        with open(path, "wb") as fh:
            fh.write(data)
        os.chmod(path, mode)

    def path_of(self, name):
        return os.path.join(self.ssh_dir if name == PUB else self.dropins, name)

    def put_kept(self, files, absent, modes=None):
        os.makedirs(self.kept, exist_ok=True)
        for n, data in files.items():
            self.write(os.path.join(self.kept, n), data, (modes or {}).get(n, 0o644))
        self.write(os.path.join(self.kept, "absent"), "".join(n + "\n" for n in absent).encode(), 0o644)

    def read(self, path):
        with open(path, "rb") as fh:
            return fh.read()

    def files(self):
        """The three files of the root: bytes and mode, None for one that is not there."""
        out = {}
        for n in NAMES:
            p = self.path_of(n)
            out[n] = (self.read(p), stat.S_IMODE(os.lstat(p).st_mode)) if os.path.exists(p) else None
        return out

    def tree(self, folder):
        """Every file under the folder: its path from there, mode, inode, modification time, bytes."""
        rows = []
        for d, _, fs in os.walk(folder):
            for f in fs:
                p = os.path.join(d, f)
                s = os.lstat(p)
                rows.append(
                    (os.path.relpath(p, folder), stat.S_IMODE(s.st_mode), s.st_ino, s.st_mtime_ns, self.read(p))
                )
        return sorted(rows)

    def age_kept(self):
        for n in os.listdir(self.kept):
            os.utime(os.path.join(self.kept, n), (1000000000, 1000000000))

    def calls(self):
        p = os.path.join(self.stubs, "calls")
        if not os.path.exists(p):
            return []
        with open(p) as fh:
            return [tuple(ln.rstrip("\n").split("\t")) for ln in fh if ln.strip()]

    def run_program(self, seam=True):
        env = {
            "PATH": self.stubs + ":/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
        }
        if seam:
            env["AGENTSPACE_SSHD_ROOT"] = self.sroot
        r = subprocess.run(
            ["bash", PROGRAM],
            env=env,
            cwd=self.cwd,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")


class RestoreKept(RestoreBase):
    """A kept set: put back, then sshd -t, then reload-or-restart."""

    def test_the_kept_files_are_put_back_byte_for_byte_with_their_modes(self):
        # (plant ss07-restore-no-putback)
        code, _out, err = self.run_program()
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(self.files()[PUB], (self.older[PUB], 0o600))
        self.assertEqual(self.files()[CA], (self.older[CA], 0o640))

    def test_a_name_in_absent_is_removed(self):
        self.run_program()
        self.assertFalse(os.path.exists(self.path_of(LOGINS)))
        self.assertEqual(sorted(os.listdir(self.dropins)), [CA])

    def test_every_name_in_absent_is_removed_and_none_else(self):
        # (plant ss07-restore-no-putback)
        # The kept set has one file and two absent: both go.
        shutil.rmtree(self.kept)
        self.put_kept({PUB: self.older[PUB]}, absent=[CA, LOGINS])
        self.run_program()
        self.assertEqual((self.files()[CA], self.files()[LOGINS]), (None, None))
        self.assertEqual(self.files()[PUB][0], self.older[PUB])

    def test_sshd_t_is_called_and_then_reload_or_restart_and_nothing_else(self):
        # (plant ss09-restore-no-reload)
        self.run_program()
        self.assertEqual(self.calls(), [CALL_T, CALL_RESET, CALL_RESTART])

    def test_it_prints_the_restored_line_alone_and_exits_0(self):
        code, out, err = self.run_program()
        self.assertEqual((code, out.splitlines(), err), (0, [RESTORED], ""))

    def test_the_kept_set_is_left_as_it_is(self):
        self.age_kept()
        before = self.tree(self.kept)
        self.run_program()
        self.assertEqual(self.tree(self.kept), before)

    def test_a_second_run_does_the_same_as_the_first(self):
        # (plant ss09-restore-no-reload)
        # The kept set is not consumed: the files are put back again, the same calls are made again
        # and the same line is printed.
        self.age_kept()
        before = self.tree(self.kept)
        first = self.run_program()
        files = self.files()
        calls = self.calls()
        second = self.run_program()
        self.assertEqual(second, first)
        self.assertEqual(self.files(), files)
        self.assertEqual(self.calls(), calls + [CALL_T, CALL_RESET, CALL_RESTART])
        self.assertEqual(self.tree(self.kept), before)

    def test_a_second_run_puts_back_a_file_changed_after_the_first(self):
        # (plant ss07-restore-no-putback)
        # The set is still there to be put back, and again restores it.
        self.run_program()
        self.write(self.path_of(PUB), b"changed after the first run\n", 0o644)
        code, _out, err = self.run_program()
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(self.files()[PUB], (self.older[PUB], 0o600))

    def test_a_file_neither_kept_nor_absent_is_named_and_the_rest_is_put_back(self):
        # A kept set that was cut off (#0670): it MUST NOT say that it restored.
        self.put_kept({}, absent=[])
        code, out, err = self.run_program()
        self.assertEqual((code, out, err.splitlines()), (1, "", [says_nothing_of(LOGINS), NOT_WHOLE]))
        self.assertEqual(self.files()[PUB], (self.older[PUB], 0o600))
        self.assertEqual(self.files()[CA], (self.older[CA], 0o640))
        self.assertEqual(self.files()[LOGINS], (self.current[LOGINS], 0o644))
        self.assertEqual(self.calls(), [CALL_T, CALL_RESET, CALL_RESTART])

    def test_every_file_that_the_kept_set_says_nothing_of_is_named(self):
        shutil.rmtree(self.kept)
        self.put_kept({}, absent=[CA])
        code, out, err = self.run_program()
        self.assertEqual(
            (code, out, err.splitlines()), (1, "", [says_nothing_of(PUB), says_nothing_of(LOGINS), NOT_WHOLE])
        )
        self.assertIsNone(self.files()[CA])

    def test_a_kept_file_that_is_empty_is_named_and_not_put_back(self):
        # As a power cut soon after an install can leave it: the live CA's key MUST NOT be emptied.
        self.put_kept({PUB: b"", CA: b"", LOGINS: b""}, absent=[])
        code, out, err = self.run_program()
        self.assertEqual((code, out, err.splitlines()), (1, "", [says_nothing_of(n) for n in NAMES] + [NOT_WHOLE]))
        self.assertEqual({n: d for n, (d, _) in self.files().items()}, self.current)

    def test_a_set_that_is_not_whole_and_fails_the_test_puts_everything_back(self):
        self.put_kept({}, absent=[])
        self.stub_file("sshd-t-exit", "1\n")
        code, out, err = self.run_program()
        self.assertEqual((code, out, err.splitlines()), (1, "", [says_nothing_of(LOGINS), T_REJECTED]))
        self.assertEqual({n: d for n, (d, _) in self.files().items()}, self.current)

    def test_nothing_is_written_outside_the_root(self):
        # The working directory, the home and the temp folder stay empty.
        self.run_program()
        for d in (self.cwd, self.home, self.tmp):
            self.assertEqual(os.listdir(d), [], d)

    def test_no_file_of_the_root_is_new_beside_the_three_and_the_kept_set(self):
        # A saved copy of the current files is gone with the run.
        self.run_program()
        found = sorted(os.path.relpath(os.path.join(d, f), self.sroot) for d, _, fs in os.walk(self.sroot) for f in fs)
        self.assertEqual(
            found,
            sorted(
                [
                    os.path.join("etc", "ssh", PUB),
                    os.path.join("etc", "ssh", "sshd_config.d", CA),
                    os.path.join("var", "lib", "agentspace", "sshd-previous", PUB),
                    os.path.join("var", "lib", "agentspace", "sshd-previous", CA),
                    os.path.join("var", "lib", "agentspace", "sshd-previous", "absent"),
                ]
            ),
        )


class RestoreNoKeptSet(RestoreBase):
    """No kept set: the message, exit 1, nothing changed and nothing called."""

    def refused(self):
        before = self.files()
        code, out, err = self.run_program()
        self.assertEqual((code, out, err.splitlines()), (1, "", [NO_KEPT]))
        self.assertEqual(self.files(), before, "no file MAY change")
        self.assertEqual(self.calls(), [])

    def test_no_folder_at_all(self):
        shutil.rmtree(self.kept)
        self.refused()

    def test_a_folder_with_no_absent_file(self):
        # The kept files are there, `absent` is not: the set is not whole, so nothing is put back.
        os.remove(os.path.join(self.kept, "absent"))
        self.refused()

    def test_an_empty_folder(self):
        shutil.rmtree(self.kept)
        os.mkdir(self.kept)
        self.refused()


class RestoreSshdRefuses(RestoreBase):
    """sshd -t refuses the kept files: every file is back as it was before this run."""

    def test_every_file_is_put_back_as_it_was_with_its_mode_and_the_removed_one_returns(self):
        # (plant ss08-restore-reload-bad-t)
        # The file the kept set would have removed, 51, is back with its bytes.
        self.write(self.path_of(CA), b"current ca with a mode of its own\n", 0o600)
        before = self.files()
        self.stub_file("sshd-t-exit", "1\n")
        self.run_program()
        self.assertEqual(self.files(), before)
        self.assertEqual(before[LOGINS][0], self.current[LOGINS])

    def test_it_calls_no_systemctl_and_prints_its_message_and_exits_1(self):
        # (plant ss08-restore-reload-bad-t)
        self.stub_file("sshd-t-exit", "1\n")
        code, out, err = self.run_program()
        self.assertEqual((code, out, err.splitlines()), (1, "", [T_REJECTED]))
        self.assertEqual(self.calls(), [CALL_T])

    def test_a_file_that_was_missing_before_the_run_is_missing_after_it(self):
        # (plant ss08-restore-reload-bad-t)
        # The kept set holds a CA key the root does not have.
        os.remove(self.path_of(PUB))
        self.stub_file("sshd-t-exit", "1\n")
        self.run_program()
        self.assertIsNone(self.files()[PUB])

    def test_the_kept_set_is_left_as_it_is(self):
        self.age_kept()
        before = self.tree(self.kept)
        self.stub_file("sshd-t-exit", "1\n")
        self.run_program()
        self.assertEqual(self.tree(self.kept), before)


class RestoreSystemctlFails(RestoreBase):
    """systemctl reload-or-restart fails: the message, exit 1, the kept files in place."""

    def test_it_exits_1_with_the_status_in_the_message_and_leaves_the_kept_files_in_place(self):
        # (plants ss07-restore-no-putback, ss09-restore-no-reload)
        self.stub_file("restart-exit", "3\n")
        code, out, err = self.run_program()
        self.assertEqual((code, out, err.splitlines()), (1, "", [systemctl_failed(3)]))
        self.assertEqual(self.files()[PUB], (self.older[PUB], 0o600))
        self.assertEqual(self.files()[CA], (self.older[CA], 0o640))
        self.assertIsNone(self.files()[LOGINS])
        self.assertEqual(self.calls(), [CALL_T, CALL_RESET, CALL_RESTART])

    def test_the_message_names_the_status_it_got(self):
        # (plant ss09-restore-no-reload)
        self.stub_file("restart-exit", "5\n")
        code, _out, err = self.run_program()
        self.assertEqual((code, err.splitlines()), (1, [systemctl_failed(5)]))

    def test_it_prints_no_restored_line(self):
        # (plant ss09-restore-no-reload)
        self.stub_file("restart-exit", "3\n")
        _code, out, _err = self.run_program()
        self.assertNotIn("Restored:", out)


class RestoreServiceDown(RestoreBase):
    """ssh.service is down, which is what the program is there for: systemd has taken /run/sshd away, and MAY refuse a start
    after too many failed ones (#0672)."""

    def setUp(self):
        super().setUp()
        os.rmdir(self.run_dir)

    def test_the_folder_that_sshd_needs_is_made_again_and_the_files_are_restored(self):
        code, out, err = self.run_program()
        self.assertEqual((code, out.splitlines(), err), (0, [RESTORED], ""))
        self.assertEqual(self.files(), {PUB: (self.older[PUB], 0o600), CA: (self.older[CA], 0o640), LOGINS: None})
        self.assertEqual(stat.S_IMODE(os.lstat(self.run_dir).st_mode), 0o755)
        self.assertEqual(self.calls(), [CALL_T, CALL_RESET, CALL_RESTART])

    def test_a_folder_that_is_there_is_left_as_it_is(self):
        os.mkdir(self.run_dir, 0o700)
        self.run_program()
        self.assertEqual(stat.S_IMODE(os.lstat(self.run_dir).st_mode), 0o700)

    def test_a_folder_that_cannot_be_made_is_said_and_nothing_is_changed(self):
        self.write(self.run_dir, b"no folder", 0o644)
        before = self.tree(self.sroot)
        code, out, err = self.run_program()
        self.assertEqual((code, out, err.splitlines()[-1]), (1, "", NO_RUN_DIR))
        self.assertEqual((self.tree(self.sroot), self.calls()), (before, []))

    def test_a_start_that_systemd_would_refuse_after_too_many_is_made(self):
        self.stub_file("too-many-starts")
        code, out, err = self.run_program()
        self.assertEqual((code, out.splitlines(), err), (0, [RESTORED], ""))

    def test_a_reset_that_fails_ends_nothing(self):
        self.stub_file("reset-fails")
        code, out, err = self.run_program()
        self.assertEqual((code, out.splitlines(), err), (0, [RESTORED], ""))
        self.assertEqual(self.calls(), [CALL_T, CALL_RESET, CALL_RESTART])


class RestoreNotRoot(RestoreBase):
    """Without the seam, and not root: the root message, exit 1, nothing touched."""

    def test_it_refuses_with_the_root_message_before_anything_else(self):
        # The program MUST NOT get further than the check: run as ubuntu, with the seam unset, no
        # path under /etc is writable, so a program that went on would fail on another message and
        # the case with it.
        code, out, err = self.run_program(seam=False)
        self.assertEqual((code, out, err.splitlines()), (1, "", [NOT_ROOT]))
        self.assertEqual(self.calls(), [])
        self.assertEqual(self.files(), {n: (self.current[n], 0o644) for n in NAMES})
        self.assertEqual(sorted(os.listdir(self.kept)), sorted([PUB, CA, "absent"]))


if __name__ == "__main__":
    unittest.main()
