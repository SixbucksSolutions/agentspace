# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Looks for secrets on a newly made host and judges each place against secret-places.json (#0651, D244 B8).

RFC 2119 keywords; the capitals are load-bearing. Process tool, not product.

    uv run scripts/live/secret-places.py look <project> --out <file> [--spool <dir>] [--timeout <s>]
    uv run scripts/live/secret-places.py judge <file> [--places <json>]

- look sends the collector of the project's system to the host and keeps what it answers. judge reads that file.
- <project> is a throwaway host's, v<card>-<arm|amd|win|gpu>-<nn><letter>, and its third part names the system.
- No value of any secret is in the collector's answer, in the file or in what is printed.
- What the collector did not read is no clean answer: unless the list names the place with the kind `unread`, the
  verdict is `Not judged`.
- SECRET_PLACES_TRANSPORT names a Python program that stands in for new-host-times.py. The tests set it.
- --out MUST NOT exist, so that a look that failed never leaves an older answer to be judged.

Exit 0: nothing amiss. 1: a secret out of its place, one line each. 2: refused, or not judged, a place that was not
read among them.
"""

import argparse
import json
import os
import pathlib
import re
import shlex
import subprocess
import sys
from typing import Any, TypeGuard

HERE = pathlib.Path(__file__).resolve().parent
PLACES = HERE / "secret-places.json"
PROJECT = re.compile(r"v[0-9]{4}-(arm|amd|win|gpu)-[0-9]{2}[a-l]")
LINUX, WINDOWS = ("arm", "amd"), ("win", "gpu")
KINDS = frozenset(
    (
        "private-key",
        "ssh-certificate",
        "github-token",
        "anthropic-key",
        "openai-key",
        "aws-key-id",
        "tailscale-key",
        "tailscale-node-key",
        "jwt",
        "slack-token",
        "pypi-token",
        "npm-token",
        "authorization-header",
        "url-password",
        "secret-assignment",
        "secret-file",
        "environment-name",
        "git-credential-helper",
        "git-extraheader",
        "auto-sign-in",
        "stored-credential",
        "dpapi-file",
        "leftover",
        "unread",
    )
)
# The kind of a find that holds a token file's value. No list entry can name it.
COPY = re.compile(r"a copy of [^\n]+'s value")
SECTIONS = {
    "linux": {"packages", "copies", "walk", "git", "units", "processes", "journal"},
    "windows": {
        "copies",
        "walk",
        "git",
        "environment",
        "processes",
        "services",
        "tasks",
        "registry",
        "cmdkey",
        "powershell-log",
    },
}
FIND = ("kind", "place", "owner", "group", "mode", "size")
# A pattern that matches one of these matches far more than one place.
PROBES = (
    "zz-probe-7q",
    "/zz-probe-7q",
    "/etc/zz-probe-7q",
    "/home/ubuntu/zz-probe-7q",
    "/var/lib/zz-probe-7q",
    "/tmp/zz-probe-7q",  # noqa: S108  # A text that a pattern is tried on: no file is made
    "C:\\zz-probe-7q",
    "C:\\Users\\agent\\zz-probe-7q",
    "C:\\ProgramData\\zz-probe-7q",
    "Unit zz-probe-7q",
    "Environment of zz-probe-7q",
    "Command line of zz-probe-7q",
)
MOST_ANSWER = 3_000_000


class Refused(Exception):
    """Nothing is judged, and why."""


def need(condition: object, why: str) -> None:
    if not condition:
        raise Refused(why)


def is_list(value: object) -> TypeGuard[list[Any]]:
    return isinstance(value, list)


def is_object(value: object) -> TypeGuard[dict[str, Any]]:
    """A JSON object, whose names are all text."""
    return isinstance(value, dict)


# ---- The list ---------------------------------------------------------------------------------------------------------


def words(value: Any) -> list[str]:
    values: Any = [value] if isinstance(value, str) else value
    need(
        is_list(values) and values and all(isinstance(v, str) and v for v in values),
        "A list entry has a member that is no name or list of names",
    )
    return values


def check_pattern(entry: dict[str, Any], at: str, anchored_end: bool) -> re.Pattern[str]:
    place: Any = entry.get("place")
    need(
        isinstance(place, str) and place.startswith("^") and (not anchored_end or place.endswith("$")),
        f"{at}: its place is not an anchored pattern",
    )
    try:
        pattern = re.compile(place, re.I if entry["systems"][0] in WINDOWS else 0)
    except re.error:
        raise Refused(f"{at}: its place is no pattern") from None
    need(not any(pattern.search(probe) for probe in PROBES), f"{at}: its place matches everything, or nearly")
    need(isinstance(entry.get("reason"), str) and entry["reason"].strip(), f"{at}: it has no reason")
    return pattern


def check_systems(entry: Any, at: str) -> None:
    need(isinstance(entry, dict), f"{at}: it is no object")
    systems = entry.get("systems")
    need(is_list(systems) and systems and all(s in LINUX + WINDOWS for s in systems), f"{at}: its systems")


def read_places(path: str | pathlib.Path) -> dict[str, Any]:
    try:
        data: Any = json.loads(pathlib.Path(path).read_text("utf-8"))
    except (OSError, ValueError):
        raise Refused("The list cannot be read") from None
    need(
        is_object(data) and set(data) == {"skip", "places"} and all(isinstance(v, list) for v in data.values()),
        "The list is an object of skip and places alone",
    )
    for n, rule in enumerate(data["skip"], 1):
        at = f"Skip rule {n}"
        check_systems(rule, at)
        need(set(rule) == {"systems", "place", "reason"}, f"{at}: it has systems, place and reason alone")
        check_pattern(rule, at, anchored_end=False)
    for n, entry in enumerate(data["places"], 1):
        at = f"List entry {n}"
        check_systems(entry, at)
        windows = entry["systems"][0] in WINDOWS
        need(all((s in WINDOWS) == windows for s in entry["systems"]), f"{at}: it mixes Linux and Windows")
        kinds = words(entry.get("kind"))
        need(all(k in KINDS for k in kinds), f"{at}: it names a kind that there is not")
        is_file = str(entry.get("place")).startswith(("^/", "^C:"))
        required = {"systems", "kind", "place", "needed", "reason"}
        access = {"owner", "readers" if windows else "mode"}
        # An entry that only says that a place is not read MAY leave out who holds it: Windows cannot always say.
        if is_file and kinds != ["unread"]:
            required |= access
        optional: set[str] = {"group"} if is_file and not windows else set()
        if is_file and kinds == ["unread"]:
            optional |= access
            need(
                access <= set(entry) or not access & set(entry),
                f"{at}: it has its owner and who may use it, or neither",
            )
        need(required <= set(entry) <= required | optional, f"{at}: it MUST have {', '.join(sorted(required))}")
        need(isinstance(entry["needed"], bool), f"{at}: needed is true or false")
        entry["pattern"], entry["kinds"] = check_pattern(entry, at, anchored_end=True), kinds
        if "owner" in entry:
            entry["owners"] = words(entry["owner"])
            if windows:
                entry["readers"] = words(entry["readers"])
            else:
                need(isinstance(entry["mode"], str) and re.fullmatch(r"[0-7]{3,4}", entry["mode"]), f"{at}: its mode")
            if "group" in entry:
                entry["groups"] = words(entry["group"])
    return data


# ---- The answer -------------------------------------------------------------------------------------------------------


def check_document(doc: Any) -> None:
    need(
        is_object(doc) and doc.get("v") == "1" and doc.get("end") == "end",
        "The document is cut off or no document",
    )
    system, finds, sections = doc.get("system"), doc.get("finds"), doc.get("sections")
    if not (system in SECTIONS and is_list(finds) and is_object(sections)):
        raise Refused("The document lacks a part")
    need(
        isinstance(doc.get("notes"), list) and all(isinstance(v, str) for v in doc["notes"]),
        "The document lacks a part",
    )
    need(str(doc.get("unread_more")).isdigit(), "The document lacks a part")
    for find in finds:
        need(
            is_object(find)
            and all(isinstance(find.get(k), str) for k in FIND)
            and (find["kind"] in KINDS or COPY.fullmatch(find["kind"]))
            and isinstance(find.get("why", ""), str),
            "A find in the document is damaged",
        )
    need(doc.get("count") == str(len(finds)), "The document's count of finds is not its finds")
    failed = [f"{name} ({state.removeprefix('failed ')})" for name, state in sections.items() if state != "ok"]
    need(not failed, "A part of the look failed: " + ", ".join(failed))
    need(set(sections) == SECTIONS[system], "A part of the look is missing")
    need(str(doc.get("files_read")).isdigit() and int(doc["files_read"]) > 0, "No file was read")


def what_is_wrong(find: dict[str, Any], entry: dict[str, Any], windows: bool) -> list[str]:
    """What keeps an entry from allowing a find at its place, or nothing."""
    if "owners" not in entry:
        return []
    wrong: list[str] = []

    def same(v: str) -> str:
        return v.lower() if windows else v

    if same(find["owner"]) not in [same(v) for v in entry["owners"]]:
        wrong.append(f"its owner is {find['owner'] or 'unknown'}, not {' or '.join(entry['owners'])}")
    if "groups" in entry and find["group"] not in entry["groups"]:
        wrong.append(f"its group is {find['group']}, not {' or '.join(entry['groups'])}")
    if windows:
        allowed = {v.lower() for v in entry["readers"]}
        readers = [v for v in find["mode"].split(";") if v]
        more = [v for v in readers if v.lower() not in allowed]
        if not readers:
            wrong.append("who may read it is unknown")
        elif more:
            wrong.append(f"{', '.join(more)} may read it, past {', '.join(entry['readers'])}")
    elif not re.fullmatch(r"[0-7]{3,4}", find["mode"]):
        wrong.append("its mode is unknown")
    elif int(find["mode"], 8) & ~int(entry["mode"], 8):
        wrong.append(f"its mode is {find['mode']}, wider than {entry['mode']}")
    return wrong


def judge(doc: Any, places: dict[str, Any], system: str) -> tuple[list[str], int]:
    """The lines to print, and the exit code: 0 clean, 1 a secret out of its place, 2 a place that was not read."""
    check_document(doc)
    windows = system in WINDOWS
    need(doc["system"] == ("windows" if windows else "linux"), "The document's system is not the project's")
    entries = [e for e in places["places"] if system in e["systems"]]
    lines: list[str]
    not_read: list[str]
    lines, not_read, faults = [], [], 0
    listed: set[str] = set()
    met: set[int] = set()
    for find in doc["finds"]:
        matched = [e for e in entries if find["kind"] in e["kinds"] and e["pattern"].fullmatch(find["place"])]
        met.update(id(e) for e in matched)
        wrongs = [what_is_wrong(find, e, windows) for e in matched]
        if matched and not all(wrongs):
            listed.add(find["place"])
            continue
        why = "; ".join(wrongs[0]) if wrongs else "it is not on the list"
        facts = ""
        if find["mode"] or find["owner"]:
            access = f"readers {find['mode']}" if windows else f"group {find['group']}, mode {find['mode']}"
            # Elsewhere a size would tell a value's length.
            size = f", {find['size']} bytes" if find["size"] and find["kind"] in ("leftover", "unread") else ""
            facts = f" (owner {find['owner']}, {access}{size})"
        if find["kind"] == "unread":
            more = f", and {why}" if wrongs else ""
            not_read.append(
                f"Not judged: {find['place']} was not read: {find.get('why') or 'no reason given'}{more}{facts}"
            )
            continue
        faults += 1
        lines.append(f"{find['place']}: {find['kind']}, {why}{facts}")
    lines += not_read
    unread = len(not_read) + int(doc["unread_more"])
    if int(doc["unread_more"]):
        lines.append(f"Not judged: {doc['unread_more']} more places were not read")
    for e in entries:
        if e["needed"] and id(e) not in met:
            lines.append(f"Note: a place that SHOULD be there was not found: {e['place']}")
    lines += [f"Note: {v}" for v in doc["notes"]]
    if faults:
        also = f" {unread} places were not read." if unread else ""
        lines.append(f"Verdict: {faults} SECRETS OUT OF PLACE.{also}")
    elif unread:
        lines.append(f"Not judged: {unread} places were not read, so this is no verdict on the whole host.")
    else:
        lines.append(
            f"Verdict: no secret out of its place. {doc['files_read']} files read, {len(listed)} places on the list."
        )
    return lines, 1 if faults else 2 if unread else 0


# ---- The look ---------------------------------------------------------------------------------------------------------


def script_for(system: str, places: dict[str, Any]) -> str:
    rules = json.dumps(
        {"skip": [{"place": r["place"], "reason": r["reason"]} for r in places["skip"] if system in r["systems"]]},
        separators=(",", ":"),
    )
    if system in WINDOWS:
        collector = (HERE / "secret-places-windows.ps1").read_text("utf-8")
        return f"$SecretPlacesRules = @'\n{rules}\n'@\n{collector}"
    collector = (HERE / "secret-places-linux.py").read_text("utf-8")
    return (
        f"#!/bin/bash\nexec sudo python3 -I - --rules {shlex.quote(rules)} <<'SECRET_PLACES_END'\n"
        f"{collector}SECRET_PLACES_END\n"
    )


def look(args: argparse.Namespace, system: str) -> int:
    places = read_places(PLACES)
    out = pathlib.Path(args.out)
    need(not out.exists(), "The --out file exists already, so nothing was done")
    transport = os.environ.get("SECRET_PLACES_TRANSPORT") or str(HERE / "new-host-times.py")
    need(os.path.isfile(transport), "The program that runs a script on a host is not there")
    command = [sys.executable, transport, "script", args.project, "--timeout", str(args.timeout)]
    if args.spool:
        command += ["--spool", args.spool]
    try:
        done = subprocess.run(
            command,
            input=script_for(system, places).encode(),
            capture_output=True,
            timeout=args.timeout + 120,
            check=False,
        )
    except subprocess.TimeoutExpired:
        raise Refused("The host did not answer in time") from None
    answer = done.stdout.decode("utf-8", "replace")
    need(len(answer) < MOST_ANSWER, "The answer is too long, so it is cut off")
    # Nothing of the host's answer is printed but what the document says.
    found = [line.strip() for line in answer.split("\n") if line.startswith("SECRET-PLACES ")]
    need(
        done.returncode == 0 and len(found) == 1,
        f"The collector gave no one document; the program that runs it ended with {done.returncode}",
    )
    try:
        doc: Any = json.loads(found[0].removeprefix("SECRET-PLACES "))
    except ValueError:
        raise Refused("The collector's document is cut off") from None
    need(is_object(doc), "The collector's document is no document")
    doc["project"] = args.project
    with open(out, "x", encoding="utf-8") as f:
        json.dump(doc, f, indent=1)
    check_document(doc)
    print(f"Collected: {doc['files_read']} files read, {doc['count']} finds. Written to {out}")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Looks for secrets on a new host.")
    commands = parser.add_subparsers(dest="command", required=True)
    one = commands.add_parser("look")
    one.add_argument("project")
    one.add_argument("--out", required=True)
    one.add_argument("--spool")
    one.add_argument("--timeout", type=int, default=600)
    two = commands.add_parser("judge")
    two.add_argument("file")
    two.add_argument("--places", default=str(PLACES))
    args = parser.parse_args(argv)
    try:
        if args.command == "look":
            m = PROJECT.fullmatch(args.project)
            if not m:
                raise Refused("A project here is v<4 digits>-<arm|amd|win|gpu>-<2 digits><letter>, and nothing else")
            return look(args, m[1])
        places = read_places(args.places)
        try:
            doc: Any = json.loads(pathlib.Path(args.file).read_text("utf-8"))
        except (OSError, ValueError):
            raise Refused("The document is missing or cut off") from None
        m = PROJECT.fullmatch(str(doc.get("project")) if is_object(doc) else "")
        if not m:
            raise Refused("The document names no project of a throwaway host")
        lines, code = judge(doc, places, m[1])
        print("\n".join(lines))
        return code
    except Refused as e:
        print(f"Not judged: {e}")
        return 2
    except Exception as e:  # noqa: BLE001  # The type's name alone: an exception's text can hold a value
        print(f"Not judged: the program failed with {type(e).__name__}")
        return 2


if __name__ == "__main__":
    sys.exit(main())
