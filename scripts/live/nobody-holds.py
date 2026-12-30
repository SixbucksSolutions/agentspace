# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""Shows on a real throwaway host whether one that nobody holds keeps running, or is started again (#0681, D252 A9 and A10).
Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing. It runs on the laptop, from the checkout that new-host-times.py's relay runs
from, and works on hosts which that program made and nothing else, with the programs of the commit each was made with:

    uv run scripts\live\nobody-holds.py last-second <host> [--times 10]
    uv run scripts\live\nobody-holds.py board <host> --by hand|proof|hour [--extra-lease] [--watch 8]

- `last-second`: a lease is asked on the stopped host, and released at the moment that it is ready, while its provisioning run
  still goes on. Then it waits and says what AWS says the host is. A host left running is stopped at the end of its round.
- `board`: a keeper of the host's own commit, in the host's own home, holds a board connection to it. The host is stopped, with
  its lease still ready: by `down` (hand), by its own idle check with its proof made an hour old (proof), or by an hour of
  waiting (hour). It says whether the host starts again within --watch minutes. Then a session connects, and it says how long
  after that the board answers there.
- The laptop's installed keeper, guard and leases are not touched. The keeper that it starts is ended by its handle, after its
  lease is released, which ends the board connection.
- Its keeper MUST NOT start a real guard, which can stop hosts (AGENTS.md, "Terry's real files in a review"): AGENTSPACE_GUARD_CMD
  names a stand-in in the host's home that ends at once and does nothing.
- Its keeper's ssh is a small .cmd in the host's home, since a holder is given the logon environment, whose home is the real one.

Exit 0: no host was left running or started again. 1: one was, or a step failed. 2: refused before anything was done, or a round
that tested nothing, which is no pass.
"""

import argparse
import json
import pathlib
import subprocess
import sys
import time
from typing import Any

HERE = pathlib.Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(HERE))


def beside(name: str) -> Any:
    import importlib.util

    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)  # pyright: ignore[reportArgumentType]  # The file is beside this one
    spec.loader.exec_module(module)  # pyright: ignore[reportOptionalMemberAccess]  # So it has a loader
    return module


hosts = beside("new-host-times")
say, clock, mask, run = hosts.say, hosts.clock, hosts.mask, hosts.run
Trouble, Refused = hosts.Trouble, hosts.Refused
BOARD = "curl -s -o /dev/null -m 4 -w '%{http_code}' http://127.0.0.1:8811/"
IN_RUN = "a provisioning run or deploy for"


class Subject:
    """One host, what AWS says of it, and what its logs gained."""

    def __init__(self, work: str, name: str) -> None:
        self.all = hosts.Hosts(work)
        self.host = hosts.Host(self.all, hosts.Builds(self.all.work), name)
        self.folder: pathlib.Path = self.host.home / ".agentspace"
        self.where = ("-Host", self.host.target.operator, "-Platform", self.host.platform)
        self.began = time.monotonic()

    def say(self, text: str) -> None:
        say(f"{clock()} {self.host.name} +{time.monotonic() - self.began:.1f}s: {mask(text)}")

    def lines(self, name: str) -> list[str]:
        try:
            return hosts.fleet.text_of(self.folder / name).splitlines()
        except OSError:
            return []

    def aws(self) -> tuple[str, str]:
        """The host's state and its launch time, asked of AWS itself: the operator's `status` connects to a host that runs, and
        a connection is proof of life. A call with no answer is made again for 5 minutes: an hour of waiting MUST NOT be lost to a
        minute in which the laptop's network was gone, as four of them were on 2026-12-30."""
        end = time.monotonic() + 300
        while True:
            try:
                return self.aws_once()
            except Trouble as e:
                if time.monotonic() > end:
                    raise
                self.say(f"Asked again, since {e}")
                time.sleep(5)

    def aws_once(self) -> tuple[str, str]:
        record = next(r for r in self.host.records() if self.host.target.matches(r, record=True))
        code, out, err = run(
            [
                hosts.AWS,
                "ec2",
                "describe-instances",
                "--instance-ids",
                record["instance_id"],
                "--region",
                record.get("region", "us-east-2"),
                "--query",
                "Reservations[0].Instances[0].[State.Name,LaunchTime]",
                "--output",
                "json",
            ],
            env=self.host.env,
            cwd=self.host.home,
            seconds=60,
        )
        if code != 0:
            raise Trouble(f"describe-instances: {hosts.last_line(err, out)}")
        state, launched = json.loads(out)
        return state, launched

    def until(self, wanted: str, seconds: float) -> bool:
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if self.aws()[0] == wanted:
                return True
            time.sleep(3)
        return False

    def ask(self, *more: str) -> str:
        """A lease of the host's own size, and its ID."""
        args = ["--project", self.host.name, "--platform", self.host.platform, "--size", self.host.host["size"]]
        for disk in self.host.host.get("disks", []):
            args += ["--disk", disk]
        said = self.host.whose(self.host.bin)
        return self.host.lease_cli("lease", "create", *args, "--ttl", "3h", *said, *more, seconds=1800)["id"]

    def ready(self, lease: str) -> bool:
        """From the file itself, since the CLI's own start costs more than the moment that is looked for."""
        try:
            found = json.loads(hosts.fleet.text_of(self.folder / "leases.json"))["leases"]
        except OSError, ValueError:
            return False
        return any(x["id"] == lease and x["state"] == "ready" for x in found)

    def script(self, text: str) -> str:
        code, said = self.host.script(text.encode(), 120)
        if code != 0:
            raise Trouble(f"A script on the host: {hosts.ended(code)}: {mask(said)[-300:]}")
        return said.strip()


def last_second(it: Subject, times: int) -> int:
    left = nothing = 0
    for round_ in range(1, times + 1):
        it.say(f"Round {round_}: it is released and waited for until AWS says stopped")
        it.host.release()
        if not it.until("stopped", 900):
            it.host.operator("down", *it.where)
            if not it.until("stopped", 900):
                raise Trouble("It does not stop, so no round can begin")
        skip, before = it.host.log_length(), len(it.lines("release.log"))
        it.began = time.monotonic()
        lease = it.ask()
        while not it.ready(lease):
            if time.monotonic() - it.began > 1200:
                raise Trouble("The lease was not ready within 20 minutes")
            time.sleep(0.02)
        it.say("The lease is ready, and is released now")
        it.host.lease_cli("lease", "release", lease)
        it.say("The release has answered")
        while not any(s["step"] == "run" and s["outcome"] in ("done", "failed") for s in it.host.steps(skip)):
            if time.monotonic() - it.began > 1500:
                raise Trouble("The run did not end within 25 minutes")
            time.sleep(0.5)
        ran_on = not it.until("stopped", 150 if it.host.platform.startswith("linux/") else 420)
        gained = it.lines("release.log")[before:]
        for line in gained:
            it.say(f"release.log: {line}")
        for step in it.host.steps(skip)[-3:]:
            it.say(f"provision.log: {step['at']} {step['step']} {step['outcome']} {step['more']}")
        inside = any(IN_RUN in line for line in gained)
        nothing += not inside
        left += ran_on
        it.say(
            f"Round {round_}: the release {'met' if inside else 'DID NOT MEET'} the run under way. "
            + ("THE HOST WAS LEFT RUNNING" if ran_on else "The host is stopped")
        )
        if ran_on:
            it.host.operator("down", *it.where, "-Unleased")
    it.say(f"{times} rounds: {left} left the host running, {nothing} did not meet the run and so tested nothing")
    return 1 if left else 2 if nothing else 0


def board(it: Subject, by: str, extra: bool, watch: float) -> int:
    wrapper = it.host.home / "holder-ssh.cmd"
    wrapper.write_text(
        f'@echo off\r\nset "USERPROFILE={it.host.home}"\r\nset "AGENTSPACE_SSH_DIR={it.host.ssh}"\r\n"{hosts.fleet.SSH}" %*\r\n',
        newline="",
    )
    guard = it.host.home / "no-guard.cmd"
    guard.write_text("@exit /b 0\r\n", newline="")
    it.say("The keeper's guard is a stand-in that does nothing")
    lease = it.ask("--wait")
    while not it.ready(lease):
        if time.monotonic() - it.began > 2700:
            raise Trouble("The lease was not ready within 45 minutes")
        time.sleep(1)
    said = it.host.home / "nobody-holds-keeper.txt"
    log, starts = len(it.lines("board-holder.log")), len(it.lines("start.log"))
    with open(said, "ab") as out:
        keeper = subprocess.Popen(
            [str(it.host.bin / "agentspace-keeper.exe"), "-Watch", "-SshExe", str(wrapper)],
            env=it.host.env | {"AGENTSPACE_GUARD_CMD": str(guard)},
            cwd=it.host.home,
            stdin=subprocess.DEVNULL,
            stdout=out,
            stderr=out,
        )
        try:
            return stopped_and_watched(it, by, extra, watch, log)
        finally:
            try:
                it.host.release()  # It ends the board connection too, whose ssh is the lease's.
                time.sleep(45)  # One more pass of the keeper, which stops a holder that is left.
            finally:
                keeper.kill()  # By the handle of the program that was started above.
                keeper.wait()
            for line in it.lines("board-holder.log")[log:]:
                if " kept " not in line:
                    it.say(f"board-holder.log: {line}")
            for line in it.lines("start.log")[starts:]:
                it.say(f"start.log: {line}")
            it.say(f"It is {it.aws()[0]} at the end")


def stopped_and_watched(it: Subject, by: str, extra: bool, watch: float, log: int) -> int:
    end = time.monotonic() + 180
    while not any(" started " in line for line in it.lines("board-holder.log")[log:]):
        if time.monotonic() > end:
            raise Trouble("The keeper started no board connection within 3 minutes")
        time.sleep(1)
    time.sleep(75)  # Past the 60 seconds after which a holder counts as one that lives.
    it.say(f"The board connection is there. The host's own port answers {it.script(BOARD + '; true')}")
    if by == "hand":
        it.host.operator("down", *it.where)
        it.say("`down -Host` has answered")
    elif by == "proof":
        if extra:
            it.say("One more lease is asked")
            it.ask("--wait")
        # The idle check takes the newest of the proof file and this boot's first check, whose time is in last-active.
        it.script(
            "sudo mkdir -p /run/agentspace && date -d '61 minutes ago' +%s | sudo tee /run/agentspace/last-active > /dev/null && "
            "sudo touch -d '61 minutes ago' /var/lib/agentspace/alive && "
            "sudo systemctl start --no-block agentspace-idle.service"
        )
        it.say("The host's proof and its boot are 61 minutes old, and its own idle check was started")
    else:
        it.say("Nobody touches it from now on")
        if extra:
            time.sleep(300)
            it.ask("--wait")
            it.say("One more lease was made, 5 minutes later")
    if not it.until("stopped", 80 * 60 if by == "hour" else 600):
        raise Trouble("It did not stop")
    stopped, launched = time.monotonic(), it.aws()[1]
    ready = sum(x["state"] == "ready" for x in it.host.leases())
    it.say(f"AWS says that it is stopped. Leases that are ready on it: {ready}")
    again = False
    while time.monotonic() - stopped < watch * 60 and not again:
        time.sleep(5)
        state, now = it.aws()
        again = state in ("pending", "running") or now != launched
        if again:
            it.say(
                f"IT WAS STARTED AGAIN {time.monotonic() - stopped:.0f} seconds after it was stopped, and is {state}"
            )
    if again:
        return 1
    it.say(f"It stayed stopped for {watch:g} minutes")
    if not any(x["state"] == "ready" for x in it.host.leases()):
        it.say("No lease is ready any more, so the board's return is not tried")
        return 0 if ready else 2
    came = it.host.script(b"true", 300)
    up = time.monotonic()
    it.say(f"A session connected, {hosts.ended(came[0])}")
    while time.monotonic() - up < 300:
        if it.host.script(f'[ "$({BOARD})" = 200 ]'.encode(), 60)[0] == 0:
            late = time.monotonic() - up
            it.say(f"The board answers there {late:.0f} seconds after the first session's answer")
            return 1 if late > 60 else 0 if ready else 2
        time.sleep(3)
    it.say("THE BOARD DID NOT COME BACK within 5 minutes")
    return 1


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--work", default=str(hosts.real_home() / "as-new-hosts"), help="new-host-times.py's folder")
    commands = ap.add_subparsers(dest="command", required=True)
    c = commands.add_parser("last-second")
    c.add_argument("host")
    c.add_argument("--times", type=int, default=10)
    c = commands.add_parser("board")
    c.add_argument("host")
    c.add_argument("--by", choices=("hand", "proof", "hour"), required=True)
    c.add_argument("--extra-lease", action="store_true", help="one more lease of the project, made before it stops")
    c.add_argument("--watch", type=float, default=8, help="minutes that a stopped host is watched for a start")
    a = ap.parse_args()
    try:
        it = Subject(a.work, a.host)
        if a.command == "board" and not it.host.platform.startswith("linux/"):
            raise Refused("`board` works on a Linux host alone")
        with it.all.taken(a.host, "nobody-holds.py works on it"):
            if a.command == "last-second":
                return last_second(it, a.times)
            return board(it, a.by, a.extra_lease, a.watch)
    except Refused as e:
        say(f"Refused: {e}")
        return 2
    except Trouble as e:
        say(f"FAILED: {e}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
