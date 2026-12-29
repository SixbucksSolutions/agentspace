#!/usr/bin/env python3
"""Moves a project folder from a Linux host's home folder to a data disk, with proof (D223 B4, B9).

RFC 2119 keywords; the capitals are load-bearing.

Run on the project's host, as its own user, from a folder outside the one that moves:

  python3 -I cutover-copy.py measure        --from <folder> [--names] [--json]
  python3 -I cutover-copy.py copy           --from <folder> --to <folder> [--names] [--allow-owner-change]
  python3 -I cutover-copy.py claude-records --from <folder> --to <folder> [--names] [--expect-none]
  python3 -I cutover-copy.py set-aside      --from <folder> --to <folder> [--names]
  python3 -I cutover-copy.py undo           --from <folder> [--old <folder>]

Exit codes: 0, done and proven. 1, a difference, a change or a failure on the way, each named.
2, refused before anything was changed. 3, claude-records found no records at all, which --expect-none
makes a 0. Each folder is given by its full path.

The rules this file keeps, and a change to it MUST keep:

- Nothing is ever deleted. There is no call here that removes a file or a folder, and the test reads
  this file for one. What is in the way in an unfinished copy is moved beside it, and named.
- A file in the copy appears whole or not at all: it is written without a name (O_TMPFILE), given its
  mode, times and attributes, and only then linked to its name, which fails if the name is taken.
- `copy`, `measure` and `claude-records` never write to the source. Files are opened with O_NOATIME,
  git runs with no optional locks and with no program of the repository's own (hooks, filters, the
  file system monitor), and the last step reads every entry's change time again.
- A git worktree's two pointer files hold absolute paths. Copied as they are, git run in the NEW
  worktree would write to the OLD repository, so they are written into the copy already pointing at
  the copy. `git worktree repair` is not used: run in the copy it follows the old paths and rewrites
  the files of the source. A pointer that leads into the folder and cannot be written anew is refused.
- A mode is changed in the folder set aside only through a descriptor that followed no link, and only
  on the very entry that the record names (kind, owner and inode).
- What was compared is what is there at the end: the source and the copy are both read again after the
  hashing, and the source once more after its rename, which is taken back if anything had changed, and
  a last time when it is read-only.
- Names are printed with odd characters escaped. File contents, environment values, settings' values
  and remote URLs are never printed.
"""

import argparse
import concurrent.futures
import contextlib
import ctypes
import errno
import fcntl
import functools
import hashlib
import itertools
import json
import os
import re
import shlex
import stat
import subprocess
import sys
import threading
import time
import tomllib
from collections.abc import Callable, Generator, Iterable
from typing import Any, NoReturn, TypeVar, cast

VERSION = 2
MOUNT_ROOT = "/data"
MARGIN_SHARE = 0.10
MARGIN_BYTES = 1 << 30
RECORDS_MARGIN_BYTES = 256 << 20
ENTRY_MEMORY_BYTES = 2600
MEMORY_MARGIN_BYTES = 512 << 20
BLOCK = 1 << 20
SHOWN = 20
PROGRESS_SECONDS = 15
CLAUDE_NAME_LIMIT = 200
BUILD_NAMES = {
    "target",
    "node_modules",
    ".venv",
    "venv",
    "build",
    "dist",
    "out",
    ".next",
    ".nuxt",
    ".gradle",
    ".tox",
    ".cache",
    ".turbo",
    ".parcel-cache",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    "Pods",
    "DerivedData",
    "coverage",
}
WRITE_BITS = 0o222
# This user's own programs that hide what they use from this user too, and that hold no file of a project.
MAY_HIDE = ("systemd", "(sd-pam)", "sshd-session")

# A program, as it is told of: its process ID, its name, and how it uses a folder or whose it is.
Program = tuple[int, str, str]
# A mount: its point, the folder of the file system that it shows, the device's number, the type, the source, read-only.
Mount = tuple[str, str, str, str, str, bool]
# The modes of a folder's entries, by their path there: kind, mode, inode.
Modes = dict[str, tuple[str, int, int]]
Item = TypeVar("Item")


class Refused(Exception):
    """Nothing was changed, and the words say why."""


class Stopped(Exception):
    """Work had begun or a comparison failed, and the words say what is left."""


# ---------------------------------------------------------------- Words


def show(path: str) -> str:
    """A path as one printable line: control characters and bytes that are not UTF-8 are escaped."""
    out: list[str] = []
    for ch in path:
        code = ord(ch)
        if 0xDC80 <= code <= 0xDCFF:
            out.append("\\x%02x" % (code - 0xDC00))
        elif ch == "\\":
            out.append("\\\\")
        elif ch.isprintable():
            out.append(ch)
        else:
            out.append(ch.encode("unicode_escape").decode("ascii"))
    return "".join(out)


def scrub(text: str) -> str:
    """Takes the user and password out of any URL in words that come from git."""
    return re.sub(r"([A-Za-z][A-Za-z0-9+.-]*://)[^/\s]*@", r"\1", text)


def say(line: str = "") -> None:
    print(scrub(line), flush=True)


def size_words(count: float) -> str:
    if count < 1024:
        return "%d bytes" % count
    value = float(count)
    for unit in ("KiB", "MiB", "GiB"):
        value /= 1024
        if value < 1024:
            return "%.1f %s" % (value, unit)
    return "%.1f TiB" % (value / 1024)


def many(count: int, one: str, more: str | None = None) -> str:
    return "%s %s" % (format(count, ","), one if count == 1 else (more or one + "s"))


def list_names(label: str, names: Iterable[str], everything: bool) -> None:
    names = list(names)
    shown = names if everything else names[:SHOWN]
    for name in shown:
        say("  %s: %s" % (label, show(name) if name else "(the folder itself)"))
    if len(names) > len(shown):
        say("  And %s more; --names lists them all" % format(len(names) - len(shown), ","))


class Progress:
    def __init__(self, what: str, total: int) -> None:
        self.what, self.total, self.done = what, total, 0
        self.lock = threading.Lock()
        self.last = time.monotonic()

    def add(self, count: int) -> None:
        with self.lock:
            self.done += count
            now = time.monotonic()
            if now - self.last < PROGRESS_SECONDS:
                return
            self.last = now
            done = self.done
        say("%s %s of %s" % (self.what, size_words(done), size_words(self.total)))


# ---------------------------------------------------------------- Paths and small system calls


def inside(path: str, folder: str) -> bool:
    return path == folder or path.startswith(folder.rstrip("/") + "/")


def join(top: str, rel: str) -> str:
    return top + "/" + rel if rel else top


def parent_of(rel: str) -> str:
    return rel.rpartition("/")[0]


def running_as_root() -> bool:
    return os.geteuid() == 0


def open_quiet(path: str, flags: int = 0) -> int:
    """Opens for reading and, where the file is ours, leaves its access time alone."""
    base = os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW | os.O_NONBLOCK | flags
    try:
        return os.open(path, base | os.O_NOATIME)
    except PermissionError:
        return os.open(path, base)


def rename_new(old: str, new: str) -> None:
    """Renames, and never onto something that is there (RENAME_NOREPLACE)."""
    libc = ctypes.CDLL(None, use_errno=True)
    at_cwd, no_replace = -100, 1
    if libc.renameat2(at_cwd, os.fsencode(old), at_cwd, os.fsencode(new), no_replace) != 0:
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code), old, None, new)


def fresh(path: str) -> str:
    """A path that nothing has yet, with the date and time and, if that is taken, a number."""
    first = "%s-%s" % (path, time.strftime("%Y-%m-%d-%H%M%S"))
    name, number = first, 1
    while os.path.lexists(name):
        number += 1
        name = "%s-%d" % (first, number)
    return name


def link_new(fd: int, path: str) -> None:
    """Gives an unnamed file its name; fails if the name is taken. A src_dir_fd makes Python call
    linkat with AT_SYMLINK_FOLLOW, which /proc/self/fd needs."""
    here = os.open("/", os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        os.link("/proc/self/fd/%d" % fd, path, src_dir_fd=here, follow_symlinks=True)
    finally:
        os.close(here)


def free_memory() -> int:
    """What the kernel says a new program can have without swapping, in bytes."""
    with open("/proc/meminfo", encoding="ascii") as src:
        for line in src:
            if line.startswith("MemAvailable:"):
                return int(line.split()[1]) * 1024
    raise Refused("The memory that is free on this host cannot be told")


def set_modes(top: str, wanted: Modes) -> tuple[list[str], list[str]]:
    """Gives entries below a folder their modes, from {path there: (kind, mode, inode)}. It follows no
    link, neither on the way nor at the end, and leaves an entry that is not the one named, on the same
    disk and this user's own. Returns the paths where that one is not there, and those it could not change."""
    skipped: list[str]
    failed: list[str]
    below: dict[str, list[str]]
    skipped, failed, below = [], [], {}
    look = os.O_PATH | os.O_NOFOLLOW | os.O_CLOEXEC
    first = os.open(top, look | os.O_DIRECTORY)

    def put(fd: int, rel: str) -> None:
        kind, mode, ino = wanted[rel]
        info = os.fstat(fd)
        if (kind_of(info.st_mode), info.st_ino, info.st_dev, info.st_uid) != (kind, ino, device, os.geteuid()):
            skipped.append(rel)
            return
        try:
            os.chmod("/proc/self/fd/%d" % fd, mode)
        except OSError:
            failed.append(rel)
            return
        if stat.S_IMODE(os.fstat(fd).st_mode) != mode:
            failed.append(rel)

    try:
        device = os.fstat(first).st_dev
        for rel in wanted:
            if rel:
                below.setdefault(parent_of(rel), []).append(rel)
        for folder in sorted(below):
            at = os.dup(first)
            try:
                try:
                    for name in folder.split("/") if folder else ():
                        deeper = os.open(name, look | os.O_DIRECTORY, dir_fd=at)
                        os.close(at)
                        at = deeper
                except OSError:
                    skipped.extend(below[folder])
                    continue
                for rel in below[folder]:
                    try:
                        fd = os.open(rel.rpartition("/")[2], look, dir_fd=at)
                    except OSError:
                        skipped.append(rel)
                        continue
                    try:
                        put(fd, rel)
                    finally:
                        os.close(fd)
            finally:
                os.close(at)
        if "" in wanted:
            put(first, "")
    finally:
        os.close(first)
    return sorted(skipped), sorted(failed)


def free_space(folder: str) -> tuple[int, int]:
    info = os.statvfs(folder)
    return info.f_bavail * info.f_frsize, info.f_favail


def lock_folder(folder: str) -> int:
    """Holds a folder against a second run of this tool. It makes no file, and ends with the process."""
    fd = os.open(folder, os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        os.close(fd)
        raise Refused("Another run of this tool is at work in %s" % show(folder)) from None
    return fd


def lock_folders(*folders: str) -> list[int]:
    """Holds several folders, each once, in one order."""
    held: list[int] = []
    try:
        for folder in sorted(set(folders)):
            held.append(lock_folder(folder))
    except BaseException:
        unlock(held)
        raise
    return held


def unlock(held: list[int]) -> None:
    for fd in held:
        os.close(fd)


def write_record(path: str, record: dict[str, Any]) -> None:
    """Writes this tool's own record whole. The one place that replaces a file, and it is ours."""
    part = path + ".part"
    fd = os.open(part, os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_CLOEXEC | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "w", encoding="ascii") as out:
        json.dump(record, out, indent=1, sort_keys=True)
        out.write("\n")
        out.flush()
        os.fsync(out.fileno())
    os.replace(part, path)
    folder = os.open(os.path.dirname(path), os.O_RDONLY | os.O_DIRECTORY | os.O_CLOEXEC)
    try:
        os.fsync(folder)
    finally:
        os.close(folder)


def read_record(path: str, kind: str) -> dict[str, Any] | None:
    try:
        with open(path, encoding="ascii") as src:
            record: Any = json.load(src)
    except FileNotFoundError:
        return None
    except (OSError, ValueError):
        raise Refused("The record %s cannot be read, so nothing was changed" % show(path)) from None
    found = cast("dict[str, Any]", record)  # What it really is, is looked at in the next line
    if not isinstance(record, dict) or found.get("tool") != "cutover-copy" or found.get("kind") != kind:
        raise Refused("%s is not a record of this tool" % show(path))
    if found.get("version") != VERSION:
        raise Refused("%s was written by another version of this tool" % show(path))
    return found


def in_parallel(work: Callable[[Item], object], items: Iterable[Item], weight: Callable[[Item], int]) -> None:
    """Runs work(item) for each, in batches, on a few threads. The first failure is raised."""
    batches, batch, load = list[list[Item]](), list[Item](), 0
    for item in items:
        batch.append(item)
        load += weight(item)
        if len(batch) >= 64 or load >= (32 << 20):
            batches.append(batch)
            batch, load = [], 0
    if batch:
        batches.append(batch)
    halt = threading.Event()

    def run(some: list[Item]) -> None:
        for one in some:
            if halt.is_set():
                return
            work(one)

    count = min(16, max(4, 2 * (os.cpu_count() or 2)))
    with concurrent.futures.ThreadPoolExecutor(count) as pool:
        waiting = [pool.submit(run, some) for some in batches]
        try:
            for one in concurrent.futures.as_completed(waiting):
                one.result()
        except BaseException:
            halt.set()
            pool.shutdown(cancel_futures=True)
            raise


# ---------------------------------------------------------------- The listing of a folder


def kind_of(mode: int) -> str:
    if stat.S_ISREG(mode):
        return "file"
    if stat.S_ISDIR(mode):
        return "folder"
    if stat.S_ISLNK(mode):
        return "link"
    if stat.S_ISSOCK(mode):
        return "socket"
    if stat.S_ISFIFO(mode):
        return "fifo"
    return "device"


COPIED_KINDS = ("file", "folder", "link")


class Entry:
    __slots__ = (
        "rel",
        "kind",
        "mode",
        "uid",
        "gid",
        "size",
        "blocks",
        "atime",
        "mtime",
        "ctime",
        "dev",
        "ino",
        "nlink",
        "link",
    )

    def __init__(self, rel: str, info: os.stat_result, link: str | None = None) -> None:
        self.rel, self.kind, self.mode = rel, kind_of(info.st_mode), stat.S_IMODE(info.st_mode)
        self.uid, self.gid, self.size = info.st_uid, info.st_gid, info.st_size
        self.blocks = info.st_blocks * 512
        self.atime, self.mtime, self.ctime = info.st_atime_ns, info.st_mtime_ns, info.st_ctime_ns
        self.dev, self.ino, self.nlink, self.link = info.st_dev, info.st_ino, info.st_nlink, link

    def identity(self) -> tuple[str, int, int, int, int, int, int, int, int, str | None]:
        """All that moves when anybody changes the entry. The change time cannot be set by hand."""
        return (
            self.kind,
            self.mode,
            self.uid,
            self.gid,
            self.size,
            self.mtime,
            self.ctime,
            self.ino,
            self.nlink,
            self.link,
        )

    def lasting(self) -> tuple[str, int, int, int, str | None]:
        """What a rename of the folder and a change of modes leave as it was."""
        return (self.kind, self.size, self.mtime, self.ino, self.link)


class Tree:
    """Every entry below a folder by its path there, the folder itself as ''. Links are not followed."""

    def __init__(self, top: str) -> None:
        self.top = top
        self.entries: dict[str, Entry] = {}
        self.unreadable: list[str] = []
        self.mounts: list[str] = []
        self.rooms: dict[str, int] = {}

    def of(self, *kinds: str) -> list[Entry]:
        return [e for e in self.entries.values() if e.kind in kinds]

    def room(self, entry: Entry) -> int:
        """What the entry takes on a disk, by its blocks. A file with none is all holes, or was written
        a moment ago and has its data in memory still; the kernel tells the two apart."""
        if entry.blocks or not entry.size or entry.kind != "file":
            return entry.blocks
        if entry.rel not in self.rooms:
            fd = open_quiet(join(self.top, entry.rel))
            try:
                os.lseek(fd, 0, os.SEEK_DATA)
                self.rooms[entry.rel] = entry.size
            except OSError as error:
                if error.errno != errno.ENXIO:
                    raise
                self.rooms[entry.rel] = 0
            finally:
                os.close(fd)
        return self.rooms[entry.rel]

    def data(self, entry: Entry) -> int:
        """How much of the entry's data there is to read or write: a hole is none."""
        return min(entry.size, self.room(entry))

    def link_groups(self) -> dict[str, list[str]]:
        """The hard linked names in the folder: the first name, then all of them."""
        groups: dict[tuple[int, int], list[str]] = {}
        for entry in self.entries.values():
            if entry.kind != "folder" and entry.nlink > 1:
                groups.setdefault((entry.dev, entry.ino), []).append(entry.rel)
        return {min(names): sorted(names) for names in groups.values()}

    def linked_outside(self) -> list[str]:
        found: list[str] = []
        for names in self.link_groups().values():
            if self.entries[names[0]].nlink > len(names):
                found.extend(names)
        return sorted(found)


def scan(top: str) -> Tree:
    tree = Tree(top)
    first = Entry("", os.lstat(top))
    tree.entries[""] = first
    waiting = [""]
    while waiting:
        rel = waiting.pop()
        try:
            fd = open_quiet(join(top, rel), os.O_DIRECTORY)
        except PermissionError:
            tree.unreadable.append(rel)
            continue
        try:
            with os.scandir(fd) as listing:
                for item in listing:
                    name = rel + "/" + item.name if rel else item.name
                    info = item.stat(follow_symlinks=False)
                    link = None
                    if stat.S_ISLNK(info.st_mode):
                        link = os.readlink(item.name, dir_fd=fd)
                    entry = Entry(name, info, link)
                    tree.entries[name] = entry
                    if entry.kind == "folder":
                        if entry.dev != first.dev:
                            tree.mounts.append(name)
                        else:
                            waiting.append(name)
        except PermissionError:
            tree.unreadable.append(rel)
        finally:
            os.close(fd)
    tree.unreadable.extend(e.rel for e in tree.of("file") if not os.access(join(top, e.rel), os.R_OK))
    return tree


def scan_still(top: str) -> Tree:
    """A scan of a folder that nobody is meant to be changing."""
    try:
        return scan(top)
    except FileNotFoundError:
        raise Stopped("%s changed while it was read; nothing in it was touched by this tool" % show(top)) from None


def changed_entries(before: Tree, after: Tree) -> list[str]:
    names = set(before.entries) | set(after.entries)
    return sorted(
        name
        for name in names
        if name not in before.entries
        or name not in after.entries
        or before.entries[name].identity() != after.entries[name].identity()
    )


def changed_by_others(before: Tree, after: Tree) -> list[str]:
    """As changed_entries, after this tool renamed the folder: that alone moves the change time of the
    folder itself, and of nothing in it."""
    names = changed_entries(before, after)
    if names and not names[0]:
        ours, theirs = before.entries[""].identity(), after.entries[""].identity()
        if ours[:6] + ours[7:] == theirs[:6] + theirs[7:]:
            names = names[1:]
    return names


def fingerprint(tree: Tree, facts: Callable[[Entry], tuple[object, ...]] = Entry.identity) -> str:
    """One value for the whole listing with its change times: equal means nobody has touched it."""
    total = hashlib.sha256()
    for name in sorted(tree.entries):
        total.update(repr((name, facts(tree.entries[name]))).encode("ascii", "backslashreplace"))
    return total.hexdigest()


# ---------------------------------------------------------------- Programs that use a folder


def uses_of(base: str, folder: str) -> list[str]:
    """How one program uses the folder, from its place in /proc. PermissionError if it hides that."""
    how: list[str] = []
    for name, words in (("cwd", "its working folder"), ("root", "its root folder"), ("exe", "the program itself")):
        try:
            if inside(os.readlink(base + "/" + name), folder):
                how.append(words)
        except FileNotFoundError:
            pass
    for number in os.listdir(base + "/fd"):
        try:
            if inside(os.readlink(base + "/fd/" + number), folder):
                how.append("an open file")
                break
        except FileNotFoundError:
            pass
    with open(base + "/maps", "rb") as maps:
        for line in maps:
            parts = line.rstrip(b"\n").split(None, 5)
            if len(parts) == 6 and parts[5].startswith(b"/"):
                if inside(os.fsdecode(parts[5].replace(b"\\012", b"\n")), folder):
                    how.append("a file in its memory")
                    break
    return how


def programs_using(folder: str) -> tuple[list[Program], list[Program]]:
    """The programs, but this one, with a working folder, an open file or a mapped file in the folder.
    Returns [(process ID, name, how)] and [(process ID, name, whose)] of those that could not be looked at.
    One of this user's own that hides what it uses, such as sftp-server, is taken to use the folder. Many
    hide for a moment while they start, so it is looked at for a second before that is said."""
    found, hidden = list[Program](), list[Program]()
    for item in os.listdir("/proc"):
        if not item.isdigit() or int(item) == os.getpid():
            continue
        base = "/proc/" + item
        for wait in (0.05, 0.15, 0.3, 0.5, None):
            try:
                with open(base + "/cmdline", "rb") as src:
                    if not src.read(1):
                        break  # The kernel's own threads, and a program that has ended, have no command line
                how = uses_of(base, folder)
                if how:
                    found.append((int(item), program_name(base), ", ".join(how)))
                break
            except (FileNotFoundError, ProcessLookupError):
                break
            except PermissionError:
                whose, name = owner_of(base), program_name(base)
                if whose is None:
                    break
                if whose != "yours" or name in MAY_HIDE:
                    hidden.append((int(item), name, whose))
                    break
                if wait is None:
                    found.append((int(item), name, "it cannot be looked at, and is yours, so it may hold a file open"))
                else:
                    time.sleep(wait)
    return sorted(found), sorted(hidden)


def program_name(base: str) -> str:
    try:
        with open(base + "/comm", "rb") as src:
            return os.fsdecode(src.read().rstrip(b"\n"))
    except OSError:
        return "unknown"


def owner_of(base: str) -> str | None:
    """Whose a program is, by the real and the effective user in its status. None if it has ended."""
    try:
        with open(base + "/status", "rb") as src:
            for line in src:
                if line.startswith(b"Uid:"):
                    users = [int(number) for number in line.split()[1:3]]
                    return "yours" if os.geteuid() in users else "root's" if 0 in users else "another user's"
    except (FileNotFoundError, ProcessLookupError):
        return None
    return "unknown"


def say_hidden(hidden: list[Program], everything: bool) -> None:
    if not hidden:
        return
    say("Programs that could not be looked at, so what they use is not known: %d" % len(hidden))
    groups: dict[tuple[bool, str, str], int] = {}
    for _, name, whose in hidden:
        groups[(whose != "yours", whose, name)] = groups.get((whose != "yours", whose, name), 0) + 1
    names = [
        "%s, %s%s" % (name, whose, " (%d of them)" % count if count > 1 else "")
        for (_, whose, name), count in sorted(groups.items())
    ]
    list_names("Program", names, everything)


def busy_words(found: list[Program]) -> str:
    return "".join("\n  Process %d (%s): %s" % (pid, show(name), how) for pid, name, how in found)


def refuse_busy(folder: str) -> list[Program]:
    found, hidden = programs_using(folder)
    if found:
        raise Refused(
            "%s is in use, so nothing was changed. End these first, or run this from "
            "another folder if one is your own shell:%s" % (show(folder), busy_words(found))
        )
    return hidden


# ---------------------------------------------------------------- The data disk


def read_mounts() -> list[Mount]:
    """[(mount point, folder of the file system it shows, device number, type, source, read-only)]."""

    def plain(field: bytes) -> str:
        return os.fsdecode(re.sub(rb"\\([0-7]{3})", lambda m: bytes([int(m.group(1), 8)]), field))

    mounts: list[Mount] = []
    with open("/proc/self/mountinfo", "rb") as src:
        for line in src:
            left, _, right = line.rstrip(b"\n").partition(b" - ")
            a, b = left.split(b" "), right.split(b" ")
            options = a[5].split(b",") + b[2].split(b",")
            mounts.append((plain(a[4]), plain(a[3]), plain(a[2]), plain(b[0]), plain(b[1]), b"ro" in options))
    return mounts


def mount_holding(path: str, mounts: list[Mount]) -> Mount | None:
    best = None
    for mount in mounts:
        if inside(path, mount[0]) and (best is None or len(mount[0]) >= len(best[0])):
            best = mount
    return best


def check_data_disk(target: str) -> str:
    """The target's disk MUST be a disk of its own, mounted at /data/<name>, and not the boot disk."""
    mounts = read_mounts()
    boot, disk = mount_holding("/", mounts), mount_holding(target, mounts)
    if disk is None or boot is None:
        raise Refused("The disk that holds %s cannot be told" % show(target))
    if not inside(target, MOUNT_ROOT) or os.path.dirname(disk[0]) != MOUNT_ROOT:
        raise Refused(
            "No data disk is mounted under %s for %s; it would land on the disk mounted at %s"
            % (MOUNT_ROOT, show(target), show(disk[0]))
        )
    if disk[2] == boot[2]:
        raise Refused("%s is on the boot disk, not on a data disk" % show(disk[0]))
    if disk[1] != "/" or not disk[4].startswith("/dev/"):
        raise Refused("%s is not a whole disk mounted in its own right" % show(disk[0]))
    if disk[5]:
        raise Refused("The disk at %s is mounted read-only" % show(disk[0]))
    if target == disk[0]:
        raise Refused("The project goes in a folder of the disk, never at its top: give %s/<project>" % show(disk[0]))
    return disk[0]


# ---------------------------------------------------------------- Git


def git(where: list[str], *args: str, settings: Iterable[tuple[str, str]] = ()) -> tuple[int, str, str]:
    """Runs git with a clean environment. It takes no optional lock and starts no program that the
    repository's settings name, so it writes nothing."""
    env = {k: os.environ[k] for k in ("PATH", "HOME", "XDG_CONFIG_HOME") if k in os.environ}
    pairs = [
        ("core.fsmonitor", "false"),
        ("core.hooksPath", "/dev/null"),
        ("core.untrackedCache", "keep"),
        ("gc.auto", "0"),
        ("maintenance.auto", "false"),
        ("core.checkStat", "minimal"),
        ("core.pager", "cat"),
        ("log.showSignature", "false"),
    ] + list(settings)
    env.update(
        LC_ALL="C",
        GIT_OPTIONAL_LOCKS="0",
        GIT_TERMINAL_PROMPT="0",
        GIT_NO_LAZY_FETCH="1",
        GIT_ALLOW_PROTOCOL="none",
        GIT_CONFIG_COUNT=str(len(pairs)),
    )
    for number, (key, value) in enumerate(pairs):
        env["GIT_CONFIG_KEY_%d" % number], env["GIT_CONFIG_VALUE_%d" % number] = key, value
    try:
        done = subprocess.run(
            ["git"] + where + list(args), env=env, cwd="/", stdin=subprocess.DEVNULL, capture_output=True, check=False
        )
    except FileNotFoundError:
        raise Refused("There is no git on this host, and the folder holds a git repository") from None
    return done.returncode, os.fsdecode(done.stdout), os.fsdecode(done.stderr)


def filters_off(where: list[str]) -> list[tuple[str, str]]:
    """Settings that switch off each content filter (Git LFS is one): a filter is a program, and may write."""
    code, out, _ = git(where, "config", "--name-only", "-z", "--get-regexp", r"^filter\.")
    # 1 is none. With settings that git cannot read it does nothing here at all, and the next command says so.
    if code not in (0, 1):
        return []
    names = sorted({key[len("filter.") :].rpartition(".")[0] for key in out.split("\0") if key})
    pairs: list[tuple[str, str]] = []
    for name in names:
        for key in ("clean", "smudge", "process"):
            pairs.append(("filter.%s.%s" % (name, key), ""))
        pairs.append(("filter.%s.required" % name, "false"))
    return pairs


def find_git(tree: Tree) -> tuple[list[str], list[str]]:
    """The git folders (each with its own objects) and the working folders in a listing."""
    entries, stores, works = tree.entries, list[str](), list[str]()
    for entry in tree.of("folder"):
        prefix = entry.rel + "/" if entry.rel else ""

        def kind(name: str) -> str | None:
            return entries[prefix + name].kind if prefix + name in entries else None  # noqa: B023  # Called in its own round alone

        if (
            kind("HEAD") in ("file", "link")
            and kind("objects") in ("folder", "link")
            and kind("refs") in ("folder", "link")
        ):
            stores.append(entry.rel)
        if kind(".git") in ("file", "folder"):
            works.append(entry.rel)
    return sorted(stores), sorted(works)


def read_small(path: str) -> bytes:
    fd = open_quiet(path)
    with os.fdopen(fd, "rb") as src:
        return src.read(BLOCK)


class GitPlan:
    """What git's own absolute paths need: files to write anew in the copy, reasons to refuse, notes."""

    def __init__(self) -> None:
        self.stores: list[str] = []
        self.works: list[str] = []
        self.linked: list[dict[str, Any]] = []
        self.split: list[str] = []
        self.rewrites: dict[str, bytes] = {}
        self.problems: list[str] = []
        self.notes: list[str] = []


def leads_into(value: str, folder: str) -> bool:
    """Whether a setting's value is a path, ~ included, to the folder or a place in it."""
    if value == "~" or value.startswith("~/"):
        value = home_folder() + value[1:]
    return value.startswith("/") and inside(os.path.realpath(value), folder)


def plan_git(tree: Tree, target: str | None = None) -> GitPlan:
    """Reads every git pointer in the listing. A pointer into the folder is rewritten to the same place
    in the copy; one that ties the folder to something outside it is a reason to refuse."""
    top, plan = tree.top, GitPlan()
    plan.stores, plan.works = find_git(tree)
    new_top = target or top

    def pointed(words: bytes, base: str) -> tuple[str, bytes | None]:
        """Where a pointer in the folder `base` leads, as the kernel follows it, and what to write in the
        copy so that it leads to the same place there: None if it does so as it is, or leads outside."""
        path = os.fsdecode(words)
        leads = os.path.realpath(path if path.startswith("/") else join(top, base) + "/" + path)
        if not inside(leads, top):
            return leads, None
        there = new_top + leads[len(top) :]
        if not path.startswith("/") and os.path.normpath(join(new_top, base) + "/" + path) == there:
            return leads, None
        return leads, os.fsencode(there)

    held = set(plan.stores)
    for entry in tree.of("link"):
        name, folder = entry.rel.rpartition("/")[2], parent_of(entry.rel)
        if name == ".git":
            plan.problems.append("%s is a link; git would go on using what it points at" % show(entry.rel))
            continue
        while folder and folder not in held:
            folder = parent_of(folder)
        if folder not in held or inside(entry.rel, (folder + "/" if folder else "") + "hooks"):
            continue
        leads, anew = pointed(
            os.fsencode(cast("str", entry.link)), parent_of(entry.rel)
        )  # A link's entry has where it leads
        if anew is not None or not inside(leads, top):
            plan.problems.append(
                "%s is a link in git's own data that a copy would share with the old folder, or "
                "with one outside" % show(entry.rel)
            )
    for entry in tree.of("file"):
        # Git writes the time of a shared index whenever it reads one, even when told to take no lock. Its
        # file stays for two weeks after it is given up, so what counts is an index that still names it.
        folder, _, name = entry.rel.rpartition("/")
        match = re.fullmatch(r"sharedindex\.((?:[0-9a-f]{2})+)", name)
        index = (folder + "/" if folder else "") + "index"
        if match and index in tree.entries and tree.entries[index].kind == "file":
            with os.fdopen(open_quiet(join(top, index)), "rb") as src:
                if re.search(rb"link.{4}" + re.escape(bytes.fromhex(match.group(1))), src.read(), re.S):
                    plan.split.append(folder)
                    plan.problems.append(
                        "%s is one half of a split index, and git writes to it even when it only reads, so a copy "
                        "could never be proved. Run this in its working folder first: git update-index "
                        "--no-split-index" % show(entry.rel)
                    )
    for work in plan.works:
        rel = work + "/.git" if work else ".git"
        if tree.entries[rel].kind != "file":
            continue
        content = read_small(join(top, rel))
        words = content[len(b"gitdir:") :].strip(b" \r\n") if content.startswith(b"gitdir:") else b""
        if not words:
            plan.notes.append("%s is not a pointer that git reads; it is copied as it is" % show(rel))
            continue
        leads, anew = pointed(words, work)
        if not inside(leads, top):
            plan.problems.append(
                "%s is a worktree of a repository outside the folder, at %s. A copy would share that "
                "repository with the old folder. Push its work and move it on its own"
                % (show(work) if work else "The folder", show(leads))
            )
        elif anew is not None:
            plan.rewrites[rel] = b"gitdir: " + anew + b"\n"
    pointers: dict[str, list[Entry]] = {}
    for entry in tree.of("file"):
        name, folder = entry.rel.rpartition("/")[2], parent_of(entry.rel)
        if name in ("gitdir", "commondir") and parent_of(folder).rpartition("/")[2] == "worktrees":
            pointers.setdefault(parent_of(parent_of(folder)), []).append(entry)
        if name.endswith(".lock"):
            while folder and folder not in held:
                folder = parent_of(folder)
            if folder in held:
                plan.notes.append(
                    "%s is a lock of git's: git is at work, or was cut off. It is copied, and git "
                    "refuses some work until a person takes it away" % show(entry.rel)
                )
    for store in sorted(set(pointers) - held):
        for entry in pointers[store]:
            words = read_small(join(top, entry.rel)).strip(b"\r\n")
            if words and pointed(words, parent_of(entry.rel))[1] is not None:
                plan.problems.append(
                    "%s names the old folder, and the repository it belongs to is not one that "
                    "this tool can read" % show(entry.rel)
                )
    for store in plan.stores:
        for entry in pointers.get(store, []):
            words = read_small(join(top, entry.rel)).strip(b"\r\n")
            leads, anew = pointed(words, parent_of(entry.rel))
            if anew is not None:
                plan.rewrites[entry.rel] = anew + b"\n"
            if entry.rel.endswith("/commondir"):
                if not inside(leads, top):
                    plan.problems.append("%s points outside the folder" % show(entry.rel))
                continue
            place, there = os.path.dirname(leads), os.path.lexists(leads)
            plan.linked.append({"repository": store, "path": place, "inside": inside(place, top), "exists": there})
            if not inside(leads, top) and there:
                plan.problems.append(
                    "%s is a linked worktree outside the folder, of the repository in it. It would go on "
                    "using the old folder, and break when that is set aside. Move it into the folder first, with "
                    "git worktree move, which keeps every file in it" % show(place)
                )
            elif not there:
                plan.notes.append(
                    "A linked worktree that is gone is still listed, at %s; the listing is "
                    "copied as it is" % show(place)
                )
        prefix = store + "/" if store else ""
        rel = prefix + "objects/info/alternates"
        if rel in tree.entries and tree.entries[rel].kind == "file":
            lines, moved = read_small(join(top, rel)).split(b"\n"), False
            for number, words in enumerate(lines):
                if not words or words.startswith(b"#"):
                    continue
                if words.startswith(b'"'):
                    plan.problems.append("%s names a folder in quotes, which this tool does not read" % show(rel))
                    continue
                leads, anew = pointed(words, prefix + "objects")
                if anew is not None:
                    lines[number], moved = anew, True
                elif not inside(leads, top) and not words.startswith(b"/"):
                    plan.problems.append("%s borrows objects by a relative path that leaves the folder" % show(rel))
                elif not inside(leads, top):
                    plan.notes.append(
                        "%s borrows objects from %s, outside the folder; the copy goes on doing so"
                        % (show(rel), show(leads))
                    )
            if moved:
                plan.rewrites[rel] = b"\n".join(lines)
        for name in ("config", "config.worktree"):
            rel = prefix + name
            if rel not in tree.entries:
                continue
            code, out, _ = git([], "config", "--file", join(top, rel), "-z", "--list")
            if code:  # What stands before the broken line is given, and nothing after it.
                plan.problems.append("git cannot read %s to its end, so what it leads to is not known" % show(rel))
            for item in out.split("\0"):
                key, _, value = item.partition("\n")
                if key == "core.worktree":
                    leads, anew = pointed(os.fsencode(value), store)
                    if value.startswith("/") or anew is not None or not inside(leads, top):
                        plan.problems.append(
                            "%s sets core.worktree to a path that a copy would share with the old folder" % show(rel)
                        )
                elif re.search(re.escape(top) + r"(/|$)", value) or leads_into(value, top):
                    plan.notes.append(
                        "The git setting %s in %s names the old folder; it is copied as it is" % (show(key), show(rel))
                    )
    return plan


def git_facts(top: str, plan: GitPlan) -> dict[tuple[str, str], dict[str, Any]]:
    """What git itself says of each repository and working folder, with the folder's own path taken out,
    so that two copies can be compared."""
    own_path = re.compile(re.escape(top) + r"(?![^/\s\0'\":])")

    def neutral(text: str) -> str:
        return scrub(own_path.sub("<folder>", text))

    def of_store(store: str) -> tuple[tuple[str, str], dict[str, Any]]:
        where = ["--git-dir=" + join(top, store)]
        facts: dict[str, Any] = {}
        facts["branches, tags and other refs"] = git(
            where, "for-each-ref", "--format=%(refname) %(objectname) %(symref)"
        )[:2]
        facts["the current commit"] = git(where, "rev-parse", "--verify", "-q", "HEAD")[:2]
        code, _, _ = git(where, "rev-parse", "--verify", "-q", "refs/stash")
        facts["stashes"] = (
            git(where, "log", "-g", "-z", "--format=%H %gs", "refs/stash", "--")[:2] if code == 0 else None
        )
        code, out, err = git(where, "fsck", "--full", "--no-progress", "--no-dangling")
        facts["git fsck"] = (code, sorted(neutral(out + err).splitlines()))
        return ("store", store), facts

    def of_work(work: str) -> tuple[tuple[str, str], dict[str, Any]]:
        where = ["-C", join(top, work)]
        facts: dict[str, Any] = {}
        code, out, err = git(where, "rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir")
        facts["the repository it uses"] = (code, neutral(out))
        facts["the current commit"] = git(where, "rev-parse", "--verify", "-q", "HEAD")[:2]
        code, out, err = git(
            where,
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
            "--ignored=matching",
            "--ignore-submodules=dirty",
            settings=filters_off(where),
        )
        facts["git status"] = (code, neutral(out), neutral(err))
        return ("work", work), facts

    count = max(2, min(8, os.cpu_count() or 2))
    with concurrent.futures.ThreadPoolExecutor(count) as pool:
        jobs = [pool.submit(of_store, s) for s in plan.stores] + [pool.submit(of_work, w) for w in plan.works]
        return dict(job.result() for job in jobs)


# ---------------------------------------------------------------- What stops a copy


def memory_needed(tree: Tree) -> int:
    """What copy and set-aside hold in memory at most: a figure for each entry and one for each character
    of its path, a fifth above what 408,004 entries were measured at. What git itself needs is not in it."""
    return len(tree.entries) * ENTRY_MEMORY_BYTES + 6 * sum(map(len, tree.entries))


def find_problems(tree: Tree, plan: GitPlan, allow_owner: bool) -> list[str]:
    """Every reason a copy of this folder is refused, in plain words. `measure` prints the same list."""
    problems: list[str] = []
    need, free = memory_needed(tree), free_memory()
    if need + MEMORY_MARGIN_BYTES > free:
        problems.append(
            "There is not enough memory: %s need about %s, with %s kept free beside it, and %s is free"
            % (
                many(len(tree.entries), "entry", "entries"),
                size_words(need),
                size_words(MEMORY_MARGIN_BYTES),
                size_words(free),
            )
        )
    for rel in tree.unreadable:
        problems.append("%s cannot be read by this user" % (show(rel) if rel else "The folder"))
    for rel in tree.mounts:
        problems.append("Another disk or folder is mounted at %s" % show(rel))
    groups = set(os.getgroups()) | {os.getegid()}
    others = [e.rel for e in tree.entries.values() if e.uid != os.geteuid() or e.gid not in groups]
    if others and not allow_owner:
        problems.append(
            "%s to another user or group, and a copy cannot keep that; --allow-owner-change copies "
            "them as yours. The first is %s"
            % (many(len(others), "entry belongs", "entries belong"), show(min(others)) or "the folder")
        )
    return problems + plan.problems


def links_to_mind(tree: Tree) -> tuple[list[str], list[str]]:
    """Links that are copied exactly, and that lead somewhere else, or nowhere, from the new place."""
    old, leaving = list[str](), list[str]()
    for entry in tree.of("link"):
        link = cast("str", entry.link)  # A link's entry has where it leads
        if link.startswith("/"):
            if inside(os.path.normpath(link), tree.top):
                old.append(entry.rel)
        elif not inside(os.path.normpath(join(join(tree.top, parent_of(entry.rel)), link)), tree.top):
            leaving.append(entry.rel)
    return sorted(old), sorted(leaving)


def say_notes(tree: Tree, plan: GitPlan, names: bool) -> None:
    special = [e for e in tree.entries.values() if e.kind not in COPIED_KINDS]
    if special:
        say(
            "Not copied, since a copy of one means nothing: %s"
            % many(len(special), "socket, fifo or device", "sockets, fifos and devices")
        )
        for kind in ("socket", "fifo", "device"):
            list_names(kind.capitalize(), sorted(e.rel for e in special if e.kind == kind), names)
    old, leaving = links_to_mind(tree)
    if old:
        say(
            "Links that name the old folder by its full path, copied exactly, so they lead there until it is set "
            "aside, and nowhere after that: %d" % len(old)
        )
        list_names("Link", old, names)
    if leaving:
        say(
            "Links that leave the folder by a relative path, copied exactly, so check where they lead: %d"
            % len(leaving)
        )
        list_names("Link", leaving, names)
    outside = tree.linked_outside()
    if outside:
        say(
            "Files that share their data with a name outside the folder (hard links), copied as files of "
            "their own: %d" % len(outside)
        )
        list_names("File", outside, names)
    for note in plan.notes:
        say("Note: %s" % note)


# ---------------------------------------------------------------- Copying


def write_all(fd: int, data: bytes) -> None:
    view = memoryview(data)
    while view:
        view = view[os.write(fd, view) :]


def copy_bytes(src: int, dst: int, size: int, progress: Progress) -> None:
    """Copies the data, and leaves the holes of a sparse file as holes."""
    at = 0
    while at < size:
        try:
            start = os.lseek(src, at, os.SEEK_DATA)
        except OSError as error:
            if error.errno == errno.ENXIO:
                break
            raise
        end = min(size, os.lseek(src, start, os.SEEK_HOLE))
        os.lseek(src, start, os.SEEK_SET)
        os.lseek(dst, start, os.SEEK_SET)
        while start < end:
            data = os.read(src, min(BLOCK, end - start))
            if not data:
                return
            write_all(dst, data)
            start += len(data)
            progress.add(len(data))
        at = end
    os.ftruncate(dst, size)


def kept_attributes(place: int | str) -> tuple[dict[str, bytes], list[str]]:
    """The extended attributes that a plain user can set: user.* and the access lists."""
    follow = isinstance(place, int)
    keep: dict[str, bytes] = {}
    try:
        names = os.listxattr(place) if follow else os.listxattr(place, follow_symlinks=False)
    except OSError as error:
        if error.errno in (errno.ENOTSUP, errno.EPERM):
            return keep, []
        raise
    lost: list[str] = []
    for name in names:
        if name.startswith(("user.", "system.posix_acl_")):
            keep[name] = os.getxattr(place, name) if follow else os.getxattr(place, name, follow_symlinks=False)
        else:
            lost.append(name)
    return keep, lost


def dress(fd: int, entry: Entry, attributes: dict[str, bytes]) -> None:
    """Gives a new file or folder its attributes, group, mode and times, in the order that keeps each. A
    disk's own default access list, or an earlier run, may have given it one that the source lacks: that
    attribute is taken off, and nothing else is ever taken away here."""
    for name in sorted(set(kept_attributes(fd)[0]) - set(attributes)):
        os.removexattr(fd, name)
    for name in sorted(attributes):
        if name.startswith("user."):
            os.setxattr(fd, name, attributes[name])
    if os.fstat(fd).st_gid != entry.gid:
        try:
            os.chown(fd, -1, entry.gid)
        except PermissionError:
            pass
    os.chmod(fd, entry.mode)
    for name in sorted(attributes):
        if not name.startswith("user."):
            os.setxattr(fd, name, attributes[name])
    os.utime(fd, ns=(entry.atime, entry.mtime))


def dress_folder(source: str, entry: Entry, path: str) -> None:
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC)
    try:
        dress(fd, entry, kept_attributes(source)[0])
    finally:
        os.close(fd)


def copy_file(source: str, entry: Entry, path: str, content: bytes | None, progress: Progress) -> None:
    src = open_quiet(source)
    try:
        if Entry(entry.rel, os.fstat(src)).identity() != entry.identity():
            raise Stopped(
                "The source changed during the copy: %s. Nothing in it was touched by this tool. "
                "Run the same command again once it is quiet" % show(entry.rel)
            )
        dst = os.open(os.path.dirname(path), os.O_TMPFILE | os.O_RDWR | os.O_CLOEXEC, 0o600)
        try:
            if content is None:
                copy_bytes(src, dst, entry.size, progress)
            else:
                write_all(dst, content)
            dress(dst, entry, kept_attributes(src)[0])
            link_new(dst, path)
        finally:
            os.close(dst)
    finally:
        os.close(src)


def hash_file(path: str, from_disk: bool) -> bytes:
    fd = open_quiet(path)
    try:
        if from_disk:
            os.posix_fadvise(fd, 0, 0, os.POSIX_FADV_DONTNEED)
        total = hashlib.sha256()
        while True:
            data = os.read(fd, BLOCK)
            if not data:
                return total.digest()
            total.update(data)
    finally:
        os.close(fd)


def expected_size(entry: Entry, plan: GitPlan) -> int:
    return len(plan.rewrites[entry.rel]) if entry.rel in plan.rewrites else entry.size


def already_there(entry: Entry, have: Entry | None, plan: GitPlan, redo: set[str]) -> bool:
    """Whether an unfinished copy holds this entry whole. Its data is still compared by hash later."""
    if have is None or entry.rel in redo or have.kind != entry.kind:
        return False
    if entry.kind == "folder":
        return True
    if entry.kind == "link":
        return have.link == entry.link and have.mtime == entry.mtime
    return (have.size, have.mode, have.mtime) == (expected_size(entry, plan), entry.mode, entry.mtime)


def move_out_of_the_way(tree: Tree, plan: GitPlan, have: Tree, redo: set[str], aside: str) -> list[str]:
    """In an unfinished copy, moves whatever is not the source's own entry beside the copy. It returns
    the names that moved; nothing is overwritten or deleted."""
    moved: list[str] = []
    shut = {e.rel: ("folder", e.mode | 0o700, e.ino) for e in have.of("folder") if e.mode & 0o700 != 0o700}
    for rel in itertools.chain.from_iterable(set_modes(have.top, shut)):
        raise Stopped("The folder %s in the copy cannot be opened for writing" % (show(rel) or "itself"))
    groups = tree.link_groups()
    leader = {name: first for first, names in groups.items() for name in names}
    for rel in sorted(have.entries):  # A folder comes before what is in it, and a group's first name first
        if not rel or rel not in have.entries:
            continue
        entry = tree.entries.get(rel)
        fits = entry is not None and entry.kind in COPIED_KINDS and already_there(entry, have.entries[rel], plan, redo)
        if fits and leader.get(rel, rel) != rel:
            first = have.entries.get(leader[rel])
            fits = first is not None and first.ino == have.entries[rel].ino
        elif fits and entry.kind != "folder" and have.entries[rel].nlink > 1 and rel not in leader:  # pyright: ignore[reportOptionalMemberAccess]  # What fits is there
            fits = False
        if fits:
            continue
        place = join(aside, rel)
        os.makedirs(os.path.dirname(place), mode=0o700, exist_ok=True)
        rename_new(join(have.top, rel), place)
        moved.append(rel)
        gone = [n for n in have.entries if inside(n, rel)] if have.entries[rel].kind == "folder" else [rel]
        for name in gone:
            have.entries.pop(name)
    return moved


def fill(tree: Tree, plan: GitPlan, target: str, have: Tree) -> tuple[int, int]:
    """Makes every entry that the copy lacks. Folders are open to this user until the end."""
    top = tree.top
    for entry in sorted(tree.of("folder"), key=lambda e: e.rel):
        if entry.rel not in have.entries:
            os.mkdir(join(target, entry.rel), 0o700)
    groups = tree.link_groups()
    followers = {name: first for first, names in groups.items() for name in names if name != first}
    files = [e for e in tree.of("file") if e.rel not in have.entries and e.rel not in followers]
    progress = Progress("Copied", sum(tree.data(e) for e in files))
    in_parallel(
        lambda e: copy_file(join(top, e.rel), e, join(target, e.rel), plan.rewrites.get(e.rel), progress),
        files,
        lambda e: e.size,
    )
    for entry in tree.of("link"):
        if entry.rel in have.entries or entry.rel in followers:
            continue
        path = join(target, entry.rel)
        os.symlink(cast("str", entry.link), path)  # A link's entry has where it leads
        os.utime(path, ns=(entry.atime, entry.mtime), follow_symlinks=False)
    for name, first in sorted(followers.items()):
        if name not in have.entries and tree.entries[name].kind in COPIED_KINDS:
            os.link(join(target, first), join(target, name), follow_symlinks=False)
    for entry in sorted(tree.of("folder"), key=lambda e: e.rel, reverse=True):
        dress_folder(join(top, entry.rel), entry, join(target, entry.rel))
    return sum(tree.data(e) for e in files), len(files)


# ---------------------------------------------------------------- Comparing


class Comparison:
    changed: list[str]
    copy: Tree

    def __init__(self) -> None:
        self.differences: list[tuple[str, str]] = []
        self.lost: list[str] = []
        self.faults: list[tuple[str, str]] = []
        self.files = self.bytes = 0
        self.lock = threading.Lock()

    def differ(self, rel: str, what: str) -> None:
        with self.lock:
            self.differences.append((rel, what))


def compare(tree: Tree, plan: GitPlan, target: str, allow_owner: bool) -> Comparison:
    """Compares the whole source with the whole copy, and then that both stood still meanwhile. Nothing
    is written to either. result.copy is the listing of the copy that the proof is for."""
    result = Comparison()
    top = tree.top
    copy = scan_still(target)
    for rel in copy.unreadable:
        result.differ(rel, "Cannot be read in the copy")
    for rel in copy.mounts:
        result.differ(rel, "Another disk is mounted here in the copy")
    pairs: list[Entry] = []
    for rel, entry in sorted(tree.entries.items()):
        have = copy.entries.get(rel)
        if entry.kind not in COPIED_KINDS:
            if have is not None:
                result.differ(rel, "Is a %s in the source, and something is there in the copy" % entry.kind)
            continue
        if have is None:
            result.differ(rel, "Missing in the copy")
            continue
        if have.kind != entry.kind:
            result.differ(rel, "Is a %s in the source and a %s in the copy" % (entry.kind, have.kind))
            continue
        if entry.kind == "link":
            if have.link != entry.link:
                result.differ(rel, "The link leads elsewhere")
        elif have.mode != entry.mode:
            result.differ(rel, "Mode %04o in the source, %04o in the copy" % (entry.mode, have.mode))
        if have.mtime != entry.mtime:
            result.differ(rel, "The time of change differs")
        if (have.uid, have.gid) != (entry.uid, entry.gid) and not allow_owner:
            result.differ(rel, "The owner or group differs")
        if entry.kind == "file":
            if have.size != expected_size(entry, plan):
                result.differ(rel, "Size %d expected, %d in the copy" % (expected_size(entry, plan), have.size))
            else:
                pairs.append(entry)
    for rel in sorted(set(copy.entries) - set(tree.entries)):
        result.differ(rel, "Only in the copy")
    ours, theirs = tree.link_groups(), copy.link_groups()
    for first in sorted(set(ours) | set(theirs)):
        names = ours.get(first, [first])
        if first in ours and tree.entries[first].kind not in COPIED_KINDS:
            continue
        if names != theirs.get(first, [first]):
            result.differ(first, "The names that share its data (hard links) differ")

    progress = Progress("Compared", sum(tree.data(e) for e in pairs))

    def check(entry: Entry) -> None:
        path = join(top, entry.rel)
        words = plan.rewrites.get(entry.rel)
        want = hash_file(path, False) if words is None else hashlib.sha256(words).digest()
        if want != hash_file(join(target, entry.rel), True):
            result.differ(entry.rel, "The content differs (SHA-256)")
        progress.add(tree.data(entry))

    def check_attributes(entry: Entry) -> None:
        ours, lost = kept_attributes(join(top, entry.rel))
        theirs, _ = kept_attributes(join(target, entry.rel))
        if ours != theirs:
            result.differ(entry.rel, "The extended attributes differ")
        if lost:
            with result.lock:
                result.lost.append(entry.rel)

    in_parallel(check, pairs, lambda e: e.size)
    result.files, result.bytes = len(pairs), sum(tree.data(e) for e in pairs)
    in_parallel(
        check_attributes,
        [e for e in tree.of(*COPIED_KINDS) if e.rel in copy.entries and copy.entries[e.rel].kind == e.kind],
        lambda e: 0,
    )
    if plan.stores or plan.works:
        both = concurrent.futures.ThreadPoolExecutor(2)
        with both:
            a, b = both.submit(git_facts, top, plan), both.submit(git_facts, target, plan)
            ours, theirs = a.result(), b.result()
        for place in sorted(ours):
            for what in ours[place]:
                if ours[place][what] != theirs[place][what]:
                    result.differ(place[1], "What git says differs: %s" % what)
            fault = ours[place].get("git fsck") or ours[place].get("git status")
            if fault[0] != 0:  # pyright: ignore[reportOptionalSubscript]  # Each place has one of the two
                result.faults.append(place)
    result.changed = changed_entries(tree, scan_still(top))
    for rel in changed_entries(copy, scan_still(target)):
        result.differ(rel, "Changed in the copy while it was compared")
    result.copy = copy
    return result


def say_comparison(result: Comparison, names: bool) -> None:
    if result.lost:
        say("Extended attributes that only root can set, not copied: %s" % many(len(result.lost), "entry", "entries"))
        list_names("Entry", sorted(result.lost), names)
    for _kind, rel in result.faults:
        say(
            "Warning: git finds faults in the SOURCE at %s, and the copy has exactly the same ones"
            % (show(rel) if rel else "the folder itself")
        )
    if result.changed:
        say("The source changed while it was compared: %s" % many(len(result.changed), "entry", "entries"))
        list_names("Changed", result.changed, names)
    if result.differences:
        say("Differences: %s" % format(len(result.differences), ","))
        shown = result.differences if names else result.differences[:SHOWN]
        for rel, what in shown:
            say("  %s: %s" % (what, show(rel) if rel else "(the folder itself)"))
        if len(result.differences) > len(shown):
            say("  And %s more; --names lists them all" % format(len(result.differences) - len(shown), ","))


# ---------------------------------------------------------------- Checks that commands share


def real_folder(path: str, word: str) -> str:
    """A folder given on the command line, as its one real path."""
    if not path.startswith("/") or ".." in path.split("/"):
        raise Refused(
            "Give the %s folder by its full path, from / on and without '..'; this is not one: '%s'"
            % (word, show(path))
        )
    plain = "/" + os.path.normpath(path).lstrip("/")
    if os.path.islink(plain):
        raise Refused("%s is a link, not a folder; give the folder itself" % show(plain))
    real = os.path.join(os.path.realpath(os.path.dirname(plain)), os.path.basename(plain))
    if real != plain:
        raise Refused("%s goes through a link; give its real path, %s" % (show(plain), show(real)))
    if plain == "/":
        raise Refused("The %s folder cannot be the whole disk" % word)
    return plain


def existing_folder(path: str) -> str:
    plain = real_folder(path, "source")
    if not os.path.isdir(plain):
        raise Refused("There is no folder at %s" % show(plain))
    if inside(home_folder(), plain):
        raise Refused("%s holds the home folder; give the project's own folder" % show(plain))
    if os.path.ismount(plain):
        raise Refused("%s is a disk's own mount point, not a folder on it" % show(plain))
    return plain


def home_folder() -> str:
    return os.path.realpath(os.path.expanduser("~"))


def pair(args: argparse.Namespace) -> tuple[str, str]:
    source, target = existing_folder(args.source), real_folder(args.target, "target")
    if inside(source, target) or inside(target, source):
        raise Refused("One of the two folders is inside the other")
    check_data_disk(target)
    if not os.path.isdir(os.path.dirname(target)):
        raise Refused("There is no folder at %s" % show(os.path.dirname(target)))
    return source, target


def beside(target: str, word: str) -> str:
    return "%s/.cutover-copy-%s%s" % (os.path.dirname(target), os.path.basename(target), word)


def refuse_problems(problems: list[str], folder: str) -> None:
    if problems:
        raise Refused(
            "%s cannot be copied as it is, and nothing was changed:%s"
            % (show(folder), "".join("\n  Reason: %s" % words for words in problems))
        )


# ---------------------------------------------------------------- measure


def branch_facts(top: str, store: str) -> dict[str, Any]:
    """Branches with commits that no remote-tracking branch of this repository holds."""
    where = ["--git-dir=" + join(top, store)]
    _, out, _ = git(where, "for-each-ref", "--format=%(refname)", "refs/heads")
    ahead: dict[str, int | None] = {}
    for ref in out.splitlines():
        code, count, _ = git(where, "rev-list", "--count", ref, "--not", "--remotes", "--")
        if code != 0:
            ahead[ref[len("refs/heads/") :]] = None
        elif int(count):
            ahead[ref[len("refs/heads/") :]] = int(count)
    code, _, _ = git(where, "rev-parse", "--verify", "-q", "refs/stash")
    stashes = 0
    if code == 0:
        stashes = len(git(where, "log", "-g", "--format=%H", "refs/stash", "--")[1].split())
    tags: dict[str, int] = {}
    alone = ("--not", "--remotes", "--branches", "--")
    if git(where, "rev-list", "--max-count=1", "--tags", *alone)[1]:
        for ref in git(where, "for-each-ref", "--format=%(refname)", "refs/tags")[1].splitlines():
            code, count, _ = git(where, "rev-list", "--count", ref, *alone)
            if code == 0 and int(count):
                tags[ref[len("refs/tags/") :]] = int(count)
    remotes = git(where, "remote")[1].split("\n")
    return {
        "repository": store,
        "branches": out.count("\n"),
        "unpushed": ahead,
        "tags_alone": tags,
        "stashes": stashes,
        "remotes": [r for r in remotes if r],
    }


def work_facts(tree: Tree, plan: GitPlan, work: str) -> dict[str, Any]:
    """The state of one working folder. An ignored folder counts with every file in it. One with a split
    index is not asked, since git would write to it."""
    where = ["-C", join(tree.top, work)]
    git_folder = join(tree.top, work) + "/.git"
    if os.path.isfile(git_folder):
        words = read_small(git_folder)[len(b"gitdir:") :].strip(b" \r\n")
        git_folder = os.path.realpath(os.path.join(join(tree.top, work), os.fsdecode(words)))
    if git_folder in [join(tree.top, folder) for folder in plan.split]:
        return {
            "folder": work,
            "readable": False,
            "branch": None,
            "uncommitted": [],
            "untracked": [],
            "ignored": [],
            "ignored_files": 0,
            "detached_unpushed": 0,
        }
    code, out, _ = git(
        where,
        "status",
        "--porcelain=v2",
        "-z",
        "--branch",
        "--untracked-files=all",
        "--ignored=matching",
        "--ignore-submodules=dirty",
        settings=filters_off(where),
    )
    facts: dict[str, Any] = {
        "folder": work,
        "readable": code == 0,
        "branch": None,
        "uncommitted": [],
        "untracked": [],
        "ignored": [],
        "ignored_files": 0,
        "detached_unpushed": 0,
    }
    items = iter(out.split("\0"))
    for item in items:
        if item.startswith("# branch.head "):
            facts["branch"] = item[len("# branch.head ") :]
        elif item.startswith("1 "):
            facts["uncommitted"].append(item.split(" ", 8)[8])
        elif item.startswith("2 "):
            facts["uncommitted"].append(item.split(" ", 9)[9])
            next(items, None)
        elif item.startswith("u "):
            facts["uncommitted"].append(item.split(" ", 10)[10])
        elif item.startswith("? "):
            facts["untracked"].append(item[2:])
        elif item.startswith("! "):
            facts["ignored"].append(item[2:])
    if facts["branch"] == "(detached)":
        code, count, _ = git(where, "rev-list", "--count", "HEAD", "--not", "--remotes", "--branches", "--")
        facts["detached_unpushed"] = int(count) if code == 0 else None
    return facts


def count_ignored(tree: Tree, all_facts: list[dict[str, Any]]) -> None:
    """Counts the files below each ignored folder in one pass over the listing."""
    owner: dict[str, dict[str, Any]] = {}
    for facts in all_facts:
        base = facts["folder"] + "/" if facts["folder"] else ""
        for name in facts["ignored"]:
            owner[base + name.rstrip("/")] = facts
    for entry in tree.entries.values():
        if entry.kind == "folder":
            continue
        rel = entry.rel
        while rel:
            if rel in owner:
                owner[rel]["ignored_files"] += 1
                break
            rel = parent_of(rel)


def folder_sizes(tree: Tree) -> tuple[dict[str, int], dict[str, int]]:
    """What each folder holds on the disk, with a hard linked file counted once."""
    sizes, counts, seen = dict[str, int](), dict[str, int](), set[tuple[int, int]]()
    for entry in tree.entries.values():
        if entry.kind == "folder":
            continue
        room = tree.room(entry)
        if entry.nlink > 1:
            if (entry.dev, entry.ino) in seen:
                room = 0
            seen.add((entry.dev, entry.ino))
        rel = entry.rel
        while True:
            rel = parent_of(rel)
            sizes[rel], counts[rel] = sizes.get(rel, 0) + room, counts.get(rel, 0) + 1
            if not rel:
                break
    return sizes, counts


def topmost(names: Iterable[str]) -> list[str]:
    """Those names that are not below another of them."""
    kept: set[str] = set()
    for name in sorted(names):
        above = parent_of(name)
        while above and above not in kept:
            above = parent_of(above)
        if not above:
            kept.add(name)
    return sorted(kept)


def record_name(path: str) -> str:
    """The folder under ~/.claude/projects that Claude Code gives a working folder: each character that
    is not a letter or a digit becomes '-', counted as JavaScript counts them, so one beyond the
    basic plane becomes two."""
    out: list[str] = []
    for ch in path:
        if ch.isascii() and ch.isalnum():
            out.append(ch)
        else:
            out.append("--" if ord(ch) > 0xFFFF else "-")
    return "".join(out)


def find_records(source: str) -> tuple[str, str, list[str], list[str]]:
    """The record folders of a working folder: its own and its worktrees', and others that begin alike."""
    projects = join(home_folder(), ".claude/projects")
    own = record_name(source)
    try:
        names = sorted(n for n in os.listdir(projects) if os.path.isdir(join(projects, n)))
    except FileNotFoundError:
        names = []
    mine = [n for n in names if n == own or n.startswith(own + "--claude-worktrees-")]
    alike = [n for n in names if n.startswith(own + "-") and n not in mine]
    return projects, own, mine, alike


def include_applies(pattern: str, fold: str | None, place: str) -> bool:
    """Whether git's includeIf "gitdir:" pattern, made absolute already, covers a git folder."""
    out, at = list[str](), 0
    while at < len(pattern):
        if pattern.startswith("**/", at) and (at == 0 or pattern[at - 1] == "/"):
            out.append("(?:.*/)?")
            at += 3
        elif pattern.startswith("**", at):
            out.append(".*")
            at += 2
        elif pattern[at] == "*":
            out.append("[^/]*")
            at += 1
        elif pattern[at] == "?":
            out.append("[^/]")
            at += 1
        else:
            out.append(re.escape(pattern[at]))
            at += 1
    return re.fullmatch("".join(out), place, re.S | (re.I if fold else 0)) is not None


def git_includes(source: str, plan: GitPlan) -> list[str]:
    """The conditions of each includeIf "gitdir:" in the user's own git settings that cover a git folder
    of this folder, or name a place in it. In the new place they no longer apply. A pattern with [ ] is
    named only if it begins with the folder's path. What the include brings is not read."""
    code, out, _ = git([], "config", "--list", "--show-origin", "--name-only", "-z")
    if code:
        plan.notes.append(
            "git cannot read your own git settings, so one that leads to the folder may not be named here"
        )
    items = out.split("\0")
    places = [join(source, store) for store in plan.stores] or [source + "/.git"]
    found: set[str] = set()
    for origin, key in zip(items[::2], items[1::2], strict=False):
        match = re.fullmatch(r"includeif\.gitdir(/i)?:(.*)\.path", key, re.S)
        if not match:
            continue
        pattern = match.group(2)
        if pattern.startswith("~/"):
            full = home_folder() + pattern[1:]
        elif pattern.startswith("./"):
            full = os.path.dirname(origin.partition(":")[2]) + pattern[1:]
        elif pattern.startswith("/"):
            full = pattern
        else:
            full = "**/" + pattern
        if full.endswith("/"):
            full += "**"
        if inside(full, source) or any(include_applies(full, match.group(1), place) for place in places):
            found.add("gitdir%s:%s" % (match.group(1) or "", pattern))
    return sorted(found)


def git_settings(source: str) -> list[str]:
    """The names of the user's own git settings whose path leads to the folder, with the file each is in.
    Their values are not given."""
    _, out, _ = git([], "config", "--list", "--show-origin", "-z")  # git_includes says when git cannot read them
    items = out.split("\0")
    found: set[str] = set()
    for origin, item in zip(items[::2], items[1::2], strict=False):
        key, _, value = item.partition("\n")
        if not origin.startswith("file:") or key not in (
            "core.hookspath",
            "core.excludesfile",
            "include.path",
            "safe.directory",
        ):
            continue
        whole = (
            os.path.join(os.path.dirname(origin[5:]), value) if key == "include.path" and value[:1] != "~" else value
        )
        around = value[:-2] if key == "safe.directory" and value.endswith("/*") else None
        if leads_into(whole, source) or (around and inside(source, os.path.realpath(around))):
            found.add("%s in %s" % (key, origin[5:]))
    return sorted(found)


def files_with_path(tree: Tree) -> list[str]:
    """Files that programs start or read by the folder's full path, and that hold it: the scripts of a
    .venv, .mcp.json and Claude's settings. Only the first MiB of each is looked at."""
    words = re.compile(re.escape(os.fsencode(tree.top)) + rb"(?![A-Za-z0-9._-])")
    found: list[str] = []
    for entry in tree.of("file"):
        if re.search(r"(^|/)(\.venv/bin/[^/]+|\.mcp\.json|\.claude/settings[^/]*\.json)$", entry.rel):
            if words.search(read_small(join(tree.top, entry.rel))):
                found.append(entry.rel)
    return sorted(found)


def claude_entry(source: str) -> str:
    """Whether ~/.claude.json has an entry for the folder or one in it: 'yes', 'no', or why not known."""
    try:
        with open(home_folder() + "/.claude.json", encoding="utf-8", errors="surrogateescape") as src:
            projects = json.load(src).get("projects", {})
        return "yes" if any(inside(name, source) for name in projects) else "no"
    except FileNotFoundError:
        return "no such file"
    except (OSError, ValueError, AttributeError, TypeError):
        return "not known, it cannot be read"


def codex_entry(source: str) -> str:
    """The same for ~/.codex/config.toml."""
    projects: dict[str, Any]
    try:
        with open(home_folder() + "/.codex/config.toml", "rb") as src:
            projects = tomllib.load(src).get("projects", {})
        return "yes" if any(inside(name, source) for name in projects) else "no"
    except FileNotFoundError:
        return "no such file"
    except (OSError, ValueError, AttributeError, TypeError):
        return "not known, it cannot be read"


def codex_sessions_in(source: str) -> str:
    """Whether the first line of any of Codex's session files names the folder as where it began."""
    words = re.compile(
        rb'"cwd"\s*:\s*'
        + re.escape(json.dumps(source, ensure_ascii=False).encode("utf-8", "surrogateescape")[:-1])
        + rb'["/]'
    )
    unread = False
    for top in ("sessions", "archived_sessions"):
        for folder, _, names in os.walk(home_folder() + "/.codex/" + top):
            for name in names:
                if not name.endswith(".jsonl"):
                    continue
                try:
                    with open(join(folder, name), "rb") as src:
                        if words.search(src.readline(4 * BLOCK)):
                            return "yes"
                except OSError:
                    unread = True
    return "not known, some cannot be read" if unread else "no"


def command_measure(args: argparse.Namespace) -> int:
    source = existing_folder(args.source)
    tree = scan_still(source)
    plan = plan_git(tree)
    sizes, counts = folder_sizes(tree)
    git_folders = topmost(plan.stores)
    built = topmost(
        [
            e.rel
            for e in tree.of("folder")
            if e.rel.rpartition("/")[2] in BUILD_NAMES and not any(inside(e.rel, g) for g in git_folders if g)
        ]
    )
    built.sort(key=lambda n: -sizes.get(n, 0))
    taken = [n for n in built + git_folders if n]
    floor = max(100 << 20, sizes.get("", 0) // 20)
    large = [n for n in sizes if n and sizes[n] >= floor and not any(inside(n, t) or inside(t, n) for t in taken)]
    large = sorted(topmost(large), key=lambda n: -sizes[n])
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        stores = list(pool.map(functools.partial(branch_facts, source), plan.stores))
        works = list(pool.map(functools.partial(work_facts, tree, plan), plan.works))
    count_ignored(tree, works)
    users, hidden = programs_using(source)
    projects, _own, mine, alike = find_records(source)
    records: list[dict[str, Any]] = []
    for name in mine:
        held = scan_still(join(projects, name))
        records.append({"name": name, "files": len(held.of("file")), "bytes": sum(e.size for e in held.of("file"))})
    kinds = {kind: len(tree.of(kind)) for kind in ("file", "folder", "link", "socket", "fifo", "device")}
    problems = find_problems(tree, plan, False)
    includes, git_paths, holding = git_includes(source, plan), git_settings(source), files_with_path(tree)
    claude, codex, codex_sessions = claude_entry(source), codex_entry(source), codex_sessions_in(source)
    old_links, leaving = links_to_mind(tree)

    def sized(names: list[str]) -> list[dict[str, Any]]:
        return [{"folder": n, "bytes": sizes.get(n, 0), "files": counts.get(n, 0)} for n in names]

    if args.json:
        trim: Callable[[list[str]], object] = (lambda names: names) if args.names else len
        print(
            json.dumps(
                {
                    "from": source,
                    "bytes": sum(e.size for e in tree.of("file")),
                    "bytes_on_disk": sizes.get("", 0),
                    "entries": kinds,
                    "git_folders": sized(git_folders),
                    "build_folders": sized(built),
                    "large_folders": sized(large),
                    "repositories": stores,
                    "linked_worktrees": plan.linked,
                    "working_folders": [
                        dict(
                            w,
                            uncommitted=trim(w["uncommitted"]),
                            untracked=trim(w["untracked"]),
                            ignored=trim(w["ignored"]),
                        )
                        for w in works
                    ],
                    "in_use_by": [{"pid": p, "name": n, "how": h} for p, n, h in users],
                    "programs_not_looked_at": [{"pid": p, "name": n, "whose": w} for p, n, w in hidden],
                    "claude_records": records,
                    "claude_records_alike": alike,
                    "links_to_old_folder": trim(old_links),
                    "links_leaving": trim(leaving),
                    "hard_linked_outside": trim(tree.linked_outside()),
                    "git_settings": git_paths,
                    "files_with_the_path": holding,
                    "git_includes": includes,
                    "claude_settings_entry": claude,
                    "codex_settings_entry": codex,
                    "codex_sessions": codex_sessions,
                    "memory_needed": memory_needed(tree),
                    "memory_free": free_memory(),
                    "stops_a_copy": problems,
                    "notes": plan.notes,
                },
                indent=1,
            )
        )
        return 0

    say("Folder: %s" % show(source))
    say(
        "Size: %s on disk, in %s and %s"
        % (size_words(sizes.get("", 0)), many(kinds["file"], "file"), many(kinds["folder"], "folder"))
    )

    def say_sized(label: str, folders: list[str]) -> None:
        for facts in sized(folders):
            say(
                "%s: %s in %s, at %s"
                % (
                    label,
                    size_words(facts["bytes"]),
                    many(facts["files"], "file"),
                    show(facts["folder"]) or "the folder itself",
                )
            )

    say_sized("Git data", git_folders)
    say_sized("Build folder", built if args.names else built[:10])
    if len(built) > 10 and not args.names:
        say("And %s; --names lists them all" % many(len(built) - 10, "smaller build folder"))
    say_sized("Other large folder", large[:10])
    for facts in stores:
        say(
            "Repository: %s, with %s"
            % (show(facts["repository"]) or "the folder itself", many(facts["branches"], "branch", "branches"))
        )
        if not facts["remotes"]:
            say("  It has no remote, so nothing in it is pushed")
        say("  Branches with commits that no remote-tracking branch holds: %d" % len(facts["unpushed"]))
        shown = sorted(facts["unpushed"].items())
        for name, count in shown if args.names else shown[:SHOWN]:
            say("    Branch %s: %s" % (show(name), "cannot be read" if count is None else many(count, "commit")))
        if len(shown) > SHOWN and not args.names:
            say("    And %d more; --names lists them all" % (len(shown) - SHOWN))
        say("  Tags that alone hold commits, on no branch and no remote-tracking branch: %d" % len(facts["tags_alone"]))
        tags = sorted(facts["tags_alone"].items())
        for name, count in tags if args.names else tags[:SHOWN]:
            say("    Tag %s: %s" % (show(name), many(count, "commit")))
        if len(tags) > SHOWN and not args.names:
            say("    And %d more; --names lists them all" % (len(tags) - SHOWN))
        say("  Stashes: %d" % facts["stashes"])
    for facts in works:
        name = show(facts["folder"]) or "the folder itself"
        if not facts["readable"]:
            say("Working folder: %s, which git cannot read, or not without a write to it" % name)
            continue
        say("Working folder: %s, on %s" % (name, show(facts["branch"] or "no branch")))
        say(
            "  Uncommitted: %d; untracked: %d; ignored: %s"
            % (len(facts["uncommitted"]), len(facts["untracked"]), many(facts["ignored_files"], "file"))
        )
        if facts["detached_unpushed"]:
            say("  Commits on no branch at all: %d" % facts["detached_unpushed"])
        if args.names:
            for label, key in (("Uncommitted", "uncommitted"), ("Untracked", "untracked"), ("Ignored", "ignored")):
                for one in facts[key]:
                    say("    %s: %s" % (label, show(one)))
    for one in plan.linked:
        say(
            "Linked worktree: %s, %s"
            % (
                show(one["path"]),
                "gone from the disk"
                if not one["exists"]
                else "in the folder"
                if one["inside"]
                else "OUTSIDE the folder",
            )
        )
    say("In use by: %s" % (many(len(users), "program") if users else "no program that this user can look at"))
    for pid, name, how in users:
        say("  Process %d (%s): %s" % (pid, show(name), how))
    say_hidden(hidden, args.names)
    say("Claude records: %s" % many(len(records), "folder"))
    for one in records:
        say("  Records %s: %s in %s" % (one["name"], size_words(one["bytes"]), many(one["files"], "file")))
    for name in alike:
        say("  Records that only begin alike, and claude-records leaves: %s" % name)
    say("Settings outside the folder that go by its path, which nothing here moves:")
    say("  Conditional includes in your git settings that apply to the old folder: %d" % len(includes))
    for name in includes:
        say("    Include: %s" % show(name))
    say("  Other paths in your git settings that lead to the old folder: %d" % len(git_paths))
    for name in git_paths:
        say("    Setting: %s" % show(name))
    say("  Claude's settings, ~/.claude.json, have an entry for it: %s" % claude)
    say("  Codex's settings, ~/.codex/config.toml, have an entry for it: %s" % codex)
    say("  Codex's sessions, in ~/.codex, have one that began in it: %s" % codex_sessions)
    say("Scripts and settings in the folder that hold its full path, and are copied as they are: %d" % len(holding))
    list_names("File", holding, args.names)
    say(
        "Memory: copy and set-aside need about %s for %s; %s is free now"
        % (size_words(memory_needed(tree)), many(len(tree.entries), "entry", "entries"), size_words(free_memory()))
    )
    say_notes(tree, plan, args.names)
    say("Stops a copy: %s" % (many(len(problems), "reason") if problems else "nothing found"))
    for words in problems:
        say("  Reason: %s" % words)
    return 0


# ---------------------------------------------------------------- copy


def check_room(tree: Tree, have: Tree, folder: str, margin_bytes: int) -> int:
    seen, need, count = set[tuple[int, int]](), 0, 0
    for entry in tree.of("file", "folder", "link"):
        if entry.rel in have.entries:
            continue
        count += 1
        if entry.kind != "folder" and entry.nlink > 1:
            if (entry.dev, entry.ino) in seen:
                continue
            seen.add((entry.dev, entry.ino))
        need += tree.room(entry)
    margin = max(margin_bytes, int(need * MARGIN_SHARE))
    free, free_names = free_space(folder)
    if need + margin > free:
        raise Refused(
            "There is not enough room at %s: the copy needs %s, with %s kept free beside it, and "
            "%s is free" % (show(folder), size_words(need), size_words(margin), size_words(free))
        )
    if free_names and count + 1000 > free_names:
        raise Refused(
            "The disk at %s can hold %s more files and folders, and the copy needs %s"
            % (show(folder), format(free_names, ","), format(count, ","))
        )
    return need


def command_copy(args: argparse.Namespace) -> int:
    began = time.monotonic()
    source, target = pair(args)
    lock = lock_folder(os.path.dirname(target))
    try:
        return copy_locked(args, source, target, began)
    finally:
        os.close(lock)


def copy_locked(args: argparse.Namespace, source: str, target: str, began: float) -> int:
    marker_path = beside(target, ".json")
    marker = read_record(marker_path, "copy")
    exists = os.path.lexists(target)
    here = os.lstat(source)
    if marker is not None and marker["source"] != source:
        raise Refused("The copy at %s was begun from another folder, %s" % (show(target), show(marker["source"])))
    if marker is not None and marker["source_ino"] != here.st_ino:
        raise Refused(
            "The copy at %s was begun from another folder that was at the same path, %s" % (show(target), show(source))
        )
    if exists and marker is None:
        raise Refused("%s is there already, and this tool did not begin it" % show(target))
    if exists and not stat.S_ISDIR(os.lstat(target).st_mode):
        raise Refused("%s is not a folder" % show(target))

    tree = scan_still(source)
    plan = plan_git(tree, target)
    refuse_problems(find_problems(tree, plan, args.allow_owner_change), source)
    hidden = refuse_busy(source)
    have = Tree(target)
    if exists:
        refuse_busy(target)
        have = scan_still(target)
        if have.unreadable or have.mounts:
            raise Refused("The copy at %s holds what this user cannot read, or another disk" % show(target))
        if marker["state"] == "proven" and marker["fingerprint"] != fingerprint(have):  # pyright: ignore[reportOptionalSubscript]  # Without one, refused above
            raise Refused(
                "The copy at %s was finished and proven, and has been changed since, so it may hold new work. "
                "It is left alone. To copy again, rename it first, or give another folder" % show(target)
            )
    redo = set(marker["redo"]) if marker else set[str]()
    kept = Tree(target)
    kept.entries = {
        rel: e
        for rel, e in have.entries.items()
        if rel in tree.entries and already_there(tree.entries[rel], e, plan, redo)
    }
    check_room(tree, kept, os.path.dirname(target), MARGIN_BYTES)

    say("From: %s" % show(source))
    say("To: %s" % show(target))
    say_hidden(hidden, args.names)
    if args.allow_owner_change:
        others = sorted(e.rel for e in tree.entries.values() if (e.uid, e.gid) != (os.geteuid(), os.getegid()))
        say("Entries of another owner or group, which may not be kept in the copy: %d" % len(others))
        list_names("Entry", others, args.names)
    marker = {
        "tool": "cutover-copy",
        "kind": "copy",
        "version": VERSION,
        "state": "unfinished",
        "source": source,
        "source_ino": here.st_ino,
        "target": target,
        "redo": sorted(redo),
        "fingerprint": None,
        "allow_owner_change": args.allow_owner_change,
    }
    write_record(marker_path, marker)
    if exists:
        aside = fresh(beside(target, ".in-the-way"))
        moved = move_out_of_the_way(tree, plan, have, redo, aside)
        say("Goes on from an earlier run: %s there already" % many(len(have.entries), "entry", "entries"))
        if moved:
            say("What did not match the source was moved, not deleted, to %s: %d" % (show(aside), len(moved)))
            list_names("Moved", moved, args.names)
    size, count = fill(tree, plan, target, have)
    os.sync()
    copied = time.monotonic()
    say("Copied: %s in %s, in %.1f seconds" % (size_words(size), many(count, "file"), copied - began))
    if plan.rewrites:
        say("Git pointers written anew, so that the copy uses itself and not the old folder: %d" % len(plan.rewrites))
        list_names("Pointer", sorted(plan.rewrites), args.names)
    say_notes(tree, plan, args.names)

    result = compare(tree, plan, target, args.allow_owner_change)
    say_comparison(result, args.names)
    users = programs_using(source)[0]
    if users:
        say("A program began to use the source meanwhile:%s" % busy_words(users))
    visitors = programs_using(target)[0]
    if visitors:
        say("A program began to use the copy meanwhile:%s" % busy_words(visitors))
    if result.differences or result.changed or users or visitors:
        marker["redo"] = sorted(
            {rel for rel, _ in result.differences if rel in tree.entries and tree.entries[rel].kind != "folder"}
        )
        write_record(marker_path, marker)
        raise Stopped(
            "The copy is NOT proven. This tool changed nothing in the source. Run the same command "
            "again to put the copy right"
        )
    marker.update(
        state="proven", redo=[], fingerprint=fingerprint(result.copy), proven_at=time.strftime("%Y-%m-%dT%H:%M:%S%z")
    )
    write_record(marker_path, marker)
    say(
        "Compared: %s in %s by SHA-256, every mode, time and link, and %s, in %.1f seconds"
        % (
            size_words(result.bytes),
            many(result.files, "file"),
            many(len(plan.stores), "git repository", "git repositories"),
            time.monotonic() - copied,
        )
    )
    say("Proven: the copy at %s is the same as %s" % (show(target), show(source)))
    return 0


# ---------------------------------------------------------------- claude-records


def command_records(args: argparse.Namespace) -> int:
    source, target = real_folder(args.source, "source"), real_folder(args.target, "target")
    if inside(source, target) or inside(target, source):
        raise Refused("One of the two folders is inside the other")
    for path in (source, target):
        try:
            os.fsencode(path).decode("utf-8")
        except UnicodeDecodeError:
            raise Refused("%s is not a name that Claude Code's rule covers" % show(path)) from None
    marker = read_record(beside(target, ".json"), "copy") if os.path.isdir(target) else None
    if marker is None or marker["source"] != source:
        raise Refused(
            "%s is not a copy of %s made by this tool, so no session would read the records there; check "
            "both paths, and run copy first" % (show(target), show(source))
        )
    projects, own, mine, alike = find_records(source)
    new = record_name(target)
    if own == new:
        raise Refused("Claude Code gives both folders the same name for their records")
    pairs = [(name, new + name[len(own) :]) for name in mine]
    if any(len(b) > CLAUDE_NAME_LIMIT for _, b in pairs) or len(own) > CLAUDE_NAME_LIMIT:
        raise Refused(
            "A name of more than %d characters is shortened by Claude Code in a way this tool does "
            "not know" % CLAUDE_NAME_LIMIT
        )
    if "CLAUDE_CONFIG_DIR" in os.environ:
        say("Note: CLAUDE_CONFIG_DIR is set here, and this tool reads ~/.claude alone")
    for name in alike:
        say("Left, since its name only begins alike: %s" % name)
    if not pairs:
        say("No Claude records for %s, so there is nothing to copy" % show(source))
        if args.expect_none:
            return 0
        say("If that is right, give --expect-none")
        return 3
    if os.path.isdir(source):
        refuse_busy(source)
    lock = lock_folder(projects)
    try:
        return records_locked(args, projects, pairs)
    finally:
        os.close(lock)


def records_locked(args: argparse.Namespace, projects: str, pairs: list[tuple[str, str]]) -> int:
    jobs, unreadable = list[tuple[Tree, str, Tree]](), list[str]()
    for old, new in pairs:
        refuse_busy(join(projects, old))
        tree = scan_still(join(projects, old))
        unreadable += [old + "/" + rel for rel in tree.unreadable + tree.mounts]
        there = join(projects, new)
        if os.path.lexists(there) and (os.path.islink(there) or not os.path.isdir(there)):
            raise Refused("%s is there and is not a folder" % show(there))
        jobs.append((tree, there, scan_still(there) if os.path.isdir(there) else Tree(there)))
    refuse_problems(["%s cannot be read" % show(rel) for rel in unreadable], projects)
    need = sum(tree.room(e) for tree, _, have in jobs for e in tree.of("file") if e.rel not in have.entries)
    free, _ = free_space(projects)
    if need + max(RECORDS_MARGIN_BYTES, int(need * MARGIN_SHARE)) > free:
        raise Refused(
            "There is not enough room for a second copy of the records: they need %s, and %s is free"
            % (size_words(need), size_words(free))
        )
    differing, changed, files, size = list[str](), list[str](), 0, 0
    for tree, there, have in jobs:
        name = os.path.basename(there)
        blocked, fresh = set[str](), list[Entry]()
        for entry in sorted(tree.entries.values(), key=lambda e: e.rel.split("/")):
            held = have.entries.get(entry.rel)
            if parent_of(entry.rel) in blocked and entry.rel:
                blocked.add(entry.rel)
            elif entry.kind not in COPIED_KINDS:
                say("Not copied, a %s: %s" % (entry.kind, show(name + "/" + entry.rel)))
            elif held is not None and (held.kind != entry.kind or held.link != entry.link):
                differing.append(name + "/" + entry.rel)
                blocked.add(entry.rel)
            elif held is None and entry.kind == "folder":
                os.mkdir(join(there, entry.rel), 0o700)
                fresh.append(entry)
            elif held is None and entry.kind == "link":
                os.symlink(cast("str", entry.link), join(there, entry.rel))  # A link's entry has where it leads
        wanted = [e for e in tree.of("file") if e.rel not in blocked]
        missing = [e for e in wanted if e.rel not in have.entries]
        progress = Progress("Copied", sum(e.size for e in missing))
        in_parallel(
            lambda e: copy_file(join(tree.top, e.rel), e, join(there, e.rel), None, progress),  # noqa: B023  # Run before the round ends
            missing,
            lambda e: e.size,
        )
        for entry in sorted(fresh, key=lambda e: e.rel, reverse=True):
            dress_folder(join(tree.top, entry.rel), entry, join(there, entry.rel))
        os.sync()
        lock = threading.Lock()

        def check(entry: Entry) -> None:
            if hash_file(join(tree.top, entry.rel), False) != hash_file(join(there, entry.rel), True):  # noqa: B023  # Run before the round ends
                with lock:  # noqa: B023  # Run before the round ends
                    differing.append(name + "/" + entry.rel)  # noqa: B023  # Run before the round ends

        in_parallel(check, wanted, lambda e: e.size)
        changed += [os.path.basename(tree.top) + "/" + rel for rel in changed_entries(tree, scan_still(tree.top))]
        files, size = files + len(missing), size + sum(e.size for e in missing)
        say("Records: %s, now also at %s" % (os.path.basename(tree.top), name))
    say("Copied: %s in %s; the old records are left as they are" % (size_words(size), many(files, "file")))
    if differing:
        say("There already and different, so left alone: %d" % len(differing))
        list_names("Different", sorted(differing), args.names)
    if changed:
        say("Changed while they were copied, so a session may still be writing: %d" % len(changed))
        list_names("Changed", changed, args.names)
    if differing or changed:
        raise Stopped("The records are NOT all copied")
    say("Proven: every record file is the same in both places, by SHA-256")
    return 0


# ---------------------------------------------------------------- set-aside and undo


def aside_records(source: str) -> list[tuple[str, dict[str, Any]]]:
    """This tool's records of the folder set aside: [(path of the record, record)], those not undone."""
    folder, name = os.path.split(source)
    pattern = re.compile(re.escape(name) + r"-old-\d{4}-\d{2}-\d{2}\.cutover\.json")
    found: list[tuple[str, dict[str, Any]]] = []
    for item in sorted(os.listdir(folder)):
        if pattern.fullmatch(item):
            path = join(folder, item)
            record = cast("dict[str, Any]", read_record(path, "set-aside"))  # It was listed just now
            if record["source"] == source:
                found.append((path, record))
    return found


def undo_words(source: str, old: str) -> str:
    return "python3 -I %s undo --from %s --old %s" % tuple(
        shlex.quote(p) if p.isprintable() else show(p) for p in (os.path.abspath(__file__), source, old)
    )


def is_that_folder(path: str, record: dict[str, Any]) -> bool:
    try:
        info = os.lstat(path)
    except FileNotFoundError:
        return False
    return stat.S_ISDIR(info.st_mode) and info.st_ino == record["ino"]


def finish_record(path: str) -> None:
    """Keeps a record that has done its work, under a name that no command reads again."""
    rename_new(path, fresh(path + ".undone"))


@contextlib.contextmanager
def telling_where(record: dict[str, Any]) -> Generator[None]:
    """From the rename on, whatever fails is told with the place where the folder is then."""
    try:
        yield
    except (OSError, KeyboardInterrupt, MemoryError) as error:
        why = (
            "Cut off by hand"
            if isinstance(error, KeyboardInterrupt)
            else getattr(error, "strerror", None) or "A failure"
        )
        places = [p for p in (record["old"], record["source"]) if is_that_folder(p, record)]
        raise Stopped(
            "%s. The folder is now at %s, and nothing in it was deleted. Run the same command again to go "
            "on%s"
            % (
                why,
                show(places[0]) if places else "neither of its two places, so look for it",
                ""
                if places[:1] != [record["old"]]
                else ", or put it back: " + undo_words(record["source"], record["old"]),
            )
        ) from None


def late_changes(record: dict[str, Any], tree: Tree | None) -> list[str]:
    """What changed in the folder set aside since the listing that was compared, by all but modes and
    change times, which this tool moved itself. Without that listing its fingerprint tells whether, and
    the copy tells where: all but an inode, and but the size of git's pointers, is the same there."""
    try:
        after = scan(record["old"])
    except FileNotFoundError:
        return ["An entry that is gone again"]
    if fingerprint(after, Entry.lasting) == record["listing"]:
        return []
    before: dict[str, tuple[object, ...]]
    now: dict[str, tuple[object, ...]]
    if tree is not None:
        before = {rel: e.lasting() for rel, e in tree.entries.items()}
        now = {rel: e.lasting() for rel, e in after.entries.items()}
    else:

        def plain(listing: Tree) -> dict[str, tuple[object, ...]]:
            return {
                rel: (
                    e.kind,
                    e.mtime,
                    e.link,
                    None
                    if e.kind == "folder" or rel.rpartition("/")[2] in (".git", "gitdir", "commondir", "alternates")
                    else e.size,
                )
                for rel, e in listing.entries.items()
                if e.kind in COPIED_KINDS
            }

        before, now = plain(scan_still(record["target"])), plain(after)
    names = [
        show(rel) or "The folder itself" for rel in sorted(set(before) | set(now)) if before.get(rel) != now.get(rel)
    ]
    return names or ["An entry that the copy cannot tell"]


def protect(path: str, record: dict[str, Any], tree: Tree | None = None) -> int:
    """Takes write permission away from the folder set aside, and then looks at it a last time. Each mode
    is in the record already. The record says `done` only when there is nothing left to say."""
    old, source = record["old"], record["source"]
    left = sorted(
        itertools.chain.from_iterable(
            set_modes(old, {rel: (kind, mode & ~WRITE_BITS, ino) for rel, (kind, mode, ino) in record["modes"].items()})
        )
    )
    users = programs_using(old)[0]
    late = late_changes(record, tree)
    renewed = os.path.lexists(source)
    good = not (left or users or late or renewed)
    if good:
        record["state"] = "done"
        write_record(path, record)
        say("Set aside: %s, now read-only" % show(old))
    say("Modes recorded, to be put back: %s, in %s" % (format(len(record["modes"]), ","), show(path)))
    if record["shared"]:
        say("Left writable, since they share their data with a name outside the folder: %d" % len(record["shared"]))
        list_names("File", record["shared"], False)
    if record["foreign"]:
        say("Left writable, since they belong to another user: %d" % len(record["foreign"]))
        list_names("Entry", record["foreign"], False)
    if record["links"]:
        say(
            "Links in the copy that name the old folder by its full path, and lead nowhere now: %d"
            % len(record["links"])
        )
        list_names("Link", record["links"], False)
    if left:
        list_names("Could not be made read-only", left, False)
    if users:
        say("A program uses the folder set aside:%s" % busy_words(users))
    if late:
        say("Changed since the comparison, so the copy lacks it: %d" % len(late))
        for name in late[:SHOWN]:
            say("  Changed: %s" % name)
    if renewed:
        say("Something new is at the old place, so a program still writes there: %s" % show(source))
    say("Nothing was deleted. To put it back: %s" % undo_words(source, old))
    if not good:
        raise Stopped(
            "The folder is now at %s, but it is not set aside for good, for what is named above. The same "
            "command looks again; to take in what changed, put the folder back and copy again" % show(old)
        )
    return 0


def command_set_aside(args: argparse.Namespace) -> int:
    source, target = real_folder(args.source, "source"), real_folder(args.target, "target")
    folders = [os.path.dirname(source), os.path.dirname(target)]
    if not os.path.isdir(folders[0]):
        raise Refused("There is no folder at %s" % show(folders[0]))
    if not os.path.isdir(folders[1]):
        raise Refused(
            "There is no folder at %s%s"
            % (show(folders[1]), "".join(hint(r) for _, r in aside_records(source) if is_that_folder(r["old"], r)))
        )
    held = lock_folders(*folders)
    try:
        if os.path.lexists(source):
            refuse_unfinished(source, target)
        else:
            done = go_on_setting_aside(source, target)
            if done is not None:
                return done
        source, target = pair(args)
        if not os.path.isdir(target) or os.path.islink(target):
            raise Refused("There is no copy at %s" % show(target))
        return set_aside_locked(args, source, target)
    finally:
        unlock(held)


def hint(record: dict[str, Any]) -> str:
    return ". The folder itself was set aside, at %s. To put it back: %s" % (
        show(record["old"]),
        undo_words(record["source"], record["old"]),
    )


def by_hand_words(record: dict[str, Any]) -> str:
    return (
        "%s was moved back by other means than undo, so it may still be read-only, and nothing was changed. "
        "Move it to %s, then run undo: %s"
        % (show(record["source"]), show(record["old"]), undo_words(record["source"], record["old"]))
    )


def refuse_unfinished(source: str, target: str) -> None:
    """The source is there. A record that still has work to do for that place comes first."""
    for _, record in aside_records(source):
        state = record["state"]
        if is_that_folder(source, record):
            if state == "undoing":
                raise Refused(
                    "An undo of %s is not finished. Finish it first: %s"
                    % (show(source), undo_words(source, record["old"]))
                )
            if state != "begun":
                raise Refused(by_hand_words(record))
        elif is_that_folder(record["old"], record):
            if state != "done":
                raise Refused(
                    "An earlier set-aside or undo is not finished: the folder is at %s, and something new "
                    "is at %s. Move the new one away, then run this again, or undo: %s"
                    % (show(record["old"]), show(source), undo_words(source, record["old"]))
                )
            if record["target"] == target:
                raise Stopped(
                    "The folder was set aside already, and is at %s, but something new is at %s, so a "
                    "program still writes there" % (show(record["old"]), show(source))
                )


def go_on_setting_aside(source: str, target: str) -> int | None:
    """What an earlier run left when the source is gone from its place. None means: begin anew."""
    found = [(p, r) for p, r in aside_records(source) if is_that_folder(r["old"], r)]
    found = [(p, r) for p, r in found if r["state"] != "done"] or found
    if not found:
        return None
    mine = [(p, r) for p, r in found if r["target"] == target]
    if not mine:
        raise Refused(
            "%s was set aside for another copy, %s, not for %s"
            % (show(source), show(found[-1][1]["target"]), show(target))
        )
    path, record = mine[-1]
    old = record["old"]
    if record["state"] == "undoing":
        raise Refused("An undo of this was cut off. Finish that first: %s" % undo_words(source, old))
    if record["state"] == "begun":
        with telling_where(record):
            rename_new(old, source)
        say("An earlier run was cut off before its last check, so the folder was put back, and all is done again")
        return None
    try:
        check_data_disk(target)
        if not os.path.isdir(target):
            raise Refused("There is no copy at %s" % show(target))
    except Refused as error:
        raise Refused(str(error) + hint(record)) from None
    if record["state"] == "done":
        if os.path.lexists(source):
            raise Stopped(
                "The folder was set aside already, and is at %s, but something new is at %s, so a program "
                "still writes there" % (show(old), show(source))
            )
        say("Set aside already, by an earlier run: %s" % show(old))
        say("Nothing was deleted. To put it back: %s" % undo_words(source, old))
        return 0
    say("Goes on from an earlier run that did not finish")
    with telling_where(record):
        return protect(path, record)


def put_back(source: str, old: str, why: str) -> NoReturn:
    try:
        rename_new(old, source)
    except OSError as error:
        raise Stopped(
            "%s. The folder is now at %s and could not be put back at %s: %s. Nothing in it was changed or "
            "deleted by this tool" % (why, show(old), show(source), error.strerror)
        ) from None
    raise Stopped(
        "%s, so the folder was put back at once, is at %s, and nothing in it was changed by this tool"
        % (why, show(source))
    )


def last_look(tree: Tree, result: Comparison, source: str, old: str, target: str) -> None:
    """The source has its new name, and nobody can reach it by the old one. A program that still holds a
    file of it is found first; what one wrote before it let go is found by the listing after that. The
    order matters: the other way round, a last write could fall between the two."""
    users = programs_using(old)[0] + programs_using(target)[0]
    if users:
        put_back(
            source,
            old,
            "A program began to use one of the two folders at the last moment:%s\nThat one is "
            "in use" % busy_words(users),
        )
    try:
        changed = [
            "%s in the source" % (show(rel) or "The folder itself") for rel in changed_by_others(tree, scan(old))
        ]
        changed += [
            "%s in the copy" % (show(rel) or "The folder itself") for rel in changed_entries(result.copy, scan(target))
        ]
        if kept_attributes(old)[0] != kept_attributes(target)[0]:
            changed.append("The attributes of the folder itself")
    except FileNotFoundError:
        changed = ["An entry that is gone again"]
    if changed:
        more = "\n  And %d more" % (len(changed) - SHOWN) if len(changed) > SHOWN else ""
        put_back(
            source,
            old,
            "Something changed after the comparison:%s%s\nThe two are not proven the same"
            % ("".join("\n  Changed: %s" % words for words in changed[:SHOWN]), more),
        )


def set_aside_locked(args: argparse.Namespace, source: str, target: str) -> int:
    began = time.monotonic()
    marker = read_record(beside(target, ".json"), "copy")
    if marker is None or marker["source"] != source:
        raise Refused("%s is not a copy of %s made by this tool" % (show(target), show(source)))
    allow_owner = marker["allow_owner_change"]
    old = "%s-old-%s" % (source, time.strftime("%Y-%m-%d"))
    record_path = old + ".cutover.json"
    if os.path.lexists(old):
        raise Refused("%s is there already" % show(old))
    if not os.access(os.path.dirname(source), os.W_OK | os.X_OK):
        raise Refused("This user cannot rename in %s" % show(os.path.dirname(source)))
    tree = scan_still(source)
    plan = plan_git(tree, target)
    refuse_problems(find_problems(tree, plan, allow_owner), source)
    hidden = refuse_busy(source)
    refuse_busy(target)
    say_hidden(hidden, args.names)
    result = compare(tree, plan, target, allow_owner)
    say_comparison(result, args.names)
    if result.differences or result.changed:
        raise Stopped("The two folders are not the same, so nothing was set aside and nothing was changed")
    say(
        "Compared again: %s in %s by SHA-256, no difference, in %.1f seconds"
        % (size_words(result.bytes), many(result.files, "file"), time.monotonic() - began)
    )
    refuse_busy(source)
    refuse_busy(target)
    shared = set(tree.linked_outside())
    open_to_write = [e for e in tree.of("file", "folder") if e.mode & WRITE_BITS]
    for path, earlier in aside_records(source):
        if path == record_path or earlier["state"] == "begun":
            rename_new(path, fresh(path + ".unused"))
    if os.path.lexists(record_path):
        raise Refused("%s is there already" % show(record_path))
    record = {
        "tool": "cutover-copy",
        "kind": "set-aside",
        "version": VERSION,
        "state": "begun",
        "source": source,
        "old": old,
        "target": target,
        "ino": tree.entries[""].ino,
        "modes": {
            e.rel: (e.kind, e.mode, e.ino) for e in open_to_write if e.rel not in shared and e.uid == os.geteuid()
        },
        "shared": sorted(e.rel for e in open_to_write if e.rel in shared and e.uid == os.geteuid()),
        "foreign": sorted(e.rel for e in open_to_write if e.uid != os.geteuid()),
        "links": links_to_mind(tree)[0],
        "listing": fingerprint(tree, Entry.lasting),
    }
    write_record(record_path, record)
    with telling_where(record):
        rename_new(source, old)
        last_look(tree, result, source, old, target)
        record["state"] = "checked"
        write_record(record_path, record)
        return protect(record_path, record, tree)


def command_undo(args: argparse.Namespace) -> int:
    source = real_folder(args.source, "source")
    if not os.path.isdir(os.path.dirname(source)):
        raise Refused("There is no folder at %s" % show(os.path.dirname(source)))
    held = lock_folders(os.path.dirname(source))
    try:
        return undo_locked(args, source)
    finally:
        unlock(held)


def say_copy(record: dict[str, Any]) -> None:
    """What an undo leaves at the other place."""
    target = record["target"]
    try:
        marker = read_record(beside(target, ".json"), "copy")
        now = fingerprint(scan(target))
    except (OSError, Refused):
        marker = None
    if marker is None:
        say(
            "The copy at %s cannot be seen now, so look at it before work goes on: it may hold newer work"
            % show(target)
        )
    elif marker["fingerprint"] != now:  # pyright: ignore[reportPossiblyUnboundVariable]  # Set when `marker` is
        say(
            "The copy at %s has changed since it was proven, so it may hold newer work, which the folder put back "
            "does not have" % show(target)
        )
    else:
        say("The copy at %s is left as it is; work in one of the two only" % show(target))


def undo_locked(args: argparse.Namespace, source: str) -> int:
    found = [(p, r) for p, r in aside_records(source) if is_that_folder(r["old"], r) or is_that_folder(source, r)]
    if args.old is not None:
        wanted = real_folder(args.old, "old")
        found = [(p, r) for p, r in found if r["old"] == wanted]
    if not found:
        raise Refused("No folder that this tool set aside was found for %s" % show(source))
    if len(found) > 1:
        raise Refused(
            "More than one folder was set aside for %s; name one with --old:%s"
            % (show(source), "".join("\n  Folder: %s" % show(r["old"]) for _, r in found))
        )
    path, record = found[0]
    place = record["old"]
    if is_that_folder(source, record):
        if record["state"] in ("checked", "done"):
            raise Refused(by_hand_words(record))
        if record["state"] == "begun" or not record["modes"]:
            # It may be in daily use by now, so its modes are its user's own and are not touched.
            finish_record(path)
            say("In its place already: %s. Only the record was finished, and no mode was touched" % show(source))
            return 0
        place = source  # An earlier undo could not put these few modes back, and kept them in the record
    elif os.path.lexists(source):
        raise Refused("Something is at %s, so the old folder is left where it is, at %s" % (show(source), show(place)))
    with telling_where(record):
        record["state"] = "undoing"
        write_record(path, record)
        gone, failed = set_modes(place, record["modes"])
        count = len(record["modes"]) - len(gone) - len(failed)
        record["modes"] = {rel: record["modes"][rel] for rel in failed}
        write_record(path, record)  # Before the rename: from then on the folder may be in use
        if place != source:
            rename_new(place, source)
        say("Put back: %s, with %s as they were" % (show(source), many(count, "mode")))
        say_copy(record)
        if not failed:
            finish_record(path)
    if gone:
        say("Left alone, since what is there now is not what was set aside: %d" % len(gone))
        list_names("Mode not put back", gone, args.names)
    if failed:
        say("Could not be changed, so the record is kept, and undo can be run again: %d" % len(failed))
        list_names("Mode not put back", failed, args.names)
    if gone or failed:
        raise Stopped(
            "The folder is now at %s, but %s did not get its mode back"
            % (show(source), many(len(gone) + len(failed), "entry", "entries"))
        )
    return 0


# ---------------------------------------------------------------- The command line


class Parser(argparse.ArgumentParser):
    def error(self, message: str) -> NoReturn:
        raise Refused("The command line is not right: %s. Run it with --help" % message)


def parse(argv: list[str]) -> argparse.Namespace:
    parser = Parser(add_help=False, allow_abbrev=False)
    parser.add_argument("command", choices=("measure", "copy", "claude-records", "set-aside", "undo"))
    parser.add_argument("--from", dest="source", required=True)
    parser.add_argument("--to", dest="target")
    parser.add_argument("--old")
    parser.add_argument("--names", action="store_true")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--allow-owner-change", action="store_true")
    parser.add_argument("--expect-none", action="store_true")
    args = parser.parse_args(argv)
    if (args.target is not None) != (args.command in ("copy", "claude-records", "set-aside")):
        raise Refused("--to goes with copy, claude-records and set-aside, and each of them needs it")
    if args.expect_none and args.command != "claude-records":
        raise Refused("--expect-none goes with claude-records alone")
    if args.old is not None and args.command != "undo":
        raise Refused("--old goes with undo alone")
    if args.json and args.command != "measure":
        raise Refused("--json goes with measure alone")
    if args.allow_owner_change and args.command != "copy":
        raise Refused("--allow-owner-change goes with copy alone")
    return args


COMMANDS: dict[str, Callable[[argparse.Namespace], int]] = {
    "measure": command_measure,
    "copy": command_copy,
    "claude-records": command_records,
    "set-aside": command_set_aside,
    "undo": command_undo,
}


def main(argv: list[str]) -> int:
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(errors="backslashreplace")  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # A real one has it
    if not argv or "--help" in argv or "-h" in argv:
        say(__doc__.strip())  # pyright: ignore[reportOptionalMemberAccess]  # This file has its docstring
        return 0
    try:
        if running_as_root():
            raise Refused("This tool does not run as root; run it as the project's own user")
        args = parse(argv)
        return COMMANDS[args.command](args)
    except Refused as error:
        say("Refused: %s" % error)
        return 2
    except Stopped as error:
        say("Stopped: %s" % error)
        return 1
    except KeyboardInterrupt:
        say("Stopped: cut off by hand. Run the same command again to go on")
        return 1
    except OSError as error:
        name = error.filename if isinstance(error.filename, str) else ""
        say(
            "Stopped: %s%s. Nothing was deleted; once it is put right, run the same command again to go on"
            % (error.strerror or "A system call failed", ": " + show(name) if name else "")
        )
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
