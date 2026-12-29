# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Runs the tests of box/tests side by side, in about 1 minute in place of 11 (#0670). Process tool, not product.

    uv run scripts/box-tests.py [<word> ...]        all, or the files whose name holds one of the words, such as `idle`

They run under the system's Python, as the programs of a host do. A file with many classes is run in six parts, and the parts
of all files at the same time, one for each processor at most.
A warning of Python's own fails its part (D250 K4).
It prints what a failed part said, then one line with the counts. Linux alone. Through scripts/heavy-gate.sh it takes
`--slots 2`. Exit 0: every part passed. 1: one did not. 2: there was nothing to run.
"""

import concurrent.futures
import os
import pathlib
import re
import subprocess
import sys

# A host's own, which runs the programs there. uv runs this one under a newer Python.
PYTHON = "/usr/bin/python3"
TESTS = pathlib.Path(__file__).resolve().parent.parent / "box" / "tests"
PARTS = 6
# Its classes share what the first of them reads, so it is run whole.
WHOLE = {"test_agentspace_forwards"}
# Each of its classes takes 20 seconds or more, so they run side by side though they are few.
BY_CLASS = {"test_agentspace_sshd_cut"}
CLASSES = """import sys, unittest
sys.path.insert(0, ".")
found = unittest.defaultTestLoader.loadTestsFromName(sys.argv[1])
print(*dict.fromkeys(type(test).__name__ for group in found for test in group))"""


def run(*words: str) -> tuple[int, str]:
    """Runs the system's Python in the tests' folder, and gives its exit code and all that it said."""
    done = subprocess.run(
        [PYTHON, "-W", "error", *words],
        cwd=TESTS,
        env=dict(os.environ, PYTHONDONTWRITEBYTECODE="1"),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        check=False,
    )
    return done.returncode, done.stdout


def parts_of(name: str) -> list[list[str]]:
    """What unittest is asked to run of one file: the file, or its classes in parts."""
    code, said = run("-c", CLASSES, name)
    classes = said.split()
    if code or name in WHOLE or (len(classes) <= 2 * PARTS and name not in BY_CLASS):
        return [[name]]  # A file that cannot be read says so when it is run.
    return [[f"{name}.{one}" for one in classes[i::PARTS]] for i in range(min(PARTS, len(classes)))]


def main() -> int:
    """Runs the parts, and says how they went."""
    files = [path.stem for path in sorted(TESTS.glob("test_agentspace_*.py"))]
    asked = sys.argv[1:]
    files = [name for name in files if not asked or any(word in name for word in asked)]
    if not files:
        print("No test file has such a name, so nothing was run")
        return 2
    tests = skipped = failed = 0
    with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
        parts = [part for of_file in pool.map(parts_of, files) for part in of_file]

        def unittest_of(part: list[str]) -> tuple[int, str]:
            return run("-m", "unittest", *part)

        for part, (code, said) in zip(parts, pool.map(unittest_of, parts), strict=True):
            ran = re.findall(r"^Ran (\d+) tests? in", said, re.M)
            tests += int(ran[-1]) if ran else 0
            skipped += sum(map(int, re.findall(r"^OK \(skipped=(\d+)\)", said, re.M)))
            # A file that is left open is told when it is thrown away, where no error can fail a test.
            if code or not ran or "Exception ignored" in said:
                failed += 1
                print(f"FAILED: {' '.join(part)}\n{said}")
    print(f"{tests} tests in {len(parts)} parts of {len(files)} files, {skipped} skipped, {failed} parts failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
