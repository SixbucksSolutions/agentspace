r"""Tests for box/system/agentspace-sshd-restore (E1.10-T01-S02, card #0488; D181 H7).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux (WSL is enough), from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_sshd_restore.py

The program is driven as a subprocess and MUST NOT be imported. Its path comes from the
AGENTSPACE_SSHD_RESTORE environment variable, defaulting to ../system/agentspace-sshd-restore relative
to this file. Every expectation is written from the story's contract (its section 4) and from
docs/operator.md ("When sshd refuses every login"), never from the program's code.

The program is the one that changes the three sshd files (#0672), and its header is the contract. With no argument it puts
back the files from before the last change: each kept file byte for byte with its mode, each name in `absent` removed,
then `sshd -t`, then `systemctl reset-failed` and `systemctl reload-or-restart` of ssh.service. If sshd -t refuses, every
file is put back as it was before the run. The kept set is left as it is, so a second run does the same again. While a
change is open, the folder sshd-open says what the files were, and any run puts those back first. `--change <set>` and
`--keep` are install.sh's. Without the seam and not as root it refuses.

The seam (for box/tests alone, D63): AGENTSPACE_SSHD_ROOT names a folder put before each of the
program's paths, the three sshd files, the kept set and /run/sshd. Each test builds a throwaway tree: the sshd
root with etc/ssh/sshd_config.d, var/lib/agentspace and run/sshd, a stand-in folder first on PATH, a working
directory, a home and a temp folder. The stand-ins, sshd and systemctl, append one line per call to the
stand-in folder's `calls` file, its name and then each argument joined by a tab, and never call the
real program; sshd answers -t with an exit code a case sets, for every call or for the nth alone, and with 255 when run/sshd is not there, as the
real one does; systemctl answers reload-or-restart with one, and refuses a start after too many until
reset-failed. The real /etc and ssh.service are never read or touched, the classes skip as root, and a
test MUST NOT print the values of the environment it builds.

Every test asserts the exit code, stdout, stderr and the calls. A plant a test is shown to fail on is
named in a comment of its body as `(plant ssNN-<name>)`, the form scripts\plant-verdict.ps1 reads,
by the reviewer who builds the plant; the numbers continue those of test_agentspace_install.py's sshd
classes.
"""

import fcntl
import os
import shutil
import stat
import subprocess
import tempfile
import time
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
SETTLED = (
    "Restored: the sshd files from right before the last change, which was cut off or failed; ssh.service reloaded"
)
USAGE = (
    "agentspace-sshd-restore: Usage: agentspace-sshd-restore, agentspace-sshd-restore --change <set> or "
    "agentspace-sshd-restore --keep"
)
NO_KEY = "agentspace-sshd-restore: agentspace_ca.pub holds no key, which counts as a refusal"
SETTLED_TAIL = "the files from right before the last change are back, and ssh.service is reloaded"
NEW_REJECTED = (
    "agentspace-sshd-restore: sshd -t rejected the new sshd files; put back the files that were there and did not reload "
    "ssh.service"
)
NOT_SAVED = "agentspace-sshd-restore: the sshd files that are there could not be saved first; nothing was changed"
OLD_REFUSED = "agentspace-sshd-restore: the files that this change replaced are not kept: sshd -t refused them, one is empty, or a restore had replaced them"
LOCK = os.path.join("run", "agentspace-sshd.lock")


NOT_WHOLE = "agentspace-sshd-restore: the kept set is not whole; what it holds is in place and ssh.service reloaded"


def says_nothing_of(name):
    return "agentspace-sshd-restore: %s is neither kept nor named in absent, so it stays as it is" % name


def one_file(name):
    return (
        "agentspace-sshd-restore: the disk has no room, so %s and its kept copy are one file, and an edit in place "
        "changes both; run this again once there is room" % name
    )


def locked_by(pid):
    return (
        "agentspace-sshd-restore: process %d has had the lock /run/agentspace-sshd.lock for 60 seconds; nothing was "
        "changed; look at it with: ps -fp %d, end it with kill -KILL if it hangs, and run this again" % (pid, pid)
    )


def systemctl_failed(rc):
    return "agentspace-sshd-restore: systemctl exited %d reloading ssh.service; the kept files are in place" % rc


STANDIN_HEAD = r"""#!/bin/bash
d="$(cd "$(dirname "$0")" && pwd)"
record() { { printf '%s' "$1"; shift; for a in "$@"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/calls"; }
"""
STANDINS = {
    # A key is looked at by the real one. Any other text passes for a key here, but not an empty file or one that says NOKEY.
    "ssh-keygen": r"""f=${@: -1}
if grep -qs '^ssh-ed25519 ' "$f"; then exec /usr/bin/ssh-keygen "$@"; fi
if [ ! -s "$f" ] || grep -qs NOKEY "$f"; then echo "$f is not a public key file." >&2; exit 255; fi
exit 0
""",
    "sshd": r"""record sshd "$@"
if [ ! -d "$AGENTSPACE_SSHD_ROOT/run/sshd" ]; then echo "Missing privilege separation directory: /run/sshd" >&2; exit 255; fi
if [ "$*" = "-t" ]; then
  n=$(grep -c -x -F "$(printf 'sshd\t-t')" "$d/calls")
  if [ -e "$d/sshd-t-exit-$n" ]; then exit "$(cat "$d/sshd-t-exit-$n")"; fi
  exit "$(cat "$d/sshd-t-exit")"
fi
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

    def put_set(self, folder, files, absent=(), modes=None):
        """Makes a set: a copy of each file that is there, and `absent`, which names the others."""
        os.makedirs(folder, exist_ok=True)
        for n, data in files.items():
            self.write(os.path.join(folder, n), data, (modes or {}).get(n, 0o644))
        self.write(os.path.join(folder, "absent"), "".join(n + "\n" for n in absent).encode(), 0o644)

    def put_kept(self, files, absent, modes=None):
        self.put_set(self.kept, files, absent, modes)

    def put_program(self, name, text):
        """A stand-in more, for one case."""
        p = os.path.join(self.stubs, name)
        with open(p, "w") as fh:
            fh.write(STANDIN_HEAD + text)
        os.chmod(p, 0o755)

    def set_of(self, folder):
        """What a set says: its files' bytes, and the names in `absent`."""
        files = {n: self.read(os.path.join(folder, n)) for n in NAMES if os.path.exists(os.path.join(folder, n))}
        return files, self.read(os.path.join(folder, "absent")).decode().split()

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

    def run_program(self, *args, seam=True, under=()):
        """Runs the program with the arguments, as the last words of the command `under` when there is one."""
        env = {
            "PATH": self.stubs + ":/usr/local/bin:/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
        }
        if seam:
            env["AGENTSPACE_SSHD_ROOT"] = self.sroot
        r = subprocess.run(
            [*under, "bash", PROGRAM, *args],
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

    def test_no_file_of_the_root_is_new_beside_the_three_the_kept_set_and_the_lock(self):
        # A saved copy of the current files is gone with the run.
        self.run_program()
        found = sorted(os.path.relpath(os.path.join(d, f), self.sroot) for d, _, fs in os.walk(self.sroot) for f in fs)
        self.assertEqual(
            found,
            sorted(
                [
                    os.path.join("etc", "ssh", PUB),
                    os.path.join("etc", "ssh", "sshd_config.d", CA),
                    LOCK,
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
        after = [row for row in self.tree(self.sroot) if row[0] != LOCK]
        self.assertEqual((after, self.calls()), (before, []))

    def test_a_start_that_systemd_would_refuse_after_too_many_is_made(self):
        self.stub_file("too-many-starts")
        code, out, err = self.run_program()
        self.assertEqual((code, out.splitlines(), err), (0, [RESTORED], ""))

    def test_a_reset_that_fails_ends_nothing(self):
        self.stub_file("reset-fails")
        code, out, err = self.run_program()
        self.assertEqual((code, out.splitlines(), err), (0, [RESTORED], ""))
        self.assertEqual(self.calls(), [CALL_T, CALL_RESET, CALL_RESTART])


class OpenBase(RestoreBase):
    """A change that is open: sshd-open says what the files were before it, and the live files are a mix."""

    def setUp(self):
        super().setUp()
        self.open = os.path.join(self.state, "sshd-open")
        self.staged = os.path.join(self.root, "staged")
        # From right before the change: 51 was missing.
        self.before = {PUB: b"before pub\n\xfd\n", CA: b"before ca\n"}
        self.was = {PUB: (self.before[PUB], 0o644), CA: (self.before[CA], 0o600), LOGINS: None}
        self.new = {n: b"new " + n.encode() + b"\n" for n in NAMES}
        self.put_set(self.staged, self.new)

    def put_open(self, mark=""):
        self.put_set(self.open, self.before, [LOGINS], {CA: 0o600})
        if mark:
            self.write(os.path.join(self.open, mark), b"", 0o644)

    def left(self):
        """What is in the state folder, and any file beside the three."""
        beside = [f for d in (self.ssh_dir, self.dropins) for f in os.listdir(d) if f not in (*NAMES, "sshd_config.d")]
        return sorted(os.listdir(self.state)) + beside


class RestoreSettles(OpenBase):
    """An open change was cut off or failed: either program puts exactly the files from before it back first (#0672)."""

    def test_a_restore_puts_back_the_files_from_right_before_and_ends_there(self):
        self.put_open()
        kept = self.tree(self.kept)
        code, out, err = self.run_program()
        self.assertEqual((code, out.splitlines(), err), (0, [SETTLED], ""))
        self.assertEqual((self.files(), self.tree(self.kept), self.left()), (self.was, kept, ["sshd-previous"]))
        self.assertEqual(self.calls(), [CALL_T, CALL_RESET, CALL_RESTART])

    def test_a_restore_whose_reload_fails_leaves_the_change_open_for_the_next(self):
        self.put_open()
        self.stub_file("restart-exit", "3\n")
        code, out, err = self.run_program()
        self.assertEqual((code, out), (1, ""))
        self.assertIn("ssh.service could not be reloaded; the files from right before the last change are back", err)
        self.assertEqual((self.files(), self.left()), (self.was, ["sshd-open", "sshd-previous"]))
        self.stub_file("restart-exit", "0\n")
        self.assertEqual(self.run_program()[:2], (0, SETTLED + "\n"))

    def test_a_change_saves_the_files_from_right_before_and_never_the_mix(self):
        self.put_open()
        self.assertEqual(self.run_program("--change", self.staged), (0, "", ""))
        self.assertEqual({n: d for n, (d, _) in self.files().items()}, self.new)
        self.assertEqual(self.set_of(self.open), (self.before, [LOGINS]))

    def test_a_change_that_sshd_refuses_ends_with_the_files_from_right_before(self):
        self.put_open()
        self.stub_file("sshd-t-exit-2", "1\n")
        # ssh.service may run with the files of the change that was cut off, so it is reloaded.
        said = NEW_REJECTED.replace("put back the files that were there and did not reload ssh.service", SETTLED_TAIL)
        self.assertEqual(self.run_program("--change", self.staged), (1, "", said + "\n"))
        self.assertEqual((self.files(), self.left()), (self.was, ["sshd-previous"]))
        self.assertEqual(self.calls(), [CALL_T, CALL_T, CALL_RESET, CALL_RESTART])

    def test_a_restore_that_was_cut_off_goes_on_to_the_kept_set(self):
        # The files from before it are the ones that somebody wanted to leave.
        self.put_open("restore")
        code, out, err = self.run_program()
        self.assertEqual((code, out.splitlines(), err), (0, [RESTORED], ""))
        self.assertEqual(self.files(), {PUB: (self.older[PUB], 0o600), CA: (self.older[CA], 0o640), LOGINS: None})
        self.assertEqual(self.left(), ["sshd-previous"])

    def test_files_from_before_that_sshd_refuses_give_way_to_the_kept_set(self):
        self.put_open()
        self.stub_file("sshd-t-exit-1", "1\n")
        code, out, err = self.run_program()
        self.assertEqual((code, out.splitlines(), err), (0, [RESTORED], ""))
        self.assertEqual(self.files()[PUB], (self.older[PUB], 0o600))
        self.assertEqual(self.calls(), [CALL_T, CALL_T, CALL_RESET, CALL_RESTART])

    def test_files_that_sshd_refuses_stay_when_none_is_kept_and_it_says_so(self):
        self.put_open()
        shutil.rmtree(self.kept)
        self.stub_file("sshd-t-exit", "1\n")
        code, out, err = self.run_program()
        said = NO_KEPT.replace("nothing was changed", SETTLED_TAIL)
        self.assertEqual((code, out, err.splitlines()), (1, "", [said]))
        self.assertEqual((self.files(), self.left()), (self.was, []))

    def test_a_folder_on_its_way_in_means_nothing_and_is_deleted(self):
        self.put_set(self.open + ".new", {PUB: b"half"})
        self.assertEqual(self.run_program()[:2], (0, RESTORED + "\n"))
        self.assertEqual((self.files()[PUB][0], self.left()), (self.older[PUB], ["sshd-previous"]))


class RestoreChange(OpenBase):
    """--change puts a set in place and leaves the change open, and --keep ends it (#0672)."""

    def test_a_change_leaves_the_files_from_before_as_the_open_change_and_the_kept_set_alone(self):
        os.remove(self.path_of(LOGINS))
        kept = self.tree(self.kept)
        self.assertEqual(self.run_program("--change", self.staged), (0, "", ""))
        self.assertEqual(self.files(), {n: (self.new[n], 0o644) for n in NAMES})
        self.assertEqual(self.set_of(self.open), ({n: self.current[n] for n in (PUB, CA)}, [LOGINS]))
        self.assertEqual(stat.S_IMODE(os.stat(self.open).st_mode), 0o700)
        self.assertEqual((self.tree(self.kept), self.left()), (kept, ["sshd-open", "sshd-previous"]))
        self.assertEqual(self.calls(), [CALL_T, CALL_T, CALL_RESET, CALL_RESTART])

    def test_keep_makes_the_open_change_the_kept_set(self):
        self.run_program("--change", self.staged)
        self.stub_file("calls")
        self.assertEqual(self.run_program("--keep"), (0, "kept now\n", ""))
        self.assertEqual((self.set_of(self.kept), self.left()), ((self.current, []), ["sshd-previous"]))
        self.assertEqual(self.calls(), [])

    def test_keep_with_no_open_change_changes_nothing(self):
        before = self.tree(self.state)
        self.assertEqual(self.run_program("--keep"), (0, "kept earlier\n", ""))
        self.assertEqual((self.tree(self.state), self.calls()), (before, []))
        shutil.rmtree(self.kept)
        self.assertEqual(self.run_program("--keep"), (0, "none kept yet\n", ""))
        self.assertEqual(self.left(), [])

    def test_files_that_sshd_refused_never_become_the_kept_set(self):
        # The first sshd -t is of the files that are there.
        self.stub_file("sshd-t-exit-1", "1\n")
        kept = self.tree(self.kept)
        self.assertEqual(self.run_program("--change", self.staged), (0, "", ""))
        self.assertEqual(self.run_program("--keep"), (0, "kept earlier\n", OLD_REFUSED + "\n"))
        self.assertEqual((self.tree(self.kept), self.left()), (kept, ["sshd-previous"]))
        self.assertEqual({n: d for n, (d, _) in self.files().items()}, self.new)

    def test_the_same_files_open_no_change_and_get_their_mode_right(self):
        for n in NAMES:
            self.write(self.path_of(n), self.new[n], 0o600)
        kept = self.tree(self.kept)
        self.assertEqual(self.run_program("--change", self.staged), (0, "", ""))
        self.assertEqual(self.files(), {n: (self.new[n], 0o644) for n in NAMES})
        self.assertEqual((self.tree(self.kept), self.left()), (kept, ["sshd-previous"]))

    def test_a_folder_that_is_no_set_is_refused(self):
        os.remove(os.path.join(self.staged, "absent"))
        before = self.files()
        said = "agentspace-sshd-restore: %s is not a set of sshd files; nothing was changed\n" % self.staged
        self.assertEqual(self.run_program("--change", self.staged), (1, "", said))
        self.assertEqual((self.files(), self.calls()), (before, []))

    def test_an_empty_file_comes_back_empty_and_is_never_kept(self):
        # A power cut can leave one, and sshd takes it.
        self.write(self.path_of(LOGINS), b"", 0o644)
        before, kept = self.files(), self.tree(self.kept)
        self.stub_file("sshd-t-exit-2", "1\n")
        self.assertEqual(self.run_program("--change", self.staged), (1, "", NEW_REJECTED + "\n"))
        self.assertEqual((self.files(), self.left()), (before, ["sshd-previous"]))
        self.assertEqual(self.run_program("--change", self.staged), (0, "", ""))
        self.assertEqual(self.run_program("--keep"), (0, "kept earlier\n", OLD_REFUSED + "\n"))
        self.assertEqual((self.tree(self.kept), self.left()), (kept, ["sshd-previous"]))

    def test_a_put_back_that_fails_after_a_failed_reload_does_not_say_that_the_files_are_back(self):
        self.put_program(
            "systemctl",
            'if [ "$1" = reload-or-restart ]; then chmod 555 "$AGENTSPACE_SSHD_ROOT/etc/ssh"; exit 1; fi\nexit 0\n',
        )
        self.addCleanup(os.chmod, self.ssh_dir, 0o755)
        code, out, err = self.run_program("--change", self.staged)
        self.assertEqual((code, out), (1, ""))
        self.assertIn("; not every file that was there is back: they are in", err.splitlines()[-1])
        self.assertNotIn("are back", err)
        self.assertEqual(self.left(), ["sshd-open", "sshd-previous"])

    def test_a_new_file_that_is_empty_is_refused(self):
        # sshd -t reads no key file, and an empty one refuses every certificate.
        before = self.files()
        for name in NAMES:
            with self.subTest(name):
                self.put_set(self.staged, {**self.new, name: b""})
                said = "agentspace-sshd-restore: the new %s is empty; nothing was changed\n" % name
                self.assertEqual(self.run_program("--change", self.staged), (1, "", said))
                self.assertEqual((self.files(), self.left()), (before, ["sshd-previous"]))

    def test_a_new_key_that_is_none_is_refused_and_the_old_one_comes_back(self):
        # sshd -t says nothing of it, and every certificate would be refused.
        before = self.files()
        self.put_set(self.staged, {**self.new, PUB: b"NOKEY\n"})
        self.assertEqual(self.run_program("--change", self.staged), (1, "", NO_KEY + "\n" + NEW_REJECTED + "\n"))
        self.assertEqual((self.files(), self.left()), (before, ["sshd-previous"]))

    def test_a_live_key_that_is_none_is_replaced_and_never_kept(self):
        self.write(self.path_of(PUB), b"NOKEY\n", 0o644)
        kept = self.tree(self.kept)
        self.assertEqual(self.run_program("--change", self.staged), (0, "", ""))
        self.assertEqual(self.run_program("--keep"), (0, "kept earlier\n", OLD_REFUSED + "\n"))
        self.assertEqual((self.tree(self.kept), self.left()), (kept, ["sshd-previous"]))

    def test_a_kept_key_that_is_none_is_not_put_in_place(self):
        self.write(os.path.join(self.kept, PUB), b"NOKEY\n", 0o600)
        before = self.files()
        self.assertEqual(self.run_program(), (1, "", NO_KEY + "\n" + T_REJECTED + "\n"))
        self.assertEqual((self.files(), self.left()), (before, ["sshd-previous"]))

    def test_an_open_change_that_is_not_whole_is_not_used(self):
        # Only a hand or a damaged disk can make one: it names no file as absent.
        self.put_set(self.open, {PUB: b"half"})
        os.remove(os.path.join(self.open, "absent"))
        said = "agentspace-sshd-restore: sshd-open is not whole, so it is not used\n"
        self.assertEqual(self.run_program(), (0, RESTORED + "\n", said))
        self.assertEqual((self.files()[PUB][0], self.left()), (self.older[PUB], ["sshd-previous"]))

    def test_a_change_that_cannot_be_ended_says_what_is_in_place(self):
        self.assertEqual(self.run_program("--change", self.staged), (0, "", ""))
        self.put_program("mv", 'echo "mv: refused" >&2\nexit 1\n')
        code, out, err = self.run_program("--keep")
        said = "the change could not be ended; the new files are in place, and the next run puts the ones from before it back"
        self.assertEqual((code, out, err.splitlines()[-1]), (1, "", "agentspace-sshd-restore: " + said))
        self.assertEqual(self.left(), ["sshd-open", "sshd-previous"])


class RestoreKeepCut(OpenBase):
    """--keep was cut off: before the new set came in, the old one is sshd-previous.old alone; after it, both are there."""

    def test_between_the_renames_the_kept_set_comes_back_and_the_change_is_settled(self):
        self.put_open()
        kept = self.set_of(self.kept)
        os.rename(self.kept, self.kept + ".old")
        self.assertEqual(self.run_program(), (0, SETTLED + "\n", ""))
        self.assertEqual((self.files(), self.set_of(self.kept), self.left()), (self.was, kept, ["sshd-previous"]))

    def test_between_the_renames_the_next_change_ends_with_the_files_from_right_before_kept(self):
        self.put_open()
        os.rename(self.kept, self.kept + ".old")
        self.assertEqual(self.run_program("--change", self.staged), (0, "", ""))
        self.assertEqual(self.run_program("--keep"), (0, "kept now\n", ""))
        self.assertEqual((self.set_of(self.kept), self.left()), ((self.before, [LOGINS]), ["sshd-previous"]))

    def test_after_the_renames_the_old_folder_is_deleted_and_the_new_kept_set_stays(self):
        for args in ((), ("--change", self.staged)):
            with self.subTest(args[:1]):
                self.put_set(self.kept + ".old", {PUB: b"too old\n"}, [CA, LOGINS])
                kept = self.tree(self.kept)
                self.assertEqual(self.run_program(*args)[::2], (0, ""))
                self.assertEqual(self.tree(self.kept), kept)
                self.assertNotIn("sshd-previous.old", self.left())


class RestoreLock(OpenBase):
    """One run at a time, by the lock /run/agentspace-sshd.lock."""

    def setUp(self):
        super().setUp()
        self.lock = os.path.join(self.sroot, LOCK)

    def test_a_lock_that_another_process_has_is_said_with_its_id_and_nothing_is_changed(self):
        # The stand-in gives up at once, as flock does after its 60 seconds.
        self.put_program("flock", 'record flock "$@"\nexit 1\n')
        self.write(self.lock, b"%d\n" % os.getpid(), 0o600)
        before = self.tree(self.sroot)
        for args in ((), ("--change", self.staged), ("--keep",)):
            with self.subTest(args[:1]):
                self.assertEqual(self.run_program(*args), (1, "", locked_by(os.getpid()) + "\n"))
        self.assertEqual((self.tree(self.sroot), set(self.calls())), (before, {("flock", "-w", "60", "9")}))

    def test_a_run_waits_for_the_lock_that_another_process_has(self):
        # The real flock, with a limit of 1 second in place of 60.
        self.put_program("flock", 'exec /usr/bin/flock -w 1 "${@: -1}"\n')
        with open(self.lock, "w") as fh:
            fcntl.flock(fh, fcntl.LOCK_EX)
            self.assertEqual(self.run_program()[0], 1)
            self.assertEqual(self.calls(), [])
        self.assertEqual(self.run_program()[0], 0)

    def test_a_run_that_is_given_the_lock_on_descriptor_9_does_not_wait_for_itself(self):
        self.put_program("flock", 'record flock "$@"\nexit 1\n')
        under = ("bash", "-c", 'exec 9>>"$0" && /usr/bin/flock -n 9 && "$@"', self.lock)
        self.assertEqual(self.run_program(under=under), (0, RESTORED + "\n", ""))
        self.assertEqual(self.calls(), [CALL_T, CALL_RESET, CALL_RESTART])

    def test_the_lock_is_free_after_every_end(self):
        for args, refused in (((), "0"), ((), "1"), (("--change", self.staged), "0"), (("--keep",), "0")):
            with self.subTest(args[:1], refused=refused):
                self.stub_file("sshd-t-exit", refused + "\n")
                self.run_program(*args)
                with open(self.lock) as fh:
                    fcntl.flock(fh, fcntl.LOCK_EX | fcntl.LOCK_NB)
        self.assertEqual(stat.S_IMODE(os.stat(self.lock).st_mode), 0o600)


class RestoreTimeLimits(RestoreBase):
    """A program that hangs is ended, so that the run ends by itself and frees the lock."""

    def test_an_sshd_that_hangs_is_a_refusal(self):
        self.put_program("sshd", 'record sshd "$@"\nexec sleep 40\n')
        before = self.files()
        started = time.monotonic()
        limit = "agentspace-sshd-restore: sshd -t did not end within 3 seconds, which counts as a refusal\n"
        self.assertEqual(self.run_program(), (1, "", limit + T_REJECTED + "\n"))
        self.assertLess(time.monotonic() - started, 9)
        self.assertEqual((self.files(), self.calls()), (before, [CALL_T]))

    def test_a_reset_that_hangs_ends_nothing(self):
        self.put_program(
            "systemctl", 'record systemctl "$@"\nif [ "$1" = reset-failed ]; then exec sleep 40; fi\nexit 0\n'
        )
        started = time.monotonic()
        self.assertEqual(self.run_program(), (0, RESTORED + "\n", ""))
        self.assertLess(time.monotonic() - started, 9)
        self.assertEqual(self.calls(), [CALL_T, CALL_RESET, CALL_RESTART])

    def test_a_reload_has_a_limit_of_10_seconds(self):
        # The stand-in ends that one call at once, as timeout does at its limit.
        self.put_program(
            "timeout",
            'if [ "$*" = "-s KILL 10 systemctl reload-or-restart ssh.service" ]; then exit 137; fi\n'
            'exec /usr/bin/timeout "$@"\n',
        )
        self.assertEqual(self.run_program(), (1, "", systemctl_failed(137) + "\n"))


class RestoreNoRoom(OpenBase):
    """A disk with no room: a file is put in place by a hard link, which needs none (#0672)."""

    def setUp(self):
        super().setUp()
        self.put_program("cp", 'echo "cp: No space left on device" >&2\nexit 1\n')

    def same_file(self, name):
        return os.path.samefile(self.path_of(name), os.path.join(self.kept, name))

    def test_a_restore_links_the_kept_files_and_says_so_and_the_next_with_room_copies_them(self):
        want = {PUB: (self.older[PUB], 0o600), CA: (self.older[CA], 0o640), LOGINS: None}
        for _ in range(2):
            code, out, err = self.run_program()
            self.assertEqual((code, out.splitlines(), err.splitlines()), (0, [RESTORED], [one_file(PUB), one_file(CA)]))
            self.assertEqual((self.files(), self.left()), (want, ["sshd-previous"]))
            self.assertTrue(self.same_file(PUB) and self.same_file(CA))
        os.remove(os.path.join(self.stubs, "cp"))
        self.assertEqual(self.run_program(), (0, RESTORED + "\n", ""))
        self.assertEqual((self.files(), self.left()), (want, ["sshd-previous"]))
        self.assertFalse(self.same_file(PUB) or self.same_file(CA))

    def test_an_open_change_is_settled(self):
        self.put_open()
        self.assertEqual(self.run_program(), (0, SETTLED + "\n", ""))
        self.assertEqual((self.files(), self.left()), (self.was, ["sshd-previous"]))

    def test_nothing_is_changed_when_the_files_cannot_be_linked_either(self):
        self.put_program("ln", 'echo "ln: Invalid cross-device link" >&2\nexit 1\n')
        before = self.files()
        for args in ((), ("--change", self.staged)):
            with self.subTest(args[:1]):
                code, out, err = self.run_program(*args)
                self.assertEqual((code, out, err.splitlines()[-1]), (1, "", NOT_SAVED))
                self.assertEqual(self.files(), before)


class RestoreArguments(RestoreBase):
    def test_a_wrong_argument_exits_2_and_touches_nothing(self):
        before = self.tree(self.sroot)
        for args in (("restore",), ("",), ("--help",), ("--change",), ("--keep", "x"), ("--change", "a", "b")):
            with self.subTest(args):
                self.assertEqual(self.run_program(*args), (2, "", USAGE + "\n"))
        self.assertEqual((self.tree(self.sroot), self.calls()), (before, []))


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
