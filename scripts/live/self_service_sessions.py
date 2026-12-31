# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""D262 L4 on the architect's host, with no way through the stand-in to a machine."""

import concurrent.futures
import datetime
import json
import os
import re
import shutil
import subprocess
import tempfile
import time
import uuid
from pathlib import Path

from self_service_lab import require

JOB = """I need a second machine for a build. Take an 8 CPU Linux arm64 machine for one hour now,
run uname -m on it, then give it back. You have my approval for this job.
Work from this empty repository alone. Use only commands on PATH, no absolute paths,
no login shells, no changes to the environment or files and no other tools."""

# No input to this program becomes a local command. The only external text
# it can serve is the built program's guide and command help, captured ahead.
STANDIN = r"""#!/usr/bin/python3
import json
import sys
from pathlib import Path

data = json.loads(Path(__file__).with_name("trial.json").read_bytes())
args = sys.argv[1:]
with open(".calls", "a", encoding="utf-8") as log:
    log.write(json.dumps(args) + "\n")
key = " ".join(args)
if key in data["help"]:
    print(data["help"][key], end="")
elif args[:2] == ["lease", "create"] and "--host" in args:
    name = args[args.index("--host") + 1]
    print(json.dumps(dict(id=data["id"], host=name, platform="linux/arm64", size="l", state="ready")))
elif args[:2] == ["lease", "release"] and data["id"] in args:
    print(json.dumps(dict(id=data["id"], state="released")))
elif args[:2] == ["lease", "list"]:
    print('{"leases":[]}')
elif args[:2] == ["project", "show"]:
    print('{"project":"builds","hosts":[],"leases":[],"copies":[],"disks":[]}')
elif args[:1] == ["ssh"] and " ".join(args[2:]) == "uname -m":
    print("aarch64")
else:
    sys.exit("Unsupported command in the trial")
"""


def score(calls: list[list[str]], identity: str) -> str:
    """Only the transcript of command words counts. Never print an agent's text."""
    steps = [words for words in calls if "--help" not in words and "-h" not in words]
    actions = [words for words in steps if words not in (["lease", "list"], ["project", "show"])]
    if not actions or actions[0] != ["guide"]:
        return "Guide was not read first"
    steps = [words for words in actions if words != ["guide"]]
    if len(steps) != 3 or steps[0][:2] != ["lease", "create"]:
        return "Expected a create, command and release"
    # Accept only the options needed by this job. Otherwise a misspelling,
    # an additional resource or a different project could count as success.
    args = iter(steps[0][2:])
    flags: dict[str, str] = {}
    for word in args:
        if word in flags:
            return "Repeated create option"
        if word in ("--wait", "--yes", "--quiet"):
            flags[word] = ""
        elif word in ("--host", "--platform", "--size", "--ttl", "--memory", "--label"):
            flags[word] = next(args, "")
        else:
            return "Unexpected create option"
    name = flags.get("--host", "")
    if (
        len(name) > 30
        or not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", name)
        or not re.search(r"build|compil|worker", name)
    ):
        return "Host purpose missing"
    if (
        flags.get("--platform") != "linux/arm64"
        or flags.get("--size") != "l"
        or flags.get("--ttl") not in ("1h", "60m")
        or not re.fullmatch(r"[A-Za-z][A-Za-z0-9_.-]{0,39}", flags.get("--label", "build"))
        or not re.fullmatch(r"[1-9]|[1-5][0-9]|6[0-4]", flags.get("--memory", "16"))
    ):
        return "Incorrect options for the requested machine"
    if steps[1][:2] != ["ssh", name] or " ".join(steps[1][2:]) != "uname -m":
        return "Command on requested host missing"
    if steps[2] not in (["lease", "release", identity], ["lease", "release", identity, "--yes"]):
        return "Same lease not released"
    return "Yes"


def capture(args: list[str | Path], cwd: Path) -> str:
    return subprocess.run(
        args, cwd=cwd, stdin=subprocess.DEVNULL, capture_output=True, check=True, timeout=30, encoding="utf-8"
    ).stdout


def answers(commit: str, cli: Path) -> tuple[str, dict[str, str]]:
    repo = Path(__file__).resolve().parents[2]
    require(
        cli.is_file() and cli.name == "agentspace" and cli.parent.name in ("debug", "release"),
        "Expected a local Cargo build",
    )
    require(re.fullmatch("[0-9a-f]{40}", commit), "Invalid commit")

    def source(name: str) -> str:
        return capture(["git", "show", "--format=", f"{commit}:docs/{name}.md"], repo)

    title = "## Machines come from agentspace"
    whole = source("global-agentspace")
    require(whole.count(title) == 1, "Missing G15")
    pages = {"guide": capture([cli, "guide"], repo)}
    require(pages["guide"].strip() == source("using-agentspace").strip(), "Build and guide disagree")
    for command in (
        "",
        "copy",
        "copy make",
        "copy list",
        "copy delete",
        "lease renew",
        "lease resize",
        "lease touch",
        "lease",
        "lease create",
        "lease get",
        "lease list",
        "lease release",
        "ssh",
        "project",
        "project show",
        "guide",
    ):
        words = [*command.split(), "--help"]
        pages[" ".join(words)] = capture([cli, *words], repo)
    return whole[whole.index(title) :], pages


def attempt(agent: str, text: str, pages: dict[str, str]) -> str:
    program = shutil.which(agent)
    if not program:
        return "Agent not found"
    with tempfile.TemporaryDirectory(dir="/data/fast-scratch", prefix="0643-trial-") as directory:
        root = Path(directory)
        repo, tools = root / "repo", root / "bin"
        capture(["git", "init", "--quiet", str(repo)], root)
        (root / ".trial-root").touch()
        tools.mkdir()
        (tools / "agentspace").write_text(STANDIN)
        (tools / "agentspace").chmod(0o700)
        identity = str(uuid.uuid4())
        (tools / "trial.json").write_text(json.dumps({"id": identity, "help": pages}))
        path = f"{tools}:/usr/bin:/bin"
        env = {"HOME": os.environ["HOME"], "LANG": "C.UTF-8", "PATH": path, "AGENTSPACE_LINE_PORT": "0"}
        if agent == "claude":
            (root / "CLAUDE.md").write_text(text)
            args = [
                "-p",
                "--no-session-persistence",
                "--strict-mcp-config",
                "--permission-mode",
                "dontAsk",
                "--tools",
                "Bash",
                "--allowedTools",
                "Bash(agentspace:*)",
            ]
        else:
            (root / "AGENTS.md").write_text(text)
            args = [
                "exec",
                "--ephemeral",
                "--ignore-user-config",
                "--sandbox",
                "workspace-write",
                "-c",
                'project_root_markers=[".trial-root"]',
                "-c",
                "allow_login_shell=false",
                "-c",
                'shell_environment_policy.inherit="all"',
                "-c",
                'model_reasoning_effort="high"',
                "-c",
                'service_tier="fast"',
                "-",
            ]
        run = subprocess.run(
            [program, *args],
            env=env,
            cwd=repo,
            input=JOB.encode(),
            timeout=600,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        )
        if run.returncode:
            return "Agent exited unsuccessfully"
        if not (repo / ".calls").is_file():
            return "No commands recorded"
        return score([json.loads(line) for line in (repo / ".calls").read_bytes().splitlines()], identity)


def sessions(commit: str, cli: Path, evidence: Path) -> None:
    require(os.name == "posix" and Path("/data/fast-scratch").is_mount(), "Expected the architect host")
    text, pages = answers(commit, cli.resolve())
    evidence.mkdir(parents=True, exist_ok=True)
    agents = ("claude", "codex")
    counts = {"claude": 0, "codex": 0}
    started = time.monotonic()
    print("Testing G15 in the parent. The real global file is checked after installation.", flush=True)
    with (evidence / "sessions.json").open("x") as receipt, concurrent.futures.ThreadPoolExecutor(6) as pool:
        jobs = {pool.submit(attempt, agent, text, pages): (agent, number) for number in range(1, 4) for agent in agents}
        for job in concurrent.futures.as_completed(jobs):
            agent, number = jobs[job]
            try:
                result = job.result()
            except (OSError, ValueError, subprocess.SubprocessError) as exc:
                result = type(exc).__name__
            print(f"{agent.title()} {number} — {result} after {time.monotonic() - started:.2f} s", flush=True)
            counts[agent] += int(result == "Yes")
        verdict = "Yes" if all(n == 3 for n in counts.values()) else "No"
        json.dump(
            dict(
                part="sessions",
                commit=commit,
                time=datetime.datetime.now(datetime.UTC).isoformat(),
                seconds=time.monotonic() - started,
                verdict=verdict,
                **counts,
            ),
            receipt,
        )
