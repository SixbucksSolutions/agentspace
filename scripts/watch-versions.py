# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Tell the keeper once per new version that has waited three days (#0701, D255 H11).

    uv run scripts/watch-versions.py [--once] [--root <checkout>] [--state <log>]

The watch checks the pins daily. The full release check in versions.py also checks lock files and security notices.
"""

import argparse
import datetime
import os
import pathlib
import subprocess
import sys
import time

import versions

DAY = 24 * 60 * 60


def until_next_check(state: pathlib.Path) -> float:
    """A Monitor can expire more often than once a day. Resume the wait on restart."""
    try:
        lines = state.read_text(encoding="utf-8").splitlines()
    except FileNotFoundError:
        return 0
    for line in reversed(lines):
        if line.startswith("Checked "):
            age = datetime.datetime.now(datetime.UTC) - versions.when(line.removeprefix("Checked "))
            return max(0, DAY - age.total_seconds()) if age.days >= 0 else 0
    return 0


def watch(root: pathlib.Path, state: pathlib.Path) -> None:
    """One day's check. A later run reads the log even if the keeper has restarted."""
    versions.NOW = datetime.datetime.now(datetime.UTC)
    versions.fetch.cache_clear()
    pins, strange = versions.read_pins(root)
    missing = not any(pin.look is versions.powershell for pin in pins)
    answers = versions.looked_up(pins)
    notices: dict[str, str] = {}
    missed = set[str]()
    for one in answers:
        if one.kind == "Not known":
            if "D254" in one.words:
                notices["PowerShell D254"] = one.words
            else:
                missed.add(one.name)
        elif one.kind == "Behind" and one.target:
            key = f"{one.name} {one.target}"
            notices[key] = f"Behind on {key} ({one.place})"

    state.parent.mkdir(parents=True, exist_ok=True)
    with state.open("a+", encoding="utf-8") as log:
        log.seek(0)
        seen = set(log.read().splitlines())
        for key in sorted(notices.keys() - seen, key=lambda name: (not name.startswith("PowerShell "), name.lower())):
            print(notices[key], flush=True)
            print(key, file=log, flush=True)
        issues: list[str] = []
        if missing:
            issues.append("No PowerShell pin found")
        if strange:
            issues.append(f"Review {len(strange)} pin diagnostics with uv run scripts/versions.py")
        if missed:
            issues.append(f"No usable internet answer for {len(missed)} tools")
        if issues:
            print("Version check incomplete. " + ". ".join(issues) + ".", flush=True)
        print(f"Checked {versions.NOW.isoformat()}", file=log)


def main() -> int:
    """Check at once, then once a day until stopped."""
    parser = argparse.ArgumentParser(description="Report newly overdue pins to the keeper.")
    parser.add_argument("--once", action="store_true", help="Check once and exit")
    parser.add_argument("--root", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parent.parent)
    parser.add_argument("--state", type=pathlib.Path, help="Log of versions already announced")
    args = parser.parse_args()
    state = (
        args.state
        or pathlib.Path(os.environ.get("AGENTSPACE_STATE_DIR") or pathlib.Path.home() / ".agentspace")
        / "version-watch.log"
    )
    if not args.once:
        try:
            if delay := until_next_check(state):
                time.sleep(delay)
        except (OSError, ValueError) as error:
            print(f"Could not read the version watch log ({type(error).__name__}). Checking now.", flush=True)
    while True:
        try:
            watch(args.root, state)
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            print(f"Version check failed ({type(error).__name__}). Check the checkout and the log.", flush=True)
            if args.once:
                return 1
        if args.once:
            return 0
        time.sleep(DAY)


if __name__ == "__main__":
    sys.exit(main())
