#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
r"""Compares two new hosts of one system, so that the fast set-up is shown to give the host the old one did (#0651, D244 B8).

RFC 2119 keywords; the capitals are load-bearing. Process tool, not product. It runs on agentspace's EC2 host.

    uv run scripts/live/compare-hosts.py collect <project> --system <system> --out <file> [--spool <dir>]
    uv run scripts/live/compare-hosts.py compare <a.json> <b.json> [--differences <file>]
    uv run scripts/live/compare-hosts.py pair <project-a> <project-b> --out <folder> [--spool <dir>]

- It reaches a host only through new-host-times.py's `script`, and only a host whose project is named
  v<4 digits>-<arm|amd|win|gpu>-<2 digits><letter>.
- A difference that compare-hosts-differences.json does not list, with its reason, is a fault. So is another version of
  a package, snap, kernel, program or appx package. A tool's version alone, which comes from the internet at its newest,
  is told and counted, and is no fault. A tool that moved excuses the content and size of its own files. It MUST NOT
  excuse one that is missing, empty, or a link that points outside the tool's own folder for that version.
- A unit of one passing run that is still there is a fault, on one side or on both. So is a unit that failed on both.
- A section that failed, is empty or is missing on a side MUST NOT count as the same. Neither MAY a thing that was
  unreadable on both sides, unless the list permits it. A file too large to take is unreadable.
- A file that the list leaves unhashed is counted and said: it was not compared by its content. Whether it is empty
  is compared.
- A tool that moved goes back any distance, and a note says that it was not judged.
- Two documents of two projects are compared, never one host with itself. --out MUST NOT be there already, so that
  a failed collection leaves no older answer in its place.
- An entry of the list MAY limit what it permits: `values` (all that MAY stand in a field, on each side), `equals`
  (the field MUST be what another thing of the same host has), `within` (the sizes are that near), `least` (each size is
  that large at least), `shown` (each side has this row under tools, which tells what the thing itself cannot) and `but`
  (the two are equal once what the pattern takes is out).
- An unhashed file has no size in a document, unless its entry says `size`: true, which no file with a token may.

Exit 0: no difference that is not listed. 1: a fault, each named. 2: refused, or something could not be compared.
"""

import argparse
import concurrent.futures
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from typing import Any, NoReturn, TypedDict, TypeGuard

HERE = pathlib.Path(__file__).resolve().parent
LISTS = HERE / "compare-hosts-differences.json"
LINUX, WINDOWS = ("linux/arm64", "linux/amd64"), ("windows/amd64",)
SYSTEMS = LINUX + WINDOWS
NAME = re.compile(r"v[0-9]{4}-(arm|amd|win|gpu)-[0-9]{2}[a-l]")
OF_NAME = {"arm": "linux/arm64", "amd": "linux/amd64", "win": "windows/amd64", "gpu": "windows/amd64"}
SECTIONS = {
    "linux": (
        "packages",
        "marks",
        "apt-sources",
        "snaps",
        "tools",
        "files",
        "units",
        "running",
        "timers",
        "users",
        "groups",
        "sshd",
        "sysctl",
        "swap",
        "fstab",
        "path",
        "locale",
        "updates",
        "kernel",
        "disk",
        "cron",
    ),
    "windows": (
        "programs",
        "appx",
        "tools",
        "files",
        "services",
        "tasks",
        "users",
        "groups",
        "sshd",
        "path",
        "environment",
        "features",
        "firewall",
        "pagefile",
        "power",
        "time",
        "registry",
        "kernel",
        "disk",
    ),
}
VERSIONED = ("packages", "snaps", "tools", "kernel", "programs", "appx")
# The one section whose versions come from the internet at their newest. Another version in any other is a fault.
MOVES_FREELY = ("tools",)
# The units a set-up makes for one run of its own, which are gone once it is done. Numbered keys count too.
PASSING = re.compile(r"(?:agentspace-setup|run-[^/]*)\.service(?: #[0-9]+)?")
# The fields of a thing that a new version of its package changes. An owner or a mode is not one of them. Presence and a
# link's target follow a version that is a fault by itself. Else presence never follows, and a target only as below.
FOLLOW = ("sha256", "size", "target", "presence")
# Where a tool's own links point, with <v> for its version.
TOOL_TARGETS = {
    "tools:claude": "/home/ubuntu/.local/share/claude/versions/<v>",
    "tools:node": "/home/ubuntu/.local/share/fnm/node-versions/v<v>/installation",
}
TOO_LARGE = "too large to take"
# A set-up writes it only after an error of its own worker (#0649), so on both hosts it is a fault too.
ERROR_FILE = "C:/ProgramData/agentspace/setup/error"
MEMBERS = {
    "trees": ("path", "systems", "reason"),
    "unhashed": ("pattern", "systems", "reason"),
    "timed": ("pattern", "line", "systems", "reason"),
    "unordered": ("pattern", "systems", "reason"),
    "generated": ("pattern", "package", "systems", "reason"),
    "renamed": ("section", "pattern", "systems", "reason"),
    "differences": ("section", "pattern", "fields", "systems", "reason"),
}
# What an entry MAY also have, to permit less than any difference in its fields.
LIMITS = {"differences": ("values", "equals", "within", "least", "shown", "but"), "unhashed": ("size",)}
# Keys that no host has. A pattern that takes one of them takes everything.
NO_KEYS = ("zq never a key", "/zq/never/a/key", "C:/zq/never/a/key")
CUT_AT = 3_000_000


class Refused(Exception):
    """Nothing was compared, and why."""


# One thing of a host, by field, and one side's things of a section, by key.
Fields = dict[str, str]
Side = dict[str, Fields]
# A collected document's sections: each one's rows and its reason.
Sections = dict[str, tuple[list[tuple[str, Fields]], str]]
# The list of differences and one of its entries, as JSON.
Lists = dict[str, Any]
Entry = dict[str, Any]
# A version that moved: from, to, whether the list has it, and the things that went with it.
Move = TypedDict("Move", {"from": str, "to": str, "listed": bool, "with": set[tuple[str, str]]})


def is_list(value: object) -> TypeGuard[list[Any]]:
    return isinstance(value, list)


def is_object(value: object) -> TypeGuard[dict[str, Any]]:
    """A JSON object, whose names are all text."""
    return isinstance(value, dict)


def family(system: str) -> str:
    return system.split("/", maxsplit=1)[0]


# ---- The lists --------------------------------------------------------------------------------------------------------


def check_entry(member: str, number: int, entry: Any) -> None:
    where = f"Entry {number} of {member}"
    if not is_object(entry):
        raise Refused(f"{where} is no object")
    unknown = sorted(set(entry) - set(MEMBERS[member]) - set(LIMITS.get(member, ())))
    if unknown:
        raise Refused(f"{where} has an unknown member: {unknown[0]}")
    missing = sorted(set(MEMBERS[member]) - set(entry))
    if missing:
        raise Refused(f"{where} has no {missing[0]}")
    reason: Any = entry["reason"]
    systems: Any = entry["systems"]
    if not isinstance(reason, str) or " " not in reason.strip():
        raise Refused(f"{where} has no reason in a sentence")
    if not is_list(systems) or not systems or any(s not in SYSTEMS for s in systems):
        raise Refused(f"{where} names no known system")
    if "section" in entry and any(entry["section"] not in SECTIONS[family(s)] for s in systems):
        raise Refused(f"{where} names no section of its system")
    if "fields" in entry:
        fields: Any = entry["fields"]
        if not is_list(fields) or not fields or not all(isinstance(f, str) and f for f in fields):
            raise Refused(f"{where} names no fields")
    check_limits(where, entry)
    if member == "trees":
        if not isinstance(entry["path"], str) or not re.fullmatch(r"(?:[A-Z]:)?(?:/[^/]+){2,}", entry["path"]):
            raise Refused(f"{where} has no full path of two names or more")
        return
    pattern = entry["pattern"]
    if (
        not isinstance(pattern, str)
        or not pattern.startswith("^")
        or not pattern.endswith("$")
        or pattern.endswith("\\$")
    ):
        raise Refused(f"{where} has a pattern that is not anchored with ^ and $")
    try:
        compiled = re.compile(pattern)
    except re.error:
        raise Refused(f"{where} has a pattern that does not read") from None
    if any(compiled.fullmatch(key) for key in NO_KEYS):
        raise Refused(f"{where} has a pattern that matches everything")
    if member in ("timed", "unordered") and any(s in WINDOWS for s in systems):
        raise Refused(f"{where} is for Linux alone")
    if member == "timed":
        line = entry["line"]
        if not isinstance(line, str) or not line.startswith("^") or not line.endswith("$"):
            raise Refused(f"{where} has a line that is not anchored with ^ and $")
        try:
            line = re.compile(line)
        except re.error:
            raise Refused(f"{where} has a line that does not read") from None
        if any(line.fullmatch(text) for text in ("", *NO_KEYS)):
            raise Refused(f"{where} has a line that takes every line")
    if member == "renamed" and "v" not in compiled.groupindex:
        raise Refused(f"{where} has no group v for the version")
    if member == "generated" and not re.fullmatch(r"[a-z-]+:.+", str(entry["package"])):
        raise Refused(f"{where} names no package as section:name")


def check_limits(where: str, entry: Entry) -> None:
    if "values" in entry:
        values: Any = entry["values"]
        if (
            not is_object(values)
            or not values
            or not all(
                is_list(allowed) and allowed and all(isinstance(v, str) and v for v in allowed)
                for allowed in values.values()
            )
        ):
            raise Refused(f"{where} has values that are no lists by field")
    if "equals" in entry and not (isinstance(entry["equals"], str) and entry["equals"]):
        raise Refused(f"{where} names no thing to be equal to")
    if "within" in entry and not (type(entry["within"]) is int and entry["within"] > 0 and "size" in entry["fields"]):
        raise Refused(f"{where} has a within that is no number of bytes for a size")
    if "least" in entry and not (type(entry["least"]) is int and entry["least"] > 0 and "size" in entry["fields"]):
        raise Refused(f"{where} has a least that is no number of bytes for a size")
    if "shown" in entry and not (isinstance(entry["shown"], str) and entry["shown"]):
        raise Refused(f"{where} names no row of the tools to be shown")
    if "size" in entry and entry["size"] is not True:
        raise Refused(f"{where} has a size that is not true")
    if "but" in entry:
        try:
            but = re.compile(entry["but"])
        except (re.error, TypeError):
            raise Refused(f"{where} has a but that does not read") from None
        if any(but.sub("", text) != text for text in NO_KEYS):
            raise Refused(f"{where} has a but that takes everything")


def read_lists(path: str | pathlib.Path) -> Lists:
    try:
        document: Any = json.loads(pathlib.Path(path).read_text("utf-8"))
    except OSError:
        raise Refused("The list of differences could not be read") from None
    except ValueError:
        raise Refused("The list of differences is not JSON") from None
    if not is_object(document):
        raise Refused("The list of differences is no object")
    unknown = sorted(set(document) - set(MEMBERS))
    if unknown:
        raise Refused(f"The list of differences has an unknown member: {unknown[0]}")
    for member in MEMBERS:
        entries = document.setdefault(member, [])
        if not is_list(entries):
            raise Refused(f"{member} is no list")
        for number, entry in enumerate(entries, 1):
            check_entry(member, number, entry)
    return document


# ---- The documents ----------------------------------------------------------------------------------------------------


def shown(text: str) -> str:
    """A version or a path as it was before the collector kept it from the transport's mask."""
    return re.sub(r"(?<=\d)`(?=\d)", "", re.sub(r"(?<=\d)\^(?=\d)", ".", text))


def parse(text: str, which: str) -> tuple[str, Sections]:
    """A collected document: its system, and each section's rows and reason."""
    broken = f"{which} is cut off or is not a collected document"
    try:
        document: Any = json.loads(text)
        if document["format"] != "1" or document["end"] != "end" or document["system"] not in SYSTEMS:
            raise Refused(broken)
        sections: Sections = {}
        for rows, reason, name in document["sections"]:
            read: list[tuple[str, Fields]] = []
            for fields, key in rows:
                if not isinstance(key, str) or not all(isinstance(v, str) for v in fields.values()):
                    raise Refused(broken)
                if fields.get("sha256") == TOO_LARGE:  # A size alone MUST NOT make two files the same.
                    fields = {**fields, "state": "unreadable"}
                read.append((shown(key), {f: shown(v) for f, v in fields.items()}))
            if name in sections or not isinstance(reason, str):
                raise Refused(broken)
            sections[name] = (read, reason)
    except (ValueError, KeyError, TypeError, AttributeError):
        raise Refused(broken) from None
    return document["system"], sections


def project_of(text: str, which: str) -> str:
    """The project whose host a document that `parse` has read was collected on."""
    project = json.loads(text).get("project")
    if not isinstance(project, str) or not NAME.fullmatch(project):
        raise Refused(f"{which} names no project")
    return project


def renamed(key: str, patterns: list[re.Pattern[str]]) -> tuple[str, str] | None:
    """The key without its version and the version that was taken out, or None for a key that keeps its name."""
    for pattern in patterns:
        found = pattern.fullmatch(key)
        if found:
            return key[: found.start("v")] + "<v>" + key[found.end("v") :], found["v"]
    return None


def keyed(rows: list[tuple[str, Fields]], patterns: list[re.Pattern[str]], packages: list[re.Pattern[str]]) -> Side:
    """The rows by key. Names that carry their version become one row, and equal keys are numbered."""
    plain: dict[str, list[Fields]] = {}
    families: dict[str, list[tuple[str, Fields]]] = {}
    for key, fields in rows:
        if "pkg" in fields:
            section, _, name = fields["pkg"].partition(":")
            new = renamed(name, packages) if section == "packages" else None
            if new:
                fields = {**fields, "pkg": f"{section}:{new[0]}"}
        new = renamed(key, patterns)
        if new:
            families.setdefault(new[0], []).append((new[1], fields))
        else:
            plain.setdefault(key, []).append(fields)
    for key, members in families.items():
        joined: Fields = {"count": str(len(members))}
        for field in sorted({f for _, fields in members for f in fields}):
            if field == "version":
                joined[field] = "; ".join(sorted(f"{v} {fields.get(field, 'none')}" for v, fields in members))
            else:
                joined[field] = ", ".join(sorted({fields.get(field, "none") for _, fields in members}))
        plain[key] = [joined]
    result: Side = {}
    for key, found in plain.items():
        found.sort(key=lambda fields: json.dumps(fields, sort_keys=True))
        for number, fields in enumerate(found, 1):
            result[key if number == 1 else f"{key} #{number}"] = fields
    return result


def one_line(text: str) -> str:
    return re.sub(r"[\x00-\x1f\x7f]", "?", text)


def short(field: str, value: str | None) -> str:
    if value is None:
        return "none"
    if field == "sha256":
        return value[:12]
    return value if len(value) <= 100 else value[:100] + "..."


def unreadable(fields: Fields) -> bool:
    """Whether a thing, or one of a family that became one row, could not be read."""
    return "unreadable" in fields.get("state", "").split(", ")


def permits(entry: Entry, field: str, things: Sequence[Fields | None], sides: Sequence[Side]) -> bool:
    """Whether the entry's limits let this field differ. `things` are the two sides' fields, `sides` their sections."""
    present = [(thing, side) for thing, side in zip(things, sides, strict=True) if thing is not None]
    for name, allowed in entry.get("values", {}).items():
        if any(thing.get(name) not in allowed for thing, _ in present):
            return False
    if "equals" in entry:
        for thing, side in present:
            if thing.get(field) is None or thing.get(field) != side.get(entry["equals"], {}).get(field):
                return False
    if "least" in entry:  # It binds every field of the entry: a thing that is too small is not what the reason says.
        for thing, _ in present:
            size = thing.get("size", "")
            if not size.isdigit() or int(size) < entry["least"]:
                return False
    both = [thing.get(field) for thing, _ in present]
    if field == "size" and "within" in entry:
        if (
            len(both) != 2
            or not all(v and v.isdigit() for v in both)
            or abs(int(str(both[0])) - int(str(both[1]))) > entry["within"]
        ):
            return False
    if "but" in entry:
        if len(both) != 2 or None in both or len({re.sub(entry["but"], "", str(v)) for v in both}) != 1:
            return False
    return True


class Comparison:
    def __init__(self, lists: Lists, system: str) -> None:
        self.system = system
        mine = {member: [e for e in entries if system in e["systems"]] for member, entries in lists.items()}
        self.differences = [(e, re.compile(e["pattern"])) for e in mine["differences"]]
        self.generated = [(re.compile(e["pattern"]), e["package"]) for e in mine["generated"]]
        self.renamed = mine["renamed"]
        case = re.IGNORECASE if system in WINDOWS else 0  # As the collector of each system matches them.
        self.unhashed = [re.compile(e["pattern"], case) for e in mine["unhashed"]]
        self.by_content = 0
        self.used: set[int] = set()
        self.faults: list[str] = []
        self.moves: dict[str, Move] = {}
        self.apart: list[str] = []
        self.refusals: list[str] = []
        self.excused: list[str] = []
        self.things = self.listed = 0
        # The two sides of the section that is being compared, and of the tools.
        self.sides: Sequence[Side] = ({}, {})
        self.tools: Sequence[Side] = ({}, {})

    def is_listed(self, section: str, key: str, field: str) -> bool:
        found = False
        things = (self.sides[0].get(key), self.sides[1].get(key))
        for number, (entry, pattern) in enumerate(self.differences):
            if (
                entry["section"] == section
                and field in entry["fields"]
                and pattern.fullmatch(key)
                and ("shown" not in entry or all(entry["shown"] in tools for tools in self.tools))
                and permits(entry, field, things, self.sides)
            ):
                self.used.add(number)
                found = True
        return found

    def may_be_unreadable(self, section: str, key: str) -> bool:
        """An entry permits a thing that neither side could read only when its values name `unreadable` for state."""
        found = False
        for number, (entry, pattern) in enumerate(self.differences):
            if (
                entry["section"] == section
                and "state" in entry["fields"]
                and pattern.fullmatch(key)
                and "unreadable" in entry.get("values", {}).get("state", ())
            ):
                self.used.add(number)
                found = True
        return found

    def owner(self, section: str, key: str, one: Fields | None, two: Fields | None) -> str | None:
        """The package or tool a thing came with."""
        for fields in (one, two):
            if fields and "pkg" in fields:
                return fields["pkg"]
        if section == "files":
            for pattern, package in self.generated:
                if pattern.fullmatch(key):
                    return package
        return None

    def follows(self, owner: str | None, field: str, one: str | None, two: str | None) -> bool:
        """Whether a difference goes with its owner's new version, and so is no fault of its own."""
        if owner is None:
            return False
        move = self.moves.get(owner)
        if move is None or field not in FOLLOW:
            return False
        if field == "size":
            return "0" not in (one, two)  # An emptied program is as good as a missing one.
        section = owner.partition(":")[0]
        if field == "sha256" or (section in VERSIONED and section not in MOVES_FREELY and not move["listed"]):
            return True
        template = TOOL_TARGETS.get(owner)
        if field != "target" or template is None:
            return False
        return one == template.replace("<v>", move["from"]) and two == template.replace("<v>", move["to"])

    def difference(
        self, section: str, key: str, field: str, one: str | None, two: str | None, owner: str | None
    ) -> None:
        if self.is_listed(section, key, field):
            self.listed += 1
        elif self.follows(owner, field, one, two):
            self.moves[str(owner)]["with"].add((section, key))
        elif field == "presence":
            side = "first" if one is not None else "second"
            self.faults.append(f"Fault: {section} {key}: only on the {side}")
        else:
            self.faults.append(f"Fault: {section} {key}: {field} differs, {short(field, one)} -> {short(field, two)}")

    def moved(self, section: str, one: Side, two: Side) -> None:
        """The versions that are on both sides and differ. They come first, since other things follow them."""
        self.sides = (one, two)
        for key in sorted(one.keys() & two.keys()):
            a, b = one[key].get("version"), two[key].get("version")
            if a is not None and b is not None and a != b:
                listed = self.is_listed(section, key, "version")
                self.listed += listed
                self.moves[f"{section}:{key}"] = {"from": a, "to": b, "listed": listed, "with": set()}

    def passing(self, section: str, one: Side, two: Side) -> None:
        """A set-up's unit of one run that is still there, on either side or on both."""
        for side, things in (("first", one), ("second", two)):
            for key, fields in sorted(things.items()):
                if PASSING.fullmatch(key) or fields.get("enabled") == "transient":
                    self.faults.append(
                        f"Fault: {section} {key}: a unit of one passing run is still there, on the {side}"
                    )

    def failed(self, section: str, one: Side, two: Side) -> None:
        """A unit that failed on one side alone is a difference already. One that failed on both is a fault too."""
        for key in sorted(one.keys() & two.keys()):
            if one[key].get("active") == "failed" and two[key].get("active") == "failed":
                self.faults.append(f"Fault: {section} {key}: the unit failed, on both sides")

    def not_by_content(self, key: str, one: Fields, two: Fields) -> bool:
        """Whether the list left this file unhashed, so that its content was not compared."""
        return any(p.fullmatch(key) for p in self.unhashed) and all(
            "sha256" not in f and f.get("type") not in ("dir", "link") and not unreadable(f) for f in (one, two)
        )

    def section(self, section: str, one: Side, two: Side) -> None:
        self.sides = (one, two)
        for key in sorted(one.keys() | two.keys()):
            a, b = one.get(key), two.get(key)
            owner = self.owner(section, key, a, b)
            if a is None or b is None:
                self.things += 1
                self.difference(section, key, "presence", None if a is None else "", None if b is None else "", owner)
                continue
            found = len(self.faults)
            if not (unreadable(a) and unreadable(b)):
                self.things += 1
            elif self.may_be_unreadable(section, key):
                self.excused.append(f"Not compared, as the list permits, unreadable on both: {section} {key}")
            else:
                self.apart.append(f"Not compared, unreadable on both: {section} {key}")
            for field in sorted((a.keys() | b.keys()) - {"pkg"}):
                if a.get(field) == b.get(field):
                    continue
                if field == "version" and f"{section}:{key}" in self.moves and section in VERSIONED:
                    continue
                self.difference(section, key, field, a.get(field), b.get(field), owner)
            if section == "files" and len(self.faults) == found and self.not_by_content(key, a, b):
                self.by_content += 1

    def run(self, one: Sections, two: Sections) -> None:
        expected = SECTIONS[family(self.system)]
        ready: dict[str, list[Side]] = {}
        for name in expected:
            sides: list[Side] = []
            for side, sections in (("first", one), ("second", two)):
                rows, reason = sections.get(name, ([], "It is missing"))
                if reason or not rows:
                    self.refusals.append(
                        f"Section {name} could not be compared, on the {side}: {reason or 'It is empty'}"
                    )
                else:
                    patterns = [re.compile(e["pattern"]) for e in self.renamed if e["section"] == name]
                    packages = [re.compile(e["pattern"]) for e in self.renamed if e["section"] == "packages"]
                    sides.append(keyed(rows, patterns, packages))
            if len(sides) == 2:
                ready[name] = sides
        self.tools = ready.get("tools", self.tools)
        for name in expected:
            if name in ready and name in VERSIONED:
                self.moved(name, *ready[name])
        for name in expected:
            if name in ready:
                self.section(name, *ready[name])
        if "files" in ready and all(ERROR_FILE in side for side in ready["files"]):
            self.faults.append(f"Fault: files {ERROR_FILE}: the set-up's own worker failed, on both sides")
        for name in ("units", "running"):
            if name in ready:
                self.passing(name, *ready[name])
                self.failed(name, *ready[name])

    def report(self) -> tuple[int, list[str]]:
        moved: list[str] = []
        moved_notes: list[str] = []
        versions: list[str] = []
        for owner, move in sorted(self.moves.items()):
            if move["listed"]:
                continue
            section, _, key = owner.partition(":")
            name = key if section in ("packages", "programs") else f"{key} ({section})"
            change = f"{move['from']} -> {move['to']}"
            if move["with"]:
                change += f" (with it, {len(move['with'])} things of its own differ)"
            if section in MOVES_FREELY:
                moved.append(f"Moved between the two installs: {name} {change}")
                moved_notes.append(f"Note: a tool that moved was not judged: {name}")
            else:
                versions.append(f"Fault: {name} has another version, {change}")
        faults = versions + self.faults
        lines = self.refusals + moved + moved_notes + self.excused + self.apart
        if self.by_content:
            lines.append(f"Not compared by content, by the list: {self.by_content} files")
        lines += faults
        for number, (entry, _) in enumerate(self.differences):
            if number not in self.used:
                lines.append(
                    f"Unused entry on the list: {entry['section']} {entry['pattern']} {','.join(entry['fields'])}"
                )
        if self.refusals or self.apart:
            code = 2
            lines.append(
                f"Verdict: NOT COMPARED: {len(self.refusals)} sections and {len(self.apart)} things could not be "
                "compared."
            )
        elif faults:
            code = 1
            lines.append(f"Verdict: NOT THE SAME: {len(faults)} faults.")
        else:
            code = 0
            lines.append(
                f"Verdict: the same. {self.things} things compared, {self.listed} differences on the list, "
                f"{len(moved)} versions moved."
            )
        return code, [one_line(line) for line in lines]


def compare(first: str | pathlib.Path, second: str | pathlib.Path, lists: Lists) -> int:
    """Prints what differs between two documents' files, and returns the exit code."""
    documents: list[tuple[str, Sections]] = []
    projects: list[str] = []
    for path in (first, second):
        try:
            text = pathlib.Path(path).read_text("utf-8")
        except (OSError, UnicodeError):
            raise Refused(f"{path} could not be read") from None
        documents.append(parse(text, str(path)))
        projects.append(project_of(text, str(path)))
    (system, one), (other, two) = documents
    if system != other:
        raise Refused(f"The two documents are of two systems, {system} and {other}")
    if projects[0] == projects[1]:
        raise Refused(f"The two documents are of one project, {projects[0]}")
    comparison = Comparison(lists, system)
    comparison.run(one, two)
    code, lines = comparison.report()
    head = f"Comparing {system}: the first is {projects[0]} ({first}), the second is {projects[1]} ({second})"
    print(head, *lines, sep="\n", flush=True)
    return code


# ---- Collecting -------------------------------------------------------------------------------------------------------


def check_name(project: str, system: str | None = None) -> str:
    found = NAME.fullmatch(project)
    if not found:
        raise Refused("A project's name MUST be v<4 digits>-<arm|amd|win|gpu>-<2 digits><letter>")
    if system and OF_NAME[found[1]] != system:
        raise Refused(f"The name {project} says {OF_NAME[found[1]]}, not {system}")
    return OF_NAME[found[1]]


def collector(system: str, project: str, lists: Lists) -> str:
    """The script a new host runs: its collector, with what of the lists it reads written into it."""
    sent: dict[str, Any] = {"project": project}  # A JSON document that is written
    for member in ("trees", "unhashed", "timed", "unordered"):
        sent[member] = [e for e in lists[member] if system in e["systems"]]
    data = json.dumps(sent, ensure_ascii=True)
    windows = system in WINDOWS
    path = HERE / ("compare-hosts-windows.ps1" if windows else "compare-hosts-linux.py")
    place = "$ListsJson = ''  # @LISTS@" if windows else "LISTS = None  # @LISTS@"
    try:
        source = path.read_text("utf-8")
    except OSError:
        raise Refused(f"{path.name} could not be read") from None
    if source.count("\n" + place + "\n") != 1:
        raise Refused(f"{path.name} has no one place for the lists")
    if windows:
        return source.replace(place, "$ListsJson = @'\n" + data + "\n'@")
    source = source.replace(place, f"LISTS = json.loads({data!r})")
    return (
        "login=$(bash -l -c 'printf %s \"$PATH\"' </dev/null 2>/dev/null) || login=\n"
        'sudo -n python3 -I - "$PATH" "$login" <<\'COMPARE_HOSTS_END\'\n' + source + "COMPARE_HOSTS_END\n"
    )


def spooled(spool: str | None) -> list[str]:
    return ["--spool", spool] if spool else []


def check_new(out: str | pathlib.Path) -> None:
    """An older answer MUST NOT stand where this run's would."""
    if os.path.lexists(out):
        raise Refused(f"{out} exists already")


def collect(project: str, system: str, out: str | pathlib.Path, timeout: int, spool: str | None = None) -> None:
    """Runs the collector on the project's host and writes its document to `out`."""
    check_name(project, system)
    check_new(out)
    script = collector(system, project, read_lists(LISTS))
    transport = os.environ.get("COMPARE_HOSTS_TRANSPORT") or str(HERE / "new-host-times.py")
    if not os.path.isfile(transport):
        raise Refused("The program that reaches a new host is not there")
    try:
        # On its limit, subprocess.run ends the transport that it started here.
        argv = [sys.executable, transport, "script", project, "--timeout", str(timeout)] + spooled(spool)
        done = subprocess.run(
            argv,
            input=script,
            capture_output=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout + 60,
            check=False,
        )
    except subprocess.TimeoutExpired:
        raise Refused(f"The collection on {project} did not end in time") from None
    if done.returncode != 0:
        raise Refused(f"The collection on {project} failed with exit {done.returncode}")
    lines = [line[len("COMPARE-HOSTS ") :] for line in done.stdout.split("\n") if line.startswith("COMPARE-HOSTS ")]
    if len(lines) != 1:
        cut = " and the answer was cut" if len(done.stdout) >= CUT_AT else ""
        raise Refused(f"The collection on {project} gave no document{cut}")
    text = lines[0].rstrip("\r")
    found, _ = parse(text, f"The document of {project}")
    if found != system:
        raise Refused(f"The host of {project} is {found}, not {system}")
    if project_of(text, f"The document of {project}") != project:
        raise Refused(f"The document of {project} is of another project")
    try:
        with open(out, "x", encoding="utf-8") as handle:
            handle.write(text + "\n")
    except OSError:
        raise Refused(f"{out} could not be written") from None


def secrets_look(program: str, project: str, folder: pathlib.Path, spool: str | None) -> tuple[int, list[str]]:
    """secret-places.py's look on one host, then its judgement. Returns the worst exit and what both said."""
    out = str(folder / f"{project}-secrets.json")
    said = [f"The look for secrets on {project}:"]
    codes: list[int] = []
    for argv in (["look", project, "--out", out] + spooled(spool), ["judge", out]):
        try:
            # On its limit, subprocess.run ends the program that it started here.
            done = subprocess.run(
                [sys.executable, program, *argv],
                capture_output=True,
                stdin=subprocess.DEVNULL,
                encoding="utf-8",
                errors="replace",
                timeout=900,
                check=False,
            )
        except subprocess.TimeoutExpired:
            said.append(f"Refused: the {argv[0]} for secrets on {project} did not end in time")
            codes.append(2)
            break
        said += (done.stdout + done.stderr).splitlines()
        codes.append(done.returncode if done.returncode in (0, 1, 2) else 2)
        if codes[-1] != 0:
            break
    return max(codes), said


def pair(first: str, second: str, folder: str | pathlib.Path, timeout: int, spool: str | None = None) -> int:
    system = check_name(first)
    if check_name(second) != system:
        raise Refused("The two projects are of two systems")
    if first == second:
        raise Refused("The two projects are one and the same")
    folder = pathlib.Path(folder)
    projects = (first, second)
    files = [folder / f"{project}.json" for project in projects]
    for path in files:
        check_new(path)
    try:
        folder.mkdir(parents=True, exist_ok=True)
    except OSError:
        raise Refused(f"{folder} could not be made") from None
    codes = [0]
    with concurrent.futures.ThreadPoolExecutor(2) as both:
        collections = [both.submit(collect, p, system, f, timeout, spool) for p, f in zip(projects, files, strict=True)]
        for collection in collections:
            try:
                collection.result()
            except Refused as refused:
                print(f"Refused: {refused}", flush=True)
                codes.append(2)
        if codes == [0]:
            try:
                codes.append(compare(files[0], files[1], read_lists(LISTS)))
            except Refused as refused:
                print(f"Refused: {refused}", flush=True)
                codes.append(2)
        program = os.environ.get("COMPARE_HOSTS_SECRETS") or str(HERE / "secret-places.py")
        if not os.path.isfile(program):
            print("Refused: the program that looks for secrets is not there", flush=True)
            codes.append(2)
        else:
            # The look writes only a file that is not there, so each run has a folder of its own.
            looks = pathlib.Path(tempfile.mkdtemp(prefix="secrets-", dir=folder))

            def look(project: str) -> tuple[int, list[str]]:
                return secrets_look(program, project, looks, spool)

            for code, said in both.map(look, projects):
                print(*said, sep="\n", flush=True)
                codes.append(code)
    return max(codes)


class Parser(argparse.ArgumentParser):
    def error(self, message: str) -> NoReturn:
        raise Refused(f"The command does not read: {message}")


def main(argv: list[str]) -> int:
    parser = Parser(prog="compare-hosts.py", description="Compares two new hosts of one system.")
    commands = parser.add_subparsers(dest="command", required=True, parser_class=Parser)
    one = commands.add_parser("collect")
    one.add_argument("project")
    one.add_argument("--system", required=True, choices=SYSTEMS)
    one.add_argument("--out", required=True)
    two = commands.add_parser("compare")
    two.add_argument("first")
    two.add_argument("second")
    two.add_argument("--differences", default=str(LISTS))
    both = commands.add_parser("pair")
    both.add_argument("first")
    both.add_argument("second")
    both.add_argument("--out", required=True)
    for command in (one, both):
        command.add_argument("--timeout", type=int, default=180)
        command.add_argument("--spool")
    try:
        args = parser.parse_args(argv)
        if args.command == "compare":
            return compare(args.first, args.second, read_lists(args.differences))
        if args.command == "collect":
            collect(args.project, args.system, args.out, args.timeout, args.spool)
            print(f"Collected {args.project} into {args.out}", flush=True)
            return 0
        return pair(args.first, args.second, args.out, args.timeout, args.spool)
    except Refused as refused:
        print(f"Refused: {refused}", flush=True)
        return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
