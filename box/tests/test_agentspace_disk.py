"""Tests for box/system/agentspace-disk, the program that sets up, lets go of and mounts at boot the
data disks a project adds to a Linux host, for its unit and for install.sh's step that installs them
(E1.15-T02-S09, #0567; D209 X3 to X15; D206 E2 to E6), for disks with a name (E1.16-T01-S07, #0607;
D219 N1 to N4), for giving a disk that is there a new name (E1.16-T02-S04, #0611; D219 N5, N6, N8),
and for fast scratch (E1.22-T02-S02, #0711; D257 F7 to F10 and R3; D258 P4).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_disk.py

Every expectation is written from the stories' contracts (C1 to C10, H1 to H8 for a name, and #0611's C1 to
C9 for rename, which the Rename classes cite), never from the program's or the script's code. AGENTSPACE_DISK_PROGRAM and AGENTSPACE_INSTALL_SH name a copy to test in place of
../system/agentspace-disk and ../system/install.sh, which is how a planted copy is tried, and
AGENTSPACE_DISK_SYSTEM names a copy of ../system for the text checks of the unit and the seams. Each
"Plants:" comment names the planted copies its case catches.

**Nothing here touches this host's disks or mounts.** `Rig.env` is the one place the program's
environment is built: it always sets AGENTSPACE_DISK_ROOT to a throwaway folder, and its PATH holds
the case's stand-in folder alone. The program MUST NOT be run without that seam.

- **A disk** is a sparse regular file at <root>/dev/<name>, with <root>/sys/block/<name>/ made to
  match. A new one holds noise, with zero ends of 4 KiB on EBS and 16 KiB on instance storage.
- **mkfs.ext4, blkid, e2fsck and resize2fs are the real ones**, run over that file, behind a stand-in
  that records each call.
- **mount, umount and chattr are stand-ins.** A remount changes the mount's options and the file
  system's own, as a real one does. A mount moves the empty place aside, moves the disk's
  content folder into its name and adds a line to <root>/proc/self/mountinfo; umount undoes it.
  chattr records which folders are immutable, by inode.
- **git is the real /usr/bin/git**, in repositories made inside the content folder, each with HOME
  and GIT_CONFIG_NOSYSTEM pointed at the throwaway folder. The program's own git takes the home of
  the user the tests run as (C6), so that user's git settings reach its look.

The only processes signalled are ones a case started: the program itself (a stand-in ends it, to
stop a run after a step), the programs that hold a disk busy, and a filter's own background child.
"""

import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import stat
import struct
import subprocess
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SYSTEM = os.path.normpath(os.path.join(HERE, os.pardir, "system"))
PROGRAM = os.path.abspath(os.environ.get("AGENTSPACE_DISK_PROGRAM", os.path.join(SYSTEM, "agentspace-disk")))
SCRIPT = os.path.abspath(os.environ.get("AGENTSPACE_INSTALL_SH", os.path.join(SYSTEM, "install.sh")))
UNIT_SYSTEM = os.path.abspath(os.environ.get("AGENTSPACE_DISK_SYSTEM", SYSTEM))
UNIT = "agentspace-disks.service"
FILES_LIST = os.path.normpath(
    os.path.join(HERE, os.pardir, os.pardir, "crates", "agentspace-platforms", "box_system.files")
)
AS_ROOT = os.geteuid() == 0

MIB = 1 << 20
SIZE = 1 << 30  # A test disk: 1 GiB, sparse.
HEAD = 32 * MIB  # The spans C4's rule reads on a disk with no file system.
TAIL = 2 * MIB
VOL_D = "vol-0d0d0d0d0d0d0d0d0"
VOL_E = "vol-0e0e0e0e0e0e0e0e0"
VOL_F = "vol-0f0f0f0f0f0f0f0f0"
VOL_BOOT = "vol-0b0b0b0b0b0b0b0b0"
VOL_GONE = "vol-0999999999999999a"

# Random once for the file: noise by C4's rule with a probability of failure that is nothing.
NOISE_HEAD = os.urandom(HEAD)
NOISE_TAIL = os.urandom(TAIL)

# What a mkfs.ext4 of the program's MUST be given, but for the device (C4). Under the seam the IDs are
# the ones the program runs as (C9).
MKFS_OPTIONS = ["-q", "-m", "0", "-E", "nodiscard,root_owner=%d:%d" % (os.getuid(), os.getgid())]

FIRST_LINE = "Disk D: holds work that is only there, so it was not removed:"
LAST_LINE = (
    "  Not looked for: files that git ignores, commits that no branch, head or stash holds (a tag's "
    "alone too), and anything outside a repository."
)
CHANGES = "changes not committed"
UNTRACKED = "untracked files"
STASH = "a stash"
DETACHED = "a detached head has commits that no remote-tracking branch holds"
HIDDEN = "files that git was told not to look at"
UNFINISHED = "a rebase, an am or a bisect that has not ended"
UNREAD = "git could not read it"


def branch(name):
    return "branch %s has commits that no remote-tracking branch holds" % name


# ---------------------------------------------------------------------------------------------
# The stand-ins
# ---------------------------------------------------------------------------------------------

# One script for every stand-in; its name says which it is. It reads state/config.json, records the
# call with what the host looks like at that moment, applies the case's rules, and then does the
# tool's work: the real one for mkfs.ext4, blkid, e2fsck and resize2fs.
STANDIN = r'''#!/usr/bin/python3 -I
import fcntl, json, os, re, signal, subprocess, sys, time

NAME = os.path.basename(sys.argv[0])
TOP = os.path.dirname(os.path.dirname(os.path.abspath(sys.argv[0])))
ROOT = os.path.join(TOP, "root")
STATE = os.path.join(TOP, "state")
ARGS = sys.argv[1:]
MOUNTINFO = os.path.join(ROOT, "proc", "self", "mountinfo")
REAL = {"mkfs.ext4": "/usr/sbin/mkfs.ext4", "blkid": "/usr/sbin/blkid",
        "e2fsck": "/usr/sbin/e2fsck", "resize2fs": "/usr/sbin/resize2fs"}


def load(name, default):
    try:
        with open(os.path.join(STATE, name)) as fh:
            return json.load(fh)
    except (OSError, ValueError):
        return default


def save(name, value):
    path = os.path.join(STATE, name)
    with open(path + ".new", "w") as fh:
        json.dump(value, fh)
    os.replace(path + ".new", path)


def key(path):
    st = os.lstat(path)
    return [st.st_dev, st.st_ino]


def mounts():
    out = []
    with open(MOUNTINFO) as fh:
        for line in fh:
            f = line.split()
            dash = f.index("-")
            out.append({"point": f[4], "opts": f[5].split(","), "dev": f[dash + 2], "line": line})
    return out


def place(letter):
    path = os.path.join(ROOT, "data", letter)
    if not os.path.lexists(path):
        return {"exists": False}
    isdir = os.path.isdir(path) and not os.path.islink(path)
    return {"exists": True, "dir": isdir, "immutable": key(path) in load("immutable.json", []),
            "entries": len(os.listdir(path)) if isdir else None}


def listed(*parts):
    try:
        return sorted(os.listdir(os.path.join(ROOT, *parts)))
    except OSError:
        return []


def records():
    out = {}
    for name in listed("var", "lib", "agentspace", "disks"):
        try:
            with open(os.path.join(ROOT, "var", "lib", "agentspace", "disks", name)) as fh:
                out[name] = fh.read()
        except OSError:
            pass
    return out


def lock_held():
    try:
        fd = os.open(os.path.join(ROOT, "run", "agentspace", "disks.lock"), os.O_RDONLY)
    except OSError:
        return False
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return False
    except OSError:
        return True
    finally:
        os.close(fd)


try:
    stdin = os.readlink("/proc/self/fd/0")
except OSError:
    stdin = "?"
record = {"tool": NAME, "args": ARGS, "stdin": stdin, "t": time.monotonic(),
          "places": {x: place(x) for x in {*"defg", *listed("data")}},
          "records": records(), "lock": lock_held(),
          "scratch_mark": os.path.lexists(os.path.join(ROOT, "var", "lib", "agentspace", "fast-scratch")),
          "mounts": [[m["dev"], m["point"], m["opts"]] for m in mounts()]}
with open(os.path.join(STATE, "calls"), "a") as fh:
    fh.write(json.dumps(record) + "\n")


def is_program(pid):
    """Whether the process is the program under test, the only one this stand-in may signal."""
    try:
        with open("/proc/%d/cmdline" % pid, "rb") as fh:
            words = fh.read().split(b"\0")
    except OSError:
        return False
    return load("config.json", {}).get("program", "").encode() in words


def end_the_run():
    pid = os.getppid()
    if is_program(pid):
        os.kill(pid, signal.SIGKILL)
    sys.exit(0)


def act(action):
    kind = action[0]
    if kind == "write":
        with open(action[1], "w") as fh:
            fh.write(action[2])
    elif kind == "sys":
        with open(os.path.join(ROOT, "sys", "block", action[1], action[2]), "w") as fh:
            fh.write(action[3])
    elif kind == "raw-open":
        folder = os.path.join(ROOT, "proc", "123", "fd")
        os.makedirs(folder)
        os.symlink(ARGS[-1] if NAME == "mkfs.ext4" else ARGS[-2], os.path.join(folder, "0"))
    elif kind == "mountinfo":
        with open(MOUNTINFO, "a") as fh:
            fh.write(action[1] + "\n")


rules = load("config.json", {}).get("rules", [])
used = load("used.json", {})
rule = {}
for i, r in enumerate(rules):
    joined = " ".join(ARGS)

    def has(word):
        return re.search(r"(?<![A-Za-z0-9])%s(?![A-Za-z0-9])" % re.escape(word), joined)

    if r["tool"] == NAME and all(has(w) for w in r.get("match", [])) \
            and not any(has(w) for w in r.get("without", [])) \
            and used.get(str(i), 0) < r.get("times", 1000):
        used[str(i)] = used.get(str(i), 0) + 1
        save("used.json", used)
        rule = r
        break
for action in rule.get("do", []):
    act(action)
if rule.get("kill") == "before":
    end_the_run()
if "code" in rule:
    sys.stdout.write(rule.get("stdout", ""))
    sys.stderr.write(rule.get("stderr", ""))
    sys.exit(rule["code"])


def options():
    opts, types, pos = [], None, []
    i = 0
    while i < len(ARGS):
        a = ARGS[i]
        if a in ("-o", "--options"):
            opts += ARGS[i + 1].split(",")
            i += 1
        elif a.startswith("--options="):
            opts += a.split("=", 1)[1].split(",")
        elif a.startswith("-o") and len(a) > 2:
            opts += a[2:].split(",")
        elif a in ("-t", "--types"):
            types = ARGS[i + 1]
            i += 1
        elif a.startswith("--types="):
            types = a.split("=", 1)[1]
        elif a.startswith("-t") and len(a) > 2:
            types = a[2:]
        elif a in ("-r", "--read-only"):
            opts.append("ro")
        elif a == "--":
            pos += ARGS[i + 1:]
            break
        elif not a.startswith("-"):
            pos.append(a)
        i += 1
    return opts, types, pos


def write_mounts(lines):
    with open(MOUNTINFO + ".new", "w") as fh:
        fh.write("".join(lines))
    os.replace(MOUNTINFO + ".new", MOUNTINFO)


def fail(code, text):
    sys.stderr.write("%s: %s\n" % (NAME, text))
    sys.exit(code)


def do_mount():
    opts, _, pos = options()
    table = mounts()
    if "remount" in opts:
        target = pos[-1].rstrip("/")
        found = [m for m in table if target in (m["point"], m["dev"])]
        if not found:
            fail(32, "mount point not mounted")
        m = found[-1]
        flag = "ro" if "ro" in opts else "rw"
        fields = m["line"].split()
        fields[5] = ",".join([flag] + [o for o in fields[5].split(",") if o not in ("ro", "rw")])
        # The file system's own state, which a rule can leave as another mount of it would.
        fields[-1] = rule.get("superblock", flag)
        write_mounts([(" ".join(fields) + "\n") if x["line"] == m["line"] else x["line"]
                      for x in table])
        return
    if len(pos) != 2:
        fail(1, "the stand-in wants a device and a folder")
    dev, target = pos[0], pos[1].rstrip("/")
    name = os.path.basename(dev)
    if not os.path.isdir(target) or os.path.islink(target) or os.path.dirname(dev) != os.path.join(ROOT, "dev"):
        fail(32, "no such folder or device")
    with open(os.path.join(ROOT, "sys", "block", name, "dev")) as fh:
        number = fh.read().strip()
    content = os.path.join(TOP, "content", name)
    os.makedirs(content, exist_ok=True)
    aside = os.path.join(TOP, "aside", name)
    os.rename(target, aside)
    os.rename(content, target)
    flag = "ro" if "ro" in opts else "rw"
    with open(MOUNTINFO, "a") as fh:
        fh.write("%d 22 %s / %s %s,relatime shared:%d - ext4 %s %s\n"
                 % (30 + len(table), number, target, flag, 2 + len(table), dev, flag))


def do_umount():
    _, _, pos = options()
    target = pos[-1].rstrip("/")
    table = mounts()
    found = [m for m in table if target in (m["point"], m["dev"]) and m["point"] != ROOT]
    if not found:
        fail(32, "not mounted")
    m = found[-1]
    name = os.path.basename(m["dev"])
    os.rename(m["point"], os.path.join(TOP, "content", name))
    os.rename(os.path.join(TOP, "aside", name), m["point"])
    write_mounts([x["line"] for x in table if x["line"] != m["line"]])


def do_chattr():
    held = load("immutable.json", [])
    flags = [a for a in ARGS if a in ("+i", "-i")]
    paths = [a for a in ARGS if not a.startswith(("-", "+"))]
    if len(flags) != 1 or not paths:
        fail(1, "the stand-in takes +i or -i and a path")
    for path in paths:
        if not os.path.lexists(path):
            fail(1, "No such file or directory")
        k = key(path)
        held = [h for h in held if h != k] + ([k] if flags[0] == "+i" else [])
    save("immutable.json", held)


if NAME in REAL:
    after = rule.get("kill") == "after" or "then" in rule or "append" in rule
    if not after:
        sys.stdout.flush()
        os.execv(REAL[NAME], [REAL[NAME]] + ARGS)
    done = subprocess.run([REAL[NAME]] + ARGS, stdin=subprocess.DEVNULL, capture_output=True)
    sys.stdout.write(done.stdout.decode("utf-8", "replace").rstrip("\n") + rule.get("append", "") + "\n")
    sys.stderr.write(done.stderr.decode("utf-8", "replace"))
    sys.stdout.flush()
    for action in rule.get("then", []):
        act(action)
    if rule.get("kill") == "after":
        end_the_run()
    sys.exit(rule.get("then_code", done.returncode))
if not rule.get("skip"):
    {"mount": do_mount, "umount": do_umount, "chattr": do_chattr}[NAME]()
if rule.get("kill") == "after":
    end_the_run()
'''

# What e2fsck -p says, with exit 4, of a file system that it cannot mend by itself. The reason is on stderr.
FSCK_ERRORS = {
    "stdout": "/dev/nvme1n1 contains a file system with errors, check forced.\n",
    "stderr": "\n\n/dev/nvme1n1: UNEXPECTED INCONSISTENCY; RUN fsck MANUALLY.\n\t(i.e., without -a or -p options)\n",
}

TOOLS = ("mkfs.ext4", "blkid", "e2fsck", "resize2fs", "mount", "umount", "chattr")


def digest(path):
    """A hash of every byte a disk holds: its size and each 4 KiB block that is not all zero, with its
    place. A block that was never written and one that holds zeros read the same, and a file system
    MAY report either as a span of data, so the spans alone MUST NOT change the hash."""
    h = hashlib.sha256()
    fd = os.open(path, os.O_RDONLY)
    try:
        size, off = os.fstat(fd).st_size, 0
        h.update(struct.pack("<Q", size))
        while off < size:
            try:
                start = os.lseek(fd, off, os.SEEK_DATA)
            except OSError:
                break
            end = os.lseek(fd, start, os.SEEK_HOLE)
            at = start - start % 4096
            while at < end:
                piece = os.pread(fd, MIB, at)
                if not piece:
                    break
                for i in range(0, len(piece), 4096):
                    block = piece[i : i + 4096]
                    if block.count(0) != len(block):
                        h.update(struct.pack("<Q", at + i))
                        h.update(block)
                at += len(piece)
            off = max(at, end)
    finally:
        os.close(fd)
    return h.hexdigest()


def read_text(path):
    with open(path, encoding="utf-8", errors="replace") as fh:
        return fh.read()


def patch(path, offset, data):
    fd = os.open(path, os.O_WRONLY)
    try:
        os.pwrite(fd, data, offset)
    finally:
        os.close(fd)


def alive(pid):
    try:
        with open("/proc/%d/stat" % pid) as fh:
            return fh.read().rsplit(")", 1)[1].split()[0] not in "ZX"
    except OSError:
        return False


class Result:
    def __init__(self, code, out, err, seconds):
        self.code, self.out, self.err, self.seconds = code, out, err, seconds

    def outs(self):
        return self.out.splitlines()

    def errs(self):
        return self.err.splitlines()


def option(disk):
    """How the command line says a disk: by its letter, or by its name."""
    return ["--letter" if len(disk) == 1 else "--name", disk]


class Rig:
    """A throwaway host: its /sys, /proc, /dev, /data and state under `root`, and beside it the
    stand-ins, each disk's content, and the repositories' remotes. A `letter` MAY be a disk's name."""

    def __init__(self, case: unittest.TestCase):
        self.case = case
        self.top = os.path.realpath(tempfile.mkdtemp(prefix="disk-test-"))
        case.addCleanup(self.remove)
        self.root = os.path.join(self.top, "root")
        for name in (
            "root/sys/block",
            "root/proc/self",
            "root/dev",
            "state",
            "bin",
            "content",
            "aside",
            "remotes",
            "outside",
            "home",
            "tmp",
        ):
            os.makedirs(os.path.join(self.top, name))
        for tool in TOOLS:
            path = os.path.join(self.top, "bin", tool)
            with open(path, "w") as fh:
                fh.write(STANDIN)
            os.chmod(path, 0o755)
        self.rules = []
        self.majors = {}
        self.write_config()
        # The boot disk, with a partition, mounted at the root; and a loop device with no serial.
        boot = os.path.join(self.root, "sys", "block", "nvme0n1")
        for sub in ("device", "holders", "nvme0n1p1"):
            os.makedirs(os.path.join(boot, sub))
        for name, text in (
            ("device/serial", VOL_BOOT.replace("-", "") + "\n"),
            ("size", "41943040\n"),
            ("dev", "259:0\n"),
        ):
            with open(os.path.join(boot, name), "w") as fh:
                fh.write(text)
        os.makedirs(os.path.join(self.root, "sys", "block", "loop0", "holders"))
        with open(self.mountinfo, "w") as fh:
            fh.write("22 1 259:0 / %s rw,relatime shared:1 - ext4 %s/dev/nvme0n1p1 rw\n" % (self.root, self.root))

    def remove(self):
        # A case that left a folder unreadable MUST NOT leave the tree behind.
        for folder, names, _ in os.walk(self.top):
            for name in names:
                path = os.path.join(folder, name)
                if not os.path.islink(path):
                    try:
                        os.chmod(path, os.stat(path).st_mode | 0o700)
                    except OSError:
                        pass
        shutil.rmtree(self.top, ignore_errors=True)

    # ---- Paths ----

    @property
    def mountinfo(self):
        return os.path.join(self.root, "proc", "self", "mountinfo")

    def place(self, letter="d"):
        return os.path.join(self.root, "data", letter)

    def dev(self, name="nvme1n1"):
        return os.path.join(self.root, "dev", name)

    def record_path(self, letter="d"):
        return os.path.join(self.root, "var", "lib", "agentspace", "disks", letter)

    def record(self, letter="d"):
        try:
            return read_text(self.record_path(letter))
        except OSError:
            return None

    def set_record(self, volume, letter="d"):
        os.makedirs(os.path.dirname(self.record_path(letter)), exist_ok=True)
        with open(self.record_path(letter), "w") as fh:
            fh.write(volume + "\n")

    def write_config(self):
        with open(os.path.join(self.top, "state", "config.json"), "w") as fh:
            json.dump({"program": PROGRAM, "rules": self.rules}, fh)

    def rule(self, tool, **more):
        self.rules.append(dict(tool=tool, **more))
        self.write_config()

    def no_rules(self):
        self.rules = []
        self.write_config()
        path = os.path.join(self.top, "state", "used.json")
        if os.path.exists(path):
            os.remove(path)

    # ---- Disks ----

    def disk(self, volume=VOL_D, name="nvme1n1", size=SIZE, holds="new", serial=None, number=None):
        """A disk of the host: `new`, `zero` or `ext4`."""
        sys_dir = os.path.join(self.root, "sys", "block", name)
        for sub in ("device", "holders"):
            os.makedirs(os.path.join(sys_dir, sub), exist_ok=True)
        dev = self.dev(name)
        with open(dev, "wb") as fh:
            fh.truncate(size)
        if holds == "new":
            patch(dev, 0, NOISE_HEAD)
            patch(dev, 0, bytes(4096))
            patch(dev, size - TAIL, NOISE_TAIL)
            patch(dev, size - 4096, bytes(4096))
        elif holds == "ext4":
            self.mkfs(dev)
        number = number or "259:%d" % (1 + len(self.majors))
        self.majors[name] = number
        self.sys_write(name, "size", "%d\n" % (size // 512))
        self.sys_write(name, "dev", number + "\n")
        # The serial last: a program that is waiting finds the disk only once it is whole.
        self.sys_write(name, "device/serial", (serial if serial is not None else volume.replace("-", "")) + "\n")
        return dev

    def mkfs(self, dev, tool="/usr/sbin/mkfs.ext4"):
        subprocess.run([tool, "-q", "-F", dev], stdin=subprocess.DEVNULL, check=True, capture_output=True, timeout=60)

    def sys_write(self, name, entry, text):
        with open(os.path.join(self.root, "sys", "block", name, entry), "w") as fh:
            fh.write(text)

    def grow(self, size, name="nvme1n1"):
        with open(self.dev(name), "r+b") as fh:
            fh.truncate(size)
        self.sys_write(name, "size", "%d\n" % (size // 512))

    def mounts(self):
        out = []
        for line in read_text(self.mountinfo).splitlines():
            f = line.split()
            out.append((f[f.index("-") + 2], f[4], f[5].split(",")[0]))
        return out

    def superblock(self):
        """Whether the disk's own file system is ro or rw, whatever its mount says."""
        return read_text(self.mountinfo).splitlines()[-1].split()[-1]

    def mounted(self, letter="d"):
        """(device, ro or rw) of what is mounted at the letter's place, or None."""
        found = [(dev, mode) for dev, point, mode in self.mounts() if point == self.place(letter)]
        return found[-1] if found else None

    def immutable(self, path):
        st = os.lstat(path)
        try:
            with open(os.path.join(self.top, "state", "immutable.json")) as fh:
                held = json.load(fh)
        except OSError:
            held = []
        return [st.st_dev, st.st_ino] in held

    def run_tool(self, tool, *args):
        subprocess.run(
            [os.path.join(self.top, "bin", tool), *args],
            env={"PATH": "/usr/bin:/bin"},
            stdin=subprocess.DEVNULL,
            check=True,
            capture_output=True,
            timeout=30,
        )

    def make_place(self, letter="d"):
        """The place as a set-up leaves it with nothing mounted: empty and immutable."""
        os.makedirs(self.place(letter), mode=0o755)
        os.chmod(os.path.join(self.root, "data"), 0o755)
        self.run_tool("chattr", "+i", self.place(letter))

    def set_up_state(self, volume=VOL_D, name="nvme1n1", letter="d", mount=True, **more):
        """The state a finished set-up leaves, made here so that a case of another form does not
        rest on set-up: an ext4 disk, its place, its record and, with `mount`, its mount."""
        self.disk(volume, name=name, holds="ext4", **more)
        self.make_place(letter)
        self.set_record(volume, letter)
        if mount:
            self.run_tool("mount", "-t", "ext4", self.dev(name), self.place(letter))
        self.forget()

    def populate(self, fill, name="nvme1n1", letter="d"):
        """Runs `fill(folder)` with the disk's content where it will be seen, so that the absolute
        paths git writes are the ones the program meets."""
        if self.mounted(letter):
            fill(self.place(letter))
            return
        content, aside = os.path.join(self.top, "content", name), os.path.join(self.top, "held")
        had = os.path.isdir(self.place(letter))
        if had:
            os.rename(self.place(letter), aside)
        os.makedirs(content, exist_ok=True)
        os.makedirs(os.path.dirname(self.place(letter)), exist_ok=True)
        os.rename(content, self.place(letter))
        try:
            fill(self.place(letter))
        finally:
            os.rename(self.place(letter), content)
            if had:
                os.rename(aside, self.place(letter))

    # ---- git ----

    def git_env(self):
        return {
            "PATH": "/usr/bin:/bin",
            "HOME": os.path.join(self.top, "home"),
            "LC_ALL": "C",
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "Case",
            "GIT_AUTHOR_EMAIL": "case@example.invalid",
            "GIT_COMMITTER_NAME": "Case",
            "GIT_COMMITTER_EMAIL": "case@example.invalid",
        }

    def git(self, folder, *args):
        done = subprocess.run(
            ["/usr/bin/git", "-c", "protocol.file.allow=always", "-c", "init.defaultBranch=main", *args],
            cwd=folder,
            env=self.git_env(),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        if done.returncode != 0:
            raise AssertionError(
                "The case's own git %s failed: %s" % (args[0], done.stderr.decode("utf-8", "replace")[:300])
            )
        return done.stdout.decode("utf-8", "replace").strip()

    def git_stops(self, folder, *args, **env):
        """A git that MUST stop part way, as a rebase or a merge with a conflict does."""
        done = subprocess.run(
            ["/usr/bin/git", *args],
            cwd=folder,
            env={**self.git_env(), **env},
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        return done.returncode

    def write(self, path, text):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as fh:
            fh.write(text)

    def commit(self, folder, name="file.txt", text="one\n"):
        self.write(os.path.join(folder, name), text)
        self.git(folder, "add", "--", name)
        self.git(folder, "commit", "-q", "-m", "Commit " + name)

    def remote(self, name):
        path = os.path.join(self.top, "remotes", name + ".git")
        self.git(self.top, "init", "-q", "--bare", path)
        return path

    def repo(self, folder, name="proj"):
        """A repository at `folder`, committed and pushed to a bare one that is not on the disk."""
        os.makedirs(folder, exist_ok=True)
        self.git(folder, "init", "-q")
        self.commit(folder)
        self.git(folder, "remote", "add", "origin", self.remote(name))
        self.git(folder, "push", "-q", "-u", "origin", "main")
        return folder

    # ---- The program ----

    def env(self, wait="1", **more):
        """The program's whole environment. It MUST always set the seam."""
        env = {
            "PATH": os.path.join(self.top, "bin"),
            "HOME": os.path.join(self.top, "home"),
            "LC_ALL": "C",
            "TMPDIR": os.path.join(self.top, "tmp"),
            "AGENTSPACE_DISK_ROOT": self.root,
            "AGENTSPACE_DISK_WAIT_SECONDS": wait,
        }
        env.update(more)
        assert env.get("AGENTSPACE_DISK_ROOT") == self.root, "The seam MUST be set"
        return env

    def start(self, *args, wait="1", env=None):
        if not os.path.isfile(PROGRAM):
            self.case.fail("There is no program at %s" % PROGRAM)
        p = subprocess.Popen(
            ["/usr/bin/python3", "-I", PROGRAM, *args],
            env=self.env(wait, **(env or {})),
            cwd=os.path.join(self.top, "tmp"),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        self.case.addCleanup(self.stop, p)
        return p

    def stop(self, p):
        if p.poll() is None:
            p.kill()
        try:
            p.communicate(timeout=10)
        except ValueError, OSError, subprocess.TimeoutExpired:
            pass

    def finish(self, p, started, timeout=120):
        try:
            out, err = p.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            p.kill()
            p.communicate()
            self.case.fail("The program did not end within %d seconds" % timeout)
        return Result(
            p.returncode, out.decode("utf-8", "replace"), err.decode("utf-8", "replace"), time.monotonic() - started
        )

    def run(self, *args, wait="1", env=None, timeout=120):
        started = time.monotonic()
        return self.finish(self.start(*args, wait=wait, env=env), started, timeout)

    def set_up(self, volume=VOL_D, letter="D", gib=1, **more):
        return self.run("set-up", "--volume", volume, *option(letter), "--gib", str(gib), **more)

    def release(self, volume=VOL_D, letter="D", discard=False, **more):
        args = ["release", "--volume", volume, *option(letter)]
        return self.run(*(args + (["--discard-work"] if discard else [])), **more)

    def check(self, name, **more):
        return self.run("check", "--name", name, **more)

    def boot(self, **more):
        return self.run("boot", **more)

    def tree(self, *without):
        """Everything of the host's folder but the parts named: each path, what it is, and when it was
        last written, so a file made and removed again shows in its folder's time."""
        out = {}
        for folder, folders, files in os.walk(self.root):
            folders[:] = [x for x in folders if os.path.relpath(os.path.join(folder, x), self.root) not in without]
            for name in [".", *folders, *files]:
                path = os.path.join(folder, name)
                st = os.lstat(path)
                out[os.path.relpath(path, self.root)] = (
                    st.st_ino,
                    st.st_mode,
                    st.st_size,
                    st.st_mtime_ns,
                    st.st_ctime_ns,
                    os.readlink(path) if os.path.islink(path) else None,
                )
        return out

    # ---- What was called ----

    def calls(self, tool=None):
        try:
            text = read_text(os.path.join(self.top, "state", "calls"))
        except OSError:
            return []
        out = [json.loads(x) for x in text.splitlines()]
        return [c for c in out if tool is None or c["tool"] == tool]

    def forget(self):
        path = os.path.join(self.top, "state", "calls")
        if os.path.exists(path):
            os.remove(path)

    def mkfs_calls(self):
        return self.calls("mkfs.ext4")

    def mounts_made(self):
        """The mount calls that are not a remount."""
        return [c for c in self.calls("mount") if "remount" not in " ".join(c["args"])]

    def remounts(self, mode):
        return [
            c
            for c in self.calls("mount")
            if "remount" in " ".join(c["args"]) and re.search(r"\b%s\b" % mode, " ".join(c["args"]))
        ]


class DiskCase(unittest.TestCase):
    def setUp(self):
        if AS_ROOT:
            self.skipTest("MUST NOT run as root: a run that left the seam would reach the real disks")
        self.rig = Rig(self)

    def assert_never_lazy_or_forced(self):
        for call in self.rig.calls("umount") + self.rig.calls("mount"):
            for arg in call["args"]:
                self.assertNotIn(arg, ("--lazy", "--force"), "A lazy or forced unmount")
                if call["tool"] == "umount" and re.match(r"-[A-Za-z]+$", arg):
                    self.assertFalse(set("lf") & set(arg[1:]), "A lazy or forced unmount: %s" % arg)

    def assert_place_shut(self, letter="d"):
        """The place is an empty immutable folder with nothing mounted there."""
        path = self.rig.place(letter)
        self.assertIsNone(self.rig.mounted(letter), "Something is mounted at /data/%s" % letter)
        self.assertTrue(os.path.isdir(path) and not os.path.islink(path), "/data/%s is no folder" % letter)
        self.assertEqual(os.listdir(path), [], "/data/%s is not empty" % letter)
        self.assertTrue(self.rig.immutable(path), "/data/%s is not immutable" % letter)

    def assert_done(self, result, letter="d"):
        """set-up's one line and exit 0."""
        self.assertEqual((result.code, result.errs()), (0, []), result.err[:2000])
        self.assertEqual(len(result.outs()), 1, "Lines on stdout: %r" % result.out[:500])
        self.assertRegex(result.outs()[0], r"^/data/%s: \d+\.\d GiB, \d+\.\d GiB free$" % letter)

    def assert_one_error(self, result, *parts):
        self.assertEqual(result.code, 1, "Exit code; stdout %r" % result.out[:300])
        self.assertEqual(result.out, "")
        self.assertEqual(len(result.errs()), 1, "Lines on stderr: %r" % result.err[:1500])
        for part in parts:
            self.assertIn(part, result.errs()[0])


# ---------------------------------------------------------------------------------------------
# The command line (C1)
# ---------------------------------------------------------------------------------------------


class CommandLine(DiskCase):
    def test_usage_errors_exit_2_with_one_usage_line_and_change_nothing(self):
        # Plants: A-EXTRA-ARGUMENT.
        r = self.rig
        dev = r.disk()
        before = digest(dev)
        full = ["--volume", VOL_D, "--letter", "D"]
        for args in (
            [],
            ["frobnicate"],
            ["set-up"],
            ["release"],
            ["set-up", *full],
            ["set-up", "--volume", VOL_D, "--gib", "1"],
            ["set-up", "--letter", "D", "--gib", "1"],
            ["release", "--volume", VOL_D],
            ["release", "--letter", "D"],
            ["set-up", "--volume", VOL_D, "--letter", "C", "--gib", "1"],
            ["set-up", "--volume", VOL_D, "--letter", "H", "--gib", "1"],
            ["release", "--volume", VOL_D, "--letter", "../d"],
            ["set-up", "--volume", "vol-../../x", "--letter", "D", "--gib", "1"],
            ["release", "--volume", "nvme1n1", "--letter", "D"],
            ["set-up", *full, "--gib", "many"],
            ["set-up", *full, "--gib", "1", "--discard-work"],
            ["boot", "--discard-work"],
            ["boot", "now"],
        ):
            result = r.run(*args)
            self.assertEqual(
                (result.code, result.out, len(result.errs())), (2, "", 1), "%r: %r" % (args, result.err[:500])
            )
            self.assertTrue(result.errs()[0].startswith("Usage: "), "%r: %r" % (args, result.err[:300]))
        self.assertEqual(r.calls(), [], "A usage error started a program")
        self.assertEqual(digest(dev), before)


# ---------------------------------------------------------------------------------------------
# Finding the disk (C2)
# ---------------------------------------------------------------------------------------------


class Finding(DiskCase):
    def refused_untouched(self, result, devices, *parts):
        self.assert_one_error(result, *parts)
        self.assertEqual(self.rig.mkfs_calls(), [], "It formatted")
        self.assertEqual(self.rig.calls("mount"), [], "It mounted")
        for dev, before in devices:
            self.assertEqual(digest(dev), before, "The disk's bytes changed")
        self.assertIsNone(self.rig.record(), "A record was written")

    def test_no_disk_with_that_serial_is_refused_and_nothing_is_changed(self):
        dev = self.rig.disk(VOL_E)
        before = digest(dev)
        for form in (self.rig.set_up, self.rig.release):
            self.refused_untouched(form(), [(dev, before)], VOL_D)

    def test_the_disk_is_found_by_its_serial_and_not_by_a_name_a_size_or_a_place(self):
        other = self.rig.disk(VOL_E, name="nvme1n1", size=2 * SIZE)
        ours = self.rig.disk(VOL_D, name="nvme3n1")
        before = digest(other)
        self.assert_done(self.rig.set_up())
        self.assertEqual(self.rig.mounted(), (ours, "rw"))
        self.assertEqual(digest(other), before, "The other disk was touched")

    def test_a_serial_with_space_around_it_is_the_volume(self):
        dev = self.rig.disk(serial="  " + VOL_D.replace("-", "") + "   ")
        self.assert_done(self.rig.set_up())
        self.assertEqual(self.rig.mounted(), (dev, "rw"))

    def test_two_disks_with_the_serial_are_refused(self):
        # Plants: F-TWO.
        one = self.rig.disk(name="nvme1n1")
        two = self.rig.disk(name="nvme2n1")
        before = [(one, digest(one)), (two, digest(two))]
        self.refused_untouched(self.rig.set_up(), before, VOL_D)

    def test_a_disk_with_a_partition_or_a_holder_is_refused(self):
        # Plants: F-PARTITIONS, F-HOLDERS.
        dev = self.rig.disk()
        before = [(dev, digest(dev))]
        part = os.path.join(self.rig.root, "sys", "block", "nvme1n1", "nvme1n1p1")
        os.mkdir(part)
        self.refused_untouched(self.rig.set_up(), before)
        os.rmdir(part)
        os.mkdir(os.path.join(self.rig.root, "sys", "block", "nvme1n1", "holders", "dm-0"))
        self.refused_untouched(self.rig.set_up(), before)

    def test_a_disk_mounted_anywhere_but_its_own_place_is_refused(self):
        # Plants: F-ELSEWHERE.
        dev = self.rig.disk()
        before = [(dev, digest(dev))]
        for point in ("mnt", "data/e"):
            where = os.path.join(self.rig.root, point)
            os.makedirs(where, exist_ok=True)
            line = "40 22 %s / %s rw,relatime shared:9 - ext4 %s rw\n" % (self.rig.majors["nvme1n1"], where, dev)
            was = read_text(self.rig.mountinfo)
            with open(self.rig.mountinfo, "a") as fh:
                fh.write(line)
            self.refused_untouched(self.rig.set_up(), before)
            with open(self.rig.mountinfo, "w") as fh:
                fh.write(was)

    def test_a_disk_that_shows_while_it_waits_is_found(self):
        r = self.rig
        started = time.monotonic()
        p = r.start("set-up", "--volume", VOL_D, "--letter", "D", "--gib", "1", wait="30")
        time.sleep(3)
        self.assertIsNone(p.poll(), "It gave up while its wait was running")
        r.disk()
        self.assert_done(r.finish(p, started))

    def test_a_disk_smaller_than_asked_is_refused_after_the_wait(self):
        # Plants: S-NO-SIZE-WAIT.
        dev = self.rig.disk()
        before = digest(dev)
        result = self.rig.set_up(gib=2, wait="3")
        self.refused_untouched(result, [(dev, before)])

    def test_a_disk_that_reaches_the_size_asked_while_it_waits_is_set_up_with_it(self):
        r = self.rig
        r.disk()
        started = time.monotonic()
        p = r.start("set-up", "--volume", VOL_D, "--letter", "D", "--gib", "2", wait="30")
        time.sleep(3)
        self.assertIsNone(p.poll(), "It gave up while its wait was running")
        self.assertEqual(r.mkfs_calls(), [], "It formatted before the disk had its size")
        # The tail moves with the size, so the new disk's end is noise again.
        r.grow(2 * SIZE)
        patch(r.dev(), 2 * SIZE - TAIL, NOISE_TAIL)
        patch(r.dev(), 2 * SIZE - 4096, bytes(4096))
        patch(r.dev(), SIZE - TAIL, bytes(TAIL))
        self.assert_done(r.finish(p, started))


# ---------------------------------------------------------------------------------------------
# The place and the record (C3)
# ---------------------------------------------------------------------------------------------


class Place(DiskCase):
    def test_the_place_is_empty_and_immutable_before_the_format(self):
        # Plants: P-NO-IMMUTABLE, P-IMMUTABLE-LATE.
        r = self.rig
        r.disk()
        self.assert_done(r.set_up())
        calls = r.mkfs_calls()
        self.assertEqual(len(calls), 1)
        self.assertEqual(
            calls[0]["places"]["d"],
            {"exists": True, "dir": True, "immutable": True, "entries": 0},
            "/data/d at the time of the format",
        )
        self.assertEqual(stat.S_IMODE(os.stat(os.path.join(r.root, "data")).st_mode), 0o755)

    def refused_unchanged(self, dev, before, result, *parts):
        self.assert_one_error(result, *parts)
        self.assertEqual(self.rig.mkfs_calls(), [], "It formatted")
        self.assertEqual(self.rig.calls("mount"), [], "It mounted")
        self.assertEqual(digest(dev), before, "The disk's bytes changed")
        self.assertIsNone(self.rig.record(), "A record was written")

    def test_a_place_that_holds_something_is_refused_naming_it_with_nothing_changed(self):
        # Plants: P-NONEMPTY.
        r = self.rig
        dev = r.disk()
        before = digest(dev)
        r.write(os.path.join(r.place(), "left.txt"), "Work written to the boot disk\n")
        os.chmod(r.place(), 0o755)  # As a folder of root's is on a host, so it is not made anew.
        self.refused_unchanged(dev, before, r.set_up(), "/data/d")
        self.assertEqual(os.listdir(r.place()), ["left.txt"])

    def test_a_data_folder_or_a_place_that_is_a_symlink_or_no_folder_is_refused(self):
        # Plants: P-SYMLINK.
        r = self.rig
        dev = r.disk()
        before = digest(dev)
        elsewhere = os.path.join(r.top, "outside", "elsewhere")
        os.makedirs(elsewhere)
        data = os.path.join(r.root, "data")
        os.symlink(elsewhere, data)
        self.refused_unchanged(dev, before, r.set_up())
        self.assertEqual(os.listdir(elsewhere), [], "Something was made through the symlink")
        os.remove(data)
        os.mkdir(data)
        os.symlink(elsewhere, r.place())
        self.refused_unchanged(dev, before, r.set_up())
        self.assertFalse(r.immutable(elsewhere), "The symlink's target was made immutable")
        os.remove(r.place())
        r.write(r.place(), "Not a folder\n")
        self.refused_unchanged(dev, before, r.set_up())

    def test_the_record_holds_the_volume_and_a_line_feed_mode_0644_alone_in_its_folder(self):
        r = self.rig
        r.disk()
        self.assert_done(r.set_up())
        self.assertEqual(r.record(), VOL_D + "\n")
        self.assertEqual(stat.S_IMODE(os.stat(r.record_path()).st_mode), 0o644)
        self.assertEqual(os.listdir(os.path.dirname(r.record_path())), ["d"], "A temporary file is left")

    def test_a_record_of_another_volume_that_is_here_is_refused(self):
        # Plants: P-RECORD-REPLACED.
        r = self.rig
        dev = r.disk()
        other = r.disk(VOL_E, name="nvme2n1", holds="ext4")
        r.set_record(VOL_E)
        before, others = digest(dev), digest(other)
        self.assert_one_error(r.set_up(), VOL_E)
        self.assertEqual(r.mkfs_calls(), [])
        self.assertEqual(r.calls("mount"), [])
        self.assertEqual((digest(dev), digest(other)), (before, others))
        self.assertEqual(r.record(), VOL_E + "\n")

    def test_a_volume_that_another_letters_record_names_is_refused_naming_that_place(self):
        # Plants: P-TWO-RECORDS.
        r = self.rig
        r.set_up_state(mount=False)
        before = digest(r.dev())
        self.assert_one_error(r.set_up(letter="E"), VOL_D, "/data/d", "/data/e")
        self.assertEqual(r.calls("mount") + r.calls("e2fsck") + r.mkfs_calls(), [])
        self.assertEqual(digest(r.dev()), before)
        self.assertEqual((r.record("d"), r.record("e")), (VOL_D + "\n", None))
        self.assertFalse(os.path.lexists(r.place("e")), "The other place was made")
        # At its own letter it is set up as before.
        self.assert_done(r.set_up())

    def test_a_record_of_a_volume_that_is_not_here_is_replaced(self):
        r = self.rig
        r.disk()
        r.set_record(VOL_GONE)
        self.assert_done(r.set_up())
        self.assertEqual(r.record(), VOL_D + "\n")


# ---------------------------------------------------------------------------------------------
# What the disk holds (C4)
# ---------------------------------------------------------------------------------------------


def noise_without(value):
    """A 4 KiB block of noise that does not hold `value`."""
    return os.urandom(4096).replace(bytes([value]), bytes([value ^ 1]))


def block_with(value, times):
    """A block of noise that holds `value` exactly `times`, spread over it."""
    block = bytearray(noise_without(value))
    for i in range(times):
        block[i * (4096 // times)] = value
    assert block.count(value) == times
    return bytes(block)


def block_with_run(length):
    """A block of noise whose longest run of bytes under 0x80 is `length`, at byte 1000."""
    block = bytearray(os.urandom(4096))
    for i in range(0, 4096, 8):
        block[i] |= 0x80
    block[999] = 0x80
    block[1000 : 1000 + length] = bytes(0x20 + i % 90 for i in range(length))
    block[1000 + length] = 0x80
    return bytes(block)


TEXT = b"The quick brown fox jumps over the lazy dog and writes its notes here. " * 2


class Judging(DiskCase):
    def refused(self, dev, offset=None, result=None):
        """One line, the disk byte for byte as it was, nothing formatted or mounted."""
        before = digest(dev)
        result = result or self.rig.set_up()
        self.assert_one_error(result, "-Remove", "-DiscardWork", "agentspace-operator disk")
        line = result.errs()[0]
        self.assertRegex(line, r"(?i)nothing\b.*\bchanged", "It does not say that nothing was changed")
        if offset is not None:
            block = offset - offset % 4096
            numbers = [int(n) for n in re.findall(r"\d+", line.replace(",", ""))]
            self.assertTrue(
                any(block <= n < block + 4096 for n in numbers), "No byte of the block at %d in: %s" % (block, line)
            )
        self.assertEqual(digest(dev), before, "The disk's bytes changed")
        self.assertEqual(self.rig.mkfs_calls(), [], "It formatted")
        self.assertEqual(self.rig.calls("mount"), [], "It mounted")
        self.assertIsNone(self.rig.record(), "A record was written")

    def formatted(self, result=None):
        self.assert_done(result or self.rig.set_up())
        self.assertEqual(len(self.rig.mkfs_calls()), 1)

    def test_a_new_disk_is_formatted_with_exactly_the_pinned_options_and_no_force(self):
        # Plants: J-FORCE.
        r = self.rig
        dev = r.disk()
        self.formatted()
        args = r.mkfs_calls()[0]["args"]
        self.assertEqual(args, MKFS_OPTIONS + [dev])
        probe = subprocess.run(["/usr/sbin/blkid", "-p", dev], capture_output=True, timeout=30)
        self.assertIn(b'TYPE="ext4"', probe.stdout)

    def test_text_in_the_first_32_mib_is_refused_naming_its_byte(self):
        # Plants: J-HEAD-SHORT.
        for offset in (20 * MIB + 100, HEAD - 4096 + 100, 4096 + 100):
            with self.subTest(offset=offset):
                self.rig = Rig(self)
                dev = self.rig.disk()
                patch(dev, offset, TEXT)
                self.refused(dev, offset)

    def test_text_in_the_last_2_mib_is_refused_naming_its_byte(self):
        # Plants: J-NO-TAIL, J-TAIL-SHORT.
        for offset in (SIZE - MIB + 100, SIZE - TAIL + 100, SIZE - 8192 + 100):
            with self.subTest(offset=offset):
                self.rig = Rig(self)
                dev = self.rig.disk()
                patch(dev, offset, TEXT)
                self.refused(dev, offset)

    def test_text_just_outside_the_two_spans_is_not_read(self):
        # Plants: J-HEAD-LONG.
        dev = self.rig.disk()
        patch(dev, HEAD + 100, TEXT)
        patch(dev, SIZE - TAIL - 4096 + 100, TEXT)
        self.formatted()

    def test_an_all_zero_disk_is_refused(self):
        # Plants: J-ZERO-IS-NEW.
        dev = self.rig.disk(holds="zero")
        self.refused(dev)

    def test_a_first_or_last_block_that_is_not_all_zero_is_refused(self):
        # Plants: J-ENDS-NOT-READ.
        for offset in (0, 100, 4095, SIZE - 4096, SIZE - 1):
            with self.subTest(offset=offset):
                self.rig = Rig(self)
                dev = self.rig.disk()
                patch(dev, offset, b"\x01")
                self.refused(dev)

    def test_a_block_of_zeros_inside_a_span_is_refused(self):
        for offset in (5 * MIB, SIZE - MIB):
            with self.subTest(offset=offset):
                self.rig = Rig(self)
                dev = self.rig.disk()
                patch(dev, offset, bytes(4096))
                self.refused(dev, offset)

    def test_a_byte_value_65_times_in_a_block_is_refused_and_64_times_is_not(self):
        # Plants: J-ANY-BYTES.
        dev = self.rig.disk()
        patch(dev, 7 * MIB, block_with(0xC3, 65))
        self.refused(dev, 7 * MIB)
        patch(dev, 7 * MIB, block_with(0xC3, 64))
        self.rig.forget()
        self.formatted()

    def test_64_bytes_under_0x80_in_a_row_are_refused_and_63_are_not(self):
        # Plants: J-NO-LOW-RUN.
        dev = self.rig.disk()
        patch(dev, 9 * MIB, block_with_run(64))
        self.refused(dev, 9 * MIB)
        patch(dev, 9 * MIB, block_with_run(63))
        self.rig.forget()
        self.formatted()

    def test_another_file_system_is_refused(self):
        # Plants: J-OTHER-FS.
        for tool in ("/usr/sbin/mkswap", "/usr/sbin/mkfs.ext2", "/usr/sbin/mkfs.ext3"):
            with self.subTest(tool=tool):
                self.rig = Rig(self)
                dev = self.rig.disk(holds="zero")
                force = [] if tool.endswith("mkswap") else ["-F"]
                subprocess.run(
                    [tool, "-q", *force, dev], stdin=subprocess.DEVNULL, check=True, capture_output=True, timeout=60
                )
                self.refused(dev)

    def mbr(self, dev):
        """An MBR with one partition."""
        patch(dev, 446, bytes([0x80, 0, 0, 0, 0x83, 0, 0, 0]) + struct.pack("<II", 2048, 4096))
        patch(dev, 510, b"\x55\xaa")

    def test_a_partition_table_is_refused_with_or_without_ext4(self):
        # Plants: J-PTTYPE.
        dev = self.rig.disk()
        self.mbr(dev)
        self.refused(dev)
        self.rig = Rig(self)
        dev = self.rig.disk(holds="ext4")
        self.mbr(dev)
        self.refused(dev)

    def test_a_blkid_that_says_two_things_or_fails_is_refused(self):
        # Plants: J-BLKID-FAIL-IS-NONE.
        for code in (8, 4, 1):
            with self.subTest(code=code):
                self.rig = Rig(self)
                dev = self.rig.disk()
                self.rig.rule("blkid", code=code, stderr="blkid: the stand-in fails\n")
                self.refused(dev)

    def test_a_read_that_comes_up_short_is_refused(self):
        # Plants: J-SHORT-READ.
        r = self.rig
        dev = r.disk()
        # The host says the disk is 2 GiB; the file ends at 1 GiB and a little more.
        r.sys_write("nvme1n1", "size", "%d\n" % (2 * SIZE // 512))
        self.refused(dev)

    def test_a_read_that_fails_is_refused(self):
        r = self.rig
        r.disk()
        os.remove(r.dev())
        os.symlink("/proc/self/mem", r.dev())
        r.rule("blkid", code=2)
        result = r.set_up()
        self.assert_one_error(result, "-Remove", "-DiscardWork")
        self.assertRegex(result.errs()[0], r"(?i)nothing\b.*\bchanged")
        self.assertEqual(r.mkfs_calls(), [])
        self.assertEqual(r.calls("mount"), [])

    def test_an_ext4_disk_that_holds_files_is_mounted_and_never_formatted(self):
        # Plants: J-EXT4-FORMATTED.
        r = self.rig
        dev = r.disk(holds="ext4")
        r.populate(lambda f: r.write(os.path.join(f, "proj", "work.txt"), "Kept\n"))
        uuid = subprocess.run(["/usr/sbin/blkid", "-p", dev], capture_output=True, timeout=30).stdout
        for _ in range(2):
            self.assert_done(r.set_up())
        self.assertEqual(r.mkfs_calls(), [])
        self.assertEqual(r.mounted(), (dev, "rw"))
        self.assertEqual(read_text(os.path.join(r.place(), "proj", "work.txt")), "Kept\n")
        self.assertEqual(subprocess.run(["/usr/sbin/blkid", "-p", dev], capture_output=True, timeout=30).stdout, uuid)

    def read_again(self, action):
        """The host changes while the place is made, between the judgment and the format."""
        r = self.rig
        dev = r.disk()
        before = digest(dev)
        r.rule("chattr", match=["+i"], do=[action])
        result = r.set_up()
        self.assert_one_error(result)
        self.assertEqual(len(r.calls("chattr")), 1, "The case's change was not made")
        self.assertEqual(r.mkfs_calls(), [], "It formatted a disk it had not read again")
        self.assertEqual(digest(dev), before)

    def test_a_serial_that_changed_before_the_format_stops_it(self):
        self.read_again(["sys", "nvme1n1", "device/serial", VOL_E.replace("-", "") + "\n"])

    def test_a_size_that_shrank_before_the_format_stops_it(self):
        # Plants: J-NO-REREAD.
        self.read_again(["sys", "nvme1n1", "size", "%d\n" % (SIZE // 1024)])

    def test_a_mount_made_before_the_format_stops_it(self):
        r = self.rig
        line = "40 22 259:1 / %s/mnt rw,relatime shared:9 - ext4 %s rw" % (r.root, r.dev())
        self.read_again(["mountinfo", line])

    def test_a_check_that_finds_errors_leaves_the_disk_unmounted_and_says_who_must_look(self):
        # Plants: S-FSCK-IGNORED.
        r = self.rig
        r.disk(holds="ext4")
        for code in (2, 4, 8, 12):
            r.no_rules()
            r.forget()
            r.rule("e2fsck", code=code, **FSCK_ERRORS)
            result = r.set_up()
            self.assertEqual((result.code, result.out), (1, ""), "e2fsck %d" % code)
            self.assertRegex(result.err, r"(?i)error")
            self.assertRegex(result.err, r"\bMUST\b")
            self.assertEqual(r.mounts_made(), [], "It mounted")
            self.assertIsNone(r.record(), "A record was written before the check passed")
            self.assert_place_shut()

    def test_a_check_that_fixed_the_file_system_goes_on(self):
        # Plants: S-FSCK-ONE-BAD.
        r = self.rig
        dev = r.disk(holds="ext4")
        r.rule("e2fsck", then_code=1, then=[])
        self.assert_done(r.set_up())
        self.assertEqual(r.mounted(), (dev, "rw"))


# ---------------------------------------------------------------------------------------------
# set-up (C5)
# ---------------------------------------------------------------------------------------------


class SetUp(DiskCase):
    def test_a_new_disk_is_set_up_in_the_contracts_order_under_the_lock(self):
        # Plants: S-RECORD-AFTER.
        r = self.rig
        dev = r.disk()
        self.assert_done(r.set_up())
        calls = r.calls()
        order = [c["tool"] for c in calls if c["tool"] in ("chattr", "mkfs.ext4", "e2fsck", "mount")]
        self.assertEqual(order, ["chattr", "mkfs.ext4", "e2fsck", "mount"])
        check = r.calls("e2fsck")[0]["args"]
        self.assertIn("-p", check)
        self.assertEqual(check[-1], dev)
        mount = r.mounts_made()[0]
        self.assertEqual(mount["records"], {"d": VOL_D + "\n"}, "The record is written before the mount")
        self.assertIn("ext4", " ".join(mount["args"]))
        self.assertEqual(r.mounted(), (dev, "rw"))
        for call in calls:
            self.assertEqual(call["stdin"], "/dev/null", "%s's stdin" % call["tool"])
            if call["tool"] in ("chattr", "mkfs.ext4", "e2fsck", "resize2fs", "mount", "umount"):
                self.assertTrue(call["lock"], "%s ran without the disks' lock" % call["tool"])

    def test_a_mounted_disk_is_left_mounted_and_grown_with_no_format(self):
        r = self.rig
        r.set_up_state()
        r.populate(lambda f: r.write(os.path.join(f, "kept.txt"), "Kept\n"))
        self.assert_done(r.set_up())
        self.assertEqual(r.mkfs_calls(), [])
        self.assertEqual(r.mounts_made(), [])
        self.assertEqual(r.calls("umount"), [])
        self.assertEqual(len(r.calls("resize2fs")), 1)
        self.assertEqual(r.calls("resize2fs")[0]["args"][-1], r.dev())
        self.assertEqual(r.mounted(), (r.dev(), "rw"))

    def test_a_grown_disk_has_its_file_system_grown_while_it_is_mounted(self):
        # Plants: S-NO-GROW.
        r = self.rig
        r.set_up_state()
        r.grow(2 * SIZE)
        self.assert_done(r.set_up(gib=2))
        head = subprocess.run(["/usr/sbin/dumpe2fs", "-h", r.dev()], capture_output=True, timeout=30)
        self.assertIn("Block count:              524288", head.stdout.decode())
        self.assertEqual(r.mkfs_calls(), [])
        self.assertEqual(r.calls("umount"), [])
        self.assertEqual(r.mounted(), (r.dev(), "rw"))

    def test_a_disk_left_read_only_is_made_read_write(self):
        # Plants: S-STAYS-READ-ONLY.
        r = self.rig
        r.set_up_state()
        r.run_tool("mount", "-o", "remount,ro", r.place())
        r.forget()
        self.assertEqual(r.mounted(), (r.dev(), "ro"))
        self.assert_done(r.set_up())
        self.assertEqual(r.mounted(), (r.dev(), "rw"))
        self.assertEqual(len(r.calls("resize2fs")), 1)

    def test_a_file_system_left_read_only_under_a_writable_mount_is_made_writable(self):
        # Plants: S-MOUNT-FLAG-ALONE.
        r = self.rig
        r.set_up_state()
        r.rule("mount", superblock="ro")
        r.run_tool("mount", "-o", "remount,rw", r.place())
        r.no_rules()
        r.forget()
        self.assertEqual((r.mounted(), r.superblock()), ((r.dev(), "rw"), "ro"))
        self.assert_done(r.set_up())
        self.assertEqual((r.mounted(), r.superblock()), ((r.dev(), "rw"), "rw"))
        self.assertEqual(len(r.remounts("rw")), 1)

    def test_a_mount_that_is_not_read_back_is_a_failure(self):
        # Plants: S-NO-READ-BACK.
        r = self.rig
        r.disk()
        r.rule("mount", skip=True)
        result = r.set_up()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
        self.assertEqual(len(result.errs()), 1, result.err[:600])

    def test_another_device_read_back_at_the_place_is_a_failure(self):
        r = self.rig
        r.disk()
        line = "40 22 259:77 / %s rw,relatime shared:9 - ext4 %s/dev/nvme9n1 rw" % (r.place(), r.root)
        r.rule("mount", without=["remount"], skip=True, do=[["mountinfo", line]])
        result = r.set_up()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:600])

    def test_it_waits_for_the_disks_lock_before_it_changes_anything(self):
        # Plants: F-NO-LOCK.
        r = self.rig
        dev = r.disk()
        os.makedirs(os.path.join(r.root, "run", "agentspace"))
        fd = os.open(os.path.join(r.root, "run", "agentspace", "disks.lock"), os.O_RDWR | os.O_CREAT, 0o644)
        self.addCleanup(os.close, fd)
        fcntl.flock(fd, fcntl.LOCK_EX)
        before = digest(dev)
        started = time.monotonic()
        p = r.start("set-up", "--volume", VOL_D, "--letter", "D", "--gib", "1")
        time.sleep(4)
        self.assertIsNone(p.poll(), "It did not wait for the lock")
        self.assertEqual([c["tool"] for c in r.calls() if c["tool"] != "blkid"], [])
        self.assertEqual(digest(dev), before)
        fcntl.flock(fd, fcntl.LOCK_UN)
        self.assert_done(r.finish(p, started))

    def stopped_after(self, tool, when, formats, **rule):
        """A run ended at one step, then finished by the same command."""
        r = self.rig
        r.disk()
        r.rule(tool, kill=when, times=1, **rule)
        first = r.set_up()
        self.assertEqual(first.code, -signal.SIGKILL, "The case did not end the run: %r" % first.err[:600])
        if r.mounted() is None and os.path.lexists(r.place()):
            self.assert_place_shut()
        self.assertEqual(len(r.mkfs_calls()), formats, "Formats in the run that was stopped")
        self.assert_done(r.set_up())
        self.assertEqual(len(r.mkfs_calls()), 1, "The disk was formatted more or less than once")
        self.assertEqual(r.mounted(), (r.dev(), "rw"))
        self.assertTrue(len(r.mounts()) == 2, "Mounted more than once")
        self.assertEqual(r.record(), VOL_D + "\n")
        self.assertEqual(os.listdir(os.path.dirname(r.record_path())), ["d"])

    def test_a_run_stopped_after_the_place_is_made_is_finished_by_the_same_command(self):
        self.stopped_after("chattr", "after", 0, match=["+i"])

    def test_a_run_stopped_after_the_format_is_finished_by_the_same_command(self):
        self.stopped_after("mkfs.ext4", "after", 1)

    def test_a_run_stopped_after_the_check_is_finished_by_the_same_command(self):
        self.stopped_after("e2fsck", "after", 1)

    def test_a_run_stopped_before_the_mount_is_finished_by_the_same_command(self):
        self.stopped_after("mount", "before", 1)

    def test_a_run_stopped_after_the_mount_is_finished_by_the_same_command(self):
        self.stopped_after("mount", "after", 1)

    def test_a_grow_stopped_after_the_resize_is_finished_by_the_same_command(self):
        r = self.rig
        r.set_up_state()
        r.grow(2 * SIZE)
        r.rule("resize2fs", kill="after", times=1)
        first = r.set_up(gib=2)
        self.assertEqual(first.code, -signal.SIGKILL, first.err[:600])
        self.assert_done(r.set_up(gib=2))
        self.assertEqual(r.mounted(), (r.dev(), "rw"))

    def test_a_tool_that_fails_is_a_failure_with_one_line(self):
        # Plants: S-CODE-NOT-READ.
        for tool, match in (("mkfs.ext4", []), ("mount", []), ("resize2fs", []), ("chattr", ["+i"])):
            with self.subTest(tool=tool):
                self.rig = r = Rig(self)
                r.disk()
                # resize2fs names its release on stderr before it says anything else.
                banner = "resize2fs 1.47.2 (1-Jan-2025)\n" if tool == "resize2fs" else ""
                r.rule(tool, match=match, code=5, stderr=banner + "%s: the stand-in fails\n" % tool)
                result = r.set_up()
                self.assertEqual((result.code, result.out), (1, ""), "%s: %r" % (tool, result.err[:600]))
                self.assertEqual(len(result.errs()), 1, result.err[:600])
                self.assertIn(
                    "%s exited 5: %s: the stand-in fails" % (tool, tool), result.err, "The reason, not the release"
                )
                if tool == "chattr":
                    self.assertEqual(r.mkfs_calls(), [], "Formatted with its place not immutable")


# ---------------------------------------------------------------------------------------------
# release: what is looked for (C6)
# ---------------------------------------------------------------------------------------------

PLACE_LINE = re.compile(r"^  (/data/d/.+?): (.+)$")


class Look(DiskCase):
    """A mounted disk, filled by the case, then released."""

    def setUp(self):
        super().setUp()
        self.rig.set_up_state()

    def fill(self, fill):
        self.rig.populate(fill)

    def places(self, result):
        """The refusal's places: {path below /data/d: set of reasons}, and the count of the rest."""
        self.assertEqual((result.code, result.out), (1, ""), "Stderr: %r" % result.err[:2000])
        lines = result.errs()
        self.assertGreaterEqual(len(lines), 3, result.err[:2000])
        self.assertEqual(lines[0], FIRST_LINE)
        self.assertEqual(lines[-1], LAST_LINE)
        body, more = lines[1:-1], 0
        rest = re.match(r"^  and (\d+) more$", body[-1])
        if rest:
            body, more = body[:-1], int(rest.group(1))
        found = {}
        for line in body:
            m = PLACE_LINE.match(line)
            self.assertIsNotNone(m, "Not a place's line: %r" % line)
            text = m.group(2)  # pyright: ignore[reportOptionalMemberAccess]  # Asserted above
            cut = text.find(UNREAD)
            reasons = [x for x in (text if cut < 0 else text[:cut]).split("; ") if x]
            if cut >= 0:
                reasons.append(UNREAD)
            found.setdefault(m.group(1)[len("/data/d/") :], set()).update(reasons)  # pyright: ignore[reportOptionalMemberAccess]  # Asserted above
        return found, more

    def assert_refused_for(self, expected, result=None):
        """Refused naming exactly `expected`, {paths that name one place: reasons}, with nothing
        changed. A git folder MAY be named by its working tree."""
        r = self.rig
        result = result or r.release()
        found, more = self.places(result)
        self.assertEqual(more, 0)
        left = dict(found)
        for paths, reasons in expected.items():
            paths = (paths,) if isinstance(paths, str) else paths
            got = set()
            for path in paths:
                for name in (path, path + "/.git"):
                    got |= left.pop(name, set())
            self.assertEqual(got, set(reasons), "The reasons for %s, of %r" % (paths[0], found))
        self.assertEqual(left, {}, "Places that were not expected")
        self.assert_nothing_changed()
        return result

    def assert_nothing_changed(self):
        r = self.rig
        self.assertEqual(r.mounted(), (r.dev(), "rw"), "It is not mounted read-write any more")
        self.assertEqual(r.record(), VOL_D + "\n")
        self.assertEqual(r.calls("mount") + r.calls("umount"), [], "Work found at once changes nothing")
        self.assertEqual(r.mkfs_calls(), [])

    def assert_let_go(self, result):
        r = self.rig
        self.assertEqual(
            (result.code, result.outs(), result.errs()), (0, ["/data/d is let go of."], []), result.err[:2000]
        )
        self.assertIsNone(r.mounted(), "Still mounted")
        self.assertIsNone(r.record(), "The record is still there")
        self.assertFalse(os.path.lexists(r.place()), "The place is still there")
        self.assert_never_lazy_or_forced()

    def test_clean_pushed_work_passes_with_a_linked_worktree_and_a_submodule(self):
        # A check that refuses everything proves nothing.
        r = self.rig
        library = r.repo(os.path.join(r.top, "outside", "library"), "library")

        def fill(f):
            # A repository with no commit and no file holds nothing to lose.
            os.makedirs(os.path.join(f, "fresh"))
            r.git(os.path.join(f, "fresh"), "init", "-q")
            proj = r.repo(os.path.join(f, "proj"))
            r.git(proj, "submodule", "add", "-q", os.path.join(r.top, "remotes", "library.git"), "sub")
            r.write(os.path.join(proj, ".gitignore"), "target/\n")
            r.git(proj, "add", ".gitignore")
            r.git(proj, "commit", "-q", "-m", "Submodule and ignores")
            r.git(proj, "push", "-q", "origin", "main")
            # A linked worktree on a pushed branch, and one detached at a pushed commit.
            r.git(proj, "worktree", "add", "-q", "-b", "side", os.path.join(f, "proj-side"))
            r.commit(os.path.join(f, "proj-side"), "side.txt")
            r.git(os.path.join(f, "proj-side"), "push", "-q", "-u", "origin", "side")
            r.git(proj, "worktree", "add", "-q", "--detach", os.path.join(f, "proj-detached"), "main")
            # What is not looked for: ignored files, a commit a tag alone holds, loose files.
            r.write(os.path.join(proj, "target", "built.o"), "Built\n")
            r.commit(proj, "tagged.txt")
            r.git(proj, "tag", "kept-by-a-tag")
            r.git(proj, "reset", "-q", "--hard", "origin/main")
            r.write(os.path.join(f, "loose", "notes.txt"), "Outside any repository\n")
            # A clean, pushed repository inside an untracked folder of another.
            r.repo(os.path.join(proj, "vendor", "inner"), "inner")
            # A file that git was told to skip and that is not there.
            r.git(proj, "update-index", "--skip-worktree", "file.txt")
            os.remove(os.path.join(proj, "file.txt"))
            # A symlink to work that is not on this disk is not followed.
            os.symlink(os.path.join(r.top, "outside", "dirty"), os.path.join(f, "link"))
            os.symlink(f, os.path.join(f, "loop"))

        r.repo(os.path.join(r.top, "outside", "dirty"), "dirty")
        r.write(os.path.join(r.top, "outside", "dirty", "uncommitted.txt"), "Elsewhere\n")
        self.fill(fill)
        self.assertTrue(os.path.isdir(library))
        self.assert_let_go(r.release())

    def one(self, change, reasons, path="proj"):
        """A pushed repository, `change(proj)` made to it, and the one refusal."""
        r = self.rig
        self.fill(lambda f: change(r.repo(os.path.join(f, "proj"))))
        return self.assert_refused_for({path: reasons})

    def test_a_change_not_committed(self):
        # Plants: L-NO-WORK-TREE.
        self.one(lambda p: self.rig.write(os.path.join(p, "file.txt"), "two\n"), [CHANGES])

    def test_a_change_only_staged(self):
        def change(p):
            self.rig.write(os.path.join(p, "new.txt"), "Staged\n")
            self.rig.git(p, "add", "new.txt")

        self.one(change, [CHANGES])

    def test_an_untracked_file(self):
        self.one(lambda p: self.rig.write(os.path.join(p, "new.txt"), "New\n"), [UNTRACKED])

    def test_an_untracked_file_that_the_repositorys_settings_hide(self):
        # Plants: L-UNTRACKED-SETTING.
        def change(p):
            self.rig.git(p, "config", "status.showUntrackedFiles", "no")
            self.rig.write(os.path.join(p, "new.txt"), "New\n")

        self.one(change, [UNTRACKED])

    def test_a_change_that_core_worktree_would_point_away_from(self):
        def change(p):
            empty = os.path.join(self.rig.top, "outside", "empty")
            os.makedirs(empty)
            self.rig.write(os.path.join(p, "file.txt"), "two\n")
            self.rig.git(p, "config", "core.worktree", empty)

        r = self.rig
        self.fill(lambda f: change(r.repo(os.path.join(f, "proj"))))
        result = r.release()
        found, _ = self.places(result)
        self.assertIn(CHANGES, found.get("proj", set()) | found.get("proj/.git", set()), found)
        self.assert_nothing_changed()

    def test_a_stash(self):
        # Plants: L-NO-STASH.
        def change(p):
            self.rig.write(os.path.join(p, "file.txt"), "two\n")
            self.rig.git(p, "stash", "push", "-q")

        self.one(change, [STASH])

    def put_aside(self, p):
        """Two pushed branches of `p` that conflict, `side` checked out, and an edit not committed."""
        r = self.rig
        r.commit(p, "other.txt", "one\n")
        r.git(p, "push", "-q", "origin", "HEAD:refs/heads/main")
        r.git(p, "switch", "-q", "-c", "side", "HEAD~1")
        r.commit(p, "other.txt", "two\n")
        r.git(p, "push", "-q", "-u", "origin", "side")
        r.write(os.path.join(p, "file.txt"), "The edit put aside\n")

    def rebase_stops(self, folder):
        """An interactive rebase of the last commit that stops before it, with the edit put aside."""
        r = self.rig
        r.git_stops(
            folder, "rebase", "-q", "-i", "--autostash", "HEAD~1", GIT_SEQUENCE_EDITOR="/usr/bin/sed -i 1ibreak"
        )
        self.assertEqual(read_text(os.path.join(folder, "file.txt")), "one\n", "The edit was not put aside")
        self.assertEqual(r.git(folder, "status", "--porcelain"), "")

    def test_changes_a_stopped_rebase_put_aside(self):
        # Plants: L-NO-AUTOSTASH, L-AUTOSTASH-NOT-REBASE.
        def change(p):
            self.put_aside(p)
            self.rebase_stops(p)
            self.assertTrue(os.path.exists(os.path.join(p, ".git", "rebase-merge", "autostash")))

        self.one(change, [STASH, UNFINISHED])

    def test_changes_a_stopped_rebase_by_patches_put_aside(self):
        # Plants: L-NO-AUTOSTASH, L-AUTOSTASH-NOT-APPLY.
        def change(p):
            self.put_aside(p)
            self.assertNotEqual(self.rig.git_stops(p, "rebase", "-q", "--apply", "--autostash", "main"), 0)
            self.assertTrue(os.path.exists(os.path.join(p, ".git", "rebase-apply", "autostash")))
            # The conflict goes, and the rebase and what it put aside stay.
            self.rig.git(p, "reset", "-q", "--hard")

        self.one(change, [STASH, UNFINISHED])

    def test_changes_a_stopped_merge_put_aside(self):
        # Plants: L-NO-AUTOSTASH, L-AUTOSTASH-NOT-MERGE, L-AUTOSTASH-NOT-REFTABLE.
        for refs in ("files", "reftable"):
            with self.subTest(refs=refs):
                self.rig = r = Rig(self)
                r.set_up_state()

                def change(f):
                    p = r.repo(os.path.join(f, "proj"))
                    if refs == "reftable":
                        r.git(p, "refs", "migrate", "--ref-format=reftable")
                    self.put_aside(p)
                    self.assertNotEqual(r.git_stops(p, "merge", "-q", "--autostash", "main"), 0)
                    self.assertEqual(os.path.exists(os.path.join(p, ".git", "MERGE_AUTOSTASH")), refs == "files")
                    self.assertTrue(r.git(p, "rev-parse", "--verify", "MERGE_AUTOSTASH"))

                self.fill(change)
                self.assert_refused_for({"proj": [CHANGES, STASH]})

    def test_changes_put_aside_in_a_worktree_whose_folder_is_gone(self):
        # Plants: L-NO-AUTOSTASH, L-AUTOSTASH-NO-WORKTREES.
        r = self.rig
        away = os.path.join(r.top, "outside", "away")

        def change(p):
            r.git(p, "worktree", "add", "-q", "--detach", away, "main")
            self.put_aside(away)
            self.rebase_stops(away)
            shutil.rmtree(away)

        # The worktree's `side` is a branch of the repository, and it is pushed.
        self.one(change, [STASH, UNFINISHED])

    def test_a_commit_that_a_stopped_rebase_of_a_detached_head_alone_names(self):
        # Plants: L-NO-UNFINISHED, L-UNFINISHED-NOT-REBASE.
        def change(p):
            self.rig.git(p, "switch", "-q", "--detach")
            self.rig.commit(p, "second.txt")
            self.rig.git_stops(p, "rebase", "-q", "-i", "HEAD~1", GIT_SEQUENCE_EDITOR="/usr/bin/sed -i 1ibreak")
            self.assert_nothing_shows(p)

        self.one(change, [UNFINISHED])

    def test_a_commit_that_a_stopped_rebase_by_patches_alone_names(self):
        # Plants: L-NO-UNFINISHED, L-UNFINISHED-NOT-APPLY.
        def change(p):
            r = self.rig
            r.git(p, "switch", "-q", "--detach")
            r.commit(p, "file.txt", "two\n")
            r.git(p, "switch", "-q", "main")
            r.commit(p, "file.txt", "three\n")
            r.git(p, "push", "-q", "origin", "main")
            r.git(p, "switch", "-q", "--detach", "@{-1}")
            self.assertNotEqual(r.git_stops(p, "rebase", "-q", "--apply", "main"), 0)
            r.git(p, "reset", "-q", "--hard")
            self.assert_nothing_shows(p)

        self.one(change, [UNFINISHED])

    def test_a_commit_that_a_stopped_rebase_in_a_worktree_whose_folder_is_gone_alone_names(self):
        # Plants: L-NO-UNFINISHED, L-UNFINISHED-NO-WORKTREES.
        r = self.rig
        away = os.path.join(r.top, "outside", "away")

        def change(p):
            r.git(p, "worktree", "add", "-q", "--detach", away, "main")
            r.commit(away, "second.txt")
            r.git_stops(away, "rebase", "-q", "-i", "HEAD~1", GIT_SEQUENCE_EDITOR="/usr/bin/sed -i 1ibreak")
            self.assert_nothing_shows(away)
            shutil.rmtree(away)

        self.one(change, [UNFINISHED])

    def test_a_patch_that_a_stopped_am_alone_holds(self):
        # Plants: L-NO-UNFINISHED, L-UNFINISHED-NOT-APPLY.
        def change(p):
            r = self.rig
            r.commit(p, "file.txt", "two\n")
            patch = os.path.join(r.top, "outside", "one.patch")
            r.write(patch, r.git(p, "format-patch", "-1", "--stdout") + "\n")
            r.git(p, "reset", "-q", "--hard", "HEAD~1")
            r.commit(p, "file.txt", "three\n")
            r.git(p, "push", "-q", "origin", "main")
            self.assertNotEqual(r.git_stops(p, "am", "-q", patch), 0)
            self.assert_nothing_shows(p)

        self.one(change, [UNFINISHED])

    def test_a_commit_that_a_bisect_alone_names(self):
        # Plants: L-NO-UNFINISHED, L-UNFINISHED-NOT-BISECT.
        def change(p):
            r = self.rig
            r.git(p, "switch", "-q", "--detach")
            r.commit(p, "second.txt")
            r.git(p, "bisect", "start")
            r.git(p, "bisect", "bad")
            r.git(p, "checkout", "-q", "main")
            self.assert_nothing_shows(p)

        self.one(change, [UNFINISHED])

    def assert_nothing_shows(self, folder):
        """The tree is clean and every commit of the head and of the branches is pushed."""
        self.assertEqual(self.rig.git(folder, "status", "--porcelain"), "")
        self.assertEqual(self.rig.git(folder, "rev-list", "HEAD", "--branches", "--not", "--remotes"), "")

    def test_a_commit_that_a_graft_file_hides(self):
        # Plants: L-GRAFTS.
        r = self.rig

        def change(p):
            pushed = r.git(p, "rev-parse", "HEAD")
            r.commit(p, "second.txt")
            r.git(p, "config", "advice.graftFileDeprecated", "false")
            r.write(os.path.join(p, ".git", "info", "grafts"), "%s %s\n" % (pushed, r.git(p, "rev-parse", "HEAD")))
            self.assertEqual(r.git(p, "rev-list", "main", "--not", "--remotes"), "", "The graft hides nothing")

        self.one(change, [branch("main")])

    def test_a_branch_with_a_commit_that_was_not_pushed(self):
        # Plants: L-NO-BRANCHES.
        self.one(lambda p: self.rig.commit(p, "second.txt"), [branch("main")])

    def test_a_branch_that_is_not_checked_out_with_a_commit_that_was_not_pushed(self):
        def change(p):
            self.rig.git(p, "checkout", "-q", "-b", "topic/one")
            self.rig.commit(p, "second.txt")
            self.rig.git(p, "checkout", "-q", "main")

        self.one(change, [branch("topic/one")])

    def test_a_repository_with_no_remote(self):
        r = self.rig

        def fill(f):
            os.makedirs(os.path.join(f, "proj"))
            r.git(os.path.join(f, "proj"), "init", "-q")
            r.commit(os.path.join(f, "proj"))

        self.fill(fill)
        self.assert_refused_for({"proj": [branch("main")]})

    def test_a_detached_head_with_a_commit_that_was_not_pushed(self):
        # Plants: L-NO-DETACHED.
        def change(p):
            self.rig.git(p, "checkout", "-q", "--detach")
            self.rig.commit(p, "second.txt")

        self.one(change, [DETACHED])

    def test_a_worktree_off_the_disk_with_a_detached_commit_is_found_from_its_git_folder(self):
        # Plants: L-NO-WORKTREE-HEADS.
        r = self.rig
        away = os.path.join(r.top, "outside", "away")

        def change(p):
            r.git(p, "worktree", "add", "-q", "--detach", away, "main")
            r.commit(away, "second.txt")

        self.one(change, [DETACHED])

    def test_a_linked_worktree_with_a_change(self):
        r = self.rig

        def change(p):
            r.git(p, "worktree", "add", "-q", "-b", "side", os.path.join(os.path.dirname(p), "side"))
            r.git(os.path.join(os.path.dirname(p), "side"), "push", "-q", "-u", "origin", "side")
            r.write(os.path.join(os.path.dirname(p), "side", "new.txt"), "New\n")

        self.fill(lambda f: change(r.repo(os.path.join(f, "proj"))))
        self.assert_refused_for({"side": [UNTRACKED]})

    def test_a_file_marked_assume_unchanged(self):
        def change(p):
            self.rig.git(p, "update-index", "--assume-unchanged", "file.txt")
            self.rig.write(os.path.join(p, "file.txt"), "two\n")

        self.one(change, [HIDDEN])

    def test_a_file_marked_skip_worktree_that_is_there(self):
        # Plants: L-NO-LS-FILES.
        def change(p):
            self.rig.git(p, "update-index", "--skip-worktree", "file.txt")
            self.rig.write(os.path.join(p, "file.txt"), "two\n")

        self.one(change, [HIDDEN])

    def submodule(self, f):
        r = self.rig
        r.repo(os.path.join(r.top, "outside", "library"), "library")
        proj = r.repo(os.path.join(f, "proj"))
        r.git(proj, "submodule", "add", "-q", os.path.join(r.top, "remotes", "library.git"), "sub")
        r.git(proj, "commit", "-q", "-m", "Submodule")
        r.git(proj, "push", "-q", "origin", "main")
        return proj

    def test_a_submodule_with_a_commit_that_was_not_pushed(self):
        r = self.rig

        def fill(f):
            proj = self.submodule(f)
            r.commit(os.path.join(proj, "sub"), "second.txt")

        self.fill(fill)
        result = r.release()
        found, _ = self.places(result)
        sub = set()
        for name in ("proj/sub", "proj/sub/.git", "proj/.git/modules/sub"):
            sub |= found.pop(name, set())
        self.assertIn(branch("main"), sub, found)
        # The superproject's record of the submodule's commit changed with it.
        self.assertEqual(found, {"proj": {CHANGES}})
        self.assert_nothing_changed()

    def test_a_submodules_git_folder_with_no_working_tree_is_still_looked_at(self):
        r = self.rig

        def fill(f):
            proj = self.submodule(f)
            sub = os.path.join(proj, "sub")
            r.git(sub, "checkout", "-q", "-b", "kept")
            r.commit(sub, "second.txt")
            r.git(sub, "checkout", "-q", "main")
            r.git(proj, "submodule", "deinit", "-q", "-f", "sub")

        self.fill(fill)
        self.assert_refused_for({("proj/.git/modules/sub",): [branch("kept")]})

    def test_a_submodule_that_the_settings_hide_from_status(self):
        # Plants: L-NO-IGNORE-SUBMODULES.
        r = self.rig

        def fill(f):
            proj = self.submodule(f)
            sub = os.path.join(proj, "sub")
            library = os.path.join(r.top, "outside", "library")
            r.commit(library, "second.txt")
            r.git(library, "push", "-q", "origin", "main")
            r.git(sub, "pull", "-q", "origin", "main")
            r.git(proj, "config", "diff.ignoreSubmodules", "all")
            r.git(proj, "config", "submodule.sub.ignore", "all")

        self.fill(fill)
        self.assert_refused_for({"proj": [CHANGES]})

    def test_a_nested_repository_under_an_untracked_folder_is_judged_by_itself(self):
        # Plants: L-NESTED-AS-UNTRACKED.
        r = self.rig

        def fill(f):
            proj = r.repo(os.path.join(f, "proj"))
            inner = r.repo(os.path.join(proj, "vendor", "deep", "inner"), "inner")
            r.commit(inner, "second.txt")

        self.fill(fill)
        self.assert_refused_for({"proj/vendor/deep/inner": [branch("main")]})

    def test_an_untracked_file_beside_a_nested_repository_is_the_outer_ones(self):
        r = self.rig

        def fill(f):
            proj = r.repo(os.path.join(f, "proj"))
            r.repo(os.path.join(proj, "vendor", "inner"), "inner")
            r.write(os.path.join(proj, "vendor", "notes.txt"), "Untracked\n")

        self.fill(fill)
        self.assert_refused_for({"proj": [UNTRACKED]})

    def test_a_bare_repository_is_looked_at(self):
        # Plants: L-ONLY-TREES.
        r = self.rig

        def fill(f):
            source = r.repo(os.path.join(r.top, "outside", "source"), "source")
            r.git(f, "clone", "-q", "--bare", source, os.path.join(f, "mirror.git"))

        self.fill(fill)
        # A bare repository's branches have no remote-tracking branch, so it is the only copy.
        self.assert_refused_for({"mirror.git": [branch("main")]})

    def test_every_reason_of_one_place_is_on_it(self):
        def change(p):
            self.rig.commit(p, "second.txt")
            self.rig.write(os.path.join(p, "file.txt"), "two\n")
            self.rig.git(p, "stash", "push", "-q")
            self.rig.write(os.path.join(p, "file.txt"), "three\n")
            self.rig.write(os.path.join(p, "new.txt"), "New\n")

        self.one(change, [CHANGES, UNTRACKED, STASH, branch("main")])

    def unreadable(self, change):
        r = self.rig
        self.fill(lambda f: change(f))
        result = r.release()
        found, _ = self.places(result)
        self.assertEqual({k.replace("/.git", ""): v for k, v in found.items()}, {"proj": {UNREAD}}, found)
        self.assert_nothing_changed()
        return result

    def test_a_repository_git_cannot_read(self):
        r = self.rig

        def change(f):
            r.repo(os.path.join(f, "proj"))
            r.write(os.path.join(f, "proj", ".git", "HEAD"), "Not a head\n")

        self.unreadable(change)

    def test_a_git_file_that_points_nowhere(self):
        r = self.rig
        self.unreadable(lambda f: r.write(os.path.join(f, "proj", ".git"), "gitdir: /nonexistent/x\n"))

    def test_an_empty_folder_named_git(self):
        self.unreadable(lambda f: os.makedirs(os.path.join(f, "proj", ".git")))

    def test_a_git_that_writes_on_stderr_and_exits_0(self):
        # Plants: L-STDERR-IGNORED.
        r = self.rig

        def change(f):
            proj = r.repo(os.path.join(f, "proj"))
            exclude = os.path.join(proj, ".git", "info", "exclude")
            r.write(exclude, "nothing\n")
            os.chmod(exclude, 0)

        result = self.unreadable(change)
        self.assertRegex(result.err, r"git could not read it: \S")

    def test_a_folder_that_cannot_be_read(self):
        # Plants: L-UNREADABLE-SKIPPED.
        r = self.rig

        def fill(f):
            r.repo(os.path.join(f, "proj"))
            r.write(os.path.join(f, "shut", "inside.txt"), "Unseen\n")
            os.chmod(os.path.join(f, "shut"), 0)

        self.fill(fill)
        result = r.release()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
        self.assertIn("/data/d/shut", result.err)
        self.assert_nothing_changed()

    def test_at_most_20_places_and_then_the_count_of_the_rest(self):
        # Plants: L-ALL-PLACES.
        r = self.rig

        def fill(f):
            for n in range(23):
                folder = os.path.join(f, "r%02d" % n)
                os.makedirs(folder)
                r.git(folder, "init", "-q")
                r.write(os.path.join(folder, "new.txt"), "New\n")

        self.fill(fill)
        result = r.release()
        found, more = self.places(result)
        self.assertEqual((len(found), more, len(result.errs())), (20, 3, 23))
        self.assert_nothing_changed()

    def test_a_control_character_in_a_path_is_written_as_a_question_mark(self):
        r = self.rig

        def fill(f):
            folder = os.path.join(f, "a\x1bb\nc\x7fd")
            os.makedirs(folder)
            r.git(folder, "init", "-q")
            r.write(os.path.join(folder, "new.txt"), "New\n")

        self.fill(fill)
        self.assert_refused_for({"a?b?c?d": [UNTRACKED]})

    # ---- What git is given, and what it may start ----

    def filtered(self, script):
        """A pushed repository whose clean filter is `script`, run by the next status."""
        r = self.rig
        path = os.path.join(r.top, "outside", "filter.sh")
        r.write(path, "#!/bin/sh\n" + script)
        os.chmod(path, 0o755)

        def fill(f):
            proj = r.repo(os.path.join(f, "proj"))
            r.commit(proj, ".gitattributes", "*.dat filter=case\n")
            r.commit(proj, "a.dat", "data\n")
            r.git(proj, "push", "-q", "origin", "main")
            r.git(proj, "config", "filter.case.clean", path)
            os.utime(os.path.join(proj, "a.dat"), (1000000000, 1000000000))

        self.fill(fill)

    def test_a_filter_that_writes_on_stderr_makes_the_place_unread_naming_its_first_line(self):
        self.filtered('echo "the filter speaks" >&2\necho "and again" >&2\nexec cat\n')
        result = self.rig.release()
        found, _ = self.places(result)
        self.assertEqual({k.replace("/.git", ""): v for k, v in found.items()}, {"proj": {UNREAD}}, found)
        self.assertIn("git could not read it: the filter speaks", result.err)
        self.assertNotIn("and again", result.err)

    def test_a_git_that_is_killed_and_says_nothing_makes_the_place_unread(self):
        # Plants: L-CODE-IGNORED.
        # The case's filter ends the git that runs it, so git exits with no word on stderr. The walk
        # up stops at the first git, which is one the case's release started.
        self.filtered(
            'p=$PPID\nwhile [ "$p" -gt 1 ]; do\n'
            '  if [ "$(cat /proc/$p/comm)" = git ]; then kill -9 "$p"; exit 0; fi\n'
            '  p=$(sed -n "s/^PPid:[[:space:]]*//p" /proc/$p/status)\ndone\nexec cat\n'
        )
        result = self.rig.release()
        found, _ = self.places(result)
        self.assertEqual({k.replace("/.git", ""): v for k, v in found.items()}, {"proj": {UNREAD}}, found)
        self.assert_nothing_changed()

    def test_git_has_the_pinned_environment_and_nothing_of_the_callers(self):
        # Plants: L-ENV-INHERITED.
        out = os.path.join(self.rig.top, "outside")
        self.filtered(
            ': > "%(o)s/ran"\n'
            'if [ -n "${AGENTSPACE_CASE_SENTINEL+set}" ]; then : > "%(o)s/leaked"; fi\n'
            '[ "$LC_ALL" = C ] && [ "$GIT_OPTIONAL_LOCKS" = 0 ] && [ "$GIT_TERMINAL_PROMPT" = 0 ] && '
            '[ "$GIT_NO_LAZY_FETCH" = 1 ] && [ "$GIT_NO_REPLACE_OBJECTS" = 1 ] && '
            '[ "$GIT_GRAFT_FILE" = /dev/null ] || : > "%(o)s/other"\n'
            "exec cat\n" % {"o": out}
        )
        self.assert_let_go(self.rig.release(env={"AGENTSPACE_CASE_SENTINEL": "1"}))
        self.assertTrue(os.path.exists(os.path.join(out, "ran")), "The case's filter did not run")
        self.assertFalse(os.path.exists(os.path.join(out, "leaked")), "The caller's environment reached git")
        self.assertFalse(os.path.exists(os.path.join(out, "other")), "A pinned variable is not as pinned")

    def test_what_a_filter_leaves_running_is_ended_with_gits_session(self):
        # Plants: L-NO-SESSION.
        out = os.path.join(self.rig.top, "outside", "left")
        self.filtered('sleep 60 </dev/null >/dev/null 2>&1 &\necho $! >> "%s"\nexec cat\n' % out)

        def end_left():
            if os.path.exists(out):
                for pid in read_text(out).split():
                    if alive(int(pid)):
                        os.kill(int(pid), signal.SIGKILL)

        self.addCleanup(end_left)
        self.assert_let_go(self.rig.release())
        pids = [int(x) for x in read_text(out).split()]
        self.assertTrue(pids, "The case's filter did not run")
        end = time.monotonic() + 3
        while any(alive(p) for p in pids) and time.monotonic() < end:
            time.sleep(0.05)
        self.assertEqual([p for p in pids if alive(p)], [], "A program git started is still running")

    def test_a_repositorys_fsmonitor_and_hooks_start_nothing(self):
        # Plants: L-FSMONITOR.
        r = self.rig
        ran = os.path.join(r.top, "outside", "ran")
        hook = os.path.join(r.top, "outside", "hooks", "post-index-change")
        monitor = os.path.join(r.top, "outside", "monitor.sh")
        for path, name in ((hook, "hook"), (monitor, "monitor")):
            r.write(path, '#!/bin/sh\necho %s >> "%s"\n' % (name, ran))
            os.chmod(path, 0o755)

        def fill(f):
            proj = r.repo(os.path.join(f, "proj"))
            r.git(proj, "config", "core.fsmonitor", monitor)
            r.git(proj, "config", "core.hooksPath", os.path.dirname(hook))
            os.utime(os.path.join(proj, "file.txt"), (1000000000, 1000000000))

        self.fill(fill)
        if os.path.exists(ran):
            os.remove(ran)
        self.assert_let_go(r.release())
        self.assertFalse(os.path.exists(ran), "A program of the repository's was started")


# ---------------------------------------------------------------------------------------------
# release: the steps (C6)
# ---------------------------------------------------------------------------------------------


class Release(DiskCase):
    def busy_holder(self, *how):
        """A process of this case's that holds the mounted disk, listed under <root>/proc."""
        r = self.rig
        p = subprocess.Popen(
            list(how),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            env={"PATH": "/usr/bin:/bin"},
            cwd=r.place() if how[0] == "sleep" else "/",
        )

        def end():
            p.kill()
            p.wait(timeout=10)

        self.addCleanup(end)
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            with open("/proc/%d/comm" % p.pid) as fh:
                if fh.read().strip() == "sleep":
                    break
            time.sleep(0.02)
        os.symlink("/proc/%d" % p.pid, os.path.join(r.root, "proc", str(p.pid)))
        return p

    def real_number(self):
        st = os.stat(self.rig.top)
        return "%d:%d" % (os.major(st.st_dev), os.minor(st.st_dev))

    def pushed(self, f):
        self.rig.repo(os.path.join(f, "proj"))

    def assert_kept(self, mounted=True):
        r = self.rig
        self.assertEqual(r.record(), VOL_D + "\n", "The record went")
        if mounted:
            self.assertEqual(r.mounted(), (r.dev(), "rw"), "Not mounted read-write")
        self.assert_never_lazy_or_forced()

    def assert_let_go(self, result):
        r = self.rig
        self.assertEqual(
            (result.code, result.outs(), result.errs()), (0, ["/data/d is let go of."], []), result.err[:2000]
        )
        self.assertIsNone(r.mounted())
        self.assertIsNone(r.record())
        self.assertFalse(os.path.lexists(r.place()), "The place is still there")
        self.assert_never_lazy_or_forced()

    def test_clean_work_is_read_only_before_the_second_look_and_then_let_go(self):
        # Plants: R-NO-READ-ONLY.
        r = self.rig
        r.set_up_state()
        r.populate(self.pushed)
        self.assert_let_go(r.release())
        order = [("ro" if c["tool"] == "mount" else c["tool"]) for c in r.calls() if c["tool"] in ("mount", "umount")]
        self.assertEqual(order, ["ro", "umount"])
        self.assertEqual(len(r.remounts("ro")), 1)
        for call in r.calls("mount") + r.calls("umount"):
            self.assertTrue(call["lock"], "%s ran without the disks' lock" % call["tool"])
            self.assertEqual(call["stdin"], "/dev/null")

    def test_work_made_during_the_first_look_is_found_by_the_second(self):
        # Plants: R-NO-SECOND-LOOK.
        r = self.rig
        r.set_up_state()
        r.populate(self.pushed)
        late = os.path.join(r.place(), "proj", "late.txt")
        r.rule("mount", match=["remount", "ro"], do=[["write", late, "Made while it looked\n"]])
        result = r.release()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
        self.assertEqual(result.errs()[0], FIRST_LINE)
        self.assertIn("  /data/d/proj: " + UNTRACKED, result.errs())
        self.assertEqual(r.calls("umount"), [])
        self.assert_kept()

    def test_a_file_system_that_stays_writable_under_a_read_only_mount_is_refused(self):
        # Plants: R-MOUNT-FLAG-ALONE.
        r = self.rig
        r.set_up_state()
        r.populate(self.pushed)
        r.rule("mount", match=["remount", "ro"], superblock="rw")
        self.assert_one_error(r.release(), "still writable")
        self.assertEqual(r.calls("umount"), [])
        self.assert_kept()

    def test_a_disk_that_something_else_unmounts_while_it_is_looked_at_is_refused_in_words(self):
        # Plants: R-GONE-MOUNT.
        r = self.rig
        r.set_up_state()
        r.populate(self.pushed)
        with_no_disk = read_text(r.mountinfo).splitlines(keepends=True)[0]
        r.rule("mount", match=["remount", "ro"], do=[["write", r.mountinfo, with_no_disk]], code=0)
        self.assert_one_error(r.release(), "Disk D:", "unmounted")
        self.assert_kept(mounted=False)
        self.assertEqual(r.calls("umount"), [])

    def test_a_disk_busy_to_be_made_read_only_is_refused(self):
        r = self.rig
        r.set_up_state()
        r.populate(self.pushed)
        r.rule(
            "mount",
            match=["remount", "ro"],
            code=32,
            stderr="mount: /data/d: mount point is busy.\n"
            "       dmesg(1) may have more information after failed mount system call.\n",
        )
        result = r.release()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
        self.assertEqual(r.calls("umount"), [])
        self.assert_kept()

    def test_a_busy_unmount_names_the_programs_that_hold_it_and_signals_none(self):
        # Plants: R-LAZY, R-NO-HOLDERS.
        r = self.rig
        r.set_up_state(number=self.real_number())
        r.populate(lambda f: r.write(os.path.join(f, "loose.txt"), "Held\n"))
        by_folder = self.busy_holder("sleep", "60")
        by_file = self.busy_holder("sh", "-c", 'exec 3< "$0"; exec sleep 60', os.path.join(r.place(), "loose.txt"))
        r.rule("umount", without=["-l", "--lazy"], code=32, stderr="umount: target is busy.\n")
        result = r.release()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
        self.assertEqual(len(result.errs()), 1, result.err[:600])
        for p in (by_folder, by_file):
            self.assertIn("sleep (%d)" % p.pid, result.err)
            self.assertIsNone(p.poll(), "A program that holds the disk was ended")
        self.assertEqual(len(r.calls("umount")), 1)
        self.assert_kept()

    def test_a_busy_unmount_with_no_holder_found_says_so(self):
        # Plants: R-LEFT-READ-ONLY, T-FULL-STOP.
        r = self.rig
        r.set_up_state()
        r.populate(self.pushed)
        r.rule("umount", code=32, stderr="umount: target is busy.\n")
        result = r.release()
        self.assertEqual((result.code, result.out, len(result.errs())), (1, "", 1), result.err[:600])
        self.assertRegex(result.err, r"(?i)\b(none|no program|no process|nothing)\b")
        self.assertNotRegex(result.err, r"\(\d+\)")
        self.assertIn("(umount exited 32: umount: target is busy).", result.err)
        self.assert_kept()

    def test_a_volume_that_is_no_disk_of_the_host_is_refused_since_nobody_can_look(self):
        r = self.rig
        r.set_record(VOL_D)
        r.make_place()
        result = r.release()
        self.assert_one_error(result, VOL_D)
        self.assertEqual(r.record(), VOL_D + "\n")
        self.assertTrue(os.path.isdir(r.place()) and r.immutable(r.place()))

    def unmounted(self, fill=None):
        r = self.rig
        r.set_up_state(mount=False)
        if fill:
            r.populate(fill)

    def test_a_clean_unmounted_disk_is_checked_mounted_read_only_looked_at_and_let_go(self):
        r = self.rig
        self.unmounted(self.pushed)
        self.assert_let_go(r.release())
        order = [c["tool"] for c in r.calls() if c["tool"] in ("e2fsck", "mount", "umount")]
        self.assertEqual(order, ["e2fsck", "mount", "umount"])
        self.assertIn("-p", r.calls("e2fsck")[0]["args"])
        self.assertRegex(" ".join(r.calls("mount")[0]["args"]), r"\bro\b")
        self.assertEqual(r.calls("mount")[0]["args"][-1], r.place())

    def test_an_unmounted_disk_with_work_is_refused_and_left_unmounted(self):
        # Plants: R-UNMOUNTED-NOT-LOOKED.
        r = self.rig
        self.unmounted(lambda f: (self.pushed(f), r.write(os.path.join(f, "proj", "new.txt"), "New\n")))
        result = r.release()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
        self.assertEqual(result.errs()[0], FIRST_LINE)
        self.assertIn("  /data/d/proj: " + UNTRACKED, result.errs())
        self.assertEqual(len(r.calls("umount")), 1)
        self.assert_place_shut()
        self.assertEqual(r.record(), VOL_D + "\n")

    def test_a_look_at_an_unmounted_disk_that_fails_leaves_it_unmounted_or_says_that_it_is_not(self):
        # Plants: R-FAILED-LOOK-LEFT.
        def fill(f):
            self.pushed(f)
            # A file where git keeps a folder: the look's own read of it fails, and no git does.
            r.write(os.path.join(f, "proj", ".git", "worktrees"), "Not a folder\n")

        for busy in (False, True):
            with self.subTest(busy=busy):
                self.rig = r = Rig(self)
                self.unmounted(fill)
                if busy:
                    r.rule("umount", code=32, stderr="umount: target is busy.\n")
                result = r.release()
                self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
                self.assertIn("Not a directory", result.errs()[0])
                self.assertEqual(len(r.calls("umount")), 1)
                self.assertEqual(r.record(), VOL_D + "\n")
                if busy:
                    self.assertEqual(r.mounted(), (r.dev(), "ro"))
                    self.assertEqual(len(result.errs()), 2, result.err[:600])
                    self.assertTrue(result.errs()[1].endswith("It is left mounted read-only."), result.err[:600])
                else:
                    self.assertEqual(len(result.errs()), 1, result.err[:600])
                    self.assert_place_shut()

    def test_a_new_unmounted_disk_has_nothing_to_look_at_and_is_not_formatted(self):
        r = self.rig
        dev = r.disk()
        r.make_place()
        r.set_record(VOL_D)
        before = digest(dev)
        self.assert_let_go(r.release())
        self.assertEqual(digest(dev), before)
        self.assertEqual(r.mkfs_calls(), [])
        self.assertEqual(r.calls("mount"), [])

    def test_an_unmounted_disk_that_cannot_be_looked_at_is_refused(self):
        for case in ("swap", "zero", "fsck", "mount"):
            with self.subTest(case=case):
                self.rig = r = Rig(self)
                if case in ("swap", "zero"):
                    dev = r.disk(holds="zero")
                    if case == "swap":
                        subprocess.run(
                            ["/usr/sbin/mkswap", "-q", dev],
                            stdin=subprocess.DEVNULL,
                            check=True,
                            capture_output=True,
                            timeout=60,
                        )
                    r.make_place()
                    r.set_record(VOL_D)
                else:
                    r.set_up_state(mount=False)
                    if case == "fsck":
                        r.rule("e2fsck", code=4, **FSCK_ERRORS)
                    else:
                        r.rule("mount", code=32, stderr="mount: the stand-in fails.\n")
                    dev = r.dev()
                before = digest(dev)
                result = r.release()
                self.assertEqual((result.code, result.out), (1, ""), "%s: %r" % (case, result.err[:600]))
                self.assertEqual(r.record(), VOL_D + "\n")
                self.assert_place_shut()
                self.assertEqual(r.mkfs_calls(), [])
                # An ext4 disk is checked with e2fsck, which MAY write; the others are only read.
                if case in ("swap", "zero"):
                    self.assertEqual(digest(dev), before)

    def test_discard_work_lets_go_of_a_disk_with_work_with_no_look(self):
        # Plants: R-DISCARD-LOOKS.
        r = self.rig
        r.set_up_state()
        r.populate(
            lambda f: (
                self.pushed(f),
                r.write(os.path.join(f, "proj", "new.txt"), "New\n"),
                os.makedirs(os.path.join(f, "bad", ".git")),
            )
        )
        self.assert_let_go(r.release(discard=True))
        self.assertEqual(r.remounts("ro"), [])
        self.assertEqual(len(r.calls("umount")), 1)
        self.assertTrue(r.calls("umount")[0]["lock"])

    def test_discard_work_on_a_busy_disk_is_still_never_lazy(self):
        r = self.rig
        r.set_up_state()
        r.rule("umount", without=["-l", "--lazy"], code=32, stderr="umount: target is busy.\n")
        result = r.release(discard=True)
        self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
        self.assert_kept()

    def test_discard_work_removes_the_record_of_a_volume_that_is_no_disk_and_does_not_wait(self):
        r = self.rig
        r.set_record(VOL_D)
        r.make_place()
        result = r.release(discard=True, wait="60")
        self.assert_let_go(result)
        self.assertLess(result.seconds, 30, "It waited for the disk")

    def test_discard_work_refuses_a_volume_that_went_away_while_its_file_system_is_still_mounted(self):
        # Plants: R-STALE-MOUNT.
        r = self.rig
        r.set_up_state()
        shutil.rmtree(os.path.join(r.root, "sys", "block", "nvme1n1"))
        # The volume, the place it is still mounted at, and what to run next.
        self.assert_one_error(
            r.release(discard=True),
            VOL_D,
            "still mounted at /data/d",
            "'sudo reboot'",
            "agentspace-operator disk -Remove with -DiscardWork",
        )
        self.assert_kept()
        self.assertEqual(r.calls("umount"), [])
        # A restart ends the mount, and the same command then finishes.
        r.run_tool("umount", r.place())
        self.assert_let_go(r.release(discard=True))

    def test_discard_work_leaves_another_volumes_record(self):
        # Plants: R-RECORD-ANY.
        r = self.rig
        r.set_record(VOL_E)
        result = r.release(discard=True)
        self.assertEqual(result.code, 0, result.err[:600])
        self.assertEqual(r.record(), VOL_E + "\n")


# ---------------------------------------------------------------------------------------------
# boot (C7)
# ---------------------------------------------------------------------------------------------


class Boot(DiskCase):
    def recorded(self, volume, letter, name, **more):
        """A disk as a set-up leaves it before a restart: recorded, its place shut, not mounted."""
        self.rig.set_up_state(volume, name=name, letter=letter, mount=False, **more)

    def no_change_to_sizes(self):
        self.assertEqual(self.rig.mkfs_calls(), [], "boot formatted")
        self.assertEqual(self.rig.calls("resize2fs"), [], "boot resized")

    def test_with_no_record_there_is_nothing_to_do(self):
        result = self.rig.boot()
        self.assertEqual((result.code, result.err), (0, ""), result.err[:600])
        self.assertEqual(self.rig.calls("mount"), [])

    def test_each_recorded_disk_is_checked_and_mounted_with_one_line_each(self):
        # Plants: B-RESIZES.
        r = self.rig
        self.recorded(VOL_D, "d", "nvme2n1")
        self.recorded(VOL_E, "e", "nvme1n1")
        result = r.boot()
        lines = result.outs() + result.errs()
        self.assertEqual((result.code, len(lines)), (0, 2), lines)
        self.assertEqual(r.mounted("d"), (r.dev("nvme2n1"), "rw"))
        self.assertEqual(r.mounted("e"), (r.dev("nvme1n1"), "rw"))
        self.assertEqual(len(r.calls("e2fsck")), 2)
        self.no_change_to_sizes()

    def test_a_missing_and_a_broken_disk_leave_their_places_shut_and_the_good_one_is_mounted(self):
        # Plants: B-STOPS-AT-FIRST.
        r = self.rig
        r.set_record(VOL_GONE, "d")
        r.make_place("d")
        self.recorded(VOL_E, "e", "nvme2n1")
        self.recorded(VOL_F, "f", "nvme3n1")
        r.rule("e2fsck", match=["nvme2n1"], code=4, **FSCK_ERRORS)
        result = r.boot()
        lines = result.outs() + result.errs()
        self.assertEqual((result.code, len(lines)), (1, 3), lines)
        self.assert_place_shut("d")
        self.assert_place_shut("e")
        self.assertEqual(r.mounted("f"), (r.dev("nvme3n1"), "rw"))
        self.assertTrue(any(VOL_GONE in x for x in lines), "The missing volume is not named: %r" % lines)
        self.no_change_to_sizes()

    def test_boot_never_formats_a_disk_that_reads_as_new(self):
        # Plants: B-FORMATS.
        r = self.rig
        dev = r.disk()
        r.make_place()
        r.set_record(VOL_D)
        before = digest(dev)
        result = r.boot()
        self.assertEqual(result.code, 1, result.out[:600])
        self.assertEqual(len(result.outs() + result.errs()), 1)
        self.assertEqual(digest(dev), before)
        self.no_change_to_sizes()
        self.assertEqual(r.calls("mount"), [])
        self.assert_place_shut()

    def test_boot_mounts_nothing_but_ext4(self):
        r = self.rig
        dev = r.disk(holds="zero")
        subprocess.run(
            ["/usr/sbin/mkfs.ext2", "-q", "-F", dev],
            stdin=subprocess.DEVNULL,
            check=True,
            capture_output=True,
            timeout=60,
        )
        r.make_place()
        r.set_record(VOL_D)
        result = r.boot()
        self.assertEqual(result.code, 1, result.out[:600])
        self.assertEqual(r.calls("mount"), [])
        self.assert_place_shut()

    def wait_for(self, what, seconds=20):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if what():
                return True
            time.sleep(0.1)
        return False

    def test_the_disks_that_are_there_are_mounted_first_and_the_lock_is_free_while_it_waits(self):
        r = self.rig
        r.set_record(VOL_D, "d")
        r.make_place("d")
        self.recorded(VOL_E, "e", "nvme2n1")
        started = time.monotonic()
        p = r.start("boot", wait="40")
        self.assertTrue(
            self.wait_for(lambda: r.mounted("e")),
            "The disk that is there was not mounted before the wait for the other",
        )
        lock = os.path.join(r.root, "run", "agentspace", "disks.lock")

        def free():
            fd = os.open(lock, os.O_RDWR | os.O_CREAT, 0o644)
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return True
            except OSError:
                return False
            finally:
                os.close(fd)

        os.makedirs(os.path.dirname(lock), exist_ok=True)
        time.sleep(1)
        self.assertTrue(self.wait_for(free, 5), "The lock is held while boot waits for a disk")
        self.assertIsNone(p.poll())
        r.disk(VOL_D, name="nvme1n1", holds="ext4")
        result = r.finish(p, started)
        self.assertEqual(result.code, 0, result.err[:600])
        self.assertEqual(r.mounted("d"), (r.dev("nvme1n1"), "rw"))

    def test_the_wait_is_for_all_the_missing_disks_together(self):
        # Plants: B-NO-WAIT.
        r = self.rig
        for letter, volume in (("d", VOL_D), ("e", VOL_E), ("f", VOL_F)):
            r.set_record(volume, letter)
            r.make_place(letter)
        result = r.boot(wait="6")
        self.assertEqual(result.code, 1, result.out[:600])
        self.assertGreaterEqual(result.seconds, 5, "It did not wait")
        self.assertLess(result.seconds, 11, "Each disk had a wait of its own")
        self.assertEqual(len(result.outs() + result.errs()), 3)
        for letter in "def":
            self.assert_place_shut(letter)


# ---------------------------------------------------------------------------------------------
# A disk with a name (H1 to H8)
# ---------------------------------------------------------------------------------------------

REPO = "agentspace-git-repo"
SCRATCH = "9876-scratch-storage"

# Not a disk's name: each reaches a path, a record or a message if it gets past the command line.
NOT_NAMES = (
    "",
    "a",
    "d",
    "D",
    "repo",
    "Agentspace-repo",
    "agentspace-Repo",
    "agentspace_git-repo",
    "agentspace--repo",
    "-agentspace-repo",
    "agentspace-repo-",
    "-",
    "--",
    "agentspace-repo\n",
    "\nagentspace-repo",
    "agentspace-repo\nx",
    "agentspace repo-x",
    "..",
    "../agentspace-repo",
    "agentspace-repo/..",
    "agentspace-repo/x",
    "/agentspace-repo",
    "agentspace-repo.new",
    "agentspace-repo\x7f",
    "agentspace-r\u00e9po",
    "agentspace-\uff11",
    "a-" + "b" * 39,
)


class NameCase(DiskCase):
    def assert_usage(self, *args):
        result = self.rig.run(*args)
        self.assertEqual((result.code, result.out, len(result.errs())), (2, "", 1), "%r: %r" % (args, result.err[:500]))
        self.assertTrue(result.errs()[0].startswith("Usage: "), "%r: %r" % (args, result.err[:300]))

    def assert_let_go(self, result, name=REPO):
        r = self.rig
        self.assertEqual(
            (result.code, result.outs(), result.errs()), (0, ["/data/%s is let go of." % name], []), result.err[:2000]
        )
        self.assertIsNone(r.mounted(name))
        self.assertIsNone(r.record(name))
        self.assertFalse(os.path.lexists(r.place(name)), "The place is still there")
        self.assert_never_lazy_or_forced()

    def refused(self, run, *parts):
        """One error that holds `parts`, no program that changes a disk, and the host as it was."""
        r = self.rig
        r.forget()
        os.makedirs(os.path.join(r.root, "run"), exist_ok=True)  # The lock's folder MAY be made.
        disks = [(r.dev(name), digest(r.dev(name))) for name in r.majors]
        before = r.tree("run")
        self.assert_one_error(run(), *parts)
        self.assertEqual([c["tool"] for c in r.calls() if c["tool"] != "blkid"], [])
        self.assertEqual(r.tree("run"), before, "The host changed")
        for dev, was in disks:
            self.assertEqual(digest(dev), was, "The disk's bytes changed")


class NameCommandLine(NameCase):
    def test_a_name_outside_the_form_is_a_usage_error_in_every_form_and_changes_nothing(self):
        # Plants: H2-NEWLINE, H2-LONG, H2-ONE-WORD, H2-UPPER, H2-SLASH-AND-DOT, H2-DOUBLE-HYPHEN.
        r = self.rig
        r.set_up_state(letter=REPO)
        before = r.tree()
        for name in NOT_NAMES:
            for args in (
                ["set-up", "--volume", VOL_D, "--name", name, "--gib", "1"],
                ["release", "--volume", VOL_D, "--name", name, "--discard-work"],
                ["check", "--name", name],
            ):
                self.assert_usage(*args)
        self.assertEqual(r.calls(), [], "A usage error started a program")
        self.assertEqual(r.tree(), before)

    def test_a_form_takes_one_letter_or_one_name_and_check_a_name_alone(self):
        # Plants: H1-BOTH, H1-CHECK-TAKES-LETTER.
        r = self.rig
        r.disk()
        before = r.tree()
        gib = ["--gib", "1"]
        for form, more in ((["set-up", "--volume", VOL_D], gib), (["release", "--volume", VOL_D], [])):
            for disk in (
                ["--letter", "D", "--name", REPO],
                ["--name", REPO, "--letter", "D"],
                ["--name", REPO, "--name", REPO],
                ["--name", REPO, "--name", SCRATCH],
                [],
                ["--name"],
                ["--letter", REPO],
                ["--name", "D"],
                ["--name=" + REPO],
            ):
                self.assert_usage(*form, *disk, *more)
                self.assert_usage(*form, *more, *disk)
        for args in (
            [],
            ["--letter", "D"],
            ["--letter", "D", "--name", REPO],
            ["--name", REPO, "--name", REPO],
            ["--name", REPO, "--volume", VOL_D],
            ["--name", REPO, "--gib", "1"],
            ["--name", REPO, "x"],
        ):
            self.assert_usage("check", *args)
        for args in (["boot", "--name", REPO], ["boot", REPO], [REPO], ["--name", REPO]):
            self.assert_usage(*args)
        self.assertEqual(r.calls(), [])
        self.assertEqual(r.tree(), before)

    def test_the_shortest_and_the_longest_name_and_one_that_says_nothing_are_taken(self):
        # Whether a name says something is the operator's rule and not this program's (H2).
        for name in ("a-b", "a-" + "b" * 38, "1-2", "data-disk"):
            with self.subTest(name=name):
                self.rig = r = Rig(self)
                dev = r.disk()
                self.assertEqual(r.check(name).code, 0)
                self.assert_done(r.set_up(letter=name), name)
                self.assertEqual(r.mounted(name), (dev, "rw"))


class Restore(NameCase):
    def test_a_copy_replaced_during_identification_or_repair_is_not_used(self):
        for step in ("blkid", "e2fsck"):
            with self.subTest(step=step):
                self.rig = r = Rig(self)
                r.disk(holds="ext4")
                r.rule(step, then=[["sys", "nvme1n1", "device/serial", VOL_E.replace("-", "") + "\n"]])
                result = r.run("restore", "--volume", VOL_D, "--name", REPO, "--gib", "1")
                self.assert_one_error(result, "went away")
                self.assertEqual(len(r.calls("e2fsck")), int(step == "e2fsck"))
                self.assertIsNone(r.record(REPO))
                self.assertIsNone(r.mounted(REPO))
                self.assertEqual(r.calls("resize2fs"), [])

    def test_a_copy_that_looks_new_must_never_be_formatted(self):
        r = self.rig
        r.disk()

        def restore():
            result = r.run("restore", "--volume", VOL_D, "--name", REPO, "--gib", "1")
            self.assertEqual(len(r.mkfs_calls()), 0, "A copy MUST NOT be formatted")
            return result

        self.refused(restore, "copy")

    def test_the_copy_and_the_source_can_share_an_ext4_uuid_and_only_the_copy_grows(self):
        r = self.rig
        r.set_up_state(letter=REPO)
        dev = r.disk(volume=VOL_E, name="nvme2n1", holds="zero")
        # The stand-in disks are sparse. Copy the filesystem with holes preserved.
        subprocess.run(["/usr/bin/cp", "--sparse=always", r.dev(), dev], check=True, capture_output=True, timeout=60)
        r.grow(2 * SIZE, name="nvme2n1")
        for _ in range(2):
            self.assert_done(r.run("restore", "--volume", VOL_E, "--name", SCRATCH, "--gib", "2"), SCRATCH)
        self.assertEqual(r.mkfs_calls(), [])
        self.assertEqual(r.mounted(REPO), (r.dev(), "rw"))
        self.assertEqual(r.mounted(SCRATCH), (dev, "rw"))
        self.assertEqual(r.record(SCRATCH), VOL_E + "\n")
        self.assertEqual([c["args"][-1] for c in r.calls("resize2fs")], [dev, dev])
        for path, blocks in ((r.dev(), 262_144), (dev, 524_288)):
            head = subprocess.run(["/usr/sbin/dumpe2fs", "-h", path], capture_output=True, check=True, timeout=30)
            self.assertIn(f"Block count:              {blocks}", head.stdout.decode())


class NameSetUp(NameCase):
    def test_a_new_disk_is_set_up_at_its_name_in_the_letters_order(self):
        r = self.rig
        dev = r.disk()
        self.assert_done(r.set_up(letter=REPO), REPO)
        self.assertEqual(
            [c["tool"] for c in r.calls() if c["tool"] in ("chattr", "mkfs.ext4", "e2fsck", "mount")],
            ["chattr", "mkfs.ext4", "e2fsck", "mount"],
        )
        self.assertEqual(
            r.mkfs_calls()[0]["places"][REPO], {"exists": True, "dir": True, "immutable": True, "entries": 0}
        )
        self.assertEqual(r.mkfs_calls()[0]["args"], [*MKFS_OPTIONS, dev])
        self.assertEqual(r.mounts_made()[0]["records"], {REPO: VOL_D + "\n"})
        self.assertEqual(r.mounted(REPO), (dev, "rw"))
        self.assertEqual(os.listdir(os.path.join(r.root, "data")), [REPO], "Another place was made")
        self.assertEqual(os.listdir(os.path.dirname(r.record_path())), [REPO])
        self.assertEqual(r.record(REPO), VOL_D + "\n")
        self.assertEqual(stat.S_IMODE(os.stat(r.record_path(REPO)).st_mode), 0o644)
        self.assertTrue(all(c["lock"] for c in r.calls() if c["tool"] != "blkid"))

    def test_a_run_cut_off_at_any_step_is_finished_by_the_same_command(self):
        for tool, when, formats in (
            ("chattr", "after", 0),
            ("mkfs.ext4", "before", 1),
            ("mkfs.ext4", "after", 1),
            ("e2fsck", "after", 1),
            ("mount", "before", 1),
            ("mount", "after", 1),
            ("resize2fs", "before", 1),
            ("resize2fs", "after", 1),
        ):
            with self.subTest(tool=tool, when=when):
                self.rig = r = Rig(self)
                dev = r.disk()
                r.rule(tool, kill=when, times=1)
                first = r.set_up(letter=REPO)
                self.assertEqual(first.code, -signal.SIGKILL, first.err[:600])
                self.assertEqual(len(r.mkfs_calls()), formats)
                if r.mounted(REPO) is None:
                    self.assert_place_shut(REPO)
                self.assertEqual(r.check(REPO).code, 0, "The operator's repeat would be refused")
                self.assert_done(r.set_up(letter=REPO), REPO)
                self.assertEqual(len(r.mkfs_calls()), 2 if (tool, when) == ("mkfs.ext4", "before") else 1)
                self.assertEqual((r.mounted(REPO), len(r.mounts())), ((dev, "rw"), 2))
                self.assertEqual(os.listdir(os.path.dirname(r.record_path())), [REPO])

    def test_a_record_cut_off_before_its_rename_is_written_by_the_same_command(self):
        for left in ("", "vol-0d0", VOL_D + "\n"):
            with self.subTest(left=left):
                self.rig = r = Rig(self)
                dev = r.disk(holds="ext4")
                r.make_place(REPO)
                r.write(r.record_path(REPO + ".new"), left)
                self.assertEqual((r.boot().code, r.mounted(REPO)), (0, None), "A cut-off record was mounted")
                self.assert_done(r.set_up(letter=REPO), REPO)
                self.assertEqual(r.mounted(REPO), (dev, "rw"))
                self.assertEqual(os.listdir(os.path.dirname(r.record_path())), [REPO])

    def test_a_disk_with_a_name_is_grown_and_made_writable_where_it_is(self):
        r = self.rig
        r.set_up_state(letter=REPO)
        r.populate(lambda f: r.write(os.path.join(f, "kept.txt"), "Kept\n"), letter=REPO)
        r.run_tool("mount", "-o", "remount,ro", r.place(REPO))
        r.grow(2 * SIZE)
        r.forget()
        self.assert_done(r.set_up(letter=REPO, gib=2), REPO)
        self.assertEqual(r.mounted(REPO), (r.dev(), "rw"))
        self.assertEqual((len(r.calls("resize2fs")), r.mkfs_calls(), r.calls("umount")), (1, [], []))
        self.assertEqual(read_text(os.path.join(r.place(REPO), "kept.txt")), "Kept\n")

    def test_two_names_and_a_letter_are_set_up_side_by_side(self):
        r = self.rig
        disks = ((VOL_D, "nvme1n1", "D"), (VOL_E, "nvme2n1", REPO), (VOL_F, "nvme3n1", SCRATCH))
        for volume, dev, disk in disks:
            r.disk(volume, name=dev)
            self.assert_done(r.set_up(volume, disk), disk.lower())
        for volume, dev, disk in disks:
            self.assertEqual(r.mounted(disk.lower()), (r.dev(dev), "rw"))
            self.assertEqual(r.record(disk.lower()), volume + "\n")

    def test_a_volume_recorded_at_one_place_is_refused_at_any_other(self):
        # Plants: H6-LETTERS-ALONE, H6-NAMES-ALONE, H8-LETTER-REFUSED.
        for at, asked in (("d", REPO), (REPO, "D"), (REPO, SCRATCH), (SCRATCH, REPO)):
            for mount in (False, True):
                with self.subTest(at=at, asked=asked, mount=mount):
                    self.rig = r = Rig(self)
                    r.set_up_state(letter=at, mount=mount)
                    self.refused(
                        lambda: r.set_up(letter=asked),
                        VOL_D,
                        "/data/" + at,
                        "/data/" + asked.lower(),
                        "nothing was changed",
                    )
                    self.assertFalse(os.path.lexists(r.place(asked.lower())), "The other place was made")
                    # At its own place it is set up as before.
                    self.assert_done(r.set_up(letter=at.upper() if at == "d" else at), at)

    def test_a_volume_is_found_among_more_records_than_a_host_has_disks(self):
        r = self.rig
        for i in range(6):
            r.set_record("vol-0%d" % i, "gone-disk-%d" % i)
        r.set_up_state(letter="z-last", mount=False)
        self.refused(lambda: r.set_up(letter=REPO), VOL_D, "/data/z-last")

    def test_a_second_volume_is_refused_at_a_name_that_has_one(self):
        for mount in (False, True):
            with self.subTest(mount=mount):
                self.rig = r = Rig(self)
                r.set_up_state(VOL_E, name="nvme2n1", letter=REPO, mount=mount)
                r.disk(VOL_D)
                self.refused(lambda: r.set_up(letter=REPO), "/data/" + REPO, "nothing was changed")
                self.assertEqual(r.record(REPO), VOL_E + "\n")

    def test_a_records_folder_or_a_record_that_cannot_be_read_refuses_a_set_up(self):
        r = self.rig
        r.disk()
        r.set_record(VOL_E, SCRATCH)
        records = os.path.dirname(r.record_path())
        os.chmod(records, 0)
        try:
            self.refused(lambda: r.set_up(letter=REPO), "/var/lib/agentspace/disks")
        finally:
            os.chmod(records, 0o755)
        os.remove(r.record_path(SCRATCH))
        os.mkdir(r.record_path(SCRATCH))
        self.refused(lambda: r.set_up(letter=REPO), "/var/lib/agentspace/disks/" + SCRATCH)

    def test_a_named_place_that_holds_files_or_is_a_link_is_refused(self):
        r = self.rig
        r.disk()
        r.write(os.path.join(r.place(REPO), "left.txt"), "Work of the boot disk\n")
        self.refused(lambda: r.set_up(letter=REPO), "/data/%s holds files" % REPO)
        shutil.rmtree(r.place(REPO))
        os.symlink(os.path.join(r.top, "outside"), r.place(REPO))
        self.refused(lambda: r.set_up(letter=REPO), "/data/%s is not a folder of its own" % REPO)


class NameRelease(NameCase):
    def work(self, name=REPO):
        def fill(f):
            self.rig.repo(os.path.join(f, "proj"))
            self.rig.write(os.path.join(f, "proj", "new.txt"), "New\n")

        self.rig.populate(fill, letter=name)

    def test_work_refuses_a_removal_in_the_names_words_and_none_lets_go(self):
        # Plants: H7-COLON-FOR-ALL.
        for mount in (True, False):
            with self.subTest(mount=mount):
                self.rig = r = Rig(self)
                r.set_up_state(letter=REPO, mount=mount)
                r.set_record(VOL_GONE, "d")
                r.set_record(VOL_GONE, SCRATCH)
                self.work()
                result = r.release(letter=REPO)
                self.assertEqual((result.code, result.out), (1, ""))
                self.assertEqual(
                    result.errs(),
                    [
                        "Disk %s holds work that is only there, so it was not removed:" % REPO,
                        "  /data/%s/proj: %s" % (REPO, UNTRACKED),
                        LAST_LINE,
                    ],
                )
                self.assertEqual(r.record(REPO), VOL_D + "\n")
                self.assertEqual(r.mounted(REPO), (r.dev(), "rw") if mount else None)
                r.populate(lambda f: os.remove(os.path.join(f, "proj", "new.txt")), letter=REPO)
                self.assert_let_go(r.release(letter=REPO))
                self.assertEqual((r.record("d"), r.record(SCRATCH)), (VOL_GONE + "\n",) * 2)

    def test_the_refusals_call_a_letter_as_before_and_a_name_by_itself(self):
        # Plants: H7-COLON-FOR-ALL, H7-COLON-FOR-NONE.
        for disk, said in (("D", "Disk D:"), (REPO, "Disk " + REPO)):
            with self.subTest(disk=disk):
                self.rig = r = Rig(self)
                r.set_up_state(letter=disk.lower())
                r.rule("umount", code=32, stderr="umount: target is busy.\n")
                self.assert_one_error(r.release(letter=disk), said + " is in use, so it was not let go of (")
                r.no_rules()
                r.rule("mount", match=["remount", "ro"], superblock="rw")
                self.assert_one_error(r.release(letter=disk), said + " is still writable, ")
                r.no_rules()
                r.rule("umount", code=32, stderr="umount: target is busy.\n")
                r.rule("mount", match=["remount", "rw"], code=32, stderr="mount: the stand-in fails.\n")
                result = r.release(letter=disk)
                self.assertEqual((result.code, len(result.errs())), (1, 2), result.err[:600])
                self.assertTrue(result.errs()[1].startswith(said + " is left read-only, "), result.err[:600])
                self.assertIn("agentspace-operator disk -Add %s with the size it has" % disk, result.errs()[1])
                r.no_rules()
                self.assert_done(r.set_up(letter=disk), disk.lower())
                self.assertEqual(r.mounted(disk.lower()), (r.dev(), "rw"))

    def test_a_removal_cut_off_at_any_step_is_finished_by_the_same_command(self):
        for tool, when, match in (
            ("mount", "after", ["remount", "ro"]),
            ("umount", "before", []),
            ("umount", "after", []),
            ("chattr", "before", ["-i"]),
            ("chattr", "after", ["-i"]),
        ):
            with self.subTest(tool=tool, when=when):
                self.rig = r = Rig(self)
                r.set_up_state(letter=REPO)
                r.set_up_state(VOL_E, name="nvme2n1", letter="d")
                r.rule(tool, kill=when, times=1, match=match)
                first = r.release(letter=REPO)
                self.assertEqual(first.code, -signal.SIGKILL, first.err[:600])
                self.assert_let_go(r.release(letter=REPO))
                self.assertEqual((r.record("d"), r.mounted("d")), (VOL_E + "\n", (r.dev("nvme2n1"), "rw")))

    def test_discard_work_lets_go_of_a_name_whose_volume_is_gone(self):
        r = self.rig
        r.set_record(VOL_GONE, REPO)
        r.make_place(REPO)
        self.assert_let_go(r.release(VOL_GONE, REPO, discard=True))

    def test_a_disk_mounted_at_one_place_is_not_let_go_of_at_another(self):
        for at, asked in (("d", REPO), (REPO, "D"), (REPO, SCRATCH)):
            for discard in (False, True):
                with self.subTest(at=at, asked=asked, discard=discard):
                    self.rig = r = Rig(self)
                    r.set_up_state(letter=at)
                    self.refused(lambda: r.release(letter=asked, discard=discard), "is mounted at /data/" + at)

    def test_an_unmounted_disk_asked_for_at_another_place_is_still_looked_at_for_work(self):
        for at, asked in (("d", REPO), (REPO, "D")):
            with self.subTest(at=at, asked=asked):
                self.rig = r = Rig(self)
                r.set_up_state(letter=at, mount=False)
                r.populate(
                    lambda f: r.write(os.path.join(r.repo(os.path.join(f, "proj")), "new.txt"), "New\n"), letter=at
                )
                result = r.release(letter=asked)
                self.assertEqual((result.code, result.out), (1, ""))
                self.assertIn("  /data/%s/proj: %s" % (asked.lower(), UNTRACKED), result.errs())
                self.assertEqual((r.record(at), r.mounted(asked.lower())), (VOL_D + "\n", None))

    def test_a_place_that_holds_files_is_never_removed_with_its_record(self):
        r = self.rig
        r.set_record(VOL_GONE, REPO)
        r.write(os.path.join(r.place(REPO), "left.txt"), "Work of the boot disk\n")
        self.assertEqual(r.release(VOL_GONE, REPO, discard=True).code, 0)
        self.assertEqual(os.listdir(r.place(REPO)), ["left.txt"])


class NameCheck(NameCase):
    def answers(self, *parts):
        """What check says, and that it wrote nothing, not even a lock file, and started nothing."""
        r = self.rig
        r.forget()
        before = r.tree()
        result = r.check(REPO)
        self.assertEqual(r.tree(), before, "check changed the host")
        self.assertEqual(r.calls(), [], "check started a program")
        if parts:
            self.assert_one_error(result, *parts)
        else:
            self.assertEqual((result.code, result.out, result.err), (0, "", ""))

    def test_it_says_nothing_where_a_disk_can_be_mounted_and_writes_nothing(self):
        # Plants: H4-LOCKS, H4-MAKES, H4-SAYS.
        r = self.rig
        self.answers()  # No /data, no records and no /run/agentspace.
        self.assertFalse(os.path.lexists(os.path.join(r.root, "run")))
        os.mkdir(os.path.join(r.root, "data"))
        self.answers()
        r.make_place(REPO)
        self.answers()
        r.write(os.path.join(r.place("d"), "other.txt"), "Another place's\n")
        self.answers()

    def test_a_place_with_a_file_system_mounted_is_set_ups_to_judge(self):
        # Plants: H4-MOUNTED-REFUSED.
        r = self.rig
        r.set_up_state(letter=REPO)
        r.populate(lambda f: r.write(os.path.join(f, "work.txt"), "Kept\n"), letter=REPO)
        self.answers()

    def test_it_refuses_a_place_that_no_disk_could_be_mounted_at(self):
        # Plants: H4-FILES-PASS, H4-DATA-NOT-LOOKED-AT.
        r = self.rig
        data, outside = os.path.join(r.root, "data"), os.path.join(r.top, "outside")
        r.write(os.path.join(r.place(REPO), "left.txt"), "Work of the boot disk\n")
        self.answers("/data/%s holds files of the boot disk" % REPO)
        shutil.rmtree(r.place(REPO))
        r.write(r.place(REPO), "Not a folder\n")
        self.answers("/data/%s is not a folder of its own" % REPO)
        os.remove(r.place(REPO))
        for target in (outside, os.path.join(outside, "nothing")):
            os.symlink(target, r.place(REPO))
            self.answers("/data/%s is not a folder of its own" % REPO)
            os.remove(r.place(REPO))
        os.rmdir(data)
        r.write(data, "Not a folder\n")
        self.answers("/data is not a folder of its own")
        os.remove(data)
        os.symlink(outside, data)
        self.answers("/data is not a folder of its own")
        os.remove(data)
        os.makedirs(r.place(REPO))
        os.chmod(r.place(REPO), 0)
        self.answers("/data/" + REPO)
        os.chmod(r.place(REPO), 0o755)

    def test_it_refuses_when_it_cannot_read_what_is_mounted(self):
        os.remove(self.rig.mountinfo)
        self.answers("/proc/self/mountinfo")

    def test_it_answers_while_another_run_holds_the_lock(self):
        # Plants: H4-LOCKS.
        r = self.rig
        os.makedirs(os.path.join(r.root, "run", "agentspace"))
        fd = os.open(os.path.join(r.root, "run", "agentspace", "disks.lock"), os.O_RDWR | os.O_CREAT, 0o600)
        self.addCleanup(os.close, fd)
        fcntl.flock(fd, fcntl.LOCK_EX)
        self.answers()


class NameBoot(NameCase):
    def ready(self, result):
        """The places of the lines that say a disk is ready, in order."""
        return [re.fullmatch(r"/data/(\S+): \d+\.\d GiB, \d+\.\d GiB free", x)[1] for x in result.outs()]  # pyright: ignore[reportOptionalSubscript]  # None fails the test

    def test_letters_are_mounted_first_and_then_names_in_order(self):
        # Plants: H5-NAMES-FIRST, H5-LETTERS-ALONE.
        r = self.rig
        for volume, disk, dev in (
            (VOL_D, "g", "nvme1n1"),
            (VOL_E, REPO, "nvme2n1"),
            (VOL_F, SCRATCH, "nvme3n1"),
            (VOL_GONE, "d", "nvme4n1"),
        ):
            r.set_up_state(volume, name=dev, letter=disk, mount=False)
        r.forget()
        result = r.boot()
        self.assertEqual((result.code, result.err), (0, ""))
        self.assertEqual(self.ready(result), ["d", "g", SCRATCH, REPO])
        self.assertEqual(
            [c["args"][-2:] for c in r.calls("mount")],
            [
                [r.dev(dev), r.place(disk)]
                for dev, disk in (("nvme4n1", "d"), ("nvme1n1", "g"), ("nvme3n1", SCRATCH), ("nvme2n1", REPO))
            ],
        )
        self.assertEqual((r.mkfs_calls(), r.calls("resize2fs")), ([], []))
        # Again, with all of them mounted, it changes nothing.
        r.forget()
        self.assertEqual(self.ready(r.boot()), ["d", "g", SCRATCH, REPO])
        self.assertEqual(r.calls(), [])

    def test_a_missing_and_a_broken_disk_keep_no_other_from_being_mounted(self):
        # Plants: H5-UNREAD-RECORD-ENDS-IT.
        r = self.rig
        for disk in ("d", "aa-missing"):
            r.set_record(VOL_GONE, disk)
            r.make_place(disk)
        r.set_up_state(VOL_E, name="nvme2n1", letter="bb-broken", mount=False)
        r.set_up_state(VOL_F, name="nvme3n1", letter=REPO, mount=False)
        r.set_record("not a volume", "cc-no-volume")
        os.mkdir(r.record_path("dd-a-folder"))
        r.rule("e2fsck", match=["nvme2n1"], code=4, **FSCK_ERRORS)
        result = r.boot()
        self.assertEqual((result.code, self.ready(result), len(result.errs())), (1, [REPO], 5), result.err[:2000])
        for word in ("/data/d", "/data/aa-missing", VOL_E, "disks/cc-no-volume", "disks/dd-a-folder"):
            self.assertEqual(
                len([x for x in result.errs() if re.search(re.escape(word) + r"(?![\w-])", x)]),
                1,
                "%s: %r" % (word, result.err[:2000]),
            )
        self.assertEqual(r.mounted(REPO), (r.dev("nvme3n1"), "rw"))
        for disk in ("d", "aa-missing", "bb-broken"):
            self.assert_place_shut(disk)

    def test_a_file_that_is_no_disks_record_is_one_line_and_is_not_mounted(self):
        # Plants: H5-ANY-FILE, H5-STRAY-SILENT, H5-STRAY-IS-NO-FAILURE.
        r = self.rig
        r.set_up_state(VOL_E, name="nvme2n1", letter=REPO, mount=False)
        r.disk(VOL_D, holds="ext4")
        strays = [
            "D",
            "c",
            "de",
            "repo",
            "Agentspace-repo",
            "a-" + "b" * 39,
            "bad-name\n",
            ".hidden-name",
            REPO + ".new.new",
            "repo.new",
            ".new",
        ]
        for name in strays:
            r.set_record(VOL_D, name)
        places = sorted(os.listdir(os.path.join(r.root, "data")))
        result = r.boot()
        self.assertEqual((result.code, self.ready(result)), (1, [REPO]), result.err[:3000])
        self.assertEqual(
            sorted(x.split(" ")[0] for x in result.errs()),
            sorted("/var/lib/agentspace/disks/" + x.replace("\n", "?") for x in strays),
        )
        self.assertEqual(sorted(os.listdir(os.path.join(r.root, "data"))), places, "A place was made")
        self.assertEqual(len(r.mounts_made()), 1)
        # None of them is a record for a set-up either.
        self.assert_done(r.set_up(VOL_D, SCRATCH), SCRATCH)

    def test_what_a_cut_off_write_left_is_passed_over_with_no_line_and_no_failure(self):
        # Plants: H5-NEW-IS-STRAY.
        r = self.rig
        r.set_up_state(letter=REPO, mount=False)
        for name in ("d.new", REPO + ".new", SCRATCH + ".new"):
            r.set_record(VOL_E, name)
        result = r.boot()
        self.assertEqual((result.code, self.ready(result), result.err), (0, [REPO], ""))
        self.assertEqual(os.listdir(os.path.join(r.root, "data")), [REPO])

    def test_a_records_folder_that_cannot_be_listed_is_a_failure_with_its_reason(self):
        # Plants: H5-UNREAD-IS-NO-DISKS.
        r = self.rig
        r.set_record(VOL_D, REPO)
        records = os.path.dirname(r.record_path())
        os.chmod(records, 0)
        try:
            self.assert_one_error(r.boot(), "Permission denied", "/var/lib/agentspace/disks")
        finally:
            os.chmod(records, 0o755)
        shutil.rmtree(records)
        r.write(records, "Not a folder\n")
        self.assert_one_error(r.boot(), "Not a directory", "/var/lib/agentspace/disks")

    def test_one_volume_in_two_records_is_mounted_once(self):
        r = self.rig
        r.set_up_state(letter="d", mount=False)
        r.set_record(VOL_D, REPO)
        result = r.boot()
        self.assertEqual((result.code, self.ready(result), len(result.errs())), (1, ["d"], 1), result.err[:600])
        self.assertEqual(len(r.mounts()), 2)

    def test_a_new_disk_is_not_formatted_and_the_line_names_it_for_the_operator(self):
        r = self.rig
        dev = r.disk()
        r.make_place(REPO)
        r.set_record(VOL_D, REPO)
        before = digest(dev)
        self.assert_one_error(r.boot(), "agentspace-operator disk -Add %s with the size it has" % REPO)
        self.assertEqual((digest(dev), r.mkfs_calls(), r.calls("mount")), (before, [], []))
        self.assert_place_shut(REPO)

    def test_six_missing_disks_have_one_wait_and_the_lock_is_free_in_it(self):
        # Plants: H5-A-WAIT-EACH.
        r = self.rig
        names = ["d"] + ["gone-disk-%d" % i for i in range(5)]
        for i, name in enumerate(names):
            r.set_record("vol-0%d" % i, name)
        r.set_up_state(VOL_E, name="nvme2n1", letter=REPO, mount=False)
        started = time.monotonic()
        p = r.start("boot", wait="8")
        while not r.mounted(REPO) and time.monotonic() - started < 6:
            time.sleep(0.1)
        self.assertTrue(r.mounted(REPO), "The disk that is there waited for the others")
        time.sleep(1)
        fd = os.open(os.path.join(r.root, "run", "agentspace", "disks.lock"), os.O_RDWR)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        finally:
            os.close(fd)
        self.assertIsNone(p.poll())
        result = r.finish(p, started)
        self.assertEqual((result.code, self.ready(result), len(result.errs())), (1, [REPO], 6), result.err[:2000])
        self.assertGreaterEqual(result.seconds, 7, "It did not wait")
        self.assertLess(result.seconds, 14, "Each disk had a wait of its own")
        for name in names:
            self.assert_place_shut(name)


# ---------------------------------------------------------------------------------------------
# rename: a disk that is there gets a new name (#0611; C1 to C9)
# ---------------------------------------------------------------------------------------------

THIRD = "swimcoach-build-cache"

# Runs the program under test with os.rename, os.replace, os.unlink, os.remove and os.fsync watched
# where they touch the records' folder: the record's commit is no program, so no stand-in sees it. Each
# such call is logged with every record the folder holds after it, and `cut` ends the run just before
# or just after the call that puts a record in place.
WATCH = r"""
import json, os, runpy, signal, sys

program, cut, log = sys.argv[1:4]
records = os.environ["AGENTSPACE_DISK_ROOT"] + "/var/lib/agentspace/disks"


def held():
    out = {}
    try:
        for name in os.listdir(records):
            try:
                with open(os.path.join(records, name)) as fh:
                    out[name] = fh.read()
            except OSError:
                out[name] = None
    except OSError:
        pass
    return out


def note(what):
    with open(log, "a") as fh:
        fh.write(json.dumps([what, held()]) + "\n")


def watch(word, paths):
    real = getattr(os, word)

    def call(*args, **more):
        named = [os.fsdecode(x) for x in args[:paths]]
        if not any(os.path.dirname(x) == records for x in named):
            return real(*args, **more)
        puts = paths == 2 and not named[1].endswith(".new")
        if puts and cut == "before":
            os.kill(os.getpid(), signal.SIGKILL)
        real(*args, **more)
        note([word, *(os.path.basename(x) for x in named)])
        if puts and cut == "after":
            os.kill(os.getpid(), signal.SIGKILL)

    setattr(os, word, call)


for word, paths in (("rename", 2), ("replace", 2), ("unlink", 1), ("remove", 1)):
    watch(word, paths)
real_fsync = os.fsync


def fsync(fd):
    real_fsync(fd)
    if os.readlink("/proc/self/fd/%d" % (fd if isinstance(fd, int) else fd.fileno())) == records:
        note(["fsync-folder"])


os.fsync = fsync
sys.argv = [program, *sys.argv[4:]]
runpy.run_path(program, run_name="__main__")
"""


def files_in(folder):
    """Each file under a folder: which file it is, and every byte of it."""
    out = {}
    for at, _, names in os.walk(folder):
        for name in names:
            path = os.path.join(at, name)
            with open(path, "rb") as fh:
                out[os.path.relpath(path, folder)] = (os.lstat(path).st_ino, fh.read())
    return out


class RenameCase(NameCase):
    def begin(self, at="d", mount=True, ro=False, **more):
        """A new host with one disk, VOL_D, set up at `at` with work on it that no commit holds."""
        self.rig = r = Rig(self)
        r.set_up_state(letter=at, mount=mount, **more)

        def fill(f):
            r.write(os.path.join(f, "kept.txt"), "Kept\n")
            r.write(os.path.join(r.repo(os.path.join(f, "proj")), "new.txt"), "New\n")

        r.populate(fill, letter=at)
        if ro:
            r.run_tool("mount", "-o", "remount,ro", r.place(at))
        r.forget()
        return r

    def rename(self, to=REPO, volume=VOL_D, **more):
        return self.rig.run("rename", "--volume", volume, "--to", to, **more)

    def watched(self, to=REPO, cut="", volume=VOL_D):
        """A rename with the record's own calls logged; `cut` ends it before or after the commit."""
        r = self.rig
        wrapper, log = os.path.join(r.top, "watch.py"), os.path.join(r.top, "state", "record-moments")
        r.write(wrapper, WATCH)
        if os.path.exists(log):
            os.remove(log)
        started = time.monotonic()
        p = subprocess.Popen(
            ["/usr/bin/python3", "-I", wrapper, PROGRAM, cut, log, "rename", "--volume", volume, "--to", to],
            env=r.env(),
            cwd=os.path.join(r.top, "tmp"),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        self.addCleanup(r.stop, p)
        result = r.finish(p, started)
        moments = [json.loads(x) for x in read_text(log).splitlines()] if os.path.exists(log) else []
        return result, moments

    def records(self):
        """Every file of the records' folder and what it holds."""
        folder = os.path.dirname(self.rig.record_path())
        return {name: self.rig.record(name) for name in os.listdir(folder)}

    def assert_at(self, name, mode="rw", records=True):
        """The disk is mounted at `name`'s place, at no other, and that place has its one record."""
        r = self.rig
        self.assertEqual(r.mounted(name), (r.dev(), mode), "Mounts: %r" % r.mounts())
        self.assertEqual(len(r.mounts()), 2, "Mounted more or less than once: %r" % r.mounts())
        if records:
            self.assertEqual(self.records(), {name: VOL_D + "\n"})

    def assert_renamed(self, result, old="d", new=REPO, mode="rw"):
        """Done: set-up's one line for the new place, the disk there, and nothing at the old one."""
        self.assert_done(result, new)
        self.assert_at(new, mode)
        self.assertFalse(os.path.lexists(self.rig.place(old)), "Something is left at /data/" + old)
        self.assertEqual(self.rig.mkfs_calls(), [], "A rename formatted")
        self.assertEqual(self.rig.calls("resize2fs"), [], "A rename resized")
        self.assert_never_lazy_or_forced()


class RenameCommandLine(RenameCase):
    def test_anything_but_one_volume_and_one_new_name_is_a_usage_error_and_changes_nothing(self):
        # Plants: REN-TO-NOT-CHECKED.
        r = self.begin()
        before = r.tree()
        volume, to = ["--volume", VOL_D], ["--to", REPO]
        for args in (
            [],
            volume,
            to,
            [*volume, "--to"],
            ["--volume", *to],
            [*volume, *to, "extra"],
            [*volume, *volume, *to],
            [*volume, *to, *to],
            [*volume, *to, "--to", SCRATCH],
            [*volume, "--name", REPO],
            [*volume, "--letter", "D", *to],
            [*volume, "--name", REPO, *to],
            [*volume, *to, "--gib", "1"],
            [*volume, *to, "--discard-work"],
            [*volume, "--to=" + REPO],
            ["--volume", "nvme1n1", *to],
            ["--volume", "vol-../../x", *to],
        ):
            self.assert_usage("rename", *args)
        for name in NOT_NAMES:
            self.assert_usage("rename", *volume, "--to", name)
        for args in (
            ["set-up", *volume, "--name", REPO, "--gib", "1", *to],
            ["release", *volume, "--name", REPO, *to],
            ["check", "--name", REPO, *to],
            ["boot", *to],
        ):
            self.assert_usage(*args)
        line = r.run("rename").err
        self.assertIn(" rename --volume ", line)
        self.assertIn("--to", line)
        self.assertEqual(r.calls(), [], "A usage error started a program")
        self.assertEqual(r.tree(), before)


class Rename(RenameCase):
    def test_a_letter_becomes_a_name_in_the_contracts_order_and_every_file_is_the_same_file(self):
        # Plants: REN-OLD-LEFT, REN-SYMLINK, REN-NEW-RECORD-FIRST, REN-OLD-RECORD-FIRST, REN-LAZY, REN-NO-LOCK.
        r = self.begin()
        was, image = files_in(r.place("d")), digest(r.dev())
        self.assert_renamed(self.rename())
        self.assertEqual(files_in(r.place(REPO)), was)
        self.assertEqual(digest(r.dev()), image, "The disk itself was written")
        calls = [c for c in r.calls() if c["tool"] != "blkid"]
        self.assertEqual([c["tool"] for c in calls], ["umount", "chattr", "chattr", "mount"])
        self.assertEqual([c["args"][0] for c in calls[1:3]], ["-i", "+i"])
        self.assertEqual(
            [calls[0]["args"][-1], calls[1]["args"][-1], calls[2]["args"][-1], calls[3]["args"][-1]],
            [r.place("d"), r.place("d"), r.place(REPO), r.place(REPO)],
        )
        for call in calls:
            self.assertTrue(call["lock"], "%s ran without the disks' lock" % call["tool"])
            self.assertEqual(
                call["records"],
                {"d": VOL_D + "\n"},
                "The record MUST NOT change before the commit: at %s" % call["tool"],
            )
        mount = calls[3]
        self.assertEqual(
            mount["places"].get("d", {"exists": False}),
            {"exists": False},
            "The old place was there still when the new one was mounted",
        )
        self.assertEqual(mount["places"][REPO], {"exists": True, "dir": True, "immutable": True, "entries": 0})

    def test_the_commit_is_one_rename_of_the_record_and_the_folder_is_synced(self):
        # Plants: REN-COMMIT-TWO-STEPS, REN-NO-FSYNC.
        for old, new in (("d", REPO), (REPO, SCRATCH)):
            with self.subTest(old=old):
                self.begin(old)
                result, moments = self.watched(new)
                self.assert_renamed(result, old, new)
                self.assertEqual([what for what, _ in moments if what != ["fsync-folder"]], [["rename", old, new]])
                self.assertIn(
                    ["fsync-folder"], [what for what, _ in moments[1:]], "The folder was not synced after the commit"
                )
                for what, held in moments:
                    self.assertEqual(
                        [x for x in held.values() if x == VOL_D + "\n"],
                        [VOL_D + "\n"],
                        "Two records of it, or none, after %r: %r" % (what, held),
                    )

    def test_a_name_becomes_another_name(self):
        r = self.begin(REPO)
        was = files_in(r.place(REPO))
        self.assert_renamed(self.rename(SCRATCH), REPO, SCRATCH)
        self.assertEqual(files_in(r.place(SCRATCH)), was)
        self.assertEqual(os.listdir(os.path.join(r.root, "data")), [SCRATCH])

    def test_the_other_disks_are_left_as_they_are(self):
        r = self.begin()
        r.set_up_state(VOL_E, name="nvme2n1", letter="e")
        r.set_record(VOL_GONE, THIRD)
        self.assert_done(self.rename(), REPO)
        self.assertEqual(r.mounted("e"), (r.dev("nvme2n1"), "rw"))
        self.assertEqual(self.records(), {REPO: VOL_D + "\n", "e": VOL_E + "\n", THIRD: VOL_GONE + "\n"})

    def test_a_finished_rename_run_again_changes_nothing(self):
        # Plants: REN-AGAIN-UNMOUNTS.
        for ro in (False, True):
            with self.subTest(ro=ro):
                r = self.begin(ro=ro)
                mode = "ro" if ro else "rw"
                self.assert_renamed(self.rename(), mode=mode)
                r.forget()
                before = r.tree("run")
                self.assert_done(self.rename(), REPO)
                self.assertEqual([c["tool"] for c in r.calls() if c["tool"] != "blkid"], [])
                self.assertEqual(r.tree("run"), before)
                self.assert_at(REPO, mode)

    def test_a_read_only_disk_stays_read_only(self):
        # Plants: REN-READ-ONLY-LOST.
        r = self.begin(ro=True)
        self.assert_renamed(self.rename(), mode="ro")
        self.assertEqual(r.superblock(), "ro")
        self.assertEqual(r.remounts("rw"), [])

    def test_an_unmounted_disk_is_judged_checked_and_mounted_at_its_new_place(self):
        # Plants: REN-NO-CHECK.
        r = self.begin(mount=False)
        self.assert_renamed(self.rename())
        order = [c["tool"] for c in r.calls() if c["tool"] in ("e2fsck", "mount", "umount")]
        self.assertEqual(order, ["e2fsck", "mount"])
        self.assertIn("-p", r.calls("e2fsck")[0]["args"])
        self.assertEqual(files_in(r.place(REPO))["kept.txt"][1], b"Kept\n")

    def test_it_waits_for_a_disk_that_is_not_there_yet(self):
        # Plants: REN-NO-WAIT.
        self.rig = r = Rig(self)
        started = time.monotonic()
        p = r.start("rename", "--volume", VOL_D, "--to", REPO, wait="30")
        time.sleep(2)
        self.assertIsNone(p.poll(), "It did not wait for the disk")
        r.disk(holds="ext4")
        self.assert_done(r.finish(p, started), REPO)
        self.assert_at(REPO)

    def test_a_volume_with_no_record_gets_one(self):
        # Plants: REN-NO-RECORD-WRITTEN.
        self.rig = r = Rig(self)
        r.disk(holds="ext4")
        self.assert_done(self.rename(), REPO)
        self.assert_at(REPO)
        # Mounted at the new place already, with no record: it gets one and stays where it is.
        self.rig = r = Rig(self)
        r.set_up_state(letter=REPO)
        os.remove(r.record_path(REPO))
        self.assert_done(self.rename(), REPO)
        self.assertEqual([c["tool"] for c in r.calls("umount") + r.calls("mount")], [])
        self.assert_at(REPO)

    def test_two_records_of_it_of_which_one_is_the_new_names_end_as_one(self):
        r = self.begin()
        r.set_record(VOL_D, REPO)
        self.assert_renamed(self.rename())

    def test_a_record_of_the_new_name_for_a_volume_that_is_gone_is_replaced(self):
        # Plants: REN-STALE-REFUSED.
        for mount in (True, False):
            for place in (False, True):
                with self.subTest(mount=mount, place=place):
                    r = self.begin(mount=mount)
                    r.set_record(VOL_GONE, REPO)
                    if place:
                        r.make_place(REPO)
                        r.forget()
                    self.assert_renamed(self.rename())

    def test_an_old_place_that_holds_files_of_the_boot_disk_is_left_with_one_line(self):
        # Plants: REN-OLD-FILES-FAIL.
        for mount in (True, False):
            with self.subTest(mount=mount):
                r = self.begin(mount=mount)
                # Under a mount, the folder of the boot disk is the one the stand-in set aside.
                under = os.path.join(r.top, "aside", "nvme1n1") if mount else r.place("d")
                r.write(os.path.join(under, "left.txt"), "Work of the boot disk\n")
                result = self.rename()
                self.assertEqual(
                    (result.code, len(result.outs()), len(result.errs())), (0, 1, 1), (result.out + result.err)[:800]
                )
                self.assertIn("/data/d", result.errs()[0])
                self.assert_at(REPO)
                self.assertEqual(files_in(r.place("d"))["left.txt"][1], b"Work of the boot disk\n")

    def test_it_waits_for_the_disks_lock_before_it_changes_anything(self):
        # Plants: REN-NO-LOCK.
        r = self.begin()
        os.makedirs(os.path.join(r.root, "run", "agentspace"), exist_ok=True)
        fd = os.open(os.path.join(r.root, "run", "agentspace", "disks.lock"), os.O_RDWR | os.O_CREAT, 0o644)
        self.addCleanup(os.close, fd)
        fcntl.flock(fd, fcntl.LOCK_EX)
        before = r.tree("run")
        started = time.monotonic()
        p = r.start("rename", "--volume", VOL_D, "--to", REPO)
        time.sleep(3)
        self.assertIsNone(p.poll(), "It did not wait for the lock")
        self.assertEqual([c["tool"] for c in r.calls() if c["tool"] != "blkid"], [])
        self.assertEqual(r.tree("run"), before)
        fcntl.flock(fd, fcntl.LOCK_UN)
        self.assert_renamed(r.finish(p, started))


class RenameRefused(RenameCase):
    """C1: refused with nothing changed, so no unmount is tried, no folder made and no record written."""

    def turned_down(self, *parts, to=REPO, volume=VOL_D):
        self.refused(lambda: self.rename(to, volume), *parts)

    def test_a_volume_that_is_no_disk_of_the_host(self):
        r = self.begin()
        r.set_record(VOL_GONE, SCRATCH)
        self.turned_down(VOL_GONE, volume=VOL_GONE)

    def test_a_disk_with_a_partition_or_a_holder(self):
        for entry in ("nvme1n1p1", "holders/dm-0"):
            with self.subTest(entry=entry):
                r = self.begin()
                os.makedirs(os.path.join(r.root, "sys", "block", "nvme1n1", *entry.split("/")))
                self.turned_down(VOL_D)

    def mount_line(self, number, point, device):
        with open(self.rig.mountinfo, "a") as fh:
            fh.write("77 22 %s / %s rw,relatime shared:70 - ext4 %s rw\n" % (number, point, device))

    def test_a_disk_mounted_anywhere_but_at_the_new_place_or_a_records(self):
        # Plants: REN-MOUNTED-ANYWHERE.
        r = self.begin()
        self.mount_line("259:1", r.root + "/mnt/elsewhere", r.dev())
        self.turned_down(VOL_D, "/mnt/elsewhere")
        # At its old place with no record that names it.
        r = self.begin()
        os.remove(r.record_path("d"))
        self.turned_down(VOL_D, "/data/d")
        # At two places, each of which alone would do.
        r = self.begin()
        self.mount_line("259:1", r.place(REPO), r.dev())
        self.turned_down(VOL_D)

    def test_a_disk_mounted_twice_at_one_place(self):
        # Plants: REN-TWICE.
        for at in ("d", REPO):
            with self.subTest(at=at):
                r = self.begin()
                if at != "d":
                    # As a run cut off before its commit leaves it, and then mounted there once more.
                    self.watched(REPO, cut="before")
                self.mount_line("259:1", r.place(at), r.dev())
                self.turned_down(VOL_D, "/data/" + at.lower())

    def test_a_new_place_that_something_else_is_mounted_at(self):
        r = self.begin()
        self.mount_line("0:77", r.place(REPO), "tmpfs")
        self.turned_down("/data/" + REPO)
        r = self.begin()
        r.set_up_state(VOL_E, name="nvme2n1", letter=REPO)
        os.remove(r.record_path(REPO))
        self.turned_down("/data/" + REPO)

    def test_a_new_place_that_holds_files_or_is_a_link_or_no_folder(self):
        # Plants: REN-PLACE-LATE.
        for mount in (True, False):
            r = self.begin(mount=mount)
            r.write(os.path.join(r.place(REPO), "left.txt"), "Work of the boot disk\n")
            self.turned_down("/data/%s holds files" % REPO)
            shutil.rmtree(r.place(REPO))
            os.symlink(os.path.join(r.top, "outside"), r.place(REPO))
            self.turned_down("/data/%s is not a folder of its own" % REPO)
            os.remove(r.place(REPO))
            r.write(r.place(REPO), "Not a folder\n")
            self.turned_down("/data/%s is not a folder of its own" % REPO)

    def test_a_new_name_that_is_the_place_of_another_disk_of_the_host(self):
        # Plants: REN-TAKEN-REPLACED, REN-STALE-REFUSED.
        for mount in (True, False):
            for other in (True, False):
                with self.subTest(mount=mount, other=other):
                    r = self.begin(mount=mount)
                    r.set_up_state(VOL_E, name="nvme2n1", letter=REPO, mount=other)
                    r.forget()
                    os.makedirs(os.path.join(r.root, "run"), exist_ok=True)  # The lock's folder MAY be made.
                    before = r.tree("run")
                    result = self.rename()
                    self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
                    self.assertEqual(
                        result.errs(),
                        [
                            "/data/%s is the place of volume %s, which is a disk of this host, so %s was not renamed "
                            "and nothing was changed." % (REPO, VOL_E, VOL_D)
                        ],
                    )
                    self.assertEqual([c["tool"] for c in r.calls() if c["tool"] != "blkid"], [])
                    if other:
                        self.assertEqual(r.tree("run"), before)
                    self.assertEqual(self.records(), {"d": VOL_D + "\n", REPO: VOL_E + "\n"})

    def test_a_volume_that_two_records_beside_the_new_names_name(self):
        # Plants: REN-TWO-RECORDS.
        for mount in (True, False):
            with self.subTest(mount=mount):
                r = self.begin(mount=mount)
                r.set_record(VOL_D, SCRATCH)
                self.turned_down(VOL_D)

    def test_an_unmounted_disk_that_reads_as_new_is_not_formatted_and_not_renamed(self):
        # Plants: REN-FORMATS.
        self.rig = r = Rig(self)
        dev = r.disk()
        r.make_place("d")
        r.set_record(VOL_D, "d")
        self.turned_down(
            "Volume %s was not renamed: it has no file system yet, so no place of its own to move. "
            "agentspace-operator disk -Add with the size it has sets it up first." % VOL_D
        )
        self.assertEqual(r.mkfs_calls(), [])
        self.assertEqual(digest(dev), digest(r.dev()))

    def test_an_unmounted_disk_that_holds_no_ext4_is_not_renamed(self):
        for holds in ("zero", "ext2"):
            with self.subTest(holds=holds):
                self.rig = r = Rig(self)
                dev = r.disk(holds="zero")
                if holds == "ext2":
                    r.mkfs(dev, "/usr/sbin/mkfs.ext2")
                r.make_place("d")
                r.set_record(VOL_D, "d")
                self.turned_down("Volume %s was not renamed: " % VOL_D)

    def test_an_unmounted_disk_that_fails_its_check_is_left_where_it_was(self):
        # Plants: REN-NO-CHECK.
        r = self.begin(mount=False)
        r.rule("e2fsck", code=4, **FSCK_ERRORS)
        self.assert_one_error(self.rename(), VOL_D, "errors")
        self.assertEqual(r.calls("mount"), [])
        self.assertEqual(self.records(), {"d": VOL_D + "\n"})
        self.assert_place_shut("d")
        self.assertFalse(os.path.lexists(r.place(REPO)))


class RenameInUse(RenameCase):
    """C2: a disk in use is left mounted, writable, at its old place, with its record."""

    busy_holder = Release.busy_holder
    real_number = Release.real_number

    def assert_untouched(self, mode="rw"):
        r = self.rig
        self.assert_at("d", mode)
        self.assertEqual(r.superblock(), mode)
        self.assertFalse(os.path.lexists(r.place(REPO)), "The new place was made")
        self.assert_never_lazy_or_forced()

    def test_the_programs_that_hold_it_are_named_and_none_is_signalled(self):
        # Plants: REN-LAZY, REN-NO-HOLDERS.
        r = self.begin(number=self.real_number())
        holders = [
            self.busy_holder("sleep", "60"),
            self.busy_holder("sh", "-c", 'exec 3< "$0"; exec sleep 60', os.path.join(r.place("d"), "kept.txt")),
        ]
        r.rule("umount", without=["-l", "--lazy"], code=32, stderr="umount: target is busy.\n")
        result = self.rename()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
        self.assertEqual(
            result.errs(),
            [
                "Disk D: is in use, so it was not renamed (umount exited 32: umount: target is busy). These programs "
                "hold it: %s." % ", ".join("sleep (%d)" % pid for pid in sorted(p.pid for p in holders))
            ],
        )
        for p in holders:
            self.assertIsNone(p.poll(), "A program that holds the disk was ended")
        self.assertEqual([c["tool"] for c in r.calls() if c["tool"] != "blkid"], ["umount"])
        self.assert_untouched()

    def test_with_no_holder_found_it_says_so_and_a_read_only_disk_stays_so(self):
        for ro in (False, True):
            with self.subTest(ro=ro):
                r = self.begin(ro=ro)
                r.rule("umount", code=32, stderr="umount: target is busy.\n")
                self.assert_one_error(
                    self.rename(),
                    "Disk D: is in use, so it was not renamed (umount exited 32: "
                    "umount: target is busy). No program that holds it was found.",
                )
                self.assertEqual([c["tool"] for c in r.calls() if c["tool"] != "blkid"], ["umount"])
                self.assert_untouched("ro" if ro else "rw")

    def test_a_disk_with_a_name_is_called_by_it(self):
        r = self.begin(REPO)
        r.rule("umount", code=32, stderr="umount: target is busy.\n")
        self.assert_one_error(self.rename(SCRATCH), "Disk %s is in use, so it was not renamed (" % REPO)
        self.assert_at(REPO)

    def test_what_is_mounted_below_its_place_is_said(self):
        # Plants: REN-NO-MOUNTED-IN.
        r = self.begin()
        with open(r.mountinfo, "a") as fh:
            fh.write("78 22 0:78 / %s/x rw,relatime shared:71 - tmpfs tmpfs rw\n" % r.place("d"))
        r.rule("umount", code=32, stderr="umount: target is busy.\n")
        self.assert_one_error(self.rename(), "Disk D: is in use, so it was not renamed (", " Mounted in it: /data/d/x.")
        self.assertEqual(r.mounted("d"), (r.dev(), "rw"))

    def test_a_disk_that_another_view_still_holds_is_mounted_back_and_refused(self):
        # Plants: REN-OTHER-VIEW, REN-NO-PUT-BACK.
        r = self.begin()
        boot = read_text(r.mountinfo).splitlines(keepends=True)[0]
        view = "79 22 259:1 / %s/elsewhere/view rw,relatime shared:72 - ext4 %s rw" % (r.top, r.dev())
        r.rule("umount", times=1, do=[["mountinfo", view]])
        # The other view ends as the disk is mounted back.
        r.rule("mount", times=1, do=[["write", r.mountinfo, boot]])
        result = self.rename()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:600])
        self.assertIn("Disk D:", result.err)
        self.assertEqual([c["args"][-1] for c in r.calls("mount")], [r.place("d")])
        self.assert_at("d")
        self.assertFalse(os.path.lexists(r.place(REPO)))


class RenamePutBack(RenameCase):
    """C5: a failure before the commit puts the disk back where it was."""

    FAILS = (("chattr", {"match": ["-i"]}), ("chattr", {"match": ["+i"]}), ("mount", {}))

    def assert_put_back(self, result, mode="rw", old="d"):
        r = self.rig
        self.assertEqual((result.code, result.out), (1, ""), result.err[:800])
        self.assert_at(old, mode)
        self.assertFalse(os.path.lexists(r.place(REPO)), "The new place was left")
        self.assert_never_lazy_or_forced()

    def test_a_failure_of_each_tool_before_the_commit_puts_the_disk_back(self):
        # Plants: REN-NO-PUT-BACK.
        for tool, more in self.FAILS:
            for ro in (False, True):
                with self.subTest(tool=tool, more=more, ro=ro):
                    r = self.begin(ro=ro)
                    r.rule(tool, times=1, code=5, stderr="%s: the stand-in fails\n" % tool, **more)
                    result = self.rename()
                    self.assert_put_back(result, "ro" if ro else "rw")
                    self.assertIn("the stand-in fails", result.err)
                    r.no_rules()
                    r.forget()
                    # The same command then does it.
                    self.assert_renamed(self.rename(), mode="ro" if ro else "rw")

    def test_a_mount_that_is_not_read_back_puts_the_disk_back(self):
        r = self.begin()
        r.rule("mount", times=1, skip=True)
        self.assert_put_back(self.rename())

    def test_a_commit_that_fails_puts_the_disk_back(self):
        # Plants: REN-COMMIT-NOT-PUT-BACK.
        r = self.begin()
        records = os.path.dirname(r.record_path())
        os.chmod(records, 0o555)
        try:
            result = self.rename()
        finally:
            os.chmod(records, 0o755)
        self.assert_put_back(result)

    def test_a_put_back_that_fails_too_says_both_reasons_and_what_mounts_it_again(self):
        # Plants: REN-ONE-REASON.
        for then in ("command", "boot"):
            with self.subTest(then=then):
                r = self.begin()
                r.rule("mount", times=1, code=32, stderr="mount: the first failure.\n")
                r.rule("mount", times=1, code=32, stderr="mount: the second failure.\n")
                result = self.rename()
                self.assertEqual((result.code, result.out), (1, ""), result.err[:800])
                self.assertIn("the first failure", result.err)
                self.assertIn("the second failure", result.err)
                self.assertRegex(result.err, r"(?i)\brestart\b")
                self.assertRegex(result.err, r"(?i)\b(same command|again)\b")
                self.assertEqual(self.records(), {"d": VOL_D + "\n"})
                self.assertEqual(r.mounts()[1:], [])
                r.no_rules()
                r.forget()
                if then == "command":
                    self.assert_renamed(self.rename())
                else:
                    self.assertEqual(r.boot().code, 0)
                    self.assert_at("d")

    def test_a_disk_whose_old_folder_holds_files_is_mounted_back_over_them(self):
        # Plants: REN-NOT-BACK-OVER-FILES.
        r = self.begin()
        was = files_in(r.place("d"))
        under = os.path.join(r.top, "aside", "nvme1n1")  # The boot disk's folder, under the mount.
        r.write(os.path.join(under, "left.txt"), "Work of the boot disk\n")
        r.rule("mount", times=1, code=32, stderr="mount: the stand-in fails.\n")
        result = self.rename()
        self.assert_put_back(result)
        self.assertIn("the stand-in fails", result.err)
        self.assertEqual(files_in(r.place("d")), was)
        self.assertEqual(files_in(under)["left.txt"][1], b"Work of the boot disk\n")

    def test_the_new_place_is_cleared_though_a_gone_volumes_record_names_it(self):
        # Plants: REN-GONE-RECORD-KEEPS-PLACE.
        r = self.begin()
        r.set_record(VOL_GONE, REPO)
        r.rule("mount", times=1, code=32, stderr="mount: the stand-in fails.\n")
        result = self.rename()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:800])
        self.assertEqual(r.mounted("d"), (r.dev(), "rw"))
        self.assertFalse(os.path.lexists(r.place(REPO)), "The new place was left")
        self.assertEqual((r.record("d"), r.record(REPO)), (VOL_D + "\n", VOL_GONE + "\n"))

    def test_an_unmounted_disk_that_cannot_be_mounted_at_its_new_place_keeps_its_old_one(self):
        r = self.begin(mount=False)
        r.rule("mount", times=1, code=32, stderr="mount: the stand-in fails.\n")
        result = self.rename()
        self.assertEqual((result.code, result.out), (1, ""), result.err[:800])
        self.assertEqual(self.records(), {"d": VOL_D + "\n"})
        self.assertFalse(os.path.lexists(r.place(REPO)), "The new place was left")
        if r.mounted("d") is None:
            self.assert_place_shut("d")


class RenameCutOff(RenameCase):
    """C6: cut off before or after any tool call, or at the record's rename, a boot mounts the disk at
    exactly one of the two places, and the same command finishes it."""

    def restart(self):
        """A host that was restarted: nothing is mounted, and each folder is the boot disk's own."""
        r = self.rig
        r.no_rules()
        for _, point, _ in reversed(r.mounts()[1:]):
            r.run_tool("umount", point)
        r.forget()
        self.assertEqual(len(r.mounts()), 1)

    def boots_to_one_place(self, old, new):
        r = self.rig
        self.restart()
        result = r.boot()
        self.assertEqual((result.code, result.err), (0, ""), result.err[:800])
        at = [name for name in (old, new) if r.mounted(name)]
        self.assertEqual(len(at), 1, "Mounts after the boot: %r" % r.mounts())
        self.assert_at(at[0])
        return at[0]

    def finishes(self, old, new):
        r = self.rig
        r.no_rules()
        r.forget()
        self.assert_renamed(self.rename(new), old, new)
        self.assertEqual(files_in(r.place(new))["kept.txt"][1], b"Kept\n")

    def clean_calls(self, **state):
        """The tools a rename that is not cut off calls, in order, and how often each before it."""
        r = self.begin(**state)
        new = SCRATCH if state.get("at") == REPO else REPO
        self.assert_done(self.rename(new), new)
        out, seen = [], {}
        for call in r.calls():
            out.append((call["tool"], seen.get(call["tool"], 0)))
            seen[call["tool"]] = seen.get(call["tool"], 0) + 1
        return out

    def every_cut(self, at="d", mount=True):
        """Every place to cut a rename off: (what it is, a function that makes a run cut off there)."""
        new = SCRATCH if at == REPO else REPO
        calls = self.clean_calls(at=at, mount=mount)
        self.assertGreaterEqual(len([t for t, _ in calls if t in ("mount", "umount", "chattr")]), 3, calls)

        def at_call(tool, before, when):
            def cut():
                r = self.begin(at=at, mount=mount)
                if before:
                    r.rule(tool, times=before)
                r.rule(tool, times=1, kill=when)
                first = self.rename(new)
                self.assertEqual(first.code, -signal.SIGKILL, "The run was not cut off: %r" % first.err[:600])

            return cut

        def at_commit(when):
            def cut():
                self.begin(at=at, mount=mount)
                first, _ = self.watched(new, cut=when)
                self.assertEqual(first.code, -signal.SIGKILL, "The run was not cut off: %r" % first.err[:600])

            return cut

        cuts = [
            ("%s %d %s" % (tool, before, when), at_call(tool, before, when))
            for tool, before in calls
            for when in ("before", "after")
        ]
        return new, cuts + [("the commit " + when, at_commit(when)) for when in ("before", "after")]

    def cut_everywhere(self, at="d", mount=True):
        new, cuts = self.every_cut(at, mount)
        for what, cut in cuts:
            with self.subTest(cut=what, then="boot"):
                cut()
                self.boots_to_one_place(at, new)
            with self.subTest(cut=what, then="the same command"):
                cut()
                self.finishes(at, new)
            with self.subTest(cut=what, then="boot and the same command"):
                cut()
                self.boots_to_one_place(at, new)
                self.finishes(at, new)

    def test_a_letter_cut_off_anywhere(self):
        # Plants: REN-COMMIT-TWO-STEPS, REN-OLD-RECORD-FIRST, REN-NEW-RECORD-FIRST.
        self.cut_everywhere()

    def test_a_name_cut_off_anywhere(self):
        self.cut_everywhere(at=REPO)

    def test_an_unmounted_disk_cut_off_anywhere(self):
        self.cut_everywhere(mount=False)

    def test_a_put_back_cut_off_anywhere_boots_to_one_place(self):
        # Plants: REN-NEW-RECORD-FIRST, REN-OLD-RECORD-FIRST.
        # The mount at the new place fails, and the run is cut off at each call of the put-back.
        def fail_the_first_mount(tool=None, before=0, when=None):
            r = self.begin()
            r.rule(
                "mount",
                times=1,
                code=32,
                stderr="mount: the stand-in fails.\n",
                **({"kill": "before"} if tool == "mount" and before == 0 and when else {}),
            )
            if tool == "mount" and before:
                if before > 1:
                    r.rule(tool, times=before - 1)
                r.rule(tool, times=1, kill=when)
            elif tool and tool != "mount":
                if before:
                    r.rule(tool, times=before)
                r.rule(tool, times=1, kill=when)
            return r, self.rename()

        r, result = fail_the_first_mount()
        self.assertEqual(result.code, 1, result.err[:600])
        calls, seen, failed = [], {}, False
        for call in r.calls():
            nth = seen.get(call["tool"], 0)
            seen[call["tool"]] = nth + 1
            if failed:
                calls.append((call["tool"], nth))
            failed = failed or call["tool"] == "mount"
        self.assertIn("mount", [tool for tool, _ in calls], "No mount put the disk back")
        for tool, before in calls:
            for when in ("before", "after"):
                with self.subTest(cut="%s %d %s" % (tool, before, when)):
                    _, result = fail_the_first_mount(tool, before, when)
                    self.assertEqual(result.code, -signal.SIGKILL, result.err[:600])
                    self.boots_to_one_place("d", REPO)
                    self.finishes("d", REPO)

    def test_a_second_rename_to_a_third_name_after_a_cut_off_first(self):
        # Plants: REN-OLD-FROM-MOUNT, REN-COMMIT-TWO-STEPS.
        # Cut off after the commit: the record says where the disk is, and the third name is taken from there.
        r = self.begin()
        first, _ = self.watched(REPO, cut="after")
        self.assertEqual(first.code, -signal.SIGKILL, first.err[:600])
        r.forget()
        self.assert_renamed(self.rename(THIRD), REPO, THIRD)
        self.assertFalse(os.path.lexists(r.place("d")))
        # Cut off before it, and then restarted: the disk is at its old place again.
        r = self.begin()
        self.watched(REPO, cut="before")
        self.assertEqual(self.boots_to_one_place("d", REPO), "d")
        r.forget()
        self.assert_renamed(self.rename(THIRD), "d", THIRD)
        # Cut off between the unmount and the mount, with no restart.
        r = self.begin()
        r.rule("umount", times=1, kill="after")
        self.assertEqual(self.rename().code, -signal.SIGKILL)
        r.no_rules()
        r.forget()
        self.assert_renamed(self.rename(THIRD), "d", THIRD)

    def test_a_third_name_is_refused_while_the_disk_is_still_at_the_second_with_no_record_of_it(self):
        # C1: mounted at a place that is neither the one asked for nor a record's. The first command ends it.
        r = self.begin()
        self.watched(REPO, cut="before")
        self.assertEqual((r.mounted(REPO), r.record("d")), ((r.dev(), "rw"), VOL_D + "\n"))
        self.refused(lambda: self.rename(THIRD), "/data/" + REPO)
        self.finishes("d", REPO)


# ---------------------------------------------------------------------------------------------
# Fast scratch (D257 F7 to F10 and R3, D258 P4)
# ---------------------------------------------------------------------------------------------

FAST_SCRATCH = "fast-scratch"
INSTANCE_MODEL = "Amazon EC2 NVMe Instance Storage"
INSTANCE_SERIAL = "AWS0123456789abcDEF0"
EBS_MODEL = "Amazon Elastic Block Store"


class ScratchCase(DiskCase):
    def setUp(self):
        super().setUp()
        # install.sh creates the state folder with mode 0755, regardless of the caller's umask.
        os.makedirs(os.path.dirname(self.mark), mode=0o755)

    def opt_in(self):
        self.rig.write(self.mark, "")
        os.chmod(self.mark, 0o644)

    @property
    def mark(self):
        return os.path.join(self.rig.root, "var", "lib", "agentspace", FAST_SCRATCH)

    def disk(self, name="nvme1n1", *, model=INSTANCE_MODEL, serial=INSTANCE_SERIAL, **more):
        device = self.rig.disk(name=name, serial=serial, **more)
        patch(device, 0, bytes(16384))
        patch(device, SIZE - 16384, bytes(16384))
        self.rig.sys_write(name, "device/model", model + "\n")
        return device

    def scratch(self, *args):
        return self.rig.run("scratch", *args)

    def make_labelled_ext4(self, device, label=FAST_SCRATCH, tool="/usr/sbin/mkfs.ext4"):
        subprocess.run(
            [tool, "-q", "-F", "-L", label, device],
            stdin=subprocess.DEVNULL,
            check=True,
            capture_output=True,
            timeout=30,
        )

    def assert_scratch_ready(self, result, device):
        self.assertEqual(result.code, 0)
        self.assertEqual(result.err, "")
        self.assertEqual(len(result.outs()), 1)
        self.assertIn("/data/fast-scratch", result.out)
        self.assertEqual(self.rig.mounted(FAST_SCRATCH), (device, "rw"))
        self.assertTrue(os.path.isfile(self.mark))

    def assert_refusal(self, devices, reason):
        r = self.rig
        before = [digest(device) for device in devices]
        tree = r.tree("run")
        tree.pop(".")
        result = self.scratch()
        self.assert_one_error(result)
        self.assertRegex(result.err.casefold(), reason)
        self.assertNotIn(r.top, result.err, "The error exposed a test path")
        self.assertNotIn(INSTANCE_SERIAL, result.err, "The error exposed an instance serial")
        self.assertFalse(os.path.lexists(self.mark))
        after = r.tree("run")
        after.pop(".")
        self.assertTrue(after == tree, "The refusal changed the host")
        self.assertEqual([digest(device) for device in devices], before)
        for tool in ("mkfs.ext4", "mount", "umount", "e2fsck", "resize2fs", "chattr"):
            self.assertEqual(len(r.calls(tool)), 0, "The refusal called " + tool)


class ScratchIdentity(ScratchCase):
    def test_usage_rejects_an_extra_word_without_changing_anything(self):
        r = self.rig
        device = self.disk()
        before = digest(device)
        result = self.scratch("--force")
        self.assertEqual(result.code, 2)
        self.assertEqual(result.out, "")
        self.assertEqual(len(result.errs()), 1)
        self.assertIn("usage", result.err.casefold())
        self.assertEqual(digest(device), before)
        self.assertFalse(os.path.lexists(self.mark))
        self.assertEqual(r.calls(), [])

    def test_an_ebs_disk_with_zero_ends_is_never_scratch(self):
        device = self.disk(model=EBS_MODEL, serial=VOL_D.replace("-", ""))
        self.assert_refusal([device], r"no|not (present|found|available)")

    def test_both_model_and_full_serial_are_required(self):
        cases = (
            ("EBS model with an instance serial", EBS_MODEL, INSTANCE_SERIAL),
            ("Similar model with an instance serial", INSTANCE_MODEL + " Extra", INSTANCE_SERIAL),
            ("Instance model with an EBS serial", INSTANCE_MODEL, VOL_D.replace("-", "")),
            ("Instance serial too short", INSTANCE_MODEL, INSTANCE_SERIAL[:-1]),
            ("Instance serial too long", INSTANCE_MODEL, INSTANCE_SERIAL + "0"),
            ("Instance serial with a non-hex digit", INSTANCE_MODEL, INSTANCE_SERIAL[:-1] + "g"),
            ("Instance serial with the wrong prefix", INSTANCE_MODEL, "Other" + INSTANCE_SERIAL[3:]),
        )
        for description, model, serial in cases:
            with self.subTest(case=description):
                self.rig = Rig(self)
                ordinary = self.disk(name="nvme7n1")
                disputed = self.disk(name="nvme3n1", model=model, serial=serial)
                self.assert_refusal([ordinary, disputed], r"identity|model|serial|disagree|ambiguous|mismatch")

    def test_two_genuine_instance_disks_are_ambiguous(self):
        first = self.disk(name="nvme2n1")
        second = self.disk(name="nvme8n1", serial="AWS11111111111111111")
        self.assert_refusal([first, second], r"multiple|more than one|two|ambiguous")

    def test_two_devices_with_the_same_instance_serial_are_ambiguous(self):
        self.assert_refusal([self.disk(), self.disk(name="nvme5n1")], r"multiple|more than one|two|ambiguous")

    def test_it_uses_the_instance_disk_beside_an_ebs_disk_of_the_same_size(self):
        r = self.rig
        ebs = self.disk(model=EBS_MODEL, serial=VOL_D.replace("-", ""))
        device = self.disk(name="nvme7n1")
        before = digest(ebs)
        self.assert_scratch_ready(self.scratch(), device)
        self.assertEqual([call["args"][-1] for call in r.mkfs_calls()], [device])
        self.assertEqual(digest(ebs), before)


class ScratchContents(ScratchCase):
    def test_nonzero_at_either_end_is_refused(self):
        for offset in (16383, SIZE - 16384):
            with self.subTest(offset=offset):
                self.rig = Rig(self)
                device = self.disk()
                patch(device, offset, b"\x01")
                self.assert_refusal([device], r"blank|zero|unrecognized|unrecognised|unknown")

    def test_it_checks_exactly_sixteen_kib_at_each_end(self):
        device = self.disk()
        patch(device, 16384, b"\x01")
        patch(device, SIZE - 16385, b"\x02")
        self.assert_scratch_ready(self.scratch(), device)

    def test_written_blocks_inside_either_noise_span_are_refused(self):
        for offset in (16384, HEAD - 4096, SIZE - TAIL, SIZE - 16384 - 4096):
            with self.subTest(offset=offset):
                self.rig = Rig(self)
                device = self.disk()
                patch(device, offset, b"X" * 4096)
                self.assert_refusal([device], "not noise")

    def test_a_wiped_instance_disk_is_refused(self):
        device = self.disk()
        patch(device, 0, bytes(HEAD))
        patch(device, SIZE - TAIL, bytes(TAIL))
        self.assert_refusal([device], "all zero")

    def test_a_short_read_does_not_make_a_disk_blank(self):
        device = self.disk()
        self.rig.sys_write("nvme1n1", "size", f"{(SIZE + 4096) // 512}\n")
        self.assert_refusal([device], r"read|size|short")

    def test_a_partition_or_a_holder_refuses_before_format(self):
        for path in ("nvme1n1p1", "holders/dm-0"):
            with self.subTest(entry=path):
                self.rig = Rig(self)
                device = self.disk()
                os.mkdir(os.path.join(self.rig.root, "sys", "block", "nvme1n1", path))
                self.assert_refusal([device], r"partition|holder|in use|busy")

    def test_a_probed_partition_table_refuses_even_before_the_kernel_has_partitions(self):
        device = self.disk()
        self.rig.rule("blkid", code=0, stdout="PTTYPE=gpt\n")
        self.assert_refusal([device], r"partition|signature")

    def test_only_ext4_with_our_label_is_reused(self):
        for tool, label in (("mkfs.ext4", "other-work"), ("mkfs.ext2", FAST_SCRATCH)):
            with self.subTest(filesystem=tool):
                self.rig = Rig(self)
                device = self.disk()
                self.make_labelled_ext4(device, label=label, tool="/usr/sbin/" + tool)
                self.assert_refusal([device], r"file.?system|ext4|label|signature")

    def test_a_failed_file_system_probe_is_not_evidence_of_blank_media(self):
        device = self.disk()
        self.rig.rule("blkid", code=8, stderr="Blkid returned an ambiguous result.\n")
        self.assert_refusal([device], r"blkid|probe|ambiguous|signature|read")

    def test_a_program_holding_the_raw_device_blocks_format_without_a_signal(self):
        device = self.disk()
        r = self.rig
        with open(device, "rb") as handle:
            holder = subprocess.Popen(
                ["/usr/bin/sleep", "30"],
                stdin=handle,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                cwd=r.top,
                env=r.env(),
            )
        self.addCleanup(r.stop, holder)
        os.symlink(f"/proc/{holder.pid}", os.path.join(r.root, "proc", str(holder.pid)))
        self.assert_refusal([device], r"open|holder|in use|busy")
        self.assertIsNone(holder.poll())

    def test_a_device_mounted_elsewhere_is_left_where_it_is(self):
        r = self.rig
        device = self.disk()
        self.make_labelled_ext4(device)
        r.make_place("other-work")
        r.run_tool("mount", "-t", "ext4", device, r.place("other-work"))
        r.forget()
        self.assert_refusal([device], r"mounted elsewhere|mounted at .*other-work")

    def test_a_different_instance_disk_at_the_same_path_before_format_is_refused(self):
        r = self.rig
        device = self.disk()
        before = digest(device)
        r.rule("chattr", do=[["sys", "nvme1n1", "device/serial", "AWS" + "a" * 17]])
        self.assert_one_error(self.scratch(), "changed")
        self.assertEqual(len(r.calls("chattr")), 1)
        self.assertEqual(r.mkfs_calls() + r.mounts_made(), [])
        self.assertEqual(digest(device), before)
        self.assertFalse(os.path.lexists(self.mark))


class ScratchSetup(ScratchCase):
    def test_a_brief_open_after_format_or_mount_only_retries_the_probe(self):
        for tool in ("mkfs.ext4", "mount"):
            with self.subTest(tool=tool):
                r = self.rig = Rig(self)
                device = self.disk()
                fd = os.path.join(r.root, "proc", "123", "fd", "0")
                r.rule(tool, **{"then" if tool == "mkfs.ext4" else "do": [["raw-open"]]})
                start = time.monotonic()
                child = r.start("scratch")
                while not os.path.islink(fd) and child.poll() is None and time.monotonic() - start < 30:
                    time.sleep(0.02)
                self.assertTrue(os.path.islink(fd))
                time.sleep(0.4)
                self.assertIsNone(child.poll())
                self.assertFalse(os.path.lexists(self.mark))
                os.unlink(fd)
                self.assert_scratch_ready(r.finish(child, start), device)
                self.assertEqual(len(r.mkfs_calls()), 1)
                self.assertEqual(len(r.mounts_made()), 1)

    def test_a_persistent_open_after_format_refuses_without_mounting_or_marking(self):
        r = self.rig
        self.disk()
        r.rule("mkfs.ext4", then=[["raw-open"]])
        self.assert_one_error(self.scratch(), "in use")
        self.assertEqual(len(r.mkfs_calls()), 1)
        self.assertEqual(r.mounts_made(), [])
        self.assertFalse(os.path.lexists(self.mark))

    def test_a_fresh_disk_gets_the_label_and_a_protected_backing_directory(self):
        r = self.rig
        device = self.disk()
        fstab = os.path.join(r.root, "etc", "fstab")
        r.write(fstab, "# Fixture fstab\n")
        self.assert_scratch_ready(self.scratch(), device)
        (format_call,) = r.mkfs_calls()
        place = format_call["places"][FAST_SCRATCH]
        self.assertEqual(place, {"exists": True, "dir": True, "immutable": True, "entries": 0})
        options = " ".join(format_call["args"])
        self.assertIn("root_owner=%d:%d" % (os.getuid(), os.getgid()), options)
        labelled = subprocess.run(
            ["/usr/sbin/blkid", "-p", "-s", "LABEL", "-o", "value", device],
            stdin=subprocess.DEVNULL,
            check=True,
            capture_output=True,
            timeout=30,
        )
        self.assertEqual(labelled.stdout, b"fast-scratch\n")
        (mount_call,) = r.mounts_made()
        self.assertFalse(format_call["scratch_mark"])
        self.assertFalse(mount_call["scratch_mark"])
        self.assertIsNone(r.record(FAST_SCRATCH))
        self.assertEqual(read_text(fstab), "# Fixture fstab\n")
        r.run_tool("umount", r.place(FAST_SCRATCH))
        self.assert_place_shut(FAST_SCRATCH)

    def test_existing_labelled_ext4_and_its_files_are_reused(self):
        r = self.rig
        device = self.disk()
        self.make_labelled_ext4(device)
        r.populate(lambda folder: r.write(os.path.join(folder, "keep.txt"), "Keep this.\n"), letter=FAST_SCRATCH)
        before = digest(device)
        self.assert_scratch_ready(self.scratch(), device)
        self.assertEqual(read_text(os.path.join(r.place(FAST_SCRATCH), "keep.txt")), "Keep this.\n")
        self.assertEqual(digest(device), before)
        self.assertEqual(r.mkfs_calls() + r.calls("resize2fs"), [])
        r.forget()
        self.assert_scratch_ready(self.scratch(), device)
        self.assertEqual(r.mkfs_calls() + r.calls("mount") + r.calls("umount"), [])
        self.assertEqual(digest(device), before)

    def test_a_nonempty_place_is_refused_before_its_contents_are_hidden(self):
        r = self.rig
        device = self.disk()
        existing = os.path.join(r.place(FAST_SCRATCH), "keep.txt")
        r.write(existing, "Keep this.\n")
        self.assert_refusal([device], r"empty|contains|holds")
        self.assertEqual(read_text(existing), "Keep this.\n")

    def test_a_link_at_the_place_is_refused(self):
        r = self.rig
        device = self.disk()
        place = r.place(FAST_SCRATCH)
        os.makedirs(os.path.dirname(place))
        outside = os.path.join(r.top, "outside")
        os.symlink(outside, place)
        self.assert_refusal([device], r"link|directory|folder")
        self.assertEqual(os.readlink(place), outside)
        self.assertEqual(os.listdir(outside), [])

    def test_an_ebs_mount_at_the_place_is_not_mistaken_for_scratch(self):
        r = self.rig
        device = self.disk()
        ebs = self.disk(name="nvme2n1", model=EBS_MODEL, serial=VOL_D.replace("-", ""))
        self.make_labelled_ext4(ebs)
        r.make_place(FAST_SCRATCH)
        r.run_tool("mount", "-t", "ext4", ebs, r.place(FAST_SCRATCH))
        r.forget()
        self.assert_refusal([device, ebs], r"mount|in use|busy|occupied")

    def assert_chattr_failure_is_safe(self):
        r = self.rig
        device = self.disk()
        r.rule("chattr", code=1, stderr="No immutable flag.\n")
        before = digest(device)
        self.assert_one_error(self.scratch(), "closed")
        self.assertEqual(len(r.calls("chattr")), 1)
        self.assertEqual(r.mkfs_calls() + r.mounts_made(), [])
        self.assertEqual(digest(device), before)
        self.assertFalse(os.path.lexists(self.mark))
        self.assertFalse(os.path.lexists(r.place(FAST_SCRATCH)))

    def test_a_failed_chattr_leaves_no_writable_place_or_mark(self):
        self.assert_chattr_failure_is_safe()

    def test_a_failed_chattr_also_removes_a_replacement_folder(self):
        r = self.rig
        os.makedirs(r.place(FAST_SCRATCH), mode=0o700)
        self.assert_chattr_failure_is_safe()

    def test_a_mount_without_a_mark_cannot_prove_the_underlying_folder_is_protected(self):
        r = self.rig
        device = self.disk()
        self.make_labelled_ext4(device)
        os.makedirs(r.place(FAST_SCRATCH))
        r.run_tool("mount", "-t", "ext4", device, r.place(FAST_SCRATCH))
        r.forget()
        self.assert_refusal([device], "mount")

    def test_a_failed_mount_leaves_the_empty_place_immutable_and_no_mark(self):
        r = self.rig
        self.disk()
        r.rule("mount", code=32, stderr="Mount refused in the fixture.\n")
        self.assert_one_error(self.scratch())
        self.assertFalse(os.path.lexists(self.mark))
        self.assert_place_shut(FAST_SCRATCH)

    def test_a_mount_that_did_not_happen_leaves_no_mark(self):
        r = self.rig
        self.disk()
        r.rule("mount", skip=True)
        self.assert_one_error(self.scratch())
        self.assertFalse(os.path.lexists(self.mark))
        self.assert_place_shut(FAST_SCRATCH)


class ScratchAndEbs(ScratchCase):
    def test_a_legacy_ebs_record_keeps_its_place_and_scratch_refuses_the_collision(self):
        r = self.rig
        r.set_up_state(letter=FAST_SCRATCH, mount=False)
        ebs = r.dev()
        scratch = self.disk(name="nvme8n1")
        self.assert_refusal([ebs, scratch], r"ebs|record|reserved|occupied|assigned")
        self.assertEqual(r.record(FAST_SCRATCH), VOL_D + "\n")
        result = r.check(FAST_SCRATCH)
        self.assertEqual((result.code, result.out, result.err), (0, "", ""))
        self.assert_done(r.set_up(letter=FAST_SCRATCH), FAST_SCRATCH)
        self.assertEqual(r.mounted(FAST_SCRATCH), (ebs, "rw"))

    def test_a_legacy_ebs_record_boots_even_when_the_scratch_mark_is_present(self):
        r = self.rig
        r.set_up_state(letter=FAST_SCRATCH, mount=False)
        scratch = self.disk(name="nvme7n1")
        before = digest(scratch)
        self.opt_in()
        result = r.boot()
        self.assertEqual(r.mounted(FAST_SCRATCH), (r.dev(), "rw"))
        self.assertEqual(r.record(FAST_SCRATCH), VOL_D + "\n")
        self.assertEqual(digest(scratch), before)
        self.assertEqual(r.mkfs_calls(), [])
        self.assertTrue(os.path.isfile(self.mark))
        self.assertEqual(len(result.outs()), 1)

    def test_a_legacy_ebs_record_can_be_renamed_away_from_the_reserved_place(self):
        r = self.rig
        r.set_up_state(letter=FAST_SCRATCH)
        scratch = self.disk(name="nvme7n1")
        before = digest(scratch)
        result = r.run("rename", "--volume", VOL_D, "--to", REPO)
        self.assertEqual(result.code, 0)
        self.assertEqual(r.mounted(REPO), (r.dev(), "rw"))
        self.assertEqual(r.record(REPO), VOL_D + "\n")
        self.assertIsNone(r.record(FAST_SCRATCH))
        self.assertEqual(digest(scratch), before)
        self.assertEqual(r.mkfs_calls(), [])

    def test_a_legacy_ebs_record_can_be_released(self):
        r = self.rig
        r.set_up_state(letter=FAST_SCRATCH)
        scratch = self.disk(name="nvme7n1")
        before = digest(scratch)
        result = r.release(letter=FAST_SCRATCH)
        self.assertEqual(result.code, 0)
        self.assertIsNone(r.record(FAST_SCRATCH))
        self.assertIsNone(r.mounted(FAST_SCRATCH))
        self.assertEqual(digest(scratch), before)
        self.assertEqual(r.mkfs_calls(), [])

    def test_a_retry_after_a_lost_discard_reply_leaves_the_new_scratch_disk_alone(self):
        r = self.rig
        r.set_up_state(letter=FAST_SCRATCH)
        device = self.disk(name="nvme7n1")
        self.assertEqual(r.release(letter=FAST_SCRATCH, discard=True).code, 0)
        self.assert_scratch_ready(self.scratch(), device)
        r.forget()
        self.assertEqual(r.release(letter=FAST_SCRATCH, discard=True).code, 0)
        self.assertEqual(r.mounted(FAST_SCRATCH), (device, "rw"))
        self.assertTrue(os.path.isfile(self.mark))
        self.assertEqual(r.calls(), [])

    def test_a_discard_retry_with_a_partition_is_refused(self):
        r = self.rig
        r.disk(holds="zero")
        os.mkdir(os.path.join(r.root, "sys", "block", "nvme1n1", "nvme1n1p1"))
        self.assert_one_error(r.release(letter=FAST_SCRATCH, discard=True), "partition")
        self.assertEqual(r.calls(), [])

    def test_ebs_commands_cannot_claim_or_change_the_scratch_mount(self):
        r = self.rig
        device = self.disk(name="nvme7n1")
        r.set_up_state(letter=REPO)
        self.assert_scratch_ready(self.scratch(), device)
        before = digest(device)
        mountinfo = read_text(r.mountinfo)
        r.forget()
        for args in (
            ("set-up", "--volume", VOL_D, "--name", FAST_SCRATCH, "--gib", "1"),
            ("release", "--volume", VOL_D, "--name", FAST_SCRATCH),
            ("check", "--name", FAST_SCRATCH),
            ("rename", "--volume", VOL_D, "--to", FAST_SCRATCH),
        ):
            with self.subTest(command=args[0]):
                result = r.run(*args)
                self.assertIn(result.code, (1, 2))
                self.assertIsNone(r.record(FAST_SCRATCH))
                self.assertEqual(r.record(REPO), VOL_D + "\n")
                self.assertTrue(os.path.isfile(self.mark))
                self.assertEqual(read_text(r.mountinfo), mountinfo)
                self.assertEqual(digest(device), before)
        self.assertEqual(r.mkfs_calls() + r.calls("mount") + r.calls("umount"), [])

    def test_releasing_an_ebs_disk_does_not_look_for_git_work_on_scratch(self):
        r = self.rig
        device = self.disk(name="nvme7n1")
        r.set_up_state(letter=REPO)
        self.assert_scratch_ready(self.scratch(), device)
        work = r.repo(os.path.join(r.place(FAST_SCRATCH), "proj"))
        dirty = os.path.join(work, "loose.txt")
        r.write(dirty, "Untracked work.\n")
        r.forget()
        result = r.release(letter=REPO)
        self.assertEqual(result.code, 0)
        self.assertIsNone(r.record(REPO))
        self.assertEqual(r.mounted(FAST_SCRATCH), (device, "rw"))
        self.assertEqual(read_text(dirty), "Untracked work.\n")
        self.assertTrue(os.path.isfile(self.mark))
        self.assertEqual(len(r.calls("umount")), 1)

    def test_broken_ebs_does_not_prevent_boot_from_mounting_scratch(self):
        r = self.rig
        scratch = self.disk(name="nvme7n1")
        self.opt_in()
        r.set_record(VOL_GONE)
        result = r.boot()
        self.assertEqual(r.mounted(FAST_SCRATCH), (scratch, "rw"))
        self.assertIsNone(r.mounted("d"))
        self.assertEqual(len(result.errs()), 1)


class ScratchBoot(ScratchCase):
    def test_a_group_writable_mark_does_not_authorize_a_format(self):
        r = self.rig
        self.disk()
        self.opt_in()
        os.chmod(self.mark, 0o664)
        self.assert_one_error(r.boot(), "mark")
        self.assertIsNone(r.mounted(FAST_SCRATCH))
        self.assertEqual(r.mkfs_calls(), [])

    def test_each_kind_mounts_while_the_other_lock_is_held(self):
        for lock, ready in (("disks.lock", FAST_SCRATCH), ("fast-scratch.lock", "d")):
            with self.subTest(lock=lock):
                r = self.rig = Rig(self)
                os.makedirs(os.path.dirname(self.mark), mode=0o755)
                self.opt_in()
                self.make_labelled_ext4(self.disk(name="nvme7n1"))
                r.set_up_state(letter="d", mount=False)
                locks = os.path.join(r.root, "run", "agentspace")
                os.makedirs(locks)
                with open(os.path.join(locks, lock), "w") as held:
                    fcntl.flock(held, fcntl.LOCK_EX)
                    start = time.monotonic()
                    child = r.start("boot")
                    while not r.mounted(ready) and time.monotonic() - start < 5:
                        time.sleep(0.02)
                    first = r.mounted(ready)
                result = r.finish(child, start)
                self.assertIsNotNone(first)
                self.assertEqual((result.code, result.err), (0, ""))
                self.assertEqual(len(result.outs()), 2)

    def test_boot_leaves_an_unmarked_instance_disk_raw(self):
        r = self.rig
        device = self.disk()
        before = digest(device)
        result = r.boot()
        self.assertEqual((result.code, result.out, result.err), (0, "", ""))
        self.assertFalse(os.path.lexists(r.place(FAST_SCRATCH)))
        self.assertFalse(os.path.lexists(self.mark))
        self.assertEqual(r.calls(), [])
        self.assertEqual(digest(device), before)

    def test_boot_with_a_mark_and_only_ebs_is_silent_and_keeps_the_mark(self):
        r = self.rig
        device = self.disk(model=EBS_MODEL, serial=VOL_D.replace("-", ""))
        self.opt_in()
        before = digest(device)
        result = r.boot()
        self.assertEqual((result.code, result.out, result.err), (0, "", ""))
        self.assertIsNone(r.mounted(FAST_SCRATCH))
        self.assertTrue(os.path.isfile(self.mark))
        self.assertEqual(r.mkfs_calls() + r.calls("mount"), [])
        self.assertEqual(digest(device), before)

    def test_boot_remounts_the_disk_from_an_earlier_success_and_keeps_its_files(self):
        r = self.rig
        device = self.disk()
        self.assert_scratch_ready(self.scratch(), device)
        keep = os.path.join(r.place(FAST_SCRATCH), "keep.txt")
        r.write(keep, "Keep this.\n")
        r.run_tool("umount", r.place(FAST_SCRATCH))
        r.forget()
        before = digest(device)
        result = r.boot()
        self.assertEqual((result.code, result.err), (0, ""))
        self.assertEqual(r.mounted(FAST_SCRATCH), (device, "rw"))
        self.assertEqual(read_text(keep), "Keep this.\n")
        self.assertEqual(digest(device), before)
        self.assertEqual(r.mkfs_calls(), [])

    def test_boot_formats_replacement_blank_media_when_already_marked(self):
        r = self.rig
        device = self.disk(name="nvme9n1")
        self.opt_in()
        result = r.boot()
        self.assertEqual((result.code, result.err), (0, ""))
        self.assertEqual(r.mounted(FAST_SCRATCH), (device, "rw"))
        self.assertEqual([call["args"][-1] for call in r.mkfs_calls()], [device])

    def test_broken_scratch_does_not_prevent_mounting_an_ebs_record(self):
        r = self.rig
        scratch = self.disk(name="nvme4n1")
        patch(scratch, 0, b"\xff")
        self.opt_in()
        r.set_up_state(letter="d", mount=False)
        result = r.boot()
        self.assertEqual(r.mounted("d"), (r.dev(), "rw"))
        self.assertIsNone(r.mounted(FAST_SCRATCH))
        self.assertTrue(os.path.isfile(self.mark))
        self.assertEqual(r.mkfs_calls(), [])
        self.assertEqual(len(result.errs()), 1)
        self.assertIn(FAST_SCRATCH, result.err)


# ---------------------------------------------------------------------------------------------
# The files (C1, C8, C9)
# ---------------------------------------------------------------------------------------------


def unit_sections(path):
    sections, current = {}, None
    for line in (ln.strip() for ln in read_text(path).split("\n")):
        if line.startswith("["):
            current = sections.setdefault(line, [])
        elif line and not line.startswith(("#", ";")):
            current.append(line)  # pyright: ignore[reportOptionalMemberAccess]  # A unit begins with a section
    return sections


class Files(unittest.TestCase):
    """Text checks of the program, its unit and the files beside them."""

    def test_the_program_runs_under_the_isolated_system_python(self):
        with open(PROGRAM) as fh:
            self.assertEqual(fh.readline(), "#!/usr/bin/python3 -I\n")

    def test_the_unit_is_as_pinned_and_is_ordered_before_nothing(self):
        # Plants: U-BEFORE, U-TYPE.
        sections = unit_sections(os.path.join(UNIT_SYSTEM, UNIT))
        self.assertEqual(sorted(sections), ["[Install]", "[Service]", "[Unit]"])
        self.assertEqual(
            sorted(sections["[Service]"]),
            sorted(["Type=exec", "ExecStart=/usr/local/sbin/agentspace-disk boot", "RemainAfterExit=yes"]),
        )
        self.assertEqual(sections["[Install]"], ["WantedBy=multi-user.target"])
        rest = [x for x in sections["[Unit]"] if not x.startswith(("Description=", "Documentation="))]
        self.assertEqual(rest, ["After=local-fs.target"])

    def test_nothing_that_sync_installs_is_ordered_after_the_unit(self):
        found = []
        for name in sorted(os.listdir(UNIT_SYSTEM)):
            path = os.path.join(UNIT_SYSTEM, name)
            if name != UNIT and os.path.isfile(path):
                found += [
                    name
                    for line in read_text(path).split("\n")
                    if re.match(r"\s*(After|Requires|Wants|BindsTo|Before)=.*agentspace-disks", line)
                ]
        self.assertEqual(found, [])

    def test_no_file_that_sync_installs_sets_a_seam(self):
        # Plants: U-SEAM.
        read, named, set_ = [], [], []
        for name in sorted(os.listdir(UNIT_SYSTEM)):
            path = os.path.join(UNIT_SYSTEM, name)
            if not os.path.isfile(path):
                continue
            read.append(name)
            text = read_text(path)
            if name == "agentspace-disk":
                continue
            if name != "install.sh" and "AGENTSPACE_DISK_" in text:
                named.append(name)
            set_ += [name for _ in re.findall(r"(?m)^[^#\n]*\bAGENTSPACE_DISK_[A-Z_]+=", text)]
        self.assertIn(UNIT, read)
        self.assertIn("agentspace-disk", read)
        self.assertEqual((named, set_), ([], []))

    def test_both_files_are_among_the_files_sync_copies(self):
        listed = read_text(FILES_LIST).split()
        self.assertIn("agentspace-disk", listed)
        self.assertIn(UNIT, listed)


# ---------------------------------------------------------------------------------------------
# The install step (C8)
# ---------------------------------------------------------------------------------------------

SYSTEMCTL = r"""#!/bin/bash
d=${0%/*}
{ printf '%s' "$1"; for a in "${@:2}"; do printf '\t%s' "$a"; done; printf '\n'; } >> "$d/calls"
/usr/bin/readlink /proc/$$/fd/0 >> "$d/stdins"
verb=$1
quiet=0
for a in "$@"; do if [ "$a" = --quiet ]; then quiet=1; fi; done
if [ -e "$d/fail-$verb" ]; then echo "systemctl: the stand-in fails $verb" >&2; exit "$(< "$d/fail-$verb")"; fi
case "$verb" in
  daemon-reload) exit 0 ;;
  is-enabled)
    if [ -e "$d/enabled" ]; then [ "$quiet" = 1 ] || echo enabled; exit 0; fi
    [ "$quiet" = 1 ] || echo disabled
    exit 1 ;;
  is-active)
    [ "$quiet" = 1 ] || echo inactive
    exit 3 ;;
  enable) [ -e "$d/enable-does-nothing" ] || : > "$d/enabled"; exit 0 ;;
esac
exit 0
"""

LINE = "Installed: agentspace-disk mounts the disks a project adds, at every boot (%s)"
WARN_HEAD = "install.sh: warning: the disks a project adds are not as pinned: "
WARN_TAIL = "; the host is usable, and the next sync tries again"


class StepBase(unittest.TestCase):
    def setUp(self):
        if AS_ROOT:
            self.skipTest("MUST NOT run as root: a step that left the seam would reach the real /etc")
        self.root = tempfile.mkdtemp(prefix="disk-step-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.system, self.froot, self.stubs, self.cwd, self.home, self.tmp = (
            os.path.join(self.root, n) for n in ("system", "froot", "stubs", "cwd", "home", "tmp")
        )
        for d in (self.system, self.froot, self.stubs, self.cwd, self.home, self.tmp):
            os.mkdir(d)
        self.warnings = os.path.join(self.root, "warnings", "install-warnings")
        self.script = os.path.join(self.system, "install.sh")
        shutil.copyfile(SCRIPT, self.script)
        for name in ("agentspace-disk", UNIT):
            shutil.copyfile(os.path.join(UNIT_SYSTEM, name), os.path.join(self.system, name))
        with open(os.path.join(self.stubs, "systemctl"), "w") as fh:
            fh.write(SYSTEMCTL)
        os.chmod(os.path.join(self.stubs, "systemctl"), 0o755)
        self.program = os.path.join(self.froot, "usr", "local", "sbin", "agentspace-disk")
        self.unit = os.path.join(self.froot, "etc", "systemd", "system", UNIT)

    def run_step(self):
        env = {
            "PATH": self.stubs + ":/usr/bin:/bin",
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            "AGENTSPACE_INSTALL_ONLY": "disk",
            "AGENTSPACE_DISK_ROOT": self.froot,
            "AGENTSPACE_INSTALL_WARNINGS": self.warnings,
        }
        r = subprocess.run(
            ["bash", "-c", 'umask 077; exec bash "$0"', self.script],
            env=env,
            cwd=self.cwd,
            input=b"",
            capture_output=True,
            timeout=60,
        )
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def step(self, state):
        code, out, err = self.run_step()
        self.assertEqual((code, out.splitlines(), err), (0, [LINE % state], ""))

    def calls(self):
        path = os.path.join(self.stubs, "calls")
        if not os.path.exists(path):
            return []
        return [tuple(ln.split("\t")) for ln in read_text(path).split("\n") if ln]

    def verbs(self):
        return [c[0] for c in self.calls()]

    def forget(self):
        path = os.path.join(self.stubs, "calls")
        if os.path.exists(path):
            os.remove(path)

    def flag(self, name, text="", on=True):
        path = os.path.join(self.stubs, name)
        if on:
            with open(path, "w") as fh:
                fh.write(text)
        else:
            os.remove(path)

    def files(self):
        return sorted(
            os.path.relpath(os.path.join(d, f), self.froot) for d, _, names in os.walk(self.froot) for f in names
        )

    def mark(self, path):
        os.utime(path, (1000000000, 1000000000))
        return self.marked(path)

    def marked(self, path):
        st = os.stat(path)
        with open(path, "rb") as fh:
            return (st.st_ino, st.st_mtime_ns, stat.S_IMODE(st.st_mode), fh.read())

    def assert_as_staged(self):
        for name, path, mode in (("agentspace-disk", self.program, 0o755), (UNIT, self.unit, 0o644)):
            with open(path, "rb") as fh, open(os.path.join(self.system, name), "rb") as staged:
                self.assertTrue(fh.read() == staged.read(), "%s's bytes" % name)
            self.assertEqual(stat.S_IMODE(os.stat(path).st_mode), mode, "%s's mode" % name)

    def assert_never_started(self):
        for call in self.calls():
            self.assertNotIn(call[0], ("start", "restart", "try-restart", "reload-or-restart"), call)
            self.assertNotIn("--now", call)


class StepRuns(StepBase):
    def test_a_fresh_root_gets_both_files_reloaded_and_enabled_and_not_started(self):
        # Plants: I-STARTS, I-NO-ENABLE.
        self.step("installed")
        self.assert_as_staged()
        self.assertEqual(self.files(), ["etc/systemd/system/" + UNIT, "usr/local/sbin/agentspace-disk"])
        self.assertIn(("daemon-reload",), self.calls())
        self.assertIn(("enable", "--quiet", UNIT), self.calls())
        self.assert_never_started()
        self.assertEqual(read_text(self.warnings), "")
        stdins = read_text(os.path.join(self.stubs, "stdins")).split()
        self.assertEqual(stdins, ["/dev/null"] * len(self.calls()), "Each systemctl call's stdin")

    def test_a_second_run_writes_nothing_and_does_not_reload(self):
        # Plants: I-ALWAYS-RELOADS.
        self.step("installed")
        before = (self.mark(self.program), self.mark(self.unit))
        self.forget()
        self.step("already there")
        self.assertEqual((self.marked(self.program), self.marked(self.unit)), before)
        self.assertNotIn("daemon-reload", self.verbs())
        self.assertNotIn("enable", self.verbs())
        self.assert_never_started()

    def test_a_changed_program_alone_is_replaced_by_a_rename(self):
        self.step("installed")
        with open(self.program, "ab") as fh:
            fh.write(b"# An older one\n")
        unit, inode = self.mark(self.unit), os.stat(self.program).st_ino
        self.forget()
        self.step("installed")
        self.assert_as_staged()
        self.assertEqual(self.marked(self.unit), unit, "The unit MUST NOT be rewritten")
        self.assertNotEqual(os.stat(self.program).st_ino, inode, "Replaced by a rename")
        self.assertEqual(len(self.files()), 2, "No file left beside them")
        self.assertNotIn("daemon-reload", self.verbs())
        self.assert_never_started()

    def test_a_program_that_cannot_be_run_is_put_right(self):
        # Plants: I-MODE-NOT-READ.
        self.step("installed")
        os.chmod(self.program, 0o644)
        self.forget()
        self.step("installed")
        self.assert_as_staged()
        self.assert_never_started()

    def test_a_changed_unit_alone_is_written_and_reloaded(self):
        self.step("installed")
        with open(self.unit, "ab") as fh:
            fh.write(b"# An older one\n")
        program = self.mark(self.program)
        self.forget()
        self.step("installed")
        self.assert_as_staged()
        self.assertEqual(self.marked(self.program), program, "The program MUST NOT be rewritten")
        self.assertIn("daemon-reload", self.verbs())
        self.assert_never_started()


class StepFailures(StepBase):
    def fails(self, reason):
        """One warning whose reason matches `reason`, exit 0 and no Installed line."""
        code, out, err = self.run_step()
        self.assertEqual(code, 0, "The step MUST NOT fail the script")
        self.assertEqual(out, "")
        lines = err.splitlines()
        self.assertEqual(len(lines), 1, "Lines on stderr: %r" % err[:600])
        self.assertRegex(lines[0], "^" + re.escape(WARN_HEAD) + reason + re.escape(WARN_TAIL) + "$")
        self.assertEqual(read_text(self.warnings), lines[0] + "\n", "The warnings file holds the line")
        self.assertEqual([f for f in self.files() if f.endswith(".agentspace-new")], [])
        self.assert_never_started()

    def locked(self, path):
        folder = os.path.dirname(path)
        os.makedirs(folder)
        os.chmod(folder, 0o500)
        self.addCleanup(os.chmod, folder, 0o755)

    def test_a_unit_that_cannot_be_written(self):
        self.locked(self.unit)
        self.fails(re.escape("/etc/systemd/system/%s could not be written (install exited " % UNIT) + r"[1-9][0-9]*\)")

    def test_a_reload_that_fails(self):
        self.flag("fail-daemon-reload", "7")
        self.fails(re.escape("systemctl daemon-reload exited 7"))

    def test_a_program_that_cannot_be_written(self):
        self.locked(self.program)
        self.fails(
            re.escape("/usr/local/sbin/agentspace-disk could not be written (install exited ") + r"[1-9][0-9]*\)"
        )

    def test_a_program_that_cannot_be_replaced(self):
        # Plants: I-WRITES-IN-PLACE.
        os.makedirs(self.program)
        self.fails(re.escape("/usr/local/sbin/agentspace-disk could not be replaced (mv exited ") + r"[1-9][0-9]*\)")
        self.assertEqual(os.listdir(self.program), [], "Nothing moved into the folder there")

    def test_an_enable_that_fails(self):
        self.flag("fail-enable", "4")
        self.fails(re.escape("systemctl enable %s exited 4" % UNIT))

    def test_a_unit_not_enabled_after_the_step(self):
        self.flag("enable-does-nothing")
        self.fails(re.escape("after the step, %s is " % UNIT) + r".*disabled.* where .*enabled.* was expected")


class StepPlace(unittest.TestCase):
    """Where the step is called on a host's path, by whatever name the script gives it."""

    def test_the_step_is_called_once_on_the_hosts_path_and_never_fails_the_install(self):
        # Plants: I-FAILS-SCRIPT.
        lines = read_text(SCRIPT).split("\n")
        opening = [i for i, x in enumerate(lines) if re.match(r'^if \[ "\$install_only" = disk \]; then$', x)]
        self.assertEqual(len(opening), 1, "The step's own block")
        name = lines[opening[0] + 1].strip()
        self.assertRegex(name, r"^[a-z_]+$")
        inside = opening[0] + 1
        self.assertEqual(
            sum(1 for i, x in enumerate(lines) if x == name and i != inside), 1, "%s on the host's path" % name
        )
        self.assertEqual(sum(1 for x in lines if re.match(r"^%s\(\) \{ \w+ \|\| true; \}$" % name, x)), 1)


if __name__ == "__main__":
    unittest.main()
