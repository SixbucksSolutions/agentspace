"""Tests for box/system/agentspace-touch and box/system/sshrc (E1.05-T01-S02, card #0431; D153 F11, F12;
D156 T2, T9, T11).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_touch.py

Both programs are driven as subprocesses and MUST NOT be imported. Their paths come from
AGENTSPACE_TOUCH and AGENTSPACE_SSHRC, defaulting to ../system/agentspace-touch and
../system/sshrc relative to this file. Every expectation is written from the story's contract
(operator.md, "The proof of life") and from D153 and D156, never from the code. The proof file of
each case is a path in a throwaway folder, named by AGENTSPACE_ALIVE_FILE (D63), so the host's own
/var/lib/agentspace/alive is never read or written; a test MUST NOT print the values of the
environment it builds.

The proof stamp is the file's modification time. A case that needs a file's time to move sets it to
an hour ago first and reads it back with os.stat, so a stamp that did nothing is seen.
"""

import os
import shutil
import signal
import subprocess
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
TOUCH = os.environ.get("AGENTSPACE_TOUCH", os.path.join(HERE, os.pardir, "system", "agentspace-touch"))
SSHRC = os.environ.get("AGENTSPACE_SSHRC", os.path.join(HERE, os.pardir, "system", "sshrc"))
REPO = os.path.normpath(os.path.join(HERE, os.pardir, os.pardir))
SAFE_PATH = "/usr/local/bin:/usr/bin:/bin"
HOUR = 3600


def sigint_default():
    """Runs in each child before exec. A run through scripts/heavy-gate.sh, or any background job of a
    non-interactive shell, starts this suite with SIGINT ignored, and a program started with it ignored
    cannot take it back; the cases that send or raise SIGINT need it at its default."""
    signal.signal(signal.SIGINT, signal.SIG_DFL)


def argv_for(path):
    return [path] if os.access(path, os.X_OK) else ["bash", path]


class TouchBase(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="touch-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.alive = os.path.join(self.root, "alive")
        self.work = os.path.join(self.root, "work")
        os.mkdir(self.work)

    def old_alive(self, seconds_ago=HOUR):
        """The proof file, with some content, last modified `seconds_ago` seconds ago; returns that time."""
        with open(self.alive, "w") as fh:
            fh.write("proof\n")
        t = int(time.time()) - seconds_ago
        os.utime(self.alive, (t, t))
        return t

    def mtime_ns(self):
        return os.stat(self.alive).st_mtime_ns

    def env(self, **extra):
        env: dict[str, str | None] = {
            "PATH": SAFE_PATH,
            "HOME": self.root,
            "LC_ALL": "C",
            "AGENTSPACE_ALIVE_FILE": self.alive,
        }
        env.update(extra)
        return {k: v for k, v in env.items() if v is not None}

    def run_touch(self, *args, env=None, stdin=None, timeout=60):
        r = subprocess.run(
            argv_for(TOUCH) + list(args),
            env=env if env is not None else self.env(),
            input=stdin,
            capture_output=True,
            cwd=self.work,
            timeout=timeout,
            preexec_fn=sigint_default,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def assertStampedNow(self, before):
        """The proof file's time is now (within a minute either way), and is not `before`."""
        t = os.stat(self.alive).st_mtime
        self.assertNotEqual(int(t), before, "The proof file's time MUST have moved")
        self.assertLess(abs(t - time.time()), 60)


class TouchPlain(TouchBase):
    """The no-argument form: sets the proof file's modification time to now. Plants: T-NOSTAMP (the
    stamp removed), T-STDOUT (a line printed on stdout)."""

    def test_it_sets_the_modification_time_to_now_and_exits_0(self):
        before = self.old_alive()
        code, out, err = self.run_touch()
        self.assertEqual((code, out, err), (0, "", ""))
        self.assertStampedNow(before)

    def test_it_never_reads_or_writes_the_content(self):
        self.old_alive()
        self.run_touch()
        with open(self.alive) as fh:
            self.assertEqual(fh.read(), "proof\n")

    def test_it_prints_nothing_on_stdout_when_it_fails_too(self):
        # T9: sshrc runs it on every connection; a byte on stdout would corrupt scp and sftp.
        _code, out, _err = self.run_touch(env=self.env(AGENTSPACE_ALIVE_FILE=os.path.join(self.root, "none")))
        self.assertEqual(out, "")

    def test_a_missing_file_as_a_user_is_exit_1_with_one_line_on_stderr_and_no_file_made(self):
        if os.geteuid() == 0:
            self.skipTest("Root makes the file; the case below shows it")
        code, out, err = self.run_touch()
        self.assertEqual((code, out), (1, ""))
        self.assertEqual(len(err.splitlines()), 1, err)
        self.assertTrue(err.startswith("agentspace-touch: "), err)
        self.assertFalse(os.path.exists(self.alive))

    def test_a_missing_file_as_root_is_made_empty_with_mode_0666(self):
        if os.geteuid() != 0:
            self.skipTest("Only root makes the file")
        old = os.umask(0o077)
        try:
            code, out, err = self.run_touch()
        finally:
            os.umask(old)
        self.assertEqual((code, out, err), (0, "", ""))
        st = os.stat(self.alive)
        self.assertEqual((st.st_size, st.st_mode & 0o777), (0, 0o666))

    def test_a_file_that_cannot_be_stamped_is_exit_1_with_one_line_on_stderr(self):
        if os.geteuid() == 0:
            self.skipTest("Root can stamp most files")
        # /proc/version exists, belongs to root and takes no new time from another user.
        code, out, err = self.run_touch(env=self.env(AGENTSPACE_ALIVE_FILE="/proc/version"))
        self.assertEqual((code, out), (1, ""))
        self.assertEqual(len(err.splitlines()), 1, err)
        self.assertTrue(err.startswith("agentspace-touch: "), err)

    def test_the_default_proof_file_is_the_one_f12_names(self):
        with open(TOUCH) as fh:
            text = fh.read()
        self.assertIn("/var/lib/agentspace/alive", text)


class TouchUsage(TouchBase):
    """Any other argument shape is a usage line on stderr and exit 2, and nothing on stdout, and no
    stamp. Plant: U-EXIT (the usage exit 1)."""

    def test_help_explains_quiet_jobs_without_stamping(self):
        self.old_alive()
        before = self.mtime_ns()
        for flag in ("-h", "--help"):
            with self.subTest(flag):
                code, out, err = self.run_touch(flag)
                self.assertEqual((code, err), (0, ""))
                self.assertEqual(self.mtime_ns(), before)
                for phrase in ("proof of life", "5 minutes", "60 minutes", "MUST", "agentspace-touch -- cargo"):
                    self.assertTrue(phrase in out, phrase)
                self.assertTrue(all(len(line) <= 80 for line in out.splitlines()))

    def test_every_other_shape_is_exit_2(self):
        for args in (
            ["x"],
            ["--"],
            ["-h", "true"],
            ["--help", "--"],
            ["-x", "true"],
            ["true"],
            [
                "--",
            ],
            ["a", "--", "b"],
        ):
            before = self.old_alive()
            code, out, err = self.run_touch(*args)
            self.assertEqual((code, out), (2, ""), args)
            self.assertEqual(len(err.splitlines()), 1, (args, err))
            self.assertTrue(err.startswith("Usage: agentspace-touch"), (args, err))
            self.assertEqual(int(os.stat(self.alive).st_mtime), before, "A usage error MUST NOT stamp")


class TouchCommand(TouchBase):
    """The `--` form: stamps, runs the command, stamps every interval, returns its exit code. Plants:
    C-EXIT (the exit code dropped), C-STDOUT (an echo to stdout added), C-NOLOOP (the loop removed),
    C-INTERVAL (a default other than 300 seconds)."""

    def test_the_exit_code_of_the_command_is_returned(self):
        for code_wanted in (0, 3, 17, 255):
            self.old_alive()
            code, out, err = self.run_touch("--", "sh", "-c", "exit %d" % code_wanted)
            self.assertEqual((code, out, err), (code_wanted, "", ""), code_wanted)

    def test_a_command_killed_by_sigint_is_exit_130(self):
        self.old_alive()
        code, out, err = self.run_touch("--", "sh", "-c", "kill -INT $$; sleep 5")
        self.assertEqual(code, 130, err)
        self.assertEqual(out, "")

    def test_a_command_killed_by_sigterm_is_exit_143_and_by_sigkill_137(self):
        self.old_alive()
        self.assertEqual(self.run_touch("--", "sh", "-c", "kill -TERM $$; sleep 5")[0], 143)
        self.assertEqual(self.run_touch("--", "sh", "-c", "kill -KILL $$; sleep 5")[0], 137)

    def test_a_command_that_cannot_be_started_is_exit_127(self):
        self.old_alive()
        code, out, _err = self.run_touch("--", "agentspace-no-such-command-1")
        self.assertEqual((code, out), (127, ""))

    def test_a_command_that_cannot_be_executed_is_exit_126(self):
        self.old_alive()
        path = os.path.join(self.work, "not-executable")
        with open(path, "w") as fh:
            fh.write("#!/bin/sh\n")
        os.chmod(path, 0o644)
        code, out, _err = self.run_touch("--", path)
        self.assertEqual((code, out), (126, ""))

    def test_the_first_stamp_is_made_before_the_command_runs(self):
        before = self.old_alive()
        marker = os.path.join(self.work, "seen")
        script = 'stat -c %%Y "%s" > "%s"' % (self.alive, marker)
        code, _out, err = self.run_touch("--", "sh", "-c", script)
        self.assertEqual(code, 0, err)
        with open(marker) as fh:
            seen = int(fh.read().strip())
        self.assertNotEqual(seen, before)
        self.assertLess(abs(seen - time.time()), 60)

    def test_stdout_holds_only_the_commands_output_and_stderr_only_its_errors(self):
        self.old_alive()
        code, out, err = self.run_touch("--", "sh", "-c", "echo to-out; echo to-err >&2; exit 4")
        self.assertEqual((code, out, err), (4, "to-out\n", "to-err\n"))

    def test_the_commands_arguments_arrive_whole(self):
        self.old_alive()
        code, out, _err = self.run_touch("--", "sh", "-c", 'printf "%s|" "$@"', "arg0", "a b", "", "$HOME *")
        self.assertEqual((code, out), (0, "a b||$HOME *|"))

    def test_the_commands_stdin_is_this_programs(self):
        self.old_alive()
        code, out, err = self.run_touch("--", "cat", stdin=b"from the pipe\n")
        self.assertEqual((code, out, err), (0, "from the pipe\n", ""))

    def test_with_a_1_second_interval_a_3_second_command_sees_the_time_advance_at_least_twice(self):
        self.old_alive()
        record = os.path.join(self.work, "times")
        script = 'for i in 1 2 3 4 5 6 7; do sleep 0.5; stat -c %%y "%s" >> "%s"; done' % (self.alive, record)
        code, out, err = self.run_touch("--", "bash", "-c", script, env=self.env(AGENTSPACE_TOUCH_SECONDS="1"))
        self.assertEqual((code, out, err), (0, "", ""))
        with open(record) as fh:
            seen = [ln.strip() for ln in fh if ln.strip()]
        distinct = []
        for t in seen:
            if t not in distinct:
                distinct.append(t)
        self.assertGreaterEqual(len(distinct), 3, "The first stamp and at least two more: %d" % len(distinct))

    def test_without_the_loop_one_stamp_is_all_a_short_command_sees(self):
        # The control for the case above: the default interval is 300 seconds, so a 2-second command
        # sees one time throughout.
        self.old_alive()
        record = os.path.join(self.work, "times")
        script = 'for i in 1 2 3 4; do sleep 0.5; stat -c %%y "%s" >> "%s"; done' % (self.alive, record)
        code, _out, _err = self.run_touch("--", "bash", "-c", script)
        self.assertEqual(code, 0)
        with open(record) as fh:
            seen = {ln.strip() for ln in fh if ln.strip()}
        self.assertEqual(len(seen), 1)

    def test_an_interval_that_is_not_1_to_6_digits_or_is_0_is_300(self):
        for value in ("abc", "1.5", "0", "00", "1234567", "-1", " 1", "1 "):
            self.old_alive()
            record = os.path.join(self.work, "times-%d" % abs(hash(value)))
            script = 'for i in 1 2 3; do sleep 0.5; stat -c %%y "%s" >> "%s"; done' % (self.alive, record)
            code, _out, _err = self.run_touch("--", "bash", "-c", script, env=self.env(AGENTSPACE_TOUCH_SECONDS=value))
            self.assertEqual(code, 0, value)
            with open(record) as fh:
                seen = {ln.strip() for ln in fh if ln.strip()}
            self.assertEqual(len(seen), 1, "AGENTSPACE_TOUCH_SECONDS=%r MUST be 300" % value)

    def test_an_empty_interval_is_300(self):
        self.old_alive()
        record = os.path.join(self.work, "times")
        script = 'for i in 1 2 3; do sleep 0.5; stat -c %%y "%s" >> "%s"; done' % (self.alive, record)
        self.run_touch("--", "bash", "-c", script, env=self.env(AGENTSPACE_TOUCH_SECONDS=""))
        with open(record) as fh:
            self.assertEqual(len({ln.strip() for ln in fh if ln.strip()}), 1)

    def test_a_failed_stamp_warns_once_and_changes_neither_the_exit_code_nor_the_command(self):
        if os.geteuid() == 0:
            self.skipTest("Root makes the missing file, so no stamp fails")
        # The proof file is missing, so the first stamp fails and every one after it.
        code, out, err = self.run_touch(
            "--", "sh", "-c", "sleep 2.5; echo ran; exit 5", env=self.env(AGENTSPACE_TOUCH_SECONDS="1")
        )
        self.assertEqual((code, out), (5, "ran\n"))
        warnings = [ln for ln in err.splitlines() if ln.startswith("agentspace-touch: ")]
        self.assertEqual(len(warnings), 1, err)
        self.assertEqual(len(err.splitlines()), 1, err)

    def test_nothing_is_left_running_after_it_exits(self):
        # A long interval leaves the stamping loop asleep in a `sleep 4321`, and a command that
        # leaves nothing behind: when the program has exited, no process of its session remains.
        self.old_alive()
        p = subprocess.Popen(
            argv_for(TOUCH) + ["--", "sh", "-c", "sleep 0.3; exit 6"],
            env=self.env(AGENTSPACE_TOUCH_SECONDS="4321"),
            cwd=self.work,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
            preexec_fn=sigint_default,
        )
        sid = p.pid
        self.addCleanup(self.kill_session, sid)
        _out, _err = p.communicate(timeout=30)
        self.assertEqual(p.returncode, 6)
        left = subprocess.run(["pgrep", "-s", str(sid)], stdout=subprocess.PIPE, text=True)
        self.assertEqual((left.returncode, left.stdout), (1, ""), "Processes left in its session")

    def test_the_loops_sleep_holds_no_output_pipe(self):
        # A stop that reaches the stamping loop between its sleep's start and the loop noting the
        # sleep's number leaves that sleep alive, and a sleep that held the caller's pipes kept the
        # caller's read open for the whole interval (found in the first run of this file, 2026-12-11;
        # the race is too narrow to hit on demand, so the test reads what the sleep holds).
        self.old_alive()
        p = subprocess.Popen(
            argv_for(TOUCH) + ["--", "sh", "-c", "sleep 4"],
            env=self.env(AGENTSPACE_TOUCH_SECONDS="4321"),
            cwd=self.work,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
            preexec_fn=sigint_default,
        )
        self.addCleanup(self.kill_session, p.pid)
        found = []
        for _ in range(100):
            r = subprocess.run(["pgrep", "-s", str(p.pid), "-f", "^sleep 4321$"], stdout=subprocess.PIPE, text=True)
            found = r.stdout.split()
            if found:
                break
            time.sleep(0.05)
        self.assertEqual(len(found), 1, "The loop's sleep was not found")
        for fd in ("1", "2"):
            target = os.readlink("/proc/%s/fd/%s" % (found[0], fd))
            self.assertEqual(target, "/dev/null", "The loop's sleep holds fd " + fd)
        p.communicate(timeout=30)

    def test_the_default_interval_is_300_seconds(self):
        # The cases above can tell 300 seconds from 1, not from 60: the loop's own sleep is read
        # instead, with the variable unset, empty and malformed (reviewer of #0431, 2026-12-11; a plant
        # of a 60-second default passed every case before this one). Plant: C-INTERVAL.
        for value in (None, "", "abc", "0"):
            self.old_alive()
            p = subprocess.Popen(
                argv_for(TOUCH) + ["--", "sh", "-c", "exec sleep 2.5"],
                env=self.env(AGENTSPACE_TOUCH_SECONDS=value),
                cwd=self.work,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                start_new_session=True,
                preexec_fn=sigint_default,
            )
            self.addCleanup(self.kill_session, p.pid)
            found = []
            for _ in range(100):
                r = subprocess.run(
                    ["pgrep", "-s", str(p.pid), "-f", "^sleep [0-9]+$"], stdout=subprocess.PIPE, text=True
                )
                found = r.stdout.split()
                if found:
                    break
                time.sleep(0.05)
            self.assertEqual(len(found), 1, "The loop's sleep was not found, AGENTSPACE_TOUCH_SECONDS=%r" % value)
            with open("/proc/%s/cmdline" % found[0], "rb") as fh:
                argv = fh.read().split(b"\0")
            self.assertEqual(argv[:2], [b"sleep", b"300"], "AGENTSPACE_TOUCH_SECONDS=%r" % value)
            p.communicate(timeout=30)
            self.assertEqual(p.returncode, 0, value)

    @staticmethod
    def kill_session(sid):
        subprocess.run(["pkill", "-KILL", "-s", str(sid)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


class TouchSignals(TouchBase):
    """SIGTERM, SIGINT and SIGHUP sent to the program reach the command (heavy-gate.sh forwards them to
    its child, which is this), and the program's exit is the command's. Plant: G-NOFORWARD."""

    def start(self, trap_signal, code):
        ready = os.path.join(self.work, "ready")
        script = 'trap "exit %d" %s; echo ready > "%s"; while :; do sleep 0.1; done' % (code, trap_signal, ready)
        p = subprocess.Popen(
            argv_for(TOUCH) + ["--", "sh", "-c", script],
            env=self.env(AGENTSPACE_TOUCH_SECONDS="4321"),
            cwd=self.work,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
            preexec_fn=sigint_default,
        )
        self.addCleanup(TouchCommand.kill_session, p.pid)
        deadline = time.time() + 15
        while not os.path.exists(ready) and time.time() < deadline:
            time.sleep(0.05)
        self.assertTrue(os.path.exists(ready), "The command did not start")
        return p

    def check(self, sig, name, code):
        self.old_alive()
        p = self.start(name, code)
        p.send_signal(sig)
        _out, err = p.communicate(timeout=20)
        self.assertEqual(p.returncode, code, err.decode("utf-8", "replace"))
        left = subprocess.run(["pgrep", "-s", str(p.pid)], stdout=subprocess.PIPE, text=True)
        self.assertEqual(left.returncode, 1, "Processes left in its session")

    def test_sigterm_is_forwarded(self):
        self.check(signal.SIGTERM, "TERM", 7)

    def test_sigint_is_forwarded(self):
        self.check(signal.SIGINT, "INT", 8)

    def test_sighup_is_forwarded(self):
        self.check(signal.SIGHUP, "HUP", 9)


# What sshrc runs, by the path the host has it at; the cases below put a stand-in at a path of their own.
INSTALLED_TOUCH = "/usr/local/bin/agentspace-touch"


def sshrc_code(text):
    return "\n".join(ln for ln in text.split("\n") if not ln.lstrip().startswith("#"))


class SshrcBase(TouchBase):
    """/etc/ssh/sshrc as sshd runs it. The file names the installed program by its absolute path, so
    each case runs a copy whose path is a stand-in's: the real agentspace-touch, or a program of the
    case's own. A case that needs the unmodified file says so."""

    def setUp(self):
        super().setUp()
        with open(SSHRC) as fh:
            self.text = fh.read()

    def copy_with(self, program):
        self.assertEqual(
            sshrc_code(self.text).count(INSTALLED_TOUCH),
            1,
            "sshrc MUST run the installed program by its one absolute path",
        )
        path = os.path.join(self.root, "sshrc-copy")
        with open(path, "w") as fh:
            fh.write(self.text.replace(INSTALLED_TOUCH, program))
        return path

    def stand_in(self, body):
        path = os.path.join(self.root, "standin")
        with open(path, "w") as fh:
            fh.write("#!/bin/sh\n" + body)
        os.chmod(path, 0o755)
        return path

    def run_sshrc(self, program, shell="sh", extra=None, stdin=b""):
        env = self.env(**(extra or {}))
        r = subprocess.run(
            [shell, self.copy_with(program)],
            env=env,
            input=stdin,
            capture_output=True,
            cwd=self.work,
            timeout=60,
            preexec_fn=sigint_default,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")


class SshrcStamp(SshrcBase):
    """T9, T11: every connection stamps the proof file, unless it carries AGENTSPACE_NO_PROOF=1; the
    file prints nothing on stdout and never fails. Plants: R-NOSTAMP (the stamp removed), R-FLAG (the
    variable not read), R-FLAG-ALWAYS (any value skipping), R-STDOUT (the program's stdout let
    through), R-FAIL (the failure let through)."""

    def test_a_connection_stamps_the_proof_file_and_prints_nothing(self):
        for shell in ("sh", "bash"):
            before = self.old_alive()
            code, out, err = self.run_sshrc(TOUCH, shell=shell)
            self.assertEqual((code, out, err), (0, "", ""), shell)
            self.assertStampedNow(before)

    def test_a_connection_with_agentspace_no_proof_1_leaves_the_proof_files_time_unchanged(self):
        for shell in ("sh", "bash"):
            before_ns = None
            self.old_alive()
            before_ns = self.mtime_ns()
            code, out, err = self.run_sshrc(TOUCH, shell=shell, extra={"AGENTSPACE_NO_PROOF": "1"})
            self.assertEqual((code, out, err), (0, "", ""), shell)
            self.assertEqual(self.mtime_ns(), before_ns, "AGENTSPACE_NO_PROOF=1 MUST withhold the stamp")

    def test_only_the_value_1_withholds_the_stamp(self):
        for value in ("0", "", "yes", "11", "true", " 1", "1 "):
            before = self.old_alive()
            code, out, err = self.run_sshrc(TOUCH, extra={"AGENTSPACE_NO_PROOF": value})
            self.assertEqual((code, out, err), (0, "", ""), value)
            self.assertStampedNow(before)

    def test_it_runs_the_program_when_it_is_there(self):
        mark = os.path.join(self.work, "ran")
        program = self.stand_in('echo ran > "%s"\n' % mark)
        code, out, err = self.run_sshrc(program)
        self.assertEqual((code, out, err), (0, "", ""))
        self.assertTrue(os.path.exists(mark))

    def test_it_does_not_run_the_program_with_agentspace_no_proof_1(self):
        mark = os.path.join(self.work, "ran")
        program = self.stand_in('echo ran > "%s"\n' % mark)
        code, out, err = self.run_sshrc(program, extra={"AGENTSPACE_NO_PROOF": "1"})
        self.assertEqual((code, out, err), (0, "", ""))
        self.assertFalse(os.path.exists(mark))

    def test_a_program_that_fails_and_prints_changes_nothing_sshd_sees(self):
        # sshd's rule for this file: nothing on stdout. A failing program with output on both streams
        # leaves exit 0 and no byte on either.
        program = self.stand_in("echo to-stdout; echo to-stderr >&2; exit 9\n")
        for shell in ("sh", "bash"):
            code, out, err = self.run_sshrc(program, shell=shell)
            self.assertEqual((code, out, err), (0, "", ""), shell)

    def test_a_missing_program_is_no_failure_and_no_output(self):
        code, out, err = self.run_sshrc(os.path.join(self.root, "no-such-program"))
        self.assertEqual((code, out, err), (0, "", ""))

    def test_a_failing_real_stamp_is_no_failure_and_no_output(self):
        if os.geteuid() == 0:
            self.skipTest("Root makes the missing proof file")
        # The proof file is missing: the real program fails with a line on stderr, which sshrc drops.
        code, out, err = self.run_sshrc(TOUCH)
        self.assertEqual((code, out, err), (0, "", ""))

    def test_the_file_itself_reads_nothing_from_stdin(self):
        # With X11 forwarding sshd would send a cookie on stdin; this file leaves it alone.
        self.assertNotRegex(sshrc_code(self.text), r"\bread\b")

    def test_the_file_holds_the_marker_install_sh_looks_for_and_the_installed_path_once(self):
        self.assertIn("agentspace-sshrc-marker", self.text)
        self.assertEqual(sshrc_code(self.text).count(INSTALLED_TOUCH), 1)

    def test_the_file_says_whether_any_agentspace_path_uses_x11_forwarding(self):
        flat = " ".join(self.text.replace("#", " ").split())
        self.assertIn("No agentspace path forwards X11", flat)


def seam_names():
    return ("AGENTSPACE_ALIVE_FILE", "AGENTSPACE_TOUCH_SECONDS", "AGENTSPACE_IDLE_PROJECTS", "AGENTSPACE_IDLE_CODEX")


def seam_scan_files():
    """Every file sync installs or runs on a Linux host, and the operator's source."""
    out = []
    system = os.path.join(REPO, "box", "system")
    for name in sorted(os.listdir(system)):
        if os.path.isfile(os.path.join(system, name)):
            out.append(os.path.join(system, name))
    out.append(os.path.join(REPO, "box", "bootstrap.sh"))
    crates = os.path.join(REPO, "crates")
    for d, dirs, files in os.walk(crates):
        dirs.sort()
        rel = os.path.relpath(d, crates).split(os.sep)
        if len(rel) >= 2 and rel[1] == "src":
            out += [os.path.join(d, f) for f in sorted(files) if f.endswith(".rs")]
    return out


class TouchSeams(unittest.TestCase):
    """D63: AGENTSPACE_ALIVE_FILE, AGENTSPACE_TOUCH_SECONDS, AGENTSPACE_IDLE_PROJECTS and
    AGENTSPACE_IDLE_CODEX are for box/tests alone, so no unit, script or file that sync installs sets
    one. The two programs that read them name them; nothing else names one, and neither sets one."""

    READERS = ("agentspace-touch", "agentspace-idle-check")

    def test_no_file_but_the_two_readers_names_a_seam_variable(self):
        # Plant: D-SEAM (a unit or install.sh naming one).
        found = []
        for path in seam_scan_files():
            if os.path.basename(path) in self.READERS and os.path.dirname(path).endswith("system"):
                continue
            with open(path, encoding="utf-8", errors="replace") as fh:
                text = fh.read()
            found += [(os.path.relpath(path, REPO), n) for n in seam_names() if n in text]
        self.assertEqual(found, [])

    def test_the_two_readers_read_them_and_set_none(self):
        # Plant: D-SEAM-SET (a reader that exports one).
        for name in self.READERS:
            with open(os.path.join(REPO, "box", "system", name), encoding="utf-8") as fh:
                code = sshrc_code(fh.read())
            for var in seam_names():
                self.assertNotRegex(code, r"(^|\n)\s*(export\s+)?%s=" % var, (name, var))
                self.assertNotRegex(code, r"\bexport\s+[^\n]*%s" % var, (name, var))

    def test_the_scan_reads_the_files_a_planted_name_would_be_in(self):
        files = [os.path.relpath(p, REPO).replace(os.sep, "/") for p in seam_scan_files()]
        self.assertEqual(
            [
                "box/system/agentspace-alive.service" in files,
                "box/system/sshrc" in files,
                "box/system/install.sh" in files,
                "box/bootstrap.sh" in files,
            ],
            [True, True, True, True],
        )


if __name__ == "__main__":
    unittest.main()
