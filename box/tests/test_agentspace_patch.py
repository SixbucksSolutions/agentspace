"""Tests for box/system/agentspace-patch: its order, its marker and its reboot, and its waits for apt's own
two locks (E1.20-T01-S09, #0686).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_patch.py

The script is driven as a subprocess, run by bash, and MUST NOT be imported. Its path comes from the
AGENTSPACE_PATCH_SH environment variable, defaulting to ../system/agentspace-patch relative to this file.
The expectations of its order, marker and reboot are written from docs/operator.md ("What `up` waits for")
and the script's own header. Those of its waits are written from E1.20-T01-S09's tasking and from the words
that apt 3.2.2 gave beside a held lock (2026-12-30): a call that fails since apt's lists' or archives' lock
is held MUST be made again, for 10 minutes at most over all the calls of one run; any other failure MUST end
the run at once, with apt-get's own status, a lock file that cannot be opened and dpkg's lock among them; the
wait is said once, with apt's words; and apt's last stderr is passed on once.

The script that runs is a copy in a throwaway tree. Its paths under /run and /var/lib/agentspace are
rewritten to paths inside the tree, each checked to be there the expected number of times, and no line of the
copy that is not a comment may hold /run or /var after that. Its lines `apt_lock_limit=600` and
`apt_lock_pause=5` are rewritten to a few seconds. The shipped script has no test seam.

PATH is exactly `<stand-ins>:<links>`: stand-ins for apt-get, snap, runuser and systemctl, and links to real
tools that change nothing outside the tree. Each case checks before it runs that none of those four, nor sudo,
dpkg, reboot, shutdown and timeout, is found outside the stand-in folder. A stand-in appends one line per call
to `calls`, its arguments joined by a tab, and then reads a file of its own name in `hooks`, where a case says
what it does. It starts nothing. The cases skip as root, since a planted call that named a real program by its
path could then change the host. A test MUST NOT print the values of the environment it builds.

RealApt alone runs this host's real apt-get, as the user: APT_CONFIG puts each of apt's folders in the
throwaway tree and reads no configuration of the host's, and its PATH holds apt-get and the links alone. A
child of the test holds the lock, by fcntl.lockf, and ends when the test closes its stdin.

A case that a plant MUST fail names it in a comment of its body, as `(plant <id>-<name>)`. The plants, pl01 to
pl13, are kept with the story's run, not in the repository.
"""

import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import unittest
from typing import Any

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.environ.get(
    "AGENTSPACE_PATCH_SH",
    os.path.join(HERE, os.pardir, "system", "agentspace-patch"),
)

# Where the real tools are looked for: the system's folders alone, never the caller's PATH.
SYSTEM_PATH = "/usr/bin:/bin"
SAFE_TOOLS = ("bash", "sh", "awk", "cat", "date", "mkdir", "rm", "sleep", "touch", "tr", "uname")
STAND_INS = ("apt-get", "snap", "runuser", "systemctl")
GUARDED = (*STAND_INS, "sudo", "dpkg", "reboot", "shutdown", "timeout")

# Each path of the shipped script, how often it is there outside comments, and its place in the tree. The
# longest of two that begin alike is first.
PATHS = (
    ("/run/reboot-required.pkgs", 1, "reboot-required.pkgs"),
    ("/run/reboot-required", 1, "reboot-required"),
    ("/run/agentspace", 1, "run-agentspace"),
    ("/var/lib/agentspace", 3, "lib-agentspace"),
)
LOCK_LIMIT_LINE = "apt_lock_limit=600"
LOCK_PAUSE_LINE = "apt_lock_pause=5"

OPTS = (
    "-o\tDPkg::Lock::Timeout=600\t-o\tDpkg::Options::=--force-confdef\t-o\tDpkg::Options::=--force-confold\t"
    "-o\tAPT::Get::Always-Include-Phased-Updates=true"
)
UPDATE = "apt-get\t%s\t-q\tupdate" % OPTS
UPGRADE = "apt-get\t%s\t-y\t-q\tdist-upgrade" % OPTS
AUTOREMOVE = "apt-get\t%s\t-y\t-q\tautoremove\t--purge" % OPTS
CLEAN = "apt-get\tclean"
APT_ALL = [UPDATE, UPGRADE, AUTOREMOVE, CLEAN]
SNAP = "snap\trefresh"
TOOLS = "runuser\t-l\tubuntu\t-c\t/usr/local/bin/agentspace-tools"
REBOOT = "systemctl\treboot"

# What apt 3.2.2 writes to stderr beside a held lock, and what the script then says.
LISTS_HELD = "Could not get lock /var/lib/apt/lists/lock. It is held by process 10806 (python3)"
ARCHIVES_HELD = "Could not get lock /var/cache/apt/archives/lock. It is held by process 10807 (unattended-upgr)"
LISTS_LINES = ("E: " + LISTS_HELD, "E: Unable to lock directory /var/lib/apt/lists/")
ARCHIVES_LINES = ("E: " + ARCHIVES_HELD, "E: Unable to lock directory /var/cache/apt/archives/")
WAITING = "Waiting for another run of apt to end: "
GAVE_UP = "agentspace-patch: apt's lock, named above, was still held when this run had waited its 10 minutes."


def sh_quote(text):
    return "'" + text.replace("'", "'\\''") + "'"


class PatchBase(unittest.TestCase):
    """A throwaway tree and a run of the script under stand-ins (see the module's docstring)."""

    # What a run's copy waits for apt's own locks, in place of 600 seconds.
    lock_limit = 20

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest("Runs only as a user other than root")
        if not os.path.isfile(SCRIPT):
            self.fail("No patch script at AGENTSPACE_PATCH_SH or ../system/agentspace-patch")
        self.root = tempfile.mkdtemp(prefix="patch-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.stand = self.at("stand-ins")
        self.safe = self.at("safe")
        self.hooks = self.at("hooks")
        for d in (self.stand, self.safe, self.hooks):
            os.mkdir(d)
        self.calls_file = self.at("calls")
        self.state = self.at("run-agentspace")
        self.marker = os.path.join(self.state, "patched")
        self.last_reboot = self.at("lib-agentspace", "last-patch-reboot")
        for name in SAFE_TOOLS:
            real = shutil.which(name, path=SYSTEM_PATH)
            if real is not None:
                os.symlink(real, os.path.join(self.safe, name))
        for name in (*STAND_INS, "timeout"):
            path = os.path.join(self.stand, name)
            hook = sh_quote(os.path.join(self.hooks, name))
            self.write(
                path,
                "#!/bin/sh\n"
                "{ printf '%%s' %s; for a in \"$@\"; do printf '\\t%%s' \"$a\"; done; printf '\\n'; } >> %s\n"
                "if [ -e %s ]; then . %s; fi\nexit 0\n" % (name, sh_quote(self.calls_file), hook, hook),
            )
            os.chmod(path, stat.S_IRWXU)
        self.path = "%s:%s" % (self.stand, self.safe)

    def at(self, *path):
        return os.path.join(self.root, *path)

    def write(self, path, text):
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(text)

    def on(self, name, lines):
        """What the stand-in `name` does once it has written its call: lines of sh, after those it has."""
        with open(os.path.join(self.hooks, name), "a", encoding="utf-8") as fh:
            fh.write(lines)

    def when(self, word, lines, times=1, status=100, slow=False):
        """apt-get's call with `word` writes `lines` to stderr and ends with `status`, `times` times."""
        count = sh_quote(self.at("count-" + word))
        self.on(
            "apt-get",
            "case \" $* \" in *' %s '*)\n"
            "  n=0; if [ -e %s ]; then read -r n < %s; fi\n"
            '  if [ "$n" -lt %d ]; then\n'
            "    echo $((n + 1)) > %s\n    %s\n    printf '%%s\\n' %s >&2\n    exit %d\n  fi ;;\nesac\n"
            % (word, count, count, times, count, "sleep 1" if slow else ":", " ".join(map(sh_quote, lines)), status),
        )

    def forget(self):
        for name in os.listdir(self.hooks):
            os.remove(os.path.join(self.hooks, name))
        for name in os.listdir(self.root):
            if name.startswith("count-") or name == "calls":
                os.remove(self.at(name))

    def script_copy(self):
        """The script with its paths moved into the tree; returns the copy's path."""
        with open(SCRIPT, encoding="utf-8") as fh:
            lines = [line if not line.lstrip().startswith("#") else "#" for line in fh.read().split("\n")]
        text = "\n".join(lines)
        for path, times, name in PATHS:
            self.assertEqual(text.count(path), times, "Times that the script names %s" % path)
            text = text.replace(path, "<%s>" % name)
        self.assertIsNone(re.search(r"/(run|var)\b", text), "A path of the host's is left in the copy")
        for _, _, name in PATHS:
            text = text.replace("<%s>" % name, self.at(name))
        lines = text.split("\n")
        for shipped, line in (
            (LOCK_LIMIT_LINE, "apt_lock_limit=%d" % self.lock_limit),
            (LOCK_PAUSE_LINE, "apt_lock_pause=1"),
        ):
            self.assertEqual(lines.count(shipped), 1, "Lines that are exactly %s" % shipped)
            lines[lines.index(shipped)] = line
        copy = self.at("agentspace-patch")
        self.write(copy, "\n".join(lines))
        return copy

    def check_nothing_real_is_reachable(self):
        found_outside = []
        for name in GUARDED:
            where = shutil.which(name, path=self.path)
            if where is not None and os.path.dirname(where) != self.stand:
                found_outside.append(name)
        self.assertEqual(found_outside, [], "Found outside the stand-in folder")
        for name in STAND_INS:
            self.assertIsNotNone(shutil.which(name, path=self.path), "No stand-in for %s" % name)

    def run_patch(self):
        """Runs the copy; returns its status and its calls, and keeps its output in out and err."""
        copy = self.script_copy()
        self.check_nothing_real_is_reachable()
        r = subprocess.run(
            [os.path.join(self.safe, "bash"), copy],
            env={"PATH": self.path, "LC_ALL": "C"},
            cwd=self.root,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=120,
        )
        self.out = r.stdout.decode("utf-8", "replace")
        self.err = r.stderr.decode("utf-8", "replace")
        calls = []
        if os.path.exists(self.calls_file):
            with open(self.calls_file, encoding="utf-8") as fh:
                calls = fh.read().splitlines()
        self.assertEqual([c for c in calls if c.startswith("timeout")], [], "timeout was started")
        self.assertEqual([n for n in os.listdir(self.state) if n != "patched"], [], "Left beside the marker")
        return r.returncode, calls

    def patched(self):
        return os.path.exists(self.marker)

    def waits(self):
        return [line for line in self.out.splitlines() if line.startswith(WAITING)]


class PatchRun(PatchBase):
    """The run without a held lock."""

    def test_a_sound_run_makes_its_calls_in_order_and_leaves_the_marker(self):
        # (plant pl02-timeout-wrap)
        rc, calls = self.run_patch()
        self.assertEqual((rc, calls), (0, [*APT_ALL, SNAP, TOOLS]))
        self.assertTrue(self.patched())
        self.assertEqual(self.err, "")
        self.assertRegex(self.out.splitlines()[-1], r"\APatched: .+, kernel .+")

    def test_the_marker_of_an_earlier_run_goes_first(self):
        os.mkdir(self.state)
        self.write(self.marker, "")
        self.when("update", ("E: No network",))
        rc, calls = self.run_patch()
        self.assertEqual((rc, calls, self.patched()), (100, [UPDATE], False))

    def test_snap_and_the_tools_may_fail(self):
        self.on("snap", "exit 1\n")
        self.on("runuser", "exit 1\n")
        rc, calls = self.run_patch()
        self.assertEqual((rc, calls, self.patched()), (0, [*APT_ALL, SNAP, TOOLS], True))
        self.assertIn("Snap refresh failed; continuing\n", self.out)
        self.assertIn("Tool update failed; continuing\n", self.out)

    def test_a_reboot_is_asked_for_once_in_15_minutes(self):
        self.write(self.at("reboot-required"), "")
        self.write(self.at("reboot-required.pkgs"), "linux-image\nlibc6\n")
        rc, calls = self.run_patch()
        self.assertEqual((rc, calls, self.patched()), (0, [*APT_ALL, SNAP, REBOOT], False))
        self.assertIn("Rebooting for: linux-image libc6", self.out)
        with open(self.last_reboot, encoding="utf-8") as fh:
            self.assertLess(abs(time.time() - int(fh.read())), 120)
        os.remove(self.calls_file)
        rc, calls = self.run_patch()
        self.assertEqual((rc, calls, self.patched()), (0, [*APT_ALL, SNAP, TOOLS], True))
        self.assertIn("Reboot still requested", self.out)


class PatchNamesTheWaitForAptsLocks(unittest.TestCase):
    def test_the_shipped_script_waits_600_seconds_at_most_and_5_between_two_tries(self):
        with open(SCRIPT, encoding="utf-8") as fh:
            lines = fh.read().split("\n")
        self.assertEqual(
            [line for line in lines if re.match(r"\s*apt_lock_(limit|pause)=", line)],
            [LOCK_LIMIT_LINE, LOCK_PAUSE_LINE],
        )

    def test_the_shipped_script_calls_apt_get_in_one_place(self):
        # (plant pl10-a-call-beside-the-function)
        with open(SCRIPT, encoding="utf-8") as fh:
            lines = [line.strip() for line in fh if not line.lstrip().startswith("#")]
        calls = [line for line in lines if re.search(r"(^|[\s;(])apt-get\s", line)]
        self.assertEqual(len(calls), 1, "Lines that call apt-get: %r" % calls)
        self.assertTrue(calls[0].startswith('apt-get "$@" '))


class PatchAptLocks(PatchBase):
    def check_sound(self, rc, waits):
        self.assertEqual(rc, 0, self.err)
        self.assertEqual(self.waits(), [WAITING + w for w in waits])
        # What a try that only met the lock wrote is not passed on.
        self.assertEqual(self.err, "")
        self.assertTrue(self.patched())

    def test_a_held_lock_that_comes_free_in_each_call(self):
        # (plants pl01-no-retry, pl05-archives-not-covered, pl10-a-call-beside-the-function)
        for at, (word, lines, held) in enumerate(
            (
                ("update", LISTS_LINES, LISTS_HELD),
                ("dist-upgrade", ARCHIVES_LINES, ARCHIVES_HELD),
                ("autoremove", ARCHIVES_LINES, ARCHIVES_HELD),
                ("clean", ARCHIVES_LINES + LISTS_LINES, ARCHIVES_HELD),
            )
        ):
            with self.subTest(word=word):
                self.forget()
                self.when(word, lines, times=2)
                rc, calls = self.run_patch()
                self.assertEqual(calls, [*APT_ALL[:at], *[APT_ALL[at]] * 3, *APT_ALL[at + 1 :], SNAP, TOOLS])
                self.check_sound(rc, [held])

    def test_one_lock_after_the_other(self):
        self.when("update", LISTS_LINES)
        self.when("dist-upgrade", ARCHIVES_LINES)
        rc, calls = self.run_patch()
        self.assertEqual(calls, [UPDATE, UPDATE, UPGRADE, UPGRADE, AUTOREMOVE, CLEAN, SNAP, TOOLS])
        self.check_sound(rc, [LISTS_HELD, ARCHIVES_HELD])

    def test_the_forms_that_name_no_holder_or_are_in_another_language(self):
        # (plants pl06-english-alone, pl13-11-not-waited) 11 is a held lock whose holder apt did not find. The third is no
        # translation of apt's own: it shows that the path decides.
        for held in (
            "Could not get lock /var/lib/apt/lists/lock - open (11: Resource temporarily unavailable)",
            "Could not get lock /var/lib/apt/lists/lock. It is held by process 10806",
            "Sperre /var/lib/apt/lists/lock ist belegt",
        ):
            with self.subTest(held=held):
                self.forget()
                self.when("update", ("E: " + held, LISTS_LINES[1]))
                rc, calls = self.run_patch()
                self.assertEqual(calls, [UPDATE, *APT_ALL, SNAP, TOOLS])
                self.check_sound(rc, [held])

    def test_any_other_failure_ends_the_run_at_once_with_its_status(self):
        # (plants pl03-retry-on-any-error, pl04-open-failures-waited-for, pl07-status-lost)
        opened = "E: Could not open lock file /var/lib/apt/lists/lock - open (%s)"
        for status, lines in (
            (100, ("E: Failed to fetch a list",)),
            (7, ("E: The repository is not signed.",)),
            (100, (opened % "28: No space left on device", LISTS_LINES[1])),
            (100, (opened % "13: Permission denied", LISTS_LINES[1])),
            (100, (opened % "30: Read-only file system", LISTS_LINES[1])),
            (100, (*ARCHIVES_LINES, opened % "13: Permission denied", LISTS_LINES[1])),
            (100, ("E: Could not get lock /var/lib/dpkg/lock-frontend. It is held by process 10806 (dpkg)",)),
            (
                100,
                (
                    "E: Unable to acquire the dpkg frontend lock (/var/lib/dpkg/lock-frontend), is another process using it?",
                ),
            ),
            (100, ("E: Could not get lock /var/lib/dpkg/lock. It is held by process 10806 (dpkg)",)),
            (100, LISTS_LINES[1:]),
        ):
            with self.subTest(status=status, lines=lines):
                self.forget()
                self.when("dist-upgrade", lines, status=status)
                rc, calls = self.run_patch()
                self.assertEqual((rc, calls), (status, [UPDATE, UPGRADE]))
                self.assertEqual(self.waits(), [])
                self.assertEqual(self.err.splitlines(), list(lines))
                self.assertFalse(self.patched())

    def test_what_a_sound_call_writes_to_stderr_is_passed_on_once(self):
        # (plant pl08-stderr-dropped)
        self.on("apt-get", 'case " $* " in *\' update \'*) echo "W: A warning of apt\'s" >&2 ;; esac\n')
        rc, calls = self.run_patch()
        self.assertEqual((rc, calls), (0, [*APT_ALL, SNAP, TOOLS]))
        self.assertEqual(self.err, "W: A warning of apt's\n")

    def test_a_program_that_keeps_apts_stderr_open_does_not_hold_the_run(self):
        # (plant pl11-stderr-by-a-pipe) It ends once this test says so, or after 20 seconds.
        go, ended = self.at("go"), self.at("ended")
        self.on(
            "apt-get",
            "case \" $* \" in *' dist-upgrade '*)\n"
            "  { n=0; until [ -e %s ] || [ $n -ge 400 ]; do n=$((n + 1)); sleep 0.05; done; : > %s; } >/dev/null & ;;\n"
            "esac\n" % (sh_quote(go), sh_quote(ended)),
        )
        rc, _ = self.run_patch()
        waited_for = os.path.exists(ended)
        self.write(go, "")
        for _ in range(400):
            if os.path.exists(ended):
                break
            time.sleep(0.05)
        self.assertEqual((rc, waited_for, os.path.exists(ended)), (0, False, True))


class PatchAptLockThatIsNotFreed(PatchBase):
    def test_the_run_ends_with_apts_status_and_words(self):
        # (plants pl01-no-retry, pl07-status-lost, pl12-tries-not-counted) Each try takes a second, which counts,
        # so there are 3, or 2 on a busy host, and not 5.
        self.lock_limit = 4
        self.when("dist-upgrade", ARCHIVES_LINES, times=50, slow=True)
        rc, calls = self.run_patch()
        self.assertEqual(calls, [UPDATE] + [UPGRADE] * (len(calls) - 1))
        self.assertIn(len(calls) - 1, (2, 3))
        self.assertEqual(rc, 100)
        self.assertEqual(self.waits(), [WAITING + ARCHIVES_HELD])
        self.assertEqual(self.err.splitlines(), [*ARCHIVES_LINES, GAVE_UP])
        self.assertFalse(self.patched())

    def test_the_limit_is_for_the_whole_run(self):
        # (plant pl09-limit-for-each-call) The update waits 3 seconds or more, and the clean has what is left. With
        # 6 of its own it would try 7 times.
        self.lock_limit = 6
        self.when("update", LISTS_LINES, times=3)
        self.when("clean", ARCHIVES_LINES, times=50)
        rc, calls = self.run_patch()
        self.assertEqual(calls[:6], [UPDATE] * 3 + APT_ALL[:3])
        cleans = calls[6:]
        self.assertEqual(cleans, [CLEAN] * len(cleans))
        self.assertIn(len(cleans), (1, 2, 3, 4))
        self.assertEqual(rc, 100)
        self.assertEqual(self.err.splitlines(), [*ARCHIVES_LINES, GAVE_UP])
        self.assertFalse(self.patched())


HOLDER = (
    "import fcntl, sys\n"
    "held = open(sys.argv[1], 'w')\n"
    "fcntl.lockf(held, fcntl.LOCK_EX | fcntl.LOCK_NB)\n"
    "print('held', flush=True)\n"
    "sys.stdin.read()\n"
)


class RealApt(unittest.TestCase):
    """The script's own function around this host's real apt-get, whose folders are all in a scratch folder."""

    def setUp(self):
        real = shutil.which("apt-get", path=SYSTEM_PATH)
        if real is None:
            self.skipTest("There is no apt-get here")
        if os.geteuid() == 0:
            self.skipTest("Runs only as a user other than root")
        self.root = tempfile.mkdtemp(prefix="patch-real-apt-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        for name in ("lists/partial", "archives/partial", "log", "bin"):
            os.makedirs(os.path.join(self.root, name))
        for name in ("status", "sources.list"):
            with open(os.path.join(self.root, name), "w", encoding="utf-8"):
                pass
        folders = {
            "Dir::State": "",
            "Dir::State::Lists": "lists",
            "Dir::State::status": "status",
            "Dir::Cache": "",
            "Dir::Cache::Archives": "archives",
            "Dir::Log": "log",
            "Dir::Etc::sourcelist": "sources.list",
        }
        self.config = os.path.join(self.root, "apt.conf")
        with open(self.config, "w", encoding="utf-8") as fh:
            for name, path in folders.items():
                fh.write('%s "%s";\n' % (name, os.path.join(self.root, path)))
            # No configuration of the host's, whose hooks would run.
            fh.writelines(
                'Dir::Etc::%s "/dev/null";\n' % name for name in ("sourceparts", "parts", "main", "preferencesparts")
            )
        for name in (*SAFE_TOOLS, "apt-get"):
            tool = shutil.which(name, path=SYSTEM_PATH)
            if tool is not None:
                os.symlink(tool, os.path.join(self.root, "bin", name))
        with open(SCRIPT, encoding="utf-8") as fh:
            found = re.findall(r"^apt_get\(\) \{\n.*?^\}\n", fh.read(), re.M | re.S)
        self.assertEqual(len(found), 1, "Functions apt_get in the script")
        self.program = os.path.join(self.root, "program")
        with open(self.program, "w", encoding="utf-8") as fh:
            fh.write(
                "set -euo pipefail\napt_lock_limit=20\napt_lock_pause=1\napt_lock_waited=0\nstate=%s\n"
                '%sapt_get "$@"\necho Went on\n' % (sh_quote(self.root), found[0])
            )

    def start(self, *argv, **more: Any):
        env = {"PATH": os.path.join(self.root, "bin"), "LC_ALL": "C", "APT_CONFIG": self.config}
        proc = subprocess.Popen(argv, env=env, cwd=self.root, text=True, stdout=subprocess.PIPE, **more)
        self.addCleanup(self.end, proc)
        return proc

    def end(self, proc):
        # By its own handle, and only when it is still there.
        if proc.poll() is None:
            proc.kill()
        proc.wait()
        for pipe in (proc.stdin, proc.stdout, proc.stderr):
            if pipe is not None:
                pipe.close()

    def hold(self, name):
        path = os.path.join(self.root, name)
        holder = self.start(sys.executable, "-I", "-c", HOLDER, path, stdin=subprocess.PIPE)
        self.assertEqual(holder.stdout.readline(), "held\n")  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        return holder, path

    def call(self, *words):
        bash = os.path.join(self.root, "bin", "bash")
        return self.start(bash, self.program, *words, stdin=subprocess.DEVNULL, stderr=subprocess.PIPE)

    def test_apts_real_words_for_a_held_lock_are_waited_for(self):
        # (plants pl01-no-retry, pl05-archives-not-covered)
        for name, words in (
            ("lists/lock", ["-q", "update"]),
            ("archives/lock", ["clean"]),
            ("archives/lock", ["-y", "-q", "dist-upgrade"]),
            ("archives/lock", ["-y", "-q", "autoremove", "--purge"]),
        ):
            with self.subTest(name=name, words=words):
                holder, path = self.hold(name)
                proc = self.call(*words)
                said = []
                for line in proc.stdout:  # pyright: ignore[reportOptionalIterable]  # It was started with a pipe
                    said.append(line)
                    if line.startswith(WAITING):
                        holder.communicate("")
                # Whatever the call did, so the next case can take the lock.
                self.end(holder)
                self.assertEqual((proc.wait(), said[-1:]), (0, ["Went on\n"]))
                waits = [line for line in said if line.startswith(WAITING)]
                self.assertEqual(len(waits), 1)
                self.assertTrue(waits[0].startswith(WAITING + "Could not get lock %s. It is held by process " % path))
                self.assertNotIn("E: ", proc.stderr.read())  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe

    def check_ends_at_once(self, words, said):
        out, err = self.call(*words).communicate()
        self.assertIn(said, err)
        self.assertNotIn(WAITING, out)
        self.assertNotIn("Went on", out)
        self.assertNotIn(GAVE_UP, err)

    def test_apts_real_words_for_a_lock_file_that_cannot_be_opened_are_not_waited_for(self):
        # (plant pl04-open-failures-waited-for)
        path = os.path.join(self.root, "lists", "lock")
        with open(path, "w", encoding="utf-8"):
            pass
        os.chmod(path, 0)
        self.check_ends_at_once(["-q", "update"], "E: Could not open lock file %s - open (13: " % path)

    def test_apts_real_words_for_dpkgs_lock_are_not_waited_for(self):
        _, path = self.hold("lock-frontend")
        self.check_ends_at_once(["-o", "DPkg::Lock::Timeout=1", "-y", "-q", "dist-upgrade"], "(%s)" % path)


if __name__ == "__main__":
    unittest.main()
