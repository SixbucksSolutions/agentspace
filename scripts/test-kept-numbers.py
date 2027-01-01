# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Exercise the #0746 measurement boundaries without AWS, SSH or mounted disks."""

import contextlib
import io
import runpy
import sys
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
