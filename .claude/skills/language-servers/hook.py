# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Shows a subagent the mistakes that router.py has heard of, since Claude Code shows them to the main session alone.

RFC 2119 keywords; the capitals are load-bearing.

- After an edit of a subagent it shows at once what has come since its last look, in any file of that checkout. It does
  not wait for this edit's own, which come at the next one or at the end.
- When the subagent ends it waits for what is still under way, 10 seconds at most, and shows what still stands, once.
- A mistake on a line that the last commit has too may have been there before. It is shown once, and named as such.
- An edit by a shell command is not seen: Claude Code tells of Edit and Write alone.
- It MUST NOT fail or hold up an edit: with no router, on another system than Linux, or at any error it says nothing.
"""

import contextlib
import json
import os
import pathlib
import sys
import tempfile
import time
from typing import Any

FOLDER = pathlib.Path(tempfile.gettempdir()) / "agentspace-language-servers"
WAIT = 10
MOST = 10  # Mistakes shown at once


def session() -> pathlib.Path | None:
    """The folder that the router and the hooks of one Claude Code share, named for its process. None but on Linux."""
    process = os.getppid()
    while sys.platform == "linux":
        name, _, rest = pathlib.Path(f"/proc/{process}/stat").read_text().partition("(")[2].rpartition(")")
        if name not in ("uv", "sh", "dash", "bash"):
            return FOLDER / str(process)
        process = int(rest.split()[1])
    return None


def write(path: pathlib.Path, content: dict[str, Any]) -> None:
    """Whole or not at all, since others read it meanwhile."""
    beside = path.with_name(f"{path.name}.{os.getpid()}")
    beside.write_text(json.dumps(content), encoding="utf-8")
    beside.replace(path)


def remember(memory: pathlib.Path, kind: str, values: list[str]) -> None:
    memory.parent.mkdir(parents=True, exist_ok=True)
    with memory.open("a", encoding="utf-8") as file:
        file.write("".join(json.dumps([kind, value]) + "\n" for value in values))


def checkout(path: str) -> str | None:
    """The nearest folder above a file that holds a `.git`, which is a file in a worktree. None if there is none."""
    return next((str(parent) for parent in pathlib.Path(path).parents if (parent / ".git").exists()), None)


def look(about: dict[str, Any]) -> str | None:
    """What to show for what Claude Code says of an edit or an end, or None."""
    folder = session()
    if folder is None or not about.get("agent_id") or about.get("stop_hook_active"):
        return None
    # Lines are only added to it, since the hooks of edits made at once run side by side.
    memory = folder / f"agent-{about['agent_id']}.jsonl"
    ending = about["hook_event_name"] == "SubagentStop"
    if not ending:
        remember(memory, "edited", [os.path.normpath(about["tool_input"]["file_path"])])
    known = [json.loads(line) for line in memory.read_text(encoding="utf-8").splitlines()] if memory.exists() else []
    edited = {value for kind, value in known if kind == "edited"}
    shown = {value for kind, value in known if kind == "shown"}
    if not edited:
        return None
    report = json.loads((folder / "report.json").read_text(encoding="utf-8"))
    roots = {checkout(path) for path in edited}
    until, quiet = time.monotonic() + WAIT, 0
    while ending and quiet < 2 and time.monotonic() < until:  # Twice, since one check may begin as another ends
        time.sleep(0.3)
        report = json.loads((folder / "report.json").read_text(encoding="utf-8"))
        written = (folder / "report.json").stat().st_mtime  # The router sees in a second what a shell command mended
        stale = any(path in edited and os.path.getmtime(path) > written for path in report["files"])
        quiet = 0 if stale or roots & set(report["busy"]) else quiet + 1
    new: list[tuple[str, str]] = []
    old: list[tuple[str, str]] = []
    for path, (root, mistakes) in report["files"].items():
        for fresh, line, about_it in mistakes:
            key = f"{path} {about_it}"  # Without its number, which an edit above it changes
            if (path in edited or (root and root in roots)) and (
                key not in shown or (ending and fresh and path in edited)
            ):
                (new if fresh else old).append((key, f"{path}:{line}"))
    if not new and not old:
        return None
    remember(memory, "shown", [key for key, _ in new + old])
    said = (
        [
            "The language servers still report, before you hand back:"
            if ending
            else "The language servers report, from the edits so far:"
        ]
        if new
        else []
    )
    said += [line for _, line in new[:MOST]]
    if len(new) > MOST:
        said.append(f"And {len(new) - MOST} more.")
    if old:
        said += ["On lines that you have not changed, so perhaps there before, or broken by an edit elsewhere:"]
        said += [line for _, line in old[:MOST]]
    if len(old) > MOST:
        said.append(f"And {len(old) - MOST} more.")
    return "\n".join(said)


if __name__ == "__main__":
    with contextlib.suppress(Exception):
        told = json.load(sys.stdin)
        if words := look(told):
            event = told["hook_event_name"]
            print(
                json.dumps(
                    {"decision": "block", "reason": words}
                    if event == "SubagentStop"
                    else {"hookSpecificOutput": {"hookEventName": event, "additionalContext": words}}
                )
            )
