# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Names every version that this repository pins, the latest stable one, and how old both are (#0673, D251).

RFC 2119 keywords; the capitals are load-bearing. Process tool, not product.

    uv run scripts/versions.py [--all] [--root <folder>]

- It reads the files that git tracks, and asks the maker's own place for each thing: crates.io, PyPI, npm, GitHub's releases,
  Rust, python.org, PowerShell's gallery, AWS, Tailscale, Ubuntu. Windows Server's list is endoflife.date's, since
  Microsoft has none that a program can read. It signs in nowhere, and sends nothing but the names that it asks for.
- First it names what waits for nothing, among every package of every lock file, those that another package brings too: a
  version that its maker withdrew (a yank, npm's deprecation), and one with a known fault of security, with the version
  that mends it. The faults are from OSV, which gets the packages' names and versions, and nothing else.
- A known fault that does not touch us MAY stay with a reason, by the fault's own number, so that the next one is named anew:
  `# <number> does not touch us: <reason>` in the file that the lock belongs to, or in a package.json under "does not touch
  us", by that number. It is named each time all the same.
- A version younger than 3 days is waiting, and is no reason to move: a bad release is mostly found in its first days.
- For PowerShell, Microsoft chooses the stable release. Once 7.8 is out, only the latest LTS counts (D254).
- A pin that stays behind MUST say why beside it: `Behind: <reason>` in a comment on its line, or in one alone on the line above. In a
  package.json, which has no comments, it is under "behind", by the package's name. For a package that another brings it is
  `# Behind <name>: <reason>`, in the file that the lock belongs to.
- A script's header, a Cargo.toml and a package.json are read as data, and what is no exact version there is named. In every
  other file a text that looks like a version (LOOKS_LIKE_ONE has the forms), and that no rule here knows, is named: it gets
  a rule in CONSTANTS, or a place in NO_PINS with the reason. A form that is not among those is not seen. A rule that finds
  nothing any more is named too. NOT_READ has the files that are left out.

Without --all it leaves out the pins that are current. Exit 0: nothing is withdrawn, faulty or behind without a reason. 1:
something is. 2: nothing is known to be, but something could not be looked up, or a text is unknown.
"""

import argparse
import concurrent.futures
import dataclasses
import datetime
import email.utils
import fnmatch
import functools
import http.client
import json
import pathlib
import re
import subprocess
import sys
import tomllib
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from collections.abc import Callable, Iterator
from typing import Any

WAIT = datetime.timedelta(days=3)
NOW = datetime.datetime.now(datetime.UTC)
Released = dict[str, datetime.datetime | None]  # Each stable version, and when it came out, where that is known


class NotFoundError(Exception):
    """What could not be looked up, and why."""


# ---- The makers' places -----------------------------------------------------------------------------------------------


@functools.lru_cache(None)
def fetch(address: str, question: bytes | None = None) -> tuple[bytes, datetime.datetime | None]:
    """What an address gives, to a question when there is one, and when it was last changed."""
    asked = urllib.request.Request(address, question, {"User-Agent": "versions.py", "Accept": "*/*"})  # noqa: S310  # https alone
    try:
        with urllib.request.urlopen(asked, timeout=30) as answer:  # noqa: S310  # The same
            changed = answer.headers.get("Last-Modified")
            return answer.read(), email.utils.parsedate_to_datetime(changed) if changed else None
    except (OSError, ValueError, http.client.HTTPException) as error:
        code = error.code if isinstance(error, urllib.error.HTTPError) else type(error).__name__
        raise NotFoundError(f"{urllib.parse.urlsplit(address).netloc} answered {code}") from None


def read_json(address: str) -> Any:
    """The JSON of an address."""
    return json.loads(fetch(address)[0])


def when(text: str) -> datetime.datetime:
    """A time as a maker writes it, with UTC where it names no zone."""
    found = datetime.datetime.fromisoformat(text)
    return found if found.tzinfo else found.replace(tzinfo=datetime.UTC)


def index(name: str) -> list[dict[str, Any]]:
    """Every version of a crate, from the index that Cargo reads. crates.io's other door refuses a run after the first."""
    low = name.lower()
    folder = {1: "1", 2: "2", 3: f"3/{low[0]}"}.get(len(low), f"{low[:2]}/{low[2:4]}")
    return [json.loads(line) for line in fetch(f"https://index.crates.io/{folder}/{low}")[0].decode().splitlines()]


def crates(name: str) -> Released:
    """crates.io."""
    return {
        one["vers"].partition("+")[0]: when(one["pubtime"]) if one.get("pubtime") else None
        for one in index(name)
        if not one["yanked"] and "-" not in one["vers"]
    }


def pypi(name: str) -> Released:
    """PyPI."""
    releases = read_json(f"https://pypi.org/pypi/{name}/json")["releases"].items()
    return {
        number: when(files[0]["upload_time_iso_8601"])
        for number, files in releases
        if re.fullmatch(r"[0-9.]+(\.post[0-9]+)?", number) and files and not all(one["yanked"] for one in files)
    }


def npm(name: str) -> Released:
    """npm, up to the version that it calls the latest."""
    found = read_json(f"https://registry.npmjs.org/{name}")
    latest = found["dist-tags"]["latest"]
    return {
        number: when(found["time"][number])
        for number, one in found["versions"].items()
        if "-" not in number and "deprecated" not in one and order(number) <= order(latest)
    }


def github(name: str) -> Released:
    """A project's releases on GitHub."""
    found = read_json(f"https://api.github.com/repos/{name}/releases?per_page=100")
    return {
        one["tag_name"].lstrip("v"): when(one["published_at"])
        for one in found
        if not one["draft"] and not one["prerelease"]
    }


POWERSHELL_VERSION = r"7\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)"


def powershell_latest(releases: Released) -> str:
    """The one version that Microsoft names for D254, even when it is still waiting its three days."""
    metadata = read_json("https://raw.githubusercontent.com/PowerShell/PowerShell/master/tools/metadata.json")
    stable: str = metadata["StableReleaseTag"]
    if not isinstance(metadata.get("LTSReleaseTag"), list):
        raise NotFoundError("Read D254 again. PowerShell metadata has no list of LTS releases")
    tags: list[str] = metadata["LTSReleaseTag"]
    if not all(re.fullmatch(f"v{POWERSHELL_VERSION}", tag) for tag in [stable, *tags]):
        raise NotFoundError("Read D254 again. PowerShell metadata has no usable stable and LTS tags")
    if any(order(tag) > order(stable) for tag in tags):
        raise NotFoundError("Read D254 again. PowerShell's latest LTS is newer than its stable release")
    if order(stable) < (7, 8) and any(
        re.fullmatch(POWERSHELL_VERSION, version) and order(version) >= (7, 8) for version in releases
    ):
        raise NotFoundError("Read D254 again. GitHub lists PowerShell 7.8 or newer but its metadata does not")
    if order(stable) < (7, 8):
        return stable[1:]
    if not tags or max(map(order, tags)) < (7, 8):
        raise NotFoundError("Read D254 again. PowerShell 7.8 is out and Microsoft does not list it as LTS")
    return max(tags, key=order)[1:]


def powershell(name: str) -> Released:
    """GitHub gives the date and confirms that the chosen tag is a stable release."""
    releases = github(name)
    latest = powershell_latest(releases)
    if latest not in releases:
        raise NotFoundError(f"GitHub does not list PowerShell {latest} as a stable release")
    return {latest: releases[latest]}


def gallery(name: str) -> Released:
    """PowerShell's gallery."""
    query = urllib.parse.urlencode({"id": f"'{name}'", "$filter": "IsLatestVersion"})
    tree = ET.fromstring(fetch(f"https://www.powershellgallery.com/api/v2/FindPackagesById()?{query}")[0])  # noqa: S314  # The gallery's own answer
    data = "{http://schemas.microsoft.com/ado/2007/08/dataservices}"
    return {
        one.findtext(f"{data}Version", ""): when(one.findtext(f"{data}Published", ""))
        for one in tree.iter()
        if one.findtext(f"{data}Version")
    }


def rust(channel: str) -> Released:
    """Rust's stable compiler, and the one that is pinned."""
    found: Released = {}
    for name in ("stable", channel):
        read = tomllib.loads(fetch(f"https://static.rust-lang.org/dist/channel-rust-{name}.toml")[0].decode())
        found[read["pkg"]["rust"]["version"].split()[0]] = when(read["date"])
    return found


def rustup(_: str) -> Released:
    """The one that installs Rust."""
    body, changed = fetch("https://static.rust-lang.org/rustup/release-stable.toml")
    return {tomllib.loads(body.decode())["version"]: changed}


def python(_: str) -> Released:
    """python.org, by minor version, each with its first release."""
    found: Released = {}
    query = "is_published=true&pre_release=false&version=3"
    for one in read_json(f"https://www.python.org/api/v2/downloads/release/?{query}"):
        number = re.fullmatch(r"Python (3\.\d+)\.0", one["name"])
        if number:
            found[number[1]] = when(one["release_date"])
    return found


def cloudwatch(_: str) -> Released:
    """AWS's own word of the CloudWatch agent's latest version."""
    body, changed = fetch("https://amazoncloudwatch-agent.s3.amazonaws.com/info/latest/CWAGENT_VERSION")
    return {body.decode().strip(): changed}


def dcv(_: str) -> Released:
    """The DCV server that its download page has."""
    page = fetch("https://www.amazondcv.com/")[0].decode()
    found = set(re.findall(r"nice-dcv-server-x64-Release-([0-9.]+-[0-9]+)\.msi", page))
    if len(found) != 1:
        raise NotFoundError(f"The page names {len(found)} versions of the server for Windows")
    return {found.pop().replace("-", "."): None}


def dcv_release(key: str) -> Released:
    """The same, without the build."""
    return {version.rpartition(".")[0]: date for version, date in dcv(key).items()}


def nvidia(_: str) -> Released:
    """The driver with a workstation license that AWS has under latest/."""
    tree = ET.fromstring(fetch("https://ec2-windows-nvidia-drivers.s3.amazonaws.com/?list-type=2&prefix=latest/")[0])  # noqa: S314  # AWS's own
    space = "{http://s3.amazonaws.com/doc/2006-03-01/}"
    found: Released = {}
    for one in tree.iter(f"{space}Contents"):
        number = re.match(r"latest/([0-9.]+)_grid_", one.findtext(f"{space}Key", ""))
        if number:
            found[number[1]] = when(one.findtext(f"{space}LastModified", ""))
    return found


def tailscale(_: str) -> Released:
    """Tailscale's installer for Windows."""
    return {read_json("https://pkgs.tailscale.com/stable/?mode=json")["MSIsVersion"]: None}


def build_tools(_: str) -> Released:
    """Microsoft's C++ Build Tools, in the channel that its installer reads."""
    return {read_json("https://aka.ms/vs/stable/channel")["info"]["productDisplayVersion"]: None}


def windows_sdk(_: str) -> Released:
    """The SDKs that the Build Tools can install, from their list of parts."""
    page = fetch("https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools")[
        0
    ].decode()
    return dict.fromkeys(re.findall(r"Component\.Windows11SDK\.(\d+)", page))


def ubuntu(_: str) -> Released:
    """Ubuntu's releases with long support."""
    body = fetch("https://changelogs.ubuntu.com/meta-release-lts")[0].decode()
    parts = [dict(re.findall(r"^(\w+): (.*)$", part, re.M)) for part in body.split("\n\n")]
    return {
        one["Version"][:5]: email.utils.parsedate_to_datetime(one["Date"].replace("UTC", "+0000"))
        for one in parts
        if one.get("Supported") == "1"
    }


def windows_server(_: str) -> Released:
    """Windows Server's releases with long support."""
    found = read_json("https://endoflife.date/api/windows-server.json")
    return {one["cycle"]: when(one["releaseDate"]) for one in found if one["lts"] and one["cycle"].isdigit()}


# ---- The pins ---------------------------------------------------------------------------------------------------------


@dataclasses.dataclass(frozen=True)
class Pin:
    """A version that a file names: what it is of, where it stands, and who knows the latest."""

    name: str
    version: str
    file: str
    line: int
    look: Callable[[str], Released]
    key: str
    reason: str = ""


# A pin that no general rule finds: its file, the text around its version, and what it is.
CONSTANTS: tuple[tuple[str, str, str, Callable[[str], Released], str], ...] = (
    ("rust-toolchain.toml", r'^channel = "([0-9.]+)"', "Rust", rust, ""),
    ("scripts/live/windows-fleet-tools.ps1", r"^\$rust = '([0-9.]+)'", "Rust on a test host", rust, ""),
    ("box/system/install.sh", r"^cloudwatch_version=(\S+)", "CloudWatch agent, Linux", cloudwatch, ""),
    ("box/system/install.sh", r"^cloudwatch_deb_version=(\S+)-1$", "CloudWatch agent's package", cloudwatch, ""),
    ("box/windows/install.ps1", r"^\$CloudWatchAgentVersion = '(\S+)'", "CloudWatch agent, Windows", cloudwatch, ""),
    ("box/windows/*.ps1", r"^\$PowerShell7Version = '(\S+)'", "PowerShell", powershell, "PowerShell/PowerShell"),
    ("box/windows/agentspace-gpu.ps1", r"^\$GpuDriverVersion = '(\S+)'", "NVIDIA's driver", nvidia, ""),
    ("box/windows/agentspace-tailscale.ps1", r"^\$tailscaleVersion = '(\S+)'", "Tailscale", tailscale, ""),
    ("box/windows/agentspace-dcv.ps1", r"/nice-dcv-server-x64-Release-([0-9.]+-[0-9]+)\.msi", "DCV", dcv, ""),
    ("crates/*.rs", r"canonical/ubuntu/server(?:-minimal)?/([0-9.]+)/", "Ubuntu", ubuntu, ""),
    ("scripts/live/*.py", r"canonical/ubuntu/server(?:-minimal)?/([0-9.]+)/", "Ubuntu in a live check", ubuntu, ""),
    ("crates/*.rs", r"ami-windows-latest/Windows_Server-([0-9]+)-", "Windows Server", windows_server, ""),
    ("box/windows/agentspace-dcv.ps1", r"^\$DcvVersion = '([0-9.]+)'", "DCV's release", dcv_release, ""),
    ("scripts/lint-powershell.py", r'^VERSION = "([0-9.]+)"', "PSScriptAnalyzer", gallery, "PSScriptAnalyzer"),
    (
        "scripts/live/windows-fleet-tools.ps1",
        r"Build Tools ([0-9.]+[0-9])",
        "Build Tools on a test host",
        build_tools,
        "",
    ),
    ("scripts/live/windows-fleet-tools.ps1", r"Component\.Windows11SDK\.([0-9]+)", "Windows SDK", windows_sdk, ""),
    # check.py compares every other place with these two.
    ("check.py", r'^# requires-python = ">=([0-9.]+)"', "Python, for what uv runs", python, ""),
    ("ruff.toml", r'^target-version = "py(\d+)"', "Python, the oldest that our code is read for", python, ""),
)
# An address that names a version: who knows the latest, with the name first and the version second.
ADDRESSES: tuple[tuple[str, Callable[[str], Released]], ...] = (
    (r"github\.com/([\w.-]+/[\w.-]+)/releases/download/v?([0-9][\w.]*)/", github),
    (r'GITHUB\.format\("([\w.-]+/[\w.-]+)", "v?([0-9][\w.]*)/', github),
    (r"registry\.npmjs\.org/([\w@/.-]+)/-/[\w.-]+?-([0-9][\w.]*)\.tgz", npm),
    (r"powershellgallery\.com/api/v2/package/([\w.]+)/([0-9.]+)", gallery),
    (r"static\.rust-lang\.org/(rustup)/archive/([0-9.]+)/", rustup),
)
# Where no pin of ours stands: tests hold made-up ones, a lock file and a plant follow another file, and prose tells of them.
NOT_READ = (
    "*.md",
    "*.lock",
    "*.patch",
    "*.jsonl",
    "*package-lock.json",
    "conformance/*",
    "schemas/*",
    "*/tests/*",
    "*/fixtures/*",
    "*/samples/*",
    "scripts/test-*",
    "*/test_*",
    "*tests.rs",
    "docs/*",
)
LOOKS_LIKE_ONE = re.compile(
    r"""(?ix)
    (version|release|tag)\w*["']? \s* [:=]=? \s* ["'(]* [=v^~>]* [a-z-]* \d+\.\d+  # version = "1.2", $GpuRelease = 'grid-21.1'
    | https?://[^\s"']*[/_-]v?\d+\.\d+  # In an address
    | [-_/]v?\d+\.\d+(\.\d+)*\.(zip|tar|tgz|deb|msi|exe|whl)\b  # In a file's name
    | \buses:\s+\S+@v?\d  # uses: a/b@v4
    | \w@v?\d+\.\d+  # npx tool@1.2
    | [\w\]]==v?\d+\.\d+  # uvx ruff==1.2.3
    | \s--?\w*version[ =]["']?v?\d+\.\d+  # winget install --version 1.2.3
    | \b(image:|from)\s+\S+:\d+\.\d+  # FROM ubuntu:26.04
    | \b(python|toolchain|fnm|nvm)\s.*?\s\d+(\.\d+)+\b  # uv python install 3.15
    | ^\s*(export\s+)?\$?\w+\s*=\s*["']?v?\d+\.\d+\.\d+["']?\s*(\#.*)?$  # TOOL=1.2.3
    """
)
# What looks like a version and is no pin, with the reason.
NO_PINS: tuple[tuple[str, str, str], ...] = (
    ("crates/*/Cargo.toml", r'^version = "', "The crate's own"),
    (".claude/skills/language-servers/.claude-plugin/plugin.json", r'"version": "', "The plugin's own"),
    ("box/windows/*.ps1", r"'System\.IO\.Compression, Version=4\.0\.0\.0,", "A part of Windows, by its full name"),
    ("crates/*.rs", r'"version":0\.0[,}]', "A file's form, in a test"),
    ("scripts/lint-rust.py", r'name = "proof"', "A crate that it makes and throws away"),
    ("scripts/windows-pwsh-aliases.txt", r"^# pwsh version", "Where a list was taken from"),
    ("pyrightconfig.json", r'^  "pythonVersion": "', "check.py holds it to ruff.toml's"),
    (
        "scripts/live/windows-fleet-rust.json",
        r'^  "agentspace-[a-z0-9-]+/[a-z0-9_]+": [0-9]+\.[0-9]+,?$',
        "Measured seconds for a Rust test program, including those named for release",
    ),
    ("scripts/live/windows-fleet-*", r"^ *\$pythonVersion ?= ?'", "check.py holds it to its own header's"),
    (
        "box/windows/agentspace-gpu.ps1",
        r"^\$GpuDriverRelease = '",
        "It goes with the driver's version, which is looked up",
    ),
    ("*.ps1", r"^#Requires -Version ", "The oldest PowerShell that it runs under"),
    ("*.ps1", r"Set-StrictMode -Version ", "A set of rules of PowerShell's"),
    ("scripts/versions.py", r"^    (\| |\(version)", "The forms that it looks for"),
    ("tombi.toml", r'^toml-version = "v1\.0\.0"', "The language's version that Cargo reads. The file says why"),
)


def tracked(root: pathlib.Path) -> list[str]:
    """The files that git tracks and that can hold a pin."""
    said = subprocess.run(["git", "ls-files", "-z"], cwd=root, capture_output=True, check=True).stdout.decode()
    return [
        name
        for name in said.split("\0")
        if name and (root / name).is_file() and not any(fnmatch.fnmatch(name, one) for one in NOT_READ)
    ]


def reason_at(lines: list[str], at: int) -> str:
    """Why a pin on a line stays behind, from that line, or from the line above when that is a comment alone."""
    above = lines[at - 1] if at and re.match(r"\s*(#|//)", lines[at - 1]) else ""
    for text in (lines[at], above):
        if found := re.search(r"Behind: (.+?)\s*$", text):
            return found[1]
    return ""


def line_of(lines: list[str], taken: set[int], *words: str) -> int:
    """The first line that holds all the words and that no other dependency has taken, or the first of the file."""
    found = next((at for at, line in enumerate(lines) if at not in taken and all(word in line for word in words)), 0)
    taken.add(found)
    return found


def cargo_tables(read: Any) -> Iterator[tuple[str, Any]]:
    """Every dependency that a Cargo.toml names, in whatever table."""
    for name, table in read.items():
        if name in {"dependencies", "dev-dependencies", "build-dependencies"}:
            yield from table.items()
        elif name in {"workspace", "target"} or name.startswith("cfg(") or "-" in name:
            yield from cargo_tables(table if isinstance(table, dict) else {})


def dependencies(name: str, text: str) -> Iterator[tuple[str, str, int, Callable[[str], Released]]]:
    """What a file of a package manager asks for, read as data: the name, the version as it stands there, and the line."""
    lines, taken = text.splitlines(), set[int]()
    if name.endswith(".py"):
        block = re.search(r"^# /// script$\n((?:#(?: .*)?\n)*?)# ///$", text, re.M)
        header: dict[str, Any] = tomllib.loads(re.sub(r"^# ?", "", block[1], flags=re.M)) if block else {}
        asked: list[str] = header.get("dependencies", [])
        for one in asked:
            found = re.fullmatch(r"([\w.-]+)(?:\[[^\]]*\])?\s*(.*)", one)
            key, version = (found[1], found[2]) if found else (one, "")
            yield key, version.removeprefix("=="), line_of(lines, taken, "#", one), pypi
    if name.endswith("Cargo.toml"):
        for key, entry in cargo_tables(tomllib.loads(text)):
            table: dict[str, Any] = entry if isinstance(entry, dict) else {"version": entry}  # pyright: ignore[reportUnknownVariableType]  # TOML has no other keys
            if "version" in table or "git" in table:  # Else it is a crate of ours
                version = str(table.get("version", "git"))
                head = next((at for at, line in enumerate(lines) if line.startswith("[") and f".{key}]" in line), None)
                if head is not None:  # The table is the crate's own, and the version is on a line below
                    taken.update(range(head + 1))
                at = line_of(lines, taken, version) if head is not None else line_of(lines, taken, key, version)
                yield str(table.get("package", key)), version.removeprefix("="), at, crates
    if name.endswith("package.json"):
        whole: dict[str, dict[str, str]] = json.loads(text)
        for table in (whole[kind] for kind in whole if kind.lower().endswith("dependencies")):
            for key, version in table.items():
                yield key, version, line_of(lines, taken, f'"{key}"', version), npm


def pins_of(name: str, text: str, used: set[str]) -> tuple[list[Pin], list[str]]:
    """The pins of one file, and what looks like one and has no rule. `used` gets each rule that found something."""
    lines, pins, strange = text.splitlines(), list[Pin](), list[str]()

    def add(what: str, version: str, at: int, look: Callable[[str], Released], key: str) -> None:
        pins.append(Pin(what, version.replace("-", "."), name, at + 1, look, key, reason_at(lines, at)))

    for file, pattern, what, look, key in CONSTANTS:
        if fnmatch.fnmatch(name, file):
            for at, line in enumerate(lines):
                for version in re.findall(pattern, line):
                    used.add(pattern)
                    dotted = f"{version[0]}.{version[1:]}" if "." not in version and look is python else version
                    add(what, dotted, at, look, key or dotted)
    for pattern, look in ADDRESSES:
        for at, line in enumerate(lines):
            for key, version in re.findall(pattern, line):
                used.add(pattern)
                add(key, version, at, look, key)
    for key, version, at, look in dependencies(name, text):
        if re.fullmatch(r"[0-9]+(\.[0-9]+)*(\.post[0-9]+)?", version):
            add(key, version, at, look, key)
        else:
            strange.append(f"{name}:{at + 1}: {key} {version}: No exact version of a release")
    if name.endswith("package.json"):
        reasons = json.loads(text).get("behind", {})
        pins = [dataclasses.replace(pin, reason=pin.reason or reasons.get(pin.key, "")) for pin in pins]
    known = {pin.line for pin in pins}
    for at, line in enumerate(lines, 1):
        if at not in known and LOOKS_LIKE_ONE.search(line):
            why = [pattern for file, pattern, _ in NO_PINS if fnmatch.fnmatch(name, file) and re.search(pattern, line)]
            used.update(why)
            if not why:
                strange.append(f"{name}:{at}: {line.strip()[:150]}")
    return pins, strange


# ---- Every package that a lock file names -----------------------------------------------------------------------------


@dataclasses.dataclass(frozen=True)
class Locked:
    """One package of a lock file, brought by us or by another package."""

    kind: str  # As OSV names the place it comes from
    name: str
    version: str
    file: str
    beside: str  # The file that a person writes, where a reason stands


def locked(root: pathlib.Path) -> list[Locked]:
    """The packages of every lock file."""
    said = subprocess.run(
        ["git", "ls-files", "-z", "*.lock", "*package-lock.json"], cwd=root, capture_output=True, check=True
    )
    found: list[Locked] = []
    for file in filter(None, said.stdout.decode().split("\0")):
        text = (root / file).read_text(encoding="utf-8")
        if file.endswith("package-lock.json"):
            beside = file.replace("package-lock", "package")
            names = {
                (one.get("name", path.rpartition("node_modules/")[2]), one["version"])
                for path, one in json.loads(text)["packages"].items()
                if path
            }
            found += [Locked("npm", name, version, file, beside) for name, version in sorted(names)]
            continue
        kind, beside = (
            ("crates.io", file[:-4] + "toml") if file.endswith("Cargo.lock") else ("PyPI", file.removesuffix(".lock"))
        )
        found += [
            Locked(
                kind if "registry" in str(one.get("source", "")) else "git", one["name"], one["version"], file, beside
            )
            for one in tomllib.loads(text)["package"]
            if re.search(r"registry|git|url", str(one.get("source", "")))
        ]
    return found


def withdrawn(one: Locked) -> str:
    """What its maker says of a version that was taken back, or nothing."""
    if one.kind == "git":
        raise NotFoundError("It comes from no registry, so nobody can say whether it was withdrawn")
    if one.kind == "crates.io":
        told = [told for told in index(one.name) if told["vers"].partition("+")[0] == one.version.partition("+")[0]]
        if not told:
            raise NotFoundError(f"crates.io has no {one.version} of it any more")
        return "Yanked" if told[0]["yanked"] else ""
    if one.kind == "PyPI":
        info = read_json(f"https://pypi.org/pypi/{one.name}/{one.version}/json")["info"]
        return f"Yanked: {info['yanked_reason'] or 'no reason given'}" if info["yanked"] else ""
    said = read_json(f"https://registry.npmjs.org/{one.name}/{one.version}").get("deprecated", "")
    return f"Deprecated: {said}" if said else ""


def faults(packages: list[Locked]) -> dict[Locked, list[tuple[str, str]]]:
    """The known faults of security of each package, from OSV, the open database of all three places."""
    packages = [one for one in packages if one.kind != "git"]
    if not packages:
        return {}
    asked = [{"package": {"ecosystem": one.kind, "name": one.name}, "version": one.version} for one in packages]
    said = json.loads(fetch("https://api.osv.dev/v1/querybatch", json.dumps({"queries": asked}).encode())[0])["results"]
    if len(said) != len(packages) or any("next_page_token" in one for one in said):
        raise NotFoundError("OSV gave a part of its answer alone")
    found: dict[Locked, list[tuple[str, str]]] = {}
    for one, answer in zip(packages, said, strict=True):
        for fault in answer.get("vulns", []):
            told = read_json(f"https://api.osv.dev/v1/vulns/{fault['id']}")
            mended = {
                event["fixed"]
                for part in told["affected"]
                if part["package"]["name"] == one.name
                for span in part.get("ranges", [])
                for event in span["events"]
                if "fixed" in event
            }
            better = " or ".join(sorted(mended, key=order)) or "nothing yet"
            found.setdefault(one, []).append((fault["id"], f"mended in {better}: {told.get('summary', '')[:90]}"))
    return found


def reason_beside(root: pathlib.Path, one: Locked, fault: str) -> str:
    """Why a package stays, in the file beside its lock: for a fault by the fault's own number, else by the package's name."""
    text = (root / one.beside).read_text(encoding="utf-8")
    if one.beside.endswith("package.json"):
        return json.loads(text).get("does not touch us" if fault else "behind", {}).get(fault or one.name, "")
    mark = f"{fault} does not touch us" if fault else f"Behind {one.name}"
    found = re.search(rf"# {re.escape(mark)}: (.+?)\s*$", text, re.M)
    return found[1] if found else ""


# ---- The answer -------------------------------------------------------------------------------------------------------


def order(version: str) -> tuple[int, ...]:
    """A version as numbers, so that two can be compared."""
    # PyPI's 1.0.post1 comes after 1.0 and before 1.0.1.
    numbers = [int(one) for one in re.findall(r"\d+", version.replace(".post", ".0.0.0."))]
    while numbers and not numbers[-1]:  # 1.2 and 1.2.0 are the same
        numbers.pop()
    return tuple(numbers)


def aged(released: Released, version: str) -> str:
    """A version with its age."""
    came = next((date for one, date in released.items() if order(one) == order(version) and date), None)
    return f"{version} ({(NOW - came).days} days)" if came else version


@dataclasses.dataclass(frozen=True)
class Answer:
    """What is said of one pin or package, by how it stands."""

    name: str
    place: str
    kind: str
    words: str
    target: str = ""  # A newer version known to be at least three days old, for the daily watch


def judge(pin: Pin, released: Released) -> Answer:
    """How a pin stands against what its maker has."""

    def answer(kind: str, *words: str, target: str = "") -> Answer:
        return Answer(pin.name, f"{pin.file}:{pin.line}", kind, ". ".join(filter(None, words)), target)

    if not released:
        return answer("Not known", "Its maker's place names no stable version")
    settled = [one for one, date in released.items() if not date or NOW - date >= WAIT]
    ours, latest = order(pin.version), max(settled or [pin.version], key=order)
    newest, now = max(released, key=order), aged(released, pin.version)
    if pin.look is powershell and ours > order(newest):
        return answer(
            "Not known", f"Read D254 again. The pin {pin.version} is newer than the selected release {newest}"
        )
    waiting = f"{aged(released, newest)} is not 3 days old" if order(newest) > max(ours, order(latest)) else ""
    if ours < order(latest):
        there = f"{now}, and {aged(released, latest)} is there"
        unknown = "" if released.get(latest) else "How old that is, its maker does not say"
        return answer(
            "Kept" if pin.reason else "Behind", there, unknown, waiting, pin.reason, target="" if unknown else latest
        )
    if waiting:
        return answer("Waiting", now, waiting)
    return answer("Current", now, "Its reason to stay behind can go" if pin.reason else "")


def read_pins(root: pathlib.Path) -> tuple[list[Pin], list[str]]:
    """Find the tracked pins and any lines that need a new rule."""
    pins: list[Pin] = []
    strange: list[str] = []
    used: set[str] = set()
    for name in tracked(root):
        try:
            text = (root / name).read_bytes().decode()
        except UnicodeDecodeError:
            continue  # No text, so no pin
        try:
            found, more = pins_of(name, text, used)
        except (ValueError, AttributeError) as error:
            strange.append(f"{name}: It could not be read as data ({type(error).__name__})")
            continue
        pins += found
        strange += more
    if (root / "scripts/versions.py").is_file():  # In this repository a rule that finds nothing is out of date.
        rules = [*(rule[1] for rule in CONSTANTS), *(rule[0] for rule in ADDRESSES), *(rule[1] for rule in NO_PINS)]
        strange += [f"This program's rule {rule} finds nothing any more" for rule in rules if rule not in used]
    return pins, strange


def main() -> int:
    """Finds the pins, asks for each, and says how they stand."""
    given = argparse.ArgumentParser(description="Names every version that this repository pins, and what is behind.")
    given.add_argument("--all", action="store_true", help="Name the pins that are current too")
    given.add_argument("--root", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parent.parent)
    given = given.parse_args()
    pins, strange = read_pins(given.root)
    said = [*looked_up(pins), *of_packages(given.root, pins)]
    kinds = ("Withdrawn", "Faulty", "Behind", "Not known", "Does not touch us", "Kept", "Waiting", "Current")
    for kind in kinds:
        groups: dict[tuple[str, str], list[str]] = {}
        for one in said:
            if one.kind == kind:
                groups.setdefault((one.name, one.words), []).append(one.place)
        if groups and (kind != "Current" or given.all):
            print(f"{kind}:")
            for (name, words), places in sorted(groups.items(), key=lambda one: one[0][0].lower()):
                more = f" and {len(places) - 1} more" if len(places) > 1 else ""
                print(f"  {name}: {words}  [{places[0]}{more}]")
    if strange:
        print("Unknown, so nobody looks after it. It gets a rule in this program, or a reason why it is no pin:")
        print(*(f"  {line}" for line in strange), sep="\n")
    counts = {kind: len({one.name for one in said if one.kind == kind}) for kind in kinds}
    told = ", ".join(f"{kind}: {number}" for kind, number in counts.items())
    print(f"{len(pins)} pins of {len({(pin.name, pin.look) for pin in pins})} things. {told}, Unknown: {len(strange)}")
    if counts["Withdrawn"] or counts["Faulty"] or counts["Behind"]:
        return 1
    return 2 if counts["Not known"] or strange else 0


def tried(work: Callable[[], Any]) -> tuple[Any, str]:
    """What a look-up gives, or why it gave nothing."""
    try:
        return work(), ""
    except NotFoundError as error:
        return None, str(error)
    except (ValueError, KeyError, TypeError, IndexError, AttributeError, OSError, ET.ParseError) as error:
        return None, f"Its maker's answer has another form than this program knows ({type(error).__name__})"


def looked_up(pins: list[Pin]) -> list[Answer]:
    """How each pin stands. A maker is asked once for each thing."""
    asked = list({(pin.look, pin.key) for pin in pins})

    def ask(one: tuple[Callable[[str], Released], str]) -> tuple[Any, str]:
        return tried(lambda: one[0](one[1]))

    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        answers = dict(zip(asked, pool.map(ask, asked), strict=True))
    said: list[Answer] = []
    for pin in pins:
        released, why = answers[pin.look, pin.key]
        said.append(Answer(pin.name, f"{pin.file}:{pin.line}", "Not known", why) if why else judge(pin, released))
    return said


def of_packages(root: pathlib.Path, pins: list[Pin]) -> list[Answer]:
    """What was withdrawn, and what has a known fault, among every package of the lock files and every other pin of one."""
    packages = locked(root)
    known = {(one.kind, one.name, one.version) for one in packages}
    for pin in pins:
        kind = next(
            (kind for look, kind in ((crates, "crates.io"), (pypi, "PyPI"), (npm, "npm")) if look is pin.look), ""
        )
        if kind and (kind, pin.key, pin.version) not in known:
            packages.append(Locked(kind, pin.key, pin.version, pin.file, pin.file))
            known.add((kind, pin.key, pin.version))
    said: list[Answer] = []

    def say(one: Locked, kind: str, words: str, fault: str = "") -> None:
        reason = reason_beside(root, one, fault)
        kept = "Does not touch us" if fault else "Kept"
        said.append(
            Answer(one.name, one.file, kept if reason else kind, f"{one.version}. {words}. {reason}".rstrip(". "))
        )

    def ask(one: Locked) -> tuple[Any, str]:
        return tried(lambda: withdrawn(one))

    with concurrent.futures.ThreadPoolExecutor(16) as pool:
        taken_back = list(pool.map(ask, packages))
    for one, (words, why) in zip(packages, taken_back, strict=True):
        if why:
            said.append(Answer(one.name, one.file, "Not known", why))
        elif words:
            say(one, "Withdrawn", words)
    found, why = tried(lambda: faults(packages))
    if why:
        return [*said, Answer("Known faults", "OSV", "Not known", why)]
    for one, all_faults in found.items():
        for fault, words in all_faults:
            say(one, "Faulty", f"{fault}, {words}", fault)
    return said


if __name__ == "__main__":
    sys.exit(main())
