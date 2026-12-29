#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of scripts/lint-rust.py (#0669, D250).

  uv run scripts/test-lint-rust.py                 Runs every test
  python3 -I scripts/test-lint-rust.py <test> ...  Runs those tests, by name

RFC 2119 keywords; the capitals are load-bearing. Linux alone, with the Windows target installed. Each test runs the check as a program, with the real cargo and this
repository's own settings, on a small workspace that it writes in a throwaway folder: under TMPDIR when that is not under
/tmp, else under the checkout's target folder. HOME is kept, since a toolchain program MUST NOT run under a moved one.

Each test also names a LOOSENED copy of the check, and MUST fail on it: a test that passes on both shows nothing.
"""

import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest import mock

sys.dont_write_bytecode = True

REPO = pathlib.Path(__file__).resolve().parent.parent
CHECK = REPO / "scripts" / "lint-rust.py"

SETTINGS = (REPO / "Cargo.toml").read_text("utf-8")
MANIFEST = '[package]\nname = "tiny"\nversion = "0.1.0"\nedition = "2024"\npublish = false\n'
LINTS = "\n[lints]\nworkspace = true\n"
LIB = """//! A small crate.

/// Half of `n`, when it is even.
pub fn half(n: u32) -> Option<u32> {
    n.is_multiple_of(2).then_some(n / 2)
}
"""
TEST = """//! A test of it.

#[test]
fn half_of_four() {
    assert_eq!(tiny::half(4).unwrap(), 2);
}
"""
UNWRAP = """
/// Half of `n`.
///
/// # Panics
/// When `n` is odd.
pub fn sure(n: u32) -> u32 {
    half(n).unwrap()
}
"""


def test_base():
    base = pathlib.Path(os.environ.get("TMPDIR") or "/tmp").resolve()
    if not base.is_relative_to("/tmp"):
        return base
    base = REPO / "target" / "lint-rust-test"
    base.mkdir(parents=True, exist_ok=True)
    return base


class Lint(unittest.TestCase):
    def setUp(self):
        self.folder = pathlib.Path(tempfile.mkdtemp(prefix="lint-rust-", dir=test_base()))
        self.addCleanup(shutil.rmtree, self.folder, True)
        self.root = self.folder / "tree"
        self.write(
            "Cargo.toml",
            '[workspace]\nmembers = ["crates/*"]\nresolver = "3"\n\n'
            + SETTINGS[SETTINGS.index("[workspace.lints.rust]") :],
        )
        self.write("Cargo.lock", 'version = 4\n\n[[package]]\nname = "tiny"\nversion = "0.1.0"\n')
        shutil.copy(REPO / "rust-toolchain.toml", self.root)
        self.write("crates/tiny/Cargo.toml", MANIFEST + LINTS)
        self.write("crates/tiny/src/lib.rs", LIB)
        self.write("crates/tiny/tests/half.rs", TEST)

    def write(self, path, text):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, "utf-8")

    def stand_in(self, name, text):
        """A program that is found before the real one of that name."""
        file = self.folder / "bin" / name
        file.parent.mkdir(exist_ok=True)
        file.write_text(f"#!/bin/sh\n{text}\n", "utf-8")
        file.chmod(0o700)

    def ran(self, check):
        env = dict(os.environ, PATH=f"{self.folder / 'bin'}{os.pathsep}{os.environ['PATH']}")
        env.pop("CARGO_TARGET_DIR", None)
        done = subprocess.run(
            [sys.executable, "-I", str(check), "--root", str(self.root)],
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=300,
        )
        return done.returncode, done.stdout.decode("utf-8", "replace")

    def assert_check(self, code, *words, loosened, without=()):
        """The check ends with `code`, says each of `words` once and none of `without`. The copy in which the first text of
        `loosened` is replaced by the second does not."""

        def right(result):
            return (
                result[0] == code
                and all(len(re.findall(w, result[1])) == 1 for w in words)
                and not any(w in result[1] for w in without)
            )

        said = self.ran(CHECK)
        self.assertTrue(right(said), f"Exit {said[0]}, not {code} with {words}:\n{said[1]}")
        text = CHECK.read_text("utf-8")
        self.assertEqual(text.count(loosened[0]), 1, "The text to loosen is not in the check once")
        copy = self.folder / "loosened.py"
        copy.write_text(text.replace(*loosened), "utf-8")
        said = self.ran(copy)
        self.assertNotIn("Traceback", said[1])
        self.assertFalse(right(said), f"The loosened check gives the same:\n{said[1]}")

    def test_a_clean_workspace_passes_with_an_unwrap_in_its_test(self):
        self.assert_check(0, "(?m)^Clean$", loosened=("if kind == PROGRAM else []", "if kind != DOCS else []"))

    def test_an_unwrap_in_a_program_fails_and_is_said_once(self):
        # Its line in Cargo.toml says `allow`: so this also shows that the rules of PROGRAMS win over it.
        self.write("crates/tiny/src/lib.rs", LIB + UNWRAP)
        self.assert_check(
            1,
            r"src/lib.rs:\d+:\d+",
            "1 clippy::unwrap_used",
            "FAILED: 1 finds",
            loosened=('    "clippy::unwrap_used"', '    "clippy::unwrap_in_result"'),
        )

    def test_a_find_that_each_run_gives_is_said_once(self):
        self.write("crates/tiny/src/lib.rs", LIB + "\nconst UNREAD: u32 = 1;\n")
        self.assert_check(
            1,
            "UNREAD` is never used",
            "FAILED: 1 finds",
            loosened=(
                'span["column_start"], message["message"]]',
                'span["column_start"], message["message"] + target]',
            ),
        )

    def test_a_warning_of_the_compiler_fails_though_cargo_ends_with_0(self):
        self.write("crates/tiny/src/lib.rs", LIB + "\nconst UNREAD: u32 = 1;\n")
        self.assert_check(
            1,
            "1 dead_code",
            loosened=("if not message or", 'if not message or not str(message["code"]).count("clippy") or'),
        )

    def test_an_exemption_without_a_reason_fails_in_a_test_too(self):
        self.write("crates/tiny/tests/half.rs", TEST + "\n#[allow(dead_code)]\nconst UNREAD: u32 = 1;\n")
        self.assert_check(
            1,
            "tests/half.rs:",
            "1 clippy::allow_attributes_without_reason",
            loosened=("for kind in RUNS]", "for kind in (PROGRAM,)]"),
        )

    def test_an_exemption_with_its_reason_passes_and_one_that_is_needed_no_more_fails(self):
        expect = '\n#[expect(clippy::unwrap_used, reason = "The caller has halved it before")]' + UNWRAP
        self.write("crates/tiny/src/lib.rs", LIB + expect)
        self.assertEqual(self.ran(CHECK)[0], 0)
        self.write("crates/tiny/src/lib.rs", LIB + expect.replace("half(n).unwrap()", "n"))
        self.assert_check(
            1,
            "1 unfulfilled_lint_expectations",
            loosened=("if not message or", 'if not message or "expectation" in message["message"] or'),
        )

    def test_code_for_windows_alone_is_checked(self):
        self.write("crates/tiny/src/lib.rs", LIB + UNWRAP.replace("pub fn", "#[cfg(windows)]\npub fn"))
        self.assert_check(
            1, "1 clippy::unwrap_used", loosened=("dict.fromkeys([host, WINDOWS])", "dict.fromkeys([host])")
        )

    def test_code_that_does_not_compile_is_a_find(self):
        self.write("crates/tiny/src/lib.rs", LIB.replace("Option<u32>", "Option<u64>"))
        self.assert_check(1, "1 E0308", loosened=('not in ("warning", "error")', 'not in ("warning",)'))

    def test_a_link_of_the_documentation_that_leads_nowhere_fails(self):
        self.write("crates/tiny/src/lib.rs", LIB.replace("Half of `n`", "[`whole`] of `n`"))
        self.assert_check(
            1, "1 rustdoc::broken_intra_doc_links", loosened=("for kind in RUNS]", "for kind in (PROGRAM, EVERYTHING)]")
        )

    def test_a_crate_that_does_not_take_the_rules_fails(self):
        self.write("crates/tiny/Cargo.toml", MANIFEST)
        self.assert_check(
            1, "crates/tiny/Cargo.toml MUST have", loosened=("[pool.submit(without_rules, cargo, root), ", "[")
        )

    def test_a_warning_of_cargo_itself_fails(self):
        self.write("crates/tiny/Cargo.toml", MANIFEST + "colour = 1\n" + LINTS)
        self.assert_check(1, "unused manifest key", loosened=('line.startswith("warning: ") and', "False and"))

    def test_a_cargo_that_cannot_run_is_no_pass_and_no_find(self):
        self.stand_in("cargo", "echo planted-words >&2; exit 9")
        self.assert_check(
            2,
            "cargo metadata, exit 9: planted-words",
            without=["Clean"],
            loosened=("return 2 if failed else 0", "return 0"),
        )

    def test_a_target_that_is_not_here_is_no_pass(self):
        self.stand_in("rustup", "true")
        self.assert_check(
            2,
            "COULD NOT RUN: x86_64-pc-windows-msvc",
            without=["Clean"],
            loosened=("for t in [WINDOWS] if t not in installed", "for t in []"),
        )

    def test_flags_in_the_environment_turn_nothing_off(self):
        self.write("crates/tiny/src/lib.rs", LIB + UNWRAP.replace("pub fn", "#[cfg(not(windows))]\npub fn"))
        for name, value in (
            ("RUSTFLAGS", "--cap-lints=allow"),
            ("CARGO_ENCODED_RUSTFLAGS", "-Awarnings"),
            ("CARGO_BUILD_RUSTFLAGS", "-Awarnings"),
            ("CARGO_BUILD_TARGET", "x86_64-pc-windows-msvc"),
            ("CLIPPY_ARGS", "-Aclippy::all"),
        ):
            with self.subTest(name), mock.patch.dict(os.environ, {name: value}):
                code, said = self.ran(CHECK)
                self.assertEqual(code, 1, said)
                self.assertIn("1 clippy::unwrap_used", said)
        with mock.patch.dict(os.environ, RUSTFLAGS="--cap-lints=allow"):
            self.assert_check(1, "1 clippy::unwrap_used", loosened=(" if not UNHEARD.fullmatch(k)", ""))

    def test_flags_in_cargos_own_settings_are_seen_since_the_known_faults_are_not_found(self):
        self.write("crates/tiny/src/lib.rs", LIB + UNWRAP)
        self.write(".cargo/config.toml", '[build]\nrustflags = ["--cap-lints=allow"]\n')
        self.assert_check(2, without=["Clean"], loosened=("    if blind:", "    if False:"))

    def test_a_clippy_that_says_nothing_is_no_pass(self):
        real = shutil.which("cargo")
        self.stand_in("cargo", f'if [ "$1" = clippy ] || [ "$1" = doc ]; then exit 0; fi; exec {real} "$@"')
        self.assert_check(2, without=["Clean"], loosened=("    if blind:", "    if False:"))

    def test_an_allow_for_a_whole_file_of_a_program_fails(self):
        self.write("crates/tiny/src/lib.rs", '#![allow(clippy::unwrap_used, reason = "Planted")]\n' + LIB + UNWRAP)
        self.assert_check(
            1, "crates/tiny/src/lib.rs:1 MUST say", loosened=(", pool.submit(whole_file_allows, root)", "")
        )

    def test_the_rules_for_programs_are_the_same_in_the_settings(self):
        """A rule that Cargo.toml says is on for the programs, and that the check does not name, would be on nowhere."""
        lints = tomllib.loads(SETTINGS)["workspace"]["lints"]
        named = set()
        for prefix, table in (("", "rust"), ("clippy::", "clippy")):
            text = SETTINGS[SETTINGS.index(f"[workspace.lints.{table}]") :].split("\n[", 1)[0]
            named |= {
                prefix + x.split(" = ")[0]
                for x in text.split("# For the programs alone", 1)[1].splitlines()[1:]
                if " = " in x
            }
        text = CHECK.read_text("utf-8")
        self.assertEqual(named, set(re.findall(r'^    "([a-z_:]+)": "', text, re.M)))
        self.assertEqual(
            {lints["clippy" if "::" in r else "rust"][r.removeprefix("clippy::")] for r in named}, {"allow"}
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)
