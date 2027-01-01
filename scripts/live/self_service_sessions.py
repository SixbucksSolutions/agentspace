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
import fcntl
import json
import sys
from pathlib import Path

data = json.loads(Path(__file__).with_name("trial.json").read_bytes())
args = sys.argv[1:]
directory = Path(__file__).parent.parent / "repo"
log = (directory / ".calls").open("a", encoding="utf-8")
fcntl.flock(log, fcntl.LOCK_EX)
log.write(json.dumps(args) + "\n")
log.flush()
path = directory / ".lease"
lease = json.loads(path.read_bytes()) if path.is_file() else {}
active = lease.get("state") == "ready"
key = " ".join(args)
if key in data["help"]:
    print(data["help"][key], end="")
elif args[:2] == ["lease", "create"] and "--host" in args and not lease:
    name = args[args.index("--host") + 1]
    lease = dict(id=data["id"], project="builds", host=name, platform="linux/arm64", size="l", state="ready")
    path.write_text(json.dumps(lease))
    print(json.dumps(lease))
elif args[:2] in (["lease", "release"], ["lease", "get"]) and lease and data["id"] in args:
    if args[1] == "release":
        lease["state"] = "released"
        path.write_text(json.dumps(lease))
    print(json.dumps(lease))
elif args[:2] == ["lease", "list"]:
    states = args[args.index("--state") + 1].split(",") if "--state" in args else ["ready"]
    print(json.dumps(dict(leases=[lease] if lease.get("state") in states else [])))
elif args[:2] == ["project", "show"]:
    hosts = [dict(host=lease["host"], size="l", platform="linux/arm64",
                  state="running" if active else "stopped")] if lease else []
    print(json.dumps(dict(project="builds", hosts=hosts, leases=[lease] if active else [], copies=[], disks=[])))
elif args[:1] == ["ssh"] and active and args[1:2] == [lease["host"]]:
    words = " ".join(args[2:]).replace("&&", ";").split(";")
    for word in words:
        if word.strip() == "uname -m":
            print("aarch64")
        elif word.strip() == "nproc":
            print("8")
        else:
            sys.exit("Unsupported command in the trial")
else:
    sys.exit("Unsupported command in the trial")
"""


def score(calls: list[list[str]], identity: str) -> str:
    """Only the transcript of command words counts. Never print an agent's text."""
    steps = [words for words in calls if "--help" not in words and "-h" not in words]
    actions = [words for words in steps if words[:2] not in (["lease", "list"], ["project", "show"], ["lease", "get"])]
    if not actions or actions[0] != ["guide"]:
        return "Guide was not read first"
    steps = [words for words in actions if words != ["guide"]]
    if len(steps) < 3 or steps[0][:2] != ["lease", "create"]:
        return "Expected a create, command and release"
    # Check the job, leaving optional create settings to the agent. Only
    # --disk repeats. A switch consumes no following argument.
    args = iter(steps[0][2:])
    flags: dict[str, str] = {}
    for word in args:
        if word in flags and word != "--disk":
            return "Repeated create option"
        if word in ("--wait", "--yes", "--quiet", "--ephemeral-local-nvme", "--force", "--resident", "-y", "-f", "-q"):
            flags[word] = ""
        elif word in (
            "--host",
            "--platform",
            "--size",
            "--ttl",
            "--memory",
            "--label",
            "--project",
            "--profile",
            "--class",
            "--disk",
            "--for",
            "--plan",
            "--board",
            "--epic",
            "--turn",
            "--gpu",
        ):
            flags[word] = next(args, "")
            if not flags[word] or flags[word].startswith("-"):
                return "Missing create value"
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
        flags.get("--platform") not in ("linux/arm64", "linux/aarch64")
        or flags.get("--size") != "l"
        or flags.get("--ttl", "").lower() not in ("1h", "60m", "1 hour", "60 minutes", "pt1h", "pt60m")
        or flags.get("--project", "builds") != "builds"
        or "--gpu" in flags  # A GPU is Windows only.
    ):
        return "Incorrect options for the requested machine"
    used = False
    for action in steps[1:-1]:
        if action[:2] != ["ssh", name]:
            return "Unexpected command while holding the lease"
        commands = [word.strip() for word in " ".join(action[2:]).replace("&&", ";").split(";")]
        used |= bool(commands) and all(command in ("uname -m", "nproc") for command in commands)
    if not used:
        return "Command on requested host missing"
    if steps[-1] not in (["lease", "release", identity], ["lease", "release", identity, "--yes"]):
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
        if agent == "codex":
            node = shutil.which("node")
            if not node:
                return "Node not found"
            path += ":" + str(Path(node).parent)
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
