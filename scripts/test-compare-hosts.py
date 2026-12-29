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
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from typing import Any

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
LIVE = os.environ.get("COMPARE_HOSTS_TEST_PROGRAMS") or os.path.join(HERE, "live")
PYTHON = "/usr/bin/python3"
PROGRAM = os.path.join(LIVE, "compare-hosts.py")
WINDOWS_SCRIPT = os.path.join(LIVE, "compare-hosts-windows.ps1")
PWSH = shutil.which("pwsh")
ARM = ("v0651-arm-01a", "v0651-arm-01b")


def load(name, path) -> Any:  # Any: a program of ours, loaded by its path
    spec = importlib.util.spec_from_file_location(name, path)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


compare = load("compare_hosts", PROGRAM)
linux = load("compare_hosts_linux", os.path.join(LIVE, "compare-hosts-linux.py"))
fleet = load("windows_fleet", os.path.join(HERE, "live", "windows-fleet.py"))


def made_up(system="linux/arm64") -> dict[str, Any]:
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


def text_of(document, project: str | None = ARM[0]):
    """The document as a host sends it. A `project` of None leaves the member out."""
    sections = [[rows, reason, name] for name, (rows, reason) in document["sections"].items()]
    made = {"format": "1", "system": document["system"], "sections": sections, "end": "end"}
    if project is not None:
        made["project"] = project
    return json.dumps(made)


def fields_of(document, section, key):
    return next(fields for fields, name in document["sections"][section][0] if name == key)


def entry(**members):
    return {
        "section": "files",
        "pattern": "^/etc/zq-a$",
        "fields": ["sha256"],
        "systems": ["linux/arm64"],
        "reason": "It differs by nature.",
        **members,
    }


class Case(unittest.TestCase):
    def setUp(self):
        base = os.environ.get("TMPDIR", "")
        if not base or os.path.realpath(base).startswith("/tmp"):
            base = os.path.join(REPO, "target")
        os.makedirs(base, exist_ok=True)
        self.dir = tempfile.mkdtemp(prefix="compare-hosts-", dir=base)
        self.addCleanup(self.remove)
        self.env = {
            "PATH": "/usr/local/bin:/usr/bin:/bin:/snap/bin",
            "HOME": self.path("home"),
            "USERPROFILE": self.path("home"),
            "STANDIN": self.dir,
            "LANG": "C.UTF-8",
            "POWERSHELL_TELEMETRY_OPTOUT": "1",
            "POWERSHELL_UPDATECHECK": "Off",
        }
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
        done = subprocess.run(
            [PYTHON, "-I", PROGRAM, *args],
            capture_output=True,
            text=True,
            timeout=120,
            env={**self.env, **(env or {})},
            cwd=self.dir,
        )
        self.assertEqual(done.stderr, "", "The program wrote to stderr")
        return done.returncode, done.stdout.splitlines()

    def compare_two(self, one, two, *differences):
        """The exit code and the lines of a comparison of two documents. `differences` replaces the shipped list's."""
        args = ["compare", self.put("a.json", text_of(one)), self.put("b.json", text_of(two, ARM[1]))]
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
            self.assertEqual(
                lines[-1], f"Verdict: the same. {count} things compared, 0 differences on the list, 0 versions moved."
            )

    def test_a_planted_difference_in_every_section_is_found(self):
        for system in ("linux/amd64", "windows/amd64"):
            for name in compare.SECTIONS[system.split("/")[0]]:
                for plant, wanted in (
                    ("change", f"Fault: {name} thing one: value differs"),
                    ("remove", f"Fault: {name} thing one: only on the first"),
                    ("add", f"Fault: {name} thing new: only on the second"),
                ):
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

    def test_unreadable_on_both_is_not_the_same(self):
        one = made_up()
        fields_of(one, "files", "thing one")["state"] = "unreadable"
        code, lines = self.compare_two(one, copy.deepcopy(one))
        self.assertEqual(code, 2, lines)
        self.assertIn("Not compared, unreadable on both: files thing one", lines)
        self.assertEqual(lines[-1], "Verdict: NOT COMPARED: 0 sections and 1 things could not be compared.")

    def test_unreadable_on_both_passes_only_where_the_list_names_it(self):
        def documents(section, key):
            one = made_up()
            one["sections"][section][0].append([{"state": "unreadable"}, key])
            return one, copy.deepcopy(one)

        named = entry(fields=["state"], values={"state": ["unreadable"]})
        code, lines = self.compare_two(*documents("files", "/etc/zq-a"), [named])
        self.assertEqual(code, 0, lines)
        self.assertIn("Not compared, as the list permits, unreadable on both: files /etc/zq-a", lines)
        self.assertIn(f" {2 * len(compare.SECTIONS['linux'])} things compared", lines[-1])
        for other in (
            entry(fields=["state"]),
            entry(fields=["sha256"], values={"state": ["unreadable"]}),
            entry(fields=["state"], values={"state": ["there"]}),
        ):
            with self.subTest(other=other):
                self.assertEqual(self.compare_two(*documents("files", "/etc/zq-a"), [other])[0], 2)
        # The shipped entries for a service's and a task's state name no `unreadable`.
        for system, section, key in (
            ("windows/amd64", "services", "BITS"),
            ("windows/amd64", "tasks", "/Microsoft/Windows/x"),
        ):
            one = made_up(system)
            one["sections"][section][0].append([{"state": "unreadable"}, key])
            self.assertEqual(self.compare_two(one, copy.deepcopy(one))[0], 2, key)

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
        for members in (
            {"systems": ["linux/amd64"]},
            {"section": "cron"},
            {"pattern": "^/etc/zq-b$"},
            {"fields": ["presence"]},
        ):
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
        cases["two failed sections"] = (
            failed,
            copy.deepcopy(failed),
            "Section sshd could not be compared, on the first",
        )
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
        for name, broken in (
            ("cut", text[: len(text) // 2]),
            ("no end", text.replace('"end": "end"', '"end": "no"')),
            ("nothing", ""),
            ("another thing", "[1]"),
        ):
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
                [{"sha256": version, "mode": "0644"}, "/etc/ssl/certs/ca-certificates.crt"],
            ]
        two["sections"]["files"][0].append([{"sha256": "new", "pkg": "packages:openssl"}, "/etc/ssl/new.cnf"])
        return one, two

    def test_another_version_of_a_package_is_one_fault_and_its_files_follow_it(self):
        code, lines = self.compare_two(*self.documents())
        self.assertEqual(code, 1, lines)
        self.assertEqual(
            self.faults(lines),
            [
                "Fault: ca-certificates has another version, 3.0.1 -> 3.0.2 (with it, 1 things of its own differ)",
                "Fault: openssl has another version, 3.0.1 -> 3.0.2 (with it, 2 things of its own differ)",
            ],
        )
        self.assertFalse(any("openssl.cnf" in line or "new.cnf" in line for line in lines), lines)
        self.assertEqual(lines[-1], "Verdict: NOT THE SAME: 2 faults.")

    def test_every_section_of_versions_but_the_tools_is_a_fault(self):
        for system, section, name in (
            ("linux/arm64", "packages", "libc6"),
            ("linux/arm64", "snaps", "core (snaps)"),
            ("linux/arm64", "kernel", "release (kernel)"),
            ("windows/amd64", "programs", "Git"),
            ("windows/amd64", "appx", "x.y neutral (appx)"),
            ("windows/amd64", "kernel", "release (kernel)"),
        ):
            with self.subTest(system=system, section=section):
                one, two = made_up(system), made_up(system)
                for document, version in ((one, "2^0"), (two, "1^0")):
                    document["sections"][section][0].append([{"version": version}, name.split(" (")[0]])
                code, lines = self.compare_two(one, two)
                self.assertEqual(code, 1, lines)
                self.assertEqual(self.faults(lines), [f"Fault: {name} has another version, 2.0 -> 1.0"])

    def test_a_tool_that_moved_is_told_and_is_no_fault(self):
        one, two = made_up(), made_up()
        for document, version in ((one, "2^0"), (two, "2^1")):
            document["sections"]["tools"][0].append([{"version": version}, "claude"])
            document["sections"]["files"][0].append([{"sha256": version}, "/home/ubuntu/.local/bin/claude"])
        code, lines = self.compare_two(one, two)
        self.assertEqual(code, 0, lines)
        self.assertIn(
            "Moved between the two installs: claude (tools) 2.0 -> 2.1 (with it, 1 things of its own differ)", lines
        )
        self.assertTrue(lines[-1].endswith("1 versions moved."), lines[-1])

    def test_a_cargo_program_that_is_missing_does_not_follow_rustup(self):
        def documents(name):
            one, two = made_up(), made_up()
            for document, version in ((one, "1"), (two, "2")):
                document["sections"]["tools"][0].append([{"version": version}, "rustup"])
            one["sections"]["files"][0].append([{"sha256": "a"}, f"/home/ubuntu/.cargo/bin/{name}"])
            return one, two

        for name in ("cargo", "rustc", "cargo-clippy", "cargo-nextest"):
            with self.subTest(name):
                code, lines = self.compare_two(*documents(name))
                self.assertEqual(
                    (code, self.faults(lines)), (1, [f"Fault: files /home/ubuntu/.cargo/bin/{name}: only on the first"])
                )

    def moved_tool(self, tool, old, new, key, first, second):
        """Two documents in which `tool` moved, each with `key` as given. None leaves it out."""
        documents = (made_up(), made_up())
        for document, version, fields in zip(documents, (old, new), (first, second), strict=True):
            document["sections"]["tools"][0].append([{"version": version}, tool])
            if fields is not None:
                document["sections"]["files"][0].append([fields, key])
        return self.compare_two(*documents)

    def test_a_moved_tool_hides_no_missing_or_emptied_program(self):
        key, there = "/home/ubuntu/.local/bin/uvx", {"sha256": "a" * 64, "size": "9000"}
        for first, second in ((there, None), (None, there)):
            code, lines = self.moved_tool("uv", "0^9", "0^10", key, first, second)
            self.assertEqual(code, 1, lines)
            self.assertIn(f"Fault: files {key}: only on the", self.faults(lines)[0])
        code, lines = self.moved_tool("uv", "0^9", "0^10", key, there, {"sha256": "b" * 64, "size": "0"})
        self.assertEqual((code, self.faults(lines)), (1, [f"Fault: files {key}: size differs, 9000 -> 0"]))
        self.assertEqual(self.moved_tool("uv", "0^9", "0^10", key, there, {"sha256": "b" * 64, "size": "9100"})[0], 0)

    def test_a_tools_link_follows_only_inside_its_own_folder(self):
        claude = "/home/ubuntu/.local/share/claude/versions/"
        node = "/home/ubuntu/.local/share/fnm/node-versions/"
        cases = [
            (
                "claude",
                "/home/ubuntu/.local/bin/claude",
                "2^1",
                "2^2",
                claude + "2^1",
                claude + "2^2",
                ["/tmp/evil", claude + "2^2^evil", claude + "2^2/../x", "/tmp/2^2"],
            ),
            (
                "node",
                "/home/ubuntu/.local/share/fnm/aliases/default",
                "24^1^0",
                "24^2^0",
                node + "v24^1^0/installation",
                node + "v24^2^0/installation",
                ["/tmp/v24^2^0/installation", node + "v24^2^0/other"],
            ),
        ]
        for tool, key, old, new, before, after, wrong in cases:
            link = lambda target: {"type": "link", "target": target}
            with self.subTest(tool):
                code, lines = self.moved_tool(tool, old, new, key, link(before), link(after))
                self.assertEqual(code, 0, lines)
                for target in wrong:
                    code, lines = self.moved_tool(tool, old, new, key, link(before), link(target))
                    self.assertEqual(code, 1, (target, lines))
                    self.assertIn(f"files {key}: target differs", self.faults(lines)[0])
                code, lines = self.moved_tool(tool, old, new, key, link("/tmp/evil"), link(after))
                self.assertEqual(code, 1, lines)
        # A tool with no folder of its own for links excuses none.
        link = lambda target: {"type": "link", "target": target}
        self.assertEqual(self.moved_tool("uv", "1", "2", "/home/ubuntu/.local/bin/uv", link("1"), link("2"))[0], 1)

    def test_a_listed_version_of_a_package_still_hides_no_missing_file(self):
        one, two = self.documents()
        listed = entry(section="packages", pattern="^(?:openssl|ca-certificates)$", fields=["version"])
        code, lines = self.compare_two(one, two, [listed])
        # A list of its own says nothing of what generated a file, so the bundle's difference is a fault here too.
        self.assertEqual(
            (code, self.faults(lines)),
            (
                1,
                [
                    "Fault: files /etc/ssl/certs/ca-certificates.crt: sha256 differs, 3.0.1 -> 3.0.2",
                    "Fault: files /etc/ssl/new.cnf: only on the second",
                ],
            ),
        )

    def test_an_owner_or_a_mode_does_not_follow_a_moved_version(self):
        one, two = self.documents()
        fields_of(two, "files", "/etc/ssl/openssl.cnf")["mode"] = "0666"
        code, lines = self.compare_two(one, two)
        self.assertEqual(code, 1)
        self.assertEqual(self.faults(lines)[2:], ["Fault: files /etc/ssl/openssl.cnf: mode differs, 0644 -> 0666"])

    def test_the_files_of_a_package_that_did_not_move_are_faults(self):
        one, two = self.documents()
        fields_of(two, "packages", "openssl")["version"] = "3^0^1"
        code, lines = self.compare_two(one, two)
        self.assertEqual(code, 1)
        self.assertEqual(
            [line.split(":")[1] for line in self.faults(lines)[1:]],
            [" files /etc/ssl/new.cnf", " files /etc/ssl/openssl.cnf"],
            lines,
        )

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
                    [{"version": f"{release}^1", "status": "ii"}, f"linux-image-{release}-aws".replace(".", "^")]
                )
                document["sections"]["marks"][0].append([{"mark": "auto"}, f"linux-image-{release}-aws"])
            return document

        code, lines = self.compare_two(with_kernels("7.0.0-1021"), with_kernels("7.0.0-1022"))
        self.assertEqual(code, 1, lines)
        self.assertEqual(len(self.faults(lines)), 1, lines)
        self.assertTrue(self.faults(lines)[0].startswith("Fault: linux-image-<v>-aws has another version, "), lines)
        code, lines = self.compare_two(with_kernels("7.0.0-1021", "7.0.0-1022"), with_kernels("7.0.0-1022"))
        self.assertEqual(code, 1, lines)
        self.assertIn("Fault: packages linux-image-<v>-aws: count differs, 2 -> 1", lines)

    def test_equal_keys_are_numbered_and_compared(self):
        one, two = made_up(), made_up()
        for document, second in ((one, "b"), (two, "c")):
            document["sections"]["files"][0] += [[{"value": "a"}, "/x/<uuid>"], [{"value": second}, "/x/<uuid>"]]
        code, lines = self.compare_two(one, two)
        self.assertEqual((code, self.faults(lines)), (1, ["Fault: files /x/<uuid> #2: value differs, b -> c"]))

    def test_a_tool_that_moved_either_way_is_noted_and_is_no_fault(self):
        for old, new in (("24^1^0", "12^0^0"), ("12^0^0", "24^1^0")):
            with self.subTest(old=old):
                one, two = made_up(), made_up()
                fields_of(one, "tools", "thing one")["version"] = old
                fields_of(two, "tools", "thing one")["version"] = new
                code, lines = self.compare_two(one, two)
                self.assertEqual(code, 0, lines)
                notes = [line for line in lines if line.startswith("Note:")]
                self.assertEqual(notes, ["Note: a tool that moved was not judged: thing one (tools)"], lines)
        self.assertFalse(any(line.startswith("Note:") for line in self.compare_two(made_up(), made_up())[1]))


class Projects(Case):
    def test_one_document_or_one_project_or_no_project_is_refused(self):
        one = self.put("a.json", text_of(made_up(), ARM[0]))
        same = self.put("b.json", text_of(made_up(), ARM[0]))
        for other in (one, same):
            self.assertEqual(
                self.run_it("compare", one, other), (2, [f"Refused: The two documents are of one project, {ARM[0]}"])
            )
        for project in (None, "", "<project>"):
            with self.subTest(project=project):
                bare = self.put("c.json", text_of(made_up(), project))
                for pair in ((one, bare), (bare, one)):
                    self.assertEqual(self.run_it("compare", *pair), (2, [f"Refused: {bare} names no project"]))
        two = self.put("d.json", text_of(made_up(), ARM[1]))
        code, lines = self.run_it("compare", one, two)
        self.assertEqual(code, 0, lines)
        self.assertEqual(
            lines[0], f"Comparing linux/arm64: the first is {ARM[0]} ({one}), the second is {ARM[1]} ({two})"
        )


class Masked(Case):
    def test_a_masked_document_still_parses_and_hides_no_moved_version(self):
        def document(version):
            made = made_up()
            made["sections"]["packages"][0].append([{"version": linux.plain(version)}, "passwd"])
            made["sections"]["files"][0] += [
                [{"mode": "0644", "value": "password: hunter2"}, "/etc/pam.d/common-password"],
                [{"value": "token="}, "/etc/a secret"],
                [{"value": "123456789012 10.1.2.3 api_key='x' 01234567-89ab-cdef-0123-456789abcdef"}, "/etc/token"],
                [{"value": 'secret": "s', "sha256": "0" * 64}, "C:\\token=\\x"],
            ]
            made["sections"]["sshd"][0].append([{"value": "no"}, "passwordauthentication"])
            return made

        made = [text_of(document(v), p) for v, p in (("2.47.1.1", ARM[0]), ("2.47.1.1", ARM[1]), ("2.47.1.2", ARM[1]))]
        masked = [fleet.mask(text) for text in made]
        self.assertNotIn("10.1.2.3", masked[0], "The mask did not run")
        self.assertNotIn("hunter2", masked[0])
        for one in masked:
            json.loads(one)
        a, same, b = (self.put(f"{n}.json", text) for n, text in enumerate(masked))
        code, lines = self.run_it("compare", a, same)
        self.assertEqual(code, 0, lines)
        code, lines = self.run_it("compare", a, b)
        self.assertEqual(code, 1, lines)
        self.assertEqual(self.faults(lines), ["Fault: passwd has another version, 2.47.1.1 -> 2.47.1.2"])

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
        cases = [
            ({"differences": [without("reason")]}, "has no reason"),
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
            ({"unordered": [{**good, "systems": ["windows/amd64"]}]}, "is for Linux alone"),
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
            ({"differences": [entry(values=[])]}, "has values that are no lists"),
            ({"differences": [entry(values={})]}, "has values that are no lists"),
            ({"differences": [entry(values={"active": []})]}, "has values that are no lists"),
            ({"differences": [entry(values={"active": "failed"})]}, "has values that are no lists"),
            ({"differences": [entry(equals="")]}, "names no thing to be equal to"),
            ({"differences": [entry(within=4)]}, "has a within that is no number"),
            ({"differences": [entry(fields=["size"], within=0)]}, "has a within that is no number"),
            ({"differences": [entry(fields=["size"], within=True)]}, "has a within that is no number"),
            ({"differences": [entry(but="(")]}, "has a but that does not read"),
            ({"differences": [entry(but=".*")]}, "has a but that takes everything"),
            ({"unhashed": [{**good, "within": 4}]}, "has an unknown member: within"),
            ({"unhashed": [{**good, "size": False}]}, "has a size that is not true"),
            ({"differences": [entry(size=True)]}, "has an unknown member: size"),
            ({"differences": [entry(shown="")]}, "names no row of the tools"),
            ({"differences": [entry(least=4)]}, "has a least that is no number"),
            ({"differences": [entry(fields=["size"], least=0)]}, "has a least that is no number"),
            ({"differences": [entry(fields=["size"], least="4")]}, "has a least that is no number"),
            ([], "is no object"),
        ]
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

    def test_an_error_of_the_set_ups_worker_is_a_fault(self):
        for name, wanted in (("output", 0), ("error", 1)):
            with self.subTest(name):
                one, two = made_up("windows/amd64"), made_up("windows/amd64")
                two["sections"]["files"][0].append(
                    [{"type": "file", "size": "812", "sha256": "a" * 64}, f"C:/ProgramData/agentspace/setup/{name}"]
                )
                code, lines = self.compare_two(one, two)
                self.assertEqual((code, len(self.faults(lines))), (wanted, wanted), lines)

    def test_an_error_of_the_set_ups_worker_on_both_hosts_is_a_fault_too(self):
        one, two = made_up("windows/amd64"), made_up("windows/amd64")
        for side in (one, two):
            side["sections"]["files"][0].append(
                [{"type": "file", "size": "812", "sha256": "a" * 64}, "C:/ProgramData/agentspace/setup/error"]
            )
        code, lines = self.compare_two(one, two)
        self.assertEqual((code, len(self.faults(lines))), (1, 1), lines)


class Secrets(Case):
    """No length and no hash of a secret in a document."""

    def test_no_file_that_holds_a_token_is_sized_or_hashed(self):
        names = [
            ".config/agentspace/bot.env",
            ".config/agentspace/github.env",
            ".config/agentspace/gh/hosts.yml",
            ".config/gh/hosts.yml",
            ".netrc",
            "_netrc",
            ".git-credentials",
            ".npmrc",
            "work/x/.npmrc",
            ".pypirc",
            ".claude.json",
            ".claude/.credentials.json",
            ".codex/auth.json",
            ".cargo/credentials.toml",
            ".aws/credentials",
            "x/hosts.yml",
            "leases.json",
            "x/server-state.conf",
            "x/tailscaled.state",
            "tailscale-join-key",
            ".bash_history",
        ]
        lists = compare.read_lists(compare.LISTS)
        keys = {"/etc/ssh/ssh_host_ed25519_key": True, "/etc/shadow": False, "/etc/openssl.cnf": None}
        keys.update({f"/home/ubuntu/{n}": False for n in names})
        keys["/var/lib/agentspace/tailscale-join-key"] = False
        for key in keys:
            self.put(f"made{key}", "made-up")
        rows = dict(linux.files(linux.Host(lists, top=self.path("made"), name="zzhost")))
        for key, sized in keys.items():
            with self.subTest(key):
                self.assertEqual("sha256" in rows[key], sized is None)
                self.assertEqual("size" in rows[key], sized is not False)
        unhashed = [
            (re.compile(e["pattern"]), e.get("size")) for e in lists["unhashed"] if "windows/amd64" in e["systems"]
        ]
        windows = [n for n in names if not n.startswith(".config/gh/")]
        paths = [f"C:/Users/agent/{n}" for n in windows] + [
            "C:/Users/agent/AppData/Roaming/GitHub CLI/hosts.yml",
            "C:/ProgramData/agentspace/tailscale-join-key",
            "C:/ProgramData/agentspace/github.env",
        ]
        for path in paths:
            with self.subTest(path):
                found = [size for pattern, size in unhashed if pattern.fullmatch(path)]
                self.assertTrue(found, "It would be hashed")
                self.assertFalse(any(found), "Its size would be told")

    def test_an_emptied_file_that_is_not_hashed_is_a_fault(self):
        lists = compare.read_lists(compare.LISTS)
        key = "/home/ubuntu/.config/localswim/bot.env"
        documents = []
        for name, body in (("full", "made-up"), ("bare", "")):
            self.put(name + key, body, 0o600)
            rows = linux.files(linux.Host(lists, top=self.path(name), name="zzhost"))
            document = made_up()
            document["sections"]["files"] = [[[fields, path] for path, fields in rows], ""]
            documents.append(document)
        self.assertNotIn("size", fields_of(documents[0], "files", key))
        code, lines = self.compare_two(*documents)
        self.assertEqual((code, self.faults(lines)), (1, [f"Fault: files {key}: empty differs, no -> yes"]), lines)

    @unittest.skipUnless(PWSH, "There is no pwsh here")
    def test_the_windows_collector_says_that_a_file_that_is_not_hashed_is_empty(self):
        self.put("tree/.netrc", "")
        script = self.put(
            "empty.ps1",
            f"""$ErrorActionPreference = 'Stop'
. '{WINDOWS_SCRIPT}'
Set-CompareNames 'X' @() '' ''
function Get-Acl {{ param($LiteralPath) throw 'no right to it' }}
$script:unhashed = @('^.*/\\.netrc$')
ConvertTo-Json -Compress (Get-CompareEntry (Get-Item -Force -LiteralPath '{self.path("tree/.netrc")}'))
""",
        )
        assert PWSH
        done = subprocess.run(
            [PWSH, "-NoProfile", "-NonInteractive", "-File", script],
            capture_output=True,
            text=True,
            timeout=120,
            env=self.env,
            cwd=self.dir,
        )
        self.assertEqual(done.returncode, 0, done.stderr[-2000:])
        fields = json.loads(done.stdout.splitlines()[-1])
        self.assertEqual((fields.get("empty"), "size" in fields), ("yes", False), fields)


class Limits(Case):
    """What each entry of the shipped list permits, and what it does not."""

    def pair_of(self, section, key, first, second, system="linux/arm64"):
        """Two documents that hold one thing more each, with `first` and `second` as its fields. None leaves it out."""
        documents = (made_up(system), made_up(system))
        for document, fields in zip(documents, (first, second), strict=True):
            if fields is not None:
                document["sections"][section][0].append([fields, key])
        return documents

    def code(self, *args, **kwargs):
        return self.compare_two(*self.pair_of(*args, **kwargs))[0]

    def test_a_unit_that_failed_is_a_fault_whatever_starts_it(self):
        for key in ("apt-daily.service", "logrotate.service", "ua-timer.service", "polkit.service"):
            with self.subTest(key):
                for first, second in (("active", "inactive"), ("activating", "deactivating")):
                    self.assertEqual(self.code("units", key, {"active": first}, {"active": second}), 0)
                for first, second in (("failed", "inactive"), ("active", "failed"), ("active", "reloading")):
                    self.assertEqual(self.code("units", key, {"active": first}, {"active": second}), 1, (first, second))

    def test_a_set_ups_unit_that_is_still_there_is_a_fault_on_one_side_or_both(self):
        fields = {"enabled": "no file", "active": "inactive"}
        for section, key in (
            ("units", "agentspace-setup.service"),
            ("units", "run-u12.service"),
            ("units", "run-r0a1b.service"),
            ("running", "agentspace-setup.service"),
            ("running", "run-u12.service"),
        ):
            for first, second in ((fields, fields), (fields, None), (None, fields)):
                with self.subTest(section=section, key=key, first=first is not None, second=second is not None):
                    code, lines = self.compare_two(*self.pair_of(section, key, first, second))
                    self.assertEqual(code, 1, lines)
                    self.assertTrue(any("a unit of one passing run is still there" in line for line in lines), lines)
        transient = {"enabled": "transient", "active": "active"}
        self.assertEqual(self.code("units", "zq.service", transient, transient), 1)
        self.assertEqual(self.code("units", "run-user-1000.mount", fields, fields), 0)
        self.assertEqual(self.code("units", "run-user-1000.mount", fields, None), 1)

    def test_a_windows_task_and_service_may_differ_between_two_states_alone(self):
        def code(section, key, first, second):
            return self.code(section, key, {"state": first}, {"state": second}, system="windows/amd64")

        task = "/Microsoft/Windows/Defrag/ScheduledDefrag"
        self.assertEqual(code("tasks", task, "Ready", "Running"), 0)
        for first, second in (("Disabled", "Ready"), ("Ready", "Disabled"), ("Queued", "Ready")):
            self.assertEqual(code("tasks", task, first, second), 1, (first, second))
        for key in ("BITS", "ClipSVC", "WerSvc", "msiserver", "wuauserv"):
            self.assertEqual(code("services", key, "Running", "Stopped"), 0, key)
            for other in ("Paused", "Start Pending", "Stop Pending", "unreadable"):
                self.assertEqual(code("services", key, "Running", other), 1, (key, other))

    def test_the_link_of_the_machines_own_certificate_alone_may_differ(self):
        def link(target):
            return {"type": "link", "target": target, "mode": "0777"}

        own = "ssl-cert-snakeoil.pem"
        one, two = made_up(), made_up()
        one["sections"]["files"][0].append([link(own), "/etc/ssl/certs/0a1b2c3d.0"])
        two["sections"]["files"][0].append([link(own), "/etc/ssl/certs/9f8e7d6c.0"])
        self.assertEqual(self.compare_two(one, two)[0], 0)
        other = "/usr/share/ca-certificates/mozilla/x.crt"
        for n in range(140):
            one["sections"]["files"][0].append([link(other), f"/etc/ssl/certs/{n:08x}.0"])
        code, lines = self.compare_two(one, two)
        self.assertEqual((code, len(self.faults(lines))), (1, 140), lines[-1])
        key = "/etc/ssl/certs/0a1b2c3d.0"
        self.assertEqual(self.code("files", key, link(own), link(other)), 1)
        self.assertEqual(self.code("files", key, link(other), None), 1)

    def test_the_kept_ca_is_the_hosts_own_on_each_host(self):
        def documents(kept_one, kept_two):
            one, two = made_up(), made_up()
            for document, ca, kept in ((one, "a", kept_one), (two, "b", kept_two)):
                document["sections"]["files"][0] += [
                    [{"sha256": ca * 64}, "/etc/ssh/agentspace_ca.pub"],
                    [{"sha256": kept * 64}, "/var/lib/agentspace/sshd-previous/agentspace_ca.pub"],
                ]
            return one, two

        self.assertEqual(self.compare_two(*documents("a", "b"))[0], 0)
        for kept in (("a", "c"), ("c", "b"), ("b", "a")):
            code, lines = self.compare_two(*documents(*kept))
            self.assertEqual(code, 1, (kept, lines))
        self.assertEqual(
            self.code("files", "/var/lib/agentspace/sshd-previous/agentspace_ca.pub", {"sha256": "a"}, {"sha256": "b"}),
            1,
            "No CA is beside it",
        )

    def test_defenders_version_folder_alone_may_differ(self):
        def action(version, rest="Scan -ScheduleJob"):
            return f"C:\\ProgramData\\Microsoft\\Windows Defender\\Platform\\{version}\\MpCmdRun.exe {rest}"

        task = "/Microsoft/Windows/Windows Defender/Windows Defender Cleanup"
        for section, key, field in (("tasks", task, "action"), ("services", "WinDefend", "command")):
            with self.subTest(section):
                first = {field: action("4^18^1^2-0")}
                self.assertEqual(
                    self.code(section, key, first, {field: action("4^18^3^4-0")}, system="windows/amd64"), 0
                )
                for second in (
                    action("4^18^3^4-0", "Scan -Other"),
                    action("4^18^1^2-0", "Other"),
                    "C:\\x\\MpCmdRun.exe Scan -ScheduleJob",
                ):
                    self.assertEqual(self.code(section, key, first, {field: second}, system="windows/amd64"), 1, second)

    def test_sizes_that_may_differ_must_be_near(self):
        cases = [
            ("linux/arm64", "/etc/ssh/ssh_host_rsa_key", 16),
            ("linux/arm64", "/etc/ssh/ssh_host_rsa_key.pub", 16),
            ("linux/arm64", "/etc/ssl/certs/ssl-cert-snakeoil.pem", 200),
            ("linux/arm64", "/opt/aws/amazon-cloudwatch-agent/var/amazon-cloudwatch-agent.pid", 8),
            ("windows/amd64", "C:/ProgramData/ssh/ssh_host_rsa_key", 16),
            ("windows/amd64", "C:/ProgramData/ssh/ssh_host_rsa_key.pub", 16),
            ("windows/amd64", "C:/ProgramData/ssh/sshd.pid", 8),
            ("windows/amd64", "C:/ProgramData/agentspace/patched", 8),
        ]
        for system, key, within in cases:
            with self.subTest(key=key, system=system):
                size = lambda n: {"size": str(n)}
                self.assertEqual(self.code("files", key, size(1000), size(1000 + within), system=system), 0)
                self.assertEqual(self.code("files", key, size(1000), size(1001 + within), system=system), 1)
                self.assertEqual(self.code("files", key, size(0), size(2000), system=system), 1)

    def test_a_registry_hive_that_is_missing_or_of_another_size_is_a_fault(self):
        def code(key, first, second):
            sizes = [None if n is None else {"size": str(n)} for n in (first, second)]
            return self.code("files", key, *sizes, system="windows/amd64")

        for key in (
            "C:/Users/agent/NTUSER.DAT",
            "C:/Users/agent/ntuser.ini",
            "C:/Users/agent/ntuser.dat.LOG1",
            "C:/Users/agent/NTUSER.DAT{x}.TM.blf",
        ):
            self.assertEqual(code(key, 786432, None), 1, key)
        for key in (
            "C:/Users/agent/NTUSER.DAT",
            "C:/Users/agent/ntuser.dat.LOG2",
            "C:/Users/agent/NTUSER.DAT{x}.TM.blf",
        ):
            self.assertEqual(code(key, 786432, 786432 + 262144), 0, key)
            self.assertEqual(code(key, 786432, 786433 + 262144), 1, key)
            self.assertEqual(code(key, 786432, 0), 1, key)
        self.assertEqual(code("C:/Users/agent/ntuser.ini", 20, 21), 1)

    def test_the_hives_transaction_files_are_counted_whatever_their_identifiers(self):
        def document(*identifiers):
            made = made_up("windows/amd64")
            for one in identifiers:
                made["sections"]["files"][0] += [
                    [{"type": "file", "size": "65536"}, f"C:/Users/agent/NTUSER.DAT{{{one}}}.TM.blf"],
                    [
                        {"type": "file", "size": "524288"},
                        f"C:/Users/agent/NTUSER.DAT{{{one}}}.TMContainer01.regtrans-ms",
                    ],
                ]
            return made

        code, lines = self.compare_two(document("aa"), document("bb"))
        self.assertEqual(code, 0, lines)
        for first, second in ((("aa",), ()), (("aa", "bb"), ("cc",))):
            code, lines = self.compare_two(document(*first), document(*second))
            self.assertEqual(code, 1, lines)

    def test_a_network_name_file_may_differ_by_a_few_bytes(self):
        fields = lambda n: {"sha256": str(n), "size": str(n)}
        key = "/etc/iscsi/initiatorname.iscsi"
        self.assertEqual(self.code("files", key, fields(360), fields(376)), 0)
        self.assertEqual(self.code("files", key, fields(360), fields(377)), 1)
        self.assertEqual(self.code("files", key, fields(360), fields(0)), 1)

    def test_a_log_that_is_missing_is_a_fault(self):
        for system, key in (
            ("linux/arm64", "/opt/aws/amazon-cloudwatch-agent/logs/amazon-cloudwatch-agent.log"),
            ("windows/amd64", "C:/ProgramData/ssh/logs/sshd.log"),
        ):
            fields = {"sha256": "a", "size": "9"}
            self.assertEqual(self.code("files", key, fields, None, system=system), 1, key)
            self.assertEqual(self.code("files", key, fields, {"sha256": "b", "size": "90"}, system=system), 0, key)

    # ---- The board's program, what is too large, what is not compared by content and what failed.

    def test_the_boards_program_may_be_smaller_and_no_other_program(self):
        for system, key in (
            ("linux/arm64", "/usr/local/lib/localswim/localswim"),
            ("windows/amd64", "C:/ProgramData/agentspace/localswim/localswim.exe"),
        ):

            def documents(first, second, helps=("h", "h")):
                pair = self.pair_of(
                    "files",
                    key,
                    {"sha256": "a", "size": str(first)},
                    {"sha256": "b", "size": str(second)},
                    system=system,
                )
                for document, said in zip(pair, helps or (), strict=False):
                    document["sections"]["tools"][0].append([{"sha256": said}, "localswim help"])
                return pair

            with self.subTest(system):
                self.assertEqual(self.compare_two(*documents(14300000, 10000000))[0], 0)
                self.assertEqual(self.compare_two(*documents(8000000, 8000000))[0], 0)
                for first, second in ((4900000, 0), (9000000, 7999999), (7999999, 9000000), (5000000, 5000000)):
                    self.assertEqual(self.compare_two(*documents(first, second))[0], 1, (first, second))
                self.assertEqual(self.compare_two(*documents(14300000, 10000000, None))[0], 1, "No help was collected")
                code, lines = self.compare_two(*documents(10000000, 10000000, ("h", "another program's")))
                self.assertEqual(code, 1, lines)
                self.assertTrue(self.faults(lines)[0].startswith("Fault: tools localswim help: sha256 differs"), lines)

    def test_a_file_too_large_to_take_is_not_the_same_by_its_size(self):
        fields = {"type": "file", "size": "300000000", "sha256": "too large to take"}
        for given in (fields, {**fields, "state": "unreadable"}):
            code, lines = self.compare_two(*self.pair_of("files", "/opt/x", given, dict(given)))
            self.assertEqual(code, 2, lines)
            self.assertIn("Not compared, unreadable on both: files /opt/x", lines)
        named = entry(pattern="^/opt/x$", fields=["state"], values={"state": ["unreadable"]})
        self.assertEqual(self.compare_two(*self.pair_of("files", "/opt/x", fields, fields), [named])[0], 0)
        self.assertEqual(self.code("files", "/opt/x", fields, {**fields, "sha256": "a"}), 1)

    def test_a_family_with_one_unreadable_member_on_both_is_not_compared(self):
        def document():
            made = made_up()
            for time, fields in (("1700000000000", {"state": "unreadable"}), ("1700000000001", {})):
                made["sections"]["files"][0].append(
                    [fields, f"/home/ubuntu/.claude/backups/.claude.json.backup.{time}"]
                )
            return made

        self.assertEqual(self.compare_two(document(), document())[0], 2)

    def test_what_is_not_compared_by_content_is_counted_in_one_line(self):
        one, two = made_up(), made_up()
        for document in (one, two):
            document["sections"]["files"][0] += [
                [{"type": "file", "mode": "0600"}, "/home/ubuntu/.netrc"],
                [{"type": "file", "size": "411"}, "/etc/ssh/ssh_host_ed25519_key"],
                [{"type": "file", "mode": "0640"}, "/etc/shadow"],
                [{"type": "dir"}, "/home/ubuntu/.config/localswim/dir"],
                [{"type": "file", "sha256": "a"}, "/home/ubuntu/.npmrc"],
            ]
        code, lines = self.compare_two(one, two)
        self.assertEqual(code, 0, lines)
        self.assertIn("Not compared by content, by the list: 3 files", lines)
        fields_of(two, "files", "/etc/shadow")["mode"] = "0644"
        code, lines = self.compare_two(one, two)
        self.assertEqual(code, 1, lines)
        self.assertIn("Not compared by content, by the list: 2 files", lines)
        self.assertFalse(
            any(line.startswith("Not compared by content") for line in self.compare_two(made_up(), made_up())[1])
        )

    def test_a_unit_that_failed_on_both_sides_is_a_fault(self):
        for section in ("units", "running"):
            for key in ("zq.service", "apt-daily.service", "snapd.socket"):
                failed = {"active": "failed", "enabled": "enabled"}
                code, lines = self.compare_two(*self.pair_of(section, key, failed, dict(failed)))
                self.assertEqual(
                    (code, self.faults(lines)), (1, [f"Fault: {section} {key}: the unit failed, on both sides"])
                )

    def test_snapd_starts_at_boot_and_so_may_not_be_stopped(self):
        self.assertEqual(self.code("units", "snapd.service", {"active": "active"}, {"active": "inactive"}), 1)
        self.assertEqual(self.code("running", "snapd.service", {"running": "yes"}, None), 1)

    def test_a_firewall_rule_that_allows_something_else_is_a_fault(self):
        rule = {
            "enabled": "True",
            "action": "Allow",
            "profile": "Any",
            "protocol": "TCP",
            "localPort": "22",
            "remotePort": "Any",
            "localAddress": "Any",
            "remoteAddress": "LocalSubnet",
            "program": "Any",
        }
        for field, other in (
            ("protocol", "UDP"),
            ("localPort", "3389"),
            ("remotePort", "80"),
            ("localAddress", "x"),
            ("remoteAddress", "Any"),
            ("program", "C:\\x.exe"),
            ("action", "Block"),
        ):
            with self.subTest(field):
                self.assertEqual(
                    self.code("firewall", "ssh | Inbound", rule, {**rule, field: other}, system="windows/amd64"), 1
                )


# ---- The transport and the look for secrets ---------------------------------------------------------------------------

TRANSPORT = r"""#!/usr/bin/python3 -I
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
"""

SECRETS = r"""#!/usr/bin/python3 -I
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
"""


class Reaching(Case):
    def setUp(self):
        super().setUp()
        self.env["COMPARE_HOSTS_TRANSPORT"] = self.put("transport.py", TRANSPORT, 0o700)
        self.env["COMPARE_HOSTS_SECRETS"] = self.put("secrets.py", SECRETS, 0o700)

    def answer(self, project, document=None, raw=None, code=None):
        if raw is None:
            raw = "Some words of the transport\nCOMPARE-HOSTS " + text_of(document or made_up(), project) + "\r\n"
        self.put("answer-" + project, raw)
        if code is not None:
            self.put("code-" + project, str(code))

    def looks(self):
        """The files that the looks for secrets wrote, by name."""
        return sorted(
            name for _, _, names in os.walk(self.path("out")) for name in names if name.endswith("-secrets.json")
        )

    def read(self, name):
        with open(self.path(name), encoding="utf-8") as handle:
            return handle.read()

    def test_a_spool_that_is_named_is_passed_on(self):
        self.answer(ARM[0])
        code, lines = self.run_it(
            "collect", ARM[0], "--system", "linux/arm64", "--out", self.path("a.json"), "--spool", "/x"
        )
        self.assertEqual(code, 0, lines)
        self.assertEqual(self.read(f"transport-{ARM[0]}.args").split("\n")[-2:], ["--spool", "/x"])

    def test_collect_writes_the_document_and_sends_the_collector(self):
        self.answer(ARM[0])
        code, lines = self.run_it(
            "collect", ARM[0], "--system", "linux/arm64", "--out", self.path("a.json"), "--timeout", "7"
        )
        self.assertEqual(code, 0, lines)
        self.assertEqual(json.loads(self.read("a.json")), json.loads(text_of(made_up())))
        self.assertEqual(self.read(f"transport-{ARM[0]}.args").split("\n"), ["script", ARM[0], "--timeout", "7"])
        script = self.read("script-" + ARM[0])
        self.assertEqual(
            subprocess.run(["/bin/bash", "-n"], input=script, text=True, capture_output=True).returncode, 0
        )
        self.assertIn('sudo -n python3 -I - "$PATH" "$login"', script)
        source = script.split("<<'COMPARE_HOSTS_END'\n", 1)[1].rsplit("COMPARE_HOSTS_END\n", 1)[0]
        sent: dict[str, Any] = {"__name__": "sent"}
        exec(compile(source, "sent", "exec"), sent)  # noqa: S102  # The source that is sent to a host, run here
        self.assertEqual(sent["LISTS"]["project"], ARM[0])
        self.assertIn("/home/ubuntu/.rustup/toolchains", [t["path"] for t in sent["LISTS"]["trees"]])
        self.assertFalse(any(t["path"].startswith("C:") for t in sent["LISTS"]["trees"]))
        self.assertTrue(sent["LISTS"]["unhashed"])

    def test_what_the_transport_gives_is_refused_when_it_is_not_a_whole_document(self):
        whole = "COMPARE-HOSTS " + text_of(made_up()) + "\n"
        cases = {
            "another project": {"document": made_up(), "raw": "COMPARE-HOSTS " + text_of(made_up(), ARM[1])},
            "no project": {"raw": "COMPARE-HOSTS " + text_of(made_up(), None)},
            "the transport failed": {"raw": whole, "code": 3},
            "no document": {"raw": "nothing here\n"},
            "cut": {"raw": whole[:200]},
            "two documents": {"raw": whole + whole},
            "another system": {"document": made_up("linux/amd64")},
            "no answer": {"raw": ""},
        }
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
        cases = [
            ["collect", "agentspace", "--system", "linux/arm64", *out],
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
            ["nothing"],
        ]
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
        self.assertEqual(
            sorted(self.read("secrets.log").splitlines()), sorted(f"{c} {p}" for c in ("look", "judge") for p in ARM)
        )
        self.assertTrue(os.path.exists(self.path("out", ARM[0] + ".json")))
        self.assertEqual(self.looks(), [f"{project}-secrets.json" for project in ARM])
        for project in ARM:
            os.remove(self.path("out", project + ".json"))
        self.assertEqual(
            self.run_it("pair", *ARM, "--out", self.path("out"))[0], 0, "A second run met the first one's file"
        )
        self.assertEqual(len(self.looks()), 4)

    def test_an_answer_that_is_there_already_is_refused_before_anything_runs(self):
        for project in ARM:
            self.answer(project)
        old = self.put("a.json", "an older answer")
        code, lines = self.run_it("collect", ARM[0], "--system", "linux/arm64", "--out", old)
        self.assertEqual((code, lines), (2, [f"Refused: {old} exists already"]))
        for project in ARM:
            with self.subTest(project):
                older = self.put(f"{project}/{project}.json", "an older answer")
                code, lines = self.run_it("pair", *ARM, "--out", self.path(project))
                self.assertEqual((code, lines), (2, [f"Refused: {older} exists already"]))
                self.assertEqual(self.read(older), "an older answer")
        self.assertEqual(self.read("a.json"), "an older answer")
        self.assertFalse([n for n in os.listdir(self.dir) if n.startswith(("transport-", "script-"))])
        self.assertFalse(os.path.exists(self.path("secrets.log")))

    def test_pair_exits_with_the_worst(self):
        other = made_up()
        fields_of(other, "files", "thing one")["value"] = "planted"
        cases = [
            ({}, {}, 0),
            ({"judge-" + ARM[1]: 1}, {}, 1),
            ({"look-" + ARM[0]: 2}, {}, 2),
            ({"judge-" + ARM[0]: 77}, {}, 2),
            ({}, {ARM[1]: other}, 1),
            ({"judge-" + ARM[0]: 2}, {ARM[1]: other}, 2),
        ]
        for number, (codes, documents, wanted) in enumerate(cases):
            with self.subTest(number=number):
                for name in os.listdir(self.dir):
                    if name.startswith(("judge-", "look-")):
                        os.remove(self.path(name))
                for name, value in codes.items():
                    self.put(name, str(value))
                for project in ARM:
                    self.answer(project, documents.get(project))
                code, lines = self.run_it("pair", *ARM, "--out", self.path(f"out{number}"))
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

    def run(self, argv, ok=(0,), cwd=None):
        line = " ".join([os.path.basename(argv[0]), *argv[1:]])
        for start, text in self.answers.items():
            if line.startswith(start):
                return text
        raise linux.Failed(f"There is no {os.path.basename(argv[0])}")


def hidden(line, word):
    return f"#{hashlib.sha256(line.encode()).hexdigest()[:16]} {word}"


class Collector(Case):
    def tree(self, name, host="ip-10-0-1-2", project=ARM[0], instance="i-0123456789abcdef0"):
        top = name
        self.put(f"{top}/etc/hostname", host + "\n", 0o640)
        self.put(
            f"{top}/etc/agentspace/who",
            f"{project} {host}.us-east-2.compute.internal 10.0.1.2 {instance}\n"
            if host == "ip-10-0-1-2"
            else f"{project} {host}.us-east-2.compute.internal 10.0.3.4 {instance}\n",
        )
        self.put(f"{top}/etc/shadow", "made-up")
        self.put(f"{top}/etc/closed", "made-up", 0o000)
        self.put(f"{top}/etc/openssl.cnf", "made-up")
        self.put(f"{top}/home/ubuntu/.cache/big", "made-up")
        self.put(f"{top}/var/lib/dpkg/info/openssl.list", "/etc/openssl.cnf\n/usr/share/x\n")
        os.symlink("/usr/share/zoneinfo/Etc/UTC", self.path(top, "etc", "localtime"))
        os.mkfifo(self.path(top, "etc", "pipe"))
        return self.path(top)

    LISTED = {"unhashed": [{"pattern": "^/etc/shadow$"}], "trees": [{"path": "/home/ubuntu/.cache"}]}

    def test_a_file_too_large_to_take_is_unreadable(self):
        self.put("made/etc/big", "made-up")
        self.assertGreater(linux.MOST_HASHED, 512 * 1024 * 1024, "Claude Code's program would not be compared")
        before, linux.MOST_HASHED = linux.MOST_HASHED, 3
        try:
            fields = dict(linux.files(linux.Host({}, top=self.path("made"), name="x")))["/etc/big"]
        finally:
            linux.MOST_HASHED = before
        self.assertEqual((fields["sha256"], fields["state"], fields["size"]), ("too large to take", "unreadable", "7"))

    STAND_IN = (
        "#!/usr/bin/python3 -I\nimport os, sys\nprint('Usage of x on zzhost:', sys.argv[1:], os.environ.get('HOME'))\n"
        "print(sorted(k for k in os.environ if k != 'LC_CTYPE'), os.getcwd())\n"
    )

    def test_the_boards_program_is_asked_its_help_with_no_environment(self):
        program = "made" + linux.LOCALSWIM
        self.put(program, self.STAND_IN, 0o700)
        made = linux.Host({}, top=self.path("made"), name="zzhost")
        os.environ["ZQ_MADE_UP_TOKEN"] = "made-up"
        try:
            rows = dict(linux.tools(made))
        finally:
            del os.environ["ZQ_MADE_UP_TOKEN"]
        said = "Usage of x on <host>: ['--help'] /nonexistent\n['HOME'] /\n"
        self.assertEqual(rows["localswim help"], {"sha256": hashlib.sha256(said.encode()).hexdigest()})
        for name, text in (
            ("fails", "#!/bin/sh\necho usage\nexit 3\n"),
            ("says nothing", "#!/bin/sh\n"),
            ("empty", ""),
        ):
            with self.subTest(name):
                self.put(program, text, 0o700)
                self.assertEqual(dict(linux.tools(made))["localswim help"], {"state": "unreadable"})

    def walk(self, top, host, project):
        made = linux.Host({**self.LISTED, "project": project}, top=top, name=host)
        return dict(linux.files(made))

    def test_the_walk(self):
        rows = self.walk(self.tree("one"), "ip-10-0-1-2", ARM[0])
        self.assertEqual(rows["/etc/hostname"]["sha256"], hashlib.sha256(b"<host>\n").hexdigest())
        self.assertEqual(
            rows["/etc/agentspace/who"]["sha256"], hashlib.sha256(b"<project> <host> <host> <instance>\n").hexdigest()
        )
        self.assertEqual(rows["/etc/shadow"]["type"], "file")
        self.assertEqual(rows["/etc/shadow"]["empty"], "no")
        self.assertNotIn("empty", rows["/etc/hostname"])
        self.assertNotIn("sha256", rows["/etc/shadow"])
        self.assertNotIn("size", rows["/etc/shadow"], "The length of a secret was told")
        sized = {"unhashed": [{"pattern": "^/etc/shadow$", "size": True}]}
        self.assertEqual(
            dict(linux.files(linux.Host(sized, top=self.path("one"), name="x")))["/etc/shadow"]["size"], "7"
        )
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
        texts = {
            "one": head % 1 + rule,
            "later": head % 2 + rule,
            "more": head % 1 + rule + "x ALL=(ALL) NOPASSWD:ALL\n",
            "hidden": (head % 1).rstrip() + "; x ALL=(ALL) NOPASSWD:ALL\n" + rule,
        }
        hashes = {}
        for name, text in texts.items():
            self.put(f"{name}/etc/sudoers.d/90-cloud-init-users", text)
            made = linux.Host({"timed": shipped}, top=self.path(name), name="x")
            hashes[name] = dict(linux.files(made))["/etc/sudoers.d/90-cloud-init-users"]["sha256"]
        self.assertEqual(hashes["one"], hashes["later"])
        self.assertEqual(len({hashes[n] for n in ("one", "more", "hidden")}), 3)

    def test_the_same_lines_in_another_order_are_the_same_in_a_listed_file_alone(self):
        shipped = compare.read_lists(compare.LISTS)["unordered"]
        name = "/opt/aws/amazon-cloudwatch-agent/etc/amazon-cloudwatch-agent.yaml"
        texts = {
            "one": "a:\n - x\n - y\n",
            "two": "a:\n - y\n - x\n",
            "less": "a:\n - x\n",
            "twice": "a:\n - x\n - x\n - y\n",
        }
        hashes, others = {}, {}
        for side, text in texts.items():
            self.put(side + name, text)
            self.put(side + "/etc/other.yaml", text)
            rows = dict(linux.files(linux.Host({"unordered": shipped}, top=self.path(side), name="x")))
            hashes[side], others[side] = rows[name]["sha256"], rows["/etc/other.yaml"]["sha256"]
        self.assertEqual(hashes["one"], hashes["two"])
        self.assertEqual((len(set(hashes.values())), len(set(others.values()))), (3, 4))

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
        self.put(
            f"{home}/.local/share/fnm/node-versions/v24.1.0/installation/lib/node_modules/@openai/codex/package.json",
            '{"version": "0.9.1"}',
        )
        os.makedirs(self.path(home, ".local/share/fnm/aliases"))
        os.symlink(
            "/home/ubuntu/.local/share/fnm/node-versions/v24.1.0/installation",
            self.path(home, ".local/share/fnm/aliases/default"),
        )
        os.makedirs(self.path(home, ".local/bin"))
        os.symlink("/home/ubuntu/.local/share/claude/versions/2.0.5", self.path(home, ".local/bin/claude"))
        toolchain = f"{home}/.rustup/toolchains/stable-aarch64-unknown-linux-gnu/lib/rustlib"
        self.put(
            f"{toolchain}/multirust-channel-manifest.toml",
            '[pkg.cargo]\nversion = "0"\n[pkg.rustc]\nversion = "1.90.0 (abc 2026-01-01)"\n',
        )
        self.put(
            f"{toolchain}/components", "rustc-aarch64-unknown-linux-gnu\nclippy-preview-aarch64-unknown-linux-gnu\n"
        )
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
        made = Canned(
            {}, top=self.path("made"), name="x", answers=answers, paths=("/a:/x/fnm_multishells/1_2/bin", "/b")
        )
        self.assertEqual(linux.packages(made)[0], ("libx:arm64", {"version": "1^0", "status": "ii"}))
        self.assertEqual(linux.marks(made), [("libx:arm64", {"mark": "auto"}), ("bash", {"mark": "manual"})])
        self.assertEqual(
            linux.units(made),
            [
                ("a.service", {"enabled": "enabled", "active": "active"}),
                ("snap-core-12.mount", {"enabled": "enabled", "active": "inactive", "pkg": "snaps:core"}),
            ],
        )
        self.assertEqual(linux.running(made), [("a.service", {"running": "yes"})])
        self.assertEqual(linux.timers(made), [("b.timer", {"starts": "b.service"})])
        self.assertEqual(linux.sshd(made), [("hostkey", {"value": "/a; /b"}), ("port", {"value": "22"})])
        self.assertEqual(linux.users(made)[0][1]["shell"], "/bin/bash")
        self.assertEqual(linux.users(made)[0][1]["login"], "no entry")
        self.assertEqual(linux.groups(made), [("sudo", {"gid": "27", "members": "agent,ubuntu"})])
        self.assertIn(("vm.swappiness", {"value": "10"}), linux.sysctl(made))
        self.assertEqual(linux.swap(made), [("on /swapfile", {"type": "file", "kib": "2097148", "priority": "-2"})])
        self.assertEqual(linux.fstab(made), [("/", {"line": hidden("LABEL=root / ext4 defaults 0 1", "ext4")})])
        self.assertEqual(
            linux.apt_sources(made),
            [
                (
                    "/etc/apt/sources.list.d/x.list: "
                    + hidden("deb https://user:pw@example.invalid/ stable main", "deb"),
                    {"line": "there"},
                )
            ],
        )
        self.assertEqual(
            linux.path_rows(made), [("non-login", {"value": "/a:<multishell>"}), ("login", {"value": "/b"})]
        )
        self.assertEqual(
            linux.cron(made), [("/etc/cron.d/x: " + hidden("1 * * * * root true", "true"), {"there": "yes"})]
        )
        self.assertEqual(linux.snaps(made), [("(none)", {"count": "0"})])

    SECRETS = (
        "Bearer-made-up-0001",
        "tskey-auth-made-up-0002",
        "made-up-pw-0003",
        "made-up-pw-0004",
        "made-up-pw-0005",
        "made-up-pw-0006",
        "made-up-pw-0007",
        "made-up-pw-0008",
    )

    def secret_tree(self, name, secrets):
        a, b, c, d, e, f, g, h = secrets
        self.put(
            f"{name}/etc/crontab",
            f"SHELL=/bin/sh\n"
            f"1 * * * * root /usr/bin/curl -H 'Authorization: {a}' https://example.invalid/\n"
            f"@reboot root /usr/bin/tailscale up --auth-key {b}\n",
        )
        self.put(f"{name}/etc/cron.d/x", f"PASSWORD={c}\n3 * * * * root DB_PASS={d} /usr/bin/true\n")
        self.put(f"{name}/var/spool/cron/crontabs/ubuntu", f"4 * * * * /usr/bin/mysql --password {e}\n")
        self.put(
            f"{name}/etc/fstab",
            f"//srv/share /mnt/x cifs user=a,pass={f} 0 0\ncurlftpfs#a:{g}@srv /mnt/y fuse rw 0 0\n",
        )
        self.put(f"{name}/etc/apt/sources.list", f"deb https://srv/{h}/ stable main\n")
        return Canned(
            {},
            top=self.path(name),
            name="zzhost",
            answers={"sshd -T": f"setenv TOKEN={a}\nauthorizedkeyscommand /usr/bin/k --key {b}\nforcecommand none\n"},
        )

    def test_no_line_that_may_hold_a_secret_is_printed(self):
        made = self.secret_tree("one", self.SECRETS)
        sections = [
            ("cron", linux.cron),
            ("fstab", linux.fstab),
            ("apt-sources", linux.apt_sources),
            ("sshd", linux.sshd),
        ]
        text = json.dumps(linux.document(made, "linux/arm64", sections))
        for secret in self.SECRETS:
            self.assertNotIn(secret, text)
        for shown in (
            "/usr/bin/curl",
            "/usr/bin/tailscale",
            "/usr/bin/mysql",
            "SHELL=",
            "PASSWORD=",
            "/mnt/x",
            "cifs",
            "/usr/bin/k",
            "TOKEN=",
        ):
            self.assertIn(shown, text)
        masked = fleet.mask(text)
        for _, key in [row for rows, _, _ in json.loads(text)["sections"] for row in rows]:
            for found in re.findall(r"#[0-9a-f]{16}", key):
                self.assertIn(found, masked, "The mask took a line's hash")
        self.assertEqual(dict(linux.sshd(made))["forcecommand"], {"value": "none"})

    def test_a_line_that_changes_is_still_seen(self):
        other = tuple(secret + "x" for secret in self.SECRETS)
        first, second = self.secret_tree("one", self.SECRETS), self.secret_tree("two", other)
        for function, count in ((linux.cron, 5), (linux.apt_sources, 1)):
            one, two = ({key for key, _ in function(made)} for made in (first, second))
            self.assertEqual(len(one - two), count, function.__name__)
        for function in (linux.fstab, linux.sshd):
            one, two = (dict(function(made)) for made in (first, second))
            self.assertEqual(one.keys(), two.keys())
            self.assertEqual(
                sorted(k for k in one if one[k] != two[k]),
                ["/mnt/x", "/mnt/y"] if function is linux.fstab else ["authorizedkeyscommand", "setenv"],
            )

    def test_the_word_of_a_crontabs_line(self):
        cases = {
            ("1 2 3 4 5 root /a/b -x", 1): "/a/b",
            ("1 2 3 4 5 /a/b -x", 0): "/a/b",
            ("@daily root run", 1): "run",
            ("@daily run", 0): "run",
            ("A_B = secret", 1): "A_B=",
            ("1 2 3 4 5 root", 1): "(a line)",
            ("1 2 3 4 5 root X=secret cmd", 1): "(a line)",
            ("1 2 3 4 5 root [ -x y ]", 1): "(a line)",
        }
        for (line, with_user), wanted in cases.items():
            self.assertEqual(linux.command_word(line, with_user), wanted, line)

    def test_a_login_is_told_as_locked_empty_or_set_and_no_more(self):
        self.put("made/etc/passwd", "".join(f"{n}:x:1:1::/:/bin/sh\n" for n in ("a", "b", "c", "d", "e")))
        self.put("made/etc/shadow", "a:!:1::::::\nb:*:1::::::\nc::1::::::\nd:$y$made-up-hash:1::::::\n")
        rows = linux.users(linux.Host({}, top=self.path("made"), name="x"))
        self.assertEqual([fields["login"] for _, fields in rows], ["locked", "locked", "empty", "set", "no entry"])
        self.assertNotIn("made-up-hash", json.dumps(rows))

    def test_a_network_file_that_differs_by_more_than_the_mac_is_a_fault(self):
        key = "/etc/netplan/50-cloud-init.yaml"

        def document(name, mac, setting):
            self.put(f"{name}{key}", f"ethernets:\n  ens5:\n    match: {{macaddress: '{mac}'}}\n    {setting}: true\n")
            made = made_up()
            rows = linux.files(linux.Host({}, top=self.path(name), name="zzhost"))
            made["sections"]["files"][0].append([dict(rows)[key], key])
            return made

        one = document("one", "0a:00:00:00:00:01", "dhcp4")
        self.assertEqual(self.compare_two(one, document("two", "0a:00:00:00:00:02", "dhcp4"))[0], 0)
        code, lines = self.compare_two(one, document("three", "0a:00:00:00:00:02", "dhcp6"))
        self.assertEqual(code, 1, lines)
        self.assertTrue(self.faults(lines)[0].startswith(f"Fault: files {key}: rest differs"), lines)

    def test_a_toolchain_whose_version_is_not_found_is_unreadable(self):
        lib = "made/home/ubuntu/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib"
        self.put(f"{lib}/multirust-channel-manifest.toml", '[pkg.cargo]\nversion = "0"\n')
        rows = dict(linux.tools(linux.Host({}, top=self.path("made"), name="x")))
        self.assertEqual(rows["rust stable"], {"state": "unreadable"})

    def test_a_failed_section_says_so_and_holds_nothing_of_the_host(self):
        def fails(host):
            raise ValueError("what a file holds")

        def refused(host):
            raise linux.Failed("There is no such program")

        made = linux.Host({}, top=self.path("none"), name="x")
        document = linux.document(
            made,
            "linux/arm64",
            [("a", fails), ("b", refused), ("c", lambda host: []), ("files", lambda host: host.read("/none"))],
        )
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
        self.assertEqual(system, "linux/arm64")
        named = linux.Host({"project": ARM[1]}, top=made.top, name="x")
        sent = json.dumps(linux.document(named, "linux/arm64", [("files", linux.files)]))
        self.assertEqual(
            compare.project_of(fleet.mask(sent), "it"), ARM[1], "The project was taken for a name of the host"
        )
        self.assertIn("/etc/openssl.cnf", [key for key, _ in sections["files"][0]])


# ---- The Windows collector, as far as Linux can run it ----------------------------------------------------------------


@unittest.skipUnless(PWSH, "There is no pwsh here")
class Windows(Case):
    def pwsh(self, text):
        script = self.put("try.ps1", f"$ErrorActionPreference = 'Stop'\n. '{WINDOWS_SCRIPT}'\n{text}\n")
        assert PWSH
        done = subprocess.run(
            [PWSH, "-NoProfile", "-NonInteractive", "-File", script],
            capture_output=True,
            text=True,
            timeout=120,
            env=self.env,
            cwd=self.dir,
        )
        self.assertEqual(done.returncode, 0, done.stderr[-2000:])
        return done.stdout.splitlines()

    def test_it_parses_and_its_names_are_no_alias(self):
        script = self.put(
            "parse.ps1",
            "$t = $null; $e = $null\n"
            "$parser = [System.Management.Automation.Language.Parser]\n"
            f"[void]$parser::ParseFile('{WINDOWS_SCRIPT}', [ref]$t, [ref]$e)\n"
            "exit $e.Count\n",
        )
        check = os.path.join(HERE, "check-alias-names.ps1")
        for argv in ([script], [check, WINDOWS_SCRIPT]):
            assert PWSH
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
        self.put("tree/one/ssh_host_x_key", "made-up")
        out = self.pwsh(f"""
Set-CompareNames 'EC2AMAZ-ABC123' @() '' ''
$root = '{self.path("tree")}'
[void]$script:trees.Add($root + '/cache')
$script:unhashed = @('^.*/\\.claude\\.json$', '^.*/ssh_host_x_key$')
$script:sized = @('^.*/ssh_host_x_key$')
$rows = [System.Collections.Generic.List[object]]::new()
Get-CompareFiles $rows @($root, ($root + '/not-there'))
ConvertTo-Json -InputObject $rows -Depth 5 -Compress""")
        rows = {key: fields for fields, key in json.loads(out[-1])}
        rows = {key[len(self.path("tree")) :]: fields for key, fields in rows.items()}
        self.assertEqual(rows["/one/<host>.txt"]["sha256"], hashlib.sha256(b"made-up of <host>\n").hexdigest())
        self.assertNotIn("sha256", rows["/one/.claude.json"])
        self.assertNotIn("size", rows["/one/.claude.json"], "The length of a secret was told")
        self.assertEqual((rows["/one/.claude.json"]["empty"], rows["/one/ssh_host_x_key"]["empty"]), ("no", "no"))
        self.assertNotIn("empty", rows["/one/<host>.txt"])
        self.assertEqual(rows["/one/ssh_host_x_key"]["size"], "7")
        self.assertNotIn("sha256", rows["/one/ssh_host_x_key"])
        self.assertEqual(rows["/cache"]["inside"], "not walked")
        self.assertNotIn("/cache/big", rows)

    def test_a_file_too_large_or_with_an_unreadable_acl_is_unreadable(self):
        self.put("big", "made-up")
        out = self.pwsh(f"""
function Get-Acl {{ param($LiteralPath) throw 'no right to it' }}
$item = Get-Item -LiteralPath '{self.path("big")}'
ConvertTo-Json -Compress (Get-CompareEntry $item)
function Get-Acl {{ param($LiteralPath)
    $acl = [pscustomobject]@{{}}
    $acl | Add-Member ScriptMethod GetOwner {{ param($t) [pscustomobject]@{{ Value = 'S-1-5-32-544' }} }}
    $acl | Add-Member ScriptMethod GetSecurityDescriptorSddlForm {{ param($s) 'D:' }}
    $acl }}
ConvertTo-Json -Compress (Get-CompareEntry $item)
$mostHashed -ge 512MB
$mostHashed = 3
ConvertTo-Json -Compress (Get-CompareEntry $item)""")
        closed, whole, large = (json.loads(out[n]) for n in (0, 1, 3))
        self.assertEqual((closed["owner"], closed["acl"], closed["state"]), ("unreadable",) * 3)
        self.assertNotIn("state", whole)
        self.assertEqual(out[2], "True", "Claude Code's program would not be compared")
        self.assertEqual((large["sha256"], large["state"]), ("too large to take", "unreadable"))

    def test_a_variable_or_a_value_that_names_a_secret_is_told_as_set_or_empty(self):
        secret = (
            "GH_TOKEN",
            "x_secret",
            "DB_PASSWD",
            "Passwords",
            "OPENAI_API_KEY",
            "AWS_ACCESS_KEY_ID",
            "GITHUB_PAT",
            "PAT",
            "SSHPASS",
            "KEY_PASSPHRASE",
            "npm_auth",
            "GIT_CREDENTIAL_X",
            "DB_CONNECTION_STRING",
            "X_CONNSTR",
            "X_CONN_STR",
            "AuthKey",
        )
        plain = ("Path", "PSModulePath", "PATHEXT", "XAUTHORITY", "AUTHOR", "OS")
        given = "".join(f"'{n}' = 'made-up-value'; " for n in secret + plain) + "'EMPTY_TOKEN' = ''"
        rows = self.rows_of(f"""
$rows = [System.Collections.Generic.List[object]]::new()
Get-CompareVariables $rows 'Machine' @{{ {given} }}
function Test-Path {{ param($LiteralPath) $true }}
function Get-Item {{ param($LiteralPath)
    $key = [pscustomobject]@{{ Name = 'HKLM\\K' }}
    $key | Add-Member ScriptMethod GetValueNames {{ 'AuthKey', 'ClientSecret', 'Unset_PAT', 'Other' }}
    $key | Add-Member ScriptMethod GetValue {{ param($n) if ($n -eq 'Unset_PAT') {{ '' }} else {{ 'made-up-value' }} }}
    $key }}
function Get-ChildItem {{ param($LiteralPath, [switch]$Recurse) }}
Get-CompareKeyTree $rows 'HKLM:\\K'""")
        hashed = hashlib.sha256(b"made-up-value").hexdigest()
        for name in secret:
            self.assertEqual(rows["Machine " + name], {"there": "yes", "value": "set"}, name)
        for name in plain:
            self.assertEqual(rows["Machine " + name], {"there": "yes", "hash": hashed}, name)
        self.assertEqual(rows["Machine EMPTY_TOKEN"], {"there": "yes", "value": "empty"})
        self.assertEqual(rows["HKLM/K : AuthKey"], {"there": "yes", "value": "set"})
        self.assertEqual(rows["HKLM/K : ClientSecret"], {"there": "yes", "value": "set"})
        self.assertEqual(rows["HKLM/K : Unset_PAT"], {"there": "yes", "value": "empty"})
        self.assertEqual(rows["HKLM/K : Other"], {"there": "yes", "hash": hashed})
        look = re.search(r"(?s)\$spEnvironmentName = (.*?)\n\n", self.look_for_secrets()).group(1)  # pyright: ignore[reportOptionalMemberAccess]  # With none, the test fails
        with open(WINDOWS_SCRIPT, encoding="utf-8") as handle:
            collector = handle.read()
        for word in "".join(re.findall(r"'([^']*)'", look)).split("|"):
            self.assertIn(
                word,
                "".join(re.findall(r"'([^']*)'", collector.split("$script:secretName = ")[1][:300])),
                "A word of the look for secrets is not in the collector's pattern",
            )

    def look_for_secrets(self):
        with open(os.path.join(HERE, "live", "secret-places-windows.ps1"), encoding="utf-8") as handle:
            return handle.read().split("$before = ")[0]

    def test_sshds_commands_are_hidden_as_on_linux(self):
        lines = [
            "setenv TOKEN=made-up-0001",
            "forcecommand /usr/bin/k --key made-up-0002",
            "authorizedkeyscommand none",
            'authorizedprincipalscommand "C:/x y/a.exe" made-up-0003',
            "port 22",
        ]
        given = ",".join("'" + line + "'" for line in lines)
        rows = self.rows_of(f"""
function Invoke-CompareProgram {{ @({given}) -join "`n" }}
$rows = [System.Collections.Generic.List[object]]::new()
Get-CompareSshd $rows""")
        self.assertNotIn("made-up", json.dumps(rows))
        self.assertEqual(rows["setenv"]["value"], hidden(lines[0], "TOKEN="))
        self.assertEqual(rows["forcecommand"]["value"], hidden(lines[1], "/usr/bin/k"))
        self.assertEqual(rows["authorizedkeyscommand"]["value"], "none")
        self.assertEqual(rows["authorizedprincipalscommand"]["value"], hidden(lines[3], "(a line)"))
        self.assertEqual(rows["port"]["value"], "22")

    def test_the_boards_program_is_asked_its_help_with_no_environment(self):
        seen = self.path("env.txt")
        program = self.put("localswim", f"#!/bin/sh\n/usr/bin/env > '{seen}'\necho \"Usage $1 on zzhost\"\n", 0o700)
        self.env["ZQ_MADE_UP_TOKEN"] = "made-up"
        rows = self.rows_of(f"""
Set-CompareNames 'zzhost' @() '' ''
$script:localswim = '{program}'
$rows = [System.Collections.Generic.List[object]]::new()
Get-CompareTools $rows""")
        said = hashlib.sha256(b"Usage --help on <host>\n").hexdigest()
        self.assertEqual(rows["localswim help"], {"sha256": said})
        with open(seen, encoding="utf-8") as handle:
            given = dict(line.split("=", 1) for line in handle.read().splitlines())
        self.assertNotIn("ZQ_MADE_UP_TOKEN", given)
        self.assertEqual(
            set(given) - {"PWD", "SHLVL", "_", "OLDPWD"}, {"USERPROFILE", "HOME", "APPDATA", "LOCALAPPDATA"}
        )
        self.assertEqual(given["USERPROFILE"], "C:\\nonexistent")
        for name, text in (("fails", "#!/bin/sh\necho usage\nexit 3\n"), ("says nothing", "#!/bin/sh\n")):
            with self.subTest(name):
                self.put("localswim", text, 0o700)
                rows = self.rows_of(f"""
$rows = [System.Collections.Generic.List[object]]::new()
Add-CompareHelp $rows 'localswim help' '{program}'""")
                self.assertEqual(rows["localswim help"], {"state": "unreadable"})

    def test_the_program_a_command_starts(self):
        cases = {
            '"C:\\Program Files\\x y\\a.exe" --password made-up': "C:\\Program Files\\x y\\a.exe",
            "C:\\Program Files (x86)\\x\\a.exe -k made-up": "C:\\Program Files (x86)\\x\\a.exe",
            "%windir%\\system32\\b.EXE made-up": "%windir%\\system32\\b.EXE",
            "C:\\x\\cmd /c made-up C:\\y\\a.exe": "C:\\x\\cmd",
            "C:\\x\\run -p made-up a.exe": "C:\\x\\run",
            "tool.exe made-up": "tool.exe",
            "KEY=made-up tool": "(a command)",
            "svchost -k netsvcs": "svchost",
        }
        given = ",".join("'" + line.replace("'", "''") + "'" for line in cases)
        out = self.pwsh(f"foreach ($line in @({given})) {{ Get-CompareCommandWord $line }}")
        self.assertEqual(out, list(cases.values()))

    def rows_of(self, text):
        """The rows that a section's function gives, with the cmdlets that `text` stands in for."""
        out = self.pwsh(text + "\nConvertTo-Json -InputObject $rows -Depth 5 -Compress")
        return {key: fields for fields, key in json.loads(out[-1])}

    SERVICES = r"""
function Get-CimInstance { param($ClassName) foreach ($one in @(
    @('a', '"C:\x\a.exe" --password SECRET'), @('b', 'C:\x\b.exe --auth-key SECRET'),
    @('d', '"C:\ProgramData\Microsoft\Windows Defender\Platform\VERSION\MsMpEng.exe"'), @('e', ''))) {
    [pscustomobject]@{ Name = $one[0]; PathName = $one[1]; StartMode = 'Auto'; DelayedAutoStart = $false
        State = 'Running'; StartName = 'LocalSystem' } } }
function Get-ScheduledTask {
    [pscustomobject]@{ TaskPath = '\agentspace\'; TaskName = 't'; State = 'Ready'; Triggers = $null  # As Windows gives a task with none.
        Principal = [pscustomobject]@{ UserId = 'agent'; GroupId = ''; RunLevel = 'Limited' }
        Actions = @([pscustomobject]@{ Execute = 'C:\x\pwsh.exe'; Arguments = '-Header "Authorization: SECRET"' },
            [pscustomobject]@{ ClassId = 'x' }) } }
$rows = [System.Collections.Generic.List[object]]::new()
Get-CompareServices $rows
Get-CompareTasks $rows"""

    def test_no_command_or_argument_of_a_task_or_a_service_is_printed(self):
        first = self.rows_of(self.SERVICES.replace("SECRET", "made-up-0001").replace("VERSION", "4.18.1.2-0"))
        second = self.rows_of(self.SERVICES.replace("SECRET", "made-up-0002").replace("VERSION", "4.18.3.4-0"))
        for rows in (first, second):
            self.assertNotIn("made-up", json.dumps(rows))
        self.assertRegex(first["a"]["command"], r"^#[0-9a-f]{16} C:\\x\\a\.exe$")
        self.assertRegex(first["b"]["command"], r"^#[0-9a-f]{16} C:\\x\\b\.exe$")
        self.assertRegex(first["/agentspace/t"]["action"], r"^#[0-9a-f]{16} C:\\x\\pwsh\.exe ; a handler$")
        self.assertEqual(first["e"]["command"], "")
        for key, field in (("a", "command"), ("b", "command"), ("/agentspace/t", "action")):
            self.assertNotEqual(first[key][field], second[key][field], key)
        a, b = first["d"]["command"], second["d"]["command"]
        self.assertNotEqual(a, b)
        self.assertEqual(a.split(" ")[0], b.split(" ")[0], "Defender's version folder changed the hash")
        self.assertIn("4^18^1^2-0", a)

    FIREWALL = r"""
function Get-NetFirewallRule { foreach ($id in 'one', 'two') {
    [pscustomobject]@{ InstanceID = $id; DisplayName = $id; Direction = 'Inbound'; Enabled = 'True'; Action = 'Allow'
        Profile = 'Any' } } }
function Get-NetFirewallPortFilter { param([switch]$All) if (-not $All) { throw 'one by one' }
    [pscustomobject]@{ InstanceID = 'one'; Protocol = 'TCP'; LocalPort = @('3389', '22'); RemotePort = 'Any' } }
function Get-NetFirewallAddressFilter { param([switch]$All) if (-not $All) { throw 'one by one' }
    [pscustomobject]@{ InstanceID = 'one'; LocalAddress = 'Any'; RemoteAddress = @('10.0.1.2', 'LocalSubnet') } }
function Get-NetFirewallApplicationFilter { param([switch]$All) if (-not $All) { throw 'one by one' }
    [pscustomobject]@{ InstanceID = 'one'; Program = 'C:\x\a.exe' } }
$rows = [System.Collections.Generic.List[object]]::new()
Get-CompareFirewall $rows"""

    def test_a_firewall_rule_says_what_it_allows(self):
        rows = self.rows_of(self.FIREWALL)
        self.assertEqual(
            rows["one | Inbound"],
            {
                "enabled": "True",
                "action": "Allow",
                "profile": "Any",
                "protocol": "TCP",
                "localPort": "22,3389",
                "remotePort": "Any",
                "localAddress": "Any",
                "remoteAddress": "10^0^1^2,LocalSubnet",
                "program": "C:\\x\\a.exe",
            },
        )
        self.assertEqual(rows["two | Inbound"]["state"], "unreadable", "A rule with no filters")

    def test_a_program_that_tells_no_version_is_unreadable(self):
        self.put("tool.exe", "made-up")
        out = self.pwsh(f"""
function Invoke-CompareProgram {{ '' }}
try {{ Get-CompareVersion '{self.path("tool.exe")}'; 'told' }} catch {{ 'unreadable' }}""")
        self.assertEqual(out, ["unreadable"])

    def test_a_failed_section_is_said_and_the_line_is_read_by_the_comparer(self):
        out = self.pwsh("""
Get-CompareDocument ([ordered]@{
    files = { param($rows) Add-CompareRow $rows 'C:/x' ([ordered]@{ value = 'password: a' }) }
    sshd = { param($rows) Add-CompareRow $rows 'a' ([ordered]@{ value = 'b' }); throw 'what a file holds' }
    time = { param($rows) }
})""")
        self.assertTrue(out[-1].startswith("COMPARE-HOSTS "))
        self.assertNotIn("what a file holds", out[-1])
        system, sections = compare.parse(out[-1][len("COMPARE-HOSTS ") :], "it")
        self.assertEqual(system, "windows/amd64")
        self.assertEqual(sections["files"], ([("C:/x", {"value": "password: a"})], ""))
        self.assertEqual(sections["sshd"], ([], "It failed: RuntimeException"))
        self.assertEqual(sections["time"], ([], "It found nothing"))
        with self.assertRaises(compare.Refused):
            compare.project_of(out[-1][len("COMPARE-HOSTS ") :], "it")
        compare.parse(fleet.mask(out[-1][len("COMPARE-HOSTS ") :]), "it, masked")

    def test_the_sent_script_run_off_windows_fails_its_sections_and_compares_as_nothing(self):
        lists = compare.read_lists(compare.LISTS)
        sent = self.put("sent.ps1", compare.collector("windows/amd64", "v0651-win-01a", lists))
        assert PWSH
        done = subprocess.run(
            [PWSH, "-NoProfile", "-NonInteractive", "-File", sent],
            capture_output=True,
            text=True,
            timeout=120,
            env=self.env,
            cwd=self.dir,
        )
        lines = [line for line in done.stdout.splitlines() if line.startswith("COMPARE-HOSTS ")]
        self.assertEqual(len(lines), 1, "No document came")
        document = self.put("a.json", lines[0][len("COMPARE-HOSTS ") :])
        _, sections = compare.parse(lines[0][len("COMPARE-HOSTS ") :], "it")
        self.assertEqual(sorted(sections), sorted(compare.SECTIONS["windows"]))
        # Off Windows its own address and SID cannot be read, and then no row of any section is there to hold them.
        for name, (rows, why) in sections.items():
            self.assertEqual((rows, why), ([], "It failed: RuntimeException"), name)
        self.assertEqual(compare.project_of(lines[0][len("COMPARE-HOSTS ") :], "it"), "v0651-win-01a")
        other = self.put("b.json", lines[0][len("COMPARE-HOSTS ") :].replace("v0651-win-01a", "v0651-win-01b"))
        with contextlib.redirect_stdout(io.StringIO()) as said:
            code = compare.compare(document, other, lists)
        self.assertEqual(code, 2)
        self.assertIn("Verdict: NOT COMPARED:", said.getvalue())


if __name__ == "__main__":
    unittest.main()
