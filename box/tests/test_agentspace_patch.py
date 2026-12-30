"""Tests for box/system/agentspace-patch: its order, its marker and its reboot, its waits for apt's own two
locks, and what it keeps of the boot disk for root (E1.20-T01-S09, #0686).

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
wait is said once, with apt's words; and apt's last stderr is passed on once. Those of the boot disk are the
architect's ruling of 2026-12-30: the run's first act is to keep 256 MiB for root, a failure of that is one
line and never the run's end, and with less than 1 GiB free for others the run ends before apt, unpatched.

The script that runs is a copy in a throwaway tree. Its paths under /run and /var/lib/agentspace are
rewritten to paths inside the tree, each checked to be there the expected number of times, and no line of the
copy that is not a comment may hold /run or /var after that. Its lines `apt_lock_limit=600` and
`apt_lock_pause=5` are rewritten to a few seconds. The shipped script has no test seam.

PATH is exactly `<stand-ins>:<links>`: stand-ins for STAND_INS, those of findmnt, tune2fs and stat among them,
so no case reads or changes this host's file system, and links to real tools that change nothing outside the
tree. Each case checks before it runs that none of GUARDED is found outside the stand-in folder. A stand-in
appends one line per call to `calls`, its arguments joined by a tab, and then reads a file of its own name in
`hooks`, where a case says what it does. It starts nothing. The cases skip as root, since a planted call that named a real program by its
path could then change the host. A test MUST NOT print the values of the environment it builds.

RealApt alone runs this host's real apt-get, as the user: APT_CONFIG puts each of apt's folders in the
throwaway tree and reads no configuration of the host's, and its PATH holds apt-get and the links alone. A
child of the test holds the lock, by fcntl.lockf, and ends when the test closes its stdin.

RealTune2fs alone runs this host's real mkfs.ext4 and tune2fs, as the user, on an image file in its own folder.
Nothing is mounted, and the device that the script's function finds is the one its stand-in for findmnt names.

A case that a plant MUST fail names it in a comment of its body, as `(plant <id>-<name>)`. The plants, pl01 to
pl27, are kept with the story's run, not in the repository.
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
STAND_INS = ("apt-get", "snap", "runuser", "systemctl", "findmnt", "tune2fs", "stat")
GUARDED = (*STAND_INS, "sudo", "dpkg", "reboot", "shutdown", "timeout", "resize2fs", "df")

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

# The boot disk: its device, the calls that look at it, and what is kept of it for root, in 4 KiB blocks.
DEVICE = "/dev/nvme0n1p1"
FIND = "findmnt\t-n\t-o\tFSTYPE,SOURCE\t/"
LIST = "tune2fs\t-l\t" + DEVICE
RESERVE = "tune2fs\t-r\t%d\t" + DEVICE
ROOM = "stat\t-f\t-c\t%a %S\t/"
KEPT = 65536
GIB = 1 << 30
NOT_KEPT = "Could not keep 256 MiB of the boot disk for root; continuing: "
NOT_READ = "The boot disk's free space could not be read; continuing: "
NOT_PATCHED = (
    "Not patched: %d MiB of the boot disk is free and a patch run needs 1024 MiB. "
    "Delete files, or old packages with: sudo apt-get autoremove --purge. "
    "Then run: sudo systemctl start agentspace-patch, which can restart the host"
)

# What the real tune2fs 1.47.2 lists, with the lines whose words are near to the two that the script reads.
VERSION = "tune2fs 1.47.2 (1-Jan-2025)"
LISTING = """\
Filesystem volume name:   cloudimg-rootfs
Filesystem OS type:       Linux
Inode count:              1548288
Block count:              2882043
%sOverhead clusters:        117961
Free blocks:              1283411
First block:              0
%sFragment size:            4096
Reserved GDT blocks:      254
Blocks per group:         32768
Flex block group size:    16
Reserved blocks uid:      0 (user root)
Reserved blocks gid:      0 (group root)
"""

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
        self.disk()

    def at(self, *path):
        return os.path.join(self.root, *path)

    def write(self, path, text):
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(text)

    def on(self, name, lines):
        """What the stand-in `name` does once it has written its call: lines of sh, after those it has."""
        with open(os.path.join(self.hooks, name), "a", encoding="utf-8") as fh:
            fh.write(lines)

    def disk(self, kept: int | None = KEPT, block: int | None = 4096, kind="ext4", free=5 * GIB):
        """The boot disk that the stand-ins tell of; None leaves its line out of tune2fs's list."""
        listing = LISTING % (
            "" if kept is None else "Reserved block count:     %d\n" % kept,
            "" if block is None else "Block size:               %d\n" % block,
        )
        for name, lines in (
            ("findmnt", "echo %s\n" % sh_quote("%-6s %s" % (kind, DEVICE))),
            (
                "tune2fs",
                "echo %s >&2\nif [ $1 = -l ]; then printf %%s %s; fi\n" % (sh_quote(VERSION), sh_quote(listing)),
            ),
            ("stat", "echo %s\n" % sh_quote("%d %d" % (free // (block or 4096), block or 4096))),
        ):
            self.write(os.path.join(self.hooks, name), lines)

    def fails(self, name, words, first=""):
        """The stand-in `name` says `words` on stderr and ends with 3, for the calls whose first word is `first`."""
        path = os.path.join(self.hooks, name)
        with open(path, encoding="utf-8") as fh:
            sound = fh.read()
        self.write(
            path,
            "case ${1-} in %s*) printf '%%s\\n' %s >&2; exit 3 ;; esac\n%s"
            % (first, " ".join(map(sh_quote, words)), sound),
        )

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
        self.disk()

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
        """run_whole on a sound boot disk: the looks at it MUST be the first calls, and are not returned."""
        rc, calls = self.run_whole()
        self.assertEqual(calls[:3], [FIND, LIST, ROOM])
        self.assertNotIn("boot disk", self.out + self.err)
        return rc, calls[3:]

    def run_whole(self):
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
        left = [n for n in os.listdir(self.state) if n not in ("patched", "patch-why")]
        self.assertEqual(left, [], "Left beside the marker and the reason")
        return r.returncode, calls

    def patched(self):
        return os.path.exists(self.marker)

    def reason(self):
        """What the run left for the set-up to pass on, or None."""
        path = os.path.join(self.state, "patch-why")
        if not os.path.exists(path):
            return None
        with open(path, encoding="utf-8") as fh:
            return fh.read()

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


class PatchKeepsRoomForRoot(PatchBase):
    """The run's first act."""

    def check_run(self, disk_calls, line=None):
        """A whole sound run whose looks at the boot disk are `disk_calls`, and what it says of the disk."""
        rc, calls = self.run_whole()
        self.assertEqual(calls, [*disk_calls, ROOM, *APT_ALL, SNAP, TOOLS])
        self.assertEqual((rc, self.err, self.patched()), (0, "", True))
        said = [text for text in self.out.splitlines() if "boot disk" in text]
        self.assertEqual(said, [] if line is None else [line])
        # The first act, so what it says is the run's first line, and it is one line.
        self.assertEqual(self.out.splitlines().index("Updating package lists"), len(said))

    def test_a_reserve_that_is_not_256_mib_is_set(self):
        # (plants pl14-set-after-apt, pl17-block-size-taken-for-granted, pl24-set-only-when-0) A new host's; a
        # grow's share, as it was measured; one that is a part of the right number, and one it is a part of.
        for kept, block, want in (
            (0, 4096, 65536),
            (191364, 4096, 65536),
            (6553, 4096, 65536),
            (655360, 4096, 65536),
            (0, 1024, 262144),
            (65536, 1024, 262144),
            (65536, 2048, 131072),
            (0, 65536, 4096),
            (None, 4096, 65536),
        ):
            with self.subTest(kept=kept, block=block):
                self.forget()
                self.disk(kept=kept, block=block)
                self.check_run([FIND, LIST, RESERVE % want])

    def test_a_reserve_that_is_right_is_not_written_again(self):
        # (plant pl16-written-each-time)
        for kept, block in ((65536, 4096), (262144, 1024)):
            with self.subTest(block=block):
                self.forget()
                self.disk(kept=kept, block=block)
                self.check_run([FIND, LIST])

    def test_a_failure_is_one_line_and_the_run_goes_on(self):
        # (plants pl15-a-failure-ends-the-run, pl23-any-file-system)
        refused = ("tune2fs: Permission denied while trying to open %s" % DEVICE, "No valid superblock.")
        said = "%s %s %s" % (VERSION, *refused)
        for name, first, words, calls, line in (
            ("tune2fs", "-l", (VERSION, *refused), [FIND, LIST], "tune2fs -l failed (exit 3) " + said),
            ("tune2fs", "-r", (VERSION, *refused), [FIND, LIST, RESERVE % KEPT], "tune2fs -r failed (exit 3) " + said),
            (
                "findmnt",
                "",
                ("findmnt: can't read", "the table"),
                [FIND],
                "findmnt failed (exit 3) findmnt: can't read the table",
            ),
        ):
            with self.subTest(name=name, first=first):
                self.forget()
                self.disk(kept=0)
                self.fails(name, words, first)
                self.check_run(calls, NOT_KEPT + line)
        with self.subTest("Another file system"):
            self.forget()
            self.disk(kept=0, kind="xfs")
            self.check_run([FIND], NOT_KEPT + "its file system is xfs, not ext4")
        with self.subTest("No answer"):
            self.forget()
            self.write(os.path.join(self.hooks, "findmnt"), "")
            self.check_run([FIND], NOT_KEPT + "its file system is unknown, not ext4")
        with self.subTest("No block size"):
            self.forget()
            self.disk(kept=0, block=None)
            self.check_run([FIND, LIST], NOT_KEPT + "tune2fs -l gave no block size")

    def test_it_comes_before_all_else_also_in_a_run_that_then_fails(self):
        # (plants pl14-set-after-apt, pl25-set-after-mkdir)
        self.disk(kept=0)
        self.when("update", ("E: No network",))
        rc, calls = self.run_whole()
        self.assertEqual((rc, calls), (100, [FIND, LIST, RESERVE % KEPT, ROOM, UPDATE]))
        with self.subTest("The state folder cannot be made"):
            self.forget()
            self.disk(kept=0)
            shutil.rmtree(self.at("lib-agentspace"))
            self.write(self.at("lib-agentspace"), "")
            rc, calls = self.run_whole()
            self.assertEqual((rc, calls), (1, [FIND, LIST, RESERVE % KEPT]))


class PatchLeavesRootsRoom(PatchBase):
    """The look at what is free, before apt."""

    def test_too_little_free_ends_the_run_before_apt(self):
        # (plants pl18-look-after-update, pl19-compared-the-wrong-way-round, pl20-free-counted-with-roots,
        # pl21-marker-left, pl22-ends-with-0)
        for free, block, mib in ((GIB - 4096, 4096, 1023), (0, 4096, 0), (GIB - 1024, 1024, 1023)):
            with self.subTest(free=free, block=block):
                self.forget()
                os.makedirs(self.state, exist_ok=True)
                self.write(self.marker, "")
                self.disk(kept=256 * 1024 * 1024 // block, free=free, block=block)
                rc, calls = self.run_whole()
                self.assertEqual((rc, calls), (1, [FIND, LIST, ROOM]))
                self.assertEqual((self.out, self.err), ("", NOT_PATCHED % mib + "\n"))
                self.assertFalse(self.patched())
                self.assertEqual(self.reason(), NOT_PATCHED % mib + "\n")

    def test_the_reason_goes_with_the_next_run_whatever_its_end(self):
        # (plant pl28-reason-stays)
        for status in (0, 100):
            with self.subTest(status=status):
                self.forget()
                os.makedirs(self.state, exist_ok=True)
                self.write(os.path.join(self.state, "patch-why"), "An earlier run's\n")
                self.write(os.path.join(self.hooks, "apt-get"), "exit %d\n" % status)
                self.assertEqual(self.run_whole()[0], status)
                self.assertIsNone(self.reason())

    def test_1_gib_free_is_enough(self):
        # (plant pl26-1-gib-is-too-little)
        for block in (4096, 1024):
            with self.subTest(block=block):
                self.forget()
                self.disk(kept=256 * 1024 * 1024 // block, free=GIB, block=block)
                rc, calls = self.run_patch()
                self.assertEqual((rc, calls, self.patched()), (0, [*APT_ALL, SNAP, TOOLS], True))

    def test_free_space_that_cannot_be_read_does_not_end_the_run(self):
        # (plant pl27-unread-ends-the-run)
        for words, status, said in (
            ("stat: cannot read '/'", 3, "stat: cannot read '/'"),
            ("? 4096", 0, "? 4096"),
            ("", 0, ""),
        ):
            with self.subTest(words=words):
                self.forget()
                self.write(os.path.join(self.hooks, "stat"), "echo %s >&2\nexit %d\n" % (sh_quote(words), status))
                rc, calls = self.run_whole()
                self.assertEqual((rc, calls), (0, [FIND, LIST, ROOM, *APT_ALL, SNAP, TOOLS]))
                self.assertEqual((self.out.splitlines()[0], self.err), (NOT_READ + said, ""))
                self.assertTrue(self.patched())


class PatchNamesTheWaitForAptsLocks(unittest.TestCase):
    def test_the_shipped_script_waits_600_seconds_at_most_and_5_between_two_tries(self):
        with open(SCRIPT, encoding="utf-8") as fh:
            lines = fh.read().split("\n")
        self.assertEqual(
            [line for line in lines if re.match(r"\s*apt_lock_(limit|pause)=", line)],
            [LOCK_LIMIT_LINE, LOCK_PAUSE_LINE],
        )

    def test_the_shipped_script_names_its_two_sizes_once(self):
        with open(SCRIPT, encoding="utf-8") as fh:
            lines = fh.read().split("\n")
        self.assertEqual(
            [line for line in lines if re.match(r"\s*(root_reserve|patch_room)_mib=", line)],
            ["root_reserve_mib=256", "patch_room_mib=1024"],
        )

    def test_the_shipped_script_calls_apt_get_in_one_place(self):
        # (plant pl10-a-call-beside-the-function)
        with open(SCRIPT, encoding="utf-8") as fh:
            lines = [line.strip() for line in fh if not line.lstrip().startswith("#")]
        # The script is root's and has no sudo: a line with it is what a person is told to type.
        calls = [line for line in lines if re.search(r"(^|[\s;(])(?<!sudo )apt-get\s", line)]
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

    def test_the_limit_adds_up_over_three_calls_that_wait(self):
        # (plant pl31-only-the-last-wait-counts) The first two waits take 4 of the 8 seconds or more, so the clean
        # has 4 or less, and tries 5 times at most. With the first wait forgotten it would try 8 times.
        self.lock_limit = 8
        self.when("update", LISTS_LINES, times=3)
        self.when("dist-upgrade", ARCHIVES_LINES, times=1)
        self.when("clean", ARCHIVES_LINES, times=50)
        rc, calls = self.run_patch()
        self.assertEqual(rc, 100)
        self.assertIn(calls.count(CLEAN), (1, 2, 3, 4, 5))


class RealTune2fs(unittest.TestCase):
    """The script's own function around the real tune2fs, on an image file made by the real mkfs.ext4."""

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest("Runs only as a user other than root")
        tools = {name: shutil.which(name, path="/usr/sbin:/sbin") for name in ("mkfs.ext4", "tune2fs")}
        missing = [name for name, path in tools.items() if path is None]
        if missing:
            self.skipTest("There is no %s here" % " and no ".join(missing))
        self.mkfs, self.tune2fs = str(tools["mkfs.ext4"]), str(tools["tune2fs"])
        self.root = tempfile.mkdtemp(prefix="patch-real-ext4-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.image = os.path.join(self.root, "image")
        bin_ = os.path.join(self.root, "bin")
        os.mkdir(bin_)
        os.symlink(self.tune2fs, os.path.join(bin_, "tune2fs"))
        with open(os.path.join(bin_, "findmnt"), "w", encoding="utf-8") as fh:
            fh.write("#!/bin/sh\necho ext4 %s\n" % sh_quote(self.image))
        os.chmod(os.path.join(bin_, "findmnt"), stat.S_IRWXU)
        with open(SCRIPT, encoding="utf-8") as fh:
            text = fh.read()
        found = re.findall(r"^keep_room_for_root\(\) \{\n.*?^\}\n", text, re.M | re.S)
        sizes = re.findall(r"^root_reserve_mib=.*\n", text, re.M)
        self.assertEqual((len(found), len(sizes)), (1, 1), "The function and its size in the script")
        self.program = os.path.join(self.root, "program")
        with open(self.program, "w", encoding="utf-8") as fh:
            fh.write("set -euo pipefail\n%s%skeep_room_for_root\n" % (sizes[0], found[0]))
        self.bin = bin_

    def run_tool(self, *argv):
        r = subprocess.run(
            argv,
            env={"PATH": self.bin, "LC_ALL": "C"},
            cwd=self.root,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            timeout=60,
        )
        return r.returncode, r.stdout, r.stderr

    def kept(self):
        rc, out, _ = self.run_tool(self.tune2fs, "-l", self.image)
        self.assertEqual(rc, 0)
        return re.findall(r"^Reserved block count: +(\d+)$", out, re.M)

    def test_the_reserve_that_is_set_reads_back(self):
        # (plants pl16-written-each-time, pl17-block-size-taken-for-granted) The image is 1 GiB, with no room in it
        # taken on this disk.
        for block, before, want in ((4096, 0, 65536), (4096, 100000, 65536), (1024, 0, 262144)):
            with self.subTest(block=block, before=before):
                with open(self.image, "wb") as fh:
                    fh.truncate(GIB)
                made = self.run_tool(self.mkfs, "-q", "-F", "-m", "0", "-b", str(block), self.image)
                self.assertEqual(made[0], 0)
                self.assertEqual(self.run_tool(self.tune2fs, "-r", str(before), self.image)[0], 0)
                self.assertEqual(self.kept(), [str(before)])
                bash = str(shutil.which("bash", path=SYSTEM_PATH))
                self.assertEqual(self.run_tool(bash, self.program), (0, "", ""))
                self.assertEqual(self.kept(), [str(want)])
                # The second time it writes nothing.
                then = os.stat(self.image).st_mtime_ns
                self.assertEqual(self.run_tool(bash, self.program), (0, "", ""))
                self.assertEqual((self.kept(), os.stat(self.image).st_mtime_ns), ([str(want)], then))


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
