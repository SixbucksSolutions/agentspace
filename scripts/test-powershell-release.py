# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Offline tests of the PowerShell pin mover (#0701, D255 H11).

RFC 2119 keywords. The capitals are load-bearing.
Each copy in LOOSENED MUST fail the named test with an assertion and no error.
"""

import codecs
import contextlib
import datetime
import io
import json
import pathlib
import sys
import tempfile
import types
import unittest
from typing import Any
from unittest import mock

sys.dont_write_bytecode = True

import versions  # noqa: E402  # Keep our own module's bytecode out of the checkout

HERE = pathlib.Path(__file__).resolve().parent
SOURCE = (HERE / "move-powershell.py").read_text("utf-8")
METADATA = "https://raw.githubusercontent.com/PowerShell/PowerShell/master/tools/metadata.json"
RELEASES = "https://api.github.com/repos/PowerShell/PowerShell/releases"
BASE = "https://github.com/PowerShell/PowerShell/releases/download"
OLD, NEW = "7.7.0", "7.7.1"
DIGESTS = {OLD: "a" * 64, NEW: "b" * 64, "7.8.0": "c" * 64, "7.9.0": "d" * 64}
NOW = datetime.datetime(2026, 12, 30, 12, tzinfo=datetime.UTC)


def zip_name(version):
    return f"PowerShell-{version}-win-x64.zip"


def release(version, *, age=10, **fields):
    return {
        "tag_name": f"v{version}",
        "draft": False,
        "prerelease": False,
        "published_at": (NOW - datetime.timedelta(days=age)).isoformat(),
        "assets": [{"name": zip_name(version), "digest": f"sha256:{DIGESTS[version]}"}],
        **fields,
    }


def script(version, newline="\n"):
    # Neither the unrelated literal nor the project's other pin belongs to this move.
    lines = [
        "# Historical test ran with PowerShell 7.7.0.",
        f"$PowerShell7Version = '{version}'",
        f"$PowerShell7ZipSha256 = '{DIGESTS[version]}'",
        f"$PowerShell7ReleaseBase = '{BASE}'",
        "$OtherToolVersion = '7.7.0'",
        "",
    ]
    return newline.join(lines).encode()


def operator(version):
    return (
        "# Operator\n\n"
        "### Which PowerShell 7 a host gets\n\n"
        "Release 7.7.0 shipped without the x64 MSI.\n"
        f"The pin is `$PowerShell7Version`, the release's version, today `{version}`.\n"
        f"For `{version}`, the zip's URL is\n"
        f"`{BASE}/v{version}/{zip_name(version)}`.\n\n"
        "### Other tools\n\n"
        f"The last trial ran on `7.7.0` at `{BASE}/v7.7.0/{zip_name(OLD)}`.\n"
    ).encode()


class MovePowerShell(unittest.TestCase):
    source = SOURCE

    def setUp(self):
        module: Any = types.ModuleType("move_powershell_under_test")
        module.__file__ = str(HERE / "move-powershell.py")
        self.enterContext(mock.patch.dict(sys.modules, {module.__name__: module}))
        exec(compile(self.source, "move-powershell.py", "exec"), module.__dict__)  # noqa: S102  # Our own script and plants
        self.program = module
        self.root = pathlib.Path(self.enterContext(tempfile.TemporaryDirectory(prefix="move-powershell-")))
        self.records: dict[str, dict[str, Any]] = {version: release(version) for version in (OLD, NEW)}
        self.hashes = dict(DIGESTS)
        self.stable, self.lts = NEW, ["7.6.11"]
        self.paths = ["box/windows/powershell-7.ps1"]
        self.write_files(OLD)

    def fixture(self, version):
        return {
            **{name: script(version, "\r\n" if i % 2 else "\n") for i, name in enumerate(self.paths)},
            "docs/operator.md": operator(version),
            "box/windows/unrelated.ps1": b"# PowerShell version 7.7.0 in unrelated prose.\r\n",
        }

    def write_files(self, version):
        files = self.fixture(version)
        for name, contents in files.items():
            target = self.root / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(contents)
        return files

    def files(self):
        return {
            path.relative_to(self.root).as_posix(): path.read_bytes() for path in self.root.rglob("*") if path.is_file()
        }

    def fetch(self, address, question=None):
        self.assertIsNone(question)
        if address == METADATA:
            value = {"StableReleaseTag": f"v{self.stable}", "LTSReleaseTag": [f"v{version}" for version in self.lts]}
        elif address == f"{RELEASES}?per_page=100":
            value = list(self.records.values())
        else:
            for version, record in self.records.items():
                if address == f"{RELEASES}/tags/v{version}":
                    value = record
                    break
                if address == f"{BASE}/v{version}/hashes.sha256":
                    text = f"{'e' * 64} *PowerShell-{version}-win-arm64.zip\r\n"
                    if version in self.hashes:
                        text += f"{self.hashes[version]} *{zip_name(version)}\r\n"
                    return codecs.BOM_UTF16_LE + text.encode("utf-16-le"), None
            else:
                self.fail(f"No answer is kept for {address}")
        return json.dumps(value).encode(), None

    def run_it(self, version, *options):
        class Clock(datetime.datetime):
            @classmethod
            def now(cls, tz=None):
                return NOW.astimezone(tz) if tz else NOW.replace(tzinfo=None)

        said = io.StringIO()
        with (
            mock.patch.object(versions, "fetch", self.fetch),
            mock.patch.object(versions, "NOW", NOW),
            mock.patch.object(datetime, "datetime", Clock),
            mock.patch.object(sys, "argv", ["move-powershell.py", "--root", str(self.root), version, *options]),
            contextlib.redirect_stdout(said),
            contextlib.redirect_stderr(said),
        ):
            code = self.program.main()
        return code, said.getvalue()

    def refused(self, reason, version=NEW, *options):
        before = self.files()
        code, said = self.run_it(version, *options)
        self.assertNotEqual(code, 0, said)
        self.assertRegex(said, reason)
        self.assertEqual(self.files(), before)

    def test_different_release_tag_is_refused(self):
        self.records[NEW]["tag_name"] = f"v{OLD}"
        self.refused("different release tag")

    def test_a_release_candidate_suffix_is_refused(self):
        self.refused("preview or release candidate", "7.7.1-rc.1", "--security")

    def test_back_requires_a_downgrade(self):
        self.refused("requires an older version", NEW, "--back")

    def test_a_late_staging_failure_leaves_the_originals_intact(self):
        create = tempfile.NamedTemporaryFile

        def fail_doc(**options):
            if options["dir"] == self.root / "docs":
                raise OSError("The disk is full")
            return create(**options)

        with mock.patch.object(tempfile, "NamedTemporaryFile", side_effect=fail_doc):
            self.refused("PowerShell move failed")

    def test_a_missing_guide_section_is_refused(self):
        (self.root / "docs/operator.md").write_bytes(b"# Operator")
        self.refused("pin section is missing")

    def test_a_read_only_guide_is_refused_before_replacing_any_pin(self):
        guide = self.root / "docs/operator.md"
        self.addCleanup(guide.chmod, guide.stat().st_mode)
        guide.chmod(0o444)
        self.refused("read-only")

    def test_a_link_is_refused(self):
        # The ordinary Windows test account cannot make a symlink.
        with mock.patch.object(pathlib.Path, "is_symlink", return_value=True):
            self.refused("symbolic link")

    def test_a_concurrent_edit_is_left_alone(self):
        pin = self.root / self.paths[0]
        original = pin.read_bytes()
        fetch = self.fetch

        def edit_pin(address, question=None):
            pin.write_bytes(original + b"# A concurrent edit")
            return fetch(address, question)

        self.fetch = edit_pin
        code, said = self.run_it(NEW)
        self.assertNotEqual(code, 0)
        self.assertIn("destination changed", said)
        self.assertEqual(pin.read_bytes(), original + b"# A concurrent edit")

    def test_no_partial_update_if_the_guide_is_out_of_date(self):
        (self.root / "docs/operator.md").write_bytes(operator(NEW))
        self.refused("disagrees with the pin")

    def test_disagreeing_copies_are_refused(self):
        (self.root / "box/windows/bootstrap.ps1").write_bytes(script(NEW))
        self.refused("pins disagree")

    def test_a_missing_digest_assignment_is_refused(self):
        (self.root / self.paths[0]).write_bytes(script(OLD).replace(b"$PowerShell7ZipSha256", b"$Renamed"))
        self.refused("incomplete or malformed")

    def test_stale_metadata_cannot_approve_a_move_after_7_8(self):
        self.records["7.8.0"] = release("7.8.0")
        self.refused("Read D254 again.*GitHub", NEW, "--security")

    def test_digest_from_github_must_match_the_hashes_file(self):
        self.hashes[NEW] = "f" * 64
        self.refused(r"(?i)(digest|sha-?256).*(match|differ)")

    def test_an_arm_zip_is_not_the_x64_zip(self):
        self.records[NEW]["assets"][0]["name"] = f"PowerShell-{NEW}-win-arm64.zip"
        self.refused(r"(?i)(no|missing|exactly one).*win-x64\.zip|win-x64\.zip.*(missing|not found)")

    def test_the_hashes_file_must_name_the_x64_zip(self):
        del self.hashes[NEW]
        self.refused(r"(?i)hashes\.sha256.*win-x64\.zip|win-x64\.zip.*hashes\.sha256")

    def test_github_must_supply_a_sha256_digest(self):
        self.records[NEW]["assets"][0]["digest"] = DIGESTS[NEW]
        self.refused(r"(?i)github.*sha-?256")

    def test_a_preview_is_refused_even_for_security(self):
        self.records[NEW]["prerelease"] = True
        self.refused(r"(?i)preview|pre.?release|not stable", NEW, "--security")

    def test_a_draft_is_refused_even_for_security(self):
        self.records[NEW]["draft"] = True
        self.refused(r"(?i)draft|not stable", NEW, "--security")

    def test_a_release_under_three_days_waits(self):
        self.records[NEW]["published_at"] = (NOW - datetime.timedelta(days=3, seconds=-1)).isoformat()
        self.refused(r"(?i)3 days|too young")

    def test_a_security_fix_does_not_wait(self):
        self.records[NEW] = release(NEW, age=1)
        code, said = self.run_it(NEW, "--security")
        self.assertEqual(code, 0, said)
        self.assertEqual(self.files(), self.fixture(NEW))

    def test_a_release_exactly_three_days_old_can_move(self):
        self.records[NEW] = release(NEW, age=3)
        code, said = self.run_it(NEW)
        self.assertEqual(code, 0, said)

    def from_7_8(self):
        self.records.update({version: release(version) for version in ("7.8.0", "7.9.0")})
        self.stable = "7.9.0"
        self.lts = ["7.6.11", "7.8.0"]

    def test_after_7_8_a_non_lts_release_is_refused(self):
        self.from_7_8()
        self.refused(r"(?i)D254|LTS", "7.9.0", "--security")

    def test_7_8_is_refused_if_the_metadata_does_not_make_it_lts(self):
        self.from_7_8()
        self.stable = "7.8.0"
        self.lts = ["7.6.11"]
        self.refused(r"(?i)read D254 again", "7.8.0", "--security")

    def test_after_7_8_lts_can_move(self):
        self.from_7_8()
        code, said = self.run_it("7.8.0")
        self.assertEqual(code, 0, said)
        self.assertEqual(self.files(), self.fixture("7.8.0"))

    def test_older_version_requires_back(self):
        self.write_files(NEW)
        self.refused(r"(?i)\bolder\b|--back|latest", OLD)

    def test_back_stays_within_the_branch_selected_by_d254(self):
        self.from_7_8()
        self.write_files("7.8.0")
        self.refused(r"D254.*rollback.*branch", NEW, "--back")

    def round_trip(self):
        before = self.write_files(NEW)
        code, said = self.run_it(OLD, "--back")
        self.assertEqual(code, 0, said)
        self.assertEqual(self.files(), self.fixture(OLD))
        code, said = self.run_it(NEW)
        self.assertEqual(code, 0, said)
        self.assertEqual(self.files(), before)

    def test_round_trip_on_a_checkout_with_one_pinned_script(self):
        self.round_trip()

    def test_round_trip_on_a_checkout_with_two_pinned_scripts(self):
        self.paths = ["box/windows/bootstrap.ps1", "box/windows/install.ps1"]
        (self.root / "box/windows/powershell-7.ps1").unlink()
        self.round_trip()


LOOSENED = {
    "Another tag": (
        'if record["tag_name"] != f"v{version}":',
        "if False:",
        "test_different_release_tag_is_refused",
    ),
    "Preview suffix": (
        "if not re.fullmatch(versions.POWERSHELL_VERSION, version):",
        "if False:",
        "test_a_release_candidate_suffix_is_refused",
    ),
    "Back allows a newer version": (
        "if versions.order(version) >= versions.order(old):",
        "if False:",
        "test_back_requires_a_downgrade",
    ),
    "Stale metadata": (
        'versions.github("PowerShell/PowerShell")',
        "{}",
        "test_stale_metadata_cannot_approve_a_move_after_7_8",
    ),
    "Stale guide": (
        "if url not in changed or count != 2:",
        "if False:",
        "test_no_partial_update_if_the_guide_is_out_of_date",
    ),
    "No guide section": (
        'raise Refused("The PowerShell pin section is missing from docs/operator.md")',
        "return text",
        "test_a_missing_guide_section_is_refused",
    ),
    "Partial pin": (
        'raise Refused("A PowerShell pin is incomplete or malformed")',
        "continue",
        "test_a_missing_digest_assignment_is_refused",
    ),
    "Conflicting pins": (
        "if len(pins) != 1:",
        "if not pins:",
        "test_disagreeing_copies_are_refused",
    ),
    "Linked destination": (
        " or path.is_symlink()",
        "",
        "test_a_link_is_refused",
    ),
    "Read-only destination": (
        "if not path.stat().st_mode & 0o222:",
        "if False:",
        "test_a_read_only_guide_is_refused_before_replacing_any_pin",
    ),
    "Concurrent edit": (
        "if any(path.read_bytes() != text.encode() for path, text in originals.items()):",
        "if False:",
        "test_a_concurrent_edit_is_left_alone",
    ),
    "Different digests": (
        "if published[0] != digest:",
        "if False:",
        "test_digest_from_github_must_match_the_hashes_file",
    ),
    "Any zip": (
        'if asset["name"] == name',
        "",
        "test_an_arm_zip_is_not_the_x64_zip",
    ),
    "Missing checksum in the manifest": (
        "    if len(published) != 1:",
        "    published = published or [digest]\n    if len(published) != 1:",
        "test_the_hashes_file_must_name_the_x64_zip",
    ),
    "Unidentified digest from GitHub": (
        'f"sha256:({SHA256})"',
        'f"(?:sha256:)?({SHA256})"',
        "test_github_must_supply_a_sha256_digest",
    ),
    "Preview release": (
        ' or record["prerelease"] is not False',
        "",
        "test_a_preview_is_refused_even_for_security",
    ),
    "Draft release": (
        'record["draft"] is not False or ',
        "",
        "test_a_draft_is_refused_even_for_security",
    ),
    "Young release": (
        "if age < versions.WAIT and not security:",
        "if False:",
        "test_a_release_under_three_days_waits",
    ),
    "Non-LTS release": (
        "elif version != latest:",
        "elif False:",
        "test_after_7_8_a_non_lts_release_is_refused",
    ),
    "Implicit rollback": (
        'raise Refused("An older release requires --back")',
        "pass",
        "test_older_version_requires_back",
    ),
    "Rollback to another branch": (
        'if version.rpartition(".")[0] != latest.rpartition(".")[0] or',
        "if",
        "test_back_stays_within_the_branch_selected_by_d254",
    ),
}


class LoosenedTests(unittest.TestCase):
    def test_each_loosened_copy_fails_its_test(self):
        for what, (old, new, name) in LOOSENED.items():
            with self.subTest(what):
                self.assertEqual(SOURCE.count(old), 1, "The program has changed, and so MUST this copy")
                loose = type("Loose", (MovePowerShell,), {"source": SOURCE.replace(old, new)})
                result = unittest.TestResult()
                loose(name).run(result)
                self.assertEqual((len(result.failures), result.errors), (1, []))


if __name__ == "__main__":
    unittest.main()
