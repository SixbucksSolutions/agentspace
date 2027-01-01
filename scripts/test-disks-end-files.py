# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Run the Linux inventory on disposable files and check the remote boundaries."""

import importlib
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).parent / "live"))
files = importlib.import_module("disks_end_files")
Failed = importlib.import_module("self_service_lab").Failed


class FileTests(unittest.TestCase):
    def setUp(self):
        self.lease = Mock()
        self.lease.host = SimpleNamespace(
            group=SimpleNamespace(project="v0614-files", platform=files.ARM), name="0614-arm-keep"
        )
        self.lease.ssh.return_value = "A" * 64

    @patch.object(files, "guard", return_value=("", "Guard\n"))
    def test_guard_is_in_the_same_command(self, guard):
        for platform, disk in ((files.ARM, "source-files"), (files.WINDOWS, "D")):
            self.lease.host.name = "0614-win-race"
            self.lease.host.group.platform = platform
            self.assertEqual(files.probe(self.lease, disk, 32, write=True), "a" * 64)
            script = self.lease.ssh.call_args.args[0]
            self.assertTrue(script.startswith("Guard\n"))
            self.assertIn("2048", script)
            guard.assert_called_with(self.lease, disk, 32)
            self.lease.ssh.return_value = "OK"
            with self.assertRaises(Failed):
                files.probe(self.lease, disk, 32, write=False)
            self.lease.ssh.return_value = "A" * 64

    def test_wrong_project_stops_before_binding(self):
        self.lease.host.group.project = "someone-else"
        with self.assertRaises(Failed):
            files.probe(self.lease, "D", 32, write=True)
        self.lease.ssh.assert_not_called()

    @unittest.skipUnless(sys.platform == "linux", "Linux guest")
    def test_changed_content_metadata_links_and_extra_file(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)

            def run(seed="-"):
                return subprocess.run(
                    ["/usr/bin/python3", "-I", "-", seed, "0"],
                    input=files.LINUX.replace("os.sync()", "pass"),
                    text=True,
                    cwd=root,
                    env={"HOME": temp},
                    capture_output=True,
                    timeout=15,
                    check=False,
                )

            result = run("a" * 32)
            self.assertEqual(result.returncode, 0)
            self.assertRegex(result.stdout, r"^[a-f0-9]{64}\n$")
            self.assertEqual(run().stdout, result.stdout)
            (root / "extra").touch()
            self.assertNotEqual(run().returncode, 0)
            (root / "extra").unlink()
            one = root / "one"
            stamp = one.stat().st_mtime_ns
            one.write_bytes(b"b" * 32)
            os.utime(one, ns=(stamp, stamp))
            self.assertNotEqual(run().stdout, result.stdout)
            one.write_bytes(b"a" * 32)
            os.utime(one, ns=(stamp, stamp))
            self.assertEqual(run().stdout, result.stdout)
            os.utime(one, ns=(stamp, stamp - 1000000))
            self.assertNotEqual(run().stdout, result.stdout)
            os.utime(one, ns=(stamp, stamp))
            acl = os.getxattr(one, "system.posix_acl_access")
            os.removexattr(one, "system.posix_acl_access")
            self.assertNotEqual(run().returncode, 0)
            os.setxattr(one, "system.posix_acl_access", acl)
            self.assertEqual(run().stdout, result.stdout)
            (root / "two").unlink()
            (root / "two").write_bytes(one.read_bytes())
            self.assertNotEqual(run().returncode, 0)


if __name__ == "__main__":
    unittest.main()
