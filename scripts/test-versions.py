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
POWERSHELL_METADATA = "https://raw.githubusercontent.com/PowerShell/PowerShell/master/tools/metadata.json"
POWERSHELL_RELEASES = "https://api.github.com/repos/PowerShell/PowerShell/releases?per_page=100"
FAULTS = {
    ("crates.io", "curve25519-dalek", "4.1.3"): ["RUSTSEC-2026-0620"],
    ("npm", "minimatch", "10.2.6"): ["GHSA-g3hv-75wg-m249"],
}

SERDE = '[package]\nversion = "0.1.0"\n\n[dependencies]\nserde = { version = "=1.0.230", features = ["derive"] }\n'


def locked(name, version, source="registry+https://github.com/rust-lang/crates.io-index"):
    return f'[[package]]\nname = "{name}"\nversion = "{version}"\nsource = "{source}"\n\n'


def script(*asked, after=""):
    """A script with a header that asks for these."""
    lines = "".join(f'#   "{one}",{after}\n' for one in asked)
    return f"# /// script\n# dependencies = [\n{lines}# ]\n# ///\n"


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
    module.answers[POWERSHELL_METADATA] = [
        json.dumps({"StableReleaseTag": "v7.7.1", "LTSReleaseTag": ["v7.6.11"]}),
        None,
    ]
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
        code, kinds = self.run_it({"check.py": script("rumdl==0.4.4")})
        self.assertEqual(code, 0)
        self.one(kinds, "Waiting", "rumdl: 0.4.4 (5 days). 0.4.5 (0 days) is not 3 days old")

    def test_behind_an_older_one_while_a_young_one_waits(self):
        code, kinds = self.run_it({"crates/a/Cargo.toml": SERDE.replace("serde", "flate2").replace("1.0.230", "1.1.9")})
        self.assertEqual(code, 1)
        self.one(kinds, "Behind", "and 1.1.11 (53 days) is there. 1.2.0 (2 days) is not 3 days old")

    def test_a_young_version_that_is_ours_already(self):
        self.program.answers["https://pypi.org/pypi/rumdl/0.4.5/json"] = ['{"info": {"yanked": false}}', None]
        code, kinds = self.run_it({"check.py": script("rumdl==0.4.5")}, "--all")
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
        code, kinds = self.run_it({"other.py": script("rumdl==0.4.4")})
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

    def test_a_version_that_its_place_does_not_have(self):
        code, kinds = self.run_it({"crates/a/Cargo.toml": SERDE.replace("230", "231")})
        self.assertEqual(code, 2)
        self.one(kinds, "Not known", "serde: crates.io has no 1.0.231 of it any more")

    def test_a_package_from_git_is_told(self):
        lock = locked("ours", "0.1.0", "git+https://example.com/ours?tag=v1#abc")
        code, kinds = self.run_it({"Cargo.toml": "", "Cargo.lock": lock})
        self.assertEqual(code, 2)
        self.one(kinds, "Not known", "ours: It comes from no registry")

    def test_a_fault_of_a_pin_in_a_script(self):
        """Its reason is in a comment, though the package is npm's."""
        FAULTS["npm", "bash-language-server", "5.8.1"] = ["GHSA-g3hv-75wg-m249"]
        self.addCleanup(FAULTS.pop, ("npm", "bash-language-server", "5.8.1"))
        text = 'X = "https://registry.npmjs.org/bash-language-server/-/bash-language-server-5.8.1.tgz"\n'
        code, kinds = self.run_it({"a.py": text})
        self.assertEqual(code, 1)
        self.one(kinds, "Faulty", "bash-language-server: 5.8.1. GHSA-g3hv-75wg-m249", "[a.py]")
        code, kinds = self.run_it({"a.py": f"# GHSA-g3hv-75wg-m249 does not touch us: No\n{text}"})
        self.assertEqual((code, list(kinds)), (0, ["Does not touch us"]))

    # ---- What a maker's list holds that is no stable version

    def latest_with(self, address, change, files, *words):
        """What is said to be there, once a maker's answer has more in it."""
        text, changed = ANSWERS[address]
        self.program.answers[address] = [change(text), changed]
        _, kinds = self.run_it(files)
        self.one(kinds, "Behind", *words)

    def test_crates_that_are_no_choice(self):
        more = [
            {"vers": "9.0.0-rc.1", "yanked": False, "pubtime": "2026-01-01T00:00:00Z"},
            {"vers": "8.0.0", "yanked": True, "pubtime": "2026-01-01T00:00:00Z"},
        ]
        self.latest_with(
            "https://index.crates.io/fl/at/flate2",
            lambda text: "\n".join([text, *map(json.dumps, more)]),
            {"crates/a/Cargo.toml": SERDE.replace("serde", "flate2").replace("1.0.230", "1.1.9")},
            "and 1.1.11 (53 days) is there. 1.2.0 (2 days) is not",
        )

    def test_packages_of_pypi_that_are_no_choice(self):
        def change(text):
            read = json.loads(text)
            old = {"upload_time_iso_8601": "2026-01-01T00:00:00Z"}
            read["releases"].update({"9.0rc1": [{**old, "yanked": False}], "8.0": [{**old, "yanked": True}], "7.0": []})
            return json.dumps(read)

        self.program.answers["https://pypi.org/pypi/rumdl/0.4.3/json"] = ['{"info": {"yanked": false}}', None]
        files = {"check.py": script("rumdl==0.4.3")}
        self.latest_with("https://pypi.org/pypi/rumdl/json", change, files, "and 0.4.4 (5 days) is there. 0.4.5 (0")

    def test_packages_of_npm_that_are_no_choice(self):
        def change(text):
            read = json.loads(text)
            for number in ("5.8.1-beta.9", "5.9.0", "5.8.2"):
                read["versions"][number] = {"deprecated": "No"} if number == "5.8.2" else {}
                read["time"][number] = "2026-01-01T00:00:00Z"
            read["dist-tags"]["latest"] = "5.8.2"  # And 5.9.0 is a try of its maker's
            return json.dumps(read)

        self.program.answers["https://registry.npmjs.org/bash-language-server/5.8.0"] = ["{}", None]
        files = {"package.json": package().replace("5.8.1", "5.8.0")}
        self.latest_with("https://registry.npmjs.org/bash-language-server", change, files, "and 5.8.1 (")

    def test_releases_on_github_that_are_no_choice(self):
        def change(text):
            more = [
                {"tag_name": "v9.0", "draft": False, "prerelease": True, "published_at": "2026-01-01T00:00:00Z"},
                {"tag_name": "v8.0", "draft": True, "prerelease": False, "published_at": "2026-01-01T00:00:00Z"},
            ]
            return json.dumps(more + json.loads(text)[::-1])

        address = "https://github.com/rvben/rumdl/releases/download/v0.4.3/rumdl.tar.gz"
        files = {"a.py": f'X = "{address}"\n'}
        self.latest_with("https://api.github.com/repos/rvben/rumdl/releases?per_page=100", change, files, "and 0.4.4 (")

    def test_powershell_takes_stable_until_7_8(self):
        metadata = {"StableReleaseTag": "v7.7.1", "LTSReleaseTag": ["v7.6.11"]}
        self.program.answers[POWERSHELL_METADATA] = [json.dumps(metadata), None]
        current = {"box/windows/powershell-7.ps1": "$PowerShell7Version = '7.7.0'\n"}
        code, kinds = self.run_it(current)
        self.assertEqual(code, 1, self.said)
        self.one(kinds, "Behind", "PowerShell: 7.7.0", "and 7.7.1 (")
        self.assertIn(POWERSHELL_METADATA, self.program.asked)

    def powershell_ga(self, stable, *lts):
        metadata = {"StableReleaseTag": f"v{stable}", "LTSReleaseTag": [f"v{version}" for version in lts]}
        releases = json.loads(ANSWERS[POWERSHELL_RELEASES][0])
        releases[:0] = [
            {"tag_name": f"v{version}", "draft": False, "prerelease": False, "published_at": "2026-12-21T00:00:00Z"}
            for version in ("7.8.0", "7.8.2", "7.9.0")
        ]
        self.program.answers[POWERSHELL_METADATA] = [json.dumps(metadata), None]
        self.program.answers[POWERSHELL_RELEASES] = [json.dumps(releases), None]

    def test_powershell_takes_latest_lts_from_7_8(self):
        self.powershell_ga("7.9.0", "7.6.11", "7.8.2")
        current = {"box/windows/powershell-7.ps1": "$PowerShell7Version = '7.7.1'\n"}
        code, kinds = self.run_it(current)
        self.assertEqual(code, 1, self.said)
        self.one(kinds, "Behind", "PowerShell: 7.7.1", "and 7.8.2 (")
        self.assertNotIn("7.9.0", self.said)

    def test_powershell_says_to_reread_d254_if_7_8_is_not_lts(self):
        self.powershell_ga("7.8.0", "7.6.11")
        current = {"box/windows/powershell-7.ps1": "$PowerShell7Version = '7.7.1'\n"}
        code, kinds = self.run_it(current)
        self.assertEqual(code, 2, self.said)
        self.one(kinds, "Not known", "PowerShell:", "Read D254 again", "does not list it as LTS")
        self.assertNotIn("Behind", kinds)

    def test_systems_with_no_long_support(self):
        def ubuntu(text):
            return f"{text}\n\nDist: x\nVersion: 28.04\nDate: Thu, 23 April 2026 20:04:00 UTC\nSupported: 0\n"

        def windows(text):
            return json.dumps([{"cycle": "2028", "releaseDate": "2026-01-01", "lts": False}, *json.loads(text)])

        for address, change, line, words in (
            (
                "https://changelogs.ubuntu.com/meta-release-lts",
                ubuntu,
                '"/canonical/ubuntu/server/24.04/stable"',
                "and 26.04 (",
            ),
            (
                "https://endoflife.date/api/windows-server.json",
                windows,
                '"/ami-windows-latest/Windows_Server-2022-English"',
                "and 2025 (",
            ),
        ):
            self.latest_with(address, change, {"crates/a/src/lib.rs": f"{line}\n"}, words)

    def test_a_page_with_two_versions(self):
        page = "https://www.amazondcv.com/"
        self.program.answers[page] = [ANSWERS[page][0] + "nice-dcv-server-x64-Release-2027.0-1.msi", None]
        code, kinds = self.run_it({"box/windows/agentspace-dcv.ps1": "$DcvVersion = '2026.0'\n"})
        self.assertEqual(code, 2)
        self.one(kinds, "Not known", "DCV's release: The page names 2 versions")

    def test_a_version_waits_three_days_and_no_more(self):
        address, line = "https://index.crates.io/se/rd/serde", '{"vers": "1.0.231", "yanked": false, "pubtime": "%s"}'
        for age, kind in (("2026-12-26T21:33:00Z", "Behind"), ("2026-12-26T21:33:01Z", "Waiting")):
            self.program.answers[address] = [f"{ANSWERS[address][0]}\n{line % age}", None]
            _, kinds = self.run_it({"crates/a/Cargo.toml": SERDE})
            self.assertEqual(list(kinds), [kind], self.said)

    def test_an_age_that_nobody_knows_is_told(self):
        code, kinds = self.run_it({"box/windows/agentspace-tailscale.ps1": "$tailscaleVersion = '1.90.1'\n"})
        self.assertEqual(code, 1)
        self.one(kinds, "Behind", "Tailscale: 1.90.1, and 1.106.6 is there. How old that is, its maker does not say")

    # ---- What is a pin

    def test_a_reason_on_the_line_of_a_script_s_package(self):
        self.program.answers["https://pypi.org/pypi/rumdl/0.4.3/json"] = ['{"info": {"yanked": false}}', None]
        code, kinds = self.run_it({"check.py": script("rumdl==0.4.3", after="  # Behind: A trial")})
        self.assertEqual(code, 0)
        self.one(kinds, "Kept", "rumdl: 0.4.3", "A trial")

    def test_a_reason_covers_its_own_line_alone(self):
        text = '[dependencies]\nflate2 = "=1.1.9"  # Behind: A trial\nserde = "=1.0.228"\n'
        code, kinds = self.run_it({"Cargo.toml": text})
        self.assertEqual((code, sorted(kinds)), (1, ["Behind", "Kept"]), self.said)
        self.one(kinds, "Behind", "serde: 1.0.228")

    def test_every_table_of_a_cargo_toml(self):
        old = '"=1.0.228"'
        tables = (
            f"[dependencies]\nserde = {old}\n",
            f"[dev-dependencies]\nserde = {{ version = {old} }}\n",
            f"[build-dependencies]\nserde.version = {old}\n",
            f"[dependencies.serde]\nversion = {old}\n",
            f"[target.'cfg(windows)'.dependencies]\nserde = {old}\n",
            f"[target.x86_64-pc-windows-msvc.dev-dependencies]\nserde = {old}\n",
            f"[workspace.dependencies]\nother = {{ package = 'serde', version = {old} }}\n",
        )
        for text in tables:
            code, kinds = self.run_it({"Cargo.toml": text})
            self.assertEqual((code, list(kinds)), (1, ["Behind"]), f"{text}\n{self.said}")
            self.one(kinds, "Behind", "serde: 1.0.228")
        both = f"[dependencies]\nserde = {old}\n\n[dev-dependencies]\nserde = {old}\n"
        _, kinds = self.run_it({"Cargo.toml": both})
        self.one(kinds, "Behind", "[Cargo.toml:2 and 1 more]")

    def test_what_is_no_exact_version_is_named(self):
        for version in (
            '"^1.0"',
            '">=1.0, <2"',
            '"=1.0.0-rc.3"',
            '"*"',
            '{ git = "https://example.com/a", tag = "v1.2.3" }',
        ):
            code, kinds = self.run_it({"Cargo.toml": f"[dependencies]\nserde = {version}\n"})
            self.assertEqual((code, list(kinds)), (2, ["Unknown"]), f"{version}\n{self.said}")
        self.run_it({"Cargo.toml": ""})
        for asked in ("ruff>=0.17", "ruff", "ruff==0.18rc1", "ruff @ https://example.com/ruff.whl"):
            code, kinds = self.run_it({"a.py": script(asked)})
            self.assertEqual((code, list(kinds)), (2, ["Unknown"]), f"{asked}\n{self.said}")
        self.run_it({"a.py": ""})
        for kind in ("dependencies", "devDependencies"):
            code, kinds = self.run_it({"package.json": json.dumps({kind: {"zod": "^4.6.6"}})})
            self.assertEqual((code, list(kinds)), (2, ["Unknown"]), self.said)

    def test_a_file_that_is_no_data_is_named(self):
        for name in ("Cargo.toml", "package.json"):
            code, kinds = self.run_it({name: "{ ["})
            self.assertEqual(code, 2)
            self.one(kinds, "Unknown", f"{name}: It could not be read as data")
            self.run_it({name: "{}" if name == "package.json" else ""})

    def test_a_rule_that_finds_nothing_is_named(self):
        """In this repository alone: another folder has not all that ours has."""
        code, kinds = self.run_it({"scripts/versions.py": "", "rust-toolchain.toml": 'channel = "1.99.0"\n'})
        self.assertEqual(code, 1)
        self.assertFalse(any("channel" in line for line in kinds.get("Unknown", [])), self.said)
        self.assertTrue(
            any("Build Tools" in line and "finds nothing any more" in line for line in kinds.get("Unknown", []))
        )

    def test_a_pin_that_no_rule_knows_is_named(self):
        for text in (
            "tool_version=1.2.3",
            "$ToolVersion = '4.5'",
            "$ToolRelease = 'grid-21.1'",
            "TOOL=1.2.3",
            "curl https://example.com/tool-1.2.tgz",
            '"$base/tool-1.2.3.zip"',
            "uses: a/b@v4",
            "image: ubuntu:26.04",
            "FROM ubuntu:26.04",
            "uvx ruff==1.2.3",
            "npx tool@1.2.3",
            "winget install Tool --version 1.2.3",
            "Install-Module Tool -RequiredVersion 1.2.3",
            "rustup toolchain install 1.99.0",
            "uv python install 3.13",
        ):
            code, kinds = self.run_it({"setup.sh": text + "\n"})
            self.assertEqual(code, 2, text)
            self.one(kinds, "Unknown", f"setup.sh:1: {text}")

    def test_a_release_programs_seconds_are_not_a_version(self):
        table = "scripts/live/windows-fleet-rust.json"
        seconds = '  "agentspace-cli/lease_release": 1.0,\n'
        self.assertEqual(self.run_it({table: seconds}), (0, {}))
        self.assertEqual(self.run_it({"another.json": seconds})[0], 2)
        self.assertEqual(self.run_it({"another.json": "", table: '  "release": 1.0,\n'})[0], 2)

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
    "Any line above": (
        r'if at and re.match(r"\s*(#|//)", lines[at - 1]) else ""',
        'if at else ""',
        "test_a_reason_covers_its_own_line_alone",
    ),
    "An empty reason": (r"Behind: (.+?)\s*$", r"(Behind): ", "test_a_reason_with_no_words_keeps_nothing"),
    "No yank": ('if told[0]["yanked"]', "if False", "test_a_withdrawn_version_comes_first"),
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
    "Any release line mistaken for test time": (
        '"scripts/live/windows-fleet-rust.json",',
        '"*.json",',
        "test_a_release_programs_seconds_are_not_a_version",
    ),
    "Unknown forms passed over": ("at not in known and", "False and", "test_a_pin_that_no_rule_knows_is_named"),
    "Exit 0 for the unknown": (
        '2 if counts["Not known"] or strange',
        "2 if False",
        "test_a_pin_that_no_rule_knows_is_named",
    ),
    "Pre-releases of crates.io": (' and "-" not in one["vers"]', "", "test_crates_that_are_no_choice"),
    "Yanked ones of crates.io": ('if not one["yanked"] and "-"', 'if "-"', "test_crates_that_are_no_choice"),
    "Pre-releases of PyPI": (
        'if re.fullmatch(r"[0-9.]+(\\.post[0-9]+)?", number) and files',
        "if files",
        "test_packages_of_pypi_that_are_no_choice",
    ),
    "Yanked ones of PyPI": (
        ' and not all(one["yanked"] for one in files)',
        "",
        "test_packages_of_pypi_that_are_no_choice",
    ),
    "Pre-releases of npm": ('if "-" not in number and', "if", "test_packages_of_npm_that_are_no_choice"),
    "Deprecated ones of npm": ('and "deprecated" not in one ', "", "test_packages_of_npm_that_are_no_choice"),
    "Past npm's latest": (" and order(number) <= order(latest)", "", "test_packages_of_npm_that_are_no_choice"),
    "Pre-releases on GitHub": (' and not one["prerelease"]', "", "test_releases_on_github_that_are_no_choice"),
    "Drafts on GitHub": ('if not one["draft"] and not', "if not", "test_releases_on_github_that_are_no_choice"),
    "Only LTS before 7.8": ("if order(stable) < (7, 8):", "if False:", "test_powershell_takes_stable_until_7_8"),
    "Any stable after 7.8": ("if order(stable) < (7, 8):", "if True:", "test_powershell_takes_latest_lts_from_7_8"),
    "7.8 with no LTS": (
        "if not tags or max(map(order, tags)) < (7, 8):",
        "if not tags:",
        "test_powershell_says_to_reread_d254_if_7_8_is_not_lts",
    ),
    "Ubuntu with no support": ('if one.get("Supported") == "1"', "", "test_systems_with_no_long_support"),
    "Windows Server of a year": ('if one["lts"] and', "if", "test_systems_with_no_long_support"),
    "Any DCV of two": ("if len(found) != 1:", "if not found:", "test_a_page_with_two_versions"),
    "Four days": ("timedelta(days=3)", "timedelta(days=4)", "test_a_version_waits_three_days_and_no_more"),
    "Tables of a target": (
        'name in {"workspace", "target"}',
        'name in {"workspace"}',
        "test_every_table_of_a_cargo_toml",
    ),
    "A name of ours for a crate": ('table.get("package", key)', "key", "test_every_table_of_a_cargo_toml"),
    "Any version of a file": (
        'if re.fullmatch(r"[0-9]+(',
        'if version or re.fullmatch(r"[0-9]+(',
        "test_what_is_no_exact_version_is_named",
    ),
    "Rules that find nothing": ("if rule not in used]", "if False]", "test_a_rule_that_finds_nothing_is_named"),
    "A version that is gone": (
        "        if not told:\n",
        '        if not told:\n            return ""\n',
        "test_a_version_that_its_place_does_not_have",
    ),
    "Our own crates": (
        'if re.search(r"registry|git|url", str(one.get("source", "")))',
        "",
        "test_our_own_crates_are_not_asked_for",
    ),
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
