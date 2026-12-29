# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""The test of when scripts/live/boot-timing.py stops (#0668). It starts no host.

uv run scripts/test-boot-timing.py
"""

import datetime
import importlib.util
import pathlib
import unittest

SCRIPT = pathlib.Path(__file__).resolve().parent / "live" / "boot-timing.py"
SPEC = importlib.util.spec_from_file_location("boot_timing", SCRIPT)
assert SPEC and SPEC.loader
timing = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(timing)


class StopTests(unittest.TestCase):
    def test_the_time_that_is_meant(self) -> None:
        """An hour past midnight, given in the evening, was once taken for a time already past."""
        for now, asked, meant in (
            ("2026-12-28T22:00", "1:00", "2026-12-29T01:00"),
            ("2026-12-28T10:00", "21:00", "2026-12-28T21:00"),
            ("2026-12-28T21:30", "21:00", "2026-12-28T21:00"),  # Just past: nothing more starts
            ("2026-12-29T00:30", "1:00", "2026-12-29T01:00"),
            ("2026-12-31T23:00", "0:15", "2027-01-01T00:15"),
        ):
            with self.subTest(now=now, asked=asked):
                found = timing.stop_at(asked, datetime.datetime.fromisoformat(now).astimezone())
                self.assertEqual(found, datetime.datetime.fromisoformat(meant).astimezone())


if __name__ == "__main__":
    unittest.main()
