# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""Signs Codex and Claude in on every host that is up, one after the other (D229 H9, H10). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing.

Terry runs it, on the laptop, in a terminal of his own:

    uv run scripts\sign-in-hosts.py [--only codex|claude] [--check] [--code] [<project> ...]

- An agent MUST NOT run it without --check: a sign-in is a person's. With --check it only says who is signed in.
- It takes each Linux host with a ready lease, or those of the projects named, and asks it whether each program is
  signed in. It shows project.hostname for a named host and the project alone for a lease with no host field.
  One that is signed in is left alone.
- For one that is not, it starts the program's own sign-in on the host over ssh, shows what that prints, and opens the
  link it gives in this computer's browser. For Codex the browser's answer goes back to the host through that same ssh
  connection, on port 1455 of this computer, as Codex's own sign-in has it, so there is no code. With that port in use,
  or with --code, it shows a code to type into the page. Claude's page shows a code to paste back here, into the host's
  own question.
- It opens only an https link of the program's own sign-in site, and names any other without opening it.
- It keeps, writes and logs nothing: no link, code or sign-in. What the host asks is answered to the host.
- It makes no lease and starts no host. Ctrl+C ends the one under way, and the next run goes on from there.

Exit 0: every one asked about is signed in. 1: one is not, each named. 2: nothing could be asked.
"""

import argparse
import json
import os
import pathlib
import re
import socket
import subprocess
import sys
import urllib.parse
import webbrowser

WINDOWS = os.name == "nt"
AGENTSPACE = os.environ.get("SIGN_IN_AGENTSPACE") or str(
    pathlib.Path.home() / ".agentspace" / "bin" / ("agentspace.exe" if WINDOWS else "agentspace")
)
SSH = os.environ.get("SIGN_IN_SSH") or (r"C:\Windows\System32\OpenSSH\ssh.exe" if WINDOWS else "ssh")
OPTIONS = ["-o", "ConnectTimeout=60"]
NO_FORWARDS = ["-o", "ClearAllForwardings=yes"]
CODEX_PORT = 1455
# Each program: the question whether it is signed in, its sign-in, and the sites whose links are opened.
PROGRAMS = {
    "codex": ("codex login status", "codex login --device-auth", ("auth.openai.com", "chatgpt.com")),
    "claude": (
        "claude auth status",
        "claude auth login",
        ("claude.ai", "claude.com", "platform.claude.com", "console.anthropic.com"),
    ),
}
ESCAPES = re.compile(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b\[[0-9;?]*[ -/]*[@-~]")
LINK = re.compile(r"https://[^\s\"'<>\x00-\x1f]+")


def ready_hosts(projects: list[str]) -> list[tuple[tuple[str, str, str], str]] | None:
    answer = subprocess.run(
        [AGENTSPACE, "lease", "list"],
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        encoding="utf-8",
        timeout=120,
        check=False,
    )
    if answer.returncode != 0:
        return None
    hosts: dict[tuple[str, str, str], str] = {}
    for one in json.loads(answer.stdout)["leases"]:
        if one["state"] == "ready" and one["platform"].startswith("linux/"):
            if not projects or one["project"] in projects:
                key = (one["project"], one["platform"], one.get("host", ""))
                hosts.setdefault(key, one["ssh"]["host_alias"])
    return sorted(hosts.items())


def signed_in(alias: str, program: str) -> bool | None:
    """True, False, or None when the host could not be asked. Nothing that it answers is shown."""
    try:
        answer = subprocess.run(
            [SSH, *OPTIONS, *NO_FORWARDS, "-o", "BatchMode=yes", alias, f"bash -lc '{PROGRAMS[program][0]}'"],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=120,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return None
    return {0: True, 1: False}.get(answer.returncode)


def port_is_free(port: int) -> bool:
    try:
        with socket.create_connection(("127.0.0.1", port), timeout=0.5):
            return False
    except OSError:
        return True


def sign_in(alias: str, program: str, code: bool) -> None:
    _, command, sites = PROGRAMS[program]
    forwards = NO_FORWARDS
    if program == "codex" and not code:
        if port_is_free(CODEX_PORT):
            command = "codex login"
            forwards = ["-L", f"localhost:{CODEX_PORT}:127.0.0.1:{CODEX_PORT}"]
        else:
            print(f"Port {CODEX_PORT} of this computer is in use, so Codex asks for a code", flush=True)
    # A wide terminal, so that a long link comes on one line.
    remote = f"bash -lc 'stty cols 4000 2>/dev/null; {command}'"
    seen: set[str] = set()
    tail = ""
    host = subprocess.Popen([SSH, "-tt", *OPTIONS, *forwards, alias, remote], stdout=subprocess.PIPE)
    try:
        while True:
            piece = os.read(host.stdout.fileno(), 65536)  # pyright: ignore[reportOptionalMemberAccess]  # A pipe was asked for
            if not piece:
                break
            sys.stdout.buffer.write(piece)
            sys.stdout.buffer.flush()
            tail = (tail + piece.decode("utf-8", "replace"))[-20000:]
            text = ESCAPES.sub("", tail)
            for found in LINK.finditer(text):
                # One that ends where the text ends may still be coming.
                link = found[0].rstrip(".,)")
                if found.end() == len(text) or link in seen:
                    continue
                seen.add(link)
                site = urllib.parse.urlsplit(link).hostname
                if site in sites:
                    webbrowser.open(link)
                else:
                    print(f"\r\n(Not opened: a link to {site}, which is not {program}'s sign-in site)\r\n", flush=True)
    except KeyboardInterrupt:
        print("\nStopped this one")
    finally:
        host.terminate()
        host.wait()


def main() -> int:
    given = argparse.ArgumentParser(description="Signs Codex and Claude in on every Linux host that is up.")
    given.add_argument("projects", nargs="*")
    given.add_argument("--only", choices=sorted(PROGRAMS))
    given.add_argument("--check", action="store_true", help="only say who is signed in")
    given.add_argument("--code", action="store_true", help="sign Codex in by a code typed into its page")
    given = given.parse_args()
    hosts = ready_hosts(given.projects)
    if hosts is None:
        print("The leases could not be read")
        return 2
    missing = set(given.projects) - {project for (project, _, _), _ in hosts}
    for project in sorted(missing):
        print(f"{project}: no Linux host with a ready lease")
    if not hosts:
        print("No host is up to sign in on")
        return 2
    left = [f"{project}: its host is not up" for project in sorted(missing)]
    for (project, platform, hostname), alias in hosts:
        host = f"{project}.{hostname}" if hostname else project
        for program in [given.only] if given.only else sorted(PROGRAMS, reverse=True):
            name = f"{host} ({platform}), {program}"
            state = signed_in(alias, program)
            if state is False and not given.check:
                print(f"\n=== {name}: signing in ===", flush=True)
                sign_in(alias, program, given.code)
                state = signed_in(alias, program)
            print(
                f"{name}: {({True: 'signed in', False: 'NOT signed in', None: 'could not be asked'})[state]}",
                flush=True,
            )
            if state is not True:
                left.append(name)
    print("\nAll signed in" if not left else "\nLeft: " + "; ".join(left))
    return 1 if left else 0


if __name__ == "__main__":
    sys.exit(main())
