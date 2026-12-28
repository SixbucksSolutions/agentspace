"""Finds every place on a new Linux host where a secret lies or could lie, and names it, never its value (#0651).

RFC 2119 keywords; the capitals are load-bearing. Process tool, not product. secret-places.py sends it to the host and
runs it there as root; secret-places.json judges what it finds.

- It MUST change nothing and write no file.
- It MUST NOT print a value, a part of one, its length or its hash, in an error either: an exception is told by its
  type's name alone.
- --root names a made-up tree for the tests. With it, nothing outside that tree is read: processes come from
  <root>/proc, the journal from --journal alone.
- It starts journalctl alone, and ends only that one.
"""

import argparse
import grp
import gzip
import json
import os
import pwd
import re
import shlex
import stat
import subprocess
import sys
import threading
import time
import zlib

CHUNK, OVERLAP = 1 << 20, 16384
MOST_FILE, MOST_JOURNAL = 32 << 20, 100 << 20
MOST_FINDS, MOST_TOLD, MOST_SECONDS = 3000, 100, 170

ALWAYS = ("/home/", "/root/", "/etc/", "/var/", "/tmp/", "/run/", "/opt/", "/usr/local/", "/dev/shm/")
PSEUDO = ("/proc/", "/sys/", "/dev/")
LEFTOVER_ROOTS = ("/tmp/", "/var/tmp/", "/home/ubuntu/")
ARCHIVES = (".tar", ".tgz", ".tar.gz", ".tar.xz", ".tar.zst", ".tar.bz2", ".zip", ".7z", ".gz", ".xz", ".zst")
NAMES = frozenset((".credentials.json", "auth.json", "bot.env", "github.env", "hosts.yml", ".git-credentials", ".netrc",
                   ".npmrc", ".pypirc", "credentials", "credentials.json", "credentials.toml", "leases.json",
                   "server-state.conf", "tailscaled.state", "tailscale-join-key"))

B = rb"(?<![A-Za-z0-9])"
SHAPES = tuple((kind, literals, re.compile(pattern)) for kind, literals, pattern in (
    ("private-key", (b"PRIVATE KEY",),
     rb"-----BEGIN [A-Z0-9 ]{0,40}PRIVATE KEY(?: BLOCK)?-----(?:\r|\n|\\r|\\n)+"
     rb"(?:[A-Za-z][A-Za-z0-9-]{0,40}:[^\r\n\\]{0,200}(?:\r|\n|\\r|\\n)+){0,8}[ \t]*[A-Za-z0-9+/]{32}"),
    ("ssh-certificate", (b"-cert-v01@openssh.com",),
     rb"(?:ssh-(?:rsa|dss|ed25519)|ecdsa-sha2-nistp[0-9]+|sk-[a-z0-9-]{1,40})-cert-v01@openssh\.com[ \t]+"
     rb"AAAA[A-Za-z0-9+/=]{100}"),
    ("github-token", (b"ghp_", b"gho_", b"ghu_", b"ghs_", b"ghr_", b"github_pat_"),
     B + rb"(?:gh[pousr]_[A-Za-z0-9]{30}|github_pat_[A-Za-z0-9_]{30})"),
    ("anthropic-key", (b"sk-ant-",), B + rb"sk-ant-[A-Za-z0-9_-]{20}"),
    ("openai-key", (b"sk-", b"sess-"),
     B + rb"(?:sk-(?!ant-|ssh-|ecdsa-)(?=[A-Za-z0-9_-]{0,200}?[0-9])[A-Za-z0-9_-]{20}"
     rb"|sess-(?=[A-Za-z0-9]{0,200}?[0-9])[A-Za-z0-9]{24})"),
    ("aws-key-id", (b"AKIA", b"ASIA"), rb"(?<![A-Za-z0-9])(?:AKIA|ASIA)[A-Z0-9]{16}(?![A-Za-z0-9])"),
    ("tailscale-key", (b"tskey-",), rb"tskey-(?:(?:auth|api|client|scim|webhook)-[A-Za-z0-9-]{10}|[A-Za-z0-9]{16})"),
    ("tailscale-node-key", (b"privkey:",), rb"privkey:[0-9a-f]{64}"),
    ("jwt", (b"eyJ",), B + rb"eyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8}"),
    ("slack-token", (b"xox", b"xapp-"),
     B + rb"(?:xox[abeoprs]-(?=[A-Za-z-]{0,60}?[0-9])[A-Za-z0-9-]{10}|xapp-[0-9]-[A-Za-z0-9-]{20})"),
    ("pypi-token", (b"pypi-",), B + rb"pypi-[A-Za-z0-9_-]{50}"),
    ("npm-token", (b"npm_",), rb"(?<![A-Za-z0-9])npm_[A-Za-z0-9]{36}"),
))
AUTHORIZATION = re.compile(rb"authorization\\?[\"']?[ \t]*[:=][ \t]*\\?[\"']?(?:(?:bearer|basic|token|apikey)[ \t]+)?"
                           rb"(?=[a-z._~+/=-]{0,200}?[0-9])[a-z0-9._~+/=-]{16}")
URL = re.compile(rb"://[A-Za-z0-9._%+~-]{0,64}:[^\s/@:'\"<>`$\\{}()\[\],;|*]{3,128}@[A-Za-z0-9\[]")
KEYWORD = re.compile(rb"token|secret|passw(?:or)?d|api[_-]?key")
NAME_BYTES = frozenset(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_.-")
TAIL = re.compile(rb"(\\?[\"'])?([ \t]*)(=>|=|:)([ \t]*)"
                  rb"(?:(\\?[\"'])((?:[^\"'\\\r\n]|\\[^\"'\r\n]){1,512})\\?[\"']|([^\s\"';|&<>`]{1,512}))")
# For names: a shape with all that runs on from it, and what follows a secret's name and `=`.
IN_NAMES = tuple(re.compile(pattern.pattern + rb"[A-Za-z0-9_+=-]*") for _, _, pattern in SHAPES)
NAMED_IN_NAMES = re.compile(rb"(?i)((?:token|secret|passw(?:or)?d|api[_-]?key)[a-z0-9_.-]{0,40}=)[^/]+")
NOT_SECRETS = frozenset((b"true", b"false", b"yes", b"no", b"none", b"null", b"unset", b"disabled", b"enabled",
                         b"required", b"optional"))
NOT_SECRET_NAMES = (b"file", b"path", b"dir", b"directory", b"url", b"uri", b"name", b"type", b"prompt", b"field",
                    b"ttl", b"seconds", b"regex", b"pattern", b"env", b"var")
PATH_VALUE = re.compile(rb"(?:~|[A-Za-z]:)?[/\\](?:[\w.-]+[/\\])+[\w.-]*")
ENVIRONMENT_NAME = re.compile(r"TOKEN|SECRET|PASSWORD|PASSWD|API_?KEY|ACCESS_KEY|PRIVATE_KEY", re.I)
FLAG = re.compile(rb"(?i)(?:^| )--?[a-z-]{0,40}(?:token|secret|password|api-?key)[a-z-]{0,20} +(?!-)[^ ]{6}")


def literal(name, value, quoted, spaced):
    """Whether a value written after a secret's name is one, and not a placeholder, a setting or a piece of code."""
    v = value if quoted else value.rstrip(b",);]}")
    low, name = v.lower(), name.lower()
    if len(v) < 4 or v[:1] in (b"$", b"%", b"<", b"{", b"[", b"(", b"*", b"=", b"@"):
        return False
    if low in NOT_SECRETS or (v.isdigit() and len(v) < 10) or name.endswith(NOT_SECRET_NAMES):
        return False
    if PATH_VALUE.fullmatch(v) or re.fullmatch(rb"[xX*.]+", v) or low == name.strip(b"-_."):
        return False
    if quoted:  # A quote that ends the name's own text opens no value.
        return v[:1] not in (b",", b")", b";", b" ") and not re.fullmatch(rb"[A-Z_]+", v)
    if b"(" in v or re.fullmatch(rb"[A-Za-z_]+(?:\.[A-Za-z_]+)+", v) or (spaced and re.match(rb"[A-Za-z_][\w.]*\[", v)):
        return False
    return not (spaced and re.fullmatch(rb"[A-Za-z_][A-Za-z_.-]*", v))


def line_start(buf, at, at_start):
    while at and buf[at - 1] in b" \t\"'-":
        at -= 1
    return buf[at - 1] in b"\r\n" if at else at_start


def assigned(buf, low, at_start, final):
    """Whether a name that holds TOKEN, SECRET, PASSWORD or API_KEY is given a literal value anywhere in buf."""
    for hit in KEYWORD.finditer(low):
        start, end = hit.start(), hit.end()
        while start and hit.start() - start < 80 and buf[start - 1] in NAME_BYTES:
            start -= 1
        while end < len(buf) and end - hit.end() < 80 and buf[end] in NAME_BYTES:
            end += 1
        m = TAIL.match(buf, end)
        if not m:
            continue
        named, before, op, after, opened, inside, bare = m.groups()
        quoted = opened is not None
        value = inside if quoted else bare
        if op == b":":
            if not (named and quoted):
                if not line_start(buf, start, at_start):
                    continue
                if not quoted:
                    rest = buf[m.end():m.end() + 40].lstrip(b" \t")
                    if len(value) < 8 or not (rest[:1] in (b"\r", b"\n", b"#") or (not rest and final)):
                        continue
        if literal(buf[start:end], value, quoted, bool(before or after)):
            return True
    return False


def scan(buf, at_start, final, have):
    """Adds to `have` the kind of every shape that buf holds."""
    for kind, literals, pattern in SHAPES:
        if kind not in have and any(x in buf for x in literals) and pattern.search(buf):
            have.add(kind)
    low = buf.lower()
    if "authorization-header" not in have and b"authorization" in low and AUTHORIZATION.search(low):
        have.add("authorization-header")
    if "url-password" not in have and b"://" in buf and URL.search(buf):
        have.add("url-password")
    if "secret-assignment" not in have and assigned(buf, low, at_start, final):
        have.add("secret-assignment")


class Look:
    def __init__(self, args):
        self.root = os.path.abspath(args.root)
        self.args = args
        self.skip = [(re.compile(r["place"]), r["reason"]) for r in json.loads(args.rules)["skip"]]
        self.until = time.monotonic() + args.deadline
        self.finds, self.seen, self.unreadable, self.notes = [], set(), [], []
        self.files_read = 0
        self.owned, self.conf = set(), set()
        self.gitconfigs, self.units = [], []

    def real(self, path):
        return path if self.root == "/" else self.root + path

    def clock(self):
        if time.monotonic() > self.until:
            raise TimeoutError

    @staticmethod
    def clean(text):
        """A name is told as one line of text, and one that holds a secret's shape is told without it."""
        text = text.encode("utf-8", "backslashreplace").decode("utf-8")
        data = NAMED_IN_NAMES.sub(rb"\1<value>", text.encode())
        for pattern in IN_NAMES:
            data = pattern.sub(b"<value>", data)
        return "".join(c if c.isprintable() else "?" for c in data.decode("utf-8", "replace"))[:400]

    def told(self, what, text):
        if len(what) < MOST_TOLD and text not in what:
            what.append(text)

    def find(self, kind, place, info=None):
        place = self.clean(place)
        if (kind, place) in self.seen:
            return
        if len(self.finds) >= MOST_FINDS:
            raise OverflowError
        self.seen.add((kind, place))
        entry = {"kind": kind, "place": place, "owner": "", "group": "", "mode": "", "size": ""}
        if info is not None:
            for key, lookup, number in (("owner", pwd.getpwuid, info.st_uid), ("group", grp.getgrgid, info.st_gid)):
                try:
                    entry[key] = lookup(number)[0]
                except KeyError:
                    entry[key] = str(number)
            entry["mode"] = f"{stat.S_IMODE(info.st_mode):04o}"
            entry["size"] = str(info.st_size)
        self.finds.append(entry)

    # ---- Files ------------------------------------------------------------------------------------------------------

    def open(self, path):
        """A regular file alone, so that nothing waits on a pipe or follows a link."""
        fd = os.open(self.real(path), os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            os.close(fd)
            raise OSError
        return os.fdopen(fd, "rb")

    def stream(self, read, most):
        have, tail, total, wide, public, private = set(), b"", 0, None, False, False
        while True:
            self.clock()
            block = read(CHUNK) if total < most else b""
            total += len(block)
            if wide is None:
                odd, even = block[1:4096:2], block[0:4096:2]
                wide = block[:2] in (b"\xff\xfe", b"\xfe\xff") or any(
                    len(half) > 8 and half.count(0) > len(half) * 0.7 for half in (odd, even))
            buf = tail + block
            at_start = total == len(buf)
            scan(buf, at_start, not block, have)
            if wide:
                scan(buf.replace(b"\0", b""), at_start, not block, have)
            private = private or b"PRIVATE" in buf
            public = public or b"-----BEGIN CERTIFICATE-----" in buf or b"PUBLIC KEY-----" in buf
            if not block:
                return have, public and not private, total
            tail = buf[-OVERLAP:]

    def package_lists(self):
        folder = self.real("/var/lib/dpkg/info")
        if not os.path.isdir(folder):
            self.told(self.notes, "No package database was found, so every file was read")
            return
        for entry in os.scandir(folder):
            into = self.owned if entry.name.endswith(".list") else self.conf if entry.name.endswith(".conffiles") else None
            if into is None:
                continue
            with open(entry.path, "r", errors="surrogateescape") as f:
                for line in f:
                    path = line.rstrip("\n").split(" ")[-1]
                    into.add(path)
                    if path.startswith(("/bin/", "/sbin/", "/lib/", "/lib64/", "/lib32/", "/libx32/")):
                        into.add("/usr" + path)

    def skipped(self, path):
        for pattern, reason in self.skip:
            if pattern.search(path):
                self.told(self.notes, "Skipped by rule: " + reason)
                return True
        return False

    def walk(self):
        stack = ["/", "/dev/shm/"]
        while stack:
            self.clock()
            folder = stack.pop()
            try:
                with os.scandir(self.real(folder)) as entries:
                    entries = sorted(entries, key=lambda e: e.name)
            except FileNotFoundError:
                continue
            except OSError:
                self.told(self.unreadable, self.clean(folder))
                continue
            for entry in entries:
                path = folder + entry.name
                try:
                    if entry.is_symlink():
                        continue
                    if entry.is_dir(follow_symlinks=False):
                        inside = path + "/"
                        if inside in PSEUDO or self.skipped(inside):
                            continue
                        if path.startswith(LEFTOVER_ROOTS) and entry.name.startswith(("agentspace-", ".agentspace-")):
                            self.find("leftover", path, entry.stat(follow_symlinks=False))
                        stack.append(inside)
                    elif entry.is_file(follow_symlinks=False) and not self.skipped(path):
                        self.file(path, entry.name, entry.stat(follow_symlinks=False))
                except FileNotFoundError:
                    continue
                except (PermissionError, IsADirectoryError):
                    self.told(self.unreadable, self.clean(path))
                except (TimeoutError, OverflowError, MemoryError):
                    raise
                except OSError:
                    self.told(self.unreadable, self.clean(path))

    def file(self, path, name, info):
        if name in (".gitconfig", "gitconfig") or path.endswith(("/.git/config", "/.config/git/config")):
            self.gitconfigs.append((path, info))
        if "/systemd/" in path and name.endswith((".service", ".conf", ".socket", ".timer", ".mount")):
            self.units.append(path)
        if path in self.owned and path not in self.conf and not path.startswith(ALWAYS):
            return
        if path.startswith(LEFTOVER_ROOTS):
            if name.lower().endswith(ARCHIVES) or name.startswith(("agentspace-", ".agentspace-")):
                self.find("leftover", path, info)
        named = (name in NAMES or name.endswith((".pem", ".key", "-cert.pub")) or "/.aws/" in path
                 or (name.startswith("id_") and not name.endswith(".pub")) or path.endswith("/.docker/config.json"))
        if info.st_size > MOST_FILE:
            self.told(self.notes, f"Skipped for its size, past {MOST_FILE >> 20} MiB: {self.clean(path)}")
            if named:
                self.find("secret-file", path, info)
            return
        with self.open(path) as f:
            have, public, _ = self.stream(f.read, MOST_FILE)
        if name.endswith((".gz", ".tgz")):
            try:
                with self.open(path) as raw, gzip.GzipFile(fileobj=raw) as f:
                    inside, _, total = self.stream(f.read, MOST_FILE)
                have |= inside
                if total >= MOST_FILE:
                    self.told(self.notes, f"Read in part, since it unpacks past the limit: {self.clean(path)}")
            except (gzip.BadGzipFile, zlib.error, EOFError, ValueError):
                self.told(self.unreadable, self.clean(path))
        self.files_read += 1
        for kind in sorted(have):
            self.find(kind, path, info)
        if named and not (public and name.endswith((".pem", ".key"))):
            self.find("secret-file", path, info)

    # ---- What is not a file's content -------------------------------------------------------------------------------

    def git(self):
        for path, info in self.gitconfigs:
            try:
                with self.open(path) as f:
                    lines = f.read(1 << 20).decode("utf-8", "replace").splitlines()
            except OSError:
                self.told(self.unreadable, self.clean(path))
                continue
            section = ""
            for line in lines:
                line = line.strip()
                if line.startswith("["):
                    words = line[1:].split("]")[0].split()
                    section = words[0].lower() if words else ""
                    continue
                key, _, value = line.partition("=")
                key, value = key.strip().lower(), value.strip().strip("\"'")
                if section == "credential" and key == "helper" and value:
                    self.find("git-credential-helper", path, info)
                if key == "extraheader" and value:
                    self.find("git-extraheader", path, info)

    def unit_names(self):
        for path in self.units:
            self.clock()
            try:
                with self.open(path) as f:
                    lines = f.read(1 << 20).decode("utf-8", "replace").splitlines()
            except OSError:
                self.told(self.unreadable, self.clean(path))
                continue
            for line in lines:
                key, sep, value = line.strip().partition("=")
                if key.strip() != "Environment" or not sep:
                    continue
                try:
                    items = shlex.split(value)
                except ValueError:
                    items = value.split()
                for item in items:
                    name, _, held = item.partition("=")
                    if held and ENVIRONMENT_NAME.search(name):
                        self.find("environment-name", f"Unit {path}, variable {name}")

    def processes(self):
        proc = self.real("/proc")
        if not os.path.isdir(proc):
            raise FileNotFoundError
        for pid in os.listdir(proc):
            self.clock()
            if not pid.isdigit() or (self.root == "/" and int(pid) == os.getpid()):
                continue
            try:
                with open(f"{proc}/{pid}/cmdline", "rb") as f:
                    words = f.read(1 << 17).split(b"\0")
                with open(f"{proc}/{pid}/environ", "rb") as f:
                    environment = f.read(1 << 20).split(b"\0")
            except (FileNotFoundError, ProcessLookupError):
                continue
            except OSError:
                self.told(self.unreadable, f"Process {pid}")
                continue
            first = (words[0].split(b" ")[0] if words else b"").rstrip(b":").rsplit(b"/", 1)[-1]
            program = re.sub(r"[^A-Za-z0-9._+-]", "", self.clean(first.decode("utf-8", "replace")))[:40] or "unnamed"
            for item in environment:
                name, _, held = item.partition(b"=")
                name = name.decode("utf-8", "replace")
                if held and ENVIRONMENT_NAME.search(name):
                    self.find("environment-name", f"Environment of {program}, variable {name}")
            line = b" ".join(words).strip()
            have = set()
            scan(line, True, True, have)
            if FLAG.search(line):
                have.add("secret-assignment")
            for kind in sorted(have):
                self.find(kind, f"Command line of {program}")

    def journal(self):
        if self.root != "/":
            if not self.args.journal:
                return
            with open(self.args.journal, "rb") as f:
                have, _, _ = self.stream(f.read, MOST_JOURNAL)
        else:
            child = subprocess.Popen(["journalctl", "--no-pager", "--quiet", "--output=cat"], stdin=subprocess.DEVNULL,
                                     stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
            timer = threading.Timer(max(1.0, self.until - time.monotonic()), child.kill)
            timer.start()
            try:
                have, _, total = self.stream(child.stdout.read, MOST_JOURNAL)
                if total >= MOST_JOURNAL:
                    child.kill()
                    self.told(self.notes, f"The journal was read in part, its first {MOST_JOURNAL >> 20} MiB")
                if child.wait(30) != 0 and total < MOST_JOURNAL:
                    raise ChildProcessError
            finally:
                timer.cancel()
                if child.poll() is None:
                    child.kill()
                    child.wait()
        for kind in sorted(have):
            self.find(kind, "Journal")

    def document(self):
        sections = {}
        for name, step in (("packages", self.package_lists), ("walk", self.walk), ("git", self.git),
                           ("units", self.unit_names), ("processes", self.processes), ("journal", self.journal)):
            try:
                step()
                sections[name] = "ok"
            except BaseException as e:  # An exception's text can hold a value, so its type's name alone is told.
                sections[name] = "failed " + type(e).__name__
        return {"v": "1", "system": "linux", "files_read": str(self.files_read), "count": str(len(self.finds)),
                "finds": self.finds, "unreadable": self.unreadable, "notes": self.notes, "sections": sections,
                "end": "end"}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--rules", default='{"skip":[]}')
    parser.add_argument("--root", default="/")
    parser.add_argument("--journal")
    parser.add_argument("--deadline", type=float, default=MOST_SECONDS)
    document = Look(parser.parse_args()).document()
    print("SECRET-PLACES " + json.dumps(document, ensure_ascii=True, separators=(",", ":")), flush=True)


if __name__ == "__main__":
    try:
        main()
    except Exception as e:  # The type's name alone.
        print("SECRET-PLACES-FAILED " + type(e).__name__, flush=True)
        sys.exit(3)
