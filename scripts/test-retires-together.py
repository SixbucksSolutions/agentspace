#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of scripts/live/retires-together.py (#0682).

  uv run scripts/test-retires-together.py               Runs every test
  python3 -I scripts/test-retires-together.py <test>    Runs one test, by name

RFC 2119 keywords; the capitals are load-bearing. Linux alone, on agentspace's EC2 host. The program is started as a process.
Stand-ins play the built `agentspace` and `agentspace-operator`, aws and ssh; ssh-keygen is the real one. No test MAY reach a
network, a real host, a real AWS or the real agentspace programs. HOME and every path are in one throwaway folder per test, and
the "real" sign-in there is made up. Each stand-in ends by itself, and names its interpreter by its full path.
"""

import fcntl
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
PROGRAM = HERE / "live" / "retires-together.py"
COMMIT = "0123456789abcdef0123456789abcdef01234567"
PYTHON = "/usr/bin/python3"
HEAD = f"""#!{PYTHON} -I
import fcntl, json, os, pathlib, sys, time
H = pathlib.Path(os.environ["USERPROFILE"]) / ".agentspace"
a = sys.argv[1:]
broken = os.environ.get("STAND_IN_BREAKS", "")
modern = os.environ.get("NAMED_HOSTS") == "yes"
"""
LEASES = r"""
def opt(n): return a[a.index(n) + 1]
if a == ["lease", "list", "--help"]:
    print("--project <p>" + (" --all" if modern else ""))
    sys.exit()
if "--help" in a:
    print("--project <p>\n  --for <x>\n  --label <y>" + ("\n  --host <name>" if modern else ""))
    sys.exit()
with open(H / "stand-in.lock", "a") as l:
    fcntl.flock(l, fcntl.LOCK_EX)
    f, r, out = H / "stand-in.json", H / "hosts.json", {}
    d = json.loads(f.read_text()) if f.exists() else {}
    if a[:2] == ["lease", "create"]:
        p = opt("--project")
        if broken == "create " + p: print("no", file=sys.stderr); sys.exit(1)
        assert p.startswith("v0641-s05-") and modern == ("--host" in a)
        host = p[1:] + "-tests"
        if modern: assert opt("--host") == host
        key = f"{p}.linux-arm64.{host}" if modern else p
        fields = {"project": p, "platform": "linux/arm64"} | ({"host":host} if modern else {})
        d[p] = out = {"id": "L" + p, "state": "ready", **fields}
        j = json.loads(r.read_text()) if r.exists() else {"hosts": []}
        j["hosts"].append({**fields, "instance_id": "i-0123456789abcdef0"})
        r.write_text(json.dumps(j))
        with open(H / "known_hosts", "ab") as k: k.write(f"agentspace-host.{key} ssh-ed25519 AAAA\r\n".encode())
        (H / f"state-{p}").write_text("running")
    elif a[:2] == ["lease", "list"]:
        assert modern == ("--all" in a)
        out = {"leases": [d[opt("--project")]] if opt("--project") in d else []}
    elif a[:2] == ["lease", "release"]:
        p = a[2][1:]
        d[p]["state"] = "released"
        (H / f"state-{p}").write_text("stopped")
    f.write_text(json.dumps(d))
print(json.dumps(out))
"""
OPERATOR = r"""
def say(t): print(t, file=sys.stderr)
if a[0] in ("ca", "status"): sys.exit()
p, _, host = a[a.index("-Host") + 1].partition(".")
key = p
if modern:
    assert host == p[1:] + "-tests"
    key = f"{p}.linux-arm64.{host}"
    assert a[a.index("-Platform") + 1] == "linux/arm64"
    if a[0] == "retire": assert a[a.index("-Confirm") + 1] == key
    if "-Remove" in a: assert a[a.index("-Confirm") + 1] == key + ":s05-scratch-disk"
live = json.loads((H / "stand-in.json").read_text()).get(p, {}).get("state") == "ready"
if a[0] == "up": (H / f"state-{p}").write_text("running")
elif a[0] == "disk" and "-Remove" in a:
    if live and broken != "disk": say("agentspace: Project has a live lease; release the lease first."); sys.exit(1)
    say(f"Host '{p}' does not answer, so its machine is being stopped, and disk x is removed with no look.")
    (H / "no-disk").touch()
elif a[0] == "disk": print("" if (H / "no-disk").exists() else "s05-scratch-disk 32")
elif a[0] == "retire":
    if broken == "retire " + p and not (H / "broke").exists(): (H / "broke").touch(); say("agentspace: Could not remove"); sys.exit(1)
    if broken == "always " + p: say("agentspace: Could not remove"); sys.exit(1)
    with open(H / "stand-in.lock", "a") as l:
        fcntl.flock(l, fcntl.LOCK_EX)
        r, k = H / "hosts.json", H / "known_hosts"
        j = json.loads(r.read_text())
        j["hosts"] = [h for h in j["hosts"] if h["project"] != p]
        r.write_text(json.dumps(j))
        text = k.read_bytes().replace(f"agentspace-host.{key} ".encode(), f"#gentspace-host.{key} ".encode())
        k.write_bytes(text.replace(b"AAAA", b"AAAB", 1) if broken == "a byte" else text)
    say(f"Retired '{p}'.")
"""


class Retires(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.top = pathlib.Path(folder.name)
        self.home, self.work = self.top / "home", self.top / "w"
        programs = self.work / "b" / COMMIT[:12] / "bin"
        for made in (self.home / ".ssh", self.home / ".aws", self.home / "go", programs):
            made.mkdir(parents=True)
        (programs.parent / "whole").touch()
        (self.home / ".ssh" / "config").write_text("Include agentspace.d/*\n")
        for kept in (".aws/config", "go/kept"):
            (self.home / kept).write_text("The laptop's own")
        first = '#!/bin/sh\ncat "$USERPROFILE/.agentspace/state-v0641-s05-08"\n'
        parts = {
            programs / "agentspace": HEAD + LEASES,
            programs / "agentspace-operator": HEAD + OPERATOR,
            self.top / "aws": first,
            self.top / "ssh": "#!/bin/sh\ncat > /dev/null\n",
        }
        for path, text in parts.items():
            path.write_text(text)
            path.chmod(0o755)

    def start(self, *args: str, breaks: str = "", modern: bool = False) -> tuple[int, str]:
        env = {
            "PATH": os.environ["PATH"],
            "HOME": str(self.home),
            "NEW_HOSTS_AWS": str(self.top / "aws"),
            "WINDOWS_FLEET_SSH": str(self.top / "ssh"),
            "RETIRES_KEYGEN": "/usr/bin/ssh-keygen",
            "NEW_HOSTS_PAUSE": "0.01",
            "STAND_IN_BREAKS": breaks,
            "NAMED_HOSTS": "yes" if modern else "no",
        }
        command = [sys.executable, "-I", str(PROGRAM), "--work", str(self.work), *args]
        done = subprocess.run(command, env=env, capture_output=True, text=True, timeout=100, check=False)
        return done.returncode, done.stdout + done.stderr

    def one_home(self) -> pathlib.Path:
        (home,) = (self.work / "t").iterdir()
        return home

    def the_laptops_own_is_there(self) -> None:
        for kept in (".aws/config", "go/kept"):
            self.assertEqual((self.home / kept).read_text(), "The laptop's own")

    def test_named_hosts_retire_by_their_exact_disk_and_host_keys(self) -> None:
        code, said = self.start("run", "--commit", COMMIT, modern=True)
        self.assertEqual((code, said.count("FAIL")), (0, 0), said)
        self.assertEqual(said.count(": exit 0 after"), 8)

    def test_a_whole_run_holds_and_leaves_no_host_and_no_link(self) -> None:
        code, said = self.start("run", "--commit", COMMIT)
        self.assertEqual((code, said.count("FAIL")), (0, 0), said)
        self.assertEqual(said.count(": exit 0 after"), 8)
        home = self.one_home()
        self.assertEqual(json.loads((home / ".agentspace" / "hosts.json").read_text())["hosts"], [])
        for link in (".aws", "go"):
            self.assertFalse(os.path.lexists(home / link))
        self.the_laptops_own_is_there()

    def test_what_does_not_hold_is_told_and_every_host_is_retired_all_the_same(self) -> None:
        for breaks, told in (
            ("retire v0641-s05-05", "FAIL A v0641-s05-05: exit 1"),
            ("disk", "FAIL B With a live lease it refuses, exit 0"),
            ("a byte", "FAIL A known_hosts: 8 lines"),
            ("create v0641-s05-03", "FAIL Eight leases are ready: "),
        ):
            with self.subTest(breaks):
                code, said = self.start("run", "--commit", COMMIT, breaks=breaks)
                self.assertEqual(code, 1, said)
                self.assertIn(told, said)
                self.assertIn("No host of this run is left", said)
                self.the_laptops_own_is_there()

    def test_a_host_that_stays_is_told_and_retire_finishes_it(self) -> None:
        code, said = self.start("run", "--commit", COMMIT, breaks="always v0641-s05-02")
        self.assertEqual(code, 1)
        self.assertIn("FAIL STILL THERE, AND THEY COST: v0641-s05-02.", said)
        home = self.one_home()
        self.assertTrue((home / ".aws").is_symlink(), "Its programs still need the sign-in")
        code, said = self.start("retire", "--home", str(home))
        self.assertEqual(code, 0, said)
        self.assertFalse(os.path.lexists(home / ".aws"))
        self.the_laptops_own_is_there()

    def test_a_folder_at_a_links_place_is_left_alone(self) -> None:
        self.start("run", "--commit", COMMIT, breaks="always v0641-s05-02")
        home = self.one_home()
        (home / ".aws").unlink()
        (home / ".aws").mkdir()
        (home / ".aws" / "config").write_text("Not a link")
        code, said = self.start("retire", "--home", str(home))
        self.assertEqual(code, 2, said)
        self.assertEqual((home / ".aws" / "config").read_text(), "Not a link")

    def test_a_host_of_another_name_is_never_retired(self) -> None:
        self.start("run", "--commit", COMMIT, breaks="always v0641-s05-02")
        home = self.one_home()
        file = home / ".agentspace" / "hosts.json"
        file.write_text(json.dumps({"hosts": [{"project": "swimcoach", "instance_id": "i-0123456789abcdef0"}]}))
        code, said = self.start("retire", "--home", str(home))
        self.assertEqual(code, 1)
        self.assertIn("swimcoach is no host of this program, and was left alone", said)
        self.assertEqual(json.loads(file.read_text())["hosts"][0]["project"], "swimcoach")

    def test_a_second_run_at_the_same_time_is_refused_and_touches_nothing(self) -> None:
        with open(self.work / "retires-together.lock", "a+b") as held:
            fcntl.flock(held, fcntl.LOCK_EX)
            code, said = self.start("run", "--commit", COMMIT)
        self.assertEqual((code, (self.work / "t").exists()), (2, False), said)

    def test_a_home_that_is_not_its_own_and_an_ssh_configuration_without_the_line_are_refused(self) -> None:
        self.assertEqual(self.start("retire", "--home", str(self.home))[0], 2)
        (self.home / ".ssh" / "config").write_text("Host x\n")
        self.assertEqual(self.start("run", "--commit", COMMIT)[0], 2)
        self.assertFalse((self.work / "t").exists())


if __name__ == "__main__":
    unittest.main()
