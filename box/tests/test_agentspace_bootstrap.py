"""Tests for box/bootstrap.sh's apt-get calls waiting for dpkg's lock (E1.11-T01-S04, #0496).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_bootstrap.py

The script is driven as a subprocess, run by bash, and MUST NOT be imported. Its path comes from
the AGENTSPACE_BOOTSTRAP_SH environment variable, defaulting to ../bootstrap.sh relative to this
file. Every expectation is written from the architect's ruling for E1.11-T01-S04 (2026-12-18) and
from docs/operator.md ("Installed by `bootstrap`, not by `sync`: the toolchain"; D121; D183 M3),
never from the script's code: each of the bootstrap's apt-get calls MUST wait up to 300 seconds for
dpkg's lock, `-o DPkg::Lock::Timeout=300` right after `apt-get`, as install.sh's do, and MUST NOT
be wrapped in timeout, since a killed dpkg leaves the package database half-configured.

Each test builds a throwaway tree: a stand-in folder, a folder of links to the real tools the
script needs that change nothing outside the tree (bash, sh, cat, grep, awk, tail, head, mkdir, ln,
df, rm, dirname and the like, found in /usr/bin and /bin), a home and a temp folder. PATH is
exactly `<stand-ins>:<links>`, and each case checks before it runs that none of sudo, apt-get,
dpkg, curl, npm, gh, claude, uv, rustup, cargo and timeout is found outside the stand-in folder.
The stand-ins are /bin/sh scripts the test writes. sudo appends one line per call to the stand-in
folder's `calls` file, its arguments joined by a tab, reads its stdin away when its first argument
is `tee`, and exits 0; it MUST NOT run its arguments, so nothing is installed and nothing outside
the tree is written. timeout, which the script MUST NOT start, records its call to its own
`timeout-calls` file and starts nothing. dpkg, curl, fnm and the version programs answer as each
case sets. The home holds fnm and rustup stand-ins and a ~/.bashrc that already loads fnm, so the
script's own installers are not fetched. The cases skip as root, since a planted call that named a
real apt-get by its path could then change the host. A test MUST NOT print the values of the
environment it builds; a mismatch is reported by the calls alone, which hold none.

A case that a plant MUST fail names it in a comment of its body, as `(plant <id>-<name>)`:
bs01-install-no-wait removes the option from the second `install`; bs02-timeout-wrap runs the
first `update` as `sudo timeout 300 apt-get -o DPkg::Lock::Timeout=300 update -qq`; and
bs03-wait-30 puts `DPkg::Lock::Timeout=30` on every call.
"""

import os
import shutil
import stat
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.environ.get(
    "AGENTSPACE_BOOTSTRAP_SH",
    os.path.join(HERE, os.pardir, "bootstrap.sh"),
)

# Where the real tools are looked for: the system's folders alone, never the caller's PATH.
SYSTEM_PATH = "/usr/bin:/bin"

# The real tools the script and the stand-ins need, each of which changes nothing outside the
# throwaway tree here: the script writes only in its home, and every write it asks sudo for is
# recorded and never made.
SAFE_TOOLS = ("bash", "sh", "cat", "grep", "awk", "tail", "head", "mkdir", "ln", "df", "rm",
              "dirname", "env", "tee", "printf", "echo", "test")

# The programs that MUST NOT be reachable for real.
GUARDED = ("sudo", "apt-get", "dpkg", "curl", "npm", "gh", "claude", "uv", "rustup", "cargo",
           "timeout")

WAIT = "-o\tDPkg::Lock::Timeout=300"
APT_ALL = [
    "apt-get\t%s\tupdate\t-qq" % WAIT,
    "apt-get\t%s\tinstall\t-y\t-qq\tbuild-essential" % WAIT,
    "apt-get\t%s\tupdate\t-qq" % WAIT,
    "apt-get\t%s\tinstall\t-y\t-qq\tgh" % WAIT,
    "apt-get\t%s\tclean" % WAIT,
]
APT_CLEAN_ONLY = ["apt-get\t%s\tclean" % WAIT]


def write_program(path, body):
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("#!/bin/sh\n" + body)
    os.chmod(path, stat.S_IRWXU | stat.S_IRGRP | stat.S_IXGRP | stat.S_IROTH | stat.S_IXOTH)


def sh_quote(text):
    return "'" + text.replace("'", "'\\''") + "'"


def version_program(line):
    return "printf '%%s\\n' %s\nexit 0\n" % sh_quote(line)


FNM = ("case \"$1\" in\n"
       "  env) exit 0 ;;\n"
       "  ls-remote) printf '%s\\n' v24.0.0; exit 0 ;;\n"
       "  *) exit 0 ;;\n"
       "esac\n")


class BootstrapBase(unittest.TestCase):
    """A throwaway tree and a run of the script under stand-ins (see the module's docstring)."""

    build_essential_installed = False
    gh_present = False

    def setUp(self):
        if os.geteuid() == 0:
            self.skipTest("Runs only as a user other than root")
        if not os.path.isfile(SCRIPT):
            self.fail("No bootstrap script at AGENTSPACE_BOOTSTRAP_SH or ../bootstrap.sh")
        self.root = tempfile.mkdtemp(prefix="bootstrap-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.stand = os.path.join(self.root, "stand-ins")
        self.safe = os.path.join(self.root, "safe")
        self.home = os.path.join(self.root, "home")
        self.tmp = os.path.join(self.root, "tmp")
        for d in (self.stand, self.safe, self.home, self.tmp):
            os.mkdir(d)
        self.calls = os.path.join(self.stand, "calls")
        self.timeout_calls = os.path.join(self.stand, "timeout-calls")

        for name in SAFE_TOOLS:
            real = shutil.which(name, path=SYSTEM_PATH)
            if real is not None:
                os.symlink(real, os.path.join(self.safe, name))

        write_program(os.path.join(self.stand, "sudo"),
                      "first=$1\n"
                      "{ printf '%%s' \"$1\"; shift; for a in \"$@\"; do printf '\\t%%s' \"$a\"; "
                      "done; printf '\\n'; } >> %s\n"
                      "if [ \"$first\" = tee ]; then cat >/dev/null; fi\n"
                      "exit 0\n" % sh_quote(self.calls))
        write_program(os.path.join(self.stand, "timeout"),
                      "{ printf '%%s' \"$1\"; shift; for a in \"$@\"; do printf '\\t%%s' \"$a\"; "
                      "done; printf '\\n'; } >> %s\n"
                      "exit 0\n" % sh_quote(self.timeout_calls))
        write_program(os.path.join(self.stand, "dpkg"),
                      "case \"$1\" in\n"
                      "  -s) exit %d ;;\n"
                      "  --print-architecture) printf '%%s\\n' arm64; exit 0 ;;\n"
                      "  *) exit 1 ;;\n"
                      "esac\n" % (0 if self.build_essential_installed else 1))
        write_program(os.path.join(self.stand, "curl"), "exit 0\n")
        write_program(os.path.join(self.stand, "fnm"), FNM)
        for name, line in (("npm", "10.0.0"), ("claude", "2.0.0 (Claude Code)"),
                           ("uv", "uv 0.9.0"), ("node", "v24.0.0"),
                           ("codex", "codex-cli 0.50.0"), ("gcc", "gcc (Ubuntu) 15.2.0"),
                           ("rustc", "rustc 1.92.0"), ("cargo", "cargo 1.92.0"),
                           ("rustfmt", "rustfmt 1.8.0-stable")):
            write_program(os.path.join(self.stand, name), version_program(line))
        if self.gh_present:
            write_program(os.path.join(self.stand, "gh"), version_program("gh version 2.80.0"))

        fnm_dir = os.path.join(self.home, ".local", "share", "fnm")
        cargo_bin = os.path.join(self.home, ".cargo", "bin")
        os.makedirs(fnm_dir)
        os.makedirs(cargo_bin)
        write_program(os.path.join(fnm_dir, "fnm"), FNM)
        write_program(os.path.join(cargo_bin, "rustup"), "exit 0\n")
        with open(os.path.join(self.home, ".bashrc"), "w", encoding="utf-8") as fh:
            fh.write('eval "$(fnm env --use-on-cd --shell bash)"\n')

        self.path = "%s:%s" % (self.stand, self.safe)

    def check_nothing_real_is_reachable(self):
        # The run's PATH holds the stand-ins and the links alone, and the folders the script puts
        # before it are in the throwaway home.
        found_outside = []
        for name in GUARDED:
            where = shutil.which(name, path=self.path)
            if where is not None and os.path.dirname(where) != self.stand:
                found_outside.append(name)
        self.assertEqual(found_outside, [], "Found outside the stand-in folder")
        self.assertIsNotNone(shutil.which("bash", path=self.path), "No bash among the links")

    def run_bootstrap(self):
        self.check_nothing_real_is_reachable()
        bash = os.path.join(self.safe, "bash")
        env = {"PATH": self.path, "HOME": self.home, "TMPDIR": self.tmp, "LC_ALL": "C"}
        r = subprocess.run([bash, SCRIPT], env=env, cwd=self.home, stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120)
        return r.returncode

    def sudo_calls(self):
        if not os.path.exists(self.calls):
            return []
        with open(self.calls, encoding="utf-8") as fh:
            return fh.read().splitlines()

    def check_no_timeout(self, calls):
        self.assertEqual([c for c in calls if c.split("\t")[0] == "timeout"], [],
                         "A sudo call starts with timeout")
        wrapped = []
        for c in calls:
            words = c.split("\t")
            if "apt-get" in words and "timeout" in words[:words.index("apt-get")]:
                wrapped.append(c)
        self.assertEqual(wrapped, [], "A call holds timeout before apt-get")
        self.assertFalse(os.path.exists(self.timeout_calls), "timeout was started")


class BootstrapOnANewHost(BootstrapBase):
    """No build-essential and no gh: every apt-get call of the script runs."""

    def test_every_apt_get_waits_for_dpkgs_lock_and_none_is_wrapped_in_timeout(self):
        # (plant bs01-install-no-wait) (plant bs02-timeout-wrap) (plant bs03-wait-30)
        rc = self.run_bootstrap()
        calls = self.sudo_calls()
        # The timeout check first, so a wrapped call fails for that reason by name.
        self.check_no_timeout(calls)
        self.assertEqual([c for c in calls if c.startswith("apt-get")], APT_ALL)
        self.assertEqual(rc, 0, "The bootstrap exited %d; its sudo calls: %r" % (rc, calls))


class BootstrapOnAToolchainHost(BootstrapBase):
    """build-essential and gh already there: only the cache's clean reaches apt-get."""

    build_essential_installed = True
    gh_present = True

    def test_the_clean_alone_reaches_apt_get_and_waits_for_dpkgs_lock(self):
        # (plant bs03-wait-30)
        rc = self.run_bootstrap()
        calls = self.sudo_calls()
        # The timeout check first, so a wrapped call fails for that reason by name.
        self.check_no_timeout(calls)
        self.assertEqual([c for c in calls if c.startswith("apt-get")], APT_CLEAN_ONLY)
        self.assertEqual(rc, 0, "The bootstrap exited %d; its sudo calls: %r" % (rc, calls))


if __name__ == "__main__":
    unittest.main()
