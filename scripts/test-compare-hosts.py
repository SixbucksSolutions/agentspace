#!/usr/bin/env python3
"""The tests of the comparison of two new hosts, scripts/live/compare-hosts* (#0651).

    python3 -I scripts/test-compare-hosts.py
    python3 -I scripts/test-compare-hosts.py <test> ...    Runs those tests, by name

RFC 2119 keywords; the capitals are load-bearing. Linux alone. No test MAY reach a host, AWS or a network: a stand-in
plays new-host-times.py and secret-places.py, and the collectors are given made-up trees and canned answers. Every path
is below one throwaway folder per test, under TMPDIR when that is not under /tmp, else under the checkout's target
folder; HOME and USERPROFILE are in it. No test ends a process: each stand-in ends by itself within seconds.

COMPARE_HOSTS_TEST_PROGRAMS names another folder of the programs, to show that a test fails on a loosened copy.
"""

import contextlib
import copy
import hashlib
import importlib.util
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
LIVE = os.environ.get("COMPARE_HOSTS_TEST_PROGRAMS") or os.path.join(HERE, "live")
PYTHON = "/usr/bin/python3"
PROGRAM = os.path.join(LIVE, "compare-hosts.py")
WINDOWS_SCRIPT = os.path.join(LIVE, "compare-hosts-windows.ps1")
PWSH = shutil.which("pwsh")
ARM = ("v0651-arm-01a", "v0651-arm-01b")


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


compare = load("compare_hosts", PROGRAM)
linux = load("compare_hosts_linux", os.path.join(LIVE, "compare-hosts-linux.py"))
fleet = load("windows_fleet", os.path.join(HERE, "live", "windows-fleet.py"))


def made_up(system="linux/arm64"):
    """A document with two things in every section of the system."""
    sections = {}
    for name in compare.SECTIONS[system.split("/")[0]]:
        rows = []
        for thing in ("one", "two"):
            fields = {"value": f"{name} {thing}"}
            if name in compare.VERSIONED:
                fields["version"] = "1^2^3"
            rows.append([fields, f"thing {thing}"])
        sections[name] = [rows, ""]
    return {"system": system, "sections": sections}


def text_of(document):
    sections = [[rows, reason, name] for name, (rows, reason) in document["sections"].items()]
    return json.dumps({"format": "1", "system": document["system"], "sections": sections, "end": "end"})


def fields_of(document, section, key):
    return next(fields for fields, name in document["sections"][section][0] if name == key)


def entry(**members):
    return {"section": "files", "pattern": "^/etc/zq-a$", "fields": ["sha256"], "systems": ["linux/arm64"],
            "reason": "It differs by nature.", **members}


class Case(unittest.TestCase):
    def setUp(self):
        base = os.environ.get("TMPDIR", "")
        if not base or os.path.realpath(base).startswith("/tmp"):
            base = os.path.join(REPO, "target")
        os.makedirs(base, exist_ok=True)
        self.dir = tempfile.mkdtemp(prefix="compare-hosts-", dir=base)
        self.addCleanup(self.remove)
        self.env = {"PATH": "/usr/local/bin:/usr/bin:/bin:/snap/bin", "HOME": self.path("home"),
                    "USERPROFILE": self.path("home"), "STANDIN": self.dir, "LANG": "C.UTF-8",
                    "POWERSHELL_TELEMETRY_OPTOUT": "1", "POWERSHELL_UPDATECHECK": "Off"}
        os.makedirs(self.path("home"))

    def remove(self):
        """The test's own folder, after the modes that a test took away are given back."""
        for folder, folders, files in os.walk(self.dir):
            for name in folders + files:
                path = os.path.join(folder, name)
                if not os.path.islink(path):
                    os.chmod(path, 0o700)
        shutil.rmtree(self.dir)

    def path(self, *parts):
        return os.path.join(self.dir, *parts)

    def put(self, name, text, mode=None):
        path = self.path(name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        if mode is not None:
            os.chmod(path, mode)
        return path

    def run_it(self, *args, env=None):
        done = subprocess.run([PYTHON, "-I", PROGRAM, *args], capture_output=True, text=True, timeout=120,
                              env={**self.env, **(env or {})}, cwd=self.dir)
        self.assertEqual(done.stderr, "", "The program wrote to stderr")
        return done.returncode, done.stdout.splitlines()

    def compare_two(self, one, two, *differences):
        """The exit code and the lines of a comparison of two documents. `differences` replaces the shipped list's."""
        args = ["compare", self.put("a.json", text_of(one)), self.put("b.json", text_of(two))]
        if differences:
            listed = list(differences[0])
            args += ["--differences", self.put("list.json", json.dumps({"differences": listed}))]
        return self.run_it(*args)

    def faults(self, lines):
        return [line for line in lines if line.startswith("Fault:")]


class Comparing(Case):
    def test_no_difference(self):
        for system in compare.SYSTEMS:
            code, lines = self.compare_two(made_up(system), made_up(system))
            self.assertEqual(code, 0, lines[-1])
            count = 2 * len(compare.SECTIONS[system.split("/")[0]])
            self.assertEqual(lines[-1], f"Verdict: the same. {count} things compared, 0 differences on the list, "
                                        "0 versions moved.")

    def test_a_planted_difference_in_every_section_is_found(self):
        for system in ("linux/amd64", "windows/amd64"):
            for name in compare.SECTIONS[system.split("/")[0]]:
                for plant, wanted in (("change", f"Fault: {name} thing one: value differs"),
                                      ("remove", f"Fault: {name} thing one: only on the first"),
                                      ("add", f"Fault: {name} thing new: only on the second")):
                    with self.subTest(system=system, section=name, plant=plant):
                        one, two = made_up(system), made_up(system)
                        if plant == "change":
                            fields_of(two, name, "thing one")["value"] = "planted"
                        elif plant == "remove":
                            del two["sections"][name][0][0]
                        else:
                            two["sections"][name][0].append([{"value": "planted"}, "thing new"])
                        code, lines = self.compare_two(one, two)
                        self.assertEqual(code, 1, lines[-1])
                        self.assertEqual(len(self.faults(lines)), 1, self.faults(lines))
                        self.assertTrue(self.faults(lines)[0].startswith(wanted), self.faults(lines))
                        self.assertEqual(lines[-1], "Verdict: NOT THE SAME: 1 faults.")

    def test_a_field_on_one_side_alone_is_a_difference(self):
        one, two = made_up(), made_up()
        fields_of(two, "files", "thing one")["state"] = "unreadable"
        code, lines = self.compare_two(one, two)
        self.assertEqual(code, 1)
        self.assertEqual(self.faults(lines), ["Fault: files thing one: state differs, none -> unreadable"])

    def test_unreadable_on_both_is_told_and_not_counted(self):
        one = made_up()
        fields_of(one, "files", "thing one")["state"] = "unreadable"
        code, lines = self.compare_two(one, copy.deepcopy(one))
        self.assertEqual(code, 0)
        self.assertIn("Not compared, unreadable on both: files thing one", lines)
        self.assertIn(f" {2 * len(compare.SECTIONS['linux']) - 1} things compared", lines[-1])

    def test_a_listed_difference_passes_and_outside_its_permission_fails(self):
        def documents(**change):
            one, two = made_up(), made_up()
            for document in (one, two):
                document["sections"]["files"][0].append([{"sha256": "a" * 64, "mode": "0644"}, "/etc/zq-a"])
            fields_of(two, "files", "/etc/zq-a").update(change)
            return one, two

        code, lines = self.compare_two(*documents(sha256="b" * 64), [entry()])
        self.assertEqual(code, 0, lines)
        self.assertIn(" 1 differences on the list", lines[-1])
        code, lines = self.compare_two(*documents(mode="0600"), [entry()])
        self.assertEqual(code, 1)
        self.assertEqual(self.faults(lines), ["Fault: files /etc/zq-a: mode differs, 0644 -> 0600"])
        for members in ({"systems": ["linux/amd64"]}, {"section": "cron"}, {"pattern": "^/etc/zq-b$"},
                        {"fields": ["presence"]}):
            with self.subTest(members=members):
                self.assertEqual(self.compare_two(*documents(sha256="b" * 64), [entry(**members)])[0], 1)
        one, two = documents()
        two["sections"]["files"][0].pop()
        self.assertEqual(self.compare_two(one, two, [entry()])[0], 1, "A value's permission let a thing be missing")
        self.assertEqual(self.compare_two(one, two, [entry(fields=["presence"])])[0], 0)

    def test_an_unused_entry_is_told_and_is_no_fault(self):
        code, lines = self.compare_two(made_up(), made_up(), [entry()])
        self.assertEqual(code, 0)
        self.assertIn("Unused entry on the list: files ^/etc/zq-a$ sha256", lines)

    def test_cut_missing_failed_and_empty_are_not_the_same(self):
        whole = made_up()
        cases = {}
        missing = made_up()
        del missing["sections"]["sshd"]
        cases["a section missing on one side"] = (whole, missing, "Section sshd could not be compared, on the second")
        empty = made_up()
        empty["sections"]["sshd"] = [[], ""]
        cases["two empty sections"] = (empty, copy.deepcopy(empty), "Section sshd could not be compared, on the first")
        failed = made_up()
        failed["sections"]["sshd"] = [[], "It failed"]
        cases["two failed sections"] = (failed, copy.deepcopy(failed), "Section sshd could not be compared, on the first")
        half = made_up()
        half["sections"]["sshd"][1] = "It ran out of time"
        cases["a section with rows that failed"] = (whole, half, "Section sshd could not be compared, on the second")
        for name, (one, two, wanted) in cases.items():
            with self.subTest(name):
                code, lines = self.compare_two(one, two)
                self.assertEqual(code, 2, lines)
                self.assertTrue(any(line.startswith(wanted) for line in lines), lines)
                self.assertTrue(lines[-1].startswith("Verdict: NOT COMPARED:"), lines[-1])
        text = text_of(whole)
        good = self.put("good.json", text)
        for name, broken in (("cut", text[:len(text) // 2]), ("no end", text.replace('"end": "end"', '"end": "no"')),
                             ("nothing", ""), ("another thing", "[1]")):
            with self.subTest(name):
                code, lines = self.run_it("compare", good, self.put("broken.json", broken))
                self.assertEqual(code, 2)
                self.assertIn("is cut off or is not a collected document", lines[0])

    def test_two_systems_are_refused(self):
        code, lines = self.compare_two(made_up("linux/arm64"), made_up("linux/amd64"))
        self.assertEqual(code, 2)
        self.assertEqual(lines, ["Refused: The two documents are of two systems, linux/arm64 and linux/amd64"])


class Versions(Case):
    def documents(self):
        one, two = made_up(), made_up()
        for document, version in ((one, "3^0^1"), (two, "3^0^2")):
            document["sections"]["packages"][0].append([{"version": version, "status": "ii"}, "openssl"])
            document["sections"]["packages"][0].append([{"version": version, "status": "ii"}, "ca-certificates"])
            document["sections"]["files"][0] += [
                [{"sha256": version, "mode": "0644", "pkg": "packages:openssl"}, "/etc/ssl/openssl.cnf"],
                [{"sha256": version, "mode": "0644"}, "/etc/ssl/certs/ca-certificates.crt"]]
        two["sections"]["files"][0].append([{"sha256": "new", "pkg": "packages:openssl"}, "/etc/ssl/new.cnf"])
        return one, two

    def test_a_moved_version_is_one_line_and_its_files_follow_it(self):
        code, lines = self.compare_two(*self.documents())
        self.assertEqual(code, 0, lines)
        moved = [line for line in lines if line.startswith("Moved between the two installs:")]
        self.assertEqual(moved, [
            "Moved between the two installs: ca-certificates 3.0.1 -> 3.0.2 (with it, 1 things of its own differ)",
            "Moved between the two installs: openssl 3.0.1 -> 3.0.2 (with it, 2 things of its own differ)"])
        self.assertFalse(any("openssl.cnf" in line or "new.cnf" in line for line in lines), lines)
        self.assertTrue(lines[-1].endswith("2 versions moved."), lines[-1])

    def test_an_owner_or_a_mode_does_not_follow_a_moved_version(self):
        one, two = self.documents()
        fields_of(two, "files", "/etc/ssl/openssl.cnf")["mode"] = "0666"
        code, lines = self.compare_two(one, two)
        self.assertEqual(code, 1)
        self.assertEqual(self.faults(lines), ["Fault: files /etc/ssl/openssl.cnf: mode differs, 0644 -> 0666"])

    def test_the_files_of_a_package_that_did_not_move_are_faults(self):
        one, two = self.documents()
        fields_of(two, "packages", "openssl")["version"] = "3^0^1"
        code, lines = self.compare_two(one, two)
        self.assertEqual(code, 1)
        self.assertEqual(len(self.faults(lines)), 2, lines)

    def test_a_package_on_one_side_alone_is_a_fault(self):
        one, two = made_up(), made_up()
        two["sections"]["packages"][0].append([{"version": "1", "status": "ii"}, "extra"])
        code, lines = self.compare_two(one, two)
        self.assertEqual((code, self.faults(lines)), (1, ["Fault: packages extra: only on the second"]))

    def test_a_kernel_that_moved_is_moved_and_one_more_kernel_is_a_fault(self):
        def with_kernels(*releases):
            document = made_up()
            for release in releases:
                document["sections"]["packages"][0].append(
                    [{"version": f"{release}^1", "status": "ii"}, f"linux-image-{release}-aws".replace(".", "^")])
                document["sections"]["marks"][0].append([{"mark": "auto"}, f"linux-image-{release}-aws"])
            return document

        code, lines = self.compare_two(with_kernels("7.0.0-1021"), with_kernels("7.0.0-1022"))
        self.assertEqual(code, 0, lines)
        self.assertTrue(any(line.startswith("Moved between the two installs: linux-image-<v>-aws ") for line in lines))
        code, lines = self.compare_two(with_kernels("7.0.0-1021", "7.0.0-1022"), with_kernels("7.0.0-1022"))
        self.assertEqual(code, 1, lines)
        self.assertIn("Fault: packages linux-image-<v>-aws: count differs, 2 -> 1", lines)

    def test_equal_keys_are_numbered_and_compared(self):
        one, two = made_up(), made_up()
        for document, second in ((one, "b"), (two, "c")):
            document["sections"]["files"][0] += [[{"value": "a"}, "/x/<uuid>"], [{"value": second}, "/x/<uuid>"]]
        code, lines = self.compare_two(one, two)
        self.assertEqual((code, self.faults(lines)), (1, ["Fault: files /x/<uuid> #2: value differs, b -> c"]))


class Masked(Case):
    def test_a_masked_document_still_parses_and_hides_no_moved_version(self):
        def document(version):
            made = made_up()
            made["sections"]["packages"][0].append([{"version": linux.plain(version)}, "passwd"])
            made["sections"]["files"][0] += [
                [{"mode": "0644", "value": "password: hunter2"}, "/etc/pam.d/common-password"],
                [{"value": "token="}, "/etc/a secret"],
                [{"value": "123456789012 10.1.2.3 api_key='x' 01234567-89ab-cdef-0123-456789abcdef"}, "/etc/token"],
                [{"value": 'secret": "s', "sha256": "0" * 64}, "C:\\token=\\x"]]
            made["sections"]["sshd"][0].append([{"value": "no"}, "passwordauthentication"])
            return made

        first, second = (text_of(document(v)) for v in ("2.47.1.1", "2.47.1.2"))
        masked = [fleet.mask(first), fleet.mask(second)]
        self.assertNotIn("10.1.2.3", masked[0], "The mask did not run")
        self.assertNotIn("hunter2", masked[0])
        for one in masked:
            json.loads(one)
        a, b = self.put("a.json", masked[0]), self.put("b.json", masked[1])
        code, lines = self.run_it("compare", a, a)
        self.assertEqual(code, 0, lines)
        code, lines = self.run_it("compare", a, b)
        self.assertEqual(code, 0, lines)
        self.assertIn("Moved between the two installs: passwd 2.47.1.1 -> 2.47.1.2", lines)

    def test_a_version_with_a_long_number_is_kept_from_the_mask(self):
        kept = linux.plain("1.2.3.4-202312151200123456")
        self.assertEqual(fleet.mask(json.dumps([kept])), json.dumps([kept]))
        self.assertEqual(compare.shown(kept), "1.2.3.4-202312151200123456")


class Lists(Case):
    def test_the_shipped_list_loads_and_each_entry_has_a_reason(self):
        lists = compare.read_lists(compare.LISTS)
        for member, entries in lists.items():
            self.assertTrue(entries, member)
            for one in entries:
                self.assertIn(" ", one["reason"], one)

    def test_each_refusal_of_a_list(self):
        def without(name):
            made = entry()
            del made[name]
            return made

        good = {"pattern": "^/etc/zq$", "systems": ["linux/arm64"], "reason": "It says why."}
        cases = [({"differences": [without("reason")]}, "has no reason"),
                 ({"differences": [entry(reason="")]}, "has no reason in a sentence"),
                 ({"differences": [entry(reason="word")]}, "has no reason in a sentence"),
                 ({"differences": [entry(extra=1)]}, "has an unknown member: extra"),
                 ({"others": []}, "has an unknown member: others"),
                 ({"differences": [entry(pattern="^.*$")]}, "matches everything"),
                 ({"differences": [entry(pattern="^/.*$")]}, "matches everything"),
                 ({"differences": [entry(pattern="^(?:x|.+)$")]}, "matches everything"),
                 ({"unhashed": [{**good, "pattern": "^.+$"}]}, "matches everything"),
                 ({"timed": [good]}, "has no line"),
                 ({"timed": [{**good, "line": "^.*$"}]}, "takes every line"),
                 ({"timed": [{**good, "line": "# at .+$"}]}, "has a line that is not anchored"),
                 ({"timed": [{**good, "line": "^# at .+$", "systems": ["windows/amd64"]}]}, "is for Linux alone"),
                 ({"differences": [entry(pattern="/etc/zq")]}, "not anchored"),
                 ({"differences": [entry(pattern="^/etc/zq\\$")]}, "not anchored"),
                 ({"differences": [entry(pattern="^($")]}, "does not read"),
                 ({"differences": [entry(systems=["linux"])]}, "names no known system"),
                 ({"differences": [entry(systems=[])]}, "names no known system"),
                 ({"differences": [entry(section="registry")]}, "names no section"),
                 ({"differences": [entry(fields=[])]}, "names no fields"),
                 ({"differences": [without("fields")]}, "has no fields"),
                 ({"differences": ["x"]}, "is no object"),
                 ({"differences": {}}, "is no list"),
                 ({"renamed": [{**good, "section": "packages"}]}, "has no group v"),
                 ({"generated": [{**good, "package": "openssl"}]}, "names no package"),
                 ({"trees": [{"path": "/etc", "systems": ["linux/arm64"], "reason": "It says why."}]}, "no full path"),
                 ([], "is no object")]
        document = self.put("a.json", text_of(made_up()))
        for number, (lists, wanted) in enumerate(cases):
            with self.subTest(number=number, wanted=wanted):
                path = self.put("list.json", json.dumps(lists))
                code, lines = self.run_it("compare", document, document, "--differences", path)
                self.assertEqual(code, 2, lines)
                self.assertTrue(lines[0].startswith("Refused:") and wanted in lines[0], lines)
        for path in (self.put("bad.json", "{"), self.path("none.json")):
            code, lines = self.run_it("compare", document, document, "--differences", path)
            self.assertEqual((code, lines[0][:8]), (2, "Refused:"))

    def test_the_shipped_list_excuses_what_differs_by_nature_and_no_more(self):
        def documents(key, field):
            one, two = made_up(), made_up()
            for document, value in ((one, "a"), (two, "b")):
                document["sections"]["files"][0].append([{field: value}, key])
            return one, two

        self.assertEqual(self.compare_two(*documents("/etc/machine-id", "sha256"))[0], 0)
        self.assertEqual(self.compare_two(*documents("/etc/machine-id", "mode"))[0], 1)
        self.assertEqual(self.compare_two(*documents("/etc/ssh/ssh_host_ed25519_key.pub", "sha256"))[0], 0)
        self.assertEqual(self.compare_two(*documents("/etc/ssh/sshd_config", "sha256"))[0], 1)


# ---- The transport and the look for secrets ---------------------------------------------------------------------------

TRANSPORT = r'''#!/usr/bin/python3 -I
import os, sys, time
folder = os.environ["STANDIN"]
project = sys.argv[2]


def path(name):
    return os.path.join(folder, name)


with open(path("transport-" + project + ".args"), "w") as handle:
    handle.write("\n".join(sys.argv[1:]))
with open(path("script-" + project), "w") as handle:
    handle.write(sys.stdin.read())
other = project[:-1] + ("b" if project.endswith("a") else "a")
if os.path.exists(path("together")):
    end = time.monotonic() + 20
    while not os.path.exists(path("transport-" + other + ".args")):
        if time.monotonic() > end:
            sys.exit(9)
        time.sleep(0.02)
answer = path("answer-" + project)
if os.path.exists(answer):
    sys.stdout.write(open(answer).read())
code = path("code-" + project)
sys.exit(int(open(code).read()) if os.path.exists(code) else 0)
'''

SECRETS = r'''#!/usr/bin/python3 -I
import os, sys
folder = os.environ["STANDIN"]
command = sys.argv[1]
project = sys.argv[2] if command == "look" else os.path.basename(sys.argv[2])[:-len("-secrets.json")]
with open(os.path.join(folder, "secrets.log"), "a") as handle:
    handle.write(command + " " + project + "\n")
if command == "look":
    open(sys.argv[sys.argv.index("--out") + 1], "x").write("{}")
code = os.path.join(folder, command + "-" + project)
code = int(open(code).read()) if os.path.exists(code) else 0
print("Stand-in " + command + " of " + project + ": " + str(code))
sys.exit(code)
'''


class Reaching(Case):
    def setUp(self):
        super().setUp()
        self.env["COMPARE_HOSTS_TRANSPORT"] = self.put("transport.py", TRANSPORT, 0o700)
        self.env["COMPARE_HOSTS_SECRETS"] = self.put("secrets.py", SECRETS, 0o700)

    def answer(self, project, document=None, raw=None, code=None):
        if raw is None:
            raw = "Some words of the transport\nCOMPARE-HOSTS " + text_of(document or made_up()) + "\r\n"
        self.put("answer-" + project, raw)
        if code is not None:
            self.put("code-" + project, str(code))

    def looks(self):
        """The files that the looks for secrets wrote, by name."""
        return sorted(name for _, _, names in os.walk(self.path("out")) for name in names if name.endswith("-secrets.json"))

    def read(self, name):
        with open(self.path(name), encoding="utf-8") as handle:
            return handle.read()

    def test_a_spool_that_is_named_is_passed_on(self):
        self.answer(ARM[0])
        code, lines = self.run_it("collect", ARM[0], "--system", "linux/arm64", "--out", self.path("a.json"), "--spool", "/x")
        self.assertEqual(code, 0, lines)
        self.assertEqual(self.read(f"transport-{ARM[0]}.args").split("\n")[-2:], ["--spool", "/x"])

    def test_collect_writes_the_document_and_sends_the_collector(self):
        self.answer(ARM[0])
        code, lines = self.run_it("collect", ARM[0], "--system", "linux/arm64", "--out", self.path("a.json"), "--timeout", "7")
        self.assertEqual(code, 0, lines)
        self.assertEqual(json.loads(self.read("a.json")), json.loads(text_of(made_up())))
        self.assertEqual(self.read(f"transport-{ARM[0]}.args").split("\n"), ["script", ARM[0], "--timeout", "7"])
        script = self.read("script-" + ARM[0])
        self.assertEqual(subprocess.run(["/bin/bash", "-n"], input=script, text=True, capture_output=True).returncode, 0)
        self.assertIn('sudo -n python3 -I - "$PATH" "$login"', script)
        source = script.split("<<'COMPARE_HOSTS_END'\n", 1)[1].rsplit("COMPARE_HOSTS_END\n", 1)[0]
        sent = {"__name__": "sent"}
        exec(compile(source, "sent", "exec"), sent)
        self.assertEqual(sent["LISTS"]["project"], ARM[0])
        self.assertIn("/home/ubuntu/.rustup/toolchains", [t["path"] for t in sent["LISTS"]["trees"]])
        self.assertFalse(any(t["path"].startswith("C:") for t in sent["LISTS"]["trees"]))
        self.assertTrue(sent["LISTS"]["unhashed"])

    def test_what_the_transport_gives_is_refused_when_it_is_not_a_whole_document(self):
        whole = "COMPARE-HOSTS " + text_of(made_up()) + "\n"
        cases = {"the transport failed": {"raw": whole, "code": 3}, "no document": {"raw": "nothing here\n"},
                 "cut": {"raw": whole[:200]}, "two documents": {"raw": whole + whole},
                 "another system": {"document": made_up("linux/amd64")}, "no answer": {"raw": ""}}
        for name, answer in cases.items():
            with self.subTest(name):
                with contextlib.suppress(FileNotFoundError):
                    os.remove(self.path("code-" + ARM[0]))
                self.answer(ARM[0], **answer)
                code, lines = self.run_it("collect", ARM[0], "--system", "linux/arm64", "--out", self.path("a.json"))
                self.assertEqual(code, 2, lines)
                self.assertTrue(lines[0].startswith("Refused:"), lines)
                self.assertFalse(os.path.exists(self.path("a.json")), "A broken document was written")

    def test_a_cut_answer_says_so(self):
        self.answer(ARM[0], raw="x" * compare.CUT_AT)
        code, lines = self.run_it("collect", ARM[0], "--system", "linux/arm64", "--out", self.path("a.json"))
        self.assertEqual(code, 2)
        self.assertIn("the answer was cut", lines[0])

    def test_names_and_systems_that_are_refused_reach_no_host(self):
        out = ["--out", self.path("out")]
        cases = [["collect", "agentspace", "--system", "linux/arm64", *out],
                 ["collect", "v0651-arm-01", "--system", "linux/arm64", *out],
                 ["collect", "v0651-arm-01a-x", "--system", "linux/arm64", *out],
                 ["collect", ARM[0], "--system", "linux/amd64", *out],
                 ["collect", ARM[0], "--system", "linux/riscv", *out],
                 ["collect", ARM[0], *out],
                 ["pair", ARM[0], "xpired", *out],
                 ["pair", ARM[0], "v0651-amd-01b", *out],
                 ["pair", ARM[0], ARM[0], *out],
                 ["pair", ARM[0], *out],
                 ["compare", "one"],
                 ["nothing"]]
        for args in cases:
            with self.subTest(args=args[:3]):
                code, lines = self.run_it(*args)
                self.assertEqual(code, 2, lines)
                self.assertTrue(lines[0].startswith("Refused:"), lines)
        self.assertFalse([n for n in os.listdir(self.dir) if n.startswith(("transport-", "script-"))])
        self.assertFalse(os.path.exists(self.path("secrets.log")))

    def test_pair_collects_both_at_once_compares_and_looks_for_secrets(self):
        self.put("together", "")
        for project in ARM:
            self.answer(project)
        code, lines = self.run_it("pair", *ARM, "--out", self.path("out"))
        self.assertEqual(code, 0, lines)
        self.assertTrue(any(line.startswith("Verdict: the same.") for line in lines), lines)
        self.assertEqual(sorted(self.read("secrets.log").splitlines()),
                         sorted(f"{c} {p}" for c in ("look", "judge") for p in ARM))
        self.assertTrue(os.path.exists(self.path("out", ARM[0] + ".json")))
        self.assertEqual(self.looks(), [f"{project}-secrets.json" for project in ARM])
        self.assertEqual(self.run_it("pair", *ARM, "--out", self.path("out"))[0], 0, "A second run met the first one's file")
        self.assertEqual(len(self.looks()), 4)

    def test_pair_exits_with_the_worst(self):
        other = made_up()
        fields_of(other, "files", "thing one")["value"] = "planted"
        cases = [({}, {}, 0), ({"judge-" + ARM[1]: 1}, {}, 1), ({"look-" + ARM[0]: 2}, {}, 2),
                 ({"judge-" + ARM[0]: 77}, {}, 2), ({}, {ARM[1]: other}, 1), ({"judge-" + ARM[0]: 2}, {ARM[1]: other}, 2)]
        for number, (codes, documents, wanted) in enumerate(cases):
            with self.subTest(number=number):
                for name in os.listdir(self.dir):
                    if name.startswith(("judge-", "look-")):
                        os.remove(self.path(name))
                for name, value in codes.items():
                    self.put(name, str(value))
                for project in ARM:
                    self.answer(project, documents.get(project))
                code, lines = self.run_it("pair", *ARM, "--out", self.path("out"))
                self.assertEqual(code, wanted, lines)

    def test_pair_with_a_host_that_gives_nothing_still_looks_and_compares_nothing(self):
        self.answer(ARM[0])
        self.answer(ARM[1], raw="", code=1)
        code, lines = self.run_it("pair", *ARM, "--out", self.path("out"))
        self.assertEqual(code, 2)
        self.assertFalse(any(line.startswith("Verdict:") for line in lines), lines)
        self.assertEqual(len(self.read("secrets.log").splitlines()), 4)


# ---- The Linux collector ----------------------------------------------------------------------------------------------

class Canned(linux.Host):
    """A host whose programs answer from a table of the program's name and its arguments."""

    def __init__(self, *args, answers, **kwargs):
        super().__init__(*args, **kwargs)
        self.answers = answers

    def run(self, argv, ok=(0,)):
        line = " ".join([os.path.basename(argv[0]), *argv[1:]])
        for start, text in self.answers.items():
            if line.startswith(start):
                return text
        raise linux.Failed(f"There is no {os.path.basename(argv[0])}")


class Collector(Case):
    def tree(self, name, host="ip-10-0-1-2", project=ARM[0], instance="i-0123456789abcdef0"):
        top = name
        self.put(f"{top}/etc/hostname", host + "\n", 0o640)
        self.put(f"{top}/etc/agentspace/who", f"{project} {host}.us-east-2.compute.internal 10.0.1.2 {instance}\n"
                 if host == "ip-10-0-1-2" else f"{project} {host}.us-east-2.compute.internal 10.0.3.4 {instance}\n")
        self.put(f"{top}/etc/shadow", "made-up")
        self.put(f"{top}/etc/closed", "made-up", 0o000)
        self.put(f"{top}/etc/openssl.cnf", "made-up")
        self.put(f"{top}/home/ubuntu/.cache/big", "made-up")
        self.put(f"{top}/var/lib/dpkg/info/openssl.list", "/etc/openssl.cnf\n/usr/share/x\n")
        os.symlink("/usr/share/zoneinfo/Etc/UTC", self.path(top, "etc", "localtime"))
        os.mkfifo(self.path(top, "etc", "pipe"))
        return self.path(top)

    LISTED = {"unhashed": [{"pattern": "^/etc/shadow$"}], "trees": [{"path": "/home/ubuntu/.cache"}]}

    def walk(self, top, host, project):
        made = linux.Host({**self.LISTED, "project": project}, top=top, name=host)
        return dict(linux.files(made))

    def test_the_walk(self):
        rows = self.walk(self.tree("one"), "ip-10-0-1-2", ARM[0])
        self.assertEqual(rows["/etc/hostname"]["sha256"], hashlib.sha256(b"<host>\n").hexdigest())
        self.assertEqual(rows["/etc/agentspace/who"]["sha256"],
                         hashlib.sha256(b"<project> <host> <host> <instance>\n").hexdigest())
        self.assertEqual((rows["/etc/shadow"]["type"], rows["/etc/shadow"]["size"]), ("file", "7"))
        self.assertNotIn("sha256", rows["/etc/shadow"])
        self.assertEqual(rows["/etc/closed"]["state"], "unreadable")
        self.assertEqual(rows["/etc/openssl.cnf"]["pkg"], "packages:openssl")
        self.assertEqual(rows["/etc/localtime"]["type"], "link")
        self.assertEqual(rows["/etc/pipe"]["type"], "other")
        self.assertEqual(rows["/home/ubuntu/.cache"]["inside"], "not walked")
        self.assertNotIn("/home/ubuntu/.cache/big", rows)
        self.assertEqual(rows["/etc/hostname"]["mode"], "0640")

    def test_two_hosts_that_differ_by_their_own_names_give_the_same_files(self):
        one = self.walk(self.tree("one"), "ip-10-0-1-2", ARM[0])
        two = self.walk(self.tree("two", "ip-10-0-3-4", ARM[1], "i-0fedcba9876543210"), "ip-10-0-3-4", ARM[1])
        self.assertEqual(one, two)

    def test_a_line_that_holds_a_time_is_left_out_and_every_other_line_counts(self):
        shipped = [t for t in compare.read_lists(compare.LISTS)["timed"] if "sudoers" in t["pattern"]]
        self.assertEqual(len(shipped), 1)
        head = "# Created by cloud-init v. 26.2-0ubuntu1~26.04.3 on Mon, 28 Dec 2026 22:0%d:53 +0000\n"
        rule = "\n# User rules for ubuntu\nubuntu ALL=(ALL) NOPASSWD:ALL\n"
        texts = {"one": head % 1 + rule, "later": head % 2 + rule, "more": head % 1 + rule + "x ALL=(ALL) NOPASSWD:ALL\n",
                 "hidden": (head % 1).rstrip() + "; x ALL=(ALL) NOPASSWD:ALL\n" + rule}
        hashes = {}
        for name, text in texts.items():
            self.put(f"{name}/etc/sudoers.d/90-cloud-init-users", text)
            made = linux.Host({"timed": shipped}, top=self.path(name), name="x")
            hashes[name] = dict(linux.files(made))["/etc/sudoers.d/90-cloud-init-users"]["sha256"]
        self.assertEqual(hashes["one"], hashes["later"])
        self.assertEqual(len({hashes[n] for n in ("one", "more", "hidden")}), 3)

    def test_a_tree_that_is_too_large_fails_the_section(self):
        top = self.tree("one")
        before, linux.MOST_ENTRIES = linux.MOST_ENTRIES, 3
        try:
            with self.assertRaises(linux.Failed):
                linux.files(linux.Host({}, top=top, name="x"))
        finally:
            linux.MOST_ENTRIES = before

    def test_the_tools(self):
        home = "made/home/ubuntu"
        self.put(f"{home}/.local/share/fnm/node-versions/v24.1.0/installation/lib/node_modules/@openai/codex/package.json",
                 '{"version": "0.9.1"}')
        os.makedirs(self.path(home, ".local/share/fnm/aliases"))
        os.symlink("/home/ubuntu/.local/share/fnm/node-versions/v24.1.0/installation",
                   self.path(home, ".local/share/fnm/aliases/default"))
        os.makedirs(self.path(home, ".local/bin"))
        os.symlink("/home/ubuntu/.local/share/claude/versions/2.0.5", self.path(home, ".local/bin/claude"))
        toolchain = f"{home}/.rustup/toolchains/stable-aarch64-unknown-linux-gnu/lib/rustlib"
        self.put(f"{toolchain}/multirust-channel-manifest.toml",
                 '[pkg.cargo]\nversion = "0"\n[pkg.rustc]\nversion = "1.90.0 (abc 2026-01-01)"\n')
        self.put(f"{toolchain}/components", "rustc-aarch64-unknown-linux-gnu\nclippy-preview-aarch64-unknown-linux-gnu\n")
        rows = dict(linux.tools(linux.Host({}, top=self.path("made"), name="x")))
        self.assertEqual(rows["node"], {"version": "24^1^0"})
        self.assertEqual(rows["node versions kept"], {"count": "1"})
        self.assertEqual(rows["npm @openai/codex"], {"version": "0^9^1"})
        self.assertEqual(rows["claude"], {"version": "2^0^5"})
        self.assertEqual(rows["rust stable"], {"version": "1^90^0 (abc 2026-01-01)"})
        self.assertEqual(rows["rust stable components"], {"list": "clippy-preview rustc"})

    def test_a_tool_is_asked_its_version_and_one_that_fails_is_unreadable(self):
        self.put("made/home/ubuntu/.local/bin/uv", "")
        made = Canned({}, top=self.path("made"), name="x", answers={"uv --version": "uv 0.9.2\n"})
        self.assertEqual(dict(linux.tools(made))["uv"], {"version": "uv 0^9^2"})
        made.answers = {}
        self.assertEqual(dict(linux.tools(made))["uv"], {"state": "unreadable"})

    def test_packages_marks_services_and_settings(self):
        self.put("made/var/lib/apt/extended_states", "Package: libx\nArchitecture: arm64\nAuto-Installed: 1\n\n")
        self.put("made/etc/passwd", "ubuntu:x:1000:1000:Ubuntu:/home/ubuntu:/bin/bash\n")
        self.put("made/etc/group", "sudo:x:27:ubuntu,agent\n")
        self.put("made/etc/sysctl.d/60-x.conf", "# a note\nvm.swappiness = 10\n")
        self.put("made/proc/sys/vm/swappiness", "10\n")
        self.put("made/proc/swaps", "Filename Type Size Used Priority\n/swapfile file 2097148 5 -2\n")
        self.put("made/etc/fstab", "LABEL=root / ext4 defaults 0 1\n")
        self.put("made/etc/apt/sources.list.d/x.list", "deb https://user:pw@example.invalid/ stable main\n# no\n")
        self.put("made/etc/cron.d/x", "1 * * * * root true\n")
        answers = {
            "dpkg-query -W -f ${binary:Package}\t${Version}": "libx:arm64\t1.0\tii \nbash\t5.2\tii \n",
            "dpkg-query -W -f ${binary:Package}\t${Package}": "libx:arm64\tlibx\tarm64\tii \nbash\tbash\tarm64\tii \n",
            "systemctl list-unit-files": "a.service enabled enabled\nsnap-core-12.mount enabled enabled\n",
            "systemctl list-units --all": "a.service loaded active running A\nsession-3.scope loaded active x y\n",
            "systemctl list-units --plain": "a.service loaded active running A\nuser@1000.service loaded active running U\n",
            "systemctl list-timers": "Mon 2026-01-01 1h left - - b.timer b.service\n",
            "sshd -T": "port 22\nhostkey /a\nhostkey /b\n",
        }
        made = Canned({}, top=self.path("made"), name="x", answers=answers, paths=("/a:/x/fnm_multishells/1_2/bin", "/b"))
        self.assertEqual(linux.packages(made)[0], ("libx:arm64", {"version": "1^0", "status": "ii"}))
        self.assertEqual(linux.marks(made), [("libx:arm64", {"mark": "auto"}), ("bash", {"mark": "manual"})])
        self.assertEqual(linux.units(made), [("a.service", {"enabled": "enabled", "active": "active"}),
                                             ("snap-core-12.mount", {"enabled": "enabled", "active": "inactive",
                                                                     "pkg": "snaps:core"})])
        self.assertEqual(linux.running(made), [("a.service", {"running": "yes"})])
        self.assertEqual(linux.timers(made), [("b.timer", {"starts": "b.service"})])
        self.assertEqual(linux.sshd(made), [("hostkey", {"value": "/a; /b"}), ("port", {"value": "22"})])
        self.assertEqual(linux.users(made)[0][1]["shell"], "/bin/bash")
        self.assertEqual(linux.groups(made), [("sudo", {"gid": "27", "members": "agent,ubuntu"})])
        self.assertIn(("vm.swappiness", {"value": "10"}), linux.sysctl(made))
        self.assertEqual(linux.swap(made), [("on /swapfile", {"type": "file", "kib": "2097148", "priority": "-2"})])
        self.assertEqual(linux.fstab(made)[0][0], "/ from LABEL=root")
        self.assertEqual(linux.apt_sources(made),
                         [("/etc/apt/sources.list.d/x.list: deb https://<hidden>@example.invalid/ stable main",
                           {"line": "there"})])
        self.assertEqual(linux.path_rows(made), [("non-login", {"value": "/a:<multishell>"}), ("login", {"value": "/b"})])
        self.assertEqual(linux.cron(made), [("/etc/cron.d/x: 1 * * * * root true", {"there": "yes"})])
        self.assertEqual(linux.snaps(made), [("(none)", {"count": "0"})])

    def test_a_failed_section_says_so_and_holds_nothing_of_the_host(self):
        def fails(host):
            raise ValueError("what a file holds")

        def refused(host):
            raise linux.Failed("There is no such program")

        made = linux.Host({}, top=self.path("none"), name="x")
        document = linux.document(made, "linux/arm64", [("a", fails), ("b", refused), ("c", lambda host: []),
                                                        ("files", lambda host: host.read("/none"))])
        reasons = {name: (rows, reason) for rows, reason, name in document["sections"]}
        self.assertEqual(reasons["a"], ([], "ValueError"))
        self.assertEqual(reasons["b"], ([], "There is no such program"))
        self.assertEqual(reasons["c"], ([], "It found nothing"))
        self.assertTrue(reasons["files"][1].startswith("FileNotFoundError"))
        self.assertNotIn("what a file holds", json.dumps(document))

    def test_the_time_runs_out_and_a_program_past_it_is_ended(self):
        made = linux.Host({}, name="x")
        made.deadline = linux.time.monotonic() + 0.3
        with self.assertRaisesRegex(linux.Failed, "did not end in time"):
            made.run(["/usr/bin/sleep", "5"])
        document = linux.document(made, "linux/arm64", [("disk", linux.disk)])
        self.assertEqual(document["sections"][0][1], "The collection ran out of time")

    def test_a_collected_document_is_read_by_the_comparer(self):
        made = linux.Host({}, top=self.tree("one"), name="x")
        document = linux.document(made, "linux/arm64", [("files", linux.files)])
        system, sections = compare.parse(json.dumps(document), "it")
        self.assertIn("/etc/openssl.cnf", [key for key, _ in sections["files"][0]])


# ---- The Windows collector, as far as Linux can run it ----------------------------------------------------------------

@unittest.skipUnless(PWSH, "There is no pwsh here")
class Windows(Case):
    def pwsh(self, text):
        script = self.put("try.ps1", f"$ErrorActionPreference = 'Stop'\n. '{WINDOWS_SCRIPT}'\n{text}\n")
        done = subprocess.run([PWSH, "-NoProfile", "-NonInteractive", "-File", script], capture_output=True, text=True,
                              timeout=120, env=self.env, cwd=self.dir)
        self.assertEqual(done.returncode, 0, done.stderr[-2000:])
        return done.stdout.splitlines()

    def test_it_parses_and_its_names_are_no_alias(self):
        script = self.put("parse.ps1", "$t = $null; $e = $null\n"
                          "$parser = [System.Management.Automation.Language.Parser]\n"
                          f"[void]$parser::ParseFile('{WINDOWS_SCRIPT}', [ref]$t, [ref]$e)\n"
                          "exit $e.Count\n")
        check = os.path.join(HERE, "check-alias-names.ps1")
        for argv in ([script], [check, WINDOWS_SCRIPT]):
            done = subprocess.run([PWSH, "-NoProfile", "-File", *argv], capture_output=True, env=self.env, timeout=120)
            self.assertEqual(done.returncode, 0, argv)

    def test_names_and_versions(self):
        out = self.pwsh("""
Set-CompareNames 'EC2AMAZ-ABC123' @('10.0.1.2') 'S-1-5-21-111-222-333' 'v0651-win-01a'
ConvertTo-CompareName 'EC2AMAZ-ABC123\\agent S-1-5-21-111-222-333-1001 10.0.1.2 10.0.1.23 ip-10-0-1-2 V0651-WIN-01A'
ConvertTo-CompareName 'i-0123456789abcdef0'
ConvertTo-ComparePlain '10.0.26100.1 202312151200'""")
        self.assertEqual(out[0], "<host>\\agent <machine>-1001 <host> 10.0.1.23 <host> <project>")
        self.assertEqual(out[1], "<instance>")
        self.assertEqual(compare.shown(out[2]), "10.0.26100.1 202312151200")
        self.assertEqual(out[2], linux.plain("10.0.26100.1 202312151200"))

    def test_the_files(self):
        self.put("tree/one/EC2AMAZ-ABC123.txt", "made-up of EC2AMAZ-ABC123\n")
        self.put("tree/one/.claude.json", "made-up")
        self.put("tree/cache/big", "made-up")
        out = self.pwsh(f"""
Set-CompareNames 'EC2AMAZ-ABC123' @() '' ''
$root = '{self.path("tree")}'
[void]$script:trees.Add($root + '/cache')
$script:unhashed = @('^.*/\\.claude\\.json$')
$rows = [System.Collections.Generic.List[object]]::new()
Get-CompareFiles $rows @($root, ($root + '/not-there'))
ConvertTo-Json -InputObject $rows -Depth 5 -Compress""")
        rows = {key: fields for fields, key in json.loads(out[-1])}
        rows = {key[len(self.path("tree")):]: fields for key, fields in rows.items()}
        self.assertEqual(rows["/one/<host>.txt"]["sha256"], hashlib.sha256(b"made-up of <host>\n").hexdigest())
        self.assertNotIn("sha256", rows["/one/.claude.json"])
        self.assertEqual(rows["/one/.claude.json"]["size"], "7")
        self.assertEqual(rows["/cache"]["inside"], "not walked")
        self.assertNotIn("/cache/big", rows)

    def test_a_failed_section_is_said_and_the_line_is_read_by_the_comparer(self):
        out = self.pwsh("""
Get-CompareDocument ([ordered]@{
    files = { param($rows) Add-CompareRow $rows 'C:/x' ([ordered]@{ value = 'password: a' }) }
    sshd = { param($rows) Add-CompareRow $rows 'a' ([ordered]@{ value = 'b' }); throw 'what a file holds' }
    time = { param($rows) }
})""")
        self.assertTrue(out[-1].startswith("COMPARE-HOSTS "))
        self.assertNotIn("what a file holds", out[-1])
        system, sections = compare.parse(out[-1][len("COMPARE-HOSTS "):], "it")
        self.assertEqual(system, "windows/amd64")
        self.assertEqual(sections["files"], ([("C:/x", {"value": "password: a"})], ""))
        self.assertEqual(sections["sshd"], ([], "It failed: RuntimeException"))
        self.assertEqual(sections["time"], ([], "It found nothing"))
        compare.parse(fleet.mask(out[-1][len("COMPARE-HOSTS "):]), "it, masked")

    def test_the_sent_script_run_off_windows_fails_its_sections_and_compares_as_nothing(self):
        lists = compare.read_lists(compare.LISTS)
        sent = self.put("sent.ps1", compare.collector("windows/amd64", "v0651-win-01a", lists))
        done = subprocess.run([PWSH, "-NoProfile", "-NonInteractive", "-File", sent], capture_output=True, text=True,
                              timeout=120, env=self.env, cwd=self.dir)
        lines = [line for line in done.stdout.splitlines() if line.startswith("COMPARE-HOSTS ")]
        self.assertEqual(len(lines), 1, "No document came")
        document = self.put("a.json", lines[0][len("COMPARE-HOSTS "):])
        _, sections = compare.parse(lines[0][len("COMPARE-HOSTS "):], "it")
        self.assertEqual(sorted(sections), sorted(compare.SECTIONS["windows"]))
        self.assertTrue(sections["services"][1].startswith("It failed: "), sections["services"][1])
        with contextlib.redirect_stdout(io.StringIO()) as said:
            code = compare.compare(document, document, lists)
        self.assertEqual(code, 2)
        self.assertIn("Verdict: NOT COMPARED:", said.getvalue())


if __name__ == "__main__":
    unittest.main()
