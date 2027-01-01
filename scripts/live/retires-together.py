# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""Shows on real throwaway hosts that retires at once do not fail each other, and that a host which does not answer can still be
taken apart (#0682, D252 A11, D253 T1 and T5). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing. It runs on the laptop, from the checkout that new-host-times.py's relay runs
from, with the programs of one pushed commit, built once:

    uv run scripts\live\retires-together.py run --commit <40 digits>
    uv run scripts\live\retires-together.py retire --home <folder>     when a run was cut off

- It makes eight linux/arm64 hosts, v0641-s05-01 to -08, in ONE throwaway home, the last with a disk of 32 GiB. Terry's word
  covers these names, and the architect's word MUST be asked for each run, since at most 16 hosts MAY be there.
- First: known_hosts has a line for each host once its lease is ready.
- B, the last host, whose sshd is paused, so that it takes a connection and says nothing. `disk -Remove -DiscardWork` MUST refuse
  while its lease is live, and MUST stop it and go on when it has none. The pause ends by itself after 30 minutes, and at a restart.
- A: the other seven are released, and all eight are retired at the same moment.
- Whatever happens, it then retires each host that its home still has a record of. It ends or deletes nothing else: its commands
  name these hosts alone, by the records of its own home. It leaves that home where it is, without its links.
- The laptop's installed programs, guard, keeper, leases and known_hosts are not touched. It starts no keeper and no guard. Its
  programs write files named for these hosts in the real ssh folder, since OpenSSH reads no other, and a retire removes them.

Exit 0: every step held. 1: one did not, or a host is still there. 2: refused before anything was made.
"""

import argparse
import datetime
import json
import os
import pathlib
import re
import sys
import threading
import time
import uuid
from collections.abc import Callable
from typing import Any

HERE = pathlib.Path(__file__).resolve().parent
sys.dont_write_bytecode = True


def beside(name: str) -> Any:
    import importlib.util

    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)  # pyright: ignore[reportArgumentType]  # The file is beside this one
    spec.loader.exec_module(module)  # pyright: ignore[reportOptionalMemberAccess]  # So it has a loader
    return module


hosts = beside("new-host-times")
clock, mask, run, end, last_line = hosts.clock, hosts.mask, hosts.run, hosts.END, hosts.last_line
Trouble, Refused = hosts.Trouble, hosts.Refused
PLATFORM, DISK = "linux/arm64", "s05-scratch-disk"
NAMES = [f"v0641-s05-{n:02d}" for n in range(1, 9)]
LAST = NAMES[-1]
WAITS = "Another command is working on host"
SILENT = "does not answer, so its machine is being stopped"
KEYGEN = os.environ.get("RETIRES_KEYGEN") or r"C:\Windows\System32\OpenSSH\ssh-keygen.exe"  # A test's seam alone.
# The paused program is the sshd that takes new connections. The session that this comes over is another one and goes on.
PAUSE_SSHD = """set -e
[ "$(systemctl show -p MainPID --value ssh.service)" -gt 0 ]
sudo systemd-run --quiet --collect --on-active=30min systemctl kill --signal=CONT --kill-whom=main ssh.service
sudo systemctl kill --signal=STOP --kill-whom=main ssh.service
"""


class Home:
    """The one throwaway home, its programs, and what was found wrong."""

    def __init__(self, folder: pathlib.Path, programs: pathlib.Path) -> None:
        self.folder, self.bin, self.wrong = folder, programs, 0
        self.ours = folder / ".agentspace"
        self.began = time.monotonic()
        drop = ("AGENTSPACE_", "NEW_HOSTS_", "WINDOWS_FLEET_")
        self.env = {k: v for k, v in os.environ.items() if not k.upper().startswith(drop)}
        ssh = hosts.real_home() / ".ssh"
        self.env |= {"USERPROFILE": str(folder), "AGENTSPACE_SSH_DIR": str(ssh), "AWS_PAGER": ""}
        if not hosts.WINDOWS or "HOME" in self.env:
            self.env["HOME"] = str(folder)
        cli = [self.bin / f"agentspace{end}", "lease", "create", "--help"]
        self.help = hosts.fleet.helped(*run(cli, self.env, self.folder))
        self.targets = {
            name: hosts.fleet.Target(name, PLATFORM, f"{name[1:]}-tests" if hosts.fleet.named(self.help) else "")
            for name in NAMES
        }
        last = self.targets[LAST]
        self.of_last = ("disk", "-Host", last.operator, "-Platform", PLATFORM)
        self.remove = (*self.of_last, "-Remove", DISK, "-Confirm", f"{last.key}:{DISK}", "-DiscardWork")

    def retire_args(self, name: str) -> tuple[str, ...]:
        target = self.targets[name]
        return ("retire", "-Host", target.operator, "-Platform", PLATFORM, "-Confirm", target.key)

    def say(self, text: str) -> None:
        hosts.say(f"{clock()} +{time.monotonic() - self.began:.0f}s {mask(text)}")

    def look(self, sound: bool, text: str) -> None:
        """One line for one thing that a step had to show."""
        self.wrong += not sound
        self.say(f"{'PASS' if sound else 'FAIL'} {text}")

    # -- Its making and its end

    def make(self) -> None:
        real = hosts.real_home()
        for link in hosts.Host.LINKS:
            if (real / link).is_dir():
                hosts.make_link(self.folder / link, real / link)
            elif link == ".aws":
                raise Trouble("The laptop has no AWS sign-in")
        for part in (
            ".ssh/id_ed25519.pub",
            ".claude/CLAUDE.md",
            ".agentspace/regions.json",
            ".agentspace/stack-parameters.json",
        ):
            (self.folder / part).parent.mkdir(exist_ok=True)
            if (real / part).is_file():
                hosts.shutil.copyfile(real / part, self.folder / part)
        (self.ours / "leases.json").write_bytes(b'{"version":0,"leases":[]}\n')
        (self.ours / "commit-programs").write_text(str(self.bin), "utf-8")
        self.sound("ca")
        for name in NAMES:
            self.lease("project", "create", name, "--platform", PLATFORM, "--repository", f"SixbucksSolutions/{name}")

    def leave(self) -> None:
        for link in hosts.Host.LINKS:
            hosts.drop_link(self.folder / link)

    # -- Its programs

    def operator(self, *args: str, seconds: float = 3600) -> tuple[int | None, str]:
        code, out, err = run([self.bin / f"agentspace-operator{end}", *args], self.env, self.folder, seconds=seconds)
        return code, out + err

    def patiently(self, *args: str) -> None:
        """Waits for a provisioning run that a lease started and that goes on, for as long as one MAY take."""
        until = time.monotonic() + 2700
        while True:
            code, said = self.operator(*args)
            if code == 0:
                return
            busy = re.search(r"already running|try again once that operation has finished", said)
            if not busy or time.monotonic() > until:
                raise Trouble(f"{args[0]}: {hosts.ended(code)}: {last_line(said)}")
            time.sleep(15 * hosts.PAUSE)

    def sound(self, *args: str) -> str:
        code, said = self.operator(*args)
        if code != 0:
            raise Trouble(f"{args[0]}: {hosts.ended(code)}: {last_line(said)}")
        return said

    def lease(self, *args: str, seconds: float = 2700) -> Any:
        code, out, err = run([self.bin / f"agentspace{end}", *args], self.env, self.folder, seconds=seconds)
        if code != 0:
            raise Trouble(f"{' '.join(args[:2])}: {hosts.ended(code)}: {last_line(err, out)}")
        return json.loads(out)

    def leases(self, name: str) -> list[Any]:
        history = hosts.history(self.bin, self.env, self.folder)
        listed = self.lease("lease", "list", "--project", name, *history)["leases"]
        return [x for x in listed if self.targets[name].matches(x)]

    def ready(self, name: str) -> None:
        card, rest = name[1:].split("-", 1)
        target = self.targets[name]
        said = [*target.host_args(self.help), *hosts.fleet.whose(self.help, card, rest)]
        disk = ["--disk", f"{DISK}:32"] if name == LAST else []
        asked = ["--project", name, "--platform", PLATFORM, "--size", "m", "--ttl", "4h", *disk, *said]
        lease = self.lease("lease", "create", *asked, "--wait")
        until = time.monotonic() + 2700
        while target.matches(lease) and lease["state"] == "pending" and time.monotonic() < until:
            lease = self.lease("lease", "get", lease["id"], "--wait")
            time.sleep(2 * hosts.PAUSE)
        if not target.matches(lease):
            raise Trouble(f"{name}: The lease belongs to a different host")
        if lease["state"] != "ready":
            raise Trouble(f"{name}: Its lease is {lease['state']}")

    def release(self, name: str) -> None:
        for lease in self.leases(name):
            if lease["state"] in ("ready", "pending", "expired"):
                self.lease("lease", "release", lease["id"])

    # -- What is there

    def records(self) -> list[Any]:
        try:
            return json.loads(hosts.fleet.text_of(self.ours / "hosts.json"))["hosts"]
        except FileNotFoundError:
            return []

    def state(self, name: str) -> str:
        """Asked of AWS itself, since the operator's own look connects to a host that runs."""
        record = next(r for r in self.records() if self.targets[name].matches(r, record=True))
        ask = [hosts.AWS, "ec2", "describe-instances", "--instance-ids", record["instance_id"]]
        ask += ["--region", record.get("region", "us-east-2"), "--output", "text"]
        ask += ["--query", "Reservations[0].Instances[0].State.Name"]
        code, out, err = run(ask, self.env, self.folder, seconds=60)
        if code != 0:
            raise Trouble(f"describe-instances: {last_line(err, out)}")
        return out.strip()

    def stopped(self, name: str) -> None:
        until = time.monotonic() + 900
        while (state := self.state(name)) != "stopped":
            if time.monotonic() > until:
                raise Trouble(f"{name} is {state} 15 minutes after it was to stop")
            time.sleep(5 * hosts.PAUSE)

    def known(self) -> list[bytes]:
        return (self.ours / "known_hosts").read_bytes().splitlines(keepends=True)

    def has_key(self, name: str) -> bool:
        ask = [KEYGEN, "-F", f"agentspace-host.{self.targets[name].key}", "-f", self.ours / "known_hosts"]
        return run(ask, self.env, self.folder)[0] == 0

    def pause_sshd(self, name: str) -> None:
        self.sound(
            "status", "-Host", self.targets[name].operator, "-Platform", PLATFORM
        )  # A new certificate for the operator's own alias, which needs no lease.
        given = PAUSE_SSHD.encode() + b"#fleet-end"
        ask = [hosts.fleet.SSH, *hosts.fleet.OPTIONS, f"agentspace-host.{self.targets[name].key}", hosts.BASH]
        code, out, err = run(ask, self.env, self.folder, given=given, seconds=300)
        if code != 0:
            raise Trouble(f"The sshd of {name} was not paused: {hosts.ended(code)}: {last_line(err, out)}")


def at_once(names: list[str], work: Callable[[str], object]) -> dict[str, str]:
    """The work for each name on a thread of its own, let go at the same moment, and the failures by name."""
    gate, failed = threading.Barrier(len(names)), dict[str, str]()

    def one(name: str) -> None:
        gate.wait(120)
        try:
            work(name)
        except Exception as e:  # noqa: BLE001  # A failure of one is told, and stops no other.
            failed[name] = str(e) if isinstance(e, (Trouble, Refused)) else type(e).__name__

    threads = [threading.Thread(target=one, args=(n,)) for n in names]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    return failed


def host_that_is_silent(home: Home) -> None:
    home.pause_sshd(LAST)
    home.say(f"B {LAST}: Its sshd is paused, and its lease is live")
    began = time.monotonic()
    code, said = home.operator(*home.remove)
    took = time.monotonic() - began
    refused = code == 1 and "release the lease first" in said and SILENT not in said
    home.look(refused, f"B With a live lease it refuses, {hosts.ended(code)} after {took:.0f} s: {last_line(said)}")
    state = home.state(LAST)
    home.look(state == "running", f"B The machine is {state} after that refusal")
    home.release(LAST)
    home.stopped(LAST)
    home.sound("up", "-Host", home.targets[LAST].operator, "-Platform", PLATFORM)
    home.pause_sshd(LAST)
    home.say(f"B {LAST}: It runs again with no lease, and its sshd is paused")
    began = time.monotonic()
    code, said = home.operator(*home.remove)
    took = time.monotonic() - began
    for line in said.splitlines():
        if not line.startswith("agentspace-ssh-proxy"):
            home.say(f"B   {line}")
    home.look(
        code == 0 and said.count(SILENT) == 1, f"B With no lease it goes on, {hosts.ended(code)} after {took:.0f} s"
    )
    listed = home.sound(*home.of_last)
    home.look(DISK not in listed, "B Its disk is gone")


def retires_at_once(home: Home) -> None:
    before = home.known()
    mine = {n: f"agentspace-host.{home.targets[n].key} ".encode() for n in NAMES}
    failed = at_once(NAMES[:-1], home.release)
    home.look(not failed, f"A Seven leases are released{': ' + '; '.join(failed.values()) if failed else ''}")
    ends: dict[str, tuple[int | None, str, float]] = {}

    def retire(name: str) -> None:
        began = time.monotonic()
        code, said = home.operator(*home.retire_args(name))
        ends[name] = code, said, time.monotonic() - began

    home.say("A Eight retires start now")
    failed = at_once(NAMES, retire)
    for name in NAMES:
        code, said, took = ends.get(name, (None, failed.get(name, ""), 0.0))
        waited = "waited for the lock, " if WAITS in said else ""
        home.look(code == 0, f"A {name}: {waited}{hosts.ended(code)} after {took:.0f} s: {last_line(said)}")
    after = home.known()
    marked = [b"#" + line[1:] if any(line.startswith(m) for m in mine.values()) else line for line in before]
    home.look(
        after == marked, f"A known_hosts: {len(after)} lines, each host's own a comment and no other byte changed"
    )
    found = [n for n in NAMES if home.has_key(n)]
    home.look(not found, f"A ssh-keygen finds {len(found)} of the eight hosts")
    beside_it = [p.name for p in home.ours.glob("known_hosts.*")]
    home.look(not beside_it, f"A {len(beside_it)} other known_hosts files lie beside it")
    home.look(not home.records(), f"A {len(home.records())} hosts are left in the registry")


def take_apart(home: Home) -> bool:
    """Retires each host that the home has a record of. True when none is left."""
    for record in home.records():
        name = record["project"]
        if name not in NAMES or not home.targets[name].matches(record, record=True):
            home.say(f"FAIL {name} is no host of this program, and was left alone")
            continue
        home.say(f"The end: {name} is still there, and is retired")
        try:
            home.release(name)
            if name == LAST:
                home.patiently(*home.remove)
            home.patiently(*home.retire_args(name))
        except Trouble as e:
            home.say(f"FAIL {name}: {e}")
    left = [r["project"] for r in home.records()]
    if left:
        home.say(f"FAIL STILL THERE, AND THEY COST: {', '.join(left)}. Run: retire --home {home.folder}")
        return False
    home.leave()
    home.say("The end: No host of this run is left")
    return True


def the_run(work: pathlib.Path, commit: str) -> int:
    ssh = hosts.real_home() / ".ssh"
    if not hosts.has_include(ssh / "config"):
        raise Refused("The ssh configuration has no line of agentspace's, and this program MUST NOT have it written")
    programs = hosts.Builds(work).bin(commit)
    stamp = datetime.datetime.now().astimezone().strftime("%m%d-%H%M%S")
    folder = work / "t" / f"s05-{stamp}-{uuid.uuid4().hex[:4]}"
    folder.mkdir(parents=True)  # Before starting a program there or putting any link into it.
    home = Home(folder, programs)
    there = [n for n in NAMES if (ssh / "agentspace.d" / f"agentspace-host.{home.targets[n].key}").exists()]
    if there:
        raise Refused(f"{', '.join(there)}: an earlier run left them. Retire them first, with `retire --home`")
    hosts.say(f"{clock()} The home is {home.folder.name}, below {work.name}\\t")
    try:
        home.make()
        home.say("Eight hosts are asked for")
        failed = at_once(NAMES, home.ready)
        home.look(not failed, f"Eight leases are ready{': ' + '; '.join(failed.values()) if failed else ''}")
        keys = sum(home.has_key(n) for n in NAMES)
        home.look(keys == len(NAMES), f"known_hosts has the key of {keys} of the eight hosts")
        if not failed:
            try:
                host_that_is_silent(home)
            except Trouble as e:
                home.look(sound=False, text=f"B {e}")
            retires_at_once(home)
    except Trouble as e:
        home.look(sound=False, text=str(e))
    finally:
        gone = take_apart(home)
    home.say(f"{home.wrong} things did not hold")
    return 0 if gone and not home.wrong else 1


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--work", default=str(hosts.real_home() / "as-new-hosts"), help="new-host-times.py's folder")
    commands = ap.add_subparsers(dest="command", required=True)
    c = commands.add_parser("run", help="makes the hosts, shows A and B, and retires them")
    c.add_argument("--commit", required=True)
    c = commands.add_parser("retire", help="retires what a run that was cut off left")
    c.add_argument("--home", required=True, type=pathlib.Path)
    a = ap.parse_args()
    work = pathlib.Path(a.work).resolve()
    alone = hosts.hold(
        work / "retires-together.lock"
    )  # Until this program ends: two runs would share the hosts' names.
    try:
        if alone is None:
            raise Refused("Another run of this program is at work")
        if a.command == "run":
            return the_run(work, a.commit)
        folder = a.home.resolve()
        if folder.parent != work / "t" or not re.fullmatch(r"s05-[0-9]{4}-[0-9]{6}-[0-9a-f]{4}", folder.name):
            raise Refused("That is no home of this program")
        programs = pathlib.Path((folder / ".agentspace" / "commit-programs").read_text("utf-8"))
        return 0 if take_apart(Home(folder, programs)) else 1
    except (Refused, Trouble) as e:
        hosts.say(f"Refused: {e}")
        return 2


if __name__ == "__main__":
    sys.exit(main())
