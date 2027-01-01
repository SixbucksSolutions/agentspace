# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Exercise the #0746 measurement boundaries without AWS, SSH or mounted disks."""

import contextlib
import io
import runpy
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

program = runpy.run_path(str(Path(__file__).parent / "live" / "kept-numbers.py"))
Trial = program["Trial"]
RETURNED = "vol-" + "b" * 17
ORIGINAL = "vol-" + "d" * 17


def labels(tags):
    return [{"Key": k, "Value": v} for k, v in tags.items()]


class MeasurementTests(unittest.TestCase):
    def setUp(self):
        self.arm = Trial("l3", False, None)
        self.arm.machine = "reserved-machine"
        self.arm.root = "boot"
        self.arm.attached = [RETURNED]
        self.attachment = {
            "InstanceId": self.arm.machine,
            "Device": "data",
            "DeleteOnTermination": False,
            "State": "attached",
        }
        self.disk = {
            "VolumeId": RETURNED,
            "Size": 64,
            "SnapshotId": "copy",
            "Tags": labels(self.arm.mark("return")),
            "Attachments": [self.attachment],
        }
        self.snapshot = {
            "SnapshotId": "copy",
            "VolumeId": ORIGINAL,
            "VolumeSize": 64,
            "State": "completed",
            "Tags": labels(self.arm.mark("full")),
        }
        self.source = {
            "VolumeId": ORIGINAL,
            "Size": 64,
            "State": "available",
            "Attachments": [],
            "Tags": labels(self.arm.labels | {"agentspace-name": "kept-files"}),
        }
        self.arm.instance = Mock(return_value="running")
        self.arm.aws = Mock(side_effect=self.aws)
        self.calls = []

    def aws(self, verb, *args):
        self.calls.append(verb)
        if verb == "describe-volumes":
            if args[-1].startswith("Name=volume-id,"):
                return {"Volumes": [self.disk]}
            if "--filters" in args and "Name=tag:trial-role,Values=return" not in args:
                return {"Volumes": [self.source]}
            return {"Volumes": [self.disk]}
        if verb == "describe-snapshots":
            return {"Snapshots": [self.snapshot]}
        if verb == "delete-volume":
            self.disk["State"] = "deleting"
        if verb == "detach-volume":
            self.disk.update(Attachments=[], State="available")
            self.arm.attached = []
        return {}

    @unittest.skipUnless(sys.platform == "linux", "Linux guest")
    def test_reduced_linux_history_links_and_damaged_payload(self):
        # Keep the actual guest inventory and fill. Cut out all device access,
        # replace the mount by an empty directory and scale the thirty files.
        source = program["LINUX"]
        guest = source[: source.index("(dev,)")] + source[source.index("folder = root") :]
        guest = guest[: guest.index("if mode == 'Copy'")] + guest[guest.index("known={}") :]
        guest = guest[: guest.index("if mode == 'Trim'")] + guest[guest.index("start=time.monotonic()") :]
        guest = guest.replace('pathlib.Path("/data/kept-files")', 'pathlib.Path("fixture").resolve()')
        guest = guest.replace("range(128)", "range(1)").replace("8<<20", "8<<10").replace("os.sync()", "pass")
        self.assertTrue(all(word not in guest for word in ("sudo", "mount", "/dev/", "unlink", "/data/")))
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp) / "fixture"
            folder.mkdir()

            def run(mode):
                return subprocess.run(
                    ["/usr/bin/python3", "-I", "-", mode, "fixture"],
                    input=guest,
                    text=True,
                    capture_output=True,
                    cwd=temp,
                    env={"HOME": temp, "GIT_CONFIG_NOSYSTEM": "1", "PATH": "/usr/bin:/bin"},
                    timeout=30,
                    check=False,
                )

            self.assertEqual(run("Fill").returncode, 0)
            proof = run("Compare")
            self.assertEqual(proof.returncode, 0)
            self.assertRegex(proof.stdout, r"^Verified [1-9][0-9]+ ")
            payload = folder / "trial/part2"
            payload.write_bytes(bytes(payload.stat().st_size))
            self.assertEqual(run("Compare").returncode, 2)

    def test_windows_probe_clears_only_matching_mismatches(self):
        clearance = program["clearance"]
        with tempfile.TemporaryDirectory() as home:
            first = Path(home) / "first"
            probe = Path(home) / "receipt"
            bad = "Trial w2 +7.1s Q1 MISMATCH or guest exit 2. Hold for review.\n"
            good = "Trial w2 +7.1s Q1 verified\n"
            approval = "Trial w2 probe: files same, folders' written time alone\n"
            first.write_text(bad)
            probe.write_text(approval, encoding="utf-8-sig")
            clearance(["w2"], first, probe)
            with self.assertRaises(RuntimeError):
                clearance(["w2"], first, None)
            for record, signed, arms in (
                (bad, approval, ["w2", "w4"]),
                (bad.replace("w2", "l2"), approval.replace("w2", "l2"), ["l2"]),
                (bad, approval.replace("w2", "w4"), ["w2"]),
                (bad, approval.replace("same", "different"), ["w2"]),
                (bad, approval * 2, ["w2"]),
                (bad + good, approval, ["w2"]),
                (good, approval, ["w2"]),
                ("", approval, ["w2"]),
            ):
                first.write_text(record)
                probe.write_text(signed)
                with self.assertRaises(RuntimeError):
                    clearance(arms, first, probe)
            first.write_text(good)
            clearance(["w2"], first, None)
            first.write_text(good + bad)
            with self.assertRaises(RuntimeError):
                clearance(["w2"], first, None)

    def test_guest_refreshes_each_enumerated_entry(self):
        # Exercise the real queue, metadata extraction, file stream and digest.
        # No Windows disk operations. The only stand-in field is the ACL.
        guest = program["WINDOWS"]
        body = guest[guest.index("    $tree = ") : guest.index("    $links = ")]
        body = (
            body[: body.index("        $acl =")] + "        $sddl = 'Fixture'\n" + body[body.index("        $hash =") :]
        )
        self.assertNotIn("$known", guest)
        for weakened in (False, True):
            with self.subTest(weakened=weakened), tempfile.TemporaryDirectory() as home:
                root = Path(home) / "tree"
                root.mkdir()
                (root / "payload").write_bytes(b"fixture")
                # First force the cached value. Then update the on-disk time
                # between enumeration and the first property used by the probe.
                command = (
                    """
$ErrorActionPreference='Stop'
$root=[IO.Path]::Combine([Environment]::CurrentDirectory,'tree')
$expected=[DateTime]::UtcNow.AddDays(-7).Date
"""
                    + body.replace(
                        "$entry = $queue.Dequeue()",
                        """$entry = $queue.Dequeue()
        if ($entry -is [IO.FileInfo]) {
            $cached=$entry.LastWriteTimeUtc
            [IO.File]::SetLastWriteTimeUtc($entry.FullName,$expected)
        }""",
                    )
                    + """
if ($records.Count -ne 2 -or $files -ne 1 -or $bytes -ne 7) {exit 3}
$row=$records[1] -split '\\|'
if ($row[1] -cne (Get-FileHash -LiteralPath (Join-Path $root 'payload')).Hash) {exit 4}
if ([long]$row[4] -ne $expected.Ticks) {exit 5}
"""
                )
                if weakened:
                    command = command.replace("$entry.Refresh()", "")
                run = subprocess.run(
                    ["pwsh", "-NoProfile", "-NonInteractive", "-Command", command],
                    cwd=home,
                    capture_output=True,
                    timeout=30,
                    check=False,
                )
                self.assertEqual(run.returncode, 5 if weakened else 0)

    def test_cleanup_covers_restored_disks_snapshots_and_detached_originals(self):
        original = "vol-" + "d" * 17
        snap = "snap-" + "f" * 17
        self.source.update(VolumeId=original)
        self.snapshot.update(VolumeId=original, SnapshotId=snap, VolumeSize=64)
        self.disk.update(State="in-use", SnapshotId=snap)
        self.arm.instance.return_value = "stopped"
        self.arm.say = Mock()
        copies = [self.snapshot]
        deleted = []

        def observe(verb, *args):
            if verb == "describe-volumes":
                if args[-1] in (original, "Name=volume-id,Values=" + original) or any(
                    "tag:agentspace-project" in arg for arg in args
                ):
                    return {"Volumes": [self.source]}
                return {"Volumes": [self.disk]}
            if verb == "describe-snapshots":
                return {"Snapshots": copies}
            if verb == "delete-snapshot":
                deleted.append(args[-1])
                copies.clear()
            elif verb == "delete-volume":
                deleted.append(args[-1])
                row = self.disk if args[-1] == RETURNED else self.source
                row["State"] = "deleting"
            elif verb == "detach-volume":
                self.disk.update(Attachments=[], State="available")
                self.arm.attached = []
            elif verb != "wait":
                raise AssertionError("Unexpected request")
            return {}

        self.arm.aws.side_effect = observe
        for row, field, bad in (
            (self.disk, "Tags", labels(self.arm.mark("return") | {"project": "other"})),
            (self.source, "Attachments", [self.attachment]),
            (self.snapshot, "State", "pending"),
            (self.snapshot, "Tags", labels(self.arm.mark("full") | {"agentspace-project": "other"})),
            (self.source, "Tags", labels(self.arm.labels | {"agentspace-name": "kept-files", "project": "other"})),
            (self.snapshot, "VolumeId", "different"),
        ):
            old = row[field]
            row[field] = bad
            with self.assertRaises(RuntimeError):
                self.arm.clean_up()
            row[field] = old
            self.assertFalse(deleted)
        self.arm.clean_up()
        self.assertTrue(deleted == [RETURNED, snap, original])
        self.arm.clean_up()
        self.assertEqual(len(deleted), 3)

    def test_only_eight_hosts_and_dry_calls(self):
        with self.assertRaises(RuntimeError):
            Trial("l5", False, None)
        out = io.StringIO()
        with (
            patch("subprocess.run", side_effect=AssertionError),
            patch.object(sys, "argv", ["numbers", "--dry-run"]),
            contextlib.redirect_stdout(out),
        ):
            self.assertEqual(program["main"](), 0)
        lines = out.getvalue()
        self.assertEqual(lines.count("Call aws ec2 create-snapshot "), 12)
        self.assertEqual(lines.count("--volume-initialization-rate 300"), 4)
        self.assertEqual(lines.count("Call aws ec2 delete-volume "), 4)
        self.assertEqual(lines.count("Call ssh <verified host> Compare"), 8)
        self.assertNotIn("Q1 verified", lines)

    def test_exact_snapshot_chain(self):
        self.assertEqual(self.arm.returned(), RETURNED)
        for row, field, other in (
            (self.disk, "SnapshotId", "different"),
            (self.snapshot, "VolumeId", "other"),
            (self.snapshot, "State", "pending"),
            (self.snapshot, "Tags", labels(self.arm.mark("full") | {"agentspace-project": "other"})),
            (self.source, "Tags", labels(self.arm.labels | {"agentspace-name": "kept-files", "project": "other"})),
            (self.source, "Attachments", [{}]),
            (self.disk, "Tags", labels(self.arm.mark("second"))),
            (self.source, "Tags", self.source["Tags"] * 2),
        ):
            original = row[field]
            row[field] = other
            with self.assertRaises(RuntimeError):
                self.arm.returned()
            row[field] = original

    def test_refusals_before_detach(self):
        with self.assertRaises(RuntimeError):
            self.arm.drop(RETURNED, "return")
        self.arm.instance.return_value = "stopped"
        for field, value in (
            ("InstanceId", "another"),
            ("Device", "boot"),
            ("State", "detaching"),
            ("DeleteOnTermination", True),
        ):
            original = self.attachment[field]
            self.attachment[field] = value
            with self.assertRaises(RuntimeError):
                self.arm.drop(RETURNED, "return")
            self.attachment[field] = original
        self.assertNotIn("detach-volume", self.calls)
        self.arm.drop(RETURNED, "return")
        self.assertEqual(
            self.calls[-5:], ["detach-volume", "wait", "describe-volumes", "delete-volume", "describe-volumes"]
        )

    def test_change_after_detach_is_a_stop(self):
        self.arm.instance.side_effect = ["stopped", "running"]
        with self.assertRaises(RuntimeError):
            self.arm.drop(RETURNED, "return")
        self.assertIn("detach-volume", self.calls)
        self.assertNotIn("delete-volume", self.calls)

    def test_foreign_tag_after_detach_is_a_stop(self):
        def changed(verb, *args):
            result = self.aws(verb, *args)
            if verb == "detach-volume":
                self.disk["Tags"] = labels(self.arm.mark("return") | {"trial-host": "another"})
            return result

        self.arm.instance.return_value = "stopped"
        self.arm.aws.side_effect = changed
        with self.assertRaises(RuntimeError):
            self.arm.drop(RETURNED, "return")
        self.assertIn("detach-volume", self.calls)
        self.assertNotIn("delete-volume", self.calls)


if __name__ == "__main__":
    unittest.main()
