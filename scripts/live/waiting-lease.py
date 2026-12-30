# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""Shows on a real host that a lease which nobody polls becomes ready by itself after a shortage (#0680, D253 P6).
Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing. On the laptop, by agentspace's keeper, for a host that new-host-times.py made.
The shortage is no-room.py's (#0679), whose `prepare` prints the program to give here, and whose minutes begin with it.
They MUST be 25, not its default of 10: a lease is said to wait only once it has waited for 15.
    uv run scripts\live\waiting-lease.py <host> --provision <path> [--size m] [--no-board]

1. The host is released and stopped, or no start would be asked of AWS. A lease is asked for once, with no --wait.
2. The host's own keeper program, of the host's own commit, is started over the host's own home. From then on nothing here runs
   `lease get`: the lease's record is read from its file every 10 seconds.
3. The lease MUST become `ready`, and the keeper program's attention.log MUST hold one `waiting begun` line that says that AWS has
   no host free, and one `waiting over` line.
4. With --no-board it goes on until `no-board begun`, 15 to 20 minutes more, and then releases the lease, which MUST give
   `no-board over`.

- The keeper program is started with AGENTSPACE_GUARD_CMD naming a stand-in, so it starts no guard, and with an ssh program that
  is not there, so it holds no board connection on the laptop. That is what --no-board shows.
- It ends the keeper program that it started, by the process it holds, and no other. The host is left for its retire.

Exit 0: all of it was seen. 1: it was not, with the reason. 2: refused before anything was done.
"""

import argparse
import importlib.util
import json
import pathlib
import re
import subprocess
import sys
import time
from types import ModuleType
from typing import Any

HERE = pathlib.Path(__file__).resolve().parent
EVERY = 10
READY_WITHIN, NO_BOARD_WITHIN, OVER_WITHIN = 45 * 60, 25 * 60, 5 * 60


def times() -> ModuleType:
    """new-host-times.py, whose hosts, homes and locks these are."""
    sys.dont_write_bytecode = True
    spec = importlib.util.spec_from_file_location("new_host_times", HERE / "new-host-times.py")
    module = importlib.util.module_from_spec(spec)  # pyright: ignore[reportArgumentType]  # The file is beside this one
    spec.loader.exec_module(module)  # pyright: ignore[reportOptionalMemberAccess]  # So it has a loader
    return module


class Run:
    def __init__(self, new: ModuleType, host: Any, provision: pathlib.Path) -> None:
        self.new, self.host, self.began = new, host, time.monotonic()
        self.folder: pathlib.Path = host.home / ".agentspace"
        guard = host.home / f"no-guard{'.cmd' if new.WINDOWS else ''}"
        guard.write_text("@exit /b 0\r\n" if new.WINDOWS else "#!/bin/sh\nexit 0\n", encoding="ascii", newline="")
        guard.chmod(0o700)
        host.env |= {"AGENTSPACE_PROVISION_CMD": str(provision), "AGENTSPACE_GUARD_CMD": str(guard)}
        self.said = 0

    def tell(self, text: str) -> None:
        print(f"{time.monotonic() - self.began:6.0f} s  {self.new.mask(text)}", flush=True)

    def state(self, lease: str) -> str:
        """The lease's state by its record. A file that is being replaced is read again at the next look."""
        try:
            leases = json.loads(self.new.fleet.text_of(self.folder / "leases.json"))["leases"]
        except OSError, ValueError:
            return "not read"
        return next((r["state"] for r in leases if r["id"] == lease), "gone")

    def lines(self) -> list[str]:
        try:
            return self.new.fleet.text_of(self.folder / "attention.log").split("\n")[:-1]
        except FileNotFoundError:
            return []

    def until(self, keeper: subprocess.Popen[bytes], seconds: float, seen: Any) -> bool:
        """Looks until `seen` holds, telling each new line of attention.log, and never longer than `seconds`."""
        end = time.monotonic() + seconds
        while True:
            holds = seen()
            lines = self.lines()
            for line in lines[self.said :]:
                self.tell(line)
            self.said = len(lines)
            if holds:
                return True
            if keeper.poll() is not None:
                raise self.new.Trouble(f"The keeper program ended by itself: {self.new.ended(keeper.returncode)}")
            if time.monotonic() > end:
                return False
            time.sleep(EVERY * self.new.PAUSE)

    def has(self, start: str) -> bool:
        return any(line.split(" ", 1)[-1].startswith(start) for line in self.lines())

    def shown(self, size: str, no_board: bool) -> list[str]:
        """What was not seen, each in words."""
        host, new = self.host, self.new
        lease = host.lease_cli(
            "lease",
            "create",
            "--project",
            host.name,
            "--platform",
            host.platform,
            "--size",
            size,
            "--ttl",
            "2h",
            *host.whose(host.bin, named_only=True),
        )
        self.tell(f"The lease is {lease['state']}, and nothing here asks for it again")
        if lease["state"] != "pending":
            return ["the lease was not pending"]
        words = [host.bin / f"agentspace-keeper{new.END}", "-Watch", "-SshExe", host.home / "no-ssh.exe"]
        keeper = subprocess.Popen(
            [str(w) for w in words],
            env=host.env,
            cwd=host.home,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        try:
            if not self.until(keeper, READY_WITHIN, lambda: self.state(lease["id"]) == "ready"):
                return [f"the lease was {self.state(lease['id'])} after 45 minutes"]
            self.tell("The lease is ready")
            self.until(keeper, OVER_WITHIN, lambda: self.has("waiting over "))
            missing = self.of_the_wait()
            if no_board:
                if not self.until(keeper, NO_BOARD_WITHIN, lambda: self.has("no-board begun ")):
                    return [*missing, "no-board was not said"]
                host.release()
                self.tell("The lease is released")
                if not self.until(keeper, OVER_WITHIN, lambda: self.has("no-board over ")):
                    missing.append("no-board was not over")
            return missing
        finally:
            keeper.terminate()
            keeper.wait(60)

    def of_the_wait(self) -> list[str]:
        waits = [line.split(" ", 1)[-1] for line in self.lines() if " waiting " in line]
        begun = [w for w in waits if w.startswith("waiting begun ")]
        missing: list[str] = []
        if len(begun) != 1 or not re.search(r"AWS has no \S+ host free in", begun[0]):
            missing.append(f"there are {len(begun)} waiting begun lines, or it does not say that AWS has no host free")
        if [w.startswith("waiting over ") for w in waits] != [False, True]:
            missing.append("one begun line and then one over line were asked for")
        return missing


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("host", metavar="HOST")
    ap.add_argument("--provision", required=True, type=pathlib.Path, help="the path that no-room.py's prepare printed")
    ap.add_argument("--size", default="m")
    ap.add_argument("--no-board", action="store_true", help="go on until no-board has begun and is over")
    new = times()
    ap.add_argument("--work", default=str(new.real_home() / "as-new-hosts"), help="new-host-times.py's folder")
    a = ap.parse_args()
    try:
        work = new.Work(a.work)
        if work.all.one(a.host)["bare"]:
            raise new.Refused("A bare host has no lease")
        if not a.provision.is_file():
            raise new.Refused("The file that --provision names is not there")
        with work.all.taken(a.host, "a lease waits on it with nobody asking"):
            host = new.Host(work.all, work.builds, a.host)
            host.stopped()
            missing = Run(new, host, a.provision).shown(a.size, a.no_board)
    except new.Refused as e:
        print(f"Refused: {e}.", file=sys.stderr)
        return 2
    except new.Trouble as e:
        print(f"Failed: {e}", file=sys.stderr)
        return 1
    for what in missing:
        print(f"Not shown: {what}")
    if not missing:
        print("Shown: every part")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
