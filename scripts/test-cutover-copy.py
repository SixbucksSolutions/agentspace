#!/usr/bin/env python3
"""Tests scripts/cutover-copy.py in throwaway folders, and then tests these tests.

  python3 -I scripts/test-cutover-copy.py                 Runs the tests
  python3 -I scripts/test-cutover-copy.py <test> ...      Runs those tests, by name
  python3 -I scripts/test-cutover-copy.py --broken        Breaks a throwaway copy of the tool in each of the
                                                          ways listed below, and passes only if a test fails
                                                          for every one, and none for the whole tool

RFC 2119 keywords; the capitals are load-bearing. Every path is below one temporary folder (TMPDIR moves
it), HOME is a folder in it, and no test MAY read or write the real home, ~/.claude, ~/.ssh, ~/.agentspace or
/data. The tool has no option and no variable that switches a check off: a test loads it as a module and
puts its own list of mounted disks in the place of the real one. A program that a test starts is ended by
its Popen handle, never by a process ID.
"""

import ast
import concurrent.futures
import contextlib
import fcntl
import hashlib
import importlib.util
import io
import json
import os
import re
import shutil
import socket
import stat
import struct
import subprocess
import sys
import tempfile
import time
import unittest
from typing import Any

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(HERE, "cutover-copy.py")
SECRET = "hunter2-do-not-print"


def load(path) -> Any:  # Any: the tool, whose functions the tests put others in the place of
    spec = importlib.util.spec_from_file_location("cutover_copy", path)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    was, sys.dont_write_bytecode = sys.dont_write_bytecode, True
    try:
        spec.loader.exec_module(module)
    finally:
        sys.dont_write_bytecode = was
    return module


HIDER = "hid-%d" % os.getpid()


class MayHide(tuple[str, ...]):
    """Every program of this user may hide, but the one that this run of the tests starts. An sftp-server of
    somebody's connection to the host hides, and the tool rightly refuses beside it."""

    def __contains__(self, name):
        return name != HIDER or tuple.__contains__(self, name)


def put_mounts(tool, lab):
    """The seam: the tool reads this list in the place of /proc/self/mountinfo, and does not mind what
    else hides on this host."""
    tool.MAY_HIDE = MayHide(tool.MAY_HIDE)
    data = os.path.join(lab, "data")
    tool.MOUNT_ROOT = data
    tool.MARGIN_BYTES = 1 << 20
    tool.read_mounts = lambda: [
        ("/", "/", "259:1", "ext4", "/dev/boot", False),
        (data + "/app-git-repo", "/", "259:9", "ext4", "/dev/disk", False),
        (data + "/boot-again", "/", "259:1", "ext4", "/dev/boot", False),
        (data + "/bound", "/some/folder", "259:9", "ext4", "/dev/disk", False),
        (data + "/memory", "/", "0:40", "tmpfs", "tmpfs", False),
        (data + "/locked", "/", "259:8", "ext4", "/dev/other", True),
    ]


def photo(top, exact=False):
    """A listing made without the tool: type, mode, time, content or link target, and hard link group.
    With `exact`, also the change time and inode, which no program can set back."""
    top, found, groups = os.fsencode(top), {}, {}
    todo = [b""]
    while todo:
        rel = todo.pop()
        path = os.path.join(top, rel) if rel else top
        info = os.lstat(path)
        what = None
        if stat.S_ISREG(info.st_mode):
            with open(path, "rb") as src:
                what = hashlib.file_digest(src, "sha256").hexdigest()  # In pieces, since one of them has 10 GiB
        elif stat.S_ISLNK(info.st_mode):
            what = os.readlink(path)
        elif stat.S_ISDIR(info.st_mode):
            todo.extend(os.path.join(rel, name) if rel else name for name in os.listdir(path))
        found[rel] = [stat.S_IFMT(info.st_mode), stat.S_IMODE(info.st_mode), info.st_mtime_ns, what]
        if exact:
            found[rel] += [info.st_ctime_ns, info.st_ino]
        if not stat.S_ISDIR(info.st_mode) and info.st_nlink > 1:
            groups.setdefault(info.st_ino, []).append(rel)
    for names in groups.values():
        for rel in names if len(names) > 1 else ():
            found[rel].append(tuple(sorted(names)))
    return found


class Lab(unittest.TestCase):
    def setUp(self):
        self.lab = os.path.realpath(tempfile.mkdtemp(prefix="cutover-test-"))
        self.addCleanup(self.clear)
        self.home = self.path("home")
        self.disk = self.path("data/app-git-repo")
        for folder in (self.home, self.disk):
            os.makedirs(folder)
        saved = dict(os.environ)
        self.addCleanup(lambda: (os.environ.clear(), os.environ.update(saved)))
        for name in list(os.environ):
            if name.startswith(("GIT_", "XDG_", "CLAUDE")):
                del os.environ[name]
        os.environ["HOME"] = self.home
        with open(self.home + "/.gitconfig", "w") as out:
            out.write("[user]\n\tname = Test\n\temail = test@example.invalid\n[init]\n\tdefaultBranch = main\n")
        self.source, self.target = self.home + "/app", self.disk + "/app"
        self.tool = load(TOOL)
        put_mounts(self.tool, self.lab)
        self.assertTrue(self.tool.home_folder().startswith(self.lab + "/"), "HOME is not the throwaway one")

    def clear(self):
        for folder, _, _ in os.walk(self.lab):
            os.chmod(folder, 0o700)
        shutil.rmtree(self.lab)

    def path(self, rel):
        return os.path.join(self.lab, rel)

    def write(self, rel, data=b"text\n", mode=None, top=None):
        path = os.path.join(os.fsencode(top or self.source), os.fsencode(rel))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as out:
            out.write(data)
        if mode is not None:
            os.chmod(path, mode)
        return path

    def git(self, *args, at=None, ok=True):
        done = subprocess.run(["git", "-C", at or self.source, *args], capture_output=True, stdin=subprocess.DEVNULL)
        if ok:
            self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout

    def run_tool(self, *args, code=0, plain=True):
        out = io.StringIO()
        out.reconfigure = lambda **_: None  # pyright: ignore[reportAttributeAccessIssue]  # The tool calls it
        with contextlib.redirect_stdout(out):
            got = self.tool.main(list(args))
        text = out.getvalue()
        self.assertEqual(got, code, text)
        if plain:
            for line in text.splitlines():
                self.assertRegex(line, r"^\s*[A-Z]", "A line a person reads starts with a capital")
        self.assertNotIn(SECRET, text)
        return text

    def copy(self, *more, code=0, moves=False):
        """Runs `copy`, and shows that the source is untouched to the last change time."""
        before = photo(self.source, exact=True)
        text = self.run_tool("copy", "--from", self.source, "--to", self.target, *more, code=code)
        if not moves:
            self.assertEqual(before, photo(self.source, exact=True), "The source was changed")
        return text

    def set_aside(self, code=0):
        return self.run_tool("set-aside", "--from", self.source, "--to", self.target, code=code)

    def undo(self, code=0, *more):
        return self.run_tool("undo", "--from", self.source, *more, code=code)

    def assert_same(self, pointers=()):
        """The copy equals the source by this file's own listing, but for git's pointers."""
        ours, theirs = photo(self.source), photo(self.target)
        self.assertEqual(sorted(ours), sorted(theirs))
        for rel in ours:
            if os.fsdecode(rel) in pointers:
                self.assertNotEqual(ours[rel][3], theirs[rel][3])
                ours[rel][3] = theirs[rel][3] = None
            self.assertEqual(ours[rel], theirs[rel], rel)

    def make_repo(self):
        """A repository with all that is easily lost."""
        os.makedirs(self.source)
        self.git("init", "-q")
        self.write("README.md", b"one\n")
        self.write(".gitignore", b"target/\n*.log\n.env\n")
        self.write("src/main.rs", b"fn main() {}\n")
        self.git("add", "-A")
        self.git("commit", "-qm", "First")
        origin = self.path("origin.git")
        subprocess.run(["git", "init", "-q", "--bare", origin], check=True)
        self.git("remote", "add", "origin", origin)
        self.git("push", "-q", "origin", "main")
        self.git("fetch", "-q")
        self.git("checkout", "-qb", "never-pushed")
        self.write("only-here.txt", b"unpushed\n")
        self.git("add", "-A")
        self.git("commit", "-qm", "Only here")
        self.git("checkout", "-q", "main")
        self.write("README.md", b"stashed\n")
        self.git("stash", "push", "-qm", "Kept")
        self.write("README.md", b"not committed\n")
        self.write("new file.txt", b"untracked\n")
        self.write(".env", SECRET.encode() + b"\n", 0o600)
        self.write("target/debug/app.bin", os.urandom(300000))
        self.write("run.log", b"ignored\n")


class Copying(Lab):
    def test_a_repository_whole(self):
        self.make_repo()
        text = self.copy()
        self.assertIn("Proven:", text)
        self.assert_same()
        for args in (
            ("stash", "list"),
            ("for-each-ref",),
            ("status", "--porcelain", "--ignored"),
            ("log", "--all", "--format=%H"),
            ("reflog", "--all", "--format=%H %gs"),
        ):
            self.assertEqual(self.git(*args), self.git(*args, at=self.target), args)
        self.assertIn(b"never-pushed", self.git("branch", at=self.target))
        self.assertIn(b"target/", self.git("status", "--porcelain", "--ignored", at=self.target))
        with open(self.target + "/.env") as src:
            self.assertEqual(src.read(), SECRET + "\n")

    def test_odd_names(self):
        for name in (
            b"with space",
            b"new\nline",
            b"not-utf8-\xff\xfe",
            b"tab\t",
            b"-rf",
            b"star*?[x]",
            "\u00e9\U0001f600".encode(),
            b"back\\slash",
            b"quote'\"",
            b"dir \xff/in\nside",
        ):
            self.write(name, b"held by " + name)
        self.copy()
        self.assert_same()
        self.set_aside()
        self.undo()
        self.assert_same()

    def test_links(self):
        outside = self.write("outside.txt", b"outside\n", top=self.home)
        os.makedirs(self.home + "/elsewhere")
        self.write("elsewhere/big", b"must not be copied", top=self.home)
        self.write("a/real.txt")
        os.symlink(outside, self.source + "/to-outside")
        os.symlink("../elsewhere", self.source + "/to-folder-outside")
        os.symlink("nowhere", self.source + "/dangling")
        os.symlink("a/real.txt", self.source + "/inner")
        os.symlink("a", self.source + "/inner-folder")
        os.symlink(self.source + "/a/real.txt", self.source + "/by-full-path")
        os.symlink(b"bad\xff\n", os.fsencode(self.source) + b"/odd")
        text = self.copy()
        self.assert_same()
        self.assertTrue(os.path.islink(self.target + "/to-folder-outside"))
        self.assertIn("until it is set aside, and nowhere after that: 1", text)
        self.assertIn("lead nowhere now: 1\n  Link: by-full-path\n", self.set_aside())
        self.undo()
        self.assertIn("Link: by-full-path", text)
        self.assertIn("Link: to-folder-outside", text)

    def test_hard_links_empty_folders_modes_attributes_and_holes(self):
        self.write("one", b"shared")
        os.link(self.source + "/one", self.source + "/two")
        os.makedirs(self.source + "/deep")
        os.link(self.source + "/one", self.source + "/deep/three")
        self.write("free", b"also outside")
        os.link(self.source + "/free", self.home + "/free-outside")
        os.makedirs(self.source + "/empty/inner")
        self.write("closed/file", b"read only", 0o400)
        self.write("script", b"#!/bin/sh\n", 0o755)
        self.write("sticky", b"x", 0o4711)
        os.setxattr(self.source + "/one", "user.note", b"kept")
        os.setxattr(self.source + "/closed", "user.folder", b"kept too")
        with open(self.source + "/holes", "wb") as out:
            out.seek(50 << 20)
            out.write(b"end")
            out.truncate(60 << 20)
        os.utime(self.source + "/script", ns=(1, 1700000000 * 10**9 + 7))
        os.chmod(self.source + "/closed", 0o555)
        os.chmod(self.source + "/empty", 0o1770)
        text = self.copy()
        theirs, ours = photo(self.target), photo(self.source)
        self.assertEqual(ours.pop(b"free")[:4], theirs.pop(b"free")[:4])
        self.assertEqual(ours, theirs)
        self.assertIn("hard links", text)
        self.assertIn("File: free", text)
        self.assertEqual(os.stat(self.target + "/two").st_nlink, 3)
        self.assertEqual(os.getxattr(self.target + "/deep/three", "user.note"), b"kept")
        self.assertEqual(os.getxattr(self.target + "/closed", "user.folder"), b"kept too")
        self.assertLess(os.stat(self.target + "/holes").st_blocks * 512, 5 << 20)

    def test_an_access_list(self):
        path = os.fsdecode(self.write("shared", b"x", 0o600))
        entries = ((1, 6, 0xFFFFFFFF), (2, 6, 12345), (4, 0, 0xFFFFFFFF), (16, 6, 0xFFFFFFFF), (32, 0, 0xFFFFFFFF))
        acl = struct.pack("<I", 2) + b"".join(struct.pack("<HHI", *e) for e in entries)
        try:
            os.setxattr(path, "system.posix_acl_access", acl)
        except OSError:
            self.skipTest("This file system has no access lists")
        self.copy()
        self.assert_same()
        self.assertEqual(os.getxattr(self.target + "/shared", "system.posix_acl_access"), acl)
        self.set_aside()
        self.undo()
        self.assertEqual(os.getxattr(path, "system.posix_acl_access"), acl)

    def test_files_of_another_user(self):
        self.write("file")
        real, os.geteuid = os.geteuid, lambda: 54321
        self.addCleanup(setattr, os, "geteuid", real)
        self.assertIn("belong to another user", self.copy(code=2))
        self.assertIn("another owner or group", self.copy("--allow-owner-change"))

    def test_a_lost_attribute_and_a_broken_hard_link_are_found(self):
        self.write("one", b"shared")
        os.link(self.source + "/one", self.source + "/two")
        self.write("noted")
        os.setxattr(self.source + "/noted", "user.note", b"kept")
        self.copy()
        os.setxattr(self.target + "/noted", "user.note", b"other")
        os.rename(self.target + "/two", self.path("gone"))
        shutil.copy2(self.path("gone"), self.target + "/two")
        text = self.set_aside(code=1)
        self.assertIn("The extended attributes differ: noted", text)
        self.assertIn("(hard links) differ: one", text)
        self.assertTrue(os.path.isdir(self.source))

    def test_sockets_and_fifos_are_named(self):
        self.write("file")
        os.mkfifo(self.source + "/pipe")
        held = socket.socket(socket.AF_UNIX)
        self.addCleanup(held.close)
        here = os.open(self.source, os.O_RDONLY)
        held.bind("/proc/self/fd/%d/sock" % here)
        os.close(here)
        text = self.copy()
        self.assertIn("Fifo: pipe", text)
        self.assertIn("Socket: sock", text)
        self.assertEqual(sorted(os.listdir(self.target)), ["file"])

    def test_a_file_changed_after_it_was_copied(self):
        self.write("a", b"before")
        self.write("b", b"other")
        real = self.tool.fill

        def fill(*args):
            done = real(*args)
            self.write("a", b"after!")
            return done

        self.tool.fill = fill
        text = self.copy(code=1, moves=True)
        self.assertIn("This tool changed nothing in the source", text)
        self.assertNotIn("is as it was", text)
        self.assertIn("Changed: a", text)
        self.assertIn("NOT proven", text)
        self.tool.fill = real
        self.copy()
        self.assert_same()

    def test_a_file_changed_after_it_was_compared(self):
        """Nothing but the last look at the source can see this one."""
        self.make_repo()
        real = self.tool.git_facts

        def git_facts(top, plan):
            facts = real(top, plan)
            if top == self.source:
                self.write("target/debug/app.bin", b"built again")
            return facts

        self.tool.git_facts = git_facts
        text = self.copy(code=1, moves=True)
        self.assertIn("Changed: target/debug/app.bin", text)
        self.assertNotIn("Proven:", text)

    def test_cut_off_and_resumed(self):
        for number in range(300):
            self.write("many/%03d" % number, os.urandom(20000))
        self.write("big", os.urandom(5 << 20))
        driver = self.path("driver.py")
        with open(driver, "w") as out:
            out.write(
                "import importlib.util, sys, time\nsys.dont_write_bytecode = True\n"
                "spec = importlib.util.spec_from_file_location('tests', sys.argv[1])\n"
                "tests = importlib.util.module_from_spec(spec); spec.loader.exec_module(tests)\n"
                "tool = tests.load(sys.argv[2]); tests.put_mounts(tool, sys.argv[3])\n"
                "real, seen = tool.copy_file, []\n"
                "def slow(*args):\n"
                "    if len(seen) > 100:\n"
                "        print('READY', flush=True); time.sleep(600)\n"
                "    seen.append(1); real(*args)\n"
                "tool.copy_file = slow\n"
                "tool.main(['copy', '--from', sys.argv[4], '--to', sys.argv[5]])\n"
            )
        before = photo(self.source, exact=True)
        child = subprocess.Popen(
            [sys.executable, "-I", driver, os.path.abspath(__file__), TOOL, self.lab, self.source, self.target],
            cwd="/",
            stdout=subprocess.PIPE,
        )
        assert child.stdout
        try:
            for line in child.stdout:
                if line == b"READY\n":
                    break
            else:
                self.fail("The copy ended before it could be cut off")
        finally:
            child.kill()
            child.wait()
            child.stdout.close()
        self.assertEqual(before, photo(self.source, exact=True))
        there = photo(self.target, exact=True)
        files = [rel for rel in there if there[rel][3]]
        self.assertTrue(50 < len(files) < 301, len(files))
        for rel in files:
            self.assertEqual(there[rel][:4], before[rel][:4], "A half-made file has a name")
        text = self.copy()
        self.assertIn("Goes on from an earlier run", text)
        self.assert_same()
        after = photo(self.target, exact=True)
        for rel in files:
            self.assertEqual(there[rel], after[rel], "A whole file was copied again")

    def test_a_flipped_byte_is_found_and_put_right(self):
        self.write("fine", b"fine")
        self.write("deep/data", b"A" * 100000)
        real = self.tool.fill

        def flip():
            path = self.target + "/deep/data"
            was = os.stat(path)
            with open(path, "r+b") as out:
                out.seek(77777)
                out.write(b"B")
            os.utime(path, ns=(was.st_atime_ns, was.st_mtime_ns))

        def fill(*args):
            done = real(*args)
            flip()
            return done

        self.tool.fill = fill
        text = self.copy(code=1)
        self.assertIn("The content differs (SHA-256): deep/data", text)
        self.assertNotIn("Proven:", text)
        self.tool.fill = real
        text = self.copy()
        self.assertIn("Moved: deep/data", text)
        self.assert_same()
        flip()
        self.assertIn("The content differs (SHA-256): deep/data", self.set_aside(code=1))
        self.assertTrue(os.path.isdir(self.source))

    def test_no_room(self):
        self.write("big", b"x" * (3 << 20))
        self.tool.free_space = lambda folder: (3 << 20, 10**6)
        self.assertIn("not enough room", self.copy(code=2))
        self.assertEqual(os.listdir(self.disk), [])
        self.tool.free_space = lambda folder: (1 << 30, 5)
        self.assertIn("more files and folders", self.copy(code=2))
        self.assertEqual(os.listdir(self.disk), [])

    def test_the_disk_fills_on_the_way(self):
        for number in range(20):
            self.write("f%02d" % number, os.urandom(50000))
        real, left = self.tool.write_all, [10]

        def write_all(fd, data):
            left[0] -= 1
            if left[0] < 0:
                raise OSError(28, "No space left on device")
            real(fd, data)

        self.tool.write_all = write_all
        text = self.copy(code=1)
        self.assertIn("No space left on device", text)
        self.assertNotIn("Proven:", text)
        self.tool.write_all = real
        self.copy()
        self.assert_same()

    def test_a_busy_source(self):
        self.write("sub/file", b"x" * 5000)
        start: dict[str, Any]  # Any: what Popen takes
        for words, start in (
            ("its working folder", dict(cwd=self.source + "/sub")),
            ("an open file", dict(cwd="/", stdin=open(self.source + "/sub/file", "rb"))),
        ):
            child = subprocess.Popen(["sleep", "600"], **start)
            try:
                text = self.copy(code=2)
                self.assertIn("Process %d (sleep): %s" % (child.pid, words), text)
                self.assertFalse(os.path.lexists(self.target))
                self.assertIsNone(child.poll(), "The tool ended a program")
            finally:
                child.kill()
                child.wait()
                if start.get("stdin"):
                    start["stdin"].close()
        self.copy()
        child = subprocess.Popen(["sleep", "600"], cwd=self.source)
        try:
            self.assertIn("in use", self.set_aside(code=2))
            self.assertTrue(os.path.isdir(self.source))
        finally:
            child.kill()
            child.wait()

    def test_a_program_of_ours_that_hides(self):
        self.write("file")
        code = (
            "import ctypes,time\nc=ctypes.CDLL(None)\nc.prctl(15,b'%s',0,0,0)\nc.prctl(4,0,0,0,0)\n"
            "print('READY',flush=True)\ntime.sleep(600)" % HIDER
        )
        child = subprocess.Popen([sys.executable, "-I", "-c", code], cwd="/", stdout=subprocess.PIPE)
        assert child.stdout
        try:
            child.stdout.readline()
            words = "Process %d (%s): it cannot be looked at, and is yours" % (child.pid, HIDER)
            self.assertIn(words, self.copy(code=2))
            self.assertIn(words, self.run_tool("measure", "--from", self.source))
            self.assertIsNone(child.poll())
            self.tool.MAY_HIDE = (HIDER,) + self.tool.MAY_HIDE
            self.tool.MAY_HIDE = MayHide(self.tool.MAY_HIDE)
            text = self.copy("--names")
            self.assertIn("Program: %s, yours" % HIDER, text)
        finally:
            child.kill()
            child.wait()
            child.stdout.close()
        self.assertEqual(load(TOOL).MAY_HIDE, ("systemd", "(sd-pam)", "sshd-session"))

    def test_a_mapped_file_counts_as_use(self):
        self.write("lib", b"x" * 5000)
        code = (
            "import mmap,sys,time\nf=open(sys.argv[1],'rb')\nm=mmap.mmap(f.fileno(),0,prot=mmap.PROT_READ)\n"
            "f.close()\nprint('READY',flush=True)\ntime.sleep(600)"
        )
        child = subprocess.Popen(
            [sys.executable, "-I", "-c", code, self.source + "/lib"], cwd="/", stdout=subprocess.PIPE
        )
        assert child.stdout
        try:
            child.stdout.readline()
            self.assertRegex(self.copy(code=2), "a file in its memory|an open file")
        finally:
            child.kill()
            child.wait()
            child.stdout.close()

    def test_the_target_must_be_a_data_disk(self):
        self.write("file")
        for place, words in (
            ("data/nothing-mounted/app", "No data disk is mounted"),
            ("home/other", "No data disk is mounted"),
            ("data/app-git-repo", "never at its top"),
            ("data/boot-again/app", "on the boot disk"),
            ("data/bound/app", "not a whole disk"),
            ("data/memory/app", "not a whole disk"),
            ("data/locked/app", "read-only"),
        ):
            os.makedirs(os.path.dirname(self.path(place)), exist_ok=True)
            self.target = self.path(place)
            self.assertIn(words, self.copy(code=2), place)
        self.assertEqual(os.listdir(self.disk), [])

    def test_the_real_mount_list_is_read(self):
        mounts = load(TOOL).read_mounts()
        self.assertIn("/", [m[0] for m in mounts])

    def test_what_is_there_already_is_left(self):
        self.write("file", b"mine")
        self.write("theirs", b"other work", top=self.target)
        before = photo(self.target, exact=True)
        self.assertIn("did not begin it", self.copy(code=2))
        self.assertEqual(before, photo(self.target, exact=True))

    def test_a_proven_copy_with_new_work_is_left(self):
        self.write("file", b"mine")
        self.copy()
        self.write("file", b"new work", top=self.target)
        before = photo(self.target, exact=True)
        self.assertIn("may hold new work", self.copy(code=2))
        self.assertEqual(before, photo(self.target, exact=True))
        self.assertIn("not the same", self.set_aside(code=1))

    def test_a_proven_copy_is_brought_up_to_date(self):
        self.write("same", b"same")
        self.write("file", b"first")
        self.write("dropped/file", b"was here")
        self.copy()
        self.write("file", b"second")
        self.write("later", b"new")
        shutil.rmtree(self.source + "/dropped")
        self.assertIn("not the same", self.set_aside(code=1))
        text = self.copy()
        self.assertIn("Moved: dropped", text)
        self.assert_same()
        aside = [n for n in os.listdir(self.disk) if ".in-the-way-" in n]
        self.assertEqual(len(aside), 1)
        with open(os.path.join(self.disk, aside[0], "dropped/file")) as src:
            self.assertEqual(src.read(), "was here")

    def test_the_copy_changed_after_it_was_hashed(self):
        """The size and the time of change are set back, so only the change time and a second look tell."""
        self.make_repo()
        real = self.tool.git_facts

        def git_facts(top, plan):
            if top == self.target:
                path = top + "/README.md"
                was = os.stat(path)
                with open(path, "r+b") as out:
                    out.write(b"NOT")
                os.utime(path, ns=(was.st_atime_ns, was.st_mtime_ns))
            return real(top, plan)

        self.tool.git_facts = git_facts
        text = self.copy(code=1)
        self.assertIn("Changed in the copy while it was compared: README.md", text)
        self.assertNotIn("Proven:", text)
        self.tool.git_facts = real
        self.copy()
        self.assert_same()
        self.tool.git_facts = git_facts
        self.assertIn("Changed in the copy", self.set_aside(code=1))
        self.assertTrue(os.path.isdir(self.source))

    def test_the_proof_is_of_the_listing_that_was_compared(self):
        self.write("file", b"mine")
        real, seen = self.tool.programs_using, []

        def programs_using(folder):
            seen.append(folder)
            if len(seen) == 2:  # The first look after the comparison
                self.write("file", b"work", top=self.target)
            return real(folder)

        self.tool.programs_using = programs_using
        self.copy()
        self.tool.programs_using = real
        self.assertIn("may hold new work", self.copy(code=2))

    def test_a_program_begins_to_use_the_copy(self):
        self.make_repo()
        real, held = self.tool.git_facts, []

        def git_facts(top, plan):
            if top == self.target:
                held.append(subprocess.Popen(["sleep", "600"], cwd=self.target))
            return real(top, plan)

        self.tool.git_facts = git_facts
        try:
            text = self.copy(code=1)
            self.assertIn("began to use the copy meanwhile", text)
            self.assertNotIn("Proven:", text)
        finally:
            for child in held:
                child.kill()
                child.wait()

    def test_what_the_source_lacks_is_taken_off_the_copy(self):
        self.write("sub/file")
        os.setxattr(self.source + "/sub", "user.note", b"soon gone")
        self.copy()
        os.removexattr(self.source + "/sub", "user.note")
        self.copy()
        self.assertEqual(os.listxattr(self.target + "/sub"), [])

    def test_a_default_access_list_on_the_disk(self):
        self.write("sub/file")
        entries = ((1, 7, 0xFFFFFFFF), (2, 7, 12345), (4, 5, 0xFFFFFFFF), (16, 7, 0xFFFFFFFF), (32, 5, 0xFFFFFFFF))
        acl = struct.pack("<I", 2) + b"".join(struct.pack("<HHI", *e) for e in entries)
        try:
            os.setxattr(self.disk, "system.posix_acl_default", acl)
        except OSError:
            self.skipTest("This file system has no access lists")
        self.copy()
        self.assert_same()
        for rel in ("", "/sub", "/sub/file"):
            self.assertEqual(os.listxattr(self.target + rel), [])

    def test_a_file_that_is_all_hole_takes_no_room(self):
        with open(self.write("disk.img", b""), "r+b") as out:
            out.truncate(10 << 30)
        self.write("small", b"x" * 1000)
        self.tool.free_space = lambda folder: (1 << 30, 10**6)
        real = self.tool.hash_file  # Ten GiB of nothing need not be read twice here
        self.tool.hash_file = lambda path, *more: b"" if path.endswith("disk.img") else real(path, *more)
        text = self.copy()
        self.assertIn("Copied: 1000 bytes in 2 files", text)
        self.assertEqual(os.stat(self.target + "/disk.img").st_size, 10 << 30)

    def test_too_little_memory(self):
        self.write("file")
        self.tool.free_memory = lambda: 400 << 20
        self.assertIn("not enough memory: 2 entries need about", self.copy(code=2))
        text = self.run_tool("measure", "--from", self.source)
        self.assertRegex(text, r"Memory: copy and set-aside need about .* for 2 entries; 400.0 MiB is free now")
        self.assertIn("Reason: There is not enough memory", text)
        self.tool.free_memory = lambda: 600 << 20
        self.copy()

    def test_the_real_memory_is_read(self):
        self.assertGreater(load(TOOL).free_memory(), 1 << 20)

    def test_another_source_cannot_take_over_a_copy(self):
        self.write("file")
        self.copy()
        self.write("file", top=self.home + "/other")
        first, self.source = self.source, self.home + "/other"
        self.assertIn("begun from another folder, " + first, self.copy(code=2))
        self.source = first
        os.rename(first, self.path("moved"))
        self.write("file")
        self.assertIn("another folder that was at the same path, " + first, self.copy(code=2))

    def test_an_unreadable_file_and_root_are_refused(self):
        self.write("closed", b"x", 0o000)
        text = self.run_tool("copy", "--from", self.source, "--to", self.target, code=2)
        self.assertIn("closed cannot be read", text)
        os.chmod(self.source + "/closed", 0o600)
        self.tool.running_as_root = lambda: True
        self.assertIn("does not run as root", self.copy(code=2))
        self.assertEqual(os.listdir(self.disk), [])

    def test_folders_that_make_no_sense(self):
        self.write("file")
        os.symlink(self.source, self.home + "/alias")
        for source, words in (
            (self.home, "holds the home folder"),
            (self.home + "/alias", "is a link"),
            (self.home + "/none", "There is no folder"),
        ):
            self.assertIn(words, self.run_tool("copy", "--from", source, "--to", self.target, code=2))
        self.assertIn(
            "inside the other", self.run_tool("copy", "--from", self.source, "--to", self.source + "/in", code=2)
        )
        for path in ("", "app", "./app", self.home + "/x/../app"):
            for words in (("--from", path, "--to", self.target), ("--from", self.source, "--to", path)):
                self.assertIn("by its full path", self.run_tool("copy", *words, code=2))
        self.assertIn("command line is not right", self.run_tool("copy", "--from", self.source, "--force", code=2))


class Git(Lab):
    def test_worktrees_in_the_folder_use_the_copy(self):
        self.make_repo()
        inner = self.source + "/.claude/worktrees/one"
        self.git("worktree", "add", "-q", "-b", "wt-one", inner)
        self.git("worktree", "add", "-q", "--detach", self.source + "/.claude/worktrees/two")
        self.write(".claude/worktrees/one/draft", b"not committed")
        self.git("status", at=inner)
        text = self.copy()
        self.assertIn("Git pointers written anew", text)
        pointers = [
            ".claude/worktrees/one/.git",
            ".claude/worktrees/two/.git",
            ".git/worktrees/one/gitdir",
            ".git/worktrees/two/gitdir",
        ]
        self.assert_same(pointers)
        before = photo(self.source, exact=True)
        new = self.target + "/.claude/worktrees/one"
        self.git("add", "-A", at=new)
        self.git("commit", "-qm", "In the copy", at=new)
        self.git("worktree", "prune", "--expire", "now", at=self.target)
        self.assertEqual(before, photo(self.source, exact=True), "Git in the copy wrote to the source")
        self.assertIn(b"In the copy", self.git("log", "-1", "--format=%s", "wt-one", at=self.target))
        listed = self.git("worktree", "list", "--porcelain", at=self.target).decode()
        self.assertEqual(listed.count("worktree " + self.target), 3)
        self.assertNotIn(self.source, listed)

    def test_worktrees_set_aside(self):
        self.make_repo()
        self.git("worktree", "add", "-q", "-b", "wt-one", self.source + "/.claude/worktrees/one")
        self.copy()
        self.set_aside()
        self.assertIn(
            b"wt-one", self.git("status", "--branch", "--porcelain", at=self.target + "/.claude/worktrees/one")
        )
        self.git("fsck", at=self.target)

    def test_ties_to_the_outside_are_refused(self):
        self.make_repo()
        outside = self.home + "/wt outside"
        self.git("worktree", "add", "-q", "-b", "wt-out", outside)
        self.write("wt outside/.env", b"ignored, and easily lost", top=self.home)
        text = self.copy(code=2)
        self.assertIn("a linked worktree outside the folder", text)
        self.assertIn("wt outside", text)
        self.assertIn("git worktree move", text)
        self.assertNotIn("worktree remove", text, "That deletes ignored files")
        main, self.source = self.source, outside
        self.assertIn("worktree of a repository outside", self.copy(code=2))
        self.source = main
        self.assertEqual(os.listdir(self.disk), [])
        shutil.rmtree(outside)
        self.assertIn("A linked worktree that is gone", self.copy())
        self.assert_same()

    def test_the_advice_for_a_worktree_outside_works(self):
        self.make_repo()
        outside = self.home + "/wt"
        self.git("worktree", "add", "-q", "-b", "wt-out", outside)
        self.write("wt/.env", b"ignored", top=self.home)
        self.git("worktree", "move", outside, self.source + "/wt")
        self.copy()
        with open(self.target + "/wt/.env") as src:
            self.assertEqual(src.read(), "ignored")

    def commit_in_the_copy(self, rel):
        """Works in a worktree of the copy, and shows that the source does not notice."""
        before = photo(self.source, exact=True)
        self.write(rel + "/more", b"x", top=self.target)
        self.git("add", "-A", at=self.target + "/" + rel)
        self.git("commit", "-qm", "In the copy", at=self.target + "/" + rel)
        self.git("worktree", "prune", "--expire", "now", at=self.target)
        self.git("fsck", at=self.target)
        self.assertEqual(before, photo(self.source, exact=True), "Git in the copy wrote to the source")
        self.assertNotIn(os.fsencode(self.source + "/"), self.git("worktree", "list", "--porcelain", at=self.target))

    def test_pointers_that_name_the_folder_in_another_way(self):
        self.make_repo()
        os.symlink(self.home, self.path("alias"))
        name = os.path.basename(self.home)
        for number, form in enumerate(
            (
                self.home + "//app/",
                self.home + "/../" + name + "/app/",
                self.path("alias") + "/app/./",
                self.home + "/app/.git/../",
            )
        ):
            rel = "wt%d" % number
            self.git("worktree", "add", "-q", "-b", rel, self.source + "/" + rel)
            self.write(rel + "/.git", b"gitdir: " + os.fsencode(form + ".git/worktrees/" + rel) + b"\n")
            self.write(".git/worktrees/%s/gitdir" % rel, os.fsencode(form + rel + "/.git") + b"\n")
        self.git("clone", "-q", "--shared", self.source, self.source + "/target/clone")
        self.write("target/clone/.git/objects/info/alternates", os.fsencode(self.home + "//app/.git/objects") + b"\n")
        self.copy()
        for number in range(4):
            self.commit_in_the_copy("wt%d" % number)
        with open(self.target + "/target/clone/.git/objects/info/alternates") as src:
            self.assertEqual(src.read(), self.target + "/.git/objects\n")

    def test_a_relative_pointer_that_leaves_and_comes_back(self):
        self.make_repo()
        self.git("worktree", "add", "-q", "-b", "wt", self.source + "/wt")
        self.write("wt/.git", b"gitdir: ../../app/.git/worktrees/wt\n")
        self.target = self.disk + "/renamed"
        self.copy()
        self.commit_in_the_copy("wt")

    def test_a_repository_whose_objects_are_a_link(self):
        self.make_repo()
        self.git("worktree", "add", "-q", "-b", "wt", self.source + "/wt")
        os.rename(self.source + "/.git/objects", self.source + "/target/objects")
        os.symlink(self.source + "/target/objects", self.source + "/.git/objects")
        self.assertIn(".git/objects is a link in git's own data", self.copy(code=2))
        os.rename(self.source + "/.git/objects", self.path("link"))
        os.symlink("../target/objects", self.source + "/.git/objects")
        self.copy()
        self.commit_in_the_copy("wt")

    def test_a_pointer_of_a_repository_that_cannot_be_read(self):
        self.make_repo()
        self.git("worktree", "add", "-q", "-b", "wt", self.source + "/wt")
        self.write("half/worktrees/one/gitdir", os.fsencode(self.source + "/wt/.git\n"))
        self.assertIn("half/worktrees/one/gitdir names the old folder", self.copy(code=2))

    def test_lock_files_are_named(self):
        self.make_repo()
        self.write(".git/index.lock", b"")
        self.write("Cargo.lock", b"not git's")
        text = self.copy()
        self.assertIn(".git/index.lock is a lock of git's", text)
        self.assertNotIn("Cargo.lock", text)
        self.assertIn(".git/index.lock is a lock of git's", self.run_tool("measure", "--from", self.source))

    def test_measure_runs_no_program_of_a_submodule(self):
        self.make_repo()
        library, trace = self.path("library"), self.path("ran")
        subprocess.run(["git", "clone", "-q", self.path("origin.git"), library], check=True)
        self.git("-c", "protocol.file.allow=always", "submodule", "add", "-q", library, "lib")
        lib = self.source + "/lib"
        self.git("config", "filter.big.clean", "touch '%s'; cat" % trace, at=lib)
        self.write("lib/.gitattributes", b"*.md filter=big\n")
        os.utime(lib + "/README.md", (1, 1))
        self.run_tool("measure", "--from", self.source)
        self.copy()
        self.assertFalse(os.path.exists(trace))
        self.git("status", at=lib)
        self.assertTrue(os.path.exists(trace), "The filter would not have run in any case")

    def test_a_split_index(self):
        self.make_repo()
        self.git("worktree", "add", "-q", "-b", "wt", self.source + "/wt")
        for at in (self.source, self.source + "/wt"):
            self.git("update-index", "--split-index", at=at)
        shared = [os.path.join(b, f) for b, _, fs in os.walk(self.source + "/.git") for f in fs if "sharedindex." in f]
        self.assertEqual(len(shared), 2)
        for path in shared:
            os.utime(path, (1000000000, 1000000000))
        text = self.copy(code=2)
        self.assertEqual(text.count("git update-index --no-split-index"), 2)
        before = photo(self.source, exact=True)
        self.assertIn("one half of a split index", self.run_tool("measure", "--from", self.source))
        self.assertEqual(before, photo(self.source, exact=True), "Measure wrote to the source")
        for at in (self.source, self.source + "/wt"):
            self.git("update-index", "--no-split-index", at=at)
        self.assertTrue(os.path.exists(shared[0]), "Git leaves the file, so its being there means nothing")
        self.copy()

    def test_no_signature_is_checked(self):
        self.make_repo()
        trace = self.path("ran")
        tree, head = (self.git("rev-parse", what).decode().strip() for what in ("HEAD^{tree}", "HEAD"))
        body = (
            "tree %s\nparent %s\nparent %s\nauthor T <t@example.invalid> 1 +0000\ncommitter T <t@example.invalid> 1 "
            "+0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n x\n -----END PGP SIGNATURE-----\n\nSigned\n"
            % (tree, head, head)
        )
        done = subprocess.run(
            ["git", "-C", self.source, "hash-object", "-t", "commit", "-w", "--stdin"],
            input=body.encode(),
            capture_output=True,
            check=True,
        )
        self.git("stash", "store", "-m", "Signed", done.stdout.decode().strip())
        program = os.fsdecode(self.write("gpg", b"#!/bin/sh\ntouch '%s'\n" % trace.encode(), 0o755, top=self.home))
        self.git("config", "log.showSignature", "true")
        self.git("config", "gpg.program", program)
        self.copy()
        self.run_tool("measure", "--from", self.source)
        self.assertFalse(os.path.exists(trace))
        self.git("log", "-g", "refs/stash")
        self.assertTrue(os.path.exists(trace), "The program would not have run in any case")

    def test_borrowed_objects_follow_the_copy(self):
        self.make_repo()
        subprocess.run(["git", "clone", "-q", "--shared", self.source, self.source + "/target/clone"], check=True)
        self.copy()
        with open(self.target + "/target/clone/.git/objects/info/alternates") as src:
            self.assertEqual(src.read(), self.target + "/.git/objects\n")
        self.set_aside()
        self.git("fsck", at=self.target + "/target/clone")

    def test_no_program_of_the_repository_runs(self):
        self.make_repo()
        trace = self.path("ran")
        self.write("README.md", b"one\n")  # As committed, with another time, so git has to read it
        for key in ("filter.big.clean", "core.fsmonitor"):
            self.git("config", key, "touch '%s'; cat" % trace)
        self.git("config", "filter.big.required", "true")
        self.write(".gitattributes", b"*.md filter=big\n")
        for name in ("post-index-change", "reference-transaction"):
            self.write(".git/hooks/" + name, b"#!/bin/sh\ntouch '%s'\n" % trace.encode(), 0o755)
        os.utime(self.source + "/README.md", (1, 1))
        self.copy()
        self.run_tool("measure", "--from", self.source)
        self.assertFalse(os.path.exists(trace))
        self.git("status")
        self.assertTrue(os.path.exists(trace), "The filter would not have run in any case")

    def test_a_stale_index_is_not_refreshed(self):
        self.make_repo()
        os.utime(self.source + "/src/main.rs", (1000000000, 1000000000))
        self.copy()
        self.assert_same()

    def test_a_fault_in_the_source_is_said(self):
        self.make_repo()
        commit = self.git("rev-parse", "never-pushed^{tree}").decode().strip()
        path = self.source + "/.git/objects/%s/%s" % (commit[:2], commit[2:])
        os.rename(path, self.path("lost-object"))
        text = self.copy()
        self.assertIn("Warning: git finds faults in the SOURCE", text)
        self.assertIn("Proven:", text)

    def test_submodules_and_bare_repositories(self):
        self.make_repo()
        library = self.path("library")
        subprocess.run(["git", "clone", "-q", self.path("origin.git"), library], check=True)
        self.git("-c", "protocol.file.allow=always", "submodule", "add", "-q", library, "lib")
        subprocess.run(["git", "init", "-q", "--bare", self.source + "/target/bare.git"], check=True)
        text = self.copy()
        self.assertIn("3 git repositories", text)
        self.assert_same()
        self.assertEqual(self.git("submodule", "status"), self.git("submodule", "status", at=self.target))


class SettingAside(Lab):
    def test_set_aside_and_undo(self):
        self.make_repo()
        self.write("closed/file", b"x", 0o440)
        self.write("script", b"x", 0o775)
        self.write("wide", b"x", 0o666)
        os.link(self.source + "/wide", self.home + "/wide-outside")
        self.write("shut/file", b"x", 0o600)
        os.chmod(self.source + "/shut", 0o500)
        self.copy()
        before = photo(self.source)
        text = self.set_aside()
        old = self.source + "-old-" + time.strftime("%Y-%m-%d")
        self.assertFalse(os.path.lexists(self.source))
        self.assertIn("undo --from %s --old %s" % (self.source, old), text)
        for rel, facts in photo(old).items():
            if facts[0] != stat.S_IFLNK and rel != b"wide":
                self.assertEqual(facts[1] & 0o222, 0, rel)
            self.assertEqual((facts[1] | 0o222), (before[rel][1] | 0o222))
            self.assertEqual(facts[2:], before[rel][2:])
        self.assertEqual(stat.S_IMODE(os.stat(self.home + "/wide-outside").st_mode), 0o666)
        with self.assertRaises(PermissionError):
            open(old + "/new", "w")
        self.assertIn("There is no folder", self.copy_gone())
        text = self.undo()
        self.assertIn("Put back", text)
        self.assertEqual(before, photo(self.source))
        self.assertFalse(os.path.lexists(old))
        self.set_aside()
        self.undo()
        self.assertEqual(before, photo(self.source))

    def copy_gone(self):
        return self.run_tool("copy", "--from", self.source, "--to", self.target, code=2)

    def test_the_undo_command_that_is_printed_works(self):
        self.write("a file", b"x", 0o664)
        self.copy()
        before = photo(self.source)
        text = self.set_aside()
        words = re.search(r"To put it back: (.*)", text).group(1)  # pyright: ignore[reportOptionalMemberAccess]  # With none, the test fails
        done = subprocess.run(["bash", "-c", words], cwd="/", capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(before, photo(self.source))

    def test_no_copy_or_a_foreign_copy(self):
        self.write("file")
        self.assertIn("There is no copy", self.set_aside(code=2))
        shutil.copytree(self.source, self.target)
        self.assertIn("not a copy of", self.set_aside(code=2))
        self.assertTrue(os.path.isdir(self.source))

    def test_the_source_moved_on(self):
        self.make_repo()
        self.copy()
        self.write("later", b"work after the copy")
        before = photo(self.source, exact=True)
        self.assertIn("Missing in the copy: later", self.set_aside(code=1))
        self.assertEqual(before, photo(self.source, exact=True))

    def test_cut_off_while_it_protects(self):
        for number in range(10):
            self.write("f%d" % number, b"x", 0o664)
        self.copy()
        before = photo(self.source)
        real, left = os.chmod, [4]

        def chmod(*args, **more):
            left[0] -= 1
            if left[0] < 0:
                raise KeyboardInterrupt
            return real(*args, **more)

        def cut():
            left[0] = 4
            os.chmod = chmod
            try:
                self.set_aside(code=1)
            finally:
                os.chmod = real

        cut()
        self.undo()
        self.assertEqual(before, photo(self.source))
        cut()
        self.assertIn("Goes on from an earlier run", self.set_aside())
        self.undo()
        self.assertEqual(before, photo(self.source))

    def test_a_program_at_the_last_moment_puts_it_back(self):
        self.write("file", b"x", 0o664)
        self.copy()
        before = photo(self.source)
        real = self.tool.programs_using
        self.tool.programs_using = lambda folder: (
            ([(1, "late", "its working folder")], []) if "-old-" in folder else real(folder)
        )
        self.assertIn("put back at once", self.set_aside(code=1))
        self.assertEqual(before, photo(self.source))
        self.tool.programs_using = real
        self.set_aside()

    def test_a_write_just_before_the_rename(self):
        """A program writes and is gone again after the last look, so nothing but the listing tells."""
        self.write("file", b"first", 0o664)
        self.write("other", b"x", 0o664)
        real = self.tool.rename_new
        for rel, where in (("file", "source"), ("new", "source"), ("file", "target")):
            self.copy()

            def rename_new(old, new):
                if old == self.source:
                    self.write(rel, b"last!", top=getattr(self, where))
                real(old, new)

            self.tool.rename_new = rename_new
            text = self.set_aside(code=1)
            self.assertIn("put back at once", text)
            self.assertIn("Changed: %s in the %s" % (rel, "source" if where == "source" else "copy"), text)
            with open(getattr(self, where) + "/" + rel) as src:
                self.assertEqual(src.read(), "last!")
            self.assertEqual(stat.S_IMODE(os.stat(self.source + "/other").st_mode), 0o664)
            self.assertEqual([n for n in os.listdir(self.home) if n.endswith(time.strftime("%Y-%m-%d"))], [])
            self.tool.rename_new = real

    def test_cut_off_between_the_rename_and_the_last_look(self):
        self.write("file", b"first", 0o664)
        self.copy()
        real = self.tool.last_look

        def last_look(tree, result, source, old, target):
            self.write("file", b"later", top=old)
            raise KeyboardInterrupt

        self.tool.last_look = last_look
        self.set_aside(code=1)
        self.assertFalse(os.path.lexists(self.source))
        self.tool.last_look = real
        text = self.set_aside(code=1)
        self.assertIn("the folder was put back", text)
        self.assertIn("not the same", text)
        with open(self.source + "/file") as src:
            self.assertEqual(src.read(), "later")

    def test_modes_outside_are_never_touched(self):
        """What was set aside is replaced by links, and by a file of the same name, before the undo."""
        for rel in ("link", "deep/inner/file", "swapped", "kept"):
            self.write(rel, b"x", 0o644)
        self.copy()
        self.set_aside()
        old = self.source + "-old-" + time.strftime("%Y-%m-%d")
        secret = os.fsdecode(self.write("outside/secret", b"x", 0o600, top=self.home))
        inner = os.fsdecode(self.write("outside/inner/file", b"x", 0o600, top=self.home))
        for folder in (old, old + "/deep"):
            os.chmod(folder, 0o755)
        for rel in ("link", "deep/inner", "swapped"):
            os.chmod(old + "/" + rel, 0o755)
            os.rename(old + "/" + rel, self.path("was-" + os.path.basename(rel)))
        os.symlink(secret, old + "/link")
        os.symlink(self.home + "/outside/inner", old + "/deep/inner")
        self.write("swapped", b"another", 0o600, top=old)
        text = self.undo(code=1)
        for path in (secret, inner, self.source + "/swapped"):
            self.assertEqual(stat.S_IMODE(os.stat(path).st_mode), 0o600, path)
        self.assertEqual(stat.S_IMODE(os.stat(self.source + "/kept").st_mode), 0o644)
        for rel in ("link", "deep/inner", "deep/inner/file", "swapped"):
            self.assertIn("Mode not put back: %s\n" % rel, text)

    def test_making_read_only_follows_no_link(self):
        self.write("link", b"x", 0o644)
        self.copy()
        secret = os.fsdecode(self.write("secret", b"x", 0o666, top=self.home))
        real = self.tool.last_look

        def last_look(tree, result, source, old, target):
            real(tree, result, source, old, target)
            os.rename(old + "/link", self.path("was-link"))
            os.symlink(secret, old + "/link")

        self.tool.last_look = last_look
        self.assertIn("Could not be made read-only: link", self.set_aside(code=1))
        self.assertEqual(stat.S_IMODE(os.stat(secret).st_mode), 0o666)

    def cut_while_protecting(self):
        real = self.tool.protect

        def protect(*args):
            raise KeyboardInterrupt

        self.tool.protect = protect
        self.set_aside(code=1)
        self.tool.protect = real

    def test_going_on_takes_the_lock_and_the_right_copy(self):
        self.write("file")
        self.copy()
        self.cut_while_protecting()
        fd = os.open(self.home, os.O_RDONLY)
        fcntl.flock(fd, fcntl.LOCK_EX)
        try:
            self.assertIn("Another run of this tool", self.set_aside(code=2))
        finally:
            os.close(fd)
        right, self.target = self.target, self.disk + "/another"
        self.assertIn("set aside for another copy", self.set_aside(code=2))
        self.target = right
        self.assertIn("Goes on from an earlier run", self.set_aside())

    def test_set_aside_twice_says_so(self):
        self.write("file")
        self.copy()
        self.set_aside()
        text = self.set_aside()
        self.assertIn("Set aside already", text)
        self.assertIn("To put it back: python3 -I", text)

    def test_an_undo_that_was_cut_off_is_not_done_again(self):
        self.write("file", b"x", 0o664)
        self.copy()
        self.set_aside()
        real = self.tool.finish_record

        def finish_record(path):
            raise KeyboardInterrupt

        self.tool.finish_record = finish_record
        self.undo(code=1)
        self.tool.finish_record = real
        os.chmod(self.source + "/file", 0o600)
        self.assertIn("In its place already", self.undo())
        self.assertEqual(stat.S_IMODE(os.stat(self.source + "/file").st_mode), 0o600)
        self.assertIn("No folder that this tool set aside", self.undo(code=2))

    def test_an_undo_cut_off_before_its_rename(self):
        self.write("file", b"x", 0o664)
        self.copy()
        before = photo(self.source)
        self.set_aside()
        real = self.tool.set_modes

        def set_modes(top, wanted):
            raise KeyboardInterrupt

        self.tool.set_modes = set_modes
        self.undo(code=1)
        self.tool.set_modes = real
        self.assertIn("An undo of this was cut off", self.set_aside(code=2))
        self.undo()
        self.assertEqual(before, photo(self.source))

    def test_moved_back_by_hand(self):
        self.write("file", b"x", 0o664)
        self.copy()
        self.set_aside()
        os.rename(self.source + "-old-" + time.strftime("%Y-%m-%d"), self.source)
        before = photo(self.source)
        old = self.source + "-old-" + time.strftime("%Y-%m-%d")
        text = self.undo(code=2)
        self.assertIn("moved back by other means", text)
        self.assertIn("Move it to %s, then run undo" % old, text)
        self.assertIn("then run undo", self.set_aside(code=2))
        self.assertEqual(before, photo(self.source))
        os.rename(self.source, old)
        self.undo()
        self.assertEqual(stat.S_IMODE(os.stat(self.source + "/file").st_mode), 0o664)

    def test_what_set_aside_could_not_see_or_change_is_named(self):
        self.write("theirs", b"x", 0o666)
        self.write("mine", b"x", 0o664)
        real_scan, real_using = self.tool.scan, self.tool.programs_using

        def scan(top):
            tree = real_scan(top)
            if "theirs" in tree.entries and not top.startswith(self.disk):
                tree.entries["theirs"].uid = 4242
            return tree

        self.tool.scan = scan
        self.tool.copy_file = (
            lambda real: (
                lambda source, entry, *more: (
                    setattr(entry, "uid", os.geteuid()),
                    real(source, entry, *more),
                    setattr(entry, "uid", 4242 if entry.rel == "theirs" else os.geteuid()),
                )
            )
        )(self.tool.copy_file)
        self.copy("--allow-owner-change")
        self.tool.programs_using = lambda folder: (
            real_using(folder)[0],
            [(7, "theirs-d", "another user's"), (8, "daemon", "root's"), (9, "daemon", "root's")],
        )
        text = self.set_aside()
        self.assertIn("could not be looked at, so what they use is not known: 3", text)
        self.assertIn("Program: daemon, root's (2 of them)", text)
        self.assertIn("Program: theirs-d, another user's", text)
        self.assertIn("belong to another user: 1\n  Entry: theirs\n", text)
        old = self.source + "-old-" + time.strftime("%Y-%m-%d")
        self.assertEqual(stat.S_IMODE(os.stat(old + "/theirs").st_mode), 0o666)

    def old(self):
        return self.source + "-old-" + time.strftime("%Y-%m-%d")

    def state(self):
        with open(self.old() + ".cutover.json") as src:
            return json.load(src)["state"]

    def after(self, name, act):
        """Lets something happen right after one of the tool's own steps, once."""
        real, seen = getattr(self.tool, name), []

        def step(*args, **more):
            done = real(*args, **more)
            if not seen:
                seen.append(1)
                act()
            return done

        setattr(self.tool, name, step)
        self.addCleanup(setattr, self.tool, name, real)

    def test_something_new_at_the_old_place(self):
        self.write("file", b"x", 0o664)
        self.copy()
        self.after("last_look", lambda: self.write("new", b"written by path"))
        text = self.set_aside(code=1)
        self.assertIn("Something new is at the old place", text)
        self.assertIn("The folder is now at " + self.old(), text)
        self.assertEqual(self.state(), "checked")
        self.assertIn("something new is at", self.set_aside(code=2))
        os.rename(self.source, self.path("looked-at"))
        self.assertIn("Goes on from an earlier run", self.set_aside())
        self.after("check_data_disk", lambda: self.write("new"))
        self.assertIn("something new is at", self.set_aside(code=1))
        self.assertIn("something new is at", self.set_aside(code=1))
        with open(self.source + "/new") as src:
            self.assertEqual(src.read(), "text\n")

    def test_new_work_after_the_last_look(self):
        def change():
            self.write("deep/file", b"later", top=self.old())
            self.write("new", b"later", top=self.old())
            os.rename(self.old() + "/gone", self.path("gone"))

        for cut in (False, True):
            self.write("deep/file", b"first", 0o664)
            self.write("gone")
            os.makedirs(self.source + "/.git-not", exist_ok=True)
            self.copy()
            if cut:
                self.cut_while_protecting()
                change()
            else:
                self.after("last_look", change)
            text = self.set_aside(code=1)
            for name in ("deep/file", "gone", "new"):
                self.assertIn("  Changed: %s\n" % name, text)
            self.assertNotIn("Changed: .git-not", text)
            self.assertIn("  Changed: new\n", self.set_aside(code=1), "The second run is content")
            self.assertIn("Mode not put back: gone", self.undo(code=1))
            with open(self.source + "/deep/file") as src:
                self.assertEqual(src.read(), "later")
            os.rename(self.source, self.path("done-%s" % cut))
            os.rename(self.target, self.path("copy-%s" % cut))
            os.rename(self.disk + "/.cutover-copy-app.json", self.path("record-%s" % cut))

    def test_an_entry_replaced_by_its_like(self):
        """Same size, same time: only the inode tells, and the copy cannot say where."""
        self.write("file", b"first")
        self.copy()
        self.cut_while_protecting()
        was = os.stat(self.old() + "/file")
        os.rename(self.old() + "/file", self.path("was"))
        folder = os.stat(self.old())
        self.write("file", b"other", top=self.old())
        os.utime(self.old() + "/file", ns=(was.st_atime_ns, was.st_mtime_ns))
        os.utime(self.old(), ns=(folder.st_atime_ns, self.stamp(self.target)))
        self.assertIn("An entry that the copy cannot tell", self.set_aside(code=1))

    def stamp(self, path):
        return os.stat(path).st_mtime_ns

    def test_a_program_that_came_after_the_last_look(self):
        self.write("file")
        self.copy()
        held = []
        self.after("last_look", lambda: held.append(subprocess.Popen(["sleep", "600"], cwd=self.old())))
        try:
            self.assertIn("A program uses the folder set aside", self.set_aside(code=1))
        finally:
            for child in held:
                child.kill()
                child.wait()
        self.set_aside()
        self.assertEqual(self.state(), "done")

    def chmod_that_fails_for(self, size):
        real = os.chmod

        def chmod(path, mode, **more):
            if str(path).startswith("/proc/self/fd/") and os.stat(path).st_size == size:
                raise PermissionError(1, "Operation not permitted")
            return real(path, mode, **more)

        os.chmod = chmod
        self.addCleanup(setattr, os, "chmod", real)
        return real

    def test_a_mode_that_cannot_be_taken_away(self):
        self.write("stubborn", b"x" * 777, 0o664)
        self.write("file", b"x", 0o664)
        self.copy()
        real = self.chmod_that_fails_for(777)
        for _ in range(2):
            self.assertIn("Could not be made read-only: stubborn", self.set_aside(code=1))
            self.assertEqual(self.state(), "checked")
        os.chmod = real
        self.set_aside()
        self.assertEqual(self.state(), "done")

    def test_a_mode_that_cannot_be_put_back(self):
        self.write("stubborn", b"x" * 777, 0o664)
        self.write("file", b"x", 0o664)
        self.copy()
        before = photo(self.source)
        self.set_aside()
        real = self.chmod_that_fails_for(777)
        text = self.undo(code=1)
        self.assertIn("The folder is now at " + self.source, text)
        self.assertIn("Mode not put back: stubborn", text)
        os.chmod = real
        os.chmod(self.source + "/file", 0o600)  # In use again, so this one is its user's own
        self.assertIn("An undo of", self.set_aside(code=2))
        self.undo()
        self.assertEqual(stat.S_IMODE(os.stat(self.source + "/file").st_mode), 0o600)
        os.chmod(self.source + "/file", 0o664)
        self.assertEqual(before, photo(self.source))
        self.assertIn("No folder that this tool set aside", self.undo(code=2))

    def test_a_failure_says_where_the_folder_is(self):
        self.write("file", b"x", 0o664)
        self.copy()
        real = self.tool.write_record
        for error, words in (
            (OSError(28, "No space left on device"), "No space left on device"),
            (KeyboardInterrupt(), "Cut off by hand"),
        ):

            def write_record(path, record):
                if record.get("state") == "checked":
                    raise error
                real(path, record)

            self.tool.write_record = write_record
            text = self.set_aside(code=1)
            self.assertIn("%s. The folder is now at %s" % (words, self.old()), text)
            self.assertIn("undo --from", text)
            self.tool.write_record = real
            self.after("set_modes", lambda: (_ for _ in ()).throw(OSError(5, "Input/output error")))
            self.assertIn("Input/output error. The folder is now at " + self.old(), self.undo(code=1))
            self.undo()

    def test_undo_says_when_the_copy_has_newer_work(self):
        self.write("file")
        self.copy()
        self.set_aside()
        self.assertIn("work in one of the two only", self.undo())
        self.set_aside()
        self.write("newer", b"work", top=self.target)
        self.assertIn("may hold newer work, which the folder put back", self.undo())
        os.rename(self.target + "/newer", self.path("newer"))
        self.source, self.target = self.home + "/app2", self.disk + "/app2"
        self.write("file")
        self.copy()
        self.set_aside()
        os.rename(self.target, self.path("unmounted"))
        self.assertIn("cannot be seen now", self.undo())

    def test_a_disk_that_is_not_mounted_gives_the_way_back(self):
        self.write("file")
        self.copy()
        self.cut_while_protecting()
        real = self.tool.read_mounts
        self.tool.read_mounts = lambda: real()[:1]
        for _state in ("checked", "done"):
            text = self.set_aside(code=2)
            self.assertIn("No data disk is mounted", text)
            self.assertIn("To put it back: python3 -I", text)
            self.tool.read_mounts = real
            self.set_aside()
            self.tool.read_mounts = lambda: real()[:1]
        os.rename(self.disk, self.path("disk-gone"))
        self.assertIn("To put it back: python3 -I", self.set_aside(code=2))

    def test_an_unfinished_record_comes_first(self):
        self.write("file", b"x", 0o664)
        self.copy()
        self.cut_while_protecting()
        self.write("file", b"new here")
        self.assertIn("is not finished", self.set_aside(code=2))
        with open(self.source + "/file") as src:
            self.assertEqual(src.read(), "new here")

    def test_undo_takes_the_lock(self):
        self.write("file")
        self.copy()
        self.set_aside()
        fd = os.open(self.home, os.O_RDONLY)
        fcntl.flock(fd, fcntl.LOCK_EX)
        try:
            self.assertIn("Another run of this tool", self.undo(code=2))
        finally:
            os.close(fd)
        self.undo()

    def test_a_rename_never_replaces(self):
        for old, _new in (("a", "b"), ("c/in", "d")):
            self.write(old, b"mine", top=self.home)
        self.write("b", b"theirs", top=self.home)
        os.makedirs(self.home + "/d")
        for old, new in (("a", "b"), ("c", "d")):
            with self.assertRaises(FileExistsError):
                self.tool.rename_new(self.home + "/" + old, self.home + "/" + new)
        with open(self.home + "/b") as src:
            self.assertEqual(src.read(), "theirs")

    def test_a_put_back_that_fails(self):
        self.write("file", b"first", 0o664)
        self.copy()

        def spoil():
            self.write("file", b"later", top=self.old())
            self.write("new", b"in the way")

        real = self.tool.rename_new

        def rename_new(old, new):
            real(old, new)
            if old == self.source:
                spoil()

        self.tool.rename_new = rename_new
        text = self.set_aside(code=1)
        self.assertIn(
            "The folder is now at %s and could not be put back at %s: File exists" % (self.old(), self.source), text
        )
        self.assertNotIn("put back at once", text)
        with open(self.old() + "/file") as src:
            self.assertEqual(src.read(), "later")
        os.rename(self.source, self.path("in-the-way"))
        self.assertIn("not the same", self.set_aside(code=1))
        self.assertTrue(os.path.isdir(self.source))

    def test_an_entry_that_vanishes_at_the_last_look(self):
        self.write("file")
        self.copy()
        real = self.tool.scan

        def scan(top):
            if top == self.old():
                raise FileNotFoundError(2, "No such file or directory", top + "/passing")
            return real(top)

        self.tool.scan = scan
        text = self.set_aside(code=1)
        self.assertIn("An entry that is gone again", text)
        self.assertIn("put back at once", text)
        self.assertTrue(os.path.isdir(self.source))

    def test_the_folder_itself_changed_at_the_last_moment(self):
        self.write("file")
        self.copy()
        real = self.tool.rename_new
        for act in (lambda: os.chmod(self.source, 0o700), lambda: os.setxattr(self.source, "user.note", b"new")):

            def rename_new(old, new):
                if old == self.source:
                    act()
                real(old, new)

            self.tool.rename_new = rename_new
            text = self.set_aside(code=1)
            self.assertRegex(text, "Changed: (The folder itself in the source|The attributes of the folder itself)")
            self.assertIn("put back at once", text)
            self.tool.rename_new = real
            self.copy()
        self.set_aside()

    def test_undo_of_a_record_that_had_only_begun(self):
        self.write("file", b"x", 0o664)
        self.copy()
        before = photo(self.source)
        real = self.tool.last_look

        def last_look(*args):
            raise KeyboardInterrupt

        self.tool.last_look = last_look
        self.set_aside(code=1)
        self.assertEqual(self.state(), "begun")
        self.assertIn("Put back", self.undo())
        self.assertEqual(before, photo(self.source))
        self.tool.last_look = real
        self.after("write_record", lambda: (_ for _ in ()).throw(KeyboardInterrupt()))
        self.set_aside(code=1)
        self.assertEqual(self.state(), "begun")
        self.assertIn("In its place already", self.undo())
        self.assertEqual(before, photo(self.source))

    def test_an_earlier_record_is_kept(self):
        self.write("file", b"x", 0o664)
        self.copy()
        self.after("write_record", lambda: (_ for _ in ()).throw(KeyboardInterrupt()))
        self.set_aside(code=1)
        with open(self.old() + ".cutover.json") as src:
            first = src.read()
        self.set_aside()
        kept = [n for n in os.listdir(self.home) if ".cutover.json.unused-" in n]
        self.assertEqual(len(kept), 1)
        with open(self.home + "/" + kept[0]) as src:
            self.assertEqual(src.read(), first)

    def test_undo_leaves_a_new_folder_alone(self):
        self.write("file")
        self.copy()
        self.set_aside()
        self.write("file", b"new here")
        self.assertIn("Something is at", self.undo(code=2))
        self.source = self.home + "/never"
        self.assertIn("No folder that this tool set aside", self.undo(code=2))


class Records(Lab):
    def setUp(self):
        super().setUp()
        self.projects = self.home + "/.claude/projects"
        self.write("file")
        self.copy()
        self.own = re.sub(r"[^A-Za-z0-9]", "-", self.source)
        self.new = re.sub(r"[^A-Za-z0-9]", "-", self.target)

    def record(self, rel, data=b"{}\n", mode=0o600):
        return self.write(rel, data, mode, top=self.projects)

    def records(self, *more, code=0):
        return self.run_tool("claude-records", "--from", self.source, "--to", self.target, *more, code=code)

    def test_the_name_rule(self):
        name = self.tool.record_name
        self.assertEqual(name("/data/d/agentspace"), "-data-d-agentspace")
        self.assertEqual(
            name("/data/d/agentspace/.claude/worktrees/v116-s02"), "-data-d-agentspace--claude-worktrees-v116-s02"
        )
        self.assertEqual(name("/data/app-git-repo/my_app 2"), "-data-app-git-repo-my-app-2")

    def test_records_memory_and_worktrees(self):
        self.record(self.own + "/a.jsonl", SECRET.encode() + b" a session")
        self.record(self.own + "/a/subagents/one.jsonl", b"sub")
        self.record(self.own + "/memory/MEMORY.md", b"memory")
        self.record(self.own + "--claude-worktrees-one/b.jsonl", b"worktree")
        self.record(self.own + "-docs/c.jsonl", b"maybe another folder")
        self.record("-somebody-else/d.jsonl", b"not ours")
        before = photo(self.projects, exact=True)
        text = self.records()
        self.assertIn("begins alike: %s-docs" % self.own, text)
        after = photo(self.projects, exact=True)
        for rel in before:
            if rel:
                self.assertEqual(before[rel], after[rel], "An old record was changed")
        for old, new in (
            (self.own, self.new),
            (self.own + "--claude-worktrees-one", self.new + "--claude-worktrees-one"),
        ):
            self.assertEqual(photo(self.projects + "/" + old), photo(self.projects + "/" + new))
        self.assertEqual(len(os.listdir(self.projects)), 6)
        again = photo(self.projects, exact=True)
        self.assertIn("0 files", self.records())
        self.assertEqual(again, photo(self.projects, exact=True))

    def test_a_file_that_differs_is_never_overwritten(self):
        self.record(self.own + "/a.jsonl", b"old session")
        self.record(self.own + "/memory/MEMORY.md", b"old memory")
        self.record(self.new + "/memory/MEMORY.md", b"new memory")
        self.record(self.new + "/z.jsonl", b"new session")
        text = self.records(code=1)
        self.assertIn("Different: %s/memory/MEMORY.md" % self.new, text)
        with open(self.projects + "/" + self.new + "/memory/MEMORY.md") as src:
            self.assertEqual(src.read(), "new memory")
        self.assertEqual(sorted(os.listdir(self.projects + "/" + self.new)), ["a.jsonl", "memory", "z.jsonl"])

    def test_a_wrong_path_is_refused(self):
        self.record(self.own + "/a.jsonl")
        self.write("file", top=self.home + "/apple")
        os.makedirs(self.disk + "/other")
        right = self.source, self.target
        for source, target in (
            (self.home + "/ap", right[1]),
            (self.home + "/apple", right[1]),
            (right[0], self.disk + "/apq"),
            (right[0], self.disk + "/other"),
        ):
            self.source, self.target = source, target
            self.assertIn("is not a copy of", self.records(code=2))
        self.assertEqual(os.listdir(self.projects), [self.own])

    def test_records_after_the_folder_was_set_aside(self):
        self.record(self.own + "/a.jsonl")
        self.set_aside()
        self.records()
        self.assertTrue(os.path.exists(self.projects + "/" + self.new + "/a.jsonl"))

    def test_a_record_still_being_written(self):
        self.record(self.own + "/a.jsonl", b"first")
        real = self.tool.copy_file

        def copy_file(*args):
            real(*args)
            self.record(self.own + "/a.jsonl", b"first and more")

        self.tool.copy_file = copy_file
        self.assertIn("a session may still be writing", self.records(code=1))

    def test_no_records_and_a_long_name(self):
        self.assertIn("No Claude records", self.records(code=3))
        self.assertIn("No Claude records", self.records("--expect-none"))
        self.record(self.own + "/a.jsonl")
        self.target = self.disk + "/" + "long" * 50
        self.copy()
        self.assertIn("more than 200 characters", self.records(code=2))


class Measuring(Lab):
    def test_measure(self):
        self.make_repo()
        self.git("remote", "set-url", "origin", "https://user:%s@example.invalid/x.git" % SECRET)
        self.git("worktree", "add", "-q", "-b", "wt-one", self.source + "/.claude/worktrees/one")
        self.write("moved", b"x")
        self.git("add", "moved")
        self.git("mv", "src/main.rs", "src/other.rs")
        self.write(
            re.sub(r"[^A-Za-z0-9]", "-", self.source) + "/s.jsonl", b"12345", top=self.home + "/.claude/projects"
        )
        before = photo(self.lab, exact=True)
        text = self.run_tool("measure", "--from", self.source, "--names")
        facts = json.loads(self.run_tool("measure", "--from", self.source, "--json", "--names", plain=False))
        self.assertEqual(before, photo(self.lab, exact=True), "Measure wrote something")
        self.assertIn("Branch never-pushed: 1 commit", text)
        self.assertIn("Stashes: 1", text)
        self.assertIn("Build folder:", text)
        self.assertIn("Stops a copy: nothing found", text)
        self.assertEqual(facts["repositories"][0]["unpushed"], {"never-pushed": 1})
        self.assertEqual(facts["repositories"][0]["remotes"], ["origin"])
        main = next(w for w in facts["working_folders"] if not w["folder"])
        self.assertEqual(sorted(main["uncommitted"]), ["README.md", "moved", "src/other.rs"])
        self.assertEqual(main["untracked"], [".claude/worktrees/one/", "new file.txt"])
        self.assertEqual(main["ignored_files"], 3)
        self.assertEqual(facts["linked_worktrees"][0]["inside"], True)
        self.assertEqual(facts["claude_records"][0]["bytes"], 5)
        self.assertEqual([b["folder"] for b in facts["build_folders"]], ["target"])

    def facts(self):
        text = self.run_tool("measure", "--from", self.source)
        return text, json.loads(self.run_tool("measure", "--from", self.source, "--json", plain=False))

    def test_conditional_includes(self):
        self.make_repo()
        name = os.path.basename(self.home)
        applies = [
            "gitdir:~/",
            "gitdir:~/app/",
            "gitdir:%s/app/.git" % self.home,
            "gitdir:app/",
            "gitdir/i:~/APP/",
            "gitdir:**/%s/a?p/**" % name,
            "gitdir:~/a*/.git",
        ]
        with open(self.home + "/.gitconfig", "a") as out:
            out.writelines(
                '[includeIf "%s"]\n\tpath = %s-%d\n' % (words, SECRET, number)
                for number, words in enumerate(
                    applies + ["gitdir:~/apple/", "gitdir:/srv/", "gitdir:~/APP/", "onbranch:main"]
                )
            )
        text, facts = self.facts()
        self.assertEqual(facts["git_includes"], sorted(applies))
        self.assertIn("Include: gitdir:~/app/", text)

    def test_other_git_settings_that_lead_to_it(self):
        self.make_repo()
        with open(self.home + "/.gitconfig", "a") as out:
            out.write(
                "[core]\n\thooksPath = ~/app/hooks\n\texcludesFile = %s/app/%s\n[include]\n\tpath = app/more\n"
                "[safe]\n\tdirectory = %s/app\n\tdirectory = *\n" % (self.home, SECRET, self.home)
            )
        text, facts = self.facts()
        names = [
            "%s in %s/.gitconfig" % (key, self.home)
            for key in ("core.excludesfile", "core.hookspath", "include.path", "safe.directory")
        ]
        self.assertEqual(facts["git_settings"], names)
        self.assertIn("Setting: " + names[0], text)
        with open(self.home + "/.gitconfig", "w") as out:
            out.write("[core]\n\thooksPath = ~/apple/hooks\n[safe]\n\tdirectory = *\n\tdirectory = %s/*\n" % self.home)
        self.assertEqual(self.facts()[1]["git_settings"], ["safe.directory in %s/.gitconfig" % self.home])
        self.git("config", "core.hooksPath", "~/app/hooks")
        self.assertIn("The git setting core.hookspath in .git/config names the old folder", self.facts()[0])

    def test_git_settings_that_cannot_be_read(self):
        """Git gives what stands before a broken line and ends with an error. What stands after it was once not told."""
        self.make_repo()
        with open(self.source + "/.git/config", "a") as out:
            out.write("[bro ken\n[core]\n\tworktree = %s\n" % self.source)
        words = "git cannot read .git/config to its end"
        self.assertIn(words, self.run_tool("measure", "--from", self.source))
        self.assertIn(words, self.copy(code=2))
        self.assertFalse(os.path.exists(self.target))

    def test_own_git_settings_that_cannot_be_read(self):
        self.write("file")
        with open(self.home + "/.gitconfig", "a") as out:
            out.write("[bro ken\n[core]\n\thooksPath = ~/app/hooks\n")
        text, facts = self.facts()
        self.assertEqual(facts["git_settings"], [])
        self.assertIn("git cannot read your own git settings", text)

    def test_files_that_hold_the_path(self):
        here, more = os.fsencode(self.source), SECRET.encode()
        holding = [
            ".claude/settings.json",
            ".claude/settings.local.json",
            ".mcp.json",
            ".venv/bin/tool",
            "sub/.venv/bin/other",
        ]
        for rel in holding:
            self.write(rel, b"#!" + here + b"/.venv/bin/python " + more)
        for rel in ("README.md", ".claude/notes.json", ".venv/lib/x"):
            self.write(rel, here + b"/")
        self.write(".venv/bin/apart", here + b"-other/x")
        text, facts = self.facts()
        self.assertEqual(facts["files_with_the_path"], holding)
        self.assertIn("File: .venv/bin/tool", text)

    def test_a_commit_held_by_a_tag_alone(self):
        self.make_repo()
        self.git("checkout", "-q", "--detach", "-f")
        self.git("commit", "-q", "--allow-empty", "-m", "Tagged")
        self.git("tag", "alone")
        self.git("tag", "pushed", "main")
        self.git("checkout", "-qf", "main")
        text, facts = self.facts()
        self.assertEqual(facts["repositories"][0]["tags_alone"], {"alone": 1})
        self.assertIn("Tag alone: 1 commit", text)

    def test_settings_of_claude_and_codex(self):
        self.write("file")
        text, facts = self.facts()
        keys = ("claude_settings_entry", "codex_settings_entry", "codex_sessions")
        self.assertEqual([facts[k] for k in keys], ["no such file", "no such file", "no"])
        for folder, answer in (
            (self.source + "-other", "no"),
            (self.source, "yes"),
            (self.source + "/.claude/worktrees/one", "yes"),
        ):
            self.write(
                ".claude.json", json.dumps({"projects": {folder: {"x": SECRET}}, "k": SECRET}).encode(), top=self.home
            )
            self.write(
                ".codex/config.toml",
                ('k = "%s"\n[projects."%s"]\ntrust_level = "%s"\n' % (SECRET, folder, SECRET)).encode(),
                top=self.home,
            )
            self.write(
                ".codex/sessions/2026/12/27/rollout-1.jsonl",
                json.dumps({"type": "session_meta", "payload": {"cwd": folder, "k": SECRET}}).encode() + b"\n{}\n",
                top=self.home,
            )
            text, facts = self.facts()
            self.assertEqual([facts[k] for k in keys], [answer] * 3)
            self.assertIn("~/.claude.json, have an entry for it: %s" % answer, text)
        self.write(".claude.json", b"{broken " + SECRET.encode(), top=self.home)
        self.write(".codex/config.toml", b"= broken " + SECRET.encode(), top=self.home)
        facts = self.facts()[1]
        self.assertEqual([facts[k] for k in keys[:2]], ["not known, it cannot be read"] * 2)

    def test_no_line_shows_a_credential(self):
        self.assertEqual(self.tool.scrub("Error at https://u:%s@h/x" % SECRET), "Error at https://h/x")


class TheFileItself(unittest.TestCase):
    def test_it_has_no_call_that_deletes_or_ends_a_program(self):
        with open(TOOL) as src:
            tree = ast.parse(src.read())
        names = {n.attr for n in ast.walk(tree) if isinstance(n, ast.Attribute)}
        names |= {n.id for n in ast.walk(tree) if isinstance(n, ast.Name)}
        self.assertIn("rename_new", names, "The search finds nothing at all")
        for name in (
            "unlink",
            "remove",
            "removedirs",
            "rmdir",
            "rmtree",
            "shutil",
            "kill",
            "killpg",
            "terminate",
            "send_signal",
            "truncate",
            "system",
            "popen",
            "unlinkat",
        ):
            self.assertNotIn(name, names)
        replaced = [
            n
            for n in ast.walk(tree)
            if isinstance(n, ast.Attribute)
            and n.attr in ("replace", "rename")
            and isinstance(n.value, ast.Name)
            and n.value.id == "os"
        ]
        self.assertEqual(len(replaced), 1, "os.replace is for this tool's own record alone")

    def test_it_imports_the_standard_library_alone(self):
        with open(TOOL) as src:
            tree = ast.parse(src.read())
        names = {a.name.partition(".")[0] for n in ast.walk(tree) if isinstance(n, ast.Import) for a in n.names}
        names |= {n.module.partition(".")[0] for n in ast.walk(tree) if isinstance(n, ast.ImportFrom)}  # pyright: ignore[reportOptionalMemberAccess]  # None for a relative import alone
        self.assertEqual(names - set(sys.stdlib_module_names), set())


# Each: what is broken, the text in the tool (once), and what takes its place.
BROKEN = [
    (
        "The hash compare is skipped",
        "        if want != hash_file(join(target, entry.rel), True):",
        "        if False:",
    ),
    (
        "Ignored files are skipped",
        "                    entry = Entry(name, info, link)\n",
        (
            "                    if item.name in ('target', '.env') or item.name.endswith('.log'):\n"
            "                        continue\n"
            "                    entry = Entry(name, info, link)\n"
        ),
    ),
    (
        "Symbolic links are followed",
        "                    info = item.stat(follow_symlinks=False)\n",
        "                    info = item.stat(follow_symlinks=os.path.exists(join(top, name)))\n",
    ),
    (
        "A file is written to the source",
        "    tree = scan_still(source)\n    plan = plan_git(tree, target)\n    refuse_problems(find_problems(tree, plan, args",
        (
            "    open(join(source, '.cutover'), 'w').close()\n"
            "    tree = scan_still(source)\n    plan = plan_git(tree, target)\n    refuse_problems(find_problems(tree, plan, args"
        ),
    ),
    ("Git may refresh the source's index", 'GIT_OPTIONAL_LOCKS="0"', 'GIT_OPTIONAL_LOCKS="1"'),
    (
        "The change check is dropped",
        "    result.changed = changed_entries(tree, scan_still(top))",
        "    result.changed = []",
    ),
    (
        "The mount check is skipped",
        "    check_data_disk(target)\n    if not os.path.isdir(os.path.dirname",
        "    if not os.path.isdir(os.path.dirname",
    ),
    (
        "A worktree goes on pointing at the old folder",
        '            plan.rewrites[rel] = b"gitdir: " + anew + b"\\n"',
        "            pass",
    ),
    (
        "A program that uses the source is not looked for",
        "    found, hidden = programs_using(folder)\n    if found:",
        "    found, hidden = programs_using(folder)\n    if False:",
    ),
    (
        "Undo does not put the modes back",
        '        gone, failed = set_modes(place, record["modes"])',
        "        gone, failed = [], []",
    ),
    (
        "Hard links become files of their own",
        "            os.link(join(target, first), join(target, name), follow_symlinks=False)",
        "            copy_file(join(top, name), tree.entries[name], join(target, name), None, progress)",
    ),
    ("Room is not checked", "    if need + margin > free:", "    if False:"),
    ("New work in a proven copy is not seen", '        if marker["state"] == "proven" and', "        if False and"),
    (
        "Set-aside does not compare again",
        '    if result.differences or result.changed:\n        raise Stopped("The two',
        '    if False:\n        raise Stopped("The two',
    ),
    (
        "The repository's own filters run",
        '            settings=filters_off(where),\n        )\n        facts["git status"]',
        '        )\n        facts["git status"]',
    ),
    ("1: Nothing is read again after the rename", "    if changed:\n        more", "    if False:\n        more"),
    (
        "1: A run cut off before its last look is taken as checked",
        '    if record["state"] == "begun":\n        with',
        "    if False:\n        with",
    ),
    (
        "2: Modes are changed by path, through links",
        "    skipped, failed, below = [], [], {}\n",
        (
            "    for rel, (kind, mode, ino) in wanted.items():\n        os.chmod(join(top, rel), mode)\n    return [], []\n"
            "    skipped, failed, below = [], [], {}\n"
        ),
    ),
    (
        "2: Another entry of the same name gets the mode",
        "        if (kind_of(info.st_mode), info.st_ino, info.st_dev, info.st_uid) != (kind, ino, device, os.geteuid()):",
        "        if False:",
    ),
    (
        "3: The copy is not read again after the hashing",
        "    for rel in changed_entries(copy, scan_still(target)):",
        "    for rel in ():",
    ),
    ("3: The proof takes a listing of its own", "fingerprint(result.copy)", "fingerprint(scan_still(target))"),
    (
        "3: A program that uses the copy is not looked for",
        "    visitors = programs_using(target)[0]",
        "    visitors = []",
    ),
    ("4: Going on takes no lock", "    held = lock_folders(*folders)", "    held = []"),
    ("4: Going on does not look at --to", 'if r["target"] == target]', "if True]"),
    (
        "5: The advice deletes ignored files",
        "git worktree move, which keeps every file in it",
        "git worktree move, or git worktree remove",
    ),
    (
        "6: Records are copied for any two paths",
        '    if marker is None or marker["source"] != source:\n        raise Refused(\n            "%s is not a copy of %s made',
        '    if False:\n        raise Refused(\n            "%s is not a copy of %s made',
    ),
    ("6: No records is a success", "        return 3\n", "        return 0\n"),
    (
        "7: Undo puts modes back in a folder that is in use again",
        '        record["modes"] = {rel: record["modes"][rel] for rel in failed}\n',
        "",
    ),
    ("7: Undo does not record that it has begun", '        record["state"] = "undoing"\n', ""),
    (
        "8: A pointer is rewritten only in its plain form",
        "        return leads, os.fsencode(there)\n",
        "        return leads, os.fsencode(there) if os.path.normpath(path) == path and inside(path, top) else None\n",
    ),
    (
        "8: A link in git's own data is let through",
        "        if anew is not None or not inside(leads, top):\n            plan.problems",
        "        if False:\n            plan.problems",
    ),
    (
        "8: A pointer left as it was is let through",
        "    for store in sorted(set(pointers) - held):",
        "    for store in ():",
    ),
    (
        "9: Measure looks into submodules through git",
        '"--ignore-submodules=dirty",\n        settings=filters_off(where),\n    )\n    facts',
        '"--ignore-submodules=none",\n        settings=filters_off(where),\n    )\n    facts',
    ),
    ("10: An attribute the source lacks stays", "        os.removexattr(fd, name)", "        pass"),
    (
        "11: The words say the source is as it was",
        "This tool changed nothing in the source.",
        "The source is as it was.",
    ),
    (
        "11: A second set-aside does not say that it is done",
        '        say("Set aside already, by an earlier run: %s" % show(old))\n',
        "",
    ),
    (
        "11: Set-aside does not say what it could not see",
        "    say_hidden(hidden, args.names)\n    result = compare",
        "    result = compare",
    ),
    ("11: What belongs to another user is not named", '    if record["foreign"]:', "    if False:"),
    (
        "11: A path that is not full is taken",
        '    if not path.startswith("/") or ".." in path.split("/"):',
        "    if False:",
    ),
    ("11: Lock files are not named", '        if name.endswith(".lock"):', "        if False:"),
    (
        "11: A hole counts as data",
        "                self.rooms[entry.rel] = 0",
        "                self.rooms[entry.rel] = entry.size",
    ),
    (
        "12: Conditional includes are not named",
        "    return sorted(found)\n\n\ndef claude_entry",
        "    return []\n\n\ndef claude_entry",
    ),
    (
        "12: Tags are not looked at",
        '                tags[ref[len("refs/tags/") :]] = int(count)',
        "                pass",
    ),
    (
        "12: Claude's settings are not looked at",
        '            projects = json.load(src).get("projects", {})',
        "            projects = {}",
    ),
    (
        "12: Codex's settings are not looked at",
        '            projects = tomllib.load(src).get("projects", {})',
        "            projects = {}",
    ),
    (
        "12: Codex's sessions are not looked at",
        '                            return "yes"\n',
        "                            pass\n",
    ),
    (
        "F1: A program of ours that hides is only counted",
        '                if whose != "yours" or name in MAY_HIDE:',
        "                if True:",
    ),
    (
        "F1: Any program of ours may hide",
        'MAY_HIDE = ("systemd", "(sd-pam)", "sshd-session")',
        'MAY_HIDE = ("systemd", "(sd-pam)", "sshd-session", "sshd")',
    ),
    ("F1: Programs that hide are not named", '    list_names("Program", names, everything)\n', ""),
    ("F2: Something new at the old place is not seen", "    renewed = os.path.lexists(source)", "    renewed = False"),
    (
        "F2: Nor by a second run",
        '    if record["state"] == "done":\n        if os.path.lexists(source):',
        '    if record["state"] == "done":\n        if False:',
    ),
    (
        "F2: Nor by a run that finds it there",
        '            if record["target"] == target:\n                raise Stopped',
        "            if False:\n                raise Stopped",
    ),
    ("F3: The folder set aside is not read again", "    late = late_changes(record, tree)", "    late = []"),
    (
        "F3: Going on does not compare with the record",
        '    if fingerprint(after, Entry.lasting) == record["listing"]:',
        '    if tree is None or fingerprint(after, Entry.lasting) == record["listing"]:',
    ),
    (
        "F3: Programs are not looked for again",
        "    users = programs_using(old)[0]\n    late",
        "    users = []\n    late",
    ),
    (
        "F3: The inode is left out",
        "        return (self.kind, self.size, self.mtime, self.ino, self.link)",
        "        return (self.kind, self.size, self.mtime, self.link)",
    ),
    (
        "F4: Done is recorded though a mode could not be taken away",
        "    good = not (left or users or late or renewed)",
        "    good = not (users or late or renewed)",
    ),
    (
        "F5: The record goes though a mode is not back",
        "        if not failed:\n            finish_record(path)",
        "        finish_record(path)",
    ),
    (
        "F5: A folder moved by hand loses its record",
        '        if record["state"] in ("checked", "done"):\n            raise Refused(by_hand_words(record))\n        if record["state"] == "begun" or not record["modes"]:',
        "        if True:",
    ),
    (
        "F6: A split index is let through",
        "                    plan.split.append(folder)\n                    plan.problems.append(",
        "                    str(",
    ),
    ("F6: Measure reads a split index with git", "                    plan.split.append(folder)\n", ""),
    (
        "F6: The file alone is enough to refuse",
        '                if re.search(rb"link.{4}" + re.escape(bytes.fromhex(match.group(1))), src.read(), re.S):',
        "                if True:",
    ),
    ("F7: Signatures are checked", '        ("log.showSignature", "false"),\n', ""),
    (
        "F8: A failure does not say where the folder is",
        "    except (OSError, KeyboardInterrupt, MemoryError) as error:",
        "    except () as error:",
    ),
    (
        "F8: Another folder at the same path is not told apart",
        "from another folder that was at the same path, %s",
        "from another folder, %s",
    ),
    ("F8: Links that lead nowhere now are not named", '    if record["links"]:', "    if False:"),
    (
        "F8: Links are said to lead there for good",
        ', so they lead there until it is set "\n            "aside, and nowhere after that: %d',
        ', so they still "\n            "lead there: %d',
    ),
    ("F8: Undo does not look at the copy", '    elif marker["fingerprint"] != now:', "    elif False:"),
    (
        "F8: Undo does not say that the copy is not there",
        "    if marker is None:\n        say(",
        "    if False:\n        say(",
    ),
    (
        "F8: No way back is given without the disk",
        "        raise Refused(str(error) + hint(record)) from None",
        "        raise",
    ),
    (
        "F8: Nor without the folder above the copy",
        '"".join(hint(r) for _, r in aside_records(source) if is_that_folder(r["old"], r))',
        '""',
    ),
    ("F8: An unfinished record is not in the way", "            refuse_unfinished(source, target)", "            pass"),
    ("F9: Git settings are not looked at", '            found.add("%s in %s" % (key, origin[5:]))', "            pass"),
    ("F9: The ~ of a setting is not followed", "        value = home_folder() + value[1:]", "        pass"),
    (
        "F9: Files that hold the path are not named",
        "                found.append(entry.rel)\n    return sorted(found)",
        "                pass\n    return sorted(found)",
    ),
    ("Undo takes no lock", "    held = lock_folders(os.path.dirname(source))", "    held = []"),
    ("A rename may replace", "    at_cwd, no_replace = -100, 1", "    at_cwd, no_replace = -100, 0"),
    (
        "Git settings that cannot be read to their end are taken as whole",
        "            if code:  # What stands before the broken line",
        "            if False:  # What stands before the broken line",
    ),
    (
        "The user's own git settings that cannot be read are taken as whole",
        '    if code:\n        plan.notes.append(\n            "git cannot read your own',
        '    if False:\n        plan.notes.append(\n            "git cannot read your own',
    ),
    (
        "A put-back that failed is taken as done",
        (
            "        raise Stopped(\n"
            '            "%s. The folder is now at %s and could not be put back at %s: %s. Nothing in it was changed or "\n'
            '            "deleted by this tool" % (why, show(old), show(source), error.strerror)\n'
            "        ) from None\n"
        ),
        (
            "        str(\n"
            '            "%s. The folder is now at %s and could not be put back at %s: %s. Nothing in it was changed or "\n'
            '            "deleted by this tool" % (why, show(old), show(source), error.strerror)\n'
            "        )\n"
        ),
    ),
    (
        "An entry that vanishes at the last look is let through",
        '        changed = ["An entry that is gone again"]\n    if changed:',
        "        changed = []\n    if changed:",
    ),
    (
        "The mode of the folder itself is not looked at",
        "        if ours[:6] + ours[7:] == theirs[:6] + theirs[7:]:",
        "        if True:",
    ),
    (
        "The attributes of the folder itself are not looked at",
        "        if kept_attributes(old)[0] != kept_attributes(target)[0]:",
        "        if False:",
    ),
    (
        "Undo does not know a record that had only begun",
        'aside_records(source) if is_that_folder(r["old"], r) or is_that_folder(source, r)]',
        'aside_records(source) if r["state"] != "begun"]',
    ),
    (
        "An earlier record is written over",
        '            rename_new(path, fresh(path + ".unused"))\n    if os.path.lexists(record_path):',
        "            pass\n    if False:",
    ),
    ("Memory is not checked", "    if need + MEMORY_MARGIN_BYTES > free:", "    if False:"),
]


def run_broken():
    with open(TOOL) as src:
        whole = src.read()

    def judge(number, name, text, instead, lab):
        """Whether a test caught it, and the words for it."""
        if name is None:
            done = subprocess.run([sys.executable, "-I", os.path.abspath(__file__)], capture_output=True)
            return done.returncode == 0, "Not broken, and passes: %s" % (done.returncode == 0)
        if whole.count(text) != 1:
            return False, "Not applied, its text is there %d times: %s" % (whole.count(text), name)
        path = os.path.join(lab, "broken-%02d.py" % number)
        with open(path, "w") as out:
            out.write(whole.replace(text, instead))
        try:
            compile(whole.replace(text, instead), path, "exec")
        except SyntaxError:
            return False, "Not applied, it is not Python any more: %s" % name
        done = subprocess.run(
            [sys.executable, "-I", os.path.abspath(__file__), "--tool", path],
            capture_output=True,
            text=True,
            errors="replace",
        )
        caught = sorted(set(re.findall(r"^(?:FAIL|ERROR): (\w+)", done.stderr, re.M)))
        ran = re.search(r"^Ran (\d+) tests", done.stderr, re.M)
        if done.returncode == 0 or not caught or not ran:
            return False, "NOT CAUGHT: %s" % name
        return True, "Caught: %s, by %d of %s tests: %s" % (name, len(caught), ran.group(1), ", ".join(caught))

    missed = 0
    with tempfile.TemporaryDirectory(prefix="cutover-broken-") as lab:
        with concurrent.futures.ThreadPoolExecutor(max(1, min(20, (os.cpu_count() or 2) // 2))) as pool:
            # The whole tool runs among the broken ones: a test that fails for another reason would show there
            every = [one for at, one in enumerate(BROKEN) for one in ([(None, "", "")] if at % 20 == 0 else []) + [one]]
            jobs = [pool.submit(judge, number, *one, lab) for number, one in enumerate(every, 1)]
            for job in jobs:
                good, words = job.result()
                missed += not good
                print(words, flush=True)
    print("Broken copies: %d; not caught: %d" % (len(BROKEN), missed))
    return 1 if missed else 0


if __name__ == "__main__":
    if sys.argv[1:] == ["--broken"]:
        sys.exit(run_broken())
    if sys.argv[1:2] == ["--tool"]:
        TOOL = os.path.abspath(sys.argv[2])  # pyright: ignore[reportConstantRedefinition]  # A broken copy in its place
        del sys.argv[1:3]
    unittest.main()
