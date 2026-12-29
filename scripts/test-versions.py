# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of scripts/versions.py (#0673, D251 N5).

  uv run scripts/test-versions.py              Runs every test
  uv run scripts/test-versions.py <test> ...   Runs those tests, by name

RFC 2119 keywords; the capitals are load-bearing. They need git and no network: `fetch` is replaced, and one that asks for
an address with no kept answer fails the test. The answers in fixtures/versions-answers.json are the makers' own of 4:33pm
Eastern, 2026-12-29, cut down to a few versions each, and the clock of the tests stands at that time.

Each test runs the program over a small repository that it writes in a throwaway folder. LOOSENED holds copies of the program
with one part taken out, each with the test that MUST fail on it: a test that passes on both shows nothing.
"""

import contextlib
import datetime
import importlib.machinery
import io
import json
import pathlib
import subprocess
import sys
import tempfile
import types
import unittest
from typing import Any
from unittest import mock

sys.dont_write_bytecode = True

HERE = pathlib.Path(__file__).resolve().parent
SOURCE = (HERE / "versions.py").read_text("utf-8")
ANSWERS = json.loads((HERE / "fixtures" / "versions-answers.json").read_text("utf-8"))
NOW = datetime.datetime(2026, 12, 29, 21, 33, tzinfo=datetime.UTC)
FAULTS = {
    ("crates.io", "curve25519-dalek", "4.1.3"): ["RUSTSEC-2026-0620"],
    ("npm", "minimatch", "10.2.6"): ["GHSA-g3hv-75wg-m249"],
}

SERDE = '[package]\nversion = "0.1.0"\n\n[dependencies]\nserde = { version = "=1.0.230", features = ["derive"] }\n'


def locked(name, version, source="registry+https://github.com/rust-lang/crates.io-index"):
    return f'[[package]]\nname = "{name}"\nversion = "{version}"\nsource = "{source}"\n\n'


def package(**more):
    return json.dumps({"dependencies": {"bash-language-server": "5.8.1"}, **more}, indent=2)


def npm_lock(*packages):
    places = {f"node_modules/{place}": {"version": version} for place, version in packages}
    return json.dumps({"packages": {"": {"name": "ours"}, **places}})


def load(source=SOURCE) -> Any:
    """The program, from its text, with the kept answers and the clock of the tests."""
    module: Any = types.ModuleType("versions_under_test")
    module.__file__ = str(HERE / "versions.py")
    # A traceback asks for these.
    loader = importlib.machinery.SourceFileLoader(module.__name__, module.__file__)
    module.__spec__ = importlib.machinery.ModuleSpec(module.__name__, loader)
    sys.modules[module.__name__] = module
    exec(compile(source, "versions.py", "exec"), module.__dict__)  # noqa: S102  # Our own program, some part taken out
    module.asked = []

    def fetch(address, question=None):
        module.asked.append(address)
        if question:
            queries = json.loads(question)["queries"]
            found = [
                FAULTS.get((one["package"]["ecosystem"], one["package"]["name"], one["version"])) for one in queries
            ]
            return json.dumps(
                {"results": [{"vulns": [{"id": i} for i in ids]} if ids else {} for ids in found]}
            ).encode(), None
        if address not in module.answers:
            raise AssertionError(f"No answer is kept for {address}")
        text, changed = module.answers[address]
        if text is None:
            raise module.NotFoundError("The place answered 503")
        return text.encode(), datetime.datetime.fromisoformat(changed) if changed else None

    module.answers = dict(ANSWERS)
    module.fetch, module.NOW = fetch, NOW
    return module


class Versions(unittest.TestCase):
    source = SOURCE

    def setUp(self):
        self.program = load(self.source)
        kept = tempfile.TemporaryDirectory(prefix="versions-")
        self.addCleanup(kept.cleanup)
        self.root = pathlib.Path(kept.name)
        self.git("init", "-q")

    def git(self, *words):
        subprocess.run(["git", *words], cwd=self.root, check=True, capture_output=True)

    def run_it(self, files, *options):
        """Its exit code, and what it says of each kind."""
        for name, text in files.items():
            (self.root / name).parent.mkdir(parents=True, exist_ok=True)
            (self.root / name).write_text(text, "utf-8", newline="\n")
        self.git("add", "-A")
        said = io.StringIO()
        with mock.patch.object(sys, "argv", ["versions.py", "--root", str(self.root), *options]):
            with contextlib.redirect_stdout(said):
                code = self.program.main()
        self.said, kinds, kind = said.getvalue(), {}, ""
        for line in self.said.splitlines():
            if line.startswith("  "):
                kinds.setdefault(kind, []).append(line.strip())
            else:
                kind = line.partition(":")[0].partition(",")[0]
        return code, kinds

    def one(self, kinds, kind, *words):
        """One line alone is of this kind, and it holds the words."""
        self.assertEqual(len(kinds.get(kind, [])), 1, self.said)
        for word in words:
            self.assertIn(word, kinds[kind][0])

    # ---- How a pin stands

    def test_current_is_told_with_all_alone(self):
        self.assertEqual(self.run_it({"crates/a/Cargo.toml": SERDE}), (0, {}))
        code, kinds = self.run_it({}, "--all")
        self.assertEqual(code, 0)
        self.one(kinds, "Current", "serde: 1.0.230 (20 days)", "[crates/a/Cargo.toml:5]")

    def test_behind_names_both_ages(self):
        code, kinds = self.run_it({"rust-toolchain.toml": '[toolchain]\nchannel = "1.99.0"\n'})
        self.assertEqual(code, 1)
        self.one(kinds, "Behind", "Rust: 1.99.0 (89 days), and 1.101.0 (5 days) is there", "[rust-toolchain.toml:2]")

    def test_a_reason_on_the_line_or_above_keeps_a_pin(self):
        for text in ("# Behind: A trial\n{}\n", "{}  # Behind: A trial\n"):
            code, kinds = self.run_it({"rust-toolchain.toml": text.format('channel = "1.99.0"')})
            self.assertEqual(code, 0, text)
            self.one(kinds, "Kept", "1.101.0 (5 days) is there. A trial")

    def test_a_reason_further_up_keeps_nothing(self):
        code, _ = self.run_it({"rust-toolchain.toml": '# Behind: Of another\n\nchannel = "1.99.0"\n'})
        self.assertEqual(code, 1)

    def test_a_reason_with_no_words_keeps_nothing(self):
        self.assertEqual(self.run_it({"rust-toolchain.toml": '# Behind: \nchannel = "1.99.0"\n'})[0], 1)

    def test_a_young_version_waits(self):
        code, kinds = self.run_it({"check.py": '# /// script\n#   "rumdl==0.4.4",\n# ///\n'})
        self.assertEqual(code, 0)
        self.one(kinds, "Waiting", "rumdl: 0.4.4 (5 days). 0.4.5 (0 days) is not 3 days old")

    def test_behind_an_older_one_while_a_young_one_waits(self):
        code, kinds = self.run_it({"crates/a/Cargo.toml": SERDE.replace("serde", "flate2").replace("1.0.230", "1.1.9")})
        self.assertEqual(code, 1)
        self.one(kinds, "Behind", "and 1.1.11 (53 days) is there. 1.2.0 (2 days) is not 3 days old")

    def test_a_young_version_that_is_ours_already(self):
        self.program.answers["https://pypi.org/pypi/rumdl/0.4.5/json"] = ['{"info": {"yanked": false}}', None]
        code, kinds = self.run_it({"check.py": '#   "rumdl==0.4.5",\n'}, "--all")
        self.assertEqual(code, 0)
        self.one(kinds, "Current", "rumdl: 0.4.5 (0 days)")

    def test_a_place_that_does_not_answer_is_told(self):
        self.program.answers["https://static.rust-lang.org/dist/channel-rust-stable.toml"] = [None, None]
        code, kinds = self.run_it({"rust-toolchain.toml": 'channel = "1.99.0"\n'})
        self.assertEqual(code, 2)
        self.one(kinds, "Not known", "Rust: The place answered 503")

    def test_an_answer_of_another_form_is_told(self):
        for text in ("<html>", "[]", '{"cycle": 1}'):
            self.program.answers["https://endoflife.date/api/windows-server.json"] = [text, None]
            code, kinds = self.run_it({"crates/a/src/lib.rs": '"/ami-windows-latest/Windows_Server-2025-English"\n'})
            self.assertEqual(code, 2, text)
            self.one(kinds, "Not known", "Windows Server: ")

    # ---- What waits for nothing

    def test_a_withdrawn_version_comes_first(self):
        files = {
            "Cargo.toml": "",
            "Cargo.lock": locked("serde", "1.0.229"),
            "rust-toolchain.toml": 'channel = "1.99.0"\n',
        }
        code, kinds = self.run_it(files)
        self.assertEqual((code, list(kinds)[:2]), (1, ["Withdrawn", "Behind"]))
        self.one(kinds, "Withdrawn", "serde: 1.0.229. Yanked", "[Cargo.lock]")

    def test_a_withdrawn_version_of_pypi_and_npm(self):
        yanked = {"info": {"version": "0.4.4", "yanked": True, "yanked_reason": "Broken wheels"}}
        self.program.answers["https://pypi.org/pypi/rumdl/0.4.4/json"] = [json.dumps(yanked), None]
        old = {"name": "minimatch", "version": "10.2.6", "deprecated": "Use 11"}
        self.program.answers["https://registry.npmjs.org/minimatch/10.2.6"] = [json.dumps(old), None]
        files = {
            "check.py": "",
            "check.py.lock": locked("rumdl", "0.4.4").replace(
                '"registry+https://github.com/rust-lang/crates.io-index"', '{ registry = "https://pypi.org/simple" }'
            ),
            "package.json": package(),
            "package-lock.json": npm_lock(("editorconfig/node_modules/minimatch", "10.2.6")),
        }
        code, kinds = self.run_it(files)
        self.assertEqual((code, len(kinds["Withdrawn"])), (1, 2), self.said)
        self.assertIn("minimatch: 10.2.6. Deprecated: Use 11", kinds["Withdrawn"][0])
        self.assertIn("rumdl: 0.4.4. Yanked: Broken wheels", kinds["Withdrawn"][1])

    def test_a_pin_with_no_lock_is_looked_up_too(self):
        yanked = {"info": {"version": "0.4.4", "yanked": True, "yanked_reason": None}}
        self.program.answers["https://pypi.org/pypi/rumdl/0.4.4/json"] = [json.dumps(yanked), None]
        code, kinds = self.run_it({"other.py": '#   "rumdl==0.4.4",\n'})
        self.assertEqual(code, 1)
        self.one(kinds, "Withdrawn", "rumdl: 0.4.4. Yanked: no reason given", "[other.py]")

    def test_a_known_fault_names_the_version_that_mends_it(self):
        code, kinds = self.run_it({"Cargo.toml": "", "Cargo.lock": locked("curve25519-dalek", "4.1.3")})
        self.assertEqual(code, 1)
        self.one(
            kinds,
            "Faulty",
            "curve25519-dalek: 4.1.3. RUSTSEC-2026-0620, mended in 4.1.4 or 5.1.0: Scalar",
            "[Cargo.lock]",
        )

    def test_a_fault_that_does_not_touch_us_is_named_all_the_same(self):
        text = "# RUSTSEC-2026-0620 does not touch us: No AVX-512 here\n"
        code, kinds = self.run_it({"Cargo.toml": text, "Cargo.lock": locked("curve25519-dalek", "4.1.3")})
        self.assertEqual(code, 0)
        self.one(kinds, "Does not touch us", "RUSTSEC-2026-0620", "No AVX-512 here")

    def test_a_fault_is_marked_by_its_own_number_alone(self):
        for text in (
            "# Behind curve25519-dalek: Its maker is slow\n",
            "# RUSTSEC-2026-0621 does not touch us: Another one\n",
            "# RUSTSEC-2026-0620 does not touch us:\n",
        ):
            code, kinds = self.run_it({"Cargo.toml": text, "Cargo.lock": locked("curve25519-dalek", "4.1.3")})
            self.assertEqual((code, list(kinds)), (1, ["Faulty"]), text)

    def test_the_reasons_of_a_package_json(self):
        lock = npm_lock(("editorconfig/node_modules/minimatch", "10.2.6"))
        marks = {"does not touch us": {"GHSA-g3hv-75wg-m249": "It reads our own files"}}
        code, kinds = self.run_it({"package.json": package(**marks), "package-lock.json": lock})
        self.assertEqual(code, 0)
        self.one(kinds, "Does not touch us", "minimatch: 10.2.6. GHSA-g3hv-75wg-m249", "It reads our own files")
        self.assertEqual(self.run_it({"package.json": package(behind={"minimatch": "No"})})[0], 1)

    def test_every_version_of_a_package_that_stands_twice(self):
        self.program.answers["https://registry.npmjs.org/minimatch/11.0.10"] = ['{"name": "minimatch"}', None]
        both = (("a/node_modules/minimatch", "10.2.6"), ("minimatch", "11.0.10"))
        for order in (both, both[::-1]):
            code, kinds = self.run_it({"package.json": package(), "package-lock.json": npm_lock(*order)})
            self.assertEqual(code, 1)
            self.one(kinds, "Faulty", "minimatch: 10.2.6")

    def test_a_part_of_an_answer_is_no_answer(self):
        real = self.program.fetch
        for said in ({"results": []}, {"results": [{"vulns": [], "next_page_token": "x"}]}):
            self.program.fetch = lambda address, question=None, said=said: (
                (json.dumps(said).encode(), None) if question else real(address)
            )
            code, kinds = self.run_it({"Cargo.toml": "", "Cargo.lock": locked("serde", "1.0.230")})
            self.assertEqual(code, 2)
            self.one(kinds, "Not known", "Known faults: OSV gave a part of its answer alone")

    def test_our_own_crates_are_not_asked_for(self):
        self.assertEqual(
            self.run_it({"Cargo.toml": "", "Cargo.lock": '[[package]]\nname = "ours"\nversion = "0.1.0"\n'})[0], 0
        )
        self.assertEqual(self.program.asked, [])

    # ---- What is a pin

    def test_a_pin_that_no_rule_knows_is_named(self):
        for text in (
            "tool_version=1.2.3",
            "$ToolVersion = '4.5'",
            "curl https://example.com/tool-1.2.tgz",
            "uses: a/b@v4.1",
        ):
            code, kinds = self.run_it({"setup.sh": text + "\n"})
            self.assertEqual(code, 2, text)
            self.one(kinds, "Unknown", f"setup.sh:1: {text}")

    def test_prose_and_tests_hold_no_pin(self):
        text = "tool_version=1.2.3\n"
        self.assertEqual(self.run_it({"README.md": text, "a/tests/x.rs": text, "scripts/test-a.py": text}), (0, {}))

    def test_a_file_that_git_does_not_track_is_not_read(self):
        text = "tool_version=1.2.3\n"
        self.assertEqual(self.run_it({".gitignore": "setup.sh\n", "setup.sh": text}), (0, {}))
        self.assertEqual(self.run_it({"other.sh": text})[0], 2)

    def test_every_other_maker(self):
        """One old pin of each kind, against its maker's own answer."""
        files = {
            "box/system/install.sh": "cloudwatch_version=1.300000.0b1\ncloudwatch_deb_version=1.300000.0b1-1\n",
            "box/windows/install.ps1": "$CloudWatchAgentVersion = '1.300000.0b1'\n$PowerShell7Version = '7.6.9'\n",
            "box/windows/agentspace-gpu.ps1": "$GpuDriverVersion = '500.10'\n",
            "box/windows/agentspace-tailscale.ps1": "$tailscaleVersion = '1.90.1'\n",
            "box/windows/agentspace-dcv.ps1": "$DcvVersion = '2025.0'\n'https://x.net/nice-dcv-server-x64-Release-2025.0-20103.msi'\n",
            "crates/a/src/lib.rs": '"/canonical/ubuntu/server-minimal/24.04/stable"\n"/ami-windows-latest/Windows_Server-2022-English"\n',
            "scripts/lint-powershell.py": 'VERSION = "1.20.0"\n',
            "scripts/live/windows-fleet-tools.ps1": (
                "# Build Tools 17.0.1\n'Microsoft.VisualStudio.Component.Windows11SDK.22621'\n"
                "'https://static.rust-lang.org/rustup/archive/1.20.0/x86_64-pc-windows-msvc/rustup-init.exe'\n"
            ),
            "ruff.toml": 'target-version = "py311"\n',
            "check.py": '# requires-python = ">=3.14"\nX = "https://github.com/rvben/rumdl/releases/download/v0.4.3/rumdl.tar.gz"\n',
            "package.json": json.dumps({"dependencies": {"bash-language-server": "5.8.0"}}, indent=2),
        }
        self.program.answers["https://pypi.org/pypi/rumdl/0.4.3/json"] = ['{"info": {"yanked": false}}', None]
        self.program.answers["https://registry.npmjs.org/bash-language-server/5.8.0"] = ["{}", None]
        code, kinds = self.run_it(files)
        self.assertEqual((code, set(kinds)), (1, {"Behind"}), self.said)
        for name, latest in {
            "CloudWatch agent, Linux": "1.300075.0b2061",
            "CloudWatch agent's package": "1.300075.0b2061",
            "CloudWatch agent, Windows": "1.300075.0b2061",
            "PowerShell": "7.7.1 (21 days)",
            "NVIDIA's driver": "621.40",
            "Tailscale": "1.106.6",
            "DCV": "2026.0.26285",
            "DCV's release": "2026.0",
            "Ubuntu": "26.04",
            "Windows Server": "2025",
            "PSScriptAnalyzer": "1.25.0",
            "Build Tools on a test host": "18.13.2",
            "Windows SDK": "26100",
            "rustup": "1.29.4",
            "Python, for what uv runs": "3.15 (81 days)",
            "Python, the oldest that our code is read for": "3.15 (81 days)",
            "rvben/rumdl": "0.4.4 (5 days)",
            "bash-language-server": "5.8.1",
        }.items():
            lines = [line for line in kinds["Behind"] if line.startswith(f"{name}: ")]
            self.assertEqual(len(lines), 1, f"{name}\n{self.said}")
            self.assertIn(f"and {latest}", lines[0])


# What is taken out of the program, and the test that MUST fail then.
LOOSENED = {
    "No wait": ("NOW - date >= WAIT", "True", "test_a_young_version_waits"),
    "All waits": ("max(settled or [pin.version], key=order)", "pin.version", "test_behind_names_both_ages"),
    "Any reason above": ("max(0, at - 1) : at + 1", "0 : at + 1", "test_a_reason_further_up_keeps_nothing"),
    "An empty reason": (r"Behind: (.+?)\s*$", r"(Behind): ", "test_a_reason_with_no_words_keeps_nothing"),
    "No yank": ('told["yanked"]', "False", "test_a_withdrawn_version_comes_first"),
    "No yank of PyPI": ('if info["yanked"]', "if False", "test_a_withdrawn_version_of_pypi_and_npm"),
    "Pins with no lock left out": (
        "if kind and (kind, pin.key",
        "if False and (kind, pin.key",
        "test_a_pin_with_no_lock_is_looked_up_too",
    ),
    "Exit 0 for a fault": (' or counts["Faulty"]', "", "test_a_known_fault_names_the_version_that_mends_it"),
    "A fault marked by its package": (
        'mark = f"{fault} does not touch us" if fault else',
        "mark =",
        "test_a_fault_is_marked_by_its_own_number_alone",
    ),
    "A marked fault not named": (
        '"Not known", "Does not touch us",',
        '"Not known",',
        "test_a_fault_that_does_not_touch_us_is_named_all_the_same",
    ),
    "npm's reasons mixed": (
        '"does not touch us" if fault else "behind"',
        '"behind"',
        "test_the_reasons_of_a_package_json",
    ),
    "One version of each name": (
        "for name, version in sorted(names)",
        "for name, version in dict(sorted(names)).items()",
        "test_every_version_of_a_package_that_stands_twice",
    ),
    "OSV's part taken": ("len(said) != len(packages) or", "", "test_a_part_of_an_answer_is_no_answer"),
    "OSV's pages passed over": (
        'any("next_page_token" in one for one in said)',
        "False",
        "test_a_part_of_an_answer_is_no_answer",
    ),
    "Unknown forms passed over": ("at not in known and", "False and", "test_a_pin_that_no_rule_knows_is_named"),
    "Exit 0 for the unknown": (
        '2 if counts["Not known"] or strange',
        "2 if False",
        "test_a_pin_that_no_rule_knows_is_named",
    ),
    "Our own crates": ('if "registry" in str(one.get("source", ""))', "", "test_our_own_crates_are_not_asked_for"),
}


class LoosenedTests(unittest.TestCase):
    def test_each_loosened_copy_fails_its_test(self):
        for what, (old, new, name) in LOOSENED.items():
            with self.subTest(what):
                self.assertEqual(SOURCE.count(old), 1, "The program has changed, and so MUST this copy")
                loose = type("Loose", (Versions,), {"source": SOURCE.replace(old, new)})
                result = unittest.TestResult()
                loose(name).run(result)
                self.assertEqual((len(result.failures), result.errors), (1, []))


if __name__ == "__main__":
    unittest.main()
