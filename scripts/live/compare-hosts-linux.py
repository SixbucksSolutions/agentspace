#!/usr/bin/env python3
"""Runs as root on a new Linux host and prints what agentspace put there, as one line of JSON (#0651, D244 B8).

RFC 2119 keywords; the capitals are load-bearing. compare-hosts.py sends it; `sudo python3 -I - <PATH> <login PATH>`.

- It MUST change nothing on the host, and MUST NOT print what a file holds.
- A file that the list leaves unhashed has no size either, unless its entry says so.
- A regular file that is not hashed says whether it is empty, and no more of its length than that.
- A line that MAY hold a secret (of cron, fstab, apt's sources and sshd's commands) is told by one harmless word of it
  and 16 hex digits of the SHA-256 of the whole line, so that a difference is still seen.
- An item it cannot read is recorded as unreadable, and a section that fails says why. Neither MAY be left out.
- The line begins `COMPARE-HOSTS ` and every value in it is a string. A row is [fields, key]: the transport's mask
  takes out whatever follows a key named token, secret or password, so no such name MAY come before a value here.
"""

import glob
import grp
import hashlib
import json
import os
import pwd
import re
import socket
import stat
import subprocess
import sys
import time
from collections.abc import Callable, Sequence
from typing import Any

LISTS = None  # @LISTS@
SECONDS = 100
MOST_HASHED = 1024 * 1024 * 1024  # Claude Code's program is over 300 MiB.
MOST_NORMALISED = 1024 * 1024
MOST_ENTRIES = 30000
ROOTS = ["/etc", "/usr/local", "/opt", "/var/lib/agentspace", "/root", "/home/ubuntu"]
# The board's program. What its help says is compared, since its bytes MAY differ by the way it was built.
LOCALSWIM = "/usr/local/lib/localswim/localswim"
UNIT_TYPES = "service,timer,socket,path,target,mount,swap,automount"
# Files that hold something of the host's own, which the list permits to differ. What is left without it is compared too,
# as `rest`, so that another change in the file is still seen.
OWN_PART = {
    "/etc/netplan/50-cloud-init.yaml":  # A MAC address.
    re.compile(rb"(?<![0-9A-Fa-f:])(?:[0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}(?![0-9A-Fa-f:])")
}


class Failed(Exception):
    """A section could not be collected, in words that hold nothing of the host's."""


# One thing of the host, by field, and a section's rows: each a key and its fields.
Fields = dict[str, str]
Rows = list[tuple[str, Fields]]


def hidden(line: str, word: str) -> str:
    """A line that MAY hold a secret, as a hash of all of it and one word. The hash is first: the transport's mask takes
    out what follows a word such as `PASSWORD=`."""
    return f"#{hashlib.sha256(line.encode('utf-8', 'surrogateescape')).hexdigest()[:16]} {word}"


def assigned(text: str) -> str | None:
    """The name that a line or a word gives a value to, with its `=`, or None."""
    found = re.match(r"([A-Za-z_][A-Za-z0-9_]*)\s*=", text)
    return found[1] + "=" if found else None


def command_word(line: str, with_user: bool) -> str:
    """The command's own path or first word in a crontab's line, or the name it sets."""
    name = assigned(line)
    if name:
        return name
    parts = line.split()
    at = (1 if parts[0].startswith("@") else 5) + with_user
    word = parts[at] if len(parts) > at else ""
    return word if re.fullmatch(r"[A-Za-z0-9_.+/-]+", word) else "(a line)"


def plain(text: str) -> str:
    """A version or a path as the transport's mask leaves it alone: no dot between digits, no 12 digits in a row."""
    text = re.sub(r"(?<=\d)\.(?=\d)", "^", text)
    return re.sub(r"\d{11}(?=\d)", lambda m: m[0] + "`", text)


class Host:
    """What the collection needs to know of the host. `top` is empty on a host; a test puts a made-up tree there."""

    def __init__(
        self, lists: dict[str, Any], top: str = "", name: str | None = None, paths: Sequence[str] = ("", "")
    ) -> None:
        self.top, self.paths = top, paths
        self.home = "/home/ubuntu"
        self.trees: set[str] = {t["path"] for t in lists.get("trees", [])}
        self.unhashed = [re.compile(u["pattern"]) for u in lists.get("unhashed", [])]
        self.sized = [re.compile(u["pattern"]) for u in lists.get("unhashed", []) if u.get("size")]
        self.timed = [(re.compile(t["pattern"]), re.compile(t["line"].encode())) for t in lists.get("timed", [])]
        self.unordered = [re.compile(u["pattern"]) for u in lists.get("unordered", [])]
        self.project = lists.get("project", "")
        self.deadline = time.monotonic() + SECONDS
        self.swaps: list[tuple[str, str]] = []
        name = socket.gethostname() if name is None else name
        short = name.split(".")[0]
        if short:
            self.swaps.append(
                (r"(?<![A-Za-z0-9-])" + re.escape(short) + r"(?:\.[a-z0-9-]+)*(?![A-Za-z0-9-])", "<host>")
            )
        address = re.fullmatch(r"ip-(\d+)-(\d+)-(\d+)-(\d+)", short)
        if address:
            self.swaps.append((r"(?<![\d.])" + r"\.".join(address.groups()) + r"(?![\d])", "<host>"))
        if self.project:
            self.swaps.append((re.escape(self.project), "<project>"))
        self.swaps.append((r"(?<![A-Za-z0-9])i-(?:[0-9a-f]{17}|[0-9a-f]{8})(?![A-Za-z0-9])", "<instance>"))
        self.text_swaps = [(re.compile(p), to) for p, to in self.swaps]
        self.byte_swaps = [(re.compile(p.encode()), to.encode()) for p, to in self.swaps]

    def at(self, path: str) -> str:
        return self.top + path

    def normal(self, text: str) -> str:
        for pattern, to in self.text_swaps:
            text = pattern.sub(to, text)
        return text

    def normal_bytes(self, data: bytes, path: str = "") -> bytes:
        for pattern, to in self.byte_swaps:
            data = pattern.sub(to, data)
        for pattern, line in self.timed:  # Its lines that hold a time alone go. Every other line counts.
            if pattern.fullmatch(path):
                data = b"".join(x for x in data.splitlines(True) if not line.fullmatch(x.rstrip(b"\r\n")))
        if any(p.fullmatch(path) for p in self.unordered):  # Its writer puts the same lines in another order each time.
            data = b"".join(sorted(data.splitlines(True)))
        return data

    def left(self) -> float:
        left = self.deadline - time.monotonic()
        if left <= 0:
            raise Failed("The collection ran out of time")
        return left

    def run(self, argv: list[str], ok: tuple[int, ...] = (0,), cwd: str | None = None) -> str:
        """The program's output. It is ended when it outlasts its limit, by subprocess.run, which started it."""
        name = os.path.basename(argv[0])
        try:
            done = subprocess.run(
                argv,
                capture_output=True,
                stdin=subprocess.DEVNULL,
                timeout=min(30, self.left()),
                cwd=cwd,
                env={**os.environ, "LC_ALL": "C", "SYSTEMD_COLORS": "0", "RUSTUP_AUTO_INSTALL": "0"},
                check=False,
            )
        except FileNotFoundError:
            raise Failed(f"There is no {name}") from None
        except subprocess.TimeoutExpired:
            raise Failed(f"{name} did not end in time") from None
        if done.returncode not in ok:
            raise Failed(f"{name} exited {done.returncode}")
        return done.stdout.decode("utf-8", "replace")

    def read(self, path: str) -> str:
        with open(self.at(path), encoding="utf-8", errors="replace") as handle:
            return handle.read(MOST_NORMALISED)

    def read_all(self, path: str) -> str:
        try:
            with open(self.at(path), encoding="utf-8", errors="replace") as handle:
                return handle.read()
        except FileNotFoundError:
            return ""

    def lines(self, path: str) -> list[str]:
        """The lines that say something, or none when the file is not there."""
        try:
            text = self.read(path)
        except FileNotFoundError:
            return []
        return [
            self.normal(" ".join(line.split()))
            for line in text.splitlines()
            if line.strip() and not line.strip().startswith("#")
        ]

    def names(self, pattern: str) -> list[str]:
        return sorted(p[len(self.top) :] for p in glob.glob(self.at(pattern)))


# ---- Files ------------------------------------------------------------------------------------------------------------


def owner_of(number: int, lookup: Callable[[int], tuple[Any, ...]]) -> str:  # Any: an entry of a user or group
    try:
        return lookup(number)[0]
    except KeyError:
        return str(number)


def digest(path: str, host: Host, size: int, name: str = "") -> tuple[str, int]:
    """The SHA-256 and the size of a regular file, a small file with the host's own names taken out of it."""
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
    try:
        handle = os.open(path, flags | getattr(os, "O_NOATIME", 0))
    except PermissionError:
        handle = os.open(path, flags)
    with os.fdopen(handle, "rb") as source:
        if not stat.S_ISREG(os.fstat(source.fileno()).st_mode):
            raise OSError("it is no file any more")
        if size <= MOST_NORMALISED:
            data = host.normal_bytes(source.read(MOST_NORMALISED + 1), name)
            return hashlib.sha256(data).hexdigest(), len(data)
        whole = hashlib.sha256()
        for block in iter(lambda: source.read(1 << 20), b""):
            host.left()
            whole.update(block)
        return whole.hexdigest(), size


def entry(host: Host, path: str) -> Fields:
    """The fields of one thing in the file system."""
    try:
        info = os.lstat(host.at(path))
    except OSError:
        return {"state": "unreadable"}
    fields: Fields = {
        "owner": owner_of(info.st_uid, pwd.getpwuid),
        "group": owner_of(info.st_gid, grp.getgrgid),
        "mode": format(stat.S_IMODE(info.st_mode), "04o"),
    }
    if stat.S_ISLNK(info.st_mode):
        fields["type"] = "link"
        try:
            fields["target"] = plain(host.normal(os.readlink(host.at(path))))
        except OSError:
            fields["state"] = "unreadable"
    elif stat.S_ISDIR(info.st_mode):
        fields["type"] = "dir"
    elif stat.S_ISREG(info.st_mode):
        fields["type"], fields["size"] = "file", str(info.st_size)
        named = host.normal(path)
        if any(p.fullmatch(named) for p in host.unhashed):
            if not any(p.fullmatch(named) for p in host.sized):
                del fields["size"]  # The length of a secret is not told either.
        elif info.st_size > MOST_HASHED:
            fields["sha256"], fields["state"] = "too large to take", "unreadable"
        else:
            try:
                fields["sha256"], size = digest(host.at(path), host, info.st_size, path)
                fields["size"] = str(size)
                if path in OWN_PART:
                    with open(host.at(path), "rb") as source:
                        rest = OWN_PART[path].sub(b"<own>", host.normal_bytes(source.read(MOST_NORMALISED), path))
                    fields["rest"] = hashlib.sha256(rest).hexdigest()
            except OSError:
                fields["state"] = "unreadable"
        if "sha256" not in fields or "state" in fields:  # An emptied file MUST be seen where no hash shows it.
            fields["empty"] = "yes" if info.st_size == 0 else "no"
    else:
        fields["type"] = "other"
    return fields


def package_paths(host: Host) -> dict[str, str]:
    """Which package each path under the walked folders came in, by dpkg's own lists."""
    owners: dict[str, str] = {}
    for listed in host.names("/var/lib/dpkg/info/*.list"):
        name = "packages:" + plain(os.path.basename(listed)[: -len(".list")])
        for line in host.read(listed).splitlines():
            if line.startswith(("/etc/", "/usr/local/", "/opt/")):
                owners[line] = name
    return owners


def snap_of(path: str) -> str | None:
    base = os.path.basename(path).replace("\\x2d", "-")
    found = re.fullmatch(r"snap-(.+)-\d+\.mount", base) or re.fullmatch(
        r"snap\.([^.]+)\..+\.(?:service|timer|socket)", base
    )
    return "snaps:" + found[1] if found else None


def files(host: Host) -> Rows:
    owners = package_paths(host)
    rows: Rows = []
    waiting = list(reversed(ROOTS))
    while waiting:
        path = waiting.pop()
        host.left()
        if path in ROOTS and not os.path.lexists(host.at(path)):
            continue
        fields = entry(host, path)
        owner = owners.get(path) or snap_of(path)
        if owner:
            fields["pkg"] = owner
        if fields.get("type") == "dir":
            if path in host.trees:
                fields["inside"] = "not walked"
            else:
                try:
                    with os.scandir(host.at(path)) as found:
                        waiting.extend(sorted((path + "/" + e.name for e in found), reverse=True))
                except OSError:
                    fields["state"] = "unreadable"
        rows.append((host.normal(path), fields))
        if len(rows) > MOST_ENTRIES:
            raise Failed(f"There are more than {MOST_ENTRIES} files and folders")
    return rows


# ---- Packages and tools -----------------------------------------------------------------------------------------------


def installed(host: Host) -> list[list[str]]:
    out = host.run(["/usr/bin/dpkg-query", "-W", "-f", "${binary:Package}\t${Version}\t${db:Status-Abbrev}\n"])
    return [line.split("\t") for line in out.splitlines() if line.count("\t") == 2]


def packages(host: Host) -> Rows:
    return [(name, {"version": plain(version), "status": status.strip()}) for name, version, status in installed(host)]


def marks(host: Host) -> Rows:
    """Read from apt's own record, since apt-mark MAY write apt's caches."""
    automatic: set[tuple[str | None, str | None]] = set()
    for stanza in host.read_all("/var/lib/apt/extended_states").split("\n\n"):
        fields = dict(line.split(": ", 1) for line in stanza.splitlines() if ": " in line)
        if fields.get("Auto-Installed") == "1":
            automatic.add((fields.get("Package"), fields.get("Architecture")))
    out = host.run(
        ["/usr/bin/dpkg-query", "-W", "-f", "${binary:Package}\t${Package}\t${Architecture}\t${db:Status-Abbrev}\n"]
    )
    rows: Rows = []
    for line in out.splitlines():
        binary, name, arch, status = line.split("\t")
        if status.startswith("ii"):
            auto = (name, arch) in automatic or (arch == "all" and any(n == name for n, _ in automatic))
            rows.append((binary, {"mark": "auto" if auto else "manual"}))
    return rows


def apt_sources(host: Host) -> Rows:
    rows: Rows = []
    paths = ["/etc/apt/sources.list"] + host.names("/etc/apt/sources.list.d/*")
    for path in paths:
        if path.endswith((".list", ".sources")):
            for line in host.lines(path):
                word = line.split()[0]
                if word not in ("deb", "deb-src") and not re.fullmatch(r"[A-Za-z-]+:", word):
                    word = "(a line)"
                rows.append((f"{path}: {hidden(line, word)}", {"line": "there"}))
    return rows


def snaps(host: Host) -> Rows:
    """Read from /snap, since asking snapd would start it."""
    rows: Rows = []
    for path in host.names("/snap/*/current"):
        name = path.split("/")[2]
        try:
            revision = os.readlink(host.at(path))
            found = re.search(r"(?m)^version:\s*['\"]?([^'\"\n]+)", host.read(path + "/meta/snap.yaml"))
            rows.append((name, {"version": plain(f"{found[1] if found else 'unknown'} revision {revision}")}))
        except OSError:
            rows.append((name, {"state": "unreadable"}))
    return rows or [("(none)", {"count": "0"})]


def asked(host: Host, program: str) -> Fields:
    """`<program> --version` as the user whose program it is."""
    argv = [host.at(program), "--version"]
    if os.geteuid() == 0:
        argv = [
            "/usr/sbin/runuser",
            "-u",
            "ubuntu",
            "--",
            "/usr/bin/env",
            "HOME=" + host.home,
            "RUSTUP_AUTO_INSTALL=0",
        ] + argv
    out = host.run(argv).strip().splitlines()
    return {"version": plain(out[0])} if out else {"state": "unreadable"}


def help_of(host: Host, program: str) -> Fields:
    """A hash of what the program's help says, asked with no environment but a home that is not there."""
    argv = ["/usr/bin/env", "-i", "HOME=/nonexistent", host.at(program), "--help"]
    if os.geteuid() == 0:
        argv = ["/usr/sbin/runuser", "-u", "ubuntu", "--"] + argv
    try:
        said = host.run(argv, cwd="/")
    except (Failed, OSError):
        said = ""
    if not said.strip():
        return {"state": "unreadable"}
    return {"sha256": hashlib.sha256(host.normal(said).encode("utf-8", "surrogateescape")).hexdigest()}


def folders(host: Host, pattern: str) -> list[str]:
    return [p for p in host.names(pattern) if os.path.isdir(host.at(p))]


def tools(host: Host) -> Rows:
    rows: Rows = []
    home = host.home
    if os.path.lexists(host.at(LOCALSWIM)):
        rows.append(("localswim help", help_of(host, LOCALSWIM)))
    fnm = home + "/.local/share/fnm"
    if os.path.lexists(host.at(fnm + "/fnm")):
        rows.append(("fnm", version_or_unreadable(host, fnm + "/fnm")))
    node_versions = folders(host, fnm + "/node-versions/*")
    if node_versions:
        try:
            default = os.readlink(host.at(fnm + "/aliases/default"))
        except OSError:
            default = ""
        found = re.search(r"/node-versions/v([^/]+)", default)
        rows.append(("node", {"version": plain(found[1])} if found else {"state": "no default"}))
        rows.append(("node versions kept", {"count": str(len(node_versions))}))
        if found:
            modules = f"{fnm}/node-versions/v{found[1]}/installation/lib/node_modules"
            for path in host.names(modules + "/*/package.json") + host.names(modules + "/@*/*/package.json"):
                name = path[len(modules) + 1 : -len("/package.json")]
                try:
                    rows.append((f"npm {name}", {"version": plain(str(json.loads(host.read(path))["version"]))}))
                except (OSError, ValueError, KeyError):
                    rows.append((f"npm {name}", {"state": "unreadable"}))
    claude = home + "/.local/bin/claude"
    if os.path.islink(host.at(claude)):
        rows.append(("claude", {"version": plain(os.path.basename(os.readlink(host.at(claude))))}))
        rows.append(("claude versions kept", {"count": str(len(host.names(home + "/.local/share/claude/versions/*")))}))
    elif os.path.exists(host.at(claude)):
        rows.append(("claude", version_or_unreadable(host, claude)))
    uv = home + "/.local/bin/uv"
    if os.path.exists(host.at(uv)):
        rows.append(("uv", version_or_unreadable(host, uv)))
    for kind in ("tools", "python"):
        for path in folders(host, f"{home}/.local/share/uv/{kind}/*"):
            rows.append((f"uv {kind[:4]} {os.path.basename(path)}", {"there": "yes"}))
    rustup = home + "/.cargo/bin/rustup"
    if os.path.exists(host.at(rustup)):
        rows.append(("rustup", version_or_unreadable(host, rustup)))
    for path in folders(host, home + "/.rustup/toolchains/*"):
        name = re.sub(r"-(?:x86_64|aarch64)-.*$", "", os.path.basename(path))
        try:
            rows.append((f"rust {name}", {"version": plain(rustc_version(host, path))}))
            components = sorted(
                re.sub(r"-(?:x86_64|aarch64)-.*$", "", c) for c in host.lines(path + "/lib/rustlib/components")
            )
            rows.append((f"rust {name} components", {"list": " ".join(components)}))
        except OSError:
            rows.append((f"rust {name}", {"state": "unreadable"}))
    for line in host.lines(home + "/.rustup/settings.toml"):
        rows.append((f"rustup setting {line.split('=')[0].strip()}", {"value": line.partition("=")[2].strip()}))
    for line in host.lines(home + "/.cargo/.crates.toml"):
        found = re.match(r'"([^ "]+) ([^ "]+)', line)
        if found:
            rows.append((f"cargo {found[1]}", {"version": plain(found[2])}))
    for path in folders(host, home + "/.local/share/mise/installs/*/*"):
        rows.append((f"mise {path.split('/installs/')[1]}", {"there": "yes"}))
    return rows


def version_or_unreadable(host: Host, program: str) -> Fields:
    try:
        return asked(host, program)
    except (Failed, OSError):
        return {"state": "unreadable"}


def rustc_version(host: Host, toolchain: str) -> str:
    """From the toolchain's own manifest, so that no program of the toolchain is run as root."""
    with open(
        host.at(toolchain + "/lib/rustlib/multirust-channel-manifest.toml"), encoding="utf-8", errors="replace"
    ) as handle:
        inside = False
        for line in handle:
            if line.startswith("["):
                inside = line.strip() == "[pkg.rustc]"
            elif inside and line.startswith("version"):
                return line.partition("=")[2].strip().strip('"')
    raise OSError("the manifest names no compiler")


# ---- Services, users and settings -------------------------------------------------------------------------------------


def systemctl(host: Host, *args: str, ok: tuple[int, ...] = (0,)) -> str:
    return host.run(["/usr/bin/systemctl", *args, "--no-pager", "--no-legend"], ok)


def passing(unit: str) -> bool:
    """Units of one login or one look, which the collection's own connection makes."""
    return unit.startswith(("session-", "user@", "user-runtime-dir@"))


def units(host: Host) -> Rows:
    found: dict[str, Fields] = {}
    for line in systemctl(host, "list-unit-files", "--type=" + UNIT_TYPES).splitlines():
        parts = line.split()
        if len(parts) >= 2:
            found[parts[0]] = {"enabled": parts[1], "active": "inactive"}
    for line in systemctl(host, "list-units", "--all", "--plain", "--type=" + UNIT_TYPES).splitlines():
        parts = line.lstrip("●* ").split()
        if len(parts) >= 3:
            found.setdefault(parts[0], {"enabled": "no file", "active": "inactive"})["active"] = parts[2]
    rows: Rows = []
    for unit, fields in sorted(found.items()):
        if passing(unit):
            continue
        snap = snap_of(unit)
        if snap:
            fields["pkg"] = snap
        rows.append((host.normal(unit), fields))
    return rows


def running(host: Host) -> Rows:
    rows: Rows = []
    for line in systemctl(host, "list-units", "--plain", "--type=service", "--state=running").splitlines():
        unit = line.lstrip("●* ").split()[0]
        if not passing(unit):
            snap = snap_of(unit)
            rows.append((host.normal(unit), {"running": "yes", **({"pkg": snap} if snap else {})}))
    return rows


def timers(host: Host) -> Rows:
    rows: Rows = []
    for line in systemctl(host, "list-timers", "--all").splitlines():
        parts = line.split()
        if len(parts) >= 2:
            rows.append((host.normal(parts[-2]), {"starts": plain(host.normal(parts[-1]))}))
    return rows


def logins(host: Host) -> dict[str, str]:
    """Whether each account's password is locked, empty or set. No part of the field itself is kept."""
    found: dict[str, str] = {}
    for line in host.read_all("/etc/shadow").splitlines():
        parts = line.split(":")
        if len(parts) > 1:
            found[parts[0]] = "empty" if not parts[1] else "locked" if parts[1][0] in "!*" else "set"
    return found


def users(host: Host) -> Rows:
    rows: Rows = []
    passwords = logins(host)
    for line in host.lines("/etc/passwd"):
        name, _, uid, gid, about, home, shell = line.split(":")
        rows.append(
            (
                name,
                {
                    "uid": uid,
                    "gid": gid,
                    "about": about,
                    "home": home,
                    "shell": shell,
                    "login": passwords.get(name, "no entry"),
                },
            )
        )
    return rows


def groups(host: Host) -> Rows:
    rows: Rows = []
    for line in host.lines("/etc/group"):
        name, _, gid, members = line.split(":")
        rows.append((name, {"gid": gid, "members": ",".join(sorted(m for m in members.split(",") if m))}))
    return rows


def sshd(host: Host) -> Rows:
    found: dict[str, list[str]] = {}
    for line in host.run(["/usr/sbin/sshd", "-T"]).splitlines():
        key, _, value = line.partition(" ")
        value = host.normal(value)
        if (key == "setenv" or key.endswith("command")) and value != "none":
            word = (value.split() or [""])[0]
            word = assigned(word) or (word if re.fullmatch(r"[A-Za-z0-9_.+/-]+", word) else "(a line)")
            value = hidden(f"{key} {value}", word)
        found.setdefault(key, []).append(value)
    return [(key, {"value": "; ".join(values)}) for key, values in sorted(found.items())]


def sysctl(host: Host) -> Rows:
    keys = {
        "vm.swappiness",
        "vm.overcommit_memory",
        "kernel.apparmor_restrict_unprivileged_userns",
        "kernel.unprivileged_userns_clone",
        "user.max_user_namespaces",
        "fs.inotify.max_user_watches",
    }
    for path in ["/etc/sysctl.conf"] + host.names("/etc/sysctl.d/*.conf"):
        for line in host.lines(path):
            if "=" in line and "*" not in line.split("=")[0]:
                keys.add(line.split("=")[0].strip().lstrip("-").strip().replace("/", "."))
    rows: Rows = []
    for key in sorted(keys):
        try:
            value = " ".join(host.read("/proc/sys/" + key.replace(".", "/")).split())
            rows.append((key, {"value": host.normal(value)}))
        except FileNotFoundError:
            rows.append((key, {"value": "not there"}))
        except OSError:
            rows.append((key, {"state": "unreadable"}))
    return rows


def swap(host: Host) -> Rows:
    rows: Rows = []
    for line in host.read("/proc/swaps").splitlines()[1:]:
        path, kind, size, _, priority = line.split()
        rows.append((f"on {path}", {"type": kind, "kib": size, "priority": priority}))
    if os.path.lexists(host.at("/swapfile")):
        fields = entry_without_hash(host, "/swapfile")
        rows.append(("/swapfile", fields))
    return rows or [("(none)", {"count": "0"})]


def entry_without_hash(host: Host, path: str) -> Fields:
    info = os.lstat(host.at(path))
    return {
        "owner": owner_of(info.st_uid, pwd.getpwuid),
        "group": owner_of(info.st_gid, grp.getgrgid),
        "mode": format(stat.S_IMODE(info.st_mode), "04o"),
        "size": str(info.st_size),
    }


def fstab(host: Host) -> Rows:
    """By mount point. The source and the options MAY hold a password, so the line is hidden whole."""
    rows: Rows = []
    for line in host.lines("/etc/fstab"):
        parts = line.split()
        if len(parts) > 1:
            kind = parts[2] if len(parts) > 2 and re.fullmatch(r"[a-z0-9_.]+", parts[2]) else "(a line)"
            rows.append((parts[1], {"line": hidden(line, kind)}))
    return rows


def path_rows(host: Host) -> Rows:
    rows: Rows = []
    for key, value in zip(("non-login", "login"), host.paths, strict=False):  # Fewer than two fails below.
        value = re.sub(r"[^:]*fnm_multishells/[^:]*", "<multishell>", value)
        if value:
            rows.append((key, {"value": plain(host.normal(value))}))
    if len(rows) != 2:
        raise Failed("A PATH was not given")
    return rows


def locale(host: Host) -> Rows:
    rows: Rows = [
        ("time zone", {"value": os.path.realpath(host.at("/etc/localtime")).partition("zoneinfo/")[2] or "unknown"})
    ]
    rows += [("/etc/timezone", {"value": " ".join(host.lines("/etc/timezone")) or "not there"})]
    for path in ("/etc/default/locale", "/etc/locale.conf"):
        for line in host.lines(path):
            rows.append((f"{path} {line.split('=')[0]}", {"value": line.partition("=")[2]}))
    return rows


def updates(host: Host) -> Rows:
    rows: Rows = []
    for verb in ("is-enabled", "is-active"):
        out = systemctl(host, verb, "unattended-upgrades.service", ok=(0, 1, 3, 4)).strip()
        rows.append((f"unattended-upgrades {verb[3:]}", {"value": out or "unknown"}))
    for line in host.run(["/usr/bin/apt-config", "dump"]).splitlines():
        if line.startswith(("APT::Periodic", "Unattended-Upgrade")):
            key, _, value = line.partition(" ")
            rows.append((f"{key} {value}", {"there": "yes"}))
    return rows


def kernel(host: Host) -> Rows:
    release = os.uname().release
    command = host.read("/proc/cmdline").strip().replace(release, "<release>")
    rows = [("release", {"version": plain(release)}), ("command line", {"value": host.normal(command)})]
    for line in host.lines("/etc/os-release"):
        key, _, value = line.partition("=")
        if key in ("ID", "VERSION_ID", "VERSION_CODENAME"):
            rows.append((key, {"value": value.strip('"')}))
        elif key == "PRETTY_NAME":
            rows.append((key, {"version": plain(value.strip('"'))}))
    return rows


def disk(host: Host) -> Rows:
    info = os.statvfs(host.at("/"))
    return [("root file system", {"gib": str(round(info.f_blocks * info.f_frsize / 2**30))})]


def cron(host: Host) -> Rows:
    rows: Rows = []
    for path in ["/etc/crontab"] + host.names("/etc/cron.d/*") + host.names("/var/spool/cron/crontabs/*"):
        with_user = not path.startswith("/var/spool/")
        for line in host.lines(path):
            rows.append((f"{path}: {hidden(line, command_word(line, with_user))}", {"there": "yes"}))
    return rows or [("(none)", {"count": "0"})]


SECTIONS = [
    ("packages", packages),
    ("marks", marks),
    ("apt-sources", apt_sources),
    ("snaps", snaps),
    ("tools", tools),
    ("files", files),
    ("units", units),
    ("running", running),
    ("timers", timers),
    ("users", users),
    ("groups", groups),
    ("sshd", sshd),
    ("sysctl", sysctl),
    ("swap", swap),
    ("fstab", fstab),
    ("path", path_rows),
    ("locale", locale),
    ("updates", updates),
    ("kernel", kernel),
    ("disk", disk),
    ("cron", cron),
]


def document(
    host: Host, system: str, sections: list[tuple[str, Callable[[Host], Rows]]] | None = None
) -> dict[str, Any]:
    collected: list[list[Any]] = []  # JSON: a section's rows, its reason and its name
    for name, function in sections or SECTIONS:
        rows: Rows = []
        reason = ""
        try:
            host.left()
            rows = function(host)
            if not rows:
                reason = "It found nothing"
        except Failed as failed:
            reason = str(failed)
        except OSError as error:
            reason = f"{type(error).__name__}: {error.strerror or 'no reason given'}"
        except Exception as error:  # noqa: BLE001  # Its words could hold what a file holds
            reason = type(error).__name__
        collected.append([[[fields, plain(key)] for key, fields in rows], reason, name])
    # The project is as it was given, so that the comparer can tell two hosts apart.
    return {"format": "1", "system": system, "project": host.project, "sections": collected, "end": "end"}


def main() -> None:
    arch = {"aarch64": "arm64", "x86_64": "amd64"}.get(os.uname().machine, os.uname().machine)
    paths = tuple(sys.argv[1:3]) if len(sys.argv) > 2 else ("", "")
    host = Host(LISTS or {}, paths=paths)
    print("COMPARE-HOSTS " + json.dumps(document(host, "linux/" + arch), ensure_ascii=True), flush=True)


if __name__ == "__main__":
    main()
