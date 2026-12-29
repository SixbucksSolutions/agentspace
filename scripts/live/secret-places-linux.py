"""Finds every place on a new Linux host where a secret lies or could lie, and names it, never its value (#0651).

RFC 2119 keywords; the capitals are load-bearing. Process tool, not product. secret-places.py sends it to the host and
runs it there as root; secret-places.json judges what it finds.

- It MUST change nothing and write no file.
- It MUST NOT print a value, a part of one, its length or its hash, in an error either: an exception is told by its
  type's name alone. The values of the host's own token files are held in memory alone, to find their copies.
- What it did not read is a find of the kind `unread`, so that it never counts as clean.
- A size is told only for what is left over or was not read: elsewhere it would tell a value's length.
- A package's own file outside the always-read folders is passed over only while it is as the package shipped it.
- --root names a made-up tree for the tests. With it, nothing outside that tree is read: processes come from
  <root>/proc, the journal from --journal alone.
- It starts journalctl alone, and ends only that one.
"""

import argparse
import bz2
import concurrent.futures
import glob
import grp
import gzip
import hashlib
import io
import json
import lzma
import os
import pwd
import re
import shlex
import stat
import subprocess
import sys
import tarfile
import threading
import time
import zipfile
import zlib
from collections.abc import Callable, Sequence
from typing import IO, Any, TypeAlias

try:
    from compression import zstd  # pyright: ignore[reportMissingTypeStubs]  # 3.14 has it
except ImportError:
    zstd = None

# What gives bytes by `read`; what a file that can be sought is; and the folders that the walk has yet to list, each
# with its parent and the names that the parent's listing gave.
Source: TypeAlias = "IO[bytes] | io.BufferedIOBase | Bounded | Inflated | Behind"
Seekable: TypeAlias = "io.BufferedReader | io.BytesIO"
Stack: TypeAlias = "list[tuple[str, str | None, set[str] | None]]"

CHUNK, OVERLAP = 1 << 20, 16384
MOST_FILE, MOST_JOURNAL, MOST_UNPACKED = 32 << 20, 100 << 20, 128 << 20
MOST_FINDS, MOST_TOLD, MOST_SECONDS, MOST_DEPTH, MOST_MEMBERS = 3000, 100, 170, 2, 5000
MOST_COMPARE = 100  # Seconds for comparing packages' files with what they shipped.
LEAST_VALUE = 12

ALWAYS = ("/home/", "/root/", "/etc/", "/var/", "/tmp/", "/run/", "/opt/", "/usr/local/", "/dev/shm/")  # noqa: S108  # Folders that are read, and no file is made there
PSEUDO = ("/proc/", "/sys/", "/dev/")
LEFTOVER_ROOTS = ("/tmp/", "/var/tmp/", "/home/ubuntu/")  # noqa: S108  # Folders that are read, not written to
ARCHIVES = (".tar", ".tgz", ".tar.gz", ".tar.xz", ".tar.zst", ".tar.bz2", ".zip", ".7z", ".gz", ".xz", ".zst")
SETUP_STATE = "/run/agentspace-setup/"
TOKEN_FILES = (".config/localswim/bot.env", ".config/agentspace/github.env")
NAMES = frozenset(
    (
        ".credentials.json",
        "auth.json",
        "bot.env",
        "github.env",
        "hosts.yml",
        ".git-credentials",
        ".netrc",
        ".npmrc",
        ".pypirc",
        "credentials",
        "credentials.json",
        "credentials.toml",
        "leases.json",
        "server-state.conf",
        "tailscaled.state",
        "tailscale-join-key",
    )
)
HISTORIES = frozenset(
    (
        ".bash_history",
        ".zsh_history",
        ".sh_history",
        ".ash_history",
        "fish_history",
        ".mysql_history",
        ".psql_history",
        ".python_history",
        ".node_repl_history",
        "ConsoleHost_history.txt",
    )
)

B = rb"(?<![A-Za-z0-9])"
SHAPES = tuple(
    (kind, literals, re.compile(pattern))
    for kind, literals, pattern in (
        (
            "private-key",
            (b"PRIVATE KEY",),
            (
                rb"-----BEGIN [A-Z0-9 ]{0,40}PRIVATE KEY(?: BLOCK)?-----(?:\r|\n|\\r|\\n)+"
                rb"(?:[A-Za-z][A-Za-z0-9-]{0,40}:[^\r\n\\]{0,200}(?:\r|\n|\\r|\\n)+){0,8}[ \t]*[A-Za-z0-9+/]{32}"
            ),
        ),
        (
            "ssh-certificate",
            (b"-cert-v01@openssh.com",),
            (
                rb"(?:ssh-(?:rsa|dss|ed25519)|ecdsa-sha2-nistp[0-9]+|sk-[a-z0-9-]{1,40})-cert-v01@openssh\.com[ \t]+"
                rb"AAAA[A-Za-z0-9+/=]{100}"
            ),
        ),
        (
            "github-token",
            (b"ghp_", b"gho_", b"ghu_", b"ghs_", b"ghr_", b"github_pat_"),
            B + rb"(?:gh[pousr]_[A-Za-z0-9]{30}|github_pat_[A-Za-z0-9_]{30})",
        ),
        ("anthropic-key", (b"sk-ant-",), B + rb"sk-ant-[A-Za-z0-9_-]{20}"),
        (
            "openai-key",
            (b"sk-", b"sess-"),
            B + rb"(?:sk-(?!ant-|ssh-|ecdsa-)(?=[A-Za-z0-9_-]{0,200}?[0-9])[A-Za-z0-9_-]{20}"
            rb"|sess-(?=[A-Za-z0-9]{0,200}?[0-9])[A-Za-z0-9]{24})",
        ),
        ("aws-key-id", (b"AKIA", b"ASIA"), rb"(?<![A-Za-z0-9])(?:AKIA|ASIA)[A-Z0-9]{16}(?![A-Za-z0-9])"),
        (
            "tailscale-key",
            (b"tskey-",),
            rb"tskey-(?:(?:auth|api|client|scim|webhook)-[A-Za-z0-9-]{10}|[A-Za-z0-9]{16})",
        ),
        ("tailscale-node-key", (b"privkey:",), rb"privkey:[0-9a-f]{64}"),
        ("jwt", (b"eyJ",), B + rb"eyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8}"),
        (
            "slack-token",
            (b"xox", b"xapp-"),
            B + rb"(?:xox[abeoprs]-(?=[A-Za-z-]{0,60}?[0-9])[A-Za-z0-9-]{10}|xapp-[0-9]-[A-Za-z0-9-]{20})",
        ),
        ("pypi-token", (b"pypi-",), B + rb"pypi-[A-Za-z0-9_-]{50}"),
        ("npm-token", (b"npm_",), rb"(?<![A-Za-z0-9])npm_[A-Za-z0-9]{36}"),
    )
)
AUTHORIZATION = re.compile(
    rb"authorization\\?[\"']?[ \t]*[:=][ \t]*\\?[\"']?(?:(?:bearer|basic|token|apikey)[ \t]+)?"
    rb"(?=[a-z._~+/=-]{0,200}?[0-9])[a-z0-9._~+/=-]{16}"
)
URL = re.compile(rb"://[A-Za-z0-9._%+~-]{0,64}:[^\s/@:'\"<>`$\\{}()\[\],;|*]{3,128}@[A-Za-z0-9\[]")
KEYWORD = re.compile(
    rb"token|secret|passw(?:or)?d|api[_-]?key|passphrase|private[_-]?key|sshpass|auth_?key|_pat(?![a-z])"
)
# UTF-16 text anywhere in a block, as a file that a later writer appended to in UTF-16 holds it.
WIDE = re.compile(rb"\0(?:[\t\r\n -~]\0){7}")
NAME_BYTES = frozenset(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_.-")
TAIL = re.compile(
    rb"(\\?[\"'])?([ \t]*)(=>|=|:)([ \t]*)"
    rb"(?:(\\?[\"'])((?:[^\"'\\\r\n]|\\[^\"'\r\n]){1,512})\\?[\"']|([^\s\"';|&<>`]{1,512}))"
)
# For names: a shape with all that runs on from it, and what follows a secret's name and `=`.
IN_NAMES = tuple(re.compile(pattern.pattern + rb"[A-Za-z0-9_+=-]*") for _, _, pattern in SHAPES)
NAMED_IN_NAMES = re.compile(
    rb"(?i)((?:token|secret|passw(?:or)?d|api[_-]?key|passphrase|private[_-]?key|sshpass|"
    rb"auth_?key|_pat(?![a-z]))[a-z0-9_.-]{0,40}=)[^/]+"
)
NOT_SECRETS = frozenset(
    (b"true", b"false", b"yes", b"no", b"none", b"null", b"unset", b"disabled", b"enabled", b"required", b"optional")
)
NOT_SECRET_NAMES = (
    b"file",
    b"path",
    b"dir",
    b"directory",
    b"url",
    b"uri",
    b"name",
    b"type",
    b"prompt",
    b"field",
    b"ttl",
    b"seconds",
    b"regex",
    b"pattern",
    b"env",
    b"var",
    b"publickeytoken",
)
PATH_VALUE = re.compile(rb"(?:~|[A-Za-z]:)?[/\\](?:[\w.-]+[/\\])+[\w.-]*")
# A variable's name that says that it holds a secret. PAT and AUTH are words of their own, so that PATH and
# XAUTHORITY are not.
ENVIRONMENT_NAME = re.compile(
    r"TOKEN|SECRET|PASSWORD|PASSWD|API_?KEY|ACCESS_KEY|PRIVATE_KEY|CREDENTIAL|"
    r"CONN(?:ECTION)?_?STR|AUTH(?!ORIT|OR)|(?<![A-Za-z])PAT(?![A-Za-z])|SSHPASS|PASSPHRASE",
    re.I,
)
# Endings of a name that says what its value is about, and so is no secret.
NOT_SECRET_SETTINGS = NOT_SECRET_NAMES + (b"sock", b"socket", b"mode", b"method", b"provider", b"stdin", b"id")
OPTION = re.compile(
    rb"(?i)(?:^|[ \t\"'])--?((?:[a-z0-9]+-)*(?:password|passwd|token|secret|auth-?key|api-?key)"
    rb"(?:-[a-z0-9]+)*)(?:=|[ \t]+)(?:\"([^\"\r\n]{1,512})\"|'([^'\r\n]{1,512})'|([^\s\"'|;&<>`]{1,512}))"
)
USER_PASSWORD = re.compile(
    rb"(?:^|[ \t])(?:-u|--user)(?:[ \t]+|=)[\"']?([A-Za-z][A-Za-z0-9._@\\+-]{0,128}):"
    rb"([^\s\"'|;&<>`]{4,512})"
)
ECHOED = re.compile(
    rb"\b(?:echo|printf(?:[ \t]+[\"']?%s(?:\\n)?[\"']?)?)(?:[ \t]+-[neE]+)*[ \t]+"
    rb"(?:\"([^\"\s]{4,512})\"|'([^'\s]{4,512})'|([^\s\"'|;&<>`]{4,512}))[ \t]*\|([^\r\n]{0,200})"
)
STDIN_READERS = re.compile(
    rb"--password-stdin|--with-token|--token-stdin|\bchpasswd\b|\bsudo[ \t]+-S\b|passwd[ \t]+--stdin"
)
# The password that sshpass and MySQL's programs take after -p. MySQL's is one only when nothing stands between.
ATTACHED = (
    re.compile(
        rb"\bsshpass\b(?:[ \t]+-[ev]\b|[ \t]+-[fdP][ \t]*[^\s;|&]+)*[ \t]+-p[ \t]*"
        rb"(?:\"([^\"\r\n]{1,512})\"|'([^'\r\n]{1,512})'|([^\s\"'|;&<>`]{1,512}))"
    ),
    re.compile(
        rb"\b(?:mysql|mysqldump|mysqladmin|mariadb|mariadb-dump)\b[^|;&\r\n]{0,400}?[ \t]-p"
        rb"(?:\"([^\"\r\n]{1,512})\"|'([^'\r\n]{1,512})'|([^\s\"'|;&<>`]{1,512}))"
    ),
)

# Options that only say how a secret is asked for or handled, so that what follows them is none.
FLAGS = re.compile(rb"(?:no|disabled?|ask|expire|lock|unlock|delete|with|allow|require|need|skip|show|prompt)-")
PLACEHOLDERS = frozenset(
    (
        b"password",
        b"passwd",
        b"pass",
        b"token",
        b"secret",
        b"yourpassword",
        b"yourtoken",
        b"given",
        b"provided",
        b"specified",
        b"required",
        b"option",
        b"argument",
        b"value",
        b"string",
    )
)
MORE_WORDS = re.compile(rb"[ \t]+[a-z]+(?![^ \t.,;:])")
COMMAND_WORDS = (
    b"passw",
    b"token",
    b"secret",
    b"auth-key",
    b"authkey",
    b"api-key",
    b"apikey",
    b"sshpass",
    b"mysql",
    b"mariadb",
    b"curl",
    b"echo",
    b"printf",
)
# Files that hold commands as they were written or run, when no package owns them.
SCRIPT_ENDS = (".sh", ".py", ".ps1", ".yml", ".yaml", ".service", ".conf", ".env")
COMMAND_FOLDERS = ("/var/log/", "/var/lib/cloud/", "/run/cloud-init/", "/run/agentspace-setup/")
KEY_STORES = (".pfx", ".p12", ".p8", ".jks", ".keystore")
MOST_AGAIN = 100  # Folders that are listed once more, because a name in them went.

FORMATS = (
    ("gzip", 0, b"\x1f\x8b\x08"),
    ("xz", 0, b"\xfd7zXZ\0"),
    ("zstd", 0, b"\x28\xb5\x2f\xfd"),
    ("zip", 0, b"PK\x03\x04"),
    ("zip", 0, b"PK\x05\x06"),
    ("7z", 0, b"7z\xbc\xaf\x27\x1c"),
    ("cab", 0, b"MSCF\0\0\0\0"),
    ("tar", 257, b"ustar"),
    ("ar", 0, b"!<arch>\n"),
    ("pack", 0, b"PACK\0\0\0"),
    ("cpio", 0, b"070701"),
    ("cpio", 0, b"070702"),
    ("cpio", 0, b"070707"),
    ("squashfs", 0, b"hsqs"),
    ("lz4", 0, b"\x04\x22\x4d\x18"),
    ("lz4", 0, b"\x02\x21\x4c\x18"),
    ("rpm", 0, b"\xed\xab\xee\xdb"),
    ("rar", 0, b"Rar!\x1a\x07"),
    ("lzop", 0, b"\x89LZO\0"),
    ("compress", 0, b"\x1f\x9d\x90"),
    ("zlib", 0, b"x\x01"),
    ("zlib", 0, b"x\x9c"),
    ("zlib", 0, b"x\xda"),
)
BZIP2 = re.compile(rb"BZh[1-9](?:1AY&SY|\x17rE8P\x90)")
LZMA_ALONE = re.compile(rb"\]\0\0.{2}(?:\xff{8}|.{5}\0\0\0)", re.S)
GIT_OBJECT = re.compile(rb"^(?:blob|commit|tree|tag) [0-9]{1,12}\0")
# A compressed stream or an archive carried inside a script or a program.
CARRIED = re.compile(rb"\x1f\x8b\x08[\x00-\x1f].{4}[\x00\x02\x04][\x00-\x0d\xff]|PK\x03\x04|\xfd7zXZ\0", re.S)


def packed(head: bytes) -> str:
    """The format that a file's first bytes say it is packed in, or nothing."""
    for form, at, mark in FORMATS:
        if head[at : at + len(mark)] == mark:
            return form
    return "bzip2" if BZIP2.match(head) else "lzma" if LZMA_ALONE.match(head) else ""


def is_archive(form: str, head: bytes) -> bool:
    """Whether a packed file is one that a set-up could have left: a git object and a static library are not."""
    return bool(form) and form not in ("zlib", "pack") and (form != "ar" or head[8:21] == b"debian-binary")


def first(stream: Source, most: int = 512) -> bytes:
    head = b""
    while len(head) < most:
        block = stream.read(most - len(head))
        if not block:
            break
        head += block
    return head


def literal(name: bytes, value: bytes, quoted: bool, spaced: bool) -> bool:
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


def held_literally(name: bytes, value: bytes) -> bool:
    """Whether what a variable or an option holds is itself the secret, and not where it is or how it is used."""
    v = value.strip().strip(b"\"'")
    low = v.lower()
    if len(v) < 4 or low in NOT_SECRETS or (v.isdigit() and len(v) < 10) or name.lower().endswith(NOT_SECRET_SETTINGS):
        return False
    if re.fullmatch(rb"\$\{?[A-Za-z_]\w*\}?|\$\(.*|%[A-Za-z_]\w*%|<.*>|[xX*.]+|[A-Z_]+|-.*", v):
        return False
    if PATH_VALUE.fullmatch(v) or re.fullmatch(rb"(?:/[\w.@-]+)+/?|(?:unix|tcp|file):.*|/[^:]*:/.*", v):
        return False
    return not re.fullmatch(rb"[A-Za-z][A-Za-z0-9+.-]*://[^@]*", v)  # A URL's password is a shape of its own.


def stands_for(value: bytes) -> bool:
    """Whether a value in a script or a log is code or a usage text's placeholder."""
    v = value.strip(b"\"'").rstrip(b",.:;)]}")
    return (
        v[:1] in (b"$", b"(", b"{", b"[", b"<")
        or len(v) < 4
        or v.lower() in PLACEHOLDERS
        or (v.isupper() and v.isalpha())
    )


def command_secret(line: bytes, written: bool = False) -> bool:
    """Whether a command line gives a secret as it is written. `written` is for a line of a script or a log, where
    a message or a usage text also names options."""
    for hit in OPTION.finditer(line):
        value = hit[2] or hit[3] or hit[4]
        if FLAGS.match(hit[1].lower()) or not held_literally(hit[1], value):
            continue
        if written:
            word = (
                hit[4] is not None
                and line[hit.end(1) : hit.end(1) + 1] != b"="
                and re.fullmatch(rb"[a-z]+(-[a-z]+)*", value)
            )
            if stands_for(value) or (word and MORE_WORDS.match(line, hit.end())):
                continue
        return True
    for hit in USER_PASSWORD.finditer(line):
        if written and (b"curl" not in line[: hit.start()] or stands_for(hit[2])):
            continue
        if hit[1] != hit[2] and not hit[2].isdigit() and held_literally(b"password", hit[2]):
            return True
    for pattern in ATTACHED:
        for hit in pattern.finditer(line):
            value = hit[1] or hit[2] or hit[3]
            if held_literally(b"password", value) and not (written and stands_for(value)):
                return True
    for hit in ECHOED.finditer(line):
        value = hit[1] or hit[2] or hit[3]
        if written and stands_for(value):
            continue
        token = (
            len(value) >= 16 and re.search(rb"[0-9]", value) and re.search(rb"[A-Za-z]", value) and b"://" not in value
        )
        if (token or STDIN_READERS.search(hit[4])) and held_literally(b"echo", value):
            return True
    return False


def written_commands(buf: bytes, low: bytes, final: bool) -> bool:
    """Whether a line of a script or a log gives a secret to a command. Only a line that names one is taken apart."""
    seen: set[int] = set()
    for word in COMMAND_WORDS:
        at = low.find(word)
        while at >= 0:
            start = max(low.rfind(b"\n", max(0, at - 4096), at) + 1, at - 4096)
            end = low.find(b"\n", at, at + 4096)
            # A line that the block's end cuts is read whole in the next block.
            cut = end < 0 and not final and len(buf) - start < OVERLAP
            end = end if end >= 0 else min(len(buf), at + 4096)
            if start not in seen and not cut:
                seen.add(start)
                if command_secret(buf[start:end].rstrip(b"\r"), written=True):
                    return True
            at = low.find(word, end + 1)
    return False


def line_start(buf: bytes, at: int, at_start: bool) -> bool:
    while at and buf[at - 1] in b" \t\"'-":
        at -= 1
    return buf[at - 1] in b"\r\n" if at else at_start


def assigned(buf: bytes, low: bytes, at_start: bool, final: bool) -> bool:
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
                    rest = buf[m.end() : m.end() + 40].lstrip(b" \t")
                    if len(value) < 8 or not (rest[:1] in (b"\r", b"\n", b"#") or (not rest and final)):
                        continue
        if literal(buf[start:end], value, quoted, bool(before or after)):
            return True
    return False


def scan(
    buf: bytes,
    at_start: bool,
    final: bool,
    have: set[str],
    values: Sequence[tuple[str, bytes]] = (),
    commands: bool = False,
) -> None:
    """Adds to `have` the kind of every shape that buf holds, and of every token file's value."""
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
    if commands and "secret-assignment" not in have and written_commands(buf, low, final):
        have.add("secret-assignment")
    for source, value in values:
        if value in buf:
            have.add(f"a copy of {source}'s value")


class Missed(Exception):
    """Something was not read, and why. The words are this program's own."""


class Bounded:
    """A stream that gives no more than what is left of the bound on unpacked size."""

    def __init__(self, stream: Source, left: list[int]) -> None:
        self.stream, self.left = stream, left

    def read(self, most: int = CHUNK) -> bytes:
        block = self.stream.read(most)
        self.left[0] -= len(block)
        if self.left[0] < 0:
            raise Missed(f"it unpacks past the bound of {MOST_UNPACKED >> 20} MiB")
        return block


class Inflated:
    """What one compressed stream holds, and no more: what follows its end is left unread."""

    def __init__(self, stream: "Source | View", form: str) -> None:
        self.stream = stream
        self.decoder = lzma.LZMADecompressor() if form == "xz" else zlib.decompressobj(31 if form == "gzip" else 15)

    def read(self, most: int = CHUNK) -> bytes:
        d = self.decoder
        while not d.eof:
            wants = getattr(d, "needs_input", True)
            block = getattr(d, "unconsumed_tail", b"") or (self.stream.read(1 << 14) if wants else b"")
            out = d.decompress(block, most)
            if out:
                return out
            if wants and not len(block) and not d.eof:
                raise EOFError
        return b""


class View:
    """Bytes in memory, given from a place in them without a copy of what follows."""

    def __init__(self, data: bytes, at: int) -> None:
        self.data, self.at = memoryview(data), at

    def read(self, most: int) -> memoryview:
        block = self.data[self.at : self.at + most]
        self.at += len(block)
        return block


class Behind:
    """A stream behind the first bytes already taken from it."""

    def __init__(self, head: bytes, stream: Source) -> None:
        self.head, self.stream = head, stream

    def read(self, most: int = CHUNK) -> bytes:
        if self.head:
            block, self.head = self.head[:most], self.head[most:]
            return block
        return self.stream.read(most)


class Look:
    def __init__(self, args: argparse.Namespace) -> None:
        self.root = os.path.abspath(args.root)
        self.args = args
        self.skip = [(re.compile(r["place"]), r["reason"]) for r in json.loads(args.rules)["skip"]]
        self.until = time.monotonic() + args.deadline
        self.finds: list[dict[str, str]] = []
        self.seen: set[tuple[str, str]] = set()
        self.notes: list[str] = []
        self.files_read, self.unread_told, self.unread_more, self.notes_more = 0, 0, 0, 0
        self.owned: set[str] = set()
        self.conf: set[str] = set()
        self.unchanged: set[str] = set()
        self.uncompared: set[str] = set()
        self.gitconfigs: list[tuple[str, os.stat_result]] = []
        self.units: list[str] = []
        self.values: list[tuple[str, bytes]] = []
        self.sources: set[str] = set()
        self.commands = False  # Whether what is being read holds commands.

    def real(self, path: str) -> str:
        return path if self.root == "/" else self.root + path

    def clock(self) -> None:
        if time.monotonic() > self.until:
            raise TimeoutError

    def clean(self, text: str) -> str:
        """A name is told as one line of text, and one that holds a secret's shape or value is told without it."""
        data = text.encode("utf-8", "backslashreplace")
        for _, value in self.values:
            data = data.replace(value, b"<value>")
        data = NAMED_IN_NAMES.sub(rb"\1<value>", data)
        for pattern in IN_NAMES:
            data = pattern.sub(b"<value>", data)
        return "".join(c if c.isprintable() else "?" for c in data.decode("utf-8", "replace"))[:400]

    def note(self, text: str) -> None:
        if text not in self.notes:
            if len(self.notes) < MOST_TOLD:
                self.notes.append(text)
            else:
                self.notes_more += 1

    def gone(self, path: str) -> None:
        self.note("Gone before it was read: " + self.clean(path))

    def find(self, kind: str, place: str, info: os.stat_result | None = None, why: str | None = None) -> None:
        place = self.clean(place)
        if (kind, place) in self.seen:
            return
        if len(self.finds) >= MOST_FINDS:
            raise OverflowError
        self.seen.add((kind, place))
        entry = {"kind": kind, "place": place, "owner": "", "group": "", "mode": "", "size": ""}
        if why:
            entry["why"] = why
        if info is not None:
            for key, lookup, number in (("owner", pwd.getpwuid, info.st_uid), ("group", grp.getgrgid, info.st_gid)):
                try:
                    entry[key] = lookup(number)[0]
                except KeyError:
                    entry[key] = str(number)
            entry["mode"] = f"{stat.S_IMODE(info.st_mode):04o}"
            # A token file's size would tell its value's length.
            if kind in ("leftover", "unread") and place not in self.sources:
                entry["size"] = str(info.st_size)
        self.finds.append(entry)

    def unread(self, place: str, why: str, info: os.stat_result | None = None) -> None:
        if ("unread", self.clean(place)) in self.seen:
            return
        if self.unread_told >= MOST_TOLD:
            self.unread_more += 1
            return
        self.unread_told += 1
        self.find("unread", place, info, why)

    # ---- Files ------------------------------------------------------------------------------------------------------

    def open(self, path: str) -> io.BufferedReader:
        """A regular file alone, so that nothing waits on a pipe or follows a link."""
        fd = os.open(self.real(path), os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            os.close(fd)
            raise OSError
        return os.fdopen(fd, "rb")

    def text(self, path: str, most: int = 1 << 20) -> list[str]:
        """A small file's lines. One past the bound is told as read in part."""
        with self.open(path) as f:
            data = f.read(most + 1)
        if len(data) > most:
            self.unread(path, "its settings were read in part")
        return data[:most].decode("utf-8", "replace").splitlines()

    def stream(self, read: Callable[[int], bytes], most: int, have: set[str]) -> tuple[bool, int, bool, int]:
        """Reads at most `most` bytes for the shapes. Gives (public alone, bytes, whether more was left, where the
        last byte that is not zero ends)."""
        tail, total, public, private, last, cut = b"", 0, False, False, 0, False
        while True:
            self.clock()
            if total < most:
                block = read(CHUNK)
            else:
                block, cut = b"", bool(read(1))
            if block.rstrip(b"\0"):
                last = total + len(block.rstrip(b"\0"))
            total += len(block)
            buf = tail + block
            at_start = total == len(buf)
            scan(buf, at_start, not block, have, self.values, self.commands)
            if b"\0" in buf and (buf[:2] in (b"\xff\xfe", b"\xfe\xff") or WIDE.search(buf)):
                scan(buf.replace(b"\0", b""), at_start, not block, have, self.values, self.commands)
            private = private or b"PRIVATE" in buf
            public = public or b"-----BEGIN CERTIFICATE-----" in buf or b"PUBLIC KEY-----" in buf
            if not block:
                return public and not private, total, cut, last
            tail = buf[-OVERLAP:]

    # ---- What is packed ---------------------------------------------------------------------------------------------

    @staticmethod
    def unpacked(f: Seekable, form: str) -> io.BufferedIOBase:
        f.seek(0)
        if form == "gzip":
            return gzip.GzipFile(fileobj=f, mode="rb")
        if form == "xz":
            return lzma.LZMAFile(f)
        if form == "bzip2":
            return bz2.BZ2File(f)
        if form == "lzma":
            return lzma.LZMAFile(f)
        if form == "zstd" and zstd is not None:
            return zstd.ZstdFile(f)
        raise Missed("its format is not opened")

    def look_into(self, f: Seekable, form: str, have: set[str], missed: set[str], left: list[int], depth: int) -> None:
        """Reads what is packed in f, a file that can be sought: every byte, then each file of an archive. What was not
        read is added to `missed`."""
        try:
            if form == "zip":
                f.seek(0)
                with zipfile.ZipFile(f) as z:
                    members = z.infolist()
                    if len(members) > MOST_MEMBERS:
                        raise Missed("it holds more files than are opened")
                    for one in members:
                        if one.flag_bits & 1:
                            missed.add("it holds an encrypted file")
                        elif not one.is_dir():
                            with z.open(one) as m:
                                self.member(Bounded(m, left), have, missed, left, depth)
            elif form == "tar":
                f.seek(0)
                _, _, cut, last = self.stream(f.read, MOST_UNPACKED, have)
                if cut:
                    raise Missed(f"it is past the bound of {MOST_UNPACKED >> 20} MiB")
                f.seek(0)
                self.tar(f, last, have, missed, left, depth)
            elif form == "ar":
                self.ar(f, have, missed, left, depth)
            elif form == "pack":
                self.pack(f, have, missed, left, depth)
            elif form == "zlib":
                f.seek(0)
                self.inflated(f, have, missed, left, depth)
            else:
                head = Bounded(self.unpacked(f, form), list(left)).read(512)
                inner = packed(head)
                if inner and inner != "tar":
                    self.nested(Bounded(self.unpacked(f, form), left), inner, have, missed, left, depth)
                    return
                _, total, _, last = self.stream(Bounded(self.unpacked(f, form), list(left)).read, MOST_UNPACKED, have)
                if inner == "tar":
                    self.tar(self.unpacked(f, form), last, have, missed, left, depth)
                left[0] -= total
        except Missed as e:
            missed.add(str(e))
        except (TimeoutError, OverflowError, MemoryError):
            raise
        except Exception:  # noqa: BLE001  # A damaged or cut archive raises many types, and their texts can hold a value
            missed.add("it is damaged or cut")

    def tar(
        self, stream: io.BufferedIOBase, last: int, have: set[str], missed: set[str], left: list[int], depth: int
    ) -> None:
        count = 0
        with tarfile.open(fileobj=stream, mode="r|") as tar:
            for one in tar:
                self.clock()
                tar.members = []  # pyright: ignore[reportAttributeAccessIssue]  # Emptied, so that memory stays small
                count += 1
                if count > MOST_MEMBERS:
                    raise Missed("it holds more files than are opened")
                if one.isfile():
                    with tar.extractfile(one) as m:  # pyright: ignore[reportOptionalContextManager]  # It is a file
                        self.member(m, have, missed, left, depth)
            end = tar.offset
        if last >= end + 512:
            raise Missed("it is damaged, or holds more than its own end says")

    def nested(self, stream: Source, form: str, have: set[str], missed: set[str], left: list[int], depth: int) -> None:
        """A packed file inside a packed file."""
        if depth >= MOST_DEPTH:
            missed.add("an archive inside an archive inside it is not opened")
            return
        data = io.BytesIO()
        while True:
            self.clock()
            block = stream.read(CHUNK)
            if not block:
                break
            data.write(block)
        data.seek(0)
        self.stream(data.read, MOST_UNPACKED, have)
        self.look_into(data, form, have, missed, left, depth + 1)

    def member(self, m: Source, have: set[str], missed: set[str], left: list[int], depth: int) -> None:
        head = first(m)
        if packed(head) == "zlib":
            self.inflated(Behind(head, m), have, missed, left, depth)
        else:
            self.inner(head, m, have, missed, left, depth)

    def inner(self, head: bytes, m: Source, have: set[str], missed: set[str], left: list[int], depth: int) -> None:
        form = packed(head)
        if form:
            self.nested(Behind(head, m), form, have, missed, left, depth)
        else:
            self.stream(Behind(head, m).read, MOST_UNPACKED, have)

    def inflated(self, stream: Source, have: set[str], missed: set[str], left: list[int], depth: int) -> None:
        """What a zlib stream holds. A git object's own first words are taken off, so that a packed blob is told."""
        plain = Bounded(Inflated(stream, "zlib"), left)
        head = GIT_OBJECT.sub(b"", first(plain), 1)
        self.inner(head, plain, have, missed, left, depth)

    def ar(self, f: Seekable, have: set[str], missed: set[str], left: list[int], depth: int) -> None:
        f.seek(8)
        count = 0
        while header := f.read(60):
            self.clock()
            count += 1
            if count > MOST_MEMBERS:
                raise Missed("it holds more files than are opened")
            if len(header) < 60 or header[58:] != b"`\n":
                raise Missed("it is damaged or cut")
            size = int(header[48:58])
            body = f.read(size + size % 2)
            if len(body) < size:
                raise Missed("it is damaged or cut")
            self.member(io.BytesIO(body[:size]), have, missed, left, depth)

    def pack(self, f: Seekable, have: set[str], missed: set[str], left: list[int], depth: int) -> None:
        """A git pack's objects, one after another. A change kept against another object is read as it stands."""
        f.seek(0)
        data = f.read()
        if data[4:8] not in (b"\0\0\0\2", b"\0\0\0\3"):
            raise Missed("its format is not opened")
        at = 12
        for _ in range(int.from_bytes(data[8:12], "big")):
            self.clock()
            byte = data[at]
            kind, at = byte >> 4 & 7, at + 1
            while byte & 0x80:
                byte, at = data[at], at + 1
            if kind == 6:  # How far back its base is.
                byte, at = data[at], at + 1
                while byte & 0x80:
                    byte, at = data[at], at + 1
            elif kind == 7:  # Its base's name.
                at += 20
            source = View(data, at)
            stream = Inflated(source, "zlib")
            plain = Bounded(stream, left)
            if kind == 3:  # A file's contents, which MAY be packed themselves. The others are git's own text.
                self.inner(first(plain), plain, have, missed, left, depth)
            else:
                self.stream(plain.read, MOST_UNPACKED, have)
            while plain.read():
                pass
            at = source.at - len(stream.decoder.unused_data)

    def carried(self, data: bytes, script: bool, have: set[str], missed: set[str]) -> None:
        """A compressed stream or a zip that a script or a program carries. A program's own code can hold such a mark by
        chance, so what does not open there is passed over."""
        left, count, zipped = [MOST_UNPACKED], 0, False
        for hit in CARRIED.finditer(data):
            self.clock()
            at = hit.start()
            if data[at] == 0x50:
                if not zipped:
                    zipped = True
                    try:
                        zipfile.ZipFile(io.BytesIO(data)).close()
                    except Exception:  # noqa: BLE001  # A program's marks are its own until the whole opens as a zip
                        if script:
                            missed.add("it carries a zip that is damaged or cut")
                    else:
                        self.look_into(io.BytesIO(data), "zip", have, missed, left, 1)
                continue
            form = "gzip" if data[at] == 0x1F else "xz"
            if form == "xz" and zlib.crc32(data[at + 6 : at + 8]) != int.from_bytes(data[at + 8 : at + 12], "little"):
                continue
            count += 1
            if count > MOST_MEMBERS:
                missed.add("it carries more files than are opened")
                return
            try:
                plain = Bounded(Inflated(View(data, at), form), left)
                head = first(plain)
                self.member(Behind(head, plain), have, missed, left, 1)
            except Missed as e:
                missed.add(str(e))
                return
            except (zlib.error, lzma.LZMAError, EOFError):
                if script:
                    missed.add("it carries a packed file that is damaged or cut")

    # ---- The walk ---------------------------------------------------------------------------------------------------

    def package_lists(self) -> None:
        folder = self.real("/var/lib/dpkg/info")
        if not os.path.isdir(folder):
            self.note("No package database was found, so every file was read")
            return
        for entry in os.scandir(folder):
            into = (
                self.owned if entry.name.endswith(".list") else self.conf if entry.name.endswith(".conffiles") else None
            )
            if into is None:
                continue
            with open(entry.path, errors="surrogateescape") as f:
                for line in f:
                    path = line.rstrip("\n").split(" ")[-1]
                    into.add(path)
                    if path.startswith(("/bin/", "/sbin/", "/lib/", "/lib64/", "/lib32/", "/libx32/")):
                        into.add("/usr" + path)

    def compare_packages(self) -> None:
        """Which of the packages' files outside the always-read folders are as they were shipped. The walk passes over
        those alone."""
        folder = self.real("/var/lib/dpkg/info")
        if not os.path.isdir(folder):
            return
        sums: dict[str, set[str]] = {}
        for entry in os.scandir(folder):
            if not entry.name.endswith(".md5sums"):
                continue
            with open(entry.path, errors="surrogateescape") as f:
                for line in f:
                    digest, _, path = line.rstrip("\n").partition("  ")
                    path = "/" + path.removeprefix("./")  # Some packages' lists, gh's among them, begin so.
                    for one in (path, "/usr" + path):
                        sums.setdefault(one, set()).add(digest)
        # A path behind a top folder that is a link, /bin among them, is read by its name under /usr alone.
        linked = {
            f"/{name}/"
            for name in ("bin", "sbin", "lib", "lib32", "lib64", "libx32")
            if os.path.islink(self.real("/" + name))
        }
        paths = [
            p
            for p in sums
            if p in self.owned
            and p not in self.conf
            and not p.startswith(ALWAYS + PSEUDO)
            and p[: p.find("/", 1) + 1] not in linked
            and not any(pattern.search(p) for pattern, _ in self.skip)
        ]
        until = min(self.until, time.monotonic() + MOST_COMPARE)

        def same(path: str) -> bool | None:
            if time.monotonic() > until:
                return None
            try:
                with self.open(path) as f:
                    return hashlib.file_digest(f, "md5").hexdigest() in sums[path]
            except OSError:
                return False

        with concurrent.futures.ThreadPoolExecutor(16) as pool:
            for path, said in zip(paths, pool.map(same, paths), strict=True):
                if said:
                    self.unchanged.add(path)
                elif said is None:
                    self.uncompared.add(path)
        if self.uncompared:
            self.unread("Files of installed packages", "they were not all compared with what was shipped, in time")

    def token_values(self) -> None:
        """The values that this host's own token files hold, so that a copy of one is found anywhere else."""
        homes = ["/root/"]
        if os.path.isdir(self.real("/home")):
            homes += [f"/home/{name}/" for name in sorted(os.listdir(self.real("/home")))]
        for path in (home + name for home in homes for name in TOKEN_FILES):
            try:
                lines = self.text(path)
            except (FileNotFoundError, NotADirectoryError):
                continue
            except OSError:
                self.unread(path, "its value could not be read, so no copy of it was searched for")
                continue
            self.sources.add(path)
            found = 0
            for line in lines:
                m = re.match(r"\s*(?:export\s+)?([A-Za-z_]\w*)=(.*)", line)
                value = m[2].strip().strip("\"'") if m else ""
                if m and ENVIRONMENT_NAME.search(m[1]) and len(value) >= LEAST_VALUE:
                    self.values.append((path, value.encode("utf-8", "replace")))
                    found += 1
            if not found:
                self.note("No copy was searched for, since no value to search for is in " + path)

    def skipped(self, path: str) -> bool:
        for pattern, reason in self.skip:
            if pattern.search(path):
                self.note("Skipped by rule: " + reason)
                return True
        return False

    def walk(self) -> None:
        roots = ["/", "/dev/shm/"]  # noqa: S108  # A folder that is read
        # Each folder with its parent and the names that the parent's listing gave.
        stack: Stack = [(root, None, None) for root in roots]
        again: dict[str, set[str]] = {}
        while stack:
            self.clock()
            folder, parent, siblings = stack.pop()
            try:
                entries = self.listing(folder)
            except FileNotFoundError:
                if folder not in roots:
                    self.gone(folder)
                    again.setdefault(parent, siblings)  # pyright: ignore[reportArgumentType]  # Only a root has neither
                continue
            except OSError:
                self.unread(folder, "the folder could not be listed")
                continue
            names = {entry.name for entry in entries}
            for entry in entries:
                if not self.entry(folder, entry, stack, names):
                    again.setdefault(folder, names)
        # A file that was renamed while the walk was there has a name that the first listing did not give.
        if len(again) > MOST_AGAIN:
            self.unread("Folders where names went", "not all of them were listed once more")
        for folder, names in list(again.items())[:MOST_AGAIN]:
            self.clock()
            try:
                entries = self.listing(folder)
            except FileNotFoundError:
                continue
            except OSError:
                self.unread(folder, "the folder could not be listed")
                continue
            new: Stack = []
            for entry in entries:
                if entry.name not in names:
                    self.entry(folder, entry, new, names)
            while new:
                self.clock()
                inside = new.pop()[0]
                try:
                    entries = self.listing(inside)
                except FileNotFoundError:
                    self.gone(inside)
                    continue
                except OSError:
                    self.unread(inside, "the folder could not be listed")
                    continue
                for entry in entries:
                    self.entry(inside, entry, new, set())

    def listing(self, folder: str) -> list[os.DirEntry[str]]:
        with os.scandir(self.real(folder)) as entries:
            return sorted(entries, key=lambda e: e.name)

    def entry(self, folder: str, entry: os.DirEntry[str], stack: Stack, names: set[str]) -> bool:
        """Reads one name of a folder. False when it went before it was read."""
        path = folder + entry.name
        try:
            if folder == SETUP_STATE:  # The list names what the set-up keeps here.
                self.find("leftover", path, entry.stat(follow_symlinks=False))
            if entry.is_symlink():
                return True
            if entry.is_dir(follow_symlinks=False):
                inside = path + "/"
                if inside in PSEUDO or self.skipped(inside):
                    return True
                if entry.name.startswith(".agentspace-setup.") or (
                    path.startswith(LEFTOVER_ROOTS) and entry.name.startswith(("agentspace-", ".agentspace-"))
                ):
                    self.find("leftover", path, entry.stat(follow_symlinks=False))
                stack.append((inside, folder, names))
            elif entry.is_file(follow_symlinks=False) and not self.skipped(path):
                self.file(path, entry.name, entry.stat(follow_symlinks=False))
        except FileNotFoundError:
            self.gone(path)
            return False
        except (TimeoutError, OverflowError, MemoryError):
            raise
        except OSError:
            self.unread(path, "it could not be read")
        return True

    def file(self, path: str, name: str, info: os.stat_result) -> None:
        if name in (".gitconfig", "gitconfig") or path.endswith(("/.git/config", "/.config/git/config")):
            self.gitconfigs.append((path, info))
        if "/systemd/" in path and name.endswith((".service", ".conf", ".socket", ".timer", ".mount")):
            self.units.append(path)
        owned = path in self.owned
        if owned and path not in self.conf and not path.startswith(ALWAYS):
            if path in self.unchanged or path in self.uncompared:
                return
            owned = False  # It is not what the package shipped.
        named = (
            name in NAMES
            or name.endswith((".pem", ".key", "-cert.pub"))
            or name.lower().endswith(KEY_STORES)
            or "/.aws/" in path
            or (name.startswith("id_") and not name.endswith(".pub"))
            or path.endswith("/.docker/config.json")
        )
        with self.open(path) as f:
            head = f.read(512)
        form = packed(head)
        # An archive is told by its first bytes, whatever its name. A package's own file is the package's.
        leftover = path.startswith(LEFTOVER_ROOTS) and (
            name.lower().endswith(ARCHIVES) or name.startswith(("agentspace-", ".agentspace-"))
        )
        if (is_archive(form, head) or leftover) and not owned:
            self.find("leftover", path, info)
        if info.st_size > MOST_FILE:
            self.unread(path, f"past the size limit of {MOST_FILE >> 20} MiB", info)
            if named:
                self.find("secret-file", path, info)
            return
        have: set[str] = set()
        missed: set[str] = set()
        self.commands = path.startswith(COMMAND_FOLDERS) or (
            not owned and (name.endswith(SCRIPT_ENDS) or head.startswith(b"#!"))
        )
        with self.open(path) as f:
            public, _, cut, _ = self.stream(f.read, MOST_FILE, have)
        if cut:
            missed.add("it grew past the size limit while it was read")
        if form:
            with self.open(path) as f:
                self.look_into(f, form, have, missed, [MOST_UNPACKED], 1)
        elif not owned and (head.startswith((b"#!", b"\x7fELF", b"MZ")) or info.st_mode & 0o111):
            with self.open(path) as f:
                self.carried(f.read(MOST_FILE), head.startswith(b"#!"), have, missed)
        self.commands = False
        if name in HISTORIES:
            with self.open(path) as f:
                for line in iter(lambda: f.readline(1 << 16), b""):
                    self.clock()
                    if command_secret(line):
                        have.add("secret-assignment")
                        break
        self.files_read += 1
        for kind in sorted(have):
            if kind != f"a copy of {path}'s value":
                self.find(kind, path, info)
        if missed:
            self.unread(path, "; ".join(sorted(missed)), info)
        if named and not (public and name.endswith((".pem", ".key"))):
            self.find("secret-file", path, info)

    # ---- What is not a file's content -------------------------------------------------------------------------------

    def git(self) -> None:
        for path, info in self.gitconfigs:
            try:
                lines = self.text(path)
            except FileNotFoundError:
                self.gone(path)
                continue
            except OSError:
                self.unread(path, "its git settings could not be read")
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

    def variable(self, where: str, name: str, value: bytes, by_name: bool = True) -> None:
        """A variable's value for the shapes, and its name for whether what it holds is a secret."""
        have: set[str] = set()
        scan(value, True, True, have, self.values)
        for kind in sorted(have):
            self.find(kind, f"{where}, variable {name}")
        if by_name and ENVIRONMENT_NAME.search(name) and held_literally(name.encode("utf-8", "replace"), value):
            self.find("environment-name", f"{where}, variable {name}")

    def environment_file(self, unit: str, value: str) -> None:
        optional = value.startswith("-")
        path = value.lstrip("-")
        if "%" in path or not path.startswith("/"):
            self.note("An EnvironmentFile= was not resolved, in unit " + self.clean(unit))
            return
        found = sorted(glob.glob(self.real(path)))
        if not found and not optional:
            self.note("An EnvironmentFile= names no file, in unit " + self.clean(unit))
        for one in found:
            shown = one if self.root == "/" else one[len(self.root) :]
            if shown in self.sources:
                continue
            try:
                lines = self.text(shown)
            except OSError:
                self.unread(shown, "a unit's EnvironmentFile could not be read")
                continue
            for line in lines:
                name, sep, held = line.strip().partition("=")
                if sep and not name.startswith(("#", ";")):
                    name = name.removeprefix("export ").strip()
                    self.variable(
                        f"Unit {unit}, file {shown}", name, held.strip().strip("\"'").encode("utf-8", "replace")
                    )

    def unit_names(self) -> None:
        for path in self.units:
            self.clock()
            try:
                lines = self.text(path)
            except FileNotFoundError:
                self.gone(path)
                continue
            except OSError:
                self.unread(path, "the unit could not be read")
                continue
            for line in lines:
                key, sep, value = line.strip().partition("=")
                key, value = key.strip(), value.strip()
                if key == "EnvironmentFile" and sep and value:
                    self.environment_file(path, value)
                if key != "Environment" or not sep:
                    continue
                try:
                    items = shlex.split(value)
                except ValueError:
                    items = value.split()
                for item in items:
                    name, _, held = item.partition("=")
                    self.variable(f"Unit {path}", name, held.encode("utf-8", "replace"))

    def processes(self) -> None:
        proc = self.real("/proc")
        if not os.path.isdir(proc):
            raise FileNotFoundError
        for pid in os.listdir(proc):
            self.clock()
            if not pid.isdigit() or (self.root == "/" and int(pid) == os.getpid()):
                continue
            try:
                with open(f"{proc}/{pid}/cmdline", "rb") as f:
                    line = f.read((1 << 17) + 1)
                with open(f"{proc}/{pid}/environ", "rb") as f:
                    environment = f.read((1 << 20) + 1)
            except (FileNotFoundError, ProcessLookupError):
                continue
            except OSError:
                self.unread(f"Process {pid}", "its command line or environment could not be read")
                continue
            words = line[: 1 << 17].split(b"\0")
            first = (words[0].split(b" ")[0] if words else b"").rstrip(b":").rsplit(b"/", 1)[-1]
            program = re.sub(r"[^A-Za-z0-9._+-]", "", self.clean(first.decode("utf-8", "replace")))[:40] or "unnamed"
            if len(line) > 1 << 17:
                self.unread(f"Command line of {program}", "read in part")
            if len(environment) > 1 << 20:
                self.unread(f"Environment of {program}", "read in part")
            # The look's own processes, sudo and python, have the session's variables, which are no finds by name.
            own = b"--rules" in words and any(w.rsplit(b"/", 1)[-1].startswith(b"python3") for w in words)
            for item in environment[: 1 << 20].split(b"\0"):
                name, _, held = item.partition(b"=")
                if held:
                    self.variable(f"Environment of {program}", name.decode("utf-8", "replace"), held, by_name=not own)
            line = b" ".join(words).strip()
            have: set[str] = set()
            scan(line, True, True, have, self.values)
            if command_secret(line):
                have.add("secret-assignment")
            for kind in sorted(have):
                self.find(kind, f"Command line of {program}")

    def journal(self) -> None:
        have: set[str] = set()
        self.commands = True
        try:
            if self.root != "/":
                if not self.args.journal:
                    return
                with open(self.args.journal, "rb") as f:
                    _, _, cut, _ = self.stream(f.read, MOST_JOURNAL, have)
            else:
                # The messages, then each command line that an entry was written under, once each.
                cut = self.journalctl(["--output=cat"], have)
                cut = self.journalctl(["--field=_CMDLINE"], have) or cut
        finally:
            self.commands = False
        for kind in sorted(have):
            self.find(kind, "Journal")
        if cut:
            self.unread("Journal", f"read in part, its first {MOST_JOURNAL >> 20} MiB")

    def journalctl(self, how: list[str], have: set[str]) -> bool:
        """Reads what one journalctl prints. Gives whether more was left."""
        child = subprocess.Popen(
            ["journalctl", "--no-pager", "--quiet", *how],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        timer = threading.Timer(max(1.0, self.until - time.monotonic()), child.kill)
        timer.start()
        try:
            _, _, cut, _ = self.stream(child.stdout.read, MOST_JOURNAL, have)  # pyright: ignore[reportOptionalMemberAccess]  # It was opened with a pipe
            if cut:
                child.kill()
            if child.wait(30) != 0 and not cut:
                raise ChildProcessError
            return cut
        finally:
            timer.cancel()
            if child.poll() is None:
                child.kill()
                child.wait()

    def document(self) -> dict[str, Any]:
        sections: dict[str, str] = {}

        def packages() -> None:
            self.package_lists()
            self.compare_packages()

        for name, step in (
            ("packages", packages),
            ("copies", self.token_values),
            ("walk", self.walk),
            ("git", self.git),
            ("units", self.unit_names),
            ("processes", self.processes),
            ("journal", self.journal),
        ):
            try:
                step()
                sections[name] = "ok"
            except BaseException as e:  # noqa: BLE001  # An exception's text can hold a value: its type's name alone
                sections[name] = "failed " + type(e).__name__
        notes = self.notes + ([f"{self.notes_more} more notes were not kept"] if self.notes_more else [])
        return {
            "v": "1",
            "system": "linux",
            "files_read": str(self.files_read),
            "count": str(len(self.finds)),
            "finds": self.finds,
            "unread_more": str(self.unread_more),
            "notes": notes,
            "sections": sections,
            "end": "end",
        }


def main() -> None:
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
    except Exception as e:  # noqa: BLE001  # The type's name alone
        print("SECRET-PLACES-FAILED " + type(e).__name__, flush=True)
        sys.exit(3)
