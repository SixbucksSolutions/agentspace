"""Tests for a Linux host's set-up, sync and bootstrap over two connections (#0647, #0652, #0744, D244 B3, D245 P2, P3, D265 H24):
box/setup.sh, and the two remote commands that crates/agentspace-platforms gives.

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_setup.py

AGENTSPACE_SETUP_SH names a copy to test in place of ../setup.sh, and AGENTSPACE_SETUP_FIXTURES one in place
of crates/agentspace-platforms/src/fixtures.rs, whose two literals are the remote commands; a Rust test holds
them to what the platform gives. That is how a planted copy is tried.

Nothing here reaches the host. Each case has a throwaway tree: a home, a root that AGENTSPACE_SETUP_ROOT puts
before the script's own paths, and a folder of stand-ins that is first on PATH. The remote commands' /run and
/usr/local/lib paths go under that root too. Stand-ins for systemctl, systemd-run, runuser, getent, sudo and
sleep MUST NOT start the program they stand for. The tests simulate a login and root under one uid. They check
the owner requested, the actual modes and the commands that run on each side of sudo. The archive's
install.sh and bootstrap.sh, and the root's agentspace-codex-rules, are the case's own and only note their
calls. No unit is made: the systemd-run stand-in asks the case, which starts the unit's command as a child of
its own and holds its handle. A case ends a process by such a handle and in no other way; the programs under
it end by themselves once the case takes its `hold` files away.

The classes skip as root, for whom no file is unreadable and nothing of the host is out of reach.
"""

import gzip
import hashlib
import io
import os
import re
import shutil
import signal
import stat
import subprocess
import tarfile
import tempfile
import threading
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, os.pardir, os.pardir))
# How often the test of commands at the same moment is done over. A loaded run asks for more.
ROUNDS = int(os.environ.get("AGENTSPACE_SETUP_ROUNDS", "4"))
SETUP = os.path.abspath(os.environ.get("AGENTSPACE_SETUP_SH", os.path.join(REPO, "box", "setup.sh")))
FIXTURES = os.path.abspath(
    os.environ.get(
        "AGENTSPACE_SETUP_FIXTURES", os.path.join(REPO, "crates", "agentspace-platforms", "src", "fixtures.rs")
    )
)
AS_ROOT = os.geteuid() == 0
LOGIN = "case-login"
PREFIX = "agentspace-setup: "
SECONDS = 40
STEPS = ["install", "patch", "bootstrap", "swap", "rules"]
SYNC_STEPS = ["install", "patch", "swap", "rules"]
FIRST_PATH = "/usr/bin:/bin:/first"
UNREAD = "warning The install's warnings could not be read back from the host."
SAID_UNREAD = "setup.sh: warning: " + UNREAD[len("warning ") :] + "\n"
NOT_OURS = (
    "warning ~/.codex/AGENTS.md on the instance is not agentspace's, so it was left alone and Codex "
    "does not get the global rules there."
)
NO_RULES = "warning Codex's rules on the instance could not be brought up to date; the set-up goes on without them."

# Waits while a `hold` file is there, 60 seconds at most, so that nothing outlives the case for long.
HOLD = """
hold() { local n=0; while [ -e "$ctl/hold-$1" ] && [ $n -lt 3000 ]; do /usr/bin/sleep 0.02; n=$((n + 1)); done; }
"""

STAND_INS = {
    "systemctl": """
printf 'systemctl %s\\n' "$*" >>"$ctl/calls-systemctl"
case $1 in
  show) if [ -e "$ctl/silent" ]; then exit 1; fi; cat "$ctl/unit-state" ;;
  is-failed) [ -e "$ctl/patch-failed" ] ;;
  list-jobs) cat "$ctl/jobs" 2>/dev/null ;;
  start)
    if [ ! -e "$ctl/patch-starts" ]; then exit 1; fi
    if [ -e "$ctl/patch-mends" ]; then rm -f "$ctl/patch-failed"; : >"$root/run/agentspace/patched"; fi
    ;;
  is-system-running) if [ -e "$ctl/system-state" ]; then cat "$ctl/system-state"; exit 1; fi; echo running ;;
  *) exit 1 ;;
esac
""",
    # Asks the case to start the unit, and answers as it says.
    "systemd-run": """
printf 'systemd-run\\n' >>"$ctl/calls"
if [ -s "$ctl/systemd-run-fails" ]; then
  head -n 1 "$ctl/systemd-run-fails" >&2
  sed -i 1d "$ctl/systemd-run-fails"
  if [ ! -e "$ctl/starts-all-the-same" ]; then exit 1; fi
fi
printf '%s\\0' "$@" >"$ctl/request.new" && mv "$ctl/request.new" "$ctl/request"
n=0
while [ -e "$ctl/request" ] && [ $n -lt 1000 ]; do /usr/bin/sleep 0.01; n=$((n + 1)); done
if [ -e "$ctl/starts-all-the-same" ]; then exit 1; fi
""",
    "runuser": """
if [ "$1 $2 $3" != "-u case-login --" ]; then exit 99; fi
printf 'login\\n' >>"$ctl/calls-runuser"
shift 3
exec "$@"
""",
    "getent": """
if [ "$*" != "passwd case-login" ]; then exit 2; fi
printf '%s:x:1000:1000::%s:/bin/a-shell\\n' "$2" "$home"
""",
    "sleep": """
case $1 in
  0.5) hold sleep ;;
  1)
    if [ -s "$ctl/uptime-step" ]; then
      read -r up _ <"$root/proc/uptime"
      printf '%s.25 1.0\\n' $((${up%%.*} + $(<"$ctl/uptime-step"))) >"$root/proc/uptime"
    fi
    ;;
esac
exec /usr/bin/sleep 0.02
""",
    # The login differs from the owner of every file in the test. Inferring it from the archive cannot pass.
    "sudo": """
if [ "$1" != -n ]; then exit 98; fi
shift
if [ -e "$ctl/sudo-fails" ]; then echo 'sudo: interactive authentication is required' >&2; exit 1; fi
case "$1" in
  true) exit 0 ;;
  bash) [ "$2" = -c ] || exit 97 ;;
  *) exit 96 ;;
esac
login=case-login
if [ -e "$ctl/login" ]; then login=$(cat "$ctl/login"); fi
exec /usr/bin/env -i PATH="$PATH" HOME="$root" AGENTSPACE_SETUP_ROOT="$root" SUDO_USER="$login" "$@"
""",
    # Only the boot disk, in blocks available to a plain user. Never ask the host for its free space.
    "stat": """
if [ "$1" = -f ]; then
  [ "$*" = "-f -c %a %S $root" ] || exit 96
  cat "$ctl/blocks"
else
  exec /usr/bin/stat "$@"
fi
""",
    "fallocate": """
[ "$1" = --keep-size ] && [ "$4" = /proc/self/fd/3 ] || exit 95
if [ -e "$ctl/refuse-reservation" ]; then
  echo "0 4096" >"$ctl/blocks"
  exit 1
fi
exec /usr/bin/fallocate "$@"
""",
    # Root would otherwise honour the archive's uid and gid. A caller outside sudo has no SUDO_USER here.
    "tar": """
[ "$AGENTSPACE_SETUP_ROOT" = "$root" ] && [ "${PWD%/*}" = "$root/run" ] || exit 95
for flag in --no-same-owner --no-same-permissions --no-overwrite-dir; do
  case " $* " in *" $flag "*) ;; *) exit 94 ;; esac
done
/usr/bin/tar "$@" || exit 1
find . -printf '%P:%m\\n' >"$ctl/listing"
""",
    # The new owner is checked here. Our single uid creates the folder or copies the tool.
    "install": """
if [ -e "$ctl/refuse-install" ]; then exit 1; fi
case "${!#}" in
  "$root"/run/.agentspace-setup.*/runtime)
    [ "$*" = "-d -m 0700 -o case-login -- ${!#}" ] || exit 93
    : >"$ctl/runtime-owner"
    exec mkdir -m 0700 -- "${!#}" ;;
  "$root"/usr/local/lib/localswim*)
    [ "$SUDO_USER" = case-login ] || exit 92
    : >"$ctl/install-tool"
    if [ "$1" = -d ]; then
      [ "$*" = "-d -o root -g root -m 0755 ${!#}" ] || exit 91
      exec mkdir -p -m 0755 -- "${!#}"
    fi
    [ "$*" = "-o root -g root -m 0755 $7 $8" ] && [ "$PWD" = "$root/run" ] || exit 91
    cp -- "$7" "$8" && chmod 0755 -- "$8" || exit 91 ;;
  *) exit 90 ;;
esac
""",
    "sync": """
[ ! -e "$ctl/refuse-sync" ] && [ "$SUDO_USER" = case-login ]
""",
    "mv": """
[ ! -e "$ctl/refuse-mv" ] || exit 1
exec /usr/bin/mv "$@"
""",
}

INSTALL = """
printf 'install.sh%s\\n' "${*:+ $*}" >>"$ctl/calls"
echo "The install's stdout"
echo "The install's stderr" >&2
w=$root/var/lib/agentspace/install-warnings
if [ "$*" = --no-swap ]; then
  name=install
  if [ -e "$ctl/bootstrapped" ]; then name=again; fi
  cat "$ctl/environment" >"$root/etc/environment"
  if [ -e "$ctl/warnings-install" ]; then cat "$ctl/warnings-install" >"$w"; else : >"$w"; fi
  if [ -e "$ctl/warnings-once" ]; then rm -f "$ctl/warnings-install"; fi
elif [ "$*" = --swap-only ]; then
  name=swap
  rm -f "$ctl/bootstrapped"
  if [ -e "$ctl/warnings-swap" ]; then cat "$ctl/warnings-swap" >>"$w"; fi
else
  name=codex
  if [ -e "$ctl/warnings-codex" ]; then cat "$ctl/warnings-codex" >>"$w"; fi
fi
if [ -e "$ctl/no-warnings-file" ]; then rm -f "$w"; fi
if [ -e "$ctl/events-read-only" ]; then chmod 0400 "$root/run/agentspace-setup/events"; fi
hold $name
echo "The last words of $name"
exit "$(cat "$ctl/exit-$name" 2>/dev/null || echo 0)"
"""

BOOTSTRAP = """
printf 'bootstrap.sh%s\\n' "${*:+ $*}" >>"$ctl/calls"
: >"$ctl/bootstrapped"
/usr/bin/env -0 >"$ctl/bootstrap-env"
umask >"$ctl/bootstrap-umask"
pwd >"$ctl/bootstrap-pwd"
cat >"$ctl/bootstrap-stdin"
stat -c '%a' "$XDG_RUNTIME_DIR" ~/.config >"$ctl/bootstrap-folders"
stat -c '%a' "${XDG_RUNTIME_DIR%/*}" "$0" >"$ctl/archive-modes"
hold bootstrap
exit "$(cat "$ctl/exit-bootstrap" 2>/dev/null || echo 0)"
"""

RULES = """
printf 'agentspace-codex-rules\\n' >>"$ctl/calls"
/usr/bin/env -0 >"$ctl/rules-env"
echo "A line of its own that is dropped" >&2
exit "$(cat "$ctl/exit-rules" 2>/dev/null || echo 0)"
"""


def read(path):
    with open(path, encoding="utf-8") as fh:
        return fh.read()


def write(path, text, mode=None):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as fh:
        fh.write(text if isinstance(text, bytes) else text.encode())
    if mode is not None:
        os.chmod(path, mode)


def remote_command(name):
    """A remote command as fixtures.rs has it: one raw literal on one line."""
    found = re.findall(r'^pub\(crate\) const %s: &str = r"([^"\n]*)";$' % name, read(FIXTURES), re.M)
    assert len(found) == 1, "%s is not one literal in fixtures.rs" % name
    return found[0]


def manifest(files, format_line='{"format":1,"entries":['):
    entries = ['{"path":"%s","sha256":"%s"}' % (name, hashlib.sha256(data).hexdigest()) for name, data in files]
    return (format_line + "\n" + ",\n".join(entries) + "\n]}\n").encode()


def archive(files, first=None, extra=()):
    """The gzip'd tar of the files, `manifest.json` first. `extra` holds entries it does not name."""
    out = io.BytesIO()
    with gzip.GzipFile(fileobj=out, mode="wb", mtime=0) as zipped:
        with tarfile.open(fileobj=zipped, mode="w", format=tarfile.USTAR_FORMAT) as tar:
            listed = [] if first is False else [("manifest.json", manifest(files) if first is None else first)]
            for name, data in listed + list(files) + list(extra):
                entry = data if isinstance(data, tarfile.TarInfo) else tarfile.TarInfo(name)
                entry.mode = 0o600
                if isinstance(data, tarfile.TarInfo):
                    tar.addfile(entry)
                else:
                    entry.size = len(data)
                    tar.addfile(entry, io.BytesIO(data))
    return out.getvalue()


def fresh_signals():
    for number in (signal.SIGHUP, signal.SIGINT, signal.SIGTERM, signal.SIGPIPE):
        signal.signal(number, signal.SIG_DFL)


@unittest.skipIf(AS_ROOT, "Root reads every file, and could reach the host")
class Case(unittest.TestCase):
    """A throwaway host, and the case as its systemd."""

    def setUp(self):
        self.top = tempfile.mkdtemp(prefix="setup-test-")
        self.addCleanup(shutil.rmtree, self.top, ignore_errors=True)
        # A name that would split or expand if it were ever left unquoted.
        self.home = os.path.join(self.top, "a home *")
        self.root = os.path.join(self.top, "root")
        self.ctl = os.path.join(self.top, "ctl")
        self.bin = os.path.join(self.top, "bin")
        self.run_dir = os.path.join(self.root, "run")
        self.state = os.path.join(self.run_dir, "agentspace-setup")
        self.marker = os.path.join(self.root, "run", "agentspace", "patched")
        for folder in (
            self.home,
            self.ctl,
            self.bin,
            self.run_dir,
            os.path.join(self.root, "var/lib/agentspace"),
        ):
            os.makedirs(folder)
        for name, body in STAND_INS.items():
            write(os.path.join(self.bin, name), self.script(body), 0o755)
        write(os.path.join(self.root, "usr/local/bin/agentspace-codex-rules"), self.script(RULES), 0o755)
        write(os.path.join(self.root, "proc/uptime"), "100.25 1.0\n")
        write(os.path.join(self.root, "etc/default/locale"), 'LANG="C.UTF-8"\n')
        write(self.marker, "")
        self.set("environment", 'PATH="%s"\n' % FIRST_PATH)
        self.set("unit-state", "inactive\n")
        self.set("blocks", "1048576 4096\n")
        self.path = self.bin + ":/usr/bin:/bin"
        for name in STAND_INS:
            self.assertEqual(shutil.which(name, path=self.path), os.path.join(self.bin, name))
        self.units = []
        self.requests = []
        self.children = []
        self.made = 0
        self.stopping = threading.Event()
        self.systemd = threading.Thread(target=self.be_systemd, daemon=True)
        self.systemd.start()
        self.addCleanup(self.end_all)

    def script(self, body):
        return "#!/bin/bash\nctl='%s'\nroot='%s'\nhome='%s'\n%s%s" % (self.ctl, self.root, self.home, HOLD, body)

    # The case as systemd.

    def be_systemd(self):
        request = os.path.join(self.ctl, "request")
        running = None
        while not self.stopping.is_set() or running is not None:
            if running is not None and running.poll() is not None:
                running = None
                self.set("unit-state", "inactive\n")
            if running is None and os.path.exists(request):
                with open(request, "rb") as fh:
                    argv = fh.read().decode().split("\0")[:-1]
                self.requests.append(argv)
                env = {"AGENTSPACE_SETUP_ROOT": self.root, "ONLY_THE_UNIT": "1"}
                command = list(argv)
                while command and command[0].startswith("--"):
                    option = command.pop(0)
                    if option.startswith("--setenv="):
                        name, _, value = option[len("--setenv=") :].partition("=")
                        env[name] = value
                with open(os.path.join(self.top, "journal"), "ab") as journal:
                    running = subprocess.Popen(
                        command,
                        env=env,
                        cwd="/",
                        stdin=subprocess.DEVNULL,
                        stdout=journal,
                        stderr=journal,
                        umask=0o022,
                        preexec_fn=fresh_signals,
                    )
                self.units.append(running)
                self.set("unit-state", "active\n")
                os.remove(request)
            time.sleep(0.005)

    def end_all(self):
        """Lets every program go on, and ends by its handle each one that this case started."""
        for name in os.listdir(self.ctl):
            if name.startswith("hold-"):
                os.remove(os.path.join(self.ctl, name))
        for child in self.children + self.units:
            if child.poll() is None:
                child.kill()
            child.wait()
        self.stopping.set()
        self.systemd.join(SECONDS)
        for child in self.children:
            for pipe in (child.stdin, child.stdout, child.stderr):
                if pipe is not None:
                    pipe.close()

    # What the case sets and reads.

    def set(self, name, text=""):
        # Renamed into place, since the stand-ins read while the case writes.
        write(os.path.join(self.ctl, name + ".new"), text)
        os.replace(os.path.join(self.ctl, name + ".new"), os.path.join(self.ctl, name))

    def unset(self, name):
        os.remove(os.path.join(self.ctl, name))

    def got(self, name):
        path = os.path.join(self.ctl, name)
        return read(path) if os.path.exists(path) else ""

    def calls(self):
        return self.got("calls").splitlines()

    def until(self, what, why):
        end = time.monotonic() + SECONDS
        while not what():
            if time.monotonic() > end:
                self.fail("Not seen in time: " + why)
            time.sleep(0.01)

    def setup_script(self):
        return read(SETUP).encode()

    def files(self, claude: bytes | None = b"# Made-up rules\n", steps: str | None = " ".join(STEPS) + "\n"):
        files = [
            ("setup.sh", self.setup_script()),
            ("bootstrap.sh", self.script(BOOTSTRAP).encode()),
            ("system/install.sh", self.script(INSTALL).encode()),
        ]
        if steps is not None:
            files.append(("steps", steps.encode()))
        return files + ([("CLAUDE.md", claude)] if claude is not None else [])

    def folder(self, setup=None, **options):
        """An unpacked archive, as the remote command leaves it."""
        self.made += 1
        folder = os.path.join(self.run_dir, ".agentspace-setup.%010d" % self.made)
        files = self.files(**options)
        if setup is not None:
            files[0] = ("setup.sh", self.script(setup).encode())
        os.mkdir(folder, 0o700)
        for name, data in [("manifest.json", manifest(files))] + files:
            write(os.path.join(folder, name), data, 0o600)
        return folder

    def folders(self):
        return sorted(n for n in os.listdir(self.run_dir) if n.startswith(".agentspace-setup"))

    def remote(self, name):
        # Neither shipped command depends on a test-only variable supplied by its caller.
        self.assertRegex(self.root, r"^/[a-zA-Z0-9_./-]+$")
        command = remote_command(name)
        self.assertIn("/run", command)
        return command.replace("/run", self.run_dir).replace("/usr/local/lib", self.root + "/usr/local/lib")

    # The first connection.

    def connect(self, folder):
        child = subprocess.Popen(
            ["/bin/bash", SETUP, "start", folder, LOGIN],
            cwd=self.home,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            umask=0o002,
            preexec_fn=fresh_signals,
            env={"PATH": self.path, "HOME": self.home, "AGENTSPACE_SETUP_ROOT": self.root},
        )
        self.children.append(child)
        return child

    def finish(self, child):
        """The connection's exit code, its lines without their prefix, and its stderr."""
        try:
            out, err = child.communicate(timeout=SECONDS)
        except subprocess.TimeoutExpired:
            child.kill()
            child.communicate()
            self.fail("The connection did not end")
        lines = out.decode().splitlines(keepends=True)
        for line in lines:
            self.assertTrue(line.startswith(PREFIX) and line.endswith("\n"), "stdout holds %r" % line)
        return child.returncode, [line[len(PREFIX) : -1] for line in lines], err.decode()

    def start(self, folder=None, **options):
        return self.finish(self.connect(folder or self.folder(**options)))

    def events(self):
        path = os.path.join(self.state, "events")
        return read(path).splitlines() if os.path.exists(path) else []

    def plain(self, lines):
        """The lines with the run's number and each count of seconds as a letter."""
        lines = [re.sub(r"^begun [0-9]{1,20}$", "begun N", line) for line in lines]
        lines = [re.sub(r"^(done [a-z]+|finished) [0-9]+$", r"\1 S", line) for line in lines]
        return [re.sub(r"^(failed [a-z]+) [0-9]+ ", r"\1 S ", line) for line in lines]

    @staticmethod
    def whole(steps):
        """The lines of a good run of those steps."""
        return ["begun N"] + [line for step in steps for line in ("step " + step, "done %s S" % step)] + ["finished S"]

    WHOLE = whole(STEPS)

    def upto(self, step):
        """The lines of a run up to the one that says a step starts."""
        return self.WHOLE[: self.WHOLE.index("step " + step) + 1]


class WholeRun(Case):
    def test_every_step_in_order_with_its_two_lines_and_exit_0(self):
        # (plant su01-swap-before-bootstrap)
        code, lines, err = self.start()
        self.assertEqual((code, self.plain(lines)), (0, self.WHOLE), err)
        self.assertEqual(
            self.calls(),
            [
                "systemd-run",
                "install.sh --no-swap",
                "bootstrap.sh",
                "install.sh --swap-only",
                "agentspace-codex-rules",
                "install.sh --codex-only",
            ],
        )
        self.assertEqual(self.folders(), [], "The unit removes its folder")

    def test_what_the_steps_print_goes_to_stderr_alone(self):
        _, _, err = self.start()
        for text in ("The install's stdout\n", "The install's stderr\n", "The last words of swap\n"):
            self.assertIn(text, err)

    def test_the_unit_is_asked_for_exactly(self):
        # (plant su02-sigpipe-ignored)
        folder = self.folder()
        _, lines, _ = self.start(folder)
        number = lines[0].split()[1]
        self.assertEqual(
            self.requests,
            [
                [
                    "--quiet",
                    "--collect",
                    "--unit=agentspace-setup.service",
                    "--property=Type=exec",
                    "--property=IgnoreSIGPIPE=no",
                    "--property=OOMPolicy=continue",
                    "--property=RuntimeMaxSec=5400",
                    "--setenv=HOME=" + self.home,
                    "--setenv=PATH=" + self.path,
                    "/bin/bash",
                    folder + "/setup.sh",
                    "run",
                    folder,
                    number,
                    LOGIN,
                ]
            ],
        )

    def test_the_state_is_the_owners_alone_and_names_the_archive(self):
        folder = self.folder()
        with open(os.path.join(folder, "manifest.json"), "rb") as fh:
            want = hashlib.sha256(fh.read()).hexdigest()
        self.start(folder)
        self.assertEqual(stat.S_IMODE(os.stat(self.state).st_mode), 0o700)
        for name in ("archive", "events", "output"):
            self.assertEqual(stat.S_IMODE(os.stat(os.path.join(self.state, name)).st_mode), 0o600, name)
        self.assertEqual(read(os.path.join(self.state, "archive")), want + "\n")

    def test_the_seconds_are_the_hosts_uptime(self):
        self.set("uptime-step", "7")
        os.remove(self.marker)
        child = self.connect(self.folder())
        self.until(lambda: "step patch" in self.events(), "the patch step")
        self.until(lambda: read(os.path.join(self.root, "proc/uptime")).startswith("1"), "an uptime")
        self.until(lambda: self.uptime() >= 121, "three waits")
        self.unset("uptime-step")
        time.sleep(0.2)
        waited = self.uptime() - 100
        write(self.marker, "")
        _, lines, _ = self.finish(child)
        self.assertIn("done patch %d" % waited, lines)
        self.assertEqual(lines[-1], "finished %d" % waited)

    def uptime(self):
        text = read(os.path.join(self.root, "proc/uptime"))
        return int(text.split(".")[0]) if text else 0


class Steps(Case):
    """The archive's file `steps`, which names what a run does."""

    def test_only_the_named_steps_are_run_in_the_scripts_own_order(self):
        # (plants su35-every-step, su36-order-as-asked)
        kinds = [
            (SYNC_STEPS, ["install.sh --no-swap", "install.sh --swap-only", "agentspace-codex-rules"]),
            (["bootstrap"], ["bootstrap.sh"]),
            (["patch"], []),
        ]
        for steps, calls in kinds:
            for asked in (steps, steps[::-1]):
                with self.subTest(asked):
                    self.set("calls")
                    code, lines, err = self.start(steps=" ".join(asked) + "\n")
                    self.assertEqual((code, self.plain(lines)), (0, self.whole(steps)), err)
                    self.assertEqual(self.calls(), ["systemd-run"] + calls)
                    self.assertEqual(self.folders(), [])

    def test_a_bootstrap_alone_needs_no_warnings_file_and_writes_no_rules(self):
        write(os.path.join(self.root, "etc/environment"), "PATH=%s\n" % FIRST_PATH)
        code, lines, _ = self.start(steps="bootstrap\n")
        self.assertEqual((code, self.plain(lines)), (0, self.whole(["bootstrap"])))
        self.assertFalse(os.path.exists(os.path.join(self.home, ".claude")))

    def test_steps_that_are_not_in_their_form_are_refused_before_any_step(self):
        # (plants su37-no-steps-is-all, su38-unknown-is-dropped, su39-twice-is-once)
        form = "the archive's steps are not one line of names"
        for steps, why in (
            (None, "the archive has no steps"),
            ("", form),
            ("\n", form),
            ("install", form),
            ("install\npatch\n", form),
            ("install\n\n", form),
            ("install  patch\n", form),
            (" install\n", form),
            ("install \n", form),
            ("install\r\n", form),
            ("install\tpatch\n", form),
            ("*\n", form),
            ("install node\n", "the step 'node' is not one this host knows"),
            ("install install patch\n", "the step 'install' is named twice"),
            ("patch install patch\n", "the step 'patch' is named twice"),
        ):
            with self.subTest(steps):
                code, lines, err = self.start(steps=steps)
                self.assertEqual((code, lines), (1, ["failed unpack 0 " + why]), err)
                self.assertEqual((self.folders(), self.calls()), ([], []))

    def test_other_steps_are_another_run_which_waits(self):
        # (plant su18-joins-any-archive)
        self.set("hold-bootstrap")
        first = self.connect(self.folder())
        self.until(lambda: self.events()[-1:] == ["step bootstrap"], "the first run")
        second = self.connect(self.folder(steps=" ".join(SYNC_STEPS) + "\n"))
        time.sleep(0.5)
        self.assertEqual(self.calls().count("systemd-run"), 1, "It waits")
        self.unset("hold-bootstrap")
        self.assertEqual(self.plain(self.finish(first)[1]), self.WHOLE)
        self.assertEqual(self.plain(self.finish(second)[1]), ["waiting"] + self.whole(SYNC_STEPS))

    def test_a_syncs_warnings_are_sent_and_its_install_is_run_once(self):
        # (plant su43-sync-installs-twice)
        self.set("warnings-install", "install.sh: warning: a download failed\n")
        self.set("warnings-swap", "install.sh: warning: the swap\n")
        lines = self.start(steps=" ".join(SYNC_STEPS) + "\n")[1]
        self.assertEqual(
            [line for line in lines if line.startswith("warning ")], ["warning a download failed", "warning the swap"]
        )
        self.assertEqual(self.calls()[1:], ["install.sh --no-swap", "install.sh --swap-only", "agentspace-codex-rules"])


class FailedStep(Case):
    def fails(self, step, why, calls):
        code, lines, err = self.start()
        self.assertEqual((code, self.plain(lines)), (1, self.upto(step) + ["failed %s S %s" % (step, why)]), err)
        self.assertEqual(self.calls()[1:], calls)
        self.assertEqual(self.folders(), [], "The unit removes its folder")
        return err

    def test_a_failed_install(self):
        # (plant su03-step-status-lost)
        self.set("exit-install", "3")
        err = self.fails("install", "it ended with exit code 3", ["install.sh --no-swap"])
        self.assertIn("The last words of install\n", err, "The failed step's output is all there")

    def test_one_block_or_an_unreadable_count_does_not_change_an_unrelated_error(self):
        self.set("exit-install", "3")
        for reading in ("1 4096", "0 0", "? 4096", "0 ?", "0 4096 extra", "", None):
            with self.subTest(reading):
                if reading is None:
                    self.unset("blocks")
                else:
                    self.set("blocks", reading)
                self.set("calls")
                self.fails("install", "it ended with exit code 3", ["install.sh --no-swap"])

    def test_the_disk_fills_after_a_successful_step(self):
        self.set("hold-install")
        child = self.connect(self.folder())
        self.until(lambda: "install.sh --no-swap" in self.calls(), "the install in progress")
        self.set("blocks", "0 1024\n")
        self.unset("hold-install")
        code, lines, err = self.finish(child)
        self.assertEqual((code, self.plain(lines)), (1, self.upto("patch") + ["failed patch S disk-full 0"]), err)
        self.assertEqual(self.calls()[1:], ["install.sh --no-swap"])
        self.assertEqual(self.folders(), [])

    def test_the_disk_fills_during_a_failing_step(self):
        self.set("hold-bootstrap")
        self.set("exit-bootstrap", "1")
        child = self.connect(self.folder())
        self.until(lambda: "bootstrap.sh" in self.calls(), "the bootstrap in progress")
        write(os.path.join(self.root, "proc/uptime"), "117.0 1.0\n")
        self.set("blocks", "0 4096\n")
        self.unset("hold-bootstrap")
        code, lines, err = self.finish(child)
        self.assertEqual((code, lines[-1]), (1, "failed bootstrap 17 disk-full 0"), err)
        self.assertEqual(self.calls()[1:], ["install.sh --no-swap", "bootstrap.sh"])
        self.assertEqual(self.folders(), [])

    def test_a_failed_bootstrap(self):
        self.set("exit-bootstrap", "1")
        self.fails("bootstrap", "it ended with exit code 1", ["install.sh --no-swap", "bootstrap.sh"])

    def test_a_failed_swap_step(self):
        self.set("exit-swap", "2")
        self.fails(
            "swap", "it ended with exit code 2", ["install.sh --no-swap", "bootstrap.sh", "install.sh --swap-only"]
        )

    def test_a_claude_md_that_cannot_be_written_fails_the_rules(self):
        # (plant su04-claude-md-ignored)
        write(os.path.join(self.home, ".claude"), "A file where the folder goes\n")
        self.fails(
            "rules",
            "CLAUDE.md could not be copied to ~/.claude/CLAUDE.md (exit code 1)",
            ["install.sh --no-swap", "bootstrap.sh", "install.sh --swap-only"],
        )

    def test_no_path_in_etc_environment_fails_the_bootstrap_before_it_starts(self):
        self.set("environment", "LANG=C\n")
        self.fails("bootstrap", "/etc/environment gives no PATH", ["install.sh --no-swap"])

    def test_a_run_that_cannot_write_its_lines_ends_and_is_lost(self):
        # (plant su05-event-unwritten) As with a full disk.
        self.set("events-read-only")
        code, lines, _ = self.start()
        self.assertEqual((code, self.plain(lines)), (4, ["begun N", "step install", "lost"]))
        self.assertEqual(self.calls()[1:], ["install.sh --no-swap"])


class PatchRun(Case):
    def test_a_failed_patch_run_is_said_and_the_set_up_goes_on(self):
        os.remove(self.marker)
        self.set("patch-failed")
        code, lines, _ = self.start()
        want = list(self.WHOLE)
        want.insert(want.index("done patch S"), "patch-failed")
        self.assertEqual((code, self.plain(lines)), (0, want))

    def test_a_failed_patch_run_that_left_its_reason_has_it_passed_on_once(self):
        os.remove(self.marker)
        self.set("patch-failed")
        self.set("patch-starts")
        why = os.path.join(self.root, "run", "agentspace", "patch-why")
        write(why, "The disk is \\ full,\tand %s is why.\nA second line\n")
        code, lines, err = self.start()
        want = list(self.WHOLE)
        at = want.index("done patch S")
        want[at:at] = ["warning The disk is \\ full, and %s is why.", "patch-failed"]
        self.assertEqual((code, self.plain(lines)), (0, want))
        # A person who watches sees the output alone, never the lines.
        self.assertEqual(err.count("setup.sh: warning: The disk is \\ full, and %s is why.\n"), 1)

    def test_a_reason_that_is_empty_or_of_a_run_that_ended_well_is_not_told(self):
        why = os.path.join(self.root, "run", "agentspace", "patch-why")
        write(why, "Left by nobody\n")
        self.assertEqual(self.plain(self.start()[1]), self.WHOLE)
        os.remove(self.marker)
        self.set("patch-failed")
        write(why, "\n")
        lines = self.start()[1]
        self.assertEqual([line for line in lines if line.startswith("warning ")], [])
        self.assertIn("patch-failed", lines)

    def test_a_failed_patch_run_is_started_once_more(self):
        # (plant su31-patch-tried-once)
        os.remove(self.marker)
        self.set("patch-failed")
        self.set("patch-starts")
        lines = self.plain(self.start()[1])
        self.assertEqual(lines.count("patch-failed"), 1)
        self.assertEqual(self.got("calls-systemctl").count("systemctl start --no-block agentspace-patch.service\n"), 1)
        self.set("patch-mends")
        self.assertEqual(self.plain(self.start()[1]), self.WHOLE, "The second one ended well")

    def test_a_failed_run_with_its_start_waiting_is_still_to_come(self):
        # (plant su06-queued-start-is-failed)
        for job in ("start", "restart"):
            with self.subTest(job):
                write(os.path.join(self.top, "journal"), "")
                if os.path.exists(self.marker):
                    os.remove(self.marker)
                self.set("patch-failed")
                self.set("jobs", "12 agentspace-patch.service %s waiting\n" % job)
                self.set("calls-systemctl")
                child = self.connect(self.folder())
                self.until(lambda: self.got("calls-systemctl").count("list-jobs") >= 3, "three looks")
                write(self.marker, "")
                code, lines, _ = self.finish(child)
                self.assertEqual((code, self.plain(lines)), (0, self.WHOLE))

    def test_the_marker_ends_the_wait_even_when_the_unit_has_failed(self):
        self.set("patch-failed")
        self.assertEqual(self.plain(self.start()[1]), self.WHOLE)

    def test_30_minutes_without_an_end_fail_the_step_and_say_so(self):
        # (plant su07-no-patch-limit)
        os.remove(self.marker)
        self.set("uptime-step", "600")
        code, lines, _ = self.start()
        self.assertEqual(
            (code, lines[-1]),
            (
                1,
                (
                    "failed patch 1800 this boot's patch run did not finish "
                    "within 30 minutes; see journalctl -u agentspace-patch"
                ),
            ),
        )
        self.assertEqual(self.calls()[1:], ["install.sh --no-swap"])

    def test_a_second_less_than_30_minutes_is_not_the_limit(self):
        os.remove(self.marker)
        self.set("uptime-step", "1799")
        child = self.connect(self.folder())
        self.until(lambda: read(os.path.join(self.root, "proc/uptime")).startswith("1899"), "1,799 seconds")
        self.set("uptime-step", "0")
        time.sleep(0.2)
        write(self.marker, "")
        code, lines, _ = self.finish(child)
        self.assertEqual((code, lines[4]), (0, "done patch 1799"))


class Warnings(Case):
    def warned(self):
        _, lines, _ = self.start()
        return [line for line in lines if line.startswith(("warning ", "done install", "done swap"))]

    def test_the_installs_go_first_and_after_the_swap_step_the_new_ones_alone(self):
        # (plant su08-warnings-twice)
        self.set(
            "warnings-install", "install.sh: warning: one  thing\nAnother line\ninstall.sh: warning: a \\ and a %s\n"
        )
        self.set("warnings-swap", "install.sh: warning: the swap\n")
        first = ["warning one  thing", "warning a \\ and a %s"]
        self.assertEqual(self.warned(), first + ["done install 0"] + first + ["warning the swap", "done swap 0"])

    def test_an_install_that_warned_is_tried_once_more_after_the_bootstrap(self):
        # (plant su30-warned-once-for-all)
        self.set("warnings-install", "install.sh: warning: a download failed\n")
        self.set("warnings-once")
        self.assertEqual(self.warned(), ["warning a download failed", "done install 0", "done swap 0"])
        self.assertEqual(
            self.calls()[1:5],
            ["install.sh --no-swap", "bootstrap.sh", "install.sh --no-swap", "install.sh --swap-only"],
        )

    def test_a_second_try_that_fails_is_a_warning_and_the_set_up_goes_on(self):
        # (plant su33-second-try-fails-the-step)
        self.set("warnings-install", "install.sh: warning: a download failed\n")
        self.set("warnings-once")
        self.set("exit-again", "7")
        code, lines, _ = self.start()
        self.assertEqual(code, 0)
        self.assertEqual(
            [line for line in lines if line.startswith("warning ")],
            ["warning a download failed", "warning The install's second try ended with exit code 7."],
        )

    def test_it_is_not_where_the_patch_run_failed_since_an_install_starts_that(self):
        os.remove(self.marker)
        self.set("patch-failed")
        self.set("warnings-install", "install.sh: warning: a download failed\n")
        self.assertEqual(self.warned(), ["warning a download failed", "done install 0", "done swap 0"])
        self.assertEqual(self.calls().count("install.sh --no-swap"), 1)

    def test_codexs_settings_are_judged_once_it_is_there_and_their_warning_is_sent(self):
        # (plant su29-settings-never-judged)
        self.set("warnings-codex", "install.sh: warning: Codex's settings are not as pinned: refused\n")
        self.assertEqual(
            self.warned(), ["done install 0", "done swap 0", "warning Codex's settings are not as pinned: refused"]
        )
        self.set("exit-codex", "1")
        self.assertEqual(
            self.warned()[-2:],
            ["warning Codex's settings could not be checked.", "warning Codex's settings are not as pinned: refused"],
        )

    def test_a_control_character_never_reaches_a_line(self):
        self.set("warnings-install", "install.sh: warning: a\x1b[31mb\tc\r\n")
        self.assertEqual(self.warned()[0], "warning a [31mb c ")

    def test_a_file_that_is_not_there_is_one_warning_for_the_whole_run(self):
        self.set("no-warnings-file")
        self.assertEqual(self.warned(), [UNREAD, "done install 0", "done swap 0"])

    def test_each_warning_of_the_run_is_in_what_a_person_sees(self):
        # (plant su44-warning-unseen) The laptop prints the output, and no `warning` line.
        self.set("warnings-install", "install.sh: warning: a download failed\n")
        self.set("warnings-once")
        self.set("exit-again", "7")
        self.set("exit-rules", "1")
        self.set("exit-codex", "1")
        _, lines, err = self.start()
        own = [line[len("warning ") :] for line in lines if line.startswith("warning ")]
        self.assertEqual(own.pop(0), "a download failed", "The install prints this one itself")
        self.assertEqual(len(own), 3)
        for text in own:
            self.assertEqual(err.count("setup.sh: warning: %s\n" % text), 1, text)
        self.set("no-warnings-file")
        self.assertEqual(self.start()[2].count(SAID_UNREAD), 1)

    def test_a_file_that_cannot_be_read_is_one_warning(self):
        path = os.path.join(self.root, "var/lib/agentspace/install-warnings")
        write(path, "", 0o200)
        self.assertEqual(self.warned(), [UNREAD, "done install 0", "done swap 0"])

    def test_a_failed_install_sends_none(self):
        self.set("warnings-install", "install.sh: warning: one\n")
        self.set("exit-install", "1")
        self.assertEqual(self.warned(), [])


class LoginUser(Case):
    def env_of(self, name):
        return dict(pair.split("=", 1) for pair in self.got(name).split("\0")[:-1])

    def test_the_bootstrap_has_what_an_ssh_command_has_and_nothing_of_the_units(self):
        # (plant su09-units-environment, su10-umask-of-the-unit) Bash itself adds the last three.
        self.start()
        env = self.env_of("bootstrap-env")
        self.assertEqual(
            sorted(env), ["HOME", "LANG", "LOGNAME", "PATH", "PWD", "SHELL", "SHLVL", "USER", "XDG_RUNTIME_DIR", "_"]
        )
        for name, expected in zip(
            ("HOME", "LANG", "LOGNAME", "PATH", "SHELL", "USER"),
            (self.home, "C.UTF-8", LOGIN, FIRST_PATH, "/bin/a-shell", LOGIN),
            strict=True,
        ):
            self.assertTrue(env[name] == expected, name)
        self.assertEqual(self.got("bootstrap-umask"), "0002\n")
        self.assertEqual(self.got("bootstrap-pwd"), self.home + "\n")
        self.assertEqual(self.got("bootstrap-stdin"), "")

    def test_its_runtime_folder_and_the_users_config_are_the_users_alone(self):
        # An ssh session's own runtime folder ends with the session, and this one with the archive's folder. The
        # board's token goes into ~/.config later (plant su28-config-for-all).
        self.start()
        self.assertEqual(self.got("calls-runuser").splitlines(), ["login"] * 4)
        self.assertTrue(os.path.exists(os.path.join(self.ctl, "runtime-owner")))
        self.assertEqual(self.got("bootstrap-folders"), "700\n700\n")
        self.assertEqual(self.got("archive-modes"), "711\n644\n")
        self.assertTrue(
            self.env_of("bootstrap-env")["XDG_RUNTIME_DIR"].startswith(self.run_dir + "/.agentspace-setup.")
        )
        self.assertEqual(self.folders(), [])
        os.chmod(os.path.join(self.home, ".config"), 0o755)
        self.assertEqual(self.start()[0], 0)
        self.assertTrue(self.got("bootstrap-folders").endswith("755\n"), "One that is there is left as it is")

    def test_an_existing_bootstrap_runtime_is_never_given_to_the_login(self):
        for link in (False, True):
            with self.subTest(link=link):
                self.set("calls")
                folder = self.folder()
                runtime = os.path.join(folder, "runtime")
                if link:
                    os.symlink(self.home, runtime)
                else:
                    os.mkdir(runtime)
                code, lines, err = self.start(folder)
                self.assertEqual(
                    (code, self.plain(lines)),
                    (
                        1,
                        self.upto("bootstrap")
                        + ["failed bootstrap S the bootstrap's runtime folder could not be prepared"],
                    ),
                    err,
                )
                self.assertFalse(os.path.exists(os.path.join(self.ctl, "runtime-owner")))
                self.assertEqual(self.calls(), ["systemd-run", "install.sh --no-swap"])
                self.assertTrue(os.path.isdir(self.home))
                self.assertEqual(self.folders(), [])

    def test_a_host_that_sets_no_lang_gives_none(self):
        os.remove(os.path.join(self.root, "etc/default/locale"))
        self.start()
        self.assertNotIn("LANG", self.env_of("bootstrap-env"))

    def test_the_path_is_the_one_the_install_wrote(self):
        # The install writes /etc/environment, so a PATH read before it would be the old one.
        write(os.path.join(self.root, "etc/environment"), "PATH=/too/early\n")
        for text, want in (
            ('PATH="/usr/bin:/bin:/a b"\n', "/usr/bin:/bin:/a b"),
            ("export PATH='/usr/bin:/bin'  # A comment\r\n", "/usr/bin:/bin"),
            ("XPATH=/no\n#PATH=/no\nPATH=/no\nPATH=/usr/bin:/bin", "/usr/bin:/bin"),
        ):
            with self.subTest(text):
                self.set("environment", text)
                self.assertEqual(self.start()[0], 0)
                self.assertTrue(self.env_of("bootstrap-env")["PATH"] == want, "Bootstrap PATH")
                self.assertTrue(self.env_of("rules-env")["PATH"] == want, "Rules PATH")


class Rules(Case):
    def test_claude_md_is_made_with_its_folder(self):
        self.start()
        self.assertEqual(read(os.path.join(self.home, ".claude/CLAUDE.md")), "# Made-up rules\n")

    def test_it_is_written_through_a_link_that_is_there(self):
        # (plant su11-claude-md-replaced)
        target = os.path.join(self.home, "kept.md")
        write(target, "Longer than what comes, so a file not cut short would show it\n")
        os.mkdir(os.path.join(self.home, ".claude"))
        link = os.path.join(self.home, ".claude/CLAUDE.md")
        os.symlink(target, link)
        self.assertEqual(self.start()[0], 0)
        self.assertTrue(os.path.islink(link))
        self.assertEqual(read(target), "# Made-up rules\n")

    def test_too_little_room_for_the_rules_leaves_the_previous_file_whole(self):
        target = os.path.join(self.home, "kept.md")
        write(target, "Kept\n")
        os.mkdir(os.path.join(self.home, ".claude"))
        link = os.path.join(self.home, ".claude/CLAUDE.md")
        os.symlink(target, link)
        for blocks in (1, 256):
            self.set("blocks", f"{blocks} 4096\n")
            code, lines, err = self.start(claude=b"x" * (4096 * blocks + 1))
            self.assertEqual((code, self.plain(lines)[-1]), (1, f"failed rules S disk-full {blocks // 256}"), err)
            self.assertTrue(os.path.islink(link))
            self.assertEqual(read(target), "Kept\n")

    def test_the_disk_fills_before_the_rules_are_written(self):
        self.set("environment", f'PATH="{self.path}"\n')
        path = os.path.join(self.home, ".claude/CLAUDE.md")
        write(path, "Kept\n")
        self.set("refuse-reservation")
        code, lines, err = self.start()
        self.assertEqual((code, self.plain(lines)[-1]), (1, "failed rules S disk-full 0"), err)
        self.assertEqual(read(path), "Kept\n")

    def test_an_empty_rules_file_needs_no_reservation(self):
        self.set("environment", f'PATH="{self.path}"\n')
        path = os.path.join(self.home, ".claude/CLAUDE.md")
        write(path, "Old rules\n")
        self.set("refuse-reservation")
        self.assertEqual(self.start(claude=b"")[0], 0)
        self.assertEqual(read(path), "")

    def test_an_archive_with_none_leaves_the_one_there(self):
        path = os.path.join(self.home, ".claude/CLAUDE.md")
        write(path, "Kept\n")
        code, lines, _ = self.start(claude=None)
        self.assertEqual((code, self.plain(lines)), (0, self.WHOLE))
        self.assertEqual(read(path), "Kept\n")

    def test_codexs_rules_failing_is_one_warning_and_no_failure(self):
        for code, want in (("3", NOT_OURS), ("1", NO_RULES), ("126", NO_RULES)):
            with self.subTest(code):
                self.set("exit-rules", code)
                got, lines, err = self.start()
                self.assertEqual((got, self.plain(lines)[-4:]), (0, ["step rules", want, "done rules S", "finished S"]))
                self.assertNotIn("A line of its own that is dropped", err)


class LostAndAgain(Case):
    def hold_in(self, step, folder=None):
        self.set("hold-" + step)
        folder = folder or self.folder()
        child = self.connect(folder)
        self.until(lambda: self.events()[-1:] == ["step " + step], step)
        return child, folder

    def test_a_unit_killed_half_way_is_lost_with_exit_4(self):
        # (plant su12-ended-is-finished)
        child, _ = self.hold_in("bootstrap")
        self.units[0].kill()
        code, lines, _ = self.finish(child)
        self.assertEqual((code, self.plain(lines)), (4, self.upto("bootstrap") + ["lost"]))

    def test_a_unit_that_is_stopped_is_lost_says_nothing_more_and_removes_its_folder(self):
        # (plant su13-no-trap) Its step ends first, as the stop of a real unit ends it.
        child, _ = self.hold_in("bootstrap")
        self.units[0].terminate()
        time.sleep(0.1)
        self.unset("hold-bootstrap")
        code, lines, _ = self.finish(child)
        self.assertEqual((code, self.plain(lines)), (4, self.upto("bootstrap") + ["lost"]))
        self.assertEqual(self.folders(), [])

    def test_a_unit_that_systemd_ends_for_its_time_has_failed_at_its_step(self):
        # (plant su34-hang-is-lost) Another run would hang where this one did.
        child, _ = self.hold_in("bootstrap")
        write(os.path.join(self.root, "proc/uptime"), "5500.0 1.0\n")
        self.units[0].terminate()
        time.sleep(0.1)
        self.unset("hold-bootstrap")
        code, lines, _ = self.finish(child)
        self.assertEqual(code, 1)
        self.assertRegex(lines[-1], r"^failed bootstrap \d+ it did not end before the set-up's limit of 90 minutes$")
        self.assertEqual(self.folders(), [])

    def test_the_next_start_is_a_run_of_its_own_and_removes_what_the_killed_one_left(self):
        # (plant su14-old-lines-kept, su15-folders-left)
        child, folder = self.hold_in("install")
        self.units[0].kill()
        _, first, _ = self.finish(child)
        self.assertEqual(len(self.folders()), 1, "A kill leaves the folder")
        self.unset("hold-install")
        self.age(folder, 125)
        code, second, _ = self.start()
        self.assertEqual((code, self.plain(second)), (0, self.WHOLE))
        self.assertNotEqual(first[0], second[0], "Each run has a number of its own")
        self.assertEqual(self.folders(), [])

    def age(self, folder, minutes):
        then = time.time() - 60 * minutes
        os.utime(folder, (then, then))

    def test_a_start_leaves_every_folder_of_the_last_2_hours(self):
        # (plant su42-sweeps-young) Another connection may still unpack there, or wait with its own archive.
        young, old, unpacking = self.folder(), self.folder(), self.folder()
        self.age(young, 115)
        self.age(old, 125)
        code, lines, _ = self.start()
        self.assertEqual((code, self.plain(lines)), (0, self.WHOLE))
        self.assertEqual(self.folders(), sorted(map(os.path.basename, (young, unpacking))))
        for folder in (young, unpacking):
            self.assertTrue(os.path.exists(os.path.join(folder, "setup.sh")))

    def test_after_a_restart_of_the_host_everything_is_done_again(self):
        child, _ = self.hold_in("install")
        self.units[0].kill()
        self.assertEqual(self.finish(child)[1][-1], "lost")
        self.unset("hold-install")
        shutil.rmtree(self.state)
        code, lines, _ = self.start()
        self.assertEqual((code, self.plain(lines)), (0, self.WHOLE))

    def test_only_an_archives_folder_is_ever_removed(self):
        for name in (".agentspace-setup.short", ".agentspace-setup.a-bcdefghi", ".agentspace-setup"):
            path = os.path.join(self.run_dir, name)
            write(os.path.join(path, "kept"), "")
            self.age(path, 125)
        write(os.path.join(self.run_dir, ".agentspace-setup.0123456789"), "A file\n")
        outside = os.path.join(self.home, ".agentspace-setup.aaaaaaaaaa")
        write(os.path.join(outside, "kept"), "Old folder in the login home\n")
        self.age(outside, 125)
        link = os.path.join(self.run_dir, ".agentspace-setup.bbbbbbbbbb")
        os.symlink(outside, link)
        kept = self.folders()
        self.assertEqual(self.start()[0], 0)
        self.assertEqual(self.folders(), kept)
        self.assertTrue(os.path.islink(link))
        self.assertEqual(read(os.path.join(outside, "kept")), "Old folder in the login home\n")


class Connections(Case):
    hold_in = LostAndAgain.hold_in

    def test_a_second_one_with_the_same_archive_reads_the_run_from_its_first_line(self):
        # (plant su16-joins-at-the-end, su17-join-takes-the-units-folder)
        first, folder = self.hold_in("bootstrap")
        second = self.connect(self.folder())
        self.until(lambda: self.folders() == [os.path.basename(folder)], "its own folder gone")
        self.assertTrue(os.path.exists(os.path.join(folder, "bootstrap.sh")))
        self.unset("hold-bootstrap")
        one, two = self.finish(first), self.finish(second)
        self.assertEqual((one[0], self.plain(one[1])), (0, self.WHOLE))
        self.assertEqual(two[:2], one[:2])
        self.assertEqual(self.calls().count("systemd-run"), 1)

    def test_one_with_another_archive_waits_and_then_makes_its_own_run(self):
        # (plants su18-joins-any-archive, su45-waits-unsaid)
        first, folder = self.hold_in("bootstrap")
        other = self.folder(claude=b"Other rules\n")
        second = self.connect(other)
        time.sleep(0.5)
        self.assertEqual(self.calls().count("systemd-run"), 1, "It waits")
        self.assertEqual(self.folders(), sorted(map(os.path.basename, (folder, other))))
        self.unset("hold-bootstrap")
        one, two = self.finish(first), self.finish(second)
        self.assertEqual((one[0], self.plain(one[1])), (0, self.WHOLE))
        self.assertEqual((two[0], self.plain(two[1])), (0, ["waiting"] + self.WHOLE), "It is said once")
        self.assertNotEqual(one[1][0], two[1][1])
        self.assertIn("Waiting for another set-up", two[2])
        self.assertEqual(read(os.path.join(self.home, ".claude/CLAUDE.md")), "Other rules\n")

    def test_the_wait_is_said_as_it_begins(self):
        # The laptop gives up on a host that says nothing for 10 minutes, and a run may take longer than that.
        first, _ = self.hold_in("bootstrap")
        second = self.connect(self.folder(claude=b"Other rules\n"))
        self.assertEqual(second.stdout.readline(), (PREFIX + "waiting\n").encode())  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        self.assertIsNone(first.poll())
        self.unset("hold-bootstrap")
        self.finish(first)
        self.assertEqual(self.plain(self.finish(second)[1]), self.WHOLE)

    def test_three_connections_with_archives_of_their_own_each_get_their_run(self):
        # (plant su42-sweeps-young) The run that ends the wait of one MUST NOT take the folder of the other.
        first, _ = self.hold_in("bootstrap")
        others = [self.connect(self.folder(claude=text)) for text in (b"Second\n", b"Third\n")]
        for other in others:
            self.assertEqual(other.stdout.readline(), (PREFIX + "waiting\n").encode())  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        self.unset("hold-bootstrap")
        self.finish(first)
        for other in others:
            code, lines, err = self.finish(other)
            self.assertEqual((code, self.plain(lines)), (0, self.WHOLE), err)
        self.assertEqual(self.folders(), [])

    def test_a_connection_that_ends_leaves_the_run_and_its_folder(self):
        # (plant su19-folder-goes-with-the-connection)
        for how in ("kill", "terminate", "closed"):
            with self.subTest(how):
                child, folder = self.hold_in("install")
                if how == "closed":
                    child.stdout.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
                    child.stderr.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
                else:
                    getattr(child, how)()
                    child.wait()
                time.sleep(0.2)
                self.assertTrue(os.path.exists(os.path.join(folder, "bootstrap.sh")))
                self.unset("hold-install")
                self.units[-1].wait(SECONDS)
                child.wait(SECONDS)
                self.assertEqual(self.plain(self.events()), self.WHOLE)
                self.until(lambda: self.got("unit-state") == "inactive\n", "the unit's end")

    def test_a_run_that_has_failed_is_not_followed_again_while_its_unit_ends(self):
        # (plant su20-joins-a-failed-run)
        write(os.path.join(self.state, "events"), "begun 1\nstep install\nfailed install 0 why\n")
        write(os.path.join(self.state, "output"), "")
        folder = self.folder()
        with open(os.path.join(folder, "manifest.json"), "rb") as fh:
            write(os.path.join(self.state, "archive"), hashlib.sha256(fh.read()).hexdigest() + "\n")
        self.set("unit-state", "deactivating\n")
        child = self.connect(folder)
        time.sleep(0.3)
        self.set("unit-state", "inactive\n")
        code, lines, _ = self.finish(child)
        self.assertEqual((code, self.plain(lines)), (0, ["waiting"] + self.WHOLE))
        self.assertNotEqual(lines[1], "begun 1")

    def test_a_slow_follower_reads_its_own_runs_end_and_nothing_of_the_next(self):
        # (plant su21-follows-the-name)
        first, _ = self.hold_in("install")
        self.set("hold-sleep")
        time.sleep(0.2)
        self.unset("hold-install")
        self.until(lambda: self.plain(self.events()) == self.WHOLE, "the first run's end")
        number = self.events()[0]
        self.until(lambda: self.got("unit-state") == "inactive\n", "the unit's end")
        self.set("hold-bootstrap")
        second = self.connect(self.folder(claude=b"Other rules\n"))
        self.until(lambda: self.events()[-1:] == ["step bootstrap"], "the second run")
        self.unset("hold-sleep")
        code, lines, _ = self.finish(first)
        self.assertEqual((code, lines[0], self.plain(lines)), (0, number, self.WHOLE))
        self.unset("hold-bootstrap")
        self.assertEqual(self.finish(second)[0], 0)

    def test_a_killed_runs_follower_says_lost_though_the_next_run_is_under_way(self):
        # (plant su27-asks-the-unit-alone)
        first, _ = self.hold_in("install")
        self.set("hold-sleep")
        time.sleep(0.2)
        self.units[0].kill()
        self.until(lambda: self.got("unit-state") == "inactive\n", "the unit's end")
        self.unset("hold-install")
        self.set("hold-bootstrap")
        second = self.connect(self.folder())
        self.until(lambda: self.events()[-1:] == ["step bootstrap"], "the second run")
        self.unset("hold-sleep")
        code, lines, _ = self.finish(first)
        self.assertEqual((code, self.plain(lines)), (4, ["begun N", "step install", "lost"]))
        self.unset("hold-bootstrap")
        self.assertEqual(self.finish(second)[0], 0)


class Follower(Case):
    """The follower on a unit the case writes itself, to show what the real one seldom does."""

    def test_half_a_line_is_kept_until_the_rest_is_there(self):
        # (plant su22-half-a-line)
        child = self.connect(
            self.folder(
                setup="""
printf 'begun 5\\nstep ins' >>"$root/run/agentspace-setup/events"
: >"$ctl/half"
hold half
printf 'tall\\nfinished 1\\n' >>"$root/run/agentspace-setup/events"
"""
            )
        )
        self.set("hold-half")
        self.until(lambda: os.path.exists(os.path.join(self.ctl, "half")), "half a line")
        time.sleep(0.2)
        self.unset("hold-half")
        self.assertEqual(self.finish(child)[:2], (0, ["begun 5", "step install", "finished 1"]))

    def test_half_a_line_at_the_end_is_not_passed_on(self):
        code, lines, _ = self.start(setup="printf 'begun 5\\nfinis' >>\"$root/run/agentspace-setup/events\"\n")
        self.assertEqual((code, lines), (4, ["begun 5", "lost"]))

    def test_output_written_while_it_looks_still_comes_before_the_last_line(self):
        # (plant su25-output-after-the-line) The stand-in cat copies, and then the run writes its
        # end. The follower's cat is the one with no arguments.
        write(
            os.path.join(self.bin, "cat"),
            self.script("""
/usr/bin/cat "$@"
if [ $# -eq 0 ] && [ -e "$ctl/write-now" ]; then
  rm "$ctl/write-now"
  printf 'The very last words\\n' >>"$root/run/agentspace-setup/output"
  printf 'failed install 1 why\\n' >>"$root/run/agentspace-setup/events"
fi
"""),
            0o755,
        )
        self.set("hold-end")
        child = self.connect(self.folder(setup=': >"$ctl/begun"\nhold end\n'))
        self.until(lambda: os.path.exists(os.path.join(self.ctl, "begun")), "the unit")
        self.set("write-now")
        self.assertEqual(self.finish(child), (1, ["failed install 1 why"], "The very last words\n"))

    def test_a_unit_that_wrote_nothing_is_lost(self):
        self.assertEqual(self.start(setup="exit 1\n")[:2], (4, ["lost"]))

    def test_a_lot_of_output_comes_whole_and_once(self):
        _, _, err = self.start(
            setup="""
n=0
while [ $n -lt 40 ]; do seq $((n * 5000)) $((n * 5000 + 4999)) >>"$root/run/agentspace-setup/output"; n=$((n + 1)); done
printf 'finished 1\\n' >>"$root/run/agentspace-setup/events"
"""
        )
        self.assertTrue(err == "".join("%d\n" % n for n in range(200000)), "stderr is not the output, once")

    def test_systemd_not_answering_for_a_while_is_not_the_end(self):
        child = self.connect(
            self.folder(
                setup="""
printf 'begun 5\\n' >>"$root/run/agentspace-setup/events"
: >"$ctl/begun"
hold end
printf 'finished 1\\n' >>"$root/run/agentspace-setup/events"
"""
            )
        )
        self.set("hold-end")
        self.until(lambda: os.path.exists(os.path.join(self.ctl, "begun")), "the unit")
        self.set("silent")
        time.sleep(0.2)
        self.unset("silent")
        self.unset("hold-end")
        self.assertEqual(self.finish(child)[:2], (0, ["begun 5", "finished 1"]))

    def test_systemd_not_answering_at_all_is_lost_in_the_end(self):
        child = self.connect(self.folder(setup=': >"$ctl/begun"\nhold end\n'))
        self.set("hold-end")
        self.until(lambda: os.path.exists(os.path.join(self.ctl, "begun")), "the unit")
        self.set("silent")
        self.assertEqual(self.finish(child)[:2], (4, ["lost"]))


class Refused(Case):
    def refused(self, why, **options):
        code, lines, err = self.start(**options)
        self.assertEqual((code, lines), (1, ["failed unpack 0 " + why]), err)
        self.assertEqual(self.folders(), [], "Its folder is removed")
        self.assertEqual(self.units, [])
        return err

    def test_systemd_run_failing(self):
        self.set(
            "systemd-run-fails",
            "Failed to connect to system scope bus via local transport: No such file or directory\n",
        )
        self.assertIn("Failed to connect to system scope bus", self.refused("systemd-run exited 1"))

    def test_a_host_that_is_shutting_down_is_lost_and_no_failure(self):
        # (plant su32-stopping-is-a-failure)
        self.set("systemd-run-fails", "Transaction is destructive\n")
        self.set("system-state", "stopping\n")
        code, lines, _ = self.start()
        self.assertEqual((code, lines, self.folders()), (4, ["lost"], []))

    def test_a_unit_that_is_still_loaded_is_tried_again(self):
        self.set(
            "systemd-run-fails",
            "Failed to start transient service unit: Unit agentspace-setup.service was "
            "already loaded or has a fragment file.\n" * 2,
        )
        code, lines, _ = self.start()
        self.assertEqual((code, self.plain(lines)), (0, self.WHOLE))
        self.assertEqual(self.calls().count("systemd-run"), 3)

    def test_a_unit_that_runs_all_the_same_is_followed_and_keeps_its_folder(self):
        # (plant su23-failed-start-takes-the-folder)
        self.set("systemd-run-fails", "Connection timed out\n")
        self.set("starts-all-the-same")
        code, lines, _ = self.start()
        self.assertEqual((code, self.plain(lines)), (0, self.WHOLE))

    def test_systemd_never_answering(self):
        self.set("silent")
        self.refused("systemd did not say that no other set-up is under way")

    def test_a_state_folder_that_cannot_be_made(self):
        write(self.state, "A file\n")
        self.refused("the folder /run/agentspace-setup could not be made")

    def test_wrong_arguments_exit_2_and_say_nothing_on_stdout(self):
        good = self.folder()
        link = os.path.join(self.run_dir, ".agentspace-setup.aaaaaaaaaa")
        os.symlink(good, link)
        outside = os.path.join(self.home, os.path.basename(good))
        os.mkdir(outside)
        before = self.folders()
        for args in (
            [],
            ["start"],
            ["start", good],
            ["start", good, LOGIN, "extra"],
            ["start", good, "root"],
            ["start", good, ""],
            ["run", good, "1", "root"],
            ["stop", good, LOGIN],
            ["start", self.home, LOGIN],
            ["start", outside, LOGIN],
            ["start", link, LOGIN],
            ["start", os.path.basename(good), LOGIN],
            ["start", good + "/", LOGIN],
            ["run", good],
            ["run", good, "1"],
            ["run", good, "x", LOGIN],
            ["run", good, "1" * 21, LOGIN],
            ["run", self.home, "1", LOGIN],
            ["run", outside, "1", LOGIN],
        ):
            with self.subTest(args):
                r = subprocess.run(
                    ["/bin/bash", SETUP, *args],
                    cwd=self.home,
                    stdin=subprocess.DEVNULL,
                    capture_output=True,
                    timeout=SECONDS,
                    env={"PATH": self.path, "HOME": self.home, "AGENTSPACE_SETUP_ROOT": self.root},
                )
                self.assertEqual((r.returncode, r.stdout), (2, b""))
                self.assertIn(b"Usage: setup.sh start", r.stderr)
        self.assertEqual(self.folders(), before)
        self.assertTrue(os.path.isdir(outside))
        self.assertEqual(self.calls(), [])


class RemoteCommand(Case):
    """The first connection's remote command, as sshd gives it to the login user's shell."""

    def setup_script(self):
        # Every refusal also checks that even the first line of the verified script was never reached.
        marker = ": >'%s/started'\n" % self.ctl
        return marker.encode() + super().setup_script()

    def send(self, data, shell="/bin/bash"):
        child = subprocess.Popen(
            [shell, "-c", self.remote("SETUP_RUN")],
            cwd=self.home,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            umask=0o002,
            preexec_fn=fresh_signals,
            env={"PATH": self.path, "HOME": self.home},
        )
        self.children.append(child)
        try:
            out, err = child.communicate(data, timeout=SECONDS)
        except subprocess.TimeoutExpired:
            self.fail("The command did not end")
        lines = out.decode().splitlines()
        self.assertTrue(all(line.startswith(PREFIX) for line in lines), out)
        return child.returncode, [line[len(PREFIX) :] for line in lines], err.decode()

    def refused(self, data, why):
        code, lines, err = self.send(data)
        self.assertEqual((code, lines), (1, ["failed unpack 0 " + why]), err)
        self.assertEqual(self.folders(), [], "Its folder is removed")
        self.assertFalse(os.path.exists(os.path.join(self.ctl, "started")), "Nothing of the archive ran")
        self.assertEqual(self.requests, [])

    def test_the_whole_way_from_the_archive_to_finished(self):
        for shell in ("/bin/bash", "/bin/sh"):
            with self.subTest(shell):
                code, lines, err = self.send(archive(self.files()), shell)
                self.assertEqual((code, self.plain(lines)), (0, self.WHOLE), err)
                self.assertEqual(self.folders(), [])

    def test_commands_at_the_same_moment_each_get_their_run(self):
        # (plant su42-sweeps-young) A run that begins MUST NOT take the folder that another command still unpacks,
        # checks or waits with. A run of its own is asked for by each, since each has other files.
        for turn in range(ROUNDS):
            with self.subTest(turn=turn):
                ended = {}

                def one(number):
                    rules = os.urandom(200000 * number)
                    time.sleep(0.02 * number * (turn % 4))
                    ended[number] = self.send(archive(self.files(claude=rules)))

                threads = [threading.Thread(target=one, args=(number,)) for number in (1, 2, 3)]
                for thread in threads:
                    thread.start()
                for thread in threads:
                    thread.join()
                for number, (code, lines, err) in sorted(ended.items()):
                    self.assertEqual(
                        (code, lines[-1:] and lines[-1].split()[0]), (0, "finished"), "%d: %s %s" % (number, lines, err)
                    )
                self.assertEqual((len(ended), self.folders()), (3, []))

    def test_the_archive_is_private_under_run_even_when_home_is_unwritable(self):
        os.chmod(self.home, 0o500)
        try:
            for _ in range(2):
                code, lines, err = self.send(archive(self.files(steps="install patch\n")))
                self.assertEqual((code, self.plain(lines)), (0, self.whole(["install", "patch"])), err)
                self.assertEqual(self.folders(), [])
        finally:
            os.chmod(self.home, 0o700)
        folders = [args[-3] for args in self.requests]
        self.assertEqual(len(set(folders)), 2)
        for folder in folders:
            self.assertRegex(folder, "^" + re.escape(self.run_dir) + r"/\.agentspace-setup\.[A-Za-z0-9]{10}$")
        self.assertEqual(os.listdir(self.home), [])
        self.assertTrue(os.path.exists(os.path.join(self.ctl, "started")))
        self.assertCountEqual(
            self.got("listing").splitlines(),
            [
                ":700",
                "CLAUDE.md:600",
                "bootstrap.sh:600",
                "manifest.json:600",
                "setup.sh:600",
                "steps:600",
                "system:700",
                "system/install.sh:600",
            ],
        )

    def test_missing_or_invalid_sudo_login_runs_nothing(self):
        for login in ("", "root", "two words", "-option"):
            with self.subTest(login):
                self.set("login", login)
                self.refused(archive(self.files()), "the login user is unknown")

    def test_no_blocks_for_the_login_are_reported_before_the_first_step(self):
        self.set("blocks", "0 4096\n")
        code, lines, err = self.send(archive(self.files()))
        self.assertEqual((code, lines), (1, ["failed unpack 0 disk-full 0"]), err)
        self.assertEqual(self.calls(), [])
        self.assertEqual(self.folders(), [])
        self.assertEqual(self.requests, [])

    def test_one_block_still_runs_the_whole_setup(self):
        self.set("blocks", "1 4096\n")
        code, lines, err = self.send(archive(self.files()))
        self.assertEqual((code, self.plain(lines)), (0, self.WHOLE), err)
        self.assertEqual(self.folders(), [])

    def test_a_bad_archive_is_still_a_bad_archive_when_the_boot_disk_is_full(self):
        self.set("blocks", "0 4096\n")
        self.refused(archive(self.files(), first=False), "the archive has no manifest")

    def test_a_file_whose_hash_is_another(self):
        # (plant rc01-no-hash-check)
        files = self.files()
        for at, (name, data) in enumerate(files):
            with self.subTest(name):
                sent = list(files)
                sent[at] = (name, data + b"\n")
                self.refused(
                    archive(sent, first=manifest(files)), "the SHA-256 of %s is not the one in the manifest" % name
                )

    def test_a_file_that_is_missing(self):
        files = self.files()
        self.refused(archive(files[:-1], first=manifest(files)), "the file CLAUDE.md of the manifest is missing")

    def test_a_file_that_is_not_named(self):
        # (plant rc02-no-extra-check)
        why = "the archive holds a file that the manifest does not name"
        self.refused(archive(self.files(), extra=[("system/more", b"x")]), why)
        self.refused(archive(self.files(), extra=[("a name", b"x")]), why)
        files = self.files()
        # Named twice, so that the count alone would agree.
        self.refused(archive(files, first=manifest(files + files[-1:]), extra=[("more", b"x")]), why)

    def test_a_link_is_no_file(self):
        link = tarfile.TarInfo("system/link")
        target = os.path.join(self.top, "target")
        write(target, "x")
        link.type, link.linkname = tarfile.SYMTYPE, target
        self.refused(
            archive(self.files(), extra=[("system/link", link)]),
            "the archive holds a file that the manifest does not name",
        )
        files = self.files() + [("system/link", b"x")]
        self.refused(
            archive(self.files(), first=manifest(files), extra=[("system/link", link)]),
            "the file system/link of the manifest is missing",
        )

    def test_an_unknown_format(self):
        why = "the format of the archive is not one this host knows"
        for line in (
            '{"format":2,"entries":[',
            '{"format":1,"entries":[ ',
            '{"format":1,"more":1,"entries":[',
            "{'format':1,'entries':[",
            "",
        ):
            with self.subTest(line):
                self.refused(archive(self.files(), first=manifest(self.files(), line)), why)

    def test_a_manifest_line_out_of_form(self):
        # (plant rc03-loose-manifest)
        why = "a line of the manifest is not in its form"
        good = manifest(self.files()).decode()
        lines = good.splitlines()
        bad = {
            "No last line feed": good[:-1],
            "A line after the end": good + "\n",
            "No comma": good.replace('"},\n', '"}\n', 1),
            "A comma after the last": good.replace('"}\n]}', '"},\n]}'),
            "A capital in a hash": re.sub(r'"sha256":"[0-9a-f]', '"sha256":"A', good, count=1),
            "A short hash": re.sub(r'"sha256":"[0-9a-f]', '"sha256":"', good, count=1),
            "Another key": good.replace('"path":', '"name":', 1),
            "No entries": lines[0] + "\n]}\n",
            "No end": "\n".join(lines[:-1]) + "\n",
            "Line feeds of Windows": good.replace("\n", "\r\n").replace("\r\n", "\n", 1),
        }
        for name in ("/etc/x", "-x", ".x", "a b", "a;b", "$HOME", "*", "a\\\\b"):
            bad["The path " + name] = good.replace("bootstrap.sh", name, 1)
        for what, text in bad.items():
            with self.subTest(what):
                self.refused(archive(self.files(), first=text.encode()), why)

    def test_a_path_with_two_dots_is_no_file_of_the_archive(self):
        write(os.path.join(self.run_dir, "outside"), "x")
        files = self.files() + [("system/../../outside", b"x")]
        code, lines, _ = self.send(archive(self.files(), first=manifest(files)))
        self.assertEqual((code, len(lines), lines[0][:16]), (1, 1, "failed unpack 0 "))
        self.assertEqual((self.folders(), self.requests), ([], []))

    def test_a_stream_that_is_cut_short_or_is_none(self):
        # (plant rc04-tar-status-ignored)
        whole = archive(self.files())
        why = "the archive could not be unpacked"
        for data in (whole[:-1], whole[:-8], whole[: len(whole) // 2], whole[:20], b"", b"not gzip", whole + b"x"):
            with self.subTest(len(data)):
                self.refused(data, why)

    def test_an_archive_with_no_manifest_or_no_script(self):
        self.refused(archive(self.files(), first=False), "the archive has no manifest")
        self.refused(archive(self.files()[1:]), "the archive has no setup.sh")

    def test_a_sudo_that_refuses(self):
        self.set("sudo-fails")
        self.refused(archive(self.files()), "sudo could not run a program as root")

    def test_a_command_that_is_killed_leaves_the_run_and_its_folder(self):
        # (plant rc05-folder-goes-with-the-command) The command's own process is setup.sh by then.
        self.set("hold-install")
        child = subprocess.Popen(
            ["/bin/bash", "-c", self.remote("SETUP_RUN")],
            cwd=self.home,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            preexec_fn=fresh_signals,
            env={"PATH": self.path, "HOME": self.home},
        )
        self.children.append(child)
        child.stdin.write(archive(self.files()))  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        child.stdin.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        self.until(lambda: self.events()[-1:] == ["step install"], "the install step")
        child.terminate()
        child.wait(SECONDS)
        self.assertEqual(len(self.folders()), 1)
        self.unset("hold-install")
        self.units[0].wait(SECONDS)
        self.assertEqual(self.plain(self.events()), self.WHOLE)


class LocalswimCommand(Case):
    def setUp(self):
        super().setUp()
        self.place = os.path.join(self.root, "usr/local/lib/localswim")
        self.program = os.path.join(self.place, "localswim")

    def send(self, data, shell="/bin/bash"):
        return subprocess.run(
            [shell, "-c", self.remote("SETUP_LOCALSWIM")],
            input=data,
            cwd=self.home,
            capture_output=True,
            timeout=SECONDS,
            env={"PATH": self.path, "HOME": self.home},
        ).returncode

    def nothing_left(self):
        self.assertEqual(os.listdir(self.home), [])
        self.assertFalse(any(n.startswith(".agentspace-localswim.") for n in os.listdir(self.run_dir)))
        if os.path.exists(self.place):
            self.assertLessEqual(set(os.listdir(self.place)), {"localswim"})

    def test_the_program_is_put_in_place_whole_and_can_run(self):
        data = os.urandom(300000)
        for shell in ("/bin/bash", "/bin/sh"):
            with self.subTest(shell):
                self.assertEqual(self.send(gzip.compress(data, 9), shell), 0)
                with open(self.program, "rb") as fh:
                    self.assertTrue(fh.read() == data, "The program's bytes differ")
                self.assertEqual(stat.S_IMODE(os.stat(self.program).st_mode), 0o755)
                self.assertEqual(stat.S_IMODE(os.stat(self.place).st_mode), 0o755)
                self.nothing_left()
                data = os.urandom(1000)

    def test_a_copy_leaves_the_login_home_alone(self):
        old = os.path.join(self.home, ".agentspace-localswim.AAAAAAAAAA")
        write(old, "Kept\n")
        os.chmod(self.home, 0o500)
        try:
            self.assertEqual(self.send(gzip.compress(b"new")), 0)
        finally:
            os.chmod(self.home, 0o700)
        self.assertEqual(read(self.program), "new")
        self.assertEqual(read(old), "Kept\n")

    def test_a_stream_that_is_not_whole_leaves_the_one_there(self):
        # (plant ls01-gzip-status-ignored)
        write(self.program, "The old one\n")
        whole = gzip.compress(os.urandom(300000), 9)
        for data in (whole[:-1], whole[:-9], whole[:100000], b"", b"not gzip", whole + b"x", gzip.compress(b"")):
            with self.subTest(len(data)):
                self.assertEqual(self.send(data), 255, "The run sends it again")
                self.assertEqual(read(self.program), "The old one\n")
                self.nothing_left()
        self.assertFalse(os.path.exists(os.path.join(self.ctl, "install-tool")), "Nothing was installed")

    def test_a_command_told_to_stop_exits_255_and_puts_nothing_in_place(self):
        # As a restart of the host in the middle of the copy does (plant ls03-stopped-is-a-failure).
        write(self.program, "The old one\n")
        whole = gzip.compress(os.urandom(300000), 9)
        for rest in (b"", whole[-1:]):
            with self.subTest(len(rest)):
                command = subprocess.Popen(
                    ["/bin/bash", "-c", self.remote("SETUP_LOCALSWIM")],
                    cwd=self.home,
                    stdin=subprocess.PIPE,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    env={"PATH": self.path, "HOME": self.home},
                )
                command.stdin.write(whole[:-1])  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
                command.stdin.flush()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
                self.until(
                    lambda: any(n.startswith(".agentspace-localswim.") for n in os.listdir(self.run_dir)),
                    "The copy begins",
                )
                command.terminate()
                command.communicate(rest, timeout=SECONDS)
                self.assertEqual(command.returncode, 255)
                self.assertEqual(read(self.program), "The old one\n")
                self.nothing_left()

    def test_what_an_earlier_kill_left_is_removed(self):
        # (plant ls04-leavings-kept)
        for folder in (self.run_dir, self.place):
            os.makedirs(folder, exist_ok=True)
            write(os.path.join(folder, ".agentspace-localswim.AAAAAAAAAA"), "half")
        self.assertEqual(self.send(gzip.compress(b"new")), 0)
        self.assertEqual(read(self.program), "new")
        self.nothing_left()

    def test_each_step_as_root_failing_leaves_the_one_there(self):
        # (plant ls02-written-in-place)
        write(self.program, "The old one\n")
        for program in ("install", "sync", "mv"):
            with self.subTest(program):
                self.set("refuse-" + program)
                self.assertEqual(self.send(gzip.compress(b"new")), 3)
                self.assertEqual(read(self.program), "The old one\n")
                self.nothing_left()
                self.unset("refuse-" + program)

    def test_a_folder_in_its_place_is_refused(self):
        os.makedirs(self.program)
        self.assertNotEqual(self.send(gzip.compress(b"new")), 0)
        self.assertEqual(os.listdir(self.program), [])
        self.nothing_left()


class Shipped(unittest.TestCase):
    def test_each_remote_command_keeps_fa15s_rule(self):
        for name in ("SETUP_RUN", "SETUP_LOCALSWIM"):
            text = remote_command(name)
            self.assertFalse(re.search(r'[%"\x00-\x1f]', text) or text.endswith("\\"), name)

    def test_no_shipped_file_sets_the_seam(self):
        name = "AGENTSPACE_SETUP_ROOT"
        found = []
        for folder in ("box", "crates"):
            for top, folders, names in os.walk(os.path.join(REPO, folder)):
                folders[:] = [f for f in folders if f not in ("tests", "target", "__pycache__")]
                for file in names:
                    with open(os.path.join(top, file), "rb") as fh:
                        if name.encode() in fh.read():
                            found.append(os.path.relpath(os.path.join(top, file), REPO))
        self.assertEqual(found, ["box/setup.sh"])
        self.assertEqual(
            re.findall(r"^[^#\n]*%s.*$" % name, read(os.path.join(REPO, found[0])), re.M), ["root=${%s:-}" % name]
        )

    def test_the_patch_question_is_the_platforms(self):
        # The step asks what PATCH_QUESTION asks, so a change of that row MUST be made here too.
        with open(os.path.join(REPO, "crates/agentspace-platforms/src/fixtures.rs"), encoding="utf-8") as fh:
            question = re.search(r'PATCH_QUESTION: &str = r"([^"]*)"', fh.read()).group(1)  # pyright: ignore[reportOptionalMemberAccess]  # A None fails the case here
        self.assertEqual(
            question,
            (
                "if test -e /run/agentspace/patched; then echo patched; elif systemctl is-failed --quiet "
                "agentspace-patch.service; then if systemctl list-jobs --no-legend agentspace-patch.service | "
                "grep -qw -e start -e restart; then echo pending; else echo failed; fi; elif systemctl "
                "is-enabled --quiet agentspace-patch.service; then echo pending; else echo unknown; fi"
            ),
        )


if __name__ == "__main__":
    unittest.main()
