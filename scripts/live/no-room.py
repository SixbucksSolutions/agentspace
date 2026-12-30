# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""Shows on a real host what a lease says while AWS has no room for it, and that it is ready by a later try (#0679, D253 P6).
Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing. On the laptop, by agentspace's keeper, for a host that new-host-times.py made:
    uv run scripts\live\no-room.py show <host> [--minutes 10]
    uv run scripts\live\no-room.py prepare <host> [--minutes 10]

- "No room" cannot be ordered from AWS. So `ec2 start-instances` alone is answered here for some minutes, with AWS's own words
  and exit code of a shortage (#0565), and every other AWS call goes to the real AWS CLI as it came. After those minutes the start
  goes to AWS too. AWS makes no charge for a start that it never saw.
- `show` stops the host, asks for a lease at the host's own size and GPU, reads it with `lease get` every 10 seconds, prints each new line and
  each new try, and ends when the lease is `ready`. It leaves the lease and the host for the retire that every such host gets.
- `prepare` writes the same two files and prints the variable that a program of the case's own MUST be started with, for a check
  in which something else asks for the lease. The minutes begin then.
- The files are in the host's own home, and only a program that is given their path knows them.

Exit 0: the lease was ready, after a line for no room. 1: it was not so, with the reason. 2: refused before anything was done.
"""

import argparse
import importlib.util
import itertools
import json
import os
import pathlib
import re
import subprocess
import sys
import time
from types import ModuleType
from typing import Any

HERE = pathlib.Path(__file__).resolve().parent
WINDOWS = os.name == "nt"
# What the AWS CLI wrote on 2026-12-26 (#0565), and its exit code for an error that the service answered.
SHORTAGE = (
    "\nAn error occurred (InsufficientInstanceCapacity) when calling the StartInstances operation "
    "(reached max retries: 2): Insufficient capacity.\n"
)
SHORTAGE_EXIT = 254
UNTIL, EVERY, MOST = "no-room-until", 10, 45 * 60


def times() -> ModuleType:
    """new-host-times.py, whose hosts, homes and locks these are."""
    sys.dont_write_bytecode = True
    spec = importlib.util.spec_from_file_location("new_host_times", HERE / "new-host-times.py")
    module = importlib.util.module_from_spec(spec)  # pyright: ignore[reportArgumentType]  # The file is beside this one
    spec.loader.exec_module(module)  # pyright: ignore[reportOptionalMemberAccess]  # So it has a loader
    return module


def aws(until: str, real: str, args: list[str]) -> int:
    """The AWS CLI as the operator starts it. A file that cannot be read MUST NOT let the start through."""
    started = any(pair == ("ec2", "start-instances") for pair in itertools.pairwise(args))
    if started and time.time() < float(pathlib.Path(until).read_text(encoding="ascii")):
        sys.stderr.write(SHORTAGE)
        return SHORTAGE_EXIT
    return subprocess.run([real, *args], check=False).returncode


def write_program(path: pathlib.Path, windows: str, other: str) -> pathlib.Path:
    path = path.with_suffix(".cmd") if WINDOWS else path
    path.write_text(windows if WINDOWS else other, encoding="utf-8", newline="")
    path.chmod(0o700)
    return path


def words(host: Any, real: str) -> list[str]:
    """The stand-in's command. Each path here goes into a .cmd file, which cmd.exe reads by the console's own code page."""
    found = [sys.executable, "-I", str(HERE / "no-room.py"), "aws", str(host.home / UNTIL), real]
    if any(c in word or not word.isascii() for word in (*found, str(host.bin)) for c in "\"%'\n"):
        raise ValueError("A path here holds a quote, a percent sign or a letter outside ASCII")
    return found


def prepare(host: Any, real: str, minutes: float) -> pathlib.Path:
    """The stand-in for the AWS CLI, and the program for AGENTSPACE_PROVISION_CMD that gives it to the host's own operator."""
    (host.home / UNTIL).write_text(str(time.time() + minutes * 60), encoding="ascii")
    line = " ".join(f'"{word}"' for word in words(host, real))
    program = write_program(
        host.home / "no-room-aws", f"@{line} %*\r\n@exit /b %errorlevel%\r\n", f'#!/bin/sh\nexec {line} "$@"\n'
    )
    operator = host.bin / ("agentspace-operator.exe" if WINDOWS else "agentspace-operator")
    return write_program(
        host.home / "no-room-operator",
        f'@set "AGENTSPACE_AWS_CMD={program}"\r\n@"{operator}" %*\r\n@exit /b %errorlevel%\r\n',
        f'#!/bin/sh\nAGENTSPACE_AWS_CMD="{program}" exec "{operator}" "$@"\n',
    )


def show(new: ModuleType, host: Any, provision: pathlib.Path) -> int:
    """Asks for the lease and reads it until it is ready, and says what was seen, each line once with its seconds."""
    host.env["AGENTSPACE_PROVISION_CMD"] = str(provision)
    skip, tries = host.log_length(), 0
    began, said = time.monotonic(), None
    asked = ["--project", host.name, "--platform", host.platform, "--size", host.host["size"], "--ttl", "1h"]
    asked += [*host.whose(host.bin), *(["--gpu", "l4"] if host.host["system"] == "gpu" else [])]
    lease: Any = host.lease_cli("lease", "create", *asked)
    seen: list[str] = []

    def tell(text: str) -> None:
        print(f"{time.monotonic() - began:6.0f} s  {text}", flush=True)

    tell(f"The lease is {lease['state']}")
    while lease["state"] == "pending" and time.monotonic() - began < MOST:
        time.sleep(EVERY * new.PAUSE)
        code, out, err = new.run(
            [host.bin / f"agentspace{new.END}", "lease", "get", lease["id"]], env=host.env, cwd=host.home, seconds=300
        )
        line = new.mask(err.strip())
        if code != 0:
            raise new.Trouble(f"lease get: {new.ended(code)}: {line}")
        lease = json.loads(out)
        begun = [s for s in host.steps(skip) if (s["step"], s["outcome"]) == ("run", "begun")]
        for step in begun[tries:]:
            tell(f"Try {tries + 1} began at {step['at']}")
            tries += 1
        if line != said and lease["state"] == "pending":
            tell(line or "No line")
            seen.append(line)
        said = line
    tell(f"The lease is {lease['state']}, after {tries} tries")
    told = any(re.search(r"AWS has no \S+ host free in", line) for line in seen)
    if lease["state"] == "ready" and told:
        return 0
    print("Not shown: " + ("the lease was not ready" if told else "no line said that AWS has no host free"))
    return 1


def main() -> int:
    if sys.argv[1:2] == ["aws"]:  # Before argparse, which would read the AWS CLI's own options.
        return aws(sys.argv[2], sys.argv[3], sys.argv[4:])
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=("show", "prepare"))
    ap.add_argument("host", metavar="HOST")
    ap.add_argument("--minutes", type=float, default=10, help="how long AWS seems to have no room (default 10)")
    new = times()
    ap.add_argument("--work", default=str(new.real_home() / "as-new-hosts"), help="new-host-times.py's folder")
    a = ap.parse_args()
    if not 0 < a.minutes <= 30:
        ap.error("--minutes is more than 0 and at most 30")
    try:
        work = new.Work(a.work)
        found = work.all.one(a.host)
        if found["bare"] or found.get("disks"):
            raise new.Refused("A bare host has no lease, and one with a data disk is not shown here")
        with work.all.taken(a.host, "it is shown with no room"):
            host = new.Host(work.all, work.builds, a.host)
            try:
                words(host, new.AWS)
            except ValueError as e:
                raise new.Refused(str(e)) from None
            if a.what == "show":
                host.stopped()
            provision = prepare(host, new.AWS, a.minutes)
            if a.what == "prepare":
                # Without the profile's own path, which holds the user's name.
                shown = str(provision).replace(str(new.real_home()), "%USERPROFILE%" if WINDOWS else "~")
                print(f"AGENTSPACE_PROVISION_CMD={shown}")
                return 0
            return show(new, host, provision)
    except new.Refused as e:
        print(f"Refused: {e}.", file=sys.stderr)
        return 2
    except new.Trouble as e:
        print(f"Failed: {e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
