"""Tests for box/bootstrap.sh: its apt-get calls waiting for dpkg's lock (E1.11-T01-S04, #0496), the
real gh and the tools that MUST run (E1.13-T01-S01, #0511), bubblewrap for Codex's sandbox
(E1.14-T01-S04, #0525), its installers side by side (E1.19-T01-S02, #0647), and its waits for apt's own
two locks (E1.20-T01-S09, #0686).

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

The expectations of E1.13-T01-S01 are written from D191 B1 and B2 and the story's tasking: the
bootstrap MUST install gh unless /usr/bin/gh is executable and
/etc/apt/sources.list.d/github-cli.list exists, whatever gh is on PATH; and each of the ten tools
whose version it prints MUST run, or it exits 1 naming the tool on stderr, before it writes its
marker, gh being run at /usr/bin/gh and never through agentspace's token wrapper. A version is read
whole and then cut to its first line.

The expectations of E1.14-T01-S04 are written from its contract: the first step MUST install
build-essential and bubblewrap in one apt-get install unless dpkg -s answers for both, so a host
with build-essential alone gets the step; and bwrap, run at /usr/bin/bwrap, is the eleventh tool
that MUST run, its version line right after gh's.

The script that runs is a copy in the throwaway tree. Its three lines `real_gh=/usr/bin/gh`,
`gh_source=/etc/apt/sources.list.d/github-cli.list` and `real_bwrap=/usr/bin/bwrap` are rewritten
to paths inside the tree, each checked to be there exactly once, and no line of the copy that is not
a comment may hold any of the real paths, so no case looks at this host's gh, apt sources or bwrap. Its
two lines `apt_lock_limit=600` and `apt_lock_pause=5` are rewritten in the same way to a few seconds.

Each test that runs the script builds a throwaway tree: a stand-in folder, a folder of links to the
real tools the script needs that change nothing outside the tree (bash, sh, cat, grep, awk, tail,
head, mkdir, ln, df, rm, dirname and the like, found in /usr/bin and /bin), a home and a temp folder.
PATH is exactly `<stand-ins>:<links>`, and each case checks before it runs that none of sudo,
apt-get, dpkg, curl, npm, fnm, node, gh, claude, codex, uv, gcc, rustup, rustc, cargo, rustfmt,
bwrap and timeout is found outside the stand-in folder. The real bwrap's stand-in is at the tree's
own real_bwrap path, which is not on PATH; <stand-ins>/bwrap answers with its own text.
The stand-ins are /bin/sh scripts the test writes. The real gh's stand-in is at the tree's own
real_gh path, which is not on PATH; the token wrapper's is <stand-ins>/gh, and answers `--version`
with its own text. On `apt-get ... install ... gh`, sudo also puts the real gh's stand-in there, as
apt would, unless a case turns that off. sudo appends one line per call to the stand-in
folder's `calls` file, its arguments joined by a tab, reads its stdin away when its first argument
is `tee`, and exits 0; it MUST NOT run its arguments, so nothing is installed and nothing outside
the tree is written. timeout, which the script MUST NOT start, records its call to its own
`timeout-calls` file and starts nothing. dpkg, curl, fnm and the version programs answer as each
case sets. The home holds fnm and rustup stand-ins and a ~/.bashrc that already loads fnm, so the
script's own installers are not fetched. The cases skip as root, since a planted call that named a
real apt-get by its path could then change the host. A test MUST NOT print the values of the
environment it builds; a mismatch is reported by the calls and the script's own output, which hold
none.

The expectations of E1.19-T01-S02 are written from its contract: five rows, apt, node, claude, uv and
rust, run at the same time, each with an empty stdin; a row's output is printed whole when it has ended,
after a line that gives its seconds; the first failure ends its row and no other, and each failed row is
named on stderr, with exit 1 and no marker; ~/.bashrc and ~/.profile come out byte for byte as they did
one after another; and a run that was cut leaves no row running for ever and can be run again. Its cases
run on a new home: the installers curl prints are stand-ins too, and each stand-in leaves a mark in
`marks` when it starts and then reads a file of its own name in `hooks`, where a case says what it does.
A wait in a hook has a limit of 20 seconds.

The expectations of E1.20-T01-S09 are written from its tasking and from the words that apt 3.2.2 gave beside
a held lock (2026-12-30): a call that fails since apt's lists' or archives' lock is held MUST be made again,
for 10 minutes at most over all the calls of one run; any other failure MUST end it at once, with
apt-get's own status, a lock file that cannot be opened and dpkg's lock among them; the wait is said once,
with apt's words, and apt's last stderr is passed on once. RealApt alone runs this host's real apt-get, as
the user: APT_CONFIG puts each of apt's folders in the throwaway tree and reads no configuration of the
host's, and its PATH holds apt-get and the links alone. A child of the test holds the lock, by fcntl.lockf,
and ends when the test closes its stdin.

A case that a plant MUST fail names it in a comment of its body, as `(plant <id>-<name>)`:
bs01-install-no-wait removes the option from the second `install`; bs02-timeout-wrap runs the
first `update` as `sudo timeout 300 apt-get -o DPkg::Lock::Timeout=300 update -qq`; and
bs03-wait-30 puts `DPkg::Lock::Timeout=30` on every call. bs04 to bs20 are
conformance/new-host/plants/patches/bs04.patch to bs20.patch, whose table is in that folder's
README.md. cx15-no-bubblewrap leaves bubblewrap out of the first step; its patch is kept with the
story's run, not in the repository, as are cx16-dpkg-build-essential-alone, cx19-bwrap-from-path and
every plant of E1.19-T01-S02, bp01 to bp21, and of E1.20-T01-S09, al01 to al25.
"""

import fcntl
import os
import re
import select
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import unittest
from typing import Any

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
SAFE_TOOLS = (
    "bash",
    "sh",
    "cat",
    "grep",
    "awk",
    "tail",
    "head",
    "mkdir",
    "ln",
    "df",
    "rm",
    "dirname",
    "env",
    "tee",
    "printf",
    "echo",
    "test",
    "mktemp",
    "sleep",
    "chmod",
    "flock",
)

# The programs that MUST NOT be reachable for real.
GUARDED = (
    "sudo",
    "apt-get",
    "dpkg",
    "curl",
    "npm",
    "fnm",
    "node",
    "gh",
    "claude",
    "codex",
    "uv",
    "gcc",
    "rustup",
    "rustc",
    "cargo",
    "rustfmt",
    "bwrap",
    "timeout",
)

# The lines of the shipped script that name the real gh, GitHub's apt source (D191 B1) and the real
# bwrap, and the paths no line of a run's copy may hold.
REAL_BWRAP_PATH = "/usr/bin/bwrap"
REAL_BWRAP_LINE = "real_bwrap=" + REAL_BWRAP_PATH
REAL_GH_PATH = "/usr/bin/gh"
GH_SOURCE_PATH = "/etc/apt/sources.list.d/github-cli.list"
REAL_GH_LINE = "real_gh=" + REAL_GH_PATH
GH_SOURCE_LINE = "gh_source=" + GH_SOURCE_PATH

# What the stand-ins print, and the eleven lines a sound host's bootstrap prints for them, in order.
NODE = "v24.0.0"
CLAUDE = "2.0.0 (Claude Code)"
CODEX = "codex-cli 0.50.0"
UV = "uv 0.9.0"
GH = "gh version 2.80.0 (2025-09-01)"
WRAPPER_GH = "gh version 0.0.0 (the token wrapper's answer)"
GCC = "gcc (Ubuntu 15.2.0) 15.2.0"
RUSTC = "rustc 1.92.0"
CARGO = "cargo 1.92.0"
RUSTFMT = "rustfmt 1.8.0-stable"
CLIPPY = "clippy 0.1.92"
BWRAP = "bubblewrap 0.11.1"
PATH_BWRAP = "bubblewrap 0.0.0 (a bwrap on PATH)"
VERSION_LINES = [
    "Node    " + NODE,
    "Claude  " + CLAUDE,
    "Codex   " + CODEX,
    "uv      " + UV,
    "gh      " + GH,
    "bwrap   " + BWRAP,
    "gcc     " + GCC,
    "rustc   " + RUSTC,
    "cargo   " + CARGO,
    "rustfmt " + RUSTFMT,
    "clippy  " + CLIPPY,
]
# The status a failing tool exits with, and a missing one's.
FAILS = 3
NOT_THERE = 127

WAIT = "-o\tDPkg::Lock::Timeout=300"
# The first step's two calls: build-essential and bubblewrap in one install.
BUILD_INSTALL = "apt-get\t%s\tinstall\t-y\t-qq\tbuild-essential\tbubblewrap" % WAIT
BUILD_STEP = ["apt-get\t%s\tupdate\t-qq" % WAIT, BUILD_INSTALL]
APT_ALL = BUILD_STEP + [
    "apt-get\t%s\tupdate\t-qq" % WAIT,
    "apt-get\t%s\tinstall\t-y\t-qq\tgh" % WAIT,
    "apt-get\t%s\tclean" % WAIT,
]
APT_CLEAN_ONLY = ["apt-get\t%s\tclean" % WAIT]
CLEAN = "apt-get\t%s\tclean" % WAIT
UPDATE = "apt-get\t%s\tupdate\t-qq" % WAIT
GH_INSTALL = "apt-get\t%s\tinstall\t-y\t-qq\tgh" % WAIT
MARKER = "install\t-D\t-m\t0644\t/dev/null\t/var/lib/agentspace/bootstrapped"

# The lines that a run's copy gets other seconds in.
LOCK_LIMIT_LINE = "apt_lock_limit=600"
LOCK_PAUSE_LINE = "apt_lock_pause=5"

# What apt 3.2.2 writes to stderr beside a held lock, and what the script then says.
LISTS_HELD = "Could not get lock /var/lib/apt/lists/lock. It is held by process 10806 (python3)"
ARCHIVES_HELD = "Could not get lock /var/cache/apt/archives/lock. It is held by process 10807 (unattended-upgr)"
LISTS_LINES = ("E: " + LISTS_HELD, "E: Unable to lock directory /var/lib/apt/lists/")
ARCHIVES_LINES = ("E: " + ARCHIVES_HELD, "E: Unable to lock directory /var/cache/apt/archives/")
WAITING = "Waiting for another run of apt to end: "
GAVE_UP = "bootstrap.sh: apt's lock, named above, was still held when this run had waited its 10 minutes."


def write_program(path, body):
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("#!/bin/sh\n" + body)
    executable(path)


def sh_quote(text):
    return "'" + text.replace("'", "'\\''") + "'"


def version_program(line):
    return "printf '%%s\\n' %s\nexit 0\n" % sh_quote(line)


def failing_program(line):
    # A version on stdout and then a failure, so a lost exit status shows in the output too.
    return "printf '%%s\\n' %s\nexit %d\n" % (sh_quote(line), FAILS)


def cargo_program(cargo_body, clippy_body):
    return 'if [ "$1" = clippy ]; then\n%sfi\n%s' % (clippy_body, cargo_body)


def executable(path):
    os.chmod(path, stat.S_IRWXU | stat.S_IRGRP | stat.S_IXGRP | stat.S_IROTH | stat.S_IXOTH)


FNM = (
    'case "$1" in\n'
    "  env) exit 0 ;;\n"
    "  ls-remote) printf '%s\\n' 'v24.0.0 (Krypton)'; exit 0 ;;\n"
    "  *) exit 0 ;;\n"
    "esac\n"
)


class BootstrapBase(unittest.TestCase):
    """A throwaway tree and a run of the script under stand-ins (see the module's docstring)."""

    build_essential_installed = False
    # None: bubblewrap is there when build-essential is, as on a host either both or neither got.
    bubblewrap_installed = None
    # The real gh, GitHub's apt source file and the token wrapper on PATH, before the run.
    gh_present = False
    # What a run's copy waits for apt's own locks, in place of 600 seconds.
    lock_limit = 20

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
        # Neither is on PATH, and neither name holds the real path it stands in for.
        self.real_dir = os.path.join(self.root, "real")
        self.apt_dir = os.path.join(self.root, "apt")
        for d in (self.stand, self.safe, self.home, self.tmp, self.real_dir, self.apt_dir):
            os.mkdir(d)
        self.real_gh = os.path.join(self.real_dir, "gh")
        self.real_bwrap = os.path.join(self.real_dir, "bwrap")
        self.gh_source = os.path.join(self.apt_dir, "github-cli.list")
        self.wrapper = os.path.join(self.stand, "gh")
        # What apt's install of gh puts at real_gh, and the switch that stops it.
        self.packaged_gh = os.path.join(self.root, "packaged-gh")
        self.no_install = os.path.join(self.root, "no-install")
        write_program(self.packaged_gh, version_program(GH))
        self.calls = os.path.join(self.stand, "calls")
        self.timeout_calls = os.path.join(self.stand, "timeout-calls")
        self.marks = os.path.join(self.root, "marks")
        self.hooks = os.path.join(self.root, "hooks")
        os.mkdir(self.marks)
        os.mkdir(self.hooks)

        for name in SAFE_TOOLS:
            real = shutil.which(name, path=SYSTEM_PATH)
            if real is not None:
                os.symlink(real, os.path.join(self.safe, name))

        write_program(
            os.path.join(self.stand, "sudo"),
            "first=$1\n"
            '{ printf \'%%s\' "$1"; shift; for a in "$@"; do printf \'\\t%%s\' "$a"; '
            "done; printf '\\n'; } >> %s\n"
            'if [ "$first" = tee ]; then cat >/dev/null; fi\n'
            'if [ "$first" = apt-get ]; then\n'
            '  case " $* " in\n'
            "    *' install '*' gh ') [ -e %s ] || ln -f %s %s ;;\n"
            "  esac\n"
            "fi\n"
            'case " $first $* " in\n'
            "  *' install '*' build-essential '*) name=apt-build ;;\n"
            "  *' install '*' gh ') name=apt-gh ;;\n"
            "  *) name=sudo-$first ;;\n"
            "esac\n"
            "%s"
            "exit 0\n"
            % (
                sh_quote(self.calls),
                sh_quote(self.no_install),
                sh_quote(self.packaged_gh),
                sh_quote(self.real_gh),
                self.hook('"$name"'),
            ),
        )
        write_program(
            os.path.join(self.stand, "timeout"),
            '{ printf \'%%s\' "$1"; shift; for a in "$@"; do printf \'\\t%%s\' "$a"; '
            "done; printf '\\n'; } >> %s\n"
            "exit 0\n" % sh_quote(self.timeout_calls),
        )
        installed = ["build-essential"] if self.build_essential_installed else []
        bubblewrap = self.bubblewrap_installed
        if bubblewrap if bubblewrap is not None else self.build_essential_installed:
            installed.append("bubblewrap")
        # As the real dpkg -s does: 0 only when every package named is installed.
        write_program(
            os.path.join(self.stand, "dpkg"),
            'case "$1" in\n'
            "  -s) shift; [ $# -gt 0 ] || exit 1\n"
            '      for p in "$@"; do case " %s " in *" $p "*) ;; *) exit 1 ;; esac; done\n'
            "      exit 0 ;;\n"
            "  --print-architecture) printf '%%s\\n' arm64; exit 0 ;;\n"
            "  *) exit 1 ;;\n"
            "esac\n" % " ".join(installed),
        )
        write_program(os.path.join(self.stand, "curl"), "exit 0\n")
        write_program(os.path.join(self.stand, "unzip"), "exit 0\n")
        # 5 GiB free, so that no case hangs on the room of the disk that it runs on.
        self.free(5 * 1024)
        write_program(os.path.join(self.stand, "fnm"), FNM)
        for name, line in (
            ("npm", "10.0.0"),
            ("claude", CLAUDE),
            ("uv", UV),
            ("node", NODE),
            ("codex", CODEX),
            ("gcc", GCC),
            ("rustc", RUSTC),
            ("rustfmt", RUSTFMT),
        ):
            self.stand_in(name, version_program(line))
        self.stand_in("cargo", cargo_program(version_program(CARGO), version_program(CLIPPY)))
        self.stand_in("bwrap", version_program(PATH_BWRAP))
        write_program(self.real_bwrap, version_program(BWRAP))
        if self.gh_present:
            self.put_real_gh()
            self.put_gh_source()
            self.put_wrapper()

        fnm_dir = os.path.join(self.home, ".local", "share", "fnm")
        cargo_bin = os.path.join(self.home, ".cargo", "bin")
        os.makedirs(fnm_dir)
        os.makedirs(cargo_bin)
        write_program(os.path.join(fnm_dir, "fnm"), FNM)
        write_program(os.path.join(cargo_bin, "rustup"), "exit 0\n")
        with open(os.path.join(self.home, ".cargo", "env"), "w", encoding="utf-8"):
            pass
        with open(os.path.join(self.home, ".bashrc"), "w", encoding="utf-8") as fh:
            fh.write('eval "$(fnm env --use-on-cd --shell bash)"\n')

        self.path = "%s:%s" % (self.stand, self.safe)

    def hook(self, name):
        """Lines of sh: leave the mark `name`, then do what a case wrote for that name."""
        return ": > %s/%s\nif [ -e %s/%s ]; then . %s/%s; fi\n" % (
            sh_quote(self.marks),
            name,
            sh_quote(self.hooks),
            name,
            sh_quote(self.hooks),
            name,
        )

    def free(self, mib, block=4096):
        """What stat says is free for the user on the home's disk, and on no other."""
        line = "%d %d" % (mib * 1024 * 1024 // block, block)
        said = 'if [ "$*" = "-f -c %%a %%S $HOME" ]; then echo %s; exit 0; fi\nexit 9\n' % sh_quote(line)
        write_program(os.path.join(self.stand, "stat"), said.replace("%%", "%"))

    def stand_in(self, name, body):
        write_program(os.path.join(self.stand, name), body)

    def put_real_gh(self, body=None):
        write_program(self.real_gh, version_program(GH) if body is None else body)

    def put_gh_source(self):
        with open(self.gh_source, "w", encoding="utf-8") as fh:
            fh.write("deb https://cli.github.com/packages stable main\n")

    def put_wrapper(self):
        write_program(self.wrapper, version_program(WRAPPER_GH))

    def script_copy(self):
        """The script with its three paths moved into the tree; returns the copy's path."""
        with open(SCRIPT, encoding="utf-8", newline="") as fh:
            lines = fh.read().split("\n")
        for shipped, name, path in (
            (REAL_GH_LINE, "real_gh", self.real_gh),
            (GH_SOURCE_LINE, "gh_source", self.gh_source),
            (REAL_BWRAP_LINE, "real_bwrap", self.real_bwrap),
        ):
            self.assertEqual(lines.count(shipped), 1, "Lines that are exactly %s" % shipped)
            lines[lines.index(shipped)] = "%s=%s" % (name, sh_quote(path))
        for shipped, line in (
            (LOCK_LIMIT_LINE, "apt_lock_limit=%d" % self.lock_limit),
            (LOCK_PAUSE_LINE, "apt_lock_pause=1"),
        ):
            self.assertEqual(lines.count(shipped), 1, "Lines that are exactly %s" % shipped)
            lines[lines.index(shipped)] = line
        holding = [
            line
            for line in lines
            if not line.lstrip().startswith("#")
            and (REAL_GH_PATH in line or GH_SOURCE_PATH in line or REAL_BWRAP_PATH in line)
        ]
        self.assertEqual(holding, [], "Lines of the copy that hold a real path")
        copy = os.path.join(self.root, "bootstrap.sh")
        with open(copy, "w", encoding="utf-8", newline="") as fh:
            fh.write("\n".join(lines))
        return copy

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

    def run_env(self):
        return {"PATH": self.path, "HOME": self.home, "TMPDIR": self.tmp, "LC_ALL": "C"}

    def run_bootstrap(self, on_stdin=False):
        """Runs the copy; on_stdin feeds it to `bash -s`, as the operator does."""
        copy = self.script_copy()
        self.check_nothing_real_is_reachable()
        bash = os.path.join(self.safe, "bash")
        env = self.run_env()
        if on_stdin:
            with open(copy, "rb") as fh:
                feed: dict[str, Any] = {"input": fh.read()}
            argv = [bash, "-s"]
        else:
            feed = {"stdin": subprocess.DEVNULL}
            argv = [bash, copy]
        r = subprocess.run(argv, env=env, cwd=self.home, capture_output=True, timeout=120, **feed)
        self.out = r.stdout.decode("utf-8", "replace")
        self.err = r.stderr.decode("utf-8", "replace")
        return r.returncode

    def version_lines(self):
        """The lines the script printed for the versions: after its heading, to the disk's."""
        after = self.out.split("== Versions\n", 1)
        self.assertEqual(len(after), 2, "No == Versions heading on stdout")
        return after[1].split("== Disk\n", 1)[0].splitlines()

    def gh_step(self):
        """The sudo calls of the whole GitHub CLI step, in order."""
        return [
            "install\t-d\t-m\t0755\t/etc/apt/keyrings",
            "tee\t/etc/apt/keyrings/githubcli-archive-keyring.gpg",
            "tee\t%s" % self.gh_source,
            "apt-get\t%s\tupdate\t-qq" % WAIT,
            "apt-get\t%s\tinstall\t-y\t-qq\tgh" % WAIT,
        ]

    def sudo_calls(self):
        if not os.path.exists(self.calls):
            return []
        with open(self.calls, encoding="utf-8") as fh:
            return fh.read().splitlines()

    def check_no_timeout(self, calls):
        self.assertEqual([c for c in calls if c.split("\t")[0] == "timeout"], [], "A sudo call starts with timeout")
        wrapped = []
        for c in calls:
            words = c.split("\t")
            if "apt-get" in words and "timeout" in words[: words.index("apt-get")]:
                wrapped.append(c)
        self.assertEqual(wrapped, [], "A call holds timeout before apt-get")
        self.assertFalse(os.path.exists(self.timeout_calls), "timeout was started")


class BootstrapOnANewHost(BootstrapBase):
    """No build-essential, no bubblewrap and no gh: every apt-get call of the script runs."""

    def test_every_apt_get_waits_for_dpkgs_lock_and_none_is_wrapped_in_timeout(self):
        # (plant bs01-install-no-wait) (plant bs02-timeout-wrap) (plant bs03-wait-30)
        # (plant cx15-no-bubblewrap)
        rc = self.run_bootstrap()
        calls = self.sudo_calls()
        # The timeout check first, so a wrapped call fails for that reason by name.
        self.check_no_timeout(calls)
        self.assertEqual([c for c in calls if c.startswith("apt-get")], APT_ALL)
        self.assertEqual(rc, 0, "The bootstrap exited %d; its sudo calls: %r" % (rc, calls))


class BootstrapOnAHostWithoutBubblewrap(BootstrapBase):
    """build-essential there from an earlier bootstrap, bubblewrap not: the first step runs."""

    build_essential_installed = True
    bubblewrap_installed = False
    gh_present = True

    def test_the_first_step_runs_and_installs_both(self):
        # (plants cx15-no-bubblewrap, cx16-dpkg-build-essential-alone)
        rc = self.run_bootstrap()
        calls = self.sudo_calls()
        self.check_no_timeout(calls)
        self.assertEqual(calls, BUILD_STEP + [CLEAN, MARKER], "The sudo calls, in order")
        self.assertEqual(rc, 0, "The bootstrap exited %d: %s" % (rc, self.err))


class BootstrapOnAHostWithBubblewrapAlone(BootstrapBase):
    """bubblewrap there and build-essential not: the first step runs."""

    build_essential_installed = False
    bubblewrap_installed = True
    gh_present = True

    def test_the_first_step_runs_and_installs_both(self):
        # (plant cx34-dpkg-bubblewrap-alone)
        rc = self.run_bootstrap()
        calls = self.sudo_calls()
        self.check_no_timeout(calls)
        self.assertEqual(calls, BUILD_STEP + [CLEAN, MARKER], "The sudo calls, in order")
        self.assertEqual(rc, 0, "The bootstrap exited %d: %s" % (rc, self.err))


class BootstrapOnAToolchainHost(BootstrapBase):
    """build-essential, bubblewrap and gh already there: only the cache's clean reaches apt-get."""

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


class BootstrapNamesTheRealBwrap(unittest.TestCase):
    def test_the_shipped_script_names_the_real_bwrap_on_its_own_line(self):
        with open(SCRIPT, encoding="utf-8") as fh:
            lines = fh.read().split("\n")
        self.assertEqual([line for line in lines if line.startswith("real_bwrap=")], [REAL_BWRAP_LINE])


class BootstrapNamesTheRealGh(unittest.TestCase):
    """The shipped script's own two lines, which every run's copy rewrites."""

    def test_the_shipped_script_names_the_real_gh_and_githubs_source_each_on_its_own_line(self):
        # (plant bs17-wrong-real-path)
        with open(SCRIPT, encoding="utf-8") as fh:
            lines = fh.read().split("\n")
        self.assertEqual(
            [line for line in lines if line.startswith(("real_gh=", "gh_source="))], [REAL_GH_LINE, GH_SOURCE_LINE]
        )


class BootstrapGhStep(BootstrapBase):
    """build-essential there, so the GitHub CLI step's calls stand alone before the clean."""

    build_essential_installed = True

    def check_the_step_ran(self):
        rc = self.run_bootstrap()
        calls = self.sudo_calls()
        self.assertEqual(calls, self.gh_step() + [CLEAN, MARKER], "The sudo calls, in order")
        self.assertEqual(rc, 0, "The bootstrap exited %d: %s" % (rc, self.err))

    def test_the_wrapper_alone_does_not_skip_the_step(self):
        # (plant bs04-any-gh)
        self.put_wrapper()
        self.check_the_step_ran()

    def test_a_real_gh_with_no_source_file_runs_the_step(self):
        # (plants bs04-any-gh, bs05-no-source-check)
        self.put_wrapper()
        self.put_real_gh()
        self.check_the_step_ran()

    def test_a_source_file_with_no_real_gh_runs_the_step(self):
        # (plants bs04-any-gh, bs06-no-gh-check)
        self.put_wrapper()
        self.put_gh_source()
        self.check_the_step_ran()

    def test_a_source_file_with_a_real_gh_that_is_not_executable_runs_the_step(self):
        # (plants bs04-any-gh, bs06-no-gh-check, bs07-gh-not-executable)
        self.put_wrapper()
        self.put_gh_source()
        self.put_real_gh()
        os.chmod(self.real_gh, stat.S_IRUSR | stat.S_IWUSR)
        self.check_the_step_ran()

    def test_a_real_gh_and_its_source_file_skip_the_step(self):
        # (plant bs08-always-install)
        self.put_wrapper()
        self.put_real_gh()
        self.put_gh_source()
        rc = self.run_bootstrap()
        self.assertEqual(self.sudo_calls(), [CLEAN, MARKER], "The sudo calls, in order")
        self.assertEqual(rc, 0, "The bootstrap exited %d: %s" % (rc, self.err))


class BootstrapVersions(BootstrapBase):
    """A sound toolchain host with the token wrapper: what the version lines print."""

    build_essential_installed = True
    gh_present = True

    def check_the_lines(self, on_stdin=False):
        rc = self.run_bootstrap(on_stdin)
        self.assertEqual(rc, 0, "The bootstrap exited %d: %s" % (rc, self.err[:2000]))
        lines = self.version_lines()
        # Cut for the message alone, since a planted fault can print a megabyte.
        self.assertEqual([line[:200] for line in lines[:13]], VERSION_LINES)
        self.assertEqual(len(lines), len(VERSION_LINES), "The count of version lines")
        self.assertEqual(self.sudo_calls(), [CLEAN, MARKER], "The sudo calls, in order")

    def every_tool_prints(self, more, times):
        """Makes each of the eleven tools print its line and then `more`, `times` times over."""

        def body(line):
            # The stand-in shell writes by itself and ends on its last write's status, so a reader
            # that stops early kills it, or fails its write, as it would gh or gcc. This host's
            # cat ends with status 0 on a closed pipe, which would hide the fault.
            return (
                "printf '%%s\\n' %s || exit 1\n"
                "i=0\n"
                "while [ \"$i\" -lt %d ]; do printf '%%s\\n' %s || exit 1; i=$((i + 1)); done\n"
                % (sh_quote(line), times, sh_quote(more))
            )

        for name, line in (
            ("node", NODE),
            ("claude", CLAUDE),
            ("codex", CODEX),
            ("uv", UV),
            ("gcc", GCC),
            ("rustc", RUSTC),
            ("rustfmt", RUSTFMT),
        ):
            self.stand_in(name, body(line))
        self.stand_in("cargo", cargo_program(body(CARGO), body(CLIPPY)))
        self.put_real_gh(body(GH))
        write_program(self.real_bwrap, body(BWRAP))

    def test_a_sound_host_prints_the_eleven_lines_exactly(self):
        # (plants bs09-gh-through-wrapper, bs14-clippy-by-cargo)
        self.check_the_lines()

    def test_the_gh_line_is_the_real_ghs_not_the_wrappers(self):
        # (plant bs09-gh-through-wrapper)
        rc = self.run_bootstrap()
        self.assertEqual([line for line in self.version_lines() if line.startswith("gh ")], ["gh      " + GH])
        self.assertEqual(rc, 0, "The bootstrap exited %d: %s" % (rc, self.err))

    def test_of_several_lines_of_a_version_the_first_alone_is_printed(self):
        # (plant bs16-version-uncut)
        self.every_tool_prints("a further line", 2)
        self.check_the_lines()

    def test_a_version_far_longer_than_a_pipe_holds_fails_no_tool(self):
        # (plants bs11-head-pipe, bs16-version-uncut)
        self.every_tool_prints("x" * 63, 16384)
        self.check_the_lines()

    def test_what_a_tool_writes_to_stderr_passes_through_and_stays_off_its_version_line(self):
        # (plants bs19-stderr-in-version, bs20-stderr-hidden)
        warning = "a warning ahead of the version"
        warns = "printf '%%s\\n' %s >&2\n" % sh_quote(warning)
        self.stand_in("node", warns + version_program(NODE))
        self.put_real_gh(warns + version_program(GH))
        self.check_the_lines()
        self.assertEqual(self.err.splitlines(), [warning, warning], "The bootstrap's stderr")

    def test_the_script_fed_on_stdin_to_bash_runs_to_its_marker(self):
        # (plant bs18-stdin-read)
        self.check_the_lines(on_stdin=True)


class BootstrapToolThatDoesNotRun(BootstrapBase):
    """Each of the eleven tools, failing or not there: the bootstrap stops and writes no marker."""

    build_essential_installed = True
    gh_present = True

    def check_stops_at(self, index, command, status):
        label = VERSION_LINES[index].split()[0]
        message = 'bootstrap.sh: %s did not run: "%s" exited %d. The bootstrap stops here, and writes no marker.' % (
            label,
            command,
            status,
        )
        rc = self.run_bootstrap()
        self.assertEqual(rc, 1, "The bootstrap's exit status")
        self.assertEqual(
            [line for line in self.err.splitlines() if "did not run" in line], [message], "The message on stderr"
        )
        self.assertEqual(self.version_lines(), VERSION_LINES[:index], "The lines before it")
        self.assertEqual([c for c in self.sudo_calls() if c == MARKER], [], "The marker's call")

    def remove(self, name):
        os.remove(os.path.join(self.stand, name))

    def remove_real_gh(self):
        # Not there, and apt's install leaves none either.
        os.remove(self.real_gh)
        with open(self.no_install, "w", encoding="utf-8"):
            pass

    def test_node_failing_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.stand_in("node", failing_program(NODE))
        self.check_stops_at(0, "node --version", FAILS)

    def test_node_not_there_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.remove("node")
        self.check_stops_at(0, "node --version", NOT_THERE)

    def test_claude_failing_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.stand_in("claude", failing_program(CLAUDE))
        self.check_stops_at(1, "claude --version", FAILS)

    def test_claude_not_there_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.remove("claude")
        self.check_stops_at(1, "claude --version", NOT_THERE)

    def test_codex_failing_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.stand_in("codex", failing_program(CODEX))
        self.check_stops_at(2, "codex --version", FAILS)

    def test_codex_not_there_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.remove("codex")
        self.check_stops_at(2, "codex --version", NOT_THERE)

    def test_uv_failing_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.stand_in("uv", failing_program(UV))
        self.check_stops_at(3, "uv --version", FAILS)

    def test_uv_not_there_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.remove("uv")
        self.check_stops_at(3, "uv --version", NOT_THERE)

    def test_gh_failing_stops_the_bootstrap_naming_it_though_the_wrapper_answers(self):
        # (plants bs09-gh-through-wrapper, bs10-blank-version, bs12-marker-early)
        # (plants bs13-warn-only, bs15-message-stdout)
        self.put_real_gh(failing_program(GH))
        self.check_stops_at(4, "%s --version" % self.real_gh, FAILS)

    def test_an_install_that_leaves_no_real_gh_stops_the_bootstrap_though_the_wrapper_answers(self):
        # (plants bs09-gh-through-wrapper, bs10-blank-version, bs12-marker-early)
        # (plants bs13-warn-only, bs15-message-stdout)
        self.remove_real_gh()
        self.check_stops_at(4, "%s --version" % self.real_gh, NOT_THERE)

    def test_bwrap_failing_stops_the_bootstrap_naming_it(self):
        write_program(self.real_bwrap, failing_program(BWRAP))
        self.check_stops_at(5, "%s --version" % self.real_bwrap, FAILS)

    def test_bwrap_not_there_stops_the_bootstrap_though_one_on_path_answers(self):
        # (plant cx19-bwrap-from-path)
        os.remove(self.real_bwrap)
        self.check_stops_at(5, "%s --version" % self.real_bwrap, NOT_THERE)

    def test_gcc_failing_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.stand_in("gcc", failing_program(GCC))
        self.check_stops_at(6, "gcc --version", FAILS)

    def test_gcc_not_there_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.remove("gcc")
        self.check_stops_at(6, "gcc --version", NOT_THERE)

    def test_rustc_failing_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.stand_in("rustc", failing_program(RUSTC))
        self.check_stops_at(7, "rustc --version", FAILS)

    def test_rustc_not_there_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.remove("rustc")
        self.check_stops_at(7, "rustc --version", NOT_THERE)

    def test_cargo_failing_stops_the_bootstrap_naming_cargo(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.stand_in("cargo", cargo_program(failing_program(CARGO), failing_program(CLIPPY)))
        self.check_stops_at(8, "cargo --version", FAILS)

    def test_cargo_not_there_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.remove("cargo")
        self.check_stops_at(8, "cargo --version", NOT_THERE)

    def test_rustfmt_failing_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.stand_in("rustfmt", failing_program(RUSTFMT))
        self.check_stops_at(9, "rustfmt --version", FAILS)

    def test_rustfmt_not_there_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs15-message-stdout)
        self.remove("rustfmt")
        self.check_stops_at(9, "rustfmt --version", NOT_THERE)

    def test_cargo_clippy_failing_alone_stops_the_bootstrap_naming_clippy(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs14-clippy-by-cargo)
        # (plant bs15-message-stdout)
        self.stand_in("cargo", cargo_program(version_program(CARGO), failing_program(CLIPPY)))
        self.check_stops_at(10, "cargo clippy --version", FAILS)

    def test_clippy_not_there_stops_the_bootstrap_naming_it(self):
        # (plants bs10-blank-version, bs12-marker-early, bs13-warn-only, bs14-clippy-by-cargo)
        # (plant bs15-message-stdout)
        # Cargo's own answer to a subcommand it does not have.
        missing = "printf 'error: no such command: clippy\\n' >&2\nexit 101\n"
        self.stand_in("cargo", cargo_program(version_program(CARGO), missing))
        self.check_stops_at(10, "cargo clippy --version", 101)


ROWS = ("apt", "node", "claude", "uv", "rust")
START_LINE = "== Side by side: apt node claude uv rust. The output of each follows when it has ended."
HEADINGS = {
    "apt": ["== build-essential (gcc, for linking) and bubblewrap (for Codex's sandbox)", "== GitHub CLI"],
    "node": ["== Node (fnm; each project's .node-version picks its version)", "== Codex"],
    "claude": ["== Claude Code (native installer; updates itself)"],
    "uv": ["== uv"],
    "rust": ["== Rust (rustup for this user; stable, rustfmt, clippy)"],
}
# The first program each row starts on a new home that a hook can hold, and its last one.
FIRST = {"apt": "sudo-apt-get", "node": "curl-fnm", "claude": "curl-claude", "uv": "curl-uv", "rust": "curl-rustup"}
LAST = {"apt": "apt-gh", "node": "codex", "claude": "claude", "uv": "uv", "rust": "rustup-default"}

# A new user's files, and what the bootstrap leaves of them, as read on a real new host on 2026-12-28.
BASHRC = "# ~/.bashrc: a new user's\ncase $- in\n    *i*) ;;\n      *) return;;\nesac\n"
PROFILE = "# ~/.profile: a new user's\n"
CARGO_LINE = '. "$HOME/.cargo/env"\n'
BASHRC_AFTER = (
    BASHRC
    + """
# fnm: switch Node to the project's .node-version on cd.
export PATH="$HOME/.local/share/fnm:$PATH"
eval "$(fnm env --use-on-cd --version-file-strategy=recursive --shell bash)"
"""
    + CARGO_LINE
)
PROFILE_AFTER = PROFILE + CARGO_LINE
HALF_FILE = "exit 126\n"


class RowsBase(BootstrapBase):
    """A new home, with a stand-in for each installer that curl prints."""

    def setUp(self):
        super().setUp()
        for name in ("claude", "uv", "node", "npm", "codex", "rustc", "cargo", "rustfmt", "fnm"):
            os.remove(os.path.join(self.stand, name))
        for name in (".local", ".cargo"):
            shutil.rmtree(os.path.join(self.home, name))
        self.write(os.path.join(self.home, ".bashrc"), BASHRC)
        self.write(os.path.join(self.home, ".profile"), PROFILE)
        self.parts = os.path.join(self.root, "parts")
        os.mkdir(self.parts)
        parts = sh_quote(self.parts)

        curl = ['case " $* " in\n']
        for name, url in (
            ("fnm", "https://fnm.vercel.app/install"),
            ("claude", "https://claude.ai/install.sh"),
            ("uv", "https://astral.sh/uv/install.sh"),
            ("rustup", "https://sh.rustup.rs"),
            ("gh", "https://cli.github.com/packages/githubcli-archive-keyring.gpg"),
        ):
            curl.append("  *' %s '*) name=%s ;;\n" % (url, name))
        curl.append("  *) echo 'curl: another address' >&2; exit 2 ;;\nesac\n")
        curl.append(self.hook("curl-$name"))
        curl.append('if [ "$name" != gh ]; then cat %s/"$name"-installer; fi\n' % parts)
        self.stand_in("curl", "".join(curl))

        # fnm: `default` makes the Node that `env` puts on PATH, with the npm that installs Codex.
        self.part("node", version_program(NODE))
        self.part("codex-program", version_program(CODEX))
        self.part(
            "npm",
            'if [ "$1" != install ]; then exit 0; fi\n'
            + self.hook("codex")
            + "case \" $* \" in *' -g @openai/codex@latest '*) ;; *) exit 2 ;; esac\n"
            'ln -f %s/codex-program "$HOME/node-default/codex"\n' % parts,
        )
        self.part(
            "fnm",
            "case \"$1\" in\n--version) echo 'fnm 1.38.1' ;;\n"
            "env)\n" + self.hook("fnm-env") + 'printf \'export PATH="%s:$PATH"\\n\' "$HOME/node-default" ;;\n'
            "install)\n" + self.hook("fnm-install") + ";;\n"
            "ls-remote)\n" + self.hook("fnm-ls-remote") + "printf '%s\\n' 'v22.0.0 (Jod)' 'v24.0.0 (Krypton)' ;;\n"
            "default)\n" + self.hook("fnm-default") + '[ "$2" = v24.0.0 ] || exit 2\n'
            'mkdir -p "$HOME/node-default"\n'
            'ln -f %s/node %s/npm "$HOME/node-default" ;;\n'
            "esac\nexit 0\n" % (parts, parts),
        )
        self.part(
            "fnm-installer",
            self.hook("fnm") + '[ "$1" = --skip-shell ] || exit 2\n'
            'mkdir -p "$HOME/.local/share/fnm"\n'
            'ln -f %s/fnm "$HOME/.local/share/fnm/fnm"\n' % parts,
        )
        self.part("claude-program", version_program(CLAUDE))
        self.part(
            "claude-installer",
            self.hook("claude") + 'mkdir -p "$HOME/.local/bin"\n'
            'ln -f %s/claude-program "$HOME/.local/bin/claude"\n' % parts,
        )
        # As uv's own does, it edits the shell's files unless its folder is on PATH.
        self.part("uv-program", version_program(UV))
        self.part(
            "uv-installer",
            self.hook("uv") + 'mkdir -p "$HOME/.local/bin"\n'
            'ln -f %s/uv-program "$HOME/.local/bin/uv"\n'
            'case ":$PATH:" in *":$HOME/.local/bin:"*) exit 0 ;; esac\n'
            "for f in .profile .bashrc; do\n"
            "  printf '\\n%%s\\n' '. \"$HOME/.local/bin/env\"' >> \"$HOME/$f\"\ndone\n" % parts,
        )
        self.part("rustc", version_program(RUSTC))
        self.part("rustfmt", version_program(RUSTFMT))
        self.part("cargo", cargo_program(version_program(CARGO), version_program(CLIPPY)))
        self.part(
            "rustup",
            'case "$1" in\ntoolchain)\n'
            + self.hook("rustup-toolchain")
            + ";;\ndefault)\n"
            + self.hook("rustup-default")
            + ";;\nesac\nexit 0\n",
        )
        # As rustup's own does, it appends its line to each file that does not hold it.
        self.part(
            "rustup-installer",
            self.hook("rustup") + 'mkdir -p "$HOME/.cargo/bin"\n'
            'for p in rustup rustc rustfmt cargo; do ln -f %s/$p "$HOME/.cargo/bin/$p"; done\n'
            ': > "$HOME/.cargo/env"\n'
            "for f in .profile .bashrc; do\n"
            "  grep -qF '.cargo/env' \"$HOME/$f\" || "
            "printf '%%s\\n' '. \"$HOME/.cargo/env\"' >> \"$HOME/$f\"\ndone\n" % parts + self.hook("rustup-installed"),
        )

    def write(self, path, text):
        with open(path, "w", encoding="utf-8", newline="") as fh:
            fh.write(text)

    def read(self, *path):
        with open(os.path.join(*path), encoding="utf-8", newline="") as fh:
            return fh.read()

    def part(self, name, body):
        write_program(os.path.join(self.parts, name), body)

    def on(self, name, lines):
        """What the stand-in `name` does once it has left its mark: lines of sh."""
        self.write(os.path.join(self.hooks, name), lines)

    def wait_for(self, *names):
        """Lines of sh that wait, for 20 seconds at most, until each file is in `marks`."""
        there = " && ".join("[ -e %s ]" % sh_quote(os.path.join(self.marks, n)) for n in names)
        return (
            "n=0\nuntil %s; do\n  n=$((n + 1))\n"
            "  if [ \"$n\" -gt 400 ]; then echo 'Waited in vain' >&2; exit 99; fi\n"
            "  sleep 0.05\ndone\n" % there
        )

    def mark(self, name):
        self.write(os.path.join(self.marks, name), "")

    def marked(self, *names):
        return [n for n in names if os.path.exists(os.path.join(self.marks, n))]

    def forget_marks(self):
        for name in os.listdir(self.marks):
            os.remove(os.path.join(self.marks, name))

    def sections(self):
        """The output of each row by its name, from the line that says it ended to the next such line."""
        found, name = {}, None
        for line in self.out.splitlines():
            m = re.match(r"== Row (\w+): (?:done|failed with exit code \d+) after \d+ s$", line)
            if m:
                name = m.group(1)
                self.assertNotIn(name, found, "A row that ended twice")
                found[name] = []
            elif line.startswith("== All rows ended after "):
                name = None
            elif name is not None:
                found[name].append(line)
        return found

    def check_sound(self, rc):
        self.assertEqual(rc, 0, "The bootstrap exited %d: %s" % (rc, self.err[:2000]))
        self.assertEqual(self.version_lines(), VERSION_LINES)
        self.assertEqual(self.sudo_calls()[-1], MARKER, "The last sudo call")
        self.assertEqual(self.read(self.home, ".bashrc"), BASHRC_AFTER)
        self.assertEqual(self.read(self.home, ".profile"), PROFILE_AFTER)
        self.assertEqual(os.listdir(self.tmp), [], "Left in the temp folder")


class BootstrapRows(RowsBase):
    def test_a_new_home_gets_every_tool_and_its_shell_files_byte_for_byte(self):
        # (plants bp01-bashrc-late, bp02-local-bin-not-on-path, bp03-path-lost, bp04-rows-left)
        self.check_sound(self.run_bootstrap())
        self.assertEqual(self.err, "")

    def test_the_five_rows_run_at_the_same_time(self):
        # (plant bp05-one-after-another) Each row's first program waits for every other row's.
        for name in FIRST.values():
            self.on(name, self.wait_for(*FIRST.values()))
        self.check_sound(self.run_bootstrap())

    def test_each_rows_output_is_whole_under_its_headings(self):
        # (plants bp05-one-after-another, bp06-output-mixed)
        say = "".join('echo "$name %d"\necho "$name %d, on stderr" >&2\nsleep 0.02\n' % (i, i) for i in range(8))
        for name in ("sudo-apt-get", "fnm", "claude", "uv", "rustup"):
            self.on(name, "name=%s\n" % name + self.wait_for("sudo-apt-get", "fnm", "claude", "uv", "rustup") + say)

        def said(name):
            return [line for i in range(8) for line in ("%s %d" % (name, i), "%s %d, on stderr" % (name, i))]

        self.check_sound(self.run_bootstrap())
        apt, node = HEADINGS["apt"], HEADINGS["node"]
        # The apt row's update runs twice, once under each heading. apt-get's stderr follows its stdout.
        said_by_apt = said("sudo-apt-get")[::2] + said("sudo-apt-get")[1::2]
        self.assertEqual(
            self.sections(),
            {
                "apt": apt[:1] + said_by_apt + apt[1:] + said_by_apt,
                "node": node[:1] + said("fnm") + node[1:],
                "claude": HEADINGS["claude"] + said("claude"),
                "uv": HEADINGS["uv"] + said("uv"),
                "rust": HEADINGS["rust"] + said("rustup"),
            },
        )
        self.assertEqual(self.out.splitlines()[0], START_LINE)

    def test_no_installer_reads_the_script_from_its_stdin(self):
        # (plant bp07-rows-read-the-script)
        names = [
            "curl-fnm",
            "curl-claude",
            "curl-uv",
            "curl-rustup",
            "apt-build",
            "apt-gh",
            "fnm-install",
            "codex",
            "rustup-toolchain",
        ]
        for name in names:
            self.on(name, "cat > %s\n" % sh_quote(os.path.join(self.root, "read-by-" + name)))
        rc = self.run_bootstrap(on_stdin=True)
        self.assertEqual({n: self.read(self.root, "read-by-" + n)[:200] for n in names}, dict.fromkeys(names, ""))
        self.check_sound(rc)

    def test_codex_is_installed_with_the_node_the_same_run_made(self):
        # (plant bp08-codex-row) npm is nowhere before `fnm default` has made it.
        self.on("fnm-default", "sleep 0.3\n")
        self.check_sound(self.run_bootstrap())
        self.assertEqual(self.marked("fnm-default", "codex"), ["fnm-default", "codex"])

    def test_a_second_run_updates_codex_and_the_toolchain_and_leaves_the_rest(self):
        # (plant bp09-bashrc-every-run)
        self.check_sound(self.run_bootstrap())
        self.forget_marks()
        os.remove(self.calls)
        self.put_gh_source()
        self.stand_in("dpkg", "exit 0\n")
        self.check_sound(self.run_bootstrap())
        self.assertEqual(self.sudo_calls(), [CLEAN, MARKER])
        self.assertEqual(
            sorted(os.listdir(self.marks)),
            [
                "codex",
                "fnm-default",
                "fnm-env",
                "fnm-install",
                "fnm-ls-remote",
                "rustup-default",
                "rustup-toolchain",
                "sudo-apt-get",
                "sudo-install",
            ],
        )


class BootstrapWithLittleRoom(BootstrapBase):
    """An update is unpacked beside the old tool, and npm without the room for it takes Codex away and ends with 0."""

    build_essential_installed = True
    gh_present = True
    KEPT = (
        "Not updated: Node and Codex, since less than 1024 MiB is free. They run as they are.",
        "Not updated: Rust, since less than 1024 MiB is free. It runs as it is.",
    )
    NODE_CALLS = ("fnm install --lts", "npm install -g @openai/codex@latest --no-fund --no-audit --loglevel=error")
    RUST_CALLS = ("rustup toolchain install stable --profile minimal --component rustfmt --component clippy",)

    def setUp(self):
        super().setUp()
        self.log = os.path.join(self.root, "updates")
        record = 'echo "$(basename "$0") $*" >> %s\n' % sh_quote(self.log)
        os.symlink("/usr/bin/basename", os.path.join(self.safe, "basename"))
        self.stand_in("npm", record + version_program("10.0.0"))
        fnm = os.path.join(self.home, ".local", "share", "fnm", "fnm")
        for path in (fnm, os.path.join(self.stand, "fnm")):
            write_program(path, record + FNM)
        write_program(os.path.join(self.home, ".cargo", "bin", "rustup"), record + "exit 0\n")
        self.stand_in("cargo-clippy", version_program(CLIPPY))

    def updates(self):
        """Runs it; returns which of the two rows updated what is there."""
        if os.path.exists(self.log):
            os.remove(self.log)
        self.assertEqual(self.run_bootstrap(), 0, self.err[:2000])
        self.kept = sorted(line for line in self.out.splitlines() if line.startswith("Not updated"))
        with open(self.log, encoding="utf-8") as fh:
            calls = fh.read().splitlines()
        return tuple(all(c in calls for c in row) for row in (self.NODE_CALLS, self.RUST_CALLS)), calls

    def test_what_is_there_and_runs_is_left_as_it_is(self):
        # (plants al20-little-room-unread, al21-only-codex-kept)
        for mib, block in ((1023, 4096), (0, 4096), (1023, 1024)):
            with self.subTest(mib=mib, block=block):
                self.free(mib, block)
                row, calls = self.updates()
                self.assertEqual(row, (False, False))
                self.assertEqual([c for c in calls if " install" in c or " default" in c], [])
                self.assertEqual(self.kept, sorted(self.KEPT))
                self.assertTrue(os.path.islink(os.path.join(self.home, ".local", "bin", "cargo")))

    def test_1_gib_free_is_enough_and_so_is_a_count_that_cannot_be_read(self):
        # (plants al22-1-gib-is-too-little, al23-unread-keeps)
        self.free(1024)
        self.assertEqual(self.updates()[0], (True, True))
        for body in ("exit 1\n", "echo '? 4096'\n"):
            write_program(os.path.join(self.stand, "stat"), body)
            self.assertEqual(self.updates()[0], (True, True))
            self.assertEqual(self.kept, [])

    def test_what_does_not_run_is_installed_with_little_room_too(self):
        # (plant al24-kept-though-it-does-not-run) The tool runs once its row's installer has been called.
        self.free(100)
        for tool, call, rows in (
            ("codex", "npm install", (True, False)),
            ("node", "fnm install", (True, False)),
            ("rustfmt", "rustup toolchain", (False, True)),
            ("cargo-clippy", "rustup toolchain", (False, True)),
        ):
            with self.subTest(tool=tool):
                path = os.path.join(self.stand, tool)
                with open(path, encoding="utf-8") as fh:
                    sound = fh.read().split("\n", 1)[1]
                write_program(path, "grep -q '^%s' %s || exit 127\n%s" % (call, sh_quote(self.log), sound))
                self.assertEqual(self.updates()[0], rows)
                write_program(path, sound)


class BootstrapRowThatFails(RowsBase):
    """An installer that fails ends its row alone; the script names it and writes no marker."""

    def check_failures(self, failures):
        """`failures`: (stand-in, status, row, heading's index, what MUST NOT start after it)."""
        for name, status, _, _, _ in failures:
            self.on(name, "exit %d\n" % status)
        rc = self.run_bootstrap()
        self.assertEqual(
            sorted(self.err.splitlines()),
            sorted(
                'bootstrap.sh: Row %s failed with exit code %d, at "%s". The other rows were not '
                "stopped for it. The bootstrap stops here, and writes no marker." % (row, status, HEADINGS[row][at][3:])
                for _, status, row, at, _ in failures
            ),
        )
        self.assertEqual(rc, 1, "The bootstrap's exit status")
        for _, _, _, _, after in failures:
            self.assertEqual(self.marked(*after), [], "Started after its row had failed")
        failed = {f[2] for f in failures}
        sound = [LAST[row] for row in ROWS if row not in failed]
        self.assertEqual(self.marked(*sound), sound, "The last program of each other row")
        ends = dict(re.findall(r"^== Row (\w+): (\w+)", self.out, re.M))
        self.assertEqual(ends, {row: "failed" if row in failed else "done" for row in ROWS})
        self.assertNotIn("== Versions", self.out)
        self.assertNotIn(MARKER, self.sudo_calls())
        self.assertEqual(os.listdir(self.tmp), [], "Left in the temp folder")

    def test_apt_that_fails_at_build_essential(self):
        # (plants bp10-errexit-lost, bp11-first-failure-ends-all, bp12-failure-unseen)
        self.check_failures([("apt-build", 100, "apt", 0, ["curl-gh", "apt-gh"])])

    def test_apt_that_fails_at_gh(self):
        # (plants bp11-first-failure-ends-all, bp12-failure-unseen)
        self.check_failures([("apt-gh", 100, "apt", 1, [])])

    def test_node_whose_installer_cannot_be_fetched(self):
        # (plants bp10-errexit-lost, bp12-failure-unseen)
        self.check_failures([("curl-fnm", 22, "node", 0, ["fnm-env", "fnm-install", "codex"])])

    def test_node_whose_environment_cannot_be_read(self):
        # (plant bp13-eval-hides)
        self.check_failures([("fnm-env", 7, "node", 0, ["fnm-install", "codex"])])

    def test_node_whose_install_fails(self):
        # (plants bp10-errexit-lost, bp12-failure-unseen)
        self.check_failures([("fnm-install", 5, "node", 0, ["fnm-ls-remote", "fnm-default", "codex"])])

    def test_node_whose_list_cannot_be_read(self):
        # (plant bp14-list-hides)
        self.check_failures([("fnm-ls-remote", 6, "node", 0, ["fnm-default", "codex"])])

    def test_codex_that_fails_is_named_and_node_is_not(self):
        # (plant bp12-failure-unseen)
        self.check_failures([("codex", 9, "node", 1, [])])

    def test_claude_whose_installer_fails(self):
        # (plants bp11-first-failure-ends-all, bp12-failure-unseen)
        self.check_failures([("claude", 3, "claude", 0, [])])

    def test_claude_whose_installer_cannot_be_fetched(self):
        self.check_failures([("curl-claude", 22, "claude", 0, [])])

    def test_uv_whose_installer_fails(self):
        # (plants bp11-first-failure-ends-all, bp12-failure-unseen)
        self.check_failures([("uv", 4, "uv", 0, [])])

    def test_rust_whose_installer_fails(self):
        # (plants bp10-errexit-lost, bp12-failure-unseen)
        self.check_failures([("rustup", 8, "rust", 0, ["rustup-toolchain", "rustup-default"])])

    def test_rust_whose_toolchain_fails(self):
        # (plants bp10-errexit-lost, bp12-failure-unseen)
        self.check_failures([("rustup-toolchain", 11, "rust", 0, ["rustup-default"])])
        self.assertFalse(os.path.lexists(os.path.join(self.home, ".local", "bin", "cargo")))

    def test_two_rows_that_fail_are_both_named(self):
        # (plants bp11-first-failure-ends-all, bp15-last-failure-alone)
        self.check_failures([("claude", 3, "claude", 0, []), ("rustup-toolchain", 11, "rust", 0, ["rustup-default"])])

    def test_five_rows_that_fail_are_all_named(self):
        # (plants bp11-first-failure-ends-all, bp15-last-failure-alone)
        self.check_failures(
            [
                ("apt-build", 100, "apt", 0, ["apt-gh"]),
                ("fnm-install", 5, "node", 0, ["codex"]),
                ("claude", 3, "claude", 0, []),
                ("uv", 4, "uv", 0, []),
                ("rustup", 8, "rust", 0, ["rustup-toolchain"]),
            ]
        )


class BootstrapRunThatIsWatchedOrCut(RowsBase):
    """The script as a process this test reads as it runs, or ends in the middle."""

    def start(self):
        copy = self.script_copy()
        self.check_nothing_real_is_reachable()
        # The script and every program it starts hold the pipe's other end, so its end of file says that
        # none of them is left.
        self.alive, held = os.pipe()
        self.addCleanup(os.close, self.alive)
        try:
            with open(copy, "rb") as fh:
                proc = subprocess.Popen(
                    [os.path.join(self.safe, "bash"), "-s"],
                    env=self.run_env(),
                    cwd=self.home,
                    stdin=fh,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    pass_fds=(held,),
                )
        finally:
            os.close(held)
        self.addCleanup(proc.stdout.close)  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        return proc

    def check_all_ended(self):
        ready, _, _ = select.select([self.alive], [], [], 30)
        self.assertEqual(ready, [self.alive], "A program of the run is still there after 30 seconds")
        self.assertEqual(os.read(self.alive, 1), b"")

    def lines_until(self, proc, start):  # noqa: RET503  # fail() does not return
        lines = []
        for raw in proc.stdout:
            lines.append(raw.decode("utf-8", "replace").rstrip("\n"))
            if lines[-1].startswith(start):
                return lines
        self.fail("No line that starts with %r; read: %r" % (start, lines))

    def test_a_person_sees_the_rows_start_and_each_one_end_with_its_seconds(self):
        # (plants bp05-one-after-another, bp16-printed-at-the-end)
        for row in ROWS:
            if row != "uv":
                self.on(FIRST[row], self.wait_for("go"))
        self.on("curl-uv", self.wait_for("go-uv") + "sleep 1.1\n")
        proc = self.start()
        self.assertEqual(self.lines_until(proc, "== ")[-1], START_LINE)
        self.mark("go-uv")
        # Every other row waits, so this line is read while they run.
        line = self.lines_until(proc, "== Row ")[-1]
        self.assertRegex(line, r"\A== Row uv: done after [1-9]\d* s\Z")
        self.mark("go")
        self.lines_until(proc, "== All rows ended after ")
        proc.stdout.read()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        self.assertEqual(proc.wait(timeout=60), 0)

    def check_cut(self, cut, *also, apt="sudo-apt-get"):
        """The apt and rust rows are held, apt in its call `apt`, when `cut` ends the script."""
        self.on(apt, self.wait_for("go"))
        self.on("rustup-installed", self.wait_for("go"))
        proc = self.start()
        self.lines_until(proc, "== ")
        cut(proc)
        self.assertNotEqual(proc.wait(timeout=30), 0)
        self.assertEqual(os.listdir(self.tmp), [], "Left in the temp folder")
        self.assertEqual(self.marked("curl-gh", "rustup-toolchain"), [])
        self.mark("go")
        self.check_all_ended()
        # Each held call ran to its end, and its row started no other, not even apt's install after its update.
        after = ("apt-build", "curl-gh", "apt-gh", "rustup-toolchain", *also)
        self.assertEqual(self.marked(*after), [apt] if apt in after else [])
        self.assertNotIn(MARKER, self.sudo_calls())
        self.check_sound(self.run_bootstrap())

    def test_a_connection_that_ends_leaves_no_row_running_and_the_next_run_is_sound(self):
        # (plants bp17-rows-go-on, bp04-rows-left)
        def cut(proc):
            proc.stdout.close()
            self.mark("reader-gone")

        self.on("curl-uv", self.wait_for("reader-gone"))
        self.on("curl-claude", self.wait_for("reader-gone"))
        self.on("curl-fnm", self.wait_for("reader-gone"))
        self.check_cut(cut)

    def test_a_script_that_is_ended_leaves_no_row_running_and_the_next_run_is_sound(self):
        # (plants bp17-rows-go-on, bp04-rows-left, bp22-held-row-unnamed, al17-gone-folder-goes-on)
        self.check_ended_in("sudo-apt-get")

    def test_a_script_that_is_ended_in_apts_install_starts_nothing_after_it(self):
        # (plant al18-no-parent-check-in-apt)
        self.check_ended_in("apt-build")

    def check_ended_in(self, apt):
        self.on("fnm-default", self.wait_for("go"))

        def cut(proc):
            held = [apt, "rustup-installed", "fnm-default"]
            for _ in range(400):
                if self.marked(*held) == held:
                    break
                time.sleep(0.05)
            self.assertEqual(self.marked(*held), held)
            proc.terminate()
            # What a run that was stopped was waiting for.
            said = proc.stdout.read().decode("utf-8", "replace")
            for row, heading in (("apt", "build-essential"), ("rust", "Rust"), ("node", "Node")):
                self.assertRegex(
                    said,
                    r"(?m)^== Row %s: not ended after \d+ s, when the script was stopped\n"
                    r"== %s" % (row, heading),
                )

        self.check_cut(cut, "codex", apt=apt)

    def test_a_run_waits_for_another_of_the_same_user_to_end(self):
        # (plant bp23-two-at-once) A row that outlives its run holds the lock too.
        home = os.open(self.home, os.O_RDONLY)
        self.addCleanup(os.close, home)
        fcntl.flock(home, fcntl.LOCK_EX)
        proc = self.start()
        time.sleep(0.5)
        self.assertEqual((proc.poll(), select.select([proc.stdout], [], [], 0)[0]), (None, []))  # pyright: ignore[reportArgumentType]  # It was started with a pipe
        fcntl.flock(home, fcntl.LOCK_UN)
        self.lines_until(proc, "== All rows ended")
        proc.stdout.read()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        self.assertEqual(proc.wait(timeout=30), 0)

    def test_a_run_that_waited_in_vain_says_so(self):
        self.stand_in("flock", "exit 1\n")
        self.assertEqual((self.run_bootstrap(), self.sudo_calls()), (1, []))
        self.assertIn("Another bootstrap of this user did not end within 10 minutes.", self.err)

    def test_a_host_with_no_unzip_gets_it_before_the_rows(self):
        # (plant bp24-no-unzip)
        os.remove(os.path.join(self.stand, "unzip"))
        self.run_bootstrap()
        self.assertLess(self.out.index("== unzip"), self.out.index("== Side by side"))
        self.assertEqual(
            self.sudo_calls()[:2],
            [
                "apt-get\t-o\tDPkg::Lock::Timeout=300\tupdate\t-qq",
                "apt-get\t-o\tDPkg::Lock::Timeout=300\tinstall\t-y\t-qq\tunzip",
            ],
        )

    def test_a_home_with_half_of_each_tool_is_made_whole(self):
        # (plants bp18-half-fnm, bp19-half-claude, bp20-half-uv, bp21-half-rustup)
        # What a cut run can leave: programs that do not run, and rustup with none of its proxies and
        # no env file.
        for path in (".local/share/fnm/fnm", ".local/bin/claude", ".local/bin/uv", ".cargo/bin/rustup"):
            full = os.path.join(self.home, path)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            write_program(full, HALF_FILE)
        self.check_sound(self.run_bootstrap())


class BootstrapNamesTheWaitForAptsLocks(unittest.TestCase):
    def test_the_shipped_script_waits_600_seconds_at_most_and_5_between_two_tries(self):
        with open(SCRIPT, encoding="utf-8") as fh:
            lines = fh.read().split("\n")
        self.assertEqual(
            [line for line in lines if re.match(r"\s*apt_lock_(limit|pause)=", line)],
            [LOCK_LIMIT_LINE, LOCK_PAUSE_LINE],
        )

    def test_the_shipped_script_calls_apt_get_in_one_place(self):
        # (plant al10-a-call-beside-the-function)
        with open(SCRIPT, encoding="utf-8") as fh:
            lines = [line.strip() for line in fh if not line.lstrip().startswith("#")]
        calls = [line for line in lines if re.search(r"(^|[\s;(])apt-get\s", line)]
        self.assertEqual(len(calls), 1, "Lines that call apt-get: %r" % calls)
        self.assertTrue(calls[0].startswith("sudo apt-get -o DPkg::Lock::Timeout=300 "))


class AptLockBase(BootstrapBase):
    """A new host whose apt-get meets a lock in the calls that a case names."""

    def when(self, name, word, lines, times=1, status=100, slow=False):
        """apt-get's call with `word` writes `lines` to stderr and ends with `status`, `times` times."""
        count = sh_quote(os.path.join(self.root, "count-" + word))
        body = (
            "case \" $* \" in *' %s '*)\n"
            "  n=0; if [ -e %s ]; then read -r n < %s; fi\n"
            '  if [ "$n" -lt %d ]; then\n'
            "    echo $((n + 1)) > %s\n    %s\n    printf '%%s\\n' %s >&2\n    exit %d\n  fi ;;\nesac\n"
            % (word, count, count, times, count, "sleep 1" if slow else ":", " ".join(map(sh_quote, lines)), status)
        )
        with open(os.path.join(self.hooks, name), "a", encoding="utf-8") as fh:
            fh.write(body)

    def forget(self):
        for name in os.listdir(self.hooks):
            os.remove(os.path.join(self.hooks, name))
        for name in os.listdir(self.root):
            if name.startswith("count-"):
                os.remove(os.path.join(self.root, name))
        for path in (self.calls, self.real_gh):
            if os.path.exists(path):
                os.remove(path)

    def run_and_read(self, on_stdin=False):
        rc = self.run_bootstrap(on_stdin)
        self.check_no_timeout(self.sudo_calls())
        self.assertEqual(os.listdir(self.tmp), [], "Left in the temp folder")
        return rc, [c for c in self.sudo_calls() if c.startswith("apt-get")]

    def waits(self):
        return [line for line in self.out.splitlines() if line.startswith(WAITING)]

    def check_sound(self, rc, waits):
        self.assertEqual(rc, 0, "The bootstrap exited %d: %s" % (rc, self.err))
        self.assertEqual(self.waits(), [WAITING + w for w in waits])
        self.assertEqual(self.sudo_calls()[-1], MARKER, "The last sudo call")
        self.assertEqual(self.version_lines(), VERSION_LINES)
        # What a try that only met the lock wrote is not passed on.
        self.assertNotIn("E: ", self.out + self.err)


class BootstrapAptLocks(AptLockBase):
    def test_a_held_lists_lock_that_comes_free(self):
        # (plant al01-no-retry)
        self.when("sudo-apt-get", "update", LISTS_LINES, times=2)
        rc, calls = self.run_and_read()
        self.assertEqual(calls, [UPDATE] * 2 + APT_ALL)
        self.check_sound(rc, [LISTS_HELD])

    def test_a_held_archives_lock_that_comes_free_in_an_install(self):
        # (plants al01-no-retry, al05-archives-not-covered)
        self.when("apt-gh", "install", ARCHIVES_LINES)
        rc, calls = self.run_and_read()
        self.assertEqual(calls, APT_ALL[:4] + [GH_INSTALL, CLEAN])
        self.check_sound(rc, [ARCHIVES_HELD])

    def test_a_clean_that_meets_both_locks_at_once(self):
        # (plants al01-no-retry, al05-archives-not-covered)
        self.when("sudo-apt-get", "clean", ARCHIVES_LINES + LISTS_LINES)
        rc, calls = self.run_and_read()
        self.assertEqual(calls, APT_ALL + [CLEAN])
        self.check_sound(rc, [ARCHIVES_HELD])

    def test_one_lock_after_the_other(self):
        self.when("sudo-apt-get", "update", LISTS_LINES)
        self.when("apt-build", "install", ARCHIVES_LINES)
        rc, calls = self.run_and_read()
        self.assertEqual(calls, [UPDATE, UPDATE, BUILD_INSTALL, BUILD_INSTALL] + APT_ALL[2:])
        self.check_sound(rc, [LISTS_HELD, ARCHIVES_HELD])

    def test_the_forms_that_name_no_holder_or_are_in_another_language(self):
        # (plants al06-english-alone, al14-11-not-waited) 11 is a held lock whose holder apt did not find. The third is no
        # translation of apt's own: it shows that the path decides.
        for held in (
            "Could not get lock /var/lib/apt/lists/lock - open (11: Resource temporarily unavailable)",
            "Could not get lock /var/lib/apt/lists/lock. It is held by process 10806",
            "Sperre /var/lib/apt/lists/lock ist belegt",
        ):
            with self.subTest(held=held):
                self.forget()
                self.when("sudo-apt-get", "update", ("E: " + held, LISTS_LINES[1]))
                rc, calls = self.run_and_read()
                self.assertEqual(calls, [UPDATE] + APT_ALL)
                self.check_sound(rc, [held])

    def test_any_other_failure_ends_the_row_at_once_with_its_status(self):
        # (plants al02-retry-on-any-error, al04-open-failures-waited-for, al07-status-lost)
        opened = "E: Could not open lock file /var/lib/apt/lists/lock - open (%s)"
        for status, lines in (
            (100, ("E: Unable to locate package build-essential",)),
            (7, ("E: The repository is not signed.",)),
            (100, (opened % "28: No space left on device", LISTS_LINES[1])),
            (100, (opened % "13: Permission denied", LISTS_LINES[1])),
            (100, (opened % "30: Read-only file system", LISTS_LINES[1])),
            (100, (*ARCHIVES_LINES, opened % "13: Permission denied", LISTS_LINES[1])),
            (100, ("E: Could not get lock /var/lib/dpkg/lock-frontend. It is held by process 10806 (dpkg)",)),
            (
                100,
                (
                    "E: Unable to acquire the dpkg frontend lock (/var/lib/dpkg/lock-frontend), is another process using it?",
                ),
            ),
            (100, ("E: Could not get lock /var/lib/dpkg/lock. It is held by process 10806 (dpkg)",)),
            (100, LISTS_LINES[1:]),
        ):
            with self.subTest(status=status, lines=lines):
                self.forget()
                self.when("sudo-apt-get", "update", lines, status=status)
                rc, calls = self.run_and_read()
                self.assertEqual((rc, calls), (1, [UPDATE]))
                self.assertIn('Row apt failed with exit code %d, at "build-essential' % status, self.err)
                self.assertEqual(self.waits(), [])
                self.assertEqual([self.out.count(line + "\n") for line in lines], [1] * len(lines))
                self.assertNotIn(GAVE_UP, self.out + self.err)

    def test_what_a_sound_call_writes_to_stderr_is_passed_on_once(self):
        # (plant al08-stderr-dropped)
        warning = "W: A warning of apt's"
        with open(os.path.join(self.hooks, "apt-gh"), "w", encoding="utf-8") as fh:
            fh.write("echo %s >&2\n" % sh_quote(warning))
        rc, calls = self.run_and_read()
        self.assertEqual((rc, calls), (0, APT_ALL))
        self.assertEqual((self.out + self.err).count(warning), 1)

    def test_apt_get_does_not_read_the_script_from_its_stdin(self):
        # (plant al09-stdin-read) unzip's step and the clean run outside the rows.
        os.remove(os.path.join(self.stand, "unzip"))
        self.when("sudo-apt-get", "update", LISTS_LINES)
        read = os.path.join(self.root, "read-by-apt")
        with open(os.path.join(self.hooks, "sudo-apt-get"), "a", encoding="utf-8") as fh:
            fh.write("cat >> %s\n" % sh_quote(read))
        rc, calls = self.run_and_read(on_stdin=True)
        with open(read, encoding="utf-8") as fh:
            self.assertEqual(fh.read()[:200], "")
        self.assertEqual(calls, [UPDATE, UPDATE, GH_INSTALL.replace("\tgh", "\tunzip")] + APT_ALL)
        self.check_sound(rc, [LISTS_HELD])

    def test_a_program_that_keeps_apts_stderr_open_does_not_hold_the_run(self):
        # (plant al11-stderr-by-a-pipe) It ends once this test says so, or after 20 seconds.
        go, ended = os.path.join(self.root, "go"), os.path.join(self.root, "ended")
        with open(os.path.join(self.hooks, "apt-build"), "w", encoding="utf-8") as fh:
            fh.write(
                "{ n=0; until [ -e %s ] || [ $n -ge 400 ]; do n=$((n + 1)); sleep 0.05; done; : > %s; } >/dev/null &\n"
                % (sh_quote(go), sh_quote(ended))
            )
        rc, _ = self.run_and_read()
        waited_for = os.path.exists(ended)
        with open(go, "w", encoding="utf-8"):
            pass
        for _ in range(400):
            if os.path.exists(ended):
                break
            time.sleep(0.05)
        self.assertEqual((rc, waited_for, os.path.exists(ended)), (0, False, True))


class BootstrapAptLockThatIsNotFreed(AptLockBase):
    lock_limit = 4

    def test_the_row_ends_with_apts_status_and_words(self):
        # (plants al01-no-retry, al07-status-lost, al12-tries-not-counted) Each try takes a second, which counts,
        # so there are 3, or 2 on a busy host, and not 5.
        self.when("apt-build", "install", ARCHIVES_LINES, times=50, slow=True)
        rc, calls = self.run_and_read()
        self.assertEqual(rc, 1)
        self.assertEqual(calls, [UPDATE] + [BUILD_INSTALL] * (len(calls) - 1))
        self.assertIn(len(calls) - 1, (2, 3))
        self.assertIn('Row apt failed with exit code 100, at "build-essential', self.err)
        self.assertEqual(self.waits(), [WAITING + ARCHIVES_HELD])
        end = "\n".join((*ARCHIVES_LINES, GAVE_UP))
        self.assertEqual((self.out.count(end), self.out.count("E: "), self.out.count(GAVE_UP)), (1, 2, 1))
        self.assertNotIn(MARKER, self.sudo_calls())

    def test_the_limit_is_for_the_whole_run(self):
        # (plants al03-limit-for-each-call, al15-limit-in-a-variable) The row apt waits 3 seconds or more, and the clean after the rows has
        # what is left. With 6 of its own it would try 7 times.
        self.lock_limit = 6
        self.when("sudo-apt-get", "update", LISTS_LINES, times=3)
        self.when("sudo-apt-get", "clean", ARCHIVES_LINES, times=50)
        rc, calls = self.run_and_read()
        self.assertEqual(calls[:7], [UPDATE] * 3 + APT_ALL[:4])
        cleans = calls[7:]
        self.assertEqual(cleans, [CLEAN] * len(cleans))
        self.assertIn(len(cleans), (1, 2, 3, 4))
        self.assertEqual(rc, 100)
        self.assertEqual(self.err.splitlines(), [*ARCHIVES_LINES, GAVE_UP])
        self.assertNotIn(MARKER, self.sudo_calls())

    def test_the_limit_adds_up_over_three_calls_that_wait(self):
        # (plant al19-only-the-last-wait-counts) The row's first two waits take 4 of the 8 seconds or more, so the
        # clean has 4 or less, and tries 5 times at most. With the first wait forgotten it would try 8 times.
        self.lock_limit = 8
        self.when("sudo-apt-get", "update", LISTS_LINES, times=3)
        self.when("apt-build", "install", ARCHIVES_LINES, times=1)
        self.when("sudo-apt-get", "clean", ARCHIVES_LINES, times=50)
        rc, calls = self.run_and_read()
        self.assertEqual(rc, 100)
        self.assertIn(calls.count(CLEAN), (1, 2, 3, 4, 5))


HOLDER = (
    "import fcntl, sys\n"
    "held = open(sys.argv[1], 'w')\n"
    "fcntl.lockf(held, fcntl.LOCK_EX | fcntl.LOCK_NB)\n"
    "print('held', flush=True)\n"
    "sys.stdin.read()\n"
)


class RealApt(unittest.TestCase):
    """The script's own function around this host's real apt-get, whose folders are all in a scratch folder."""

    def setUp(self):
        real = shutil.which("apt-get", path=SYSTEM_PATH)
        if real is None:
            self.skipTest("There is no apt-get here")
        if os.geteuid() == 0:
            self.skipTest("Runs only as a user other than root")
        self.root = tempfile.mkdtemp(prefix="bootstrap-real-apt-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        for name in ("lists/partial", "archives/partial", "log", "bin", "rows"):
            os.makedirs(os.path.join(self.root, name))
        for name in ("status", "sources.list"):
            with open(os.path.join(self.root, name), "w", encoding="utf-8"):
                pass
        folders = {
            "Dir::State": "",
            "Dir::State::Lists": "lists",
            "Dir::State::status": "status",
            "Dir::Cache": "",
            "Dir::Cache::Archives": "archives",
            "Dir::Log": "log",
            "Dir::Etc::sourcelist": "sources.list",
        }
        self.config = os.path.join(self.root, "apt.conf")
        with open(self.config, "w", encoding="utf-8") as fh:
            for name, path in folders.items():
                fh.write('%s "%s";\n' % (name, os.path.join(self.root, path)))
            # No configuration of the host's, whose hooks would run.
            fh.writelines(
                'Dir::Etc::%s "/dev/null";\n' % name for name in ("sourceparts", "parts", "main", "preferencesparts")
            )
        for name in (*SAFE_TOOLS, "apt-get"):
            tool = shutil.which(name, path=SYSTEM_PATH)
            if tool is not None:
                os.symlink(tool, os.path.join(self.root, "bin", name))
        with open(SCRIPT, encoding="utf-8") as fh:
            found = re.findall(r"^apt_get\(\) \{\n.*?^\}\n", fh.read(), re.M | re.S)
        self.assertEqual(len(found), 1, "Functions apt_get in the script")
        self.program = os.path.join(self.root, "program")
        with open(self.program, "w", encoding="utf-8") as fh:
            fh.write(
                "set -euo pipefail\napt_lock_limit=20\napt_lock_pause=1\nrows=%s\n"
                'sudo() { "$@"; }\n%sapt_get "$@"\necho Went on\n'
                % (sh_quote(os.path.join(self.root, "rows")), found[0])
            )

    def start(self, *argv, **more: Any):
        env = {"PATH": os.path.join(self.root, "bin"), "LC_ALL": "C", "APT_CONFIG": self.config}
        proc = subprocess.Popen(argv, env=env, cwd=self.root, text=True, stdout=subprocess.PIPE, **more)
        self.addCleanup(self.end, proc)
        return proc

    def end(self, proc):
        # By its own handle, and only when it is still there.
        if proc.poll() is None:
            proc.kill()
        proc.wait()
        for pipe in (proc.stdin, proc.stdout, proc.stderr):
            if pipe is not None:
                pipe.close()

    def hold(self, name):
        path = os.path.join(self.root, name)
        holder = self.start(sys.executable, "-I", "-c", HOLDER, path, stdin=subprocess.PIPE)
        self.assertEqual(holder.stdout.readline(), "held\n")  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        return holder, path

    def call(self, *words):
        bash = os.path.join(self.root, "bin", "bash")
        return self.start(bash, self.program, *words, stdin=subprocess.DEVNULL, stderr=subprocess.PIPE)

    def test_apts_real_words_for_a_held_lock_are_waited_for(self):
        # (plants al01-no-retry, al05-archives-not-covered)
        for name, words in (
            ("lists/lock", ["-q", "update"]),
            ("archives/lock", ["clean"]),
            ("archives/lock", ["-y", "-q", "dist-upgrade"]),
            ("archives/lock", ["-y", "-q", "autoremove", "--purge"]),
        ):
            with self.subTest(name=name, words=words):
                holder, path = self.hold(name)
                proc = self.call(*words)
                said = []
                for line in proc.stdout:  # pyright: ignore[reportOptionalIterable]  # It was started with a pipe
                    said.append(line)
                    if line.startswith(WAITING):
                        holder.communicate("")
                # Whatever the call did, so the next case can take the lock.
                self.end(holder)
                self.assertEqual((proc.wait(), said[-1:]), (0, ["Went on\n"]))
                waits = [line for line in said if line.startswith(WAITING)]
                self.assertEqual(len(waits), 1)
                self.assertTrue(waits[0].startswith(WAITING + "Could not get lock %s. It is held by process " % path))
                self.assertNotIn("E: ", proc.stderr.read())  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe

    def check_ends_at_once(self, words, said):
        out, err = self.call(*words).communicate()
        self.assertIn(said, err)
        self.assertNotIn(WAITING, out)
        self.assertNotIn("Went on", out)
        self.assertNotIn(GAVE_UP, err)

    def test_apts_real_words_for_a_lock_file_that_cannot_be_opened_are_not_waited_for(self):
        # (plant al04-open-failures-waited-for)
        path = os.path.join(self.root, "lists", "lock")
        with open(path, "w", encoding="utf-8"):
            pass
        os.chmod(path, 0)
        self.check_ends_at_once(["-q", "update"], "E: Could not open lock file %s - open (13: " % path)

    def test_apts_real_words_for_dpkgs_lock_are_not_waited_for(self):
        _, path = self.hold("lock-frontend")
        self.check_ends_at_once(["-o", "DPkg::Lock::Timeout=1", "-y", "-q", "dist-upgrade"], "(%s)" % path)


if __name__ == "__main__":
    unittest.main()
