# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Rehearse a pushed PowerShell pin before merging it (#0702, D255 H11).

RFC 2119 keywords are binding. The keeper MUST have the two relays running and the numbered Windows
test hosts set up for this check alone. See docs/new-powershell.md for the approvals and the procedure.
"""

import argparse
import concurrent.futures
import importlib.util
import json
import os
import pathlib
import re
import secrets
import subprocess
import sys
import time
from types import ModuleType

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parents[1]
Pin = tuple[str, str, str]
Counts = dict[str, tuple[int, int]]
Report = tuple[int, list[str]]


def relay() -> ModuleType:
    spec = importlib.util.spec_from_file_location("new_hosts", HERE / "new-host-times.py")
    if not spec or not spec.loader:
        raise ImportError("Missing new-host relay")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


sys.dont_write_bytecode = True
new_hosts = relay()
fleet = new_hosts.spool_of


def pins(repo: pathlib.Path, ref: str) -> Pin:
    """Read the pushed tree, including both copies of the pin before the move to powershell-7.ps1."""
    sha: str = fleet.commit(repo, ref)
    lines: str = fleet.git(
        repo, "grep", "-IHE", r"^\s*\$PowerShell7(Version|ZipSha256|ReleaseBase)\s*=", sha, "--", "box/windows"
    )
    return checked_pin(sha, lines)


def checked_pin(sha: str, lines: str) -> Pin:
    files: dict[str, set[str]] = {}
    values: dict[str, set[str]] = {"Version": set(), "ZipSha256": set(), "ReleaseBase": set()}
    for line in lines.splitlines():
        _, path, assignment = line.split(":", 2)
        match = re.fullmatch(r"\s*\$PowerShell7(Version|ZipSha256|ReleaseBase)\s*=\s*'([^']+)'\s*", assignment)
        if not match or match[1] in files.setdefault(path, set()):
            raise ValueError("Unrecognized or repeated pin")
        files[path].add(match[1])
        values[match[1]].add(match[2])
    if set(files) not in (
        {"box/windows/powershell-7.ps1"},
        {"box/windows/bootstrap.ps1", "box/windows/install.ps1"},
    ) or any(set(values) != keys for keys in files.values()):
        raise ValueError("Incomplete pin")
    (version,), (digest,), (base,) = values.values()
    if (
        not re.fullmatch(r"7[.][0-9]+[.][0-9]+", version)
        or not re.fullmatch("[a-f0-9]{64}", digest)
        or base != "https://github.com/PowerShell/PowerShell/releases/download"
    ):
        raise ValueError("Invalid release pin")
    return sha, version, digest


def fleet_command(spool: pathlib.Path, args: list[str]) -> int:
    # The relay keeps the detailed reports. Its output can include paths and must stay off this page.
    done = subprocess.run(
        [sys.executable, "-I", str(HERE / "windows-fleet-run.py"), "--spool", str(spool), *args],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return done.returncode


def counts_from(folder: pathlib.Path, sha: str, hosts: list[str], version: str) -> tuple[int, Counts, str]:
    """Require matching evidence for every piece, regardless of the fleet command's exit."""
    plan, saved = (json.loads((folder / name).read_bytes()) for name in ("plan.json", "results.json"))
    if (
        any(d["sha"] != sha or d["tag"] != folder.name for d in (plan, saved))
        or plan["hosts"] != hosts
        or plan.get("patch")
    ):
        return 2, {}, "The Windows report belongs to another run"
    pieces, results = plan["pieces"], saved["results"]
    if not plan["run"] or not pieces or len(results) != len(pieces) or set(results) != {p["name"] for p in pieces}:
        return 2, {}, "A Windows piece has no result"
    counts: Counts = {}
    for piece in pieces:
        result = results[piece["name"]]
        if (
            result["run"] != plan["run"]
            or result["host"] != piece["host"]
            or result["host"] not in hosts
            or result["name"] != piece["name"]
            or result["ended"] != "itself"
            or not result["summary"]
        ):
            return 2, {}, "A Windows piece did not finish with a summary for this run"
        if not result.get("pwsh_version"):
            return 2, {}, "A Windows result lacks its PowerShell version"
        if result["pwsh_version"] != version:
            return 1, {}, "A Windows test ran with the wrong PowerShell"
        if piece["kind"] == "file":
            key = fleet.words_of(piece)
            if key in counts:
                return 2, {}, "A Windows file or part appears twice"
            counts[key] = result["passed"], 0
        elif piece["kind"] == "crates":
            if not result["programs"]:
                return 2, {}, "No Rust test program ran"
            total = ignored = 0
            for program in result["programs"]:
                key = "Rust " + program["name"]
                if key in counts or not program["result"]:
                    return 2, {}, "A Rust test program has no unique result"
                if program["exit"] != 0 or program["failed"]:
                    return 1, {}, "A Rust test program failed"
                counts[key] = program["passed"], program["ignored"]
                total += program["passed"]
                ignored += program["ignored"]
            if (total, ignored) != (result["passed"], result["ignored"]):
                return 2, {}, "The Rust test programs do not add up"
        else:
            return 2, {}, "Unknown Windows test piece"
    if {p["kind"] for p in pieces} != {"file", "crates"}:
        return 2, {}, "The whole Windows check needs both scripts and crates"
    if any(fleet.judge(plan, results)):
        return 1, {}, "The Windows check failed, skipped tests or its parts did not add up"
    passed = sum(n for n, _ in counts.values())
    return 0, counts, f"{passed:,} passed across {len(counts)} file parts and Rust programs"


def windows(spool: pathlib.Path, hosts: str, base: Pin, candidate: Pin) -> Report:
    lines: list[str] = []
    code = 0
    checks: list[Counts] = []
    try:
        if fleet_command(spool, ["wake", hosts]):
            lines.append("The Windows fleet did not wake")
            code = 2
        else:
            for label, (sha, version, digest) in (("Main", base), ("Candidate", candidate)):
                tag = "ps-" + label.lower() + "-" + secrets.token_hex(5)
                args = ["check", hosts, "--at", sha, "--tag", tag, "--list", "whole"]
                args += ["--powershell", version, digest]
                print(f"{label} Windows check started with tag {tag}", flush=True)
                exit_code = fleet_command(spool, args)
                try:
                    status, counts, message = counts_from(spool / "runs" / tag, sha, fleet.host_numbers(hosts), version)
                except OSError, ValueError, KeyError, TypeError, AttributeError:
                    status, counts, message = 2, {}, "No readable Windows result for this run"
                if exit_code and not status:
                    status, message = 2, "The fleet did not confirm its result"
                lines.append(f"{label} Windows check `{tag}` requested PowerShell {version} — {message}")
                code = max(code, status)
                checks.append(counts)
                if exit_code == 3:
                    code = 2
                    lines.append("A Windows run timed out")
                    break
            if not code:
                before, after = checks
                missing = len(before.keys() ^ after.keys())
                changed = sum(before[k] != after[k] for k in before.keys() & after.keys())
                if missing:
                    lines.append(f"No matching result for {missing} file parts or Rust programs")
                    code = 2
                elif changed:
                    lines.append(f"Counts changed for {changed} file parts or Rust programs")
                    code = 1
                else:
                    lines.append("Every file, part and Rust test program matched its count on main")
    finally:
        if fleet_command(spool, ["sleep", hosts]):
            lines.append("The Windows fleet did not confirm sleep")
            code = max(code, 1)
    return code, lines


def run(a: argparse.Namespace) -> Report:
    hosts: list[str] = fleet.host_numbers(a.hosts)
    if not hosts or not re.fullmatch("[0-9]{4}", a.card):
        return 2, ["Give a four-digit card and the dedicated Windows fleet numbers"]
    spool = pathlib.Path(a.spool).expanduser().resolve()
    fresh = pathlib.Path("~/.new-hosts").expanduser().resolve()
    if spool == fresh:
        return 2, ["The two relays need separate spools"]
    if a.dry_run:
        print(f"Plan for #{a.card}. Allow about 30 to 45 minutes on four test hosts. Retire within four hours.")
        print(
            "Build both commits. Time two new Windows xl hosts per commit together and check each version and the 10% limit."
        )
        print(
            "Make a fifth xl host on main with D:32. Seed profile, settings and data. Sync and check one warning and the old version."
        )
        print("Stop and start it. Check the new version, preserved files and absence of the old folder.")
        if a.gpu:
            print("Add a sixth Windows xl host with an L4 GPU and verify its version.")
        print(
            f"Wake {len(hosts)} Windows test hosts. Run the whole check with main's zip and then the candidate's. Compare every count."
        )
        print("Retire all new hosts, put the test hosts to sleep and write the verdict. No host started.")
        return 0, []
    try:
        base, candidate = pins(REPO, "origin/main"), pins(REPO, a.commit)
    except new_hosts.Refused, OSError, ValueError:
        return 2, ["Could not verify both pushed commits and their PowerShell pins"]
    if base[1] == candidate[1] or base[2] == candidate[2]:
        return 1, ["The candidate needs a different PowerShell version and zip digest"]
    lines = [
        f"Main `{base[0]}` runs PowerShell {base[1]}",
        f"Candidate `{candidate[0]}` requests PowerShell {candidate[1]}",
    ]
    code = 0
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        jobs = {
            "New hosts": pool.submit(
                new_hosts.rehearse,
                fleet.open_spool(str(fresh)),
                a.card,
                base[0],
                candidate[0],
                base[1],
                candidate[1],
                a.gpu,
            ),
            "Windows fleet": pool.submit(windows, spool, a.hosts, base, candidate),
        }
        for name, job in jobs.items():
            try:
                status, notes = job.result()
                if not notes or status not in (0, 1, 2):
                    raise ValueError
                lines.extend(notes)
                code = max(code, status)
            except Exception as error:  # noqa: BLE001  # Neither raw relay failures nor a partial success can be published.
                code = 2
                lines.append(f"{name} could not be checked ({type(error).__name__}). Verify cleanup")
    return code, lines


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--commit", required=True, help="pushed commit with the candidate pin")
    parser.add_argument("--card", default="0658", help="approved four-digit card for new hosts")
    parser.add_argument(
        "--hosts", default=os.environ.get("WINDOWS_FLEET_HOSTS"), help="dedicated test fleet numbers, such as 17-20"
    )
    parser.add_argument(
        "--spool",
        default=os.environ.get("WINDOWS_FLEET_SPOOL") or "~/.windows-fleet",
        help="Windows test fleet spool only",
    )
    parser.add_argument("--gpu", action="store_true")
    parser.add_argument("--out", type=pathlib.Path, help="new Markdown report file")
    parser.add_argument("--dry-run", action="store_true")
    a = parser.parse_args(argv)
    began = time.monotonic()
    if not a.hosts:
        if a.dry_run:
            a.hosts = "01-04"
        else:
            print("MUST NOT GO IN — Give the approved fleet with --hosts")
            return 2
    page = a.out or pathlib.Path(f"rehearsal-{secrets.token_hex(5)}.md")
    try:
        if not a.dry_run:
            page.touch(exist_ok=False)
    except OSError:
        print("MUST NOT GO IN — A new report file could not be created")
        return 2
    try:
        code, lines = run(a)
    except OSError, new_hosts.Refused, ValueError:
        code, lines = 2, ["The input or relay could not be read. Verify cleanup"]
    if not code and a.dry_run:
        return 0
    verdict = "MAY GO IN" if code == 0 else "MUST NOT GO IN"
    elapsed = f"Elapsed {time.monotonic() - began:.1f} seconds"
    body = "\n".join(["# PowerShell rehearsal", "", elapsed, "", *[f"- {line}" for line in lines], "", verdict])
    if not a.dry_run:
        try:
            page.write_text(body + "\n", encoding="utf-8")
        except OSError:
            print("MUST NOT GO IN — The report could not be written")
            return 2
    print(body)
    return code


if __name__ == "__main__":
    sys.exit(main())
