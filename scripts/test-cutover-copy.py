#!/usr/bin/env python3
"""Tests scripts/cutover-copy.py in throwaway folders, and then tests these tests.

  python3 -I scripts/test-cutover-copy.py                 Runs the tests
  python3 -I scripts/test-cutover-copy.py <test> ...      Runs those tests, by name
  python3 -I scripts/test-cutover-copy.py --broken        Breaks a throwaway copy of the tool in each of the
                                                          ways listed below, and passes only if a test fails
                                                          for every one of them

RFC 2119 keywords; the capitals are load-bearing. Every path is below one temporary folder (TMPDIR moves
it), HOME is a folder in it, and no test MAY read or write the real home, ~/.claude, ~/.ssh, ~/.agentspace or
/data. The tool has no option and no variable that switches a check off: a test loads it as a module and
puts its own list of mounted disks in the place of the real one. A program that a test starts is ended by
its Popen handle, never by a process ID.
"""

import ast
import contextlib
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

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(HERE, "cutover-copy.py")
SECRET = "hunter2-do-not-print"


def load(path):
    spec = importlib.util.spec_from_file_location("cutover_copy", path)
    module = importlib.util.module_from_spec(spec)
    was, sys.dont_write_bytecode = sys.dont_write_bytecode, True
    try:
        spec.loader.exec_module(module)
    finally:
        sys.dont_write_bytecode = was
    return module


def put_mounts(tool, lab):
    """The one seam: the tool reads this list in the place of /proc/self/mountinfo."""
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
                what = hashlib.sha256(src.read()).hexdigest()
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
        out.reconfigure = lambda **_: None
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
        for args in (("stash", "list"), ("for-each-ref",), ("status", "--porcelain", "--ignored"),
                     ("log", "--all", "--format=%H"), ("reflog", "--all", "--format=%H %gs")):
            self.assertEqual(self.git(*args), self.git(*args, at=self.target), args)
        self.assertIn(b"never-pushed", self.git("branch", at=self.target))
        self.assertIn(b"target/", self.git("status", "--porcelain", "--ignored", at=self.target))
        with open(self.target + "/.env") as src:
            self.assertEqual(src.read(), SECRET + "\n")

    def test_odd_names(self):
        for name in (b"with space", b"new\nline", b"not-utf8-\xff\xfe", b"tab\t", b"-rf", b"star*?[x]",
                     "\u00e9\U0001f600".encode(), b"back\\slash", b"quote'\"", b"dir \xff/in\nside"):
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
        os.utime(self.source + "/script", ns=(1, 1700000000 * 10 ** 9 + 7))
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
                "tool.main(['copy', '--from', sys.argv[4], '--to', sys.argv[5]])\n")
        before = photo(self.source, exact=True)
        child = subprocess.Popen(
            [sys.executable, "-I", driver, os.path.abspath(__file__), TOOL, self.lab, self.source, self.target],
            cwd="/", stdout=subprocess.PIPE)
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
        self.tool.free_space = lambda folder: (3 << 20, 10 ** 6)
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
        for words, start in (
                ("its working folder", dict(cwd=self.source + "/sub")),
                ("an open file", dict(cwd="/", stdin=open(self.source + "/sub/file", "rb")))):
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

    def test_a_mapped_file_counts_as_use(self):
        self.write("lib", b"x" * 5000)
        code = ("import mmap,sys,time\nf=open(sys.argv[1],'rb')\nm=mmap.mmap(f.fileno(),0,prot=mmap.PROT_READ)\n"
                "f.close()\nprint('READY',flush=True)\ntime.sleep(600)")
        child = subprocess.Popen([sys.executable, "-I", "-c", code, self.source + "/lib"], cwd="/",
                                 stdout=subprocess.PIPE)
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
                ("data/locked/app", "read-only")):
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

    def test_another_source_cannot_take_over_a_copy(self):
        self.write("file")
        self.copy()
        self.write("file", top=self.home + "/other")
        self.source = self.home + "/other"
        self.assertIn("begun from another folder", self.copy(code=2))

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
        for source, words in ((self.home, "holds the home folder"), (self.home + "/alias", "is a link"),
                              (self.home + "/none", "There is no folder")):
            self.assertIn(words, self.run_tool("copy", "--from", source, "--to", self.target, code=2))
        self.assertIn("inside the other", self.run_tool(
            "copy", "--from", self.source, "--to", self.source + "/in", code=2))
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
        pointers = [".claude/worktrees/one/.git", ".claude/worktrees/two/.git",
                    ".git/worktrees/one/gitdir", ".git/worktrees/two/gitdir"]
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
        self.assertIn(b"wt-one", self.git("status", "--branch", "--porcelain",
                                          at=self.target + "/.claude/worktrees/one"))
        self.git("fsck", at=self.target)

    def test_ties_to_the_outside_are_refused(self):
        self.make_repo()
        outside = self.home + "/wt outside"
        self.git("worktree", "add", "-q", "-b", "wt-out", outside)
        text = self.copy(code=2)
        self.assertIn("a linked worktree outside the folder", text)
        self.assertIn("wt outside", text)
        main, self.source = self.source, outside
        self.assertIn("worktree of a repository outside", self.copy(code=2))
        self.source = main
        self.assertEqual(os.listdir(self.disk), [])
        shutil.rmtree(outside)
        self.assertIn("A linked worktree that is gone", self.copy())
        self.assert_same()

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
        words = re.search(r"To put it back: (.*)", text).group(1)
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
            ([(1, "late", "its working folder")], 0) if "-old-" in folder else real(folder))
        self.assertIn("put back at once", self.set_aside(code=1))
        self.assertEqual(before, photo(self.source))
        self.tool.programs_using = real
        self.set_aside()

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
        self.own = re.sub(r"[^A-Za-z0-9]", "-", self.source)
        self.new = re.sub(r"[^A-Za-z0-9]", "-", self.target)

    def record(self, rel, data=b"{}\n", mode=0o600):
        return self.write(rel, data, mode, top=self.projects)

    def records(self, code=0):
        return self.run_tool("claude-records", "--from", self.source, "--to", self.target, code=code)

    def test_the_name_rule(self):
        name = self.tool.record_name
        self.assertEqual(name("/data/d/agentspace"), "-data-d-agentspace")
        self.assertEqual(name("/data/d/agentspace/.claude/worktrees/v116-s02"),
                         "-data-d-agentspace--claude-worktrees-v116-s02")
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
        for old, new in ((self.own, self.new), (self.own + "--claude-worktrees-one", self.new + "--claude-worktrees-one")):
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

    def test_a_record_still_being_written(self):
        self.record(self.own + "/a.jsonl", b"first")
        real = self.tool.copy_file

        def copy_file(*args):
            real(*args)
            self.record(self.own + "/a.jsonl", b"first and more")

        self.tool.copy_file = copy_file
        self.assertIn("a session may still be writing", self.records(code=1))

    def test_no_records_and_a_long_name(self):
        self.assertIn("No Claude records", self.records())
        self.record(self.own + "/a.jsonl")
        self.target = self.disk + "/" + "long" * 50
        self.assertIn("more than 200 characters", self.records(code=2))


class Measuring(Lab):
    def test_measure(self):
        self.make_repo()
        self.git("remote", "set-url", "origin", "https://user:%s@example.invalid/x.git" % SECRET)
        self.git("worktree", "add", "-q", "-b", "wt-one", self.source + "/.claude/worktrees/one")
        self.write("moved", b"x")
        self.git("add", "moved")
        self.git("mv", "src/main.rs", "src/other.rs")
        self.write(re.sub(r"[^A-Za-z0-9]", "-", self.source) + "/s.jsonl", b"12345", top=self.home + "/.claude/projects")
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
        main = [w for w in facts["working_folders"] if not w["folder"]][0]
        self.assertEqual(sorted(main["uncommitted"]), ["README.md", "moved", "src/other.rs"])
        self.assertEqual(main["untracked"], [".claude/worktrees/one/", "new file.txt"])
        self.assertEqual(main["ignored_files"], 3)
        self.assertEqual(facts["linked_worktrees"][0]["inside"], True)
        self.assertEqual(facts["claude_records"][0]["bytes"], 5)
        self.assertEqual([b["folder"] for b in facts["build_folders"]], ["target"])

    def test_no_line_shows_a_credential(self):
        self.assertEqual(self.tool.scrub("Error at https://u:%s@h/x" % SECRET), "Error at https://h/x")


class TheFileItself(unittest.TestCase):
    def test_it_has_no_call_that_deletes_or_ends_a_program(self):
        with open(TOOL) as src:
            tree = ast.parse(src.read())
        names = {n.attr for n in ast.walk(tree) if isinstance(n, ast.Attribute)}
        names |= {n.id for n in ast.walk(tree) if isinstance(n, ast.Name)}
        self.assertIn("rename_new", names, "The search finds nothing at all")
        for name in ("unlink", "remove", "removedirs", "rmdir", "rmtree", "shutil", "kill", "killpg", "terminate",
                     "send_signal", "truncate", "system", "popen", "unlinkat"):
            self.assertNotIn(name, names)
        replaced = [n for n in ast.walk(tree) if isinstance(n, ast.Attribute) and n.attr in ("replace", "rename")
                    and isinstance(n.value, ast.Name) and n.value.id == "os"]
        self.assertEqual(len(replaced), 1, "os.replace is for this tool's own record alone")

    def test_it_imports_the_standard_library_alone(self):
        with open(TOOL) as src:
            tree = ast.parse(src.read())
        names = {a.name.partition(".")[0] for n in ast.walk(tree) if isinstance(n, ast.Import) for a in n.names}
        names |= {n.module.partition(".")[0] for n in ast.walk(tree) if isinstance(n, ast.ImportFrom)}
        self.assertEqual(names - set(sys.stdlib_module_names), set())


# Each: what is broken, the text in the tool (once), and what takes its place.
BROKEN = [
    ("The hash compare is skipped",
     "        if want != hash_file(join(target, entry.rel), True):", "        if False:"),
    ("Ignored files are skipped",
     "                    entry = Entry(name, info, link)\n",
     "                    if item.name in ('target', '.env') or item.name.endswith('.log'):\n"
     "                        continue\n"
     "                    entry = Entry(name, info, link)\n"),
    ("Symbolic links are followed",
     "                    info = item.stat(follow_symlinks=False)\n",
     "                    info = item.stat(follow_symlinks=os.path.exists(join(top, name)))\n"),
    ("A file is written to the source",
     "    tree = scan_still(source)\n    plan = plan_git(tree, target)\n    refuse_problems(find_problems(tree, plan, args",
     "    open(join(source, '.cutover'), 'w').close()\n"
     "    tree = scan_still(source)\n    plan = plan_git(tree, target)\n    refuse_problems(find_problems(tree, plan, args"),
    ("Git may refresh the source's index", 'GIT_OPTIONAL_LOCKS="0"', 'GIT_OPTIONAL_LOCKS="1"'),
    ("The change check is dropped",
     "    result.changed = changed_entries(tree, scan_still(top))", "    result.changed = []"),
    ("The mount check is skipped", "    check_data_disk(target)\n", ""),
    ("A worktree goes on pointing at the old folder",
     "            plan.rewrites[rel] = before + os.fsencode(new_top + path[len(top):]) + after", "            pass"),
    ("A program that uses the source is not looked for",
     "    found, unseen = programs_using(folder)\n    if found:", "    found, unseen = programs_using(folder)\n    if False:"),
    ("Undo does not put the modes back",
     "            os.chmod(join(place, rel), mode)\n", "            pass\n"),
    ("Hard links become files of their own",
     "            os.link(join(target, first), join(target, name), follow_symlinks=False)",
     "            copy_file(join(top, name), tree.entries[name], join(target, name), None, progress)"),
    ("Room is not checked", "    if need + margin > free:", "    if False:"),
    ("New work in a proven copy is not seen",
     '        if marker["state"] == "proven" and', "        if False and"),
    ("Set-aside does not compare again",
     "    if result.differences or result.changed:\n        raise Stopped(\"The two",
     "    if False:\n        raise Stopped(\"The two"),
    ("The repository's own filters run", ", settings=filters_off(where))\n        facts[\"git status\"]",
     ")\n        facts[\"git status\"]"),
]


def run_broken():
    with open(TOOL) as src:
        whole = src.read()
    missed = 0
    with tempfile.TemporaryDirectory(prefix="cutover-broken-") as lab:
        for number, (name, text, instead) in enumerate(BROKEN, 1):
            if whole.count(text) != 1:
                print("Not applied, its text is there %d times: %s" % (whole.count(text), name))
                missed += 1
                continue
            path = os.path.join(lab, "broken-%02d.py" % number)
            with open(path, "w") as out:
                out.write(whole.replace(text, instead))
            done = subprocess.run([sys.executable, "-I", os.path.abspath(__file__), "--tool", path],
                                  capture_output=True, text=True, errors="replace")
            caught = sorted(set(re.findall(r"^(?:FAIL|ERROR): (\w+)", done.stderr, re.M)))
            ran = re.search(r"^Ran (\d+) tests", done.stderr, re.M)
            if done.returncode == 0 or not caught or not ran:
                missed += 1
                print("NOT CAUGHT: %s" % name)
            else:
                print("Caught: %s, by %d of %s tests: %s" % (name, len(caught), ran.group(1), ", ".join(caught)), flush=True)
    print("Broken copies: %d; not caught: %d" % (len(BROKEN), missed))
    return 1 if missed else 0


if __name__ == "__main__":
    if sys.argv[1:] == ["--broken"]:
        sys.exit(run_broken())
    if sys.argv[1:2] == ["--tool"]:
        TOOL = os.path.abspath(sys.argv[2])
        del sys.argv[1:3]
    unittest.main()
