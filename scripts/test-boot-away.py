# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Rehearse the boot disk check with isolated fixtures and stand-ins (#0758)."""

import os
import re
import shutil
import subprocess
import sys
import tempfile
import types
import unittest
from pathlib import Path
from typing import Any
from unittest.mock import patch

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent / "live"
SCRIPT = HERE / "boot-away.py"
SOURCE = SCRIPT.read_text(encoding="utf-8")


def program(source: str = SOURCE) -> Any:
    module = types.ModuleType("boot")
    module.__file__ = str(SCRIPT)
    with patch.object(sys, "path", [str(HERE), *sys.path]):
        exec(compile(source, SCRIPT.name, "exec"), module.__dict__)  # noqa: S102  # Only the checked-in script and local test plants.
    return module


boot = program()


@unittest.skipUnless(sys.platform == "linux", "Linux filesystem probe")
class LinuxProbeTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.home = self.root / "home"
        self.home.mkdir()
        self.folder = self.home / ".boot-away-0754"
        self.payload = self.folder / "payload"
        self.key = self.root / "etc/ssh/ssh_host_ed25519_key.pub"
        self.key.parent.mkdir(parents=True)
        self.key.write_bytes(b"Fixture")

    def probe(self, seed="-", *, success=True, other_disk=False):
        script = boot.linux_probe(seed)
        self.assertTrue('root = Path("/")' in script)
        script = script.replace('root = Path("/")', "root = Path.cwd()")
        if other_disk:
            script = script.replace("disk = root.stat().st_dev", "disk = -1")
        result = subprocess.run(
            ["/bin/bash", "-eu"],
            cwd=self.root,
            env={
                "HOME": str(self.home),
                "USERPROFILE": str(self.home),
                "AWS_CONFIG_FILE": str(self.home / "aws-config"),
                "AGENTSPACE_STATE_DIR": str(self.home / "state"),
                "AGENTSPACE_SSH_DIR": str(self.home / "ssh"),
                "PATH": "/usr/bin:/bin",
            },
            input=script,
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        self.assertEqual(result.returncode == 0, success)
        self.assertFalse(result.stderr)
        self.assertTrue(re.fullmatch(r"[0-9a-f]{64}\n", result.stdout) if success else not result.stdout)
        return result.stdout

    def test_seed_only_once_on_boot_disk(self):
        with self.assertRaises(ValueError):
            boot.linux_probe("a" * 32 + "\n")
        self.probe(success=False)
        self.probe("b" * 32, success=False, other_disk=True)
        self.assertFalse(self.folder.exists())
        original = self.probe("a" * 32)
        self.probe("b" * 32, success=False)
        self.assertTrue(self.probe() == original)

    def test_payload_key_and_permissions(self):
        original = self.probe("a" * 32)
        with self.payload.open("r+b") as stream:
            stream.seek(-1, os.SEEK_END)
            last = stream.read(1)[0]
            stream.seek(-1, os.SEEK_END)
            stream.write(bytes([last ^ 1]))
        changed = self.probe()
        self.assertTrue(original != changed)
        self.key.write_bytes(b"Changed")
        replaced = self.probe()
        self.assertTrue(changed != replaced)
        self.payload.chmod(0o600)
        self.assertTrue(replaced != self.probe())
        os.removexattr(self.payload, "system.posix_acl_access")
        self.probe(success=False)

    def test_unexpected_files_and_links(self):
        self.probe("a" * 32)
        extra = self.folder / "extra"
        extra.touch()
        self.probe(success=False)
        extra.unlink()
        self.payload.unlink()
        self.probe(success=False)
        self.payload.symlink_to("linked")
        self.probe(success=False)


class WindowsProbeTests(unittest.TestCase):
    def test_seed_cannot_supply_script(self):
        for bad in ("", "a" * 31, "A" * 32, "0" * 32 + "\n", "'; exit 0; '"):
            with self.assertRaises(ValueError):
                boot.windows_probe(bad, gpu=False)

    @unittest.skipUnless(os.name == "posix", "Windows disk and ACL stand-ins run on Linux")
    def test_windows_inventory(self):
        """PowerShell reads real throwaway files. Stub the Windows drive, ACL and GPU checks."""
        pwsh = shutil.which("pwsh")
        if not pwsh:
            self.fail("PowerShell 7 required")
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            home = root / "Users/agent"
            home.mkdir(parents=True)
            key = root / "ProgramData/ssh/ssh_host_ed25519_key.pub"
            tool = root / "Program Files/PowerShell/7/pwsh.exe"
            for path in (key, tool):
                path.parent.mkdir(parents=True)
                path.write_bytes(b"before")
            env = {
                "HOME": str(home),
                "USERPROFILE": str(home),
                "PATH": os.defpath,
                "POWERSHELL_TELEMETRY_OPTOUT": "1",
            }

            def inventory(seed="-", *, is_boot="$true", acl="first", gpu=False, driver=0, viewer="Running", ok=True):
                script = boot.windows_probe(seed, gpu=gpu)
                for needle, value in (
                    ("Get-Process -Name explorer -ErrorAction SilentlyContinue", "$true"),
                    ("Get-Service -Name dcvserver -ErrorAction SilentlyContinue", f"@{{Status='{viewer}'}}"),
                    ("$clock.Elapsed.TotalSeconds -ge 600", "$true"),
                    (r'& "$env:SystemRoot\System32\nvidia-smi.exe" *> $null', f"$LASTEXITCODE={driver}"),
                    ("$root = 'C:\\'", "$root = (Get-Location).Path"),
                    ("Get-Disk -Partition (Get-Partition -DriveLetter C)", f"@{{IsBoot={is_boot}; IsOffline=$false}}"),
                    (
                        "(Get-Acl -LiteralPath $file.FullName).GetSecurityDescriptorSddlForm('Owner,Group,Access')",
                        f"'{acl}'",
                    ),
                ):
                    self.assertEqual(script.count(needle), 1)
                    script = script.replace(needle, value)
                result = subprocess.run(
                    [
                        pwsh,
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        "& ([scriptblock]::Create([Console]::In.ReadToEnd()))",
                    ],
                    input=script,
                    text=True,
                    capture_output=True,
                    check=False,
                    env=env,
                    cwd=root,
                    timeout=15,
                )
                self.assertEqual(result.returncode, 0 if ok else 1)
                self.assertFalse(result.stderr)
                answer = result.stdout.strip()
                self.assertTrue(re.fullmatch("[0-9A-F]{64}", answer) if ok else not answer)
                return answer

            seed = "a" * 32
            inventory(seed, is_boot="$false", ok=False)
            before = inventory(seed)
            inventory(seed, ok=False)
            self.assertEqual(inventory(), before)
            self.assertEqual(inventory(gpu=True), before)
            inventory(gpu=True, driver=1, ok=False)
            inventory(gpu=True, viewer="Stopped", ok=False)
            self.assertNotEqual(inventory(acl="changed"), before)
            times = key.stat()
            key.write_bytes(b"after!")
            os.utime(key, ns=(times.st_atime_ns, times.st_mtime_ns))
            self.assertNotEqual(inventory(), before)
            (home / "agentspace-boot-proof/z-extra").touch()
            inventory(ok=False)


if __name__ == "__main__":
    unittest.main()
