# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Check the fast scratch part of D258 L4 on throwaway hosts (#0714).

RFC 2119 keywords are binding. The keeper MUST run this version of the new-host relay with room
for seven hosts at once, two with GPUs. The full run makes eight in all, three with GPUs. See docs/new-host-times.md.
The twelve simultaneous requests and deliberately empty stack belong to #0709. The architect
runs those and the full Windows and Linux suites separately. A trial can never give a Yes.
"""

import argparse
import base64
import concurrent.futures
import importlib.util
import pathlib
import re
import secrets
import sys
import time
from types import ModuleType
from typing import Any

HERE = pathlib.Path(__file__).resolve().parent
CARD = "0640"
LINUX = ("amd", "arm")
PLATFORMS = (*LINUX, "win")


def relay() -> ModuleType:
    spec = importlib.util.spec_from_file_location("new_hosts", HERE / "new-host-times.py")
    if not spec or not spec.loader:
        raise ImportError("Missing new-host relay")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


sys.dont_write_bytecode = True
hosts = relay()
probes = hosts.beside("fast-scratch-probes")


class Check:
    """One fresh host, its own relay reservation and one unpredictable file name throughout."""

    def __init__(self, spool: pathlib.Path, sha: str, system: str, fast: bool = True) -> None:
        self.system = system
        self.kind = "gpu" if system == "gpu2" else system
        self.size = "2xl" if system == "gpu2" else "xl"
        self.label = system.upper() + (" scratch" if fast else " plain")
        self.sha = sha
        self.group = hosts.Rehearsal(spool, CARD, self.kind, self.label)
        self.nonce = secrets.token_hex(16)
        self.fast = fast
        self.step = "Make"
        self.passed: dict[str, str] = {}
        self.evidence: list[str] = []

    def record(self, step: str, value: str = "") -> None:
        if step in self.passed:
            raise ValueError
        self.passed[step] = value
        print(f"{self.label} — {step} passed{value}", flush=True)

    def job(self, act: str, **fields: Any) -> dict[str, Any]:
        self.step = act
        rows = self.group.rows(act, **fields)
        if self.group.code or len(rows) != 1:
            raise ValueError
        row = rows[0]
        self.verify_host(row)
        self.evidence.append(act)
        return row

    def verify_host(self, row: dict[str, Any]) -> None:
        if (
            row["commit"] != self.sha
            or row["system"] != hosts.SYSTEMS[self.kind][0]
            or row["size"] != self.size
            or row["bare"] is not False
        ):
            raise ValueError

    def lease(self, label: str, *, fast: bool, make: bool = False) -> None:
        if make:
            disk = "scratch-proof:32" if self.kind in LINUX else "D:32"
            row = self.job(
                "make",
                systems=[self.kind],
                card=CARD,
                size=self.size,
                commits=[self.sha],
                disks=[disk],
                fast_scratch=fast,
            )
        else:
            row = self.job("size", hosts=self.group.names, size=self.size, fast_scratch=fast)
        self.timing(row, label, fast, make)

    def timing(self, row: dict[str, Any], label: str, fast: bool, make: bool = False) -> None:
        if not make:
            if not hosts.measured(row["stop_s"]):
                raise ValueError
        if (
            (row.get("fast_scratch") is not True if fast else "fast_scratch" in row)
            or not hosts.measured(row["ready_s"])
            or not hosts.measured(row["answer_s"])
            or (not make and row.get("build_beside"))
        ):
            raise ValueError
        self.record(label, f" in {row['ready_s']:g} s to ready")

    def probe(self, stage: str, *, previous: str = "") -> str:
        self.step = stage
        script = probes.script(self.system, stage, self.nonce)
        # The first connection after a stop also starts the host. The Windows GPU probe took over seven minutes with retries.
        timeout = 600 if stage == "empty" else 300
        job = {
            "act": "script",
            "rehearsal": self.group.batch,
            "name": self.group.names[0],
            "script": base64.b64encode(script.encode()).decode(),
            "timeout": timeout,
        }
        until = time.monotonic() + 600
        while True:
            code, text = hosts.ask(self.group.spool, job, timeout)
            if type(code) is not int:
                raise ValueError
            # Host.script appends SSH's diagnostics, including the proxy's ready line, after this separator.
            stdout, _, stderr = text.partition("\n[stderr]\n")
            result = re.fullmatch(rf"Proof {self.nonce} {stage} (\S+)", stdout.strip())
            if code == 0:
                if not result or "Proof " in stderr:
                    raise ValueError
                value = result[1]
                if stage == "boot":
                    if not re.fullmatch("[a-f0-9]{64}", value):
                        raise ValueError
                    if value != previous:
                        break
                elif stage == "seed":
                    if not re.fullmatch(r"[0-9]{1,7}(?:\.[0-9]{3})?", value) or float(value) <= 125:
                        raise ValueError
                    break
                elif stage == "diagnostic":
                    if not re.fullmatch("[01]{7}", value):
                        raise ValueError
                    break
                elif value == "ok":
                    break
                else:
                    raise ValueError
            # ssh can come up before the boot task. Retry only observations, never a change or a timed write.
            if stage not in {"boot", "kept", "empty"} or code not in (0, 1, 255) or time.monotonic() >= until:
                raise ValueError
            time.sleep(10)
        self.evidence.append(stage)
        return value

    def diagnose(self) -> None:
        if self.kind not in LINUX or not self.group.names:
            return
        try:
            flags = self.probe("diagnostic")
            labels = (
                "One local disk",
                "Scratch label",
                "Mounted",
                "Marked",
                "Journal present",
                "Busy in journal",
                "Failure in journal",
            )
            report = ", ".join(
                f"{key}={'yes' if flag == '1' else 'no'}" for key, flag in zip(labels, flags, strict=True)
            )
            print(f"{self.label} — {report}", flush=True)
        except Exception:  # noqa: BLE001  # A diagnostic is best effort and cannot prevent retirement.
            print(f"{self.label} — No disk diagnostic available", flush=True)

    def lifecycle(self) -> None:
        speed = self.probe("seed")
        self.record("Size and write", f" at {speed} MiB/s")
        boot = self.probe("boot")
        self.probe("reboot")
        self.probe("boot", previous=boot)
        self.probe("kept")
        self.record("Reboot kept both files")
        row = self.job("scratch-down", hosts=self.group.names)
        if not hosts.measured(row["stop_s"]):
            raise ValueError
        self.probe("empty")
        self.record("SSH start cleared scratch and kept the data hash")

    def change(self) -> None:
        if self.job("scratch-beside", hosts=self.group.names)["reason"] != "no_capacity":
            raise ValueError
        self.record("Held host refused scratch")
        self.lease("Add", fast=True)
        self.probe("present")
        self.record("Added disk writable")
        self.lease("Remove", fast=False)
        self.probe("absent")
        self.probe("boot")
        self.record("Mark without a disk, writes refused and SSH up")

    def compare(self, plain: Check) -> None:
        # One job for both hosts. The relay waits for both confirmed stops before starting either lease.
        pair = hosts.Rehearsal(self.group.spool, CARD, self.kind, self.label)
        pair.batch = self.group.batch
        pair.names = self.group.names + plain.group.names
        for n in range(1, 4):
            self.step = "Paired starts"
            rows = pair.rows("size", hosts=pair.names, size=self.size, fast_scratch=True, pair=True)
            if pair.code:
                raise ValueError
            for machine, row in zip((self, plain), rows, strict=True):
                machine.verify_host(row)
                machine.timing(row, f"Start {n}", machine.fast)
                machine.evidence.append("pair")
                machine.probe("present" if machine.fast else "plain")

    def exercise(self, plain: Check | None) -> None:
        self.lease("Make", fast=self.fast, make=True)
        if self.kind == "gpu":
            if self.fast:
                self.probe("present")
                self.record("Two disks on S" if self.system == "gpu2" else "One disk on S")
            else:
                self.probe("raw")
                self.record("Raw disk")
                self.probe("foreign")
                self.record("Project filesystem refused and intact")
            return
        if plain is None:
            self.lifecycle()
            return
        with concurrent.futures.ThreadPoolExecutor(1) as pool:
            making = pool.submit(plain.lease, "Make", fast=False, make=True)
            self.lifecycle()
            making.result()
        self.compare(plain)
        self.probe("hold")
        self.probe("busy")
        self.record("Busy disk, writes refused and SSH up")
        plain.change()

    def run(self, plain: Check | None = None) -> None:
        if plain:
            plain.group.batch = self.group.batch
        try:
            self.exercise(plain)
        except Exception:  # noqa: BLE001  # A relay exception can name private resources. Report the failed step only.
            step = self.step if not plain else f"{self.step} / {plain.step}"
            print(f"{self.label} — Failed at {step}", flush=True)
            self.evidence.append("failed")
            self.diagnose()
            if plain:
                plain.diagnose()
        finally:
            try:
                # The mark covers both hosts, even if either make reply was lost.
                known = self.group.names + (plain.group.names if plain else [])
                self.group.code = 0
                self.group.names = known
                rows = self.group.rows("retire", hosts=known)
                if self.group.code or len(rows) != (2 if plain else 1):
                    raise ValueError
                self.evidence.append("retire")
                self.record("Retire")
                if plain:
                    plain.evidence.append("retire")
                    plain.record("Retire")
            except Exception:  # noqa: BLE001  # Cleanup failures are independent of the first failure and also private.
                print(f"{self.label} — Retirement unconfirmed, check with the keeper", flush=True)


def required() -> dict[str, list[str]]:
    """Compare the evidence itself, including all guest probes, independently of the report."""
    life = "make seed boot reboot boot kept scratch-down empty"
    checks = {
        "GPU plain": "make raw foreign retire",
        "GPU scratch": "make present retire",
        "GPU2 scratch": "make present retire",
        "WIN scratch": life + " retire",
    }
    for kind in LINUX:
        checks[kind.upper() + " scratch"] = life + " pair present" * 3 + " hold busy retire"
        checks[kind.upper() + " plain"] = (
            "make" + " pair plain" * 3 + " scratch-beside size present size absent boot retire"
        )
    return {key: steps.split() for key, steps in checks.items()}


def check(spool: pathlib.Path, sha: str, trial: str | None) -> bool:
    if trial:
        Check(spool, sha, trial).run()
        print("Trial only. The full check did not run.")
        return False
    pairs = [(Check(spool, sha, kind), Check(spool, sha, kind, False)) for kind in LINUX]
    singles = [Check(spool, sha, "win"), Check(spool, sha, "gpu2"), Check(spool, sha, "gpu", False)]
    with concurrent.futures.ThreadPoolExecutor(5) as pool:
        jobs = [pool.submit(fast.run, plain) for fast, plain in pairs]
        jobs.extend(pool.submit(c.run) for c in singles)
        jobs[-1].result()
        if "Retire" in singles[-1].passed:
            singles.append(Check(spool, sha, "gpu"))
            jobs.append(pool.submit(singles[-1].run))
        for job in jobs:
            job.result()
    checks = singles + [c for pair in pairs for c in pair]
    return {c.label: c.evidence for c in checks} == required()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, exit_on_error=False, allow_abbrev=False)
    parser.add_argument("--commit", required=True, help="Pushed commit whose programs make every host")
    parser.add_argument("--trial", choices=PLATFORMS, help="One scratch host only, always No")
    try:
        args = parser.parse_args(argv)
    except argparse.ArgumentError:
        parser.print_usage()
        print("No")
        return 1
    try:
        sha = hosts.spool_of.commit(HERE.parents[1], args.commit)
        spool = hosts.spool_of.open_spool("~/.new-hosts")
        print(f"Checking fast scratch at {sha}", flush=True)
        ok = check(spool, sha, args.trial)
    except Exception:  # noqa: BLE001  # Raw errors can include private names or paths.
        print("Could not complete the check. Verify retirement with the keeper.")
        ok = False
    print("Yes" if ok else "No")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
