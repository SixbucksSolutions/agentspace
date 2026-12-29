"""Tests for Codex's sandbox settings on a Linux host (E1.14-T01-S04, #0525; D197 S1 to S5, R4):
box/system/codex-config.toml, box/system/agentspace-codex-settings, install.sh's step for them and
agentspace-tools' check after it updates Codex.

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_codex_settings.py

Every expectation is written from the story's contract, never from the program's or the scripts'
code. Nothing on this host is read or written outside a throwaway folder, and no real codex, sudo,
npm, runuser or systemctl can be reached.

The program runs as a subprocess with AGENTSPACE_CODEX_ROOT naming a folder in the throwaway tree
(the seam, D63: box/tests alone). PATH is a stand-in folder, then /usr/bin and /bin. The stand-ins
are bash scripts the test writes:
- `runuser` records its call, refuses (exit 97) anything that is not `-u ubuntu --` or that names a
  path under this host's own /home/ubuntu or /etc, and runs the rest.
- `timeout`, in Codex's own folder, which is first on the PATH the program gives Codex, records its
  call, runs the rest, and answers 124 when a case asks.
- `codex`, at the pinned path under the throwaway home, records its form (`-P` or not), whether
  config.toml is in place under the throwaway root, its working folder, HOME, PATH, stdin and the
  names (never the values) of its environment. It prints a marker on both streams and exits with
  what the case set for that form and place; a case can have it hold there instead, for a run that is
  killed, or write a file at config.toml or config.toml.refused first, for somebody's file that
  arrives during a run. By default it behaves as the real one was tried: with
  the settings both forms exit 0; without them `-P agentspace` exits 1 and the other form 0.
- `mv` runs the real mv unless a case makes one rename fail.
- `codex`, `sudo`, `npm` and `systemctl` on PATH are tripwires that record a call and exit 99.

The throwaway home holds a filled ~/.codex/config.toml and ~/.codex/rules, which every run MUST
leave byte for byte (S4). The classes that run a program skip as root, since a program that left
the seam could then change the host.

A case that a plant MUST fail names it in a comment of its body, as `(plant cxNN-<name>)`.
"""

import fcntl
import os
import re
import shlex
import shutil
import signal
import stat
import subprocess
import tempfile
import time
import tomllib
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
BOX = os.path.normpath(os.path.join(HERE, os.pardir))
SYSTEM = os.path.join(BOX, "system")
SETTINGS = os.path.join(SYSTEM, "codex-config.toml")
PROGRAM_NAME = "agentspace-codex-settings"
PROGRAM = os.path.join(SYSTEM, PROGRAM_NAME)
SCRIPT = os.environ.get("AGENTSPACE_INSTALL_SH", os.path.join(SYSTEM, "install.sh"))
TOOLS_SCRIPT = os.path.join(SYSTEM, "agentspace-tools")
SEAM = "AGENTSPACE_CODEX_ROOT"

AS_ROOT = os.geteuid() == 0
SYSTEM_PATH = "/usr/bin:/bin"

MARK = "agentspace-codex-settings-marker"
MARK_LINE = (
    "# agentspace-codex-settings-marker: installed by agentspace-operator sync; a change "
    "made here is lost at the next sync."
)

# The settings, whole (the contract, "The settings file").
EXPECTED_SETTINGS = {
    "project_doc_max_bytes": 262144,
    "default_permissions": "agentspace",
    "permissions": {
        "agentspace": {
            "extends": ":workspace",
            "network": {"enabled": True},
            "filesystem": {
                "~/.cargo/registry": "write",
                "~/.cargo/git": "write",
                ":workspace_roots": {".git": "write"},
                "/var/lib/agentspace": {
                    ".": "write",
                    ".git": "write",
                    ".codex": "write",
                    ".agents": "write",
                    ".aws": "write",
                },
            },
        },
    },
}

# The files a case stages and finds there. Each is its own text, so a mix-up shows.
STAGED = (MARK_LINE + "\n# The staged settings.\nproject_doc_max_bytes = 2\n").encode()
OLDER = (MARK_LINE + "\n# The settings of an earlier sync.\nproject_doc_max_bytes = 1\n").encode()
FOREIGN = b'# Somebody\'s own settings.\nmodel = "x"\n'
LINE_TWO = ("# Somebody's own settings.\n" + MARK_LINE + "\n").encode()

# The states and reasons.
NO_MARK = "the settings file sent with this install has no mark"
NOT_OURS = "/etc/codex/config.toml is not agentspace's, so it was left as it is"
LEFT_ALONE = "left alone: /etc/codex/config.toml is not agentspace's"
SET_ASIDE = (
    "Codex does not start with them, so they are set aside as "
    "/etc/codex/config.toml.refused and Codex works in its usual mode"
)
FOREIGN_REFUSED = (
    "Codex does not start with them, and /etc/codex/config.toml.refused is not agentspace's, so they were not set aside"
)
REFUSED_NOT_OURS = (
    "/etc/codex/config.toml.refused is not agentspace's, so it was not put back as /etc/codex/config.toml"
)
NO_CODEX = "not checked: Codex is not on this host"
NEITHER = "not checked: Codex's sandbox does not start with or without them"
STILL_NO_CODEX = "still set aside: Codex is not on this host"
STILL_NEITHER = "still set aside: Codex's sandbox does not start with or without them"
NOT_INSTALLED = "not installed"
STILL_TRIED = "still set aside: tried once since this boot"
NO_LOCK_FILE = "/run/agentspace/codex-settings.lock could not be opened"
NO_WORK = "Codex could not be checked: no working folder could be made (mktemp exited %d)"
LOCKED = "another run held /run/agentspace/codex-settings.lock for 200 seconds"

# The two forms of the check, as the arguments Codex gets.
ARGS_P = ["sandbox", "-P", "agentspace", "--", "/bin/true"]
ARGS_NO_P = ["sandbox", "--", "/bin/true"]
# A call of Codex as the cases name it: its form, and whether config.toml was in place.
P_IN, NOP_IN, P_OUT, NOP_OUT = ("P", "in"), ("noP", "in"), ("P", "out"), ("noP", "out")

CODEX_SAYS = "CODEX-OWN-OUTPUT-4f1d"
FNM_BIN = os.path.join(".local", "share", "fnm", "aliases", "default", "bin")

RECORD = (
    'record() { { printf \'%%s\' "$1"; shift; for a in "$@"; do printf \'\\t%%s\' "$a"; done; '
    "printf '\\n'; } >> %s; }\n"
)


def read_bytes(path):
    with open(path, "rb") as fh:
        return fh.read()


def read_text(path):
    if not os.path.exists(path):
        return ""
    with open(path, encoding="utf-8", errors="replace") as fh:
        return fh.read()


def write(path, data, mode=None):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as fh:
        fh.write(data if isinstance(data, bytes) else data.encode())
    if mode is not None:
        os.chmod(path, mode)


def script(path, body, record_to=None):
    """A bash stand-in, its interpreter named by its full path."""
    head = "#!/bin/bash\n"
    if record_to is not None:
        head += RECORD % shlex.quote(record_to)
    write(path, head + body, 0o755)


class SettingsFile(unittest.TestCase):
    """box/system/codex-config.toml, installed as /etc/codex/config.toml."""

    def lines(self):
        return read_bytes(SETTINGS).decode("utf-8").split("\n")

    def test_line_1_is_the_mark_exactly(self):
        self.assertEqual(self.lines()[0], MARK_LINE)

    def test_the_values_are_the_contracts_whole(self):
        # (plants cx09-no-default-permissions, cx10-missing-protected-name)
        with open(SETTINGS, "rb") as fh:
            self.assertEqual(tomllib.load(fh), EXPECTED_SETTINGS)

    def test_a_comment_after_the_mark_says_why_and_the_mark_is_on_line_1_alone(self):
        rest = self.lines()[1:]
        self.assertTrue([line for line in rest if line.startswith("#")], "No comment after line 1")
        self.assertEqual([line for line in rest if MARK in line], [])


class Stands(unittest.TestCase):
    """A throwaway root and the stand-ins (see the module's docstring)."""

    def setUp(self):
        if AS_ROOT:
            self.skipTest("MUST NOT run as root: a program that left the seam would reach the host")
        self.root = tempfile.mkdtemp(prefix="codex-settings-test-")
        self.addCleanup(self.remove_tree)
        j = os.path.join
        self.croot = j(self.root, "croot")
        self.login = j(self.croot, "home", "ubuntu")
        self.codex_bin = j(self.login, FNM_BIN)
        self.codex = j(self.codex_bin, "codex")
        self.etc = j(self.croot, "etc", "codex")
        self.config = j(self.etc, "config.toml")
        self.refused = self.config + ".refused"
        self.lock = j(self.croot, "run", "agentspace", "codex-settings.lock")
        self.tried = j(self.croot, "run", "agentspace", "codex-settings-refused")
        self.stubs, self.tmp, self.cwd, self.home, self.state, self.system = (
            j(self.root, n) for n in ("stubs", "tmp", "cwd", "home", "state", "system")
        )
        for d in (self.croot, self.codex_bin, self.stubs, self.tmp, self.cwd, self.home, self.state, self.system):
            os.makedirs(d, exist_ok=True)
        self.calls_file = j(self.state, "calls")
        self.seen_file = j(self.state, "seen")
        self.staged = j(self.system, "codex-config.toml")
        write(self.staged, STAGED)
        self.answers()
        self.make_stubs()
        self.own = [j(self.login, ".codex", "config.toml"), j(self.login, ".codex", "rules", "default.rules")]
        write(self.own[0], b'model = "the-login-users-own"\n', 0o600)
        write(self.own[1], b"# The login user's own rule.\n", 0o600)
        self.own_before = self.own_now()

    def remove_tree(self):
        for folder, dirs, _ in os.walk(self.root):
            for name in dirs:
                path = os.path.join(folder, name)
                if not os.path.islink(path):
                    os.chmod(path, 0o755)
        shutil.rmtree(self.root, ignore_errors=True)

    def make_stubs(self):
        s = shlex.quote
        j = os.path.join
        script(
            j(self.stubs, "runuser"),
            'record runuser "$@"\n'
            'if [ "$1" != -u ] || [ "$2" != ubuntu ] || [ "$3" != -- ]; then record refused "$@"; exit 97; fi\n'
            "shift 3\n"
            'for a in "$@"; do\n'
            '  case $a in /home/ubuntu* | HOME=/home/ubuntu* | /etc/*) record refused "$a"; exit 97 ;; esac\n'
            "done\n"
            'exec "$@"\n',
            self.calls_file,
        )
        script(
            j(self.codex_bin, "timeout"),
            'record timeout "$@"\n'
            'if [ "$1" != -k ] || [ "$#" -lt 4 ]; then exit 125; fi\n'
            "shift 3\n"
            'form=noP; if [ "$3" = -P ]; then form=P; fi\n'
            "where=out; if [ -e %s ]; then where=in; fi\n"
            'code=0; "$@" || code=$?\n'
            "if [ -e %s-$form-$where ]; then code=124; fi\n"
            "exit $code\n" % (s(self.config), s(j(self.state, "times-out"))),
            self.calls_file,
        )
        script(
            self.codex,
            'form=noP; if [ "$2" = -P ]; then form=P; fi\n'
            "where=out; if [ -e %(config)s ]; then where=in; fi\n"
            'record codex "$form" "$where" "$@"\n'
            "{\n"
            "  printf 'pwd\\t%%s\\n' \"$PWD\"\n"
            "  printf 'home\\t%%s\\n' \"$HOME\"\n"
            "  printf 'path\\t%%s\\n' \"$PATH\"\n"
            "  printf 'stdin\\t%%s\\n' \"$(/usr/bin/readlink /proc/$$/fd/0)\"\n"
            "  for n in $(compgen -e); do printf 'name\\t%%s\\n' \"$n\"; done\n"
            "  if [ -d %(registry)s ] && [ -d %(git)s ]; then printf 'cargo\\tthere\\n'; fi\n"
            "} >> %(seen)s\n"
            "echo %(says)s; echo %(says)s >&2\n"
            "if [ -e %(writes)s-$form-$where ]; then /usr/bin/cp %(writes)s-$form-$where %(config)s; fi\n"
            "if [ -e %(refuses)s-$form-$where ]; then /usr/bin/cp %(refuses)s-$form-$where %(config)s.refused; fi\n"
            "if [ -e %(hold)s-$form-$where ]; then : > %(held)s; exec /usr/bin/sleep 60; fi\n"
            'exit "$(< %(exits)s-$form-$where)"\n'
            % {
                "config": s(self.config),
                "seen": s(self.seen_file),
                "says": CODEX_SAYS,
                "registry": s(j(self.login, ".cargo", "registry")),
                "git": s(j(self.login, ".cargo", "git")),
                "hold": s(j(self.state, "hold")),
                "held": s(j(self.state, "held")),
                "exits": s(j(self.state, "exit")),
                "writes": s(j(self.state, "writes")),
                "refuses": s(j(self.state, "refuses")),
            },
            self.calls_file,
        )
        script(
            j(self.stubs, "mv"),
            "from=${@: -2:1}; to=${@: -1}\n"
            "flag=%s-${from##*/}-to-${to##*/}\n"
            'if [ -e "$flag" ]; then echo "mv: the stand-in fails this rename" >&2; exit "$(< "$flag")"; fi\n'
            'exec /usr/bin/mv "$@"\n' % s(j(self.state, "mv")),
        )
        for name in ("codex", "sudo", "npm", "systemctl"):
            script(j(self.stubs, name), 'record tripwire %s "$@"\nexit 99\n' % name, self.calls_file)

    def answers(self, p_in=0, nop_in=0, p_out=1, nop_out=0):
        """What Codex exits with, by form and by whether config.toml is in place."""
        for key, code in (("P-in", p_in), ("noP-in", nop_in), ("P-out", p_out), ("noP-out", nop_out)):
            write(os.path.join(self.state, "exit-" + key), "%d\n" % code)

    def fail_mv(self, source, dest, code=7):
        write(os.path.join(self.state, "mv-%s-to-%s" % (source, dest)), "%d\n" % code)

    def environment(self, **more):
        env = {
            "PATH": self.stubs + ":" + SYSTEM_PATH,
            "HOME": self.home,
            "TMPDIR": self.tmp,
            "LC_ALL": "C",
            SEAM: self.croot,
            # Neither may reach Codex, whose environment is built from nothing.
            "CODEX_HOME": os.path.join(self.root, "elsewhere"),
            "PLANTED_VARIABLE": "1",
        }
        env.update(more)
        return env

    def check_nothing_real_is_reachable(self):
        path = self.stubs + ":" + SYSTEM_PATH
        for name in ("runuser", "codex", "sudo", "npm", "systemctl"):
            where = shutil.which(name, path=path)
            self.assertEqual(os.path.dirname(where or ""), self.stubs, "%s on PATH" % name)
        # The PATH the program gives Codex: its own folder first, then the system's.
        given = "%s:/usr/local/bin:/usr/bin:/bin" % self.codex_bin
        self.assertEqual(os.path.dirname(shutil.which("timeout", path=given) or ""), self.codex_bin)
        self.assertIsNone(shutil.which("codex", path="/usr/local/bin:/usr/bin:/bin"))

    def run_argv(self, argv, env):
        self.check_nothing_real_is_reachable()
        return subprocess.run(
            argv, env=env, cwd=self.cwd, input=b"", stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=120
        )

    # What a run left.

    def own_now(self):
        found = {}
        top = os.path.join(self.login, ".codex")
        for folder, dirs, files in os.walk(top):
            for name in dirs + files:
                path = os.path.join(folder, name)
                st = os.lstat(path)
                found[os.path.relpath(path, top)] = (
                    st.st_mode,
                    st.st_ino,
                    st.st_mtime_ns,
                    read_bytes(path) if stat.S_ISREG(st.st_mode) else None,
                )
        return found

    def etc_now(self):
        """Every entry of /etc/codex: a file's bytes and mode, a link's target, a folder."""
        found = {}
        if not os.path.isdir(self.etc):
            return found
        for name in sorted(os.listdir(self.etc)):
            path = os.path.join(self.etc, name)
            st = os.lstat(path)
            if stat.S_ISLNK(st.st_mode):
                found[name] = ("link", os.readlink(path))
            elif stat.S_ISDIR(st.st_mode):
                found[name] = ("folder", sorted(os.listdir(path)))
            else:
                found[name] = ("file", read_bytes(path), stat.S_IMODE(st.st_mode))
        return found

    def calls(self):
        return [line.split("\t") for line in read_text(self.calls_file).splitlines()]

    def codex_calls(self):
        return [(c[1], c[2]) for c in self.calls() if c[0] == "codex"]

    def seen(self, key):
        return [
            line.split("\t", 1)[1] for line in read_text(self.seen_file).splitlines() if line.split("\t", 1)[0] == key
        ]

    def forget(self):
        for path in (self.calls_file, self.seen_file):
            if os.path.exists(path):
                os.remove(path)

    def check_the_login_users_files(self):
        self.assertTrue(
            self.own_now() == self.own_before, "~/.codex changed: config.toml and rules MUST NOT be written"
        )

    def check_nothing_left_over(self):
        self.assertEqual([c for c in self.calls() if c[0] in ("refused", "tripwire")], [], "A refused or tripwire call")
        self.assertEqual(os.listdir(self.tmp), [], "A temporary folder was left")
        self.assertEqual(os.listdir(self.home), [], "The caller's HOME was written")
        self.assertEqual(os.listdir(self.cwd), [], "The working folder was written")
        self.assertEqual([n for n in self.etc_now() if n.endswith(".agentspace-new")], [])


def file_of(data, mode=0o644):
    return ("file", data, mode)


class ProgramBase(Stands):
    """Runs box/system/agentspace-codex-settings itself."""

    def setUp(self):
        super().setUp()
        self.assertTrue(os.path.isfile(PROGRAM), "No program at box/system/" + PROGRAM_NAME)

    def run_program(self, *args):
        r = self.run_argv(["/bin/bash", PROGRAM] + list(args), self.environment())
        return (r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace"))

    def says(self, args, code, line, calls):
        """Runs it: the login user's files untouched, one line on stdout, empty stderr, the
        calls of Codex in order, and nothing left over."""
        rc, out, err = self.run_program(*args)
        self.check_the_login_users_files()
        self.assertEqual((rc, out), (code, line + "\n"), "Exit status and the one line (stderr: %r)" % err[:600])
        self.assertEqual(err, "", "stderr")
        self.assertEqual(self.codex_calls(), calls, "The calls of Codex, in order")
        self.check_nothing_left_over()

    def install(self, code, line, calls):
        self.says(("install", self.staged), code, line, calls)

    def check(self, code, line, calls):
        self.says(("check",), code, line, calls)


class Usage(ProgramBase):
    def test_any_other_arguments_are_one_line_of_usage_and_exit_2(self):
        for args in ([], ["install"], ["check", "x"], ["install", self.staged, "x"], ["remove"], [""], ["--help"]):
            rc, out, err = self.run_program(*args)
            self.assertEqual((rc, out, len(err.splitlines())), (2, "", 1), "Arguments %r" % args)
            self.assertEqual(self.calls(), [], "Arguments %r" % args)
            self.assertEqual(self.etc_now(), {}, "Arguments %r" % args)
            self.check_the_login_users_files()


class Install(ProgramBase):
    def test_a_fresh_host_gets_the_file_and_both_forms_are_checked(self):
        # (plants cx11-user-config-written, cx17-codex-output-shown)
        self.install(0, "installed, checked", [P_IN, NOP_IN])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})
        self.assertEqual(stat.S_IMODE(os.stat(self.etc).st_mode), 0o755, "/etc/codex's mode")
        self.assertTrue(os.path.isfile(self.lock), "The lock file and its folder")

    def test_a_missing_etc_codex_is_made_0755_whatever_the_callers_umask(self):
        # Codex runs as ubuntu, so a folder of root's in any narrower mode hides the settings.
        # (plant cx20-callers-umask)
        r = self.run_argv(
            ["/bin/bash", "-c", 'umask 077; exec /bin/bash "$0" install "$1"', PROGRAM, self.staged], self.environment()
        )
        self.assertEqual((r.returncode, r.stdout), (0, b"installed, checked\n"))
        self.assertEqual(stat.S_IMODE(os.stat(self.etc).st_mode), 0o755, "/etc/codex's mode")
        self.assertEqual(stat.S_IMODE(os.stat(self.config).st_mode), 0o644, "The file's mode")

    def test_each_form_is_run_as_ubuntu_with_a_clean_environment_and_60_seconds(self):
        self.install(0, "installed, checked", [P_IN, NOP_IN])
        self.assertEqual([c[3:] for c in self.calls() if c[0] == "codex"], [ARGS_P, ARGS_NO_P], "Codex's arguments")
        self.assertEqual(
            [c[1:] for c in self.calls() if c[0] == "timeout"],
            [["-k", "5", "60", self.codex] + ARGS_P, ["-k", "5", "60", self.codex] + ARGS_NO_P],
        )
        path = "%s:/usr/local/bin:/usr/bin:/bin" % self.codex_bin
        self.assertEqual(
            [c[1:] for c in self.calls() if c[0] == "runuser" and self.codex in c],
            [
                [
                    "-u",
                    "ubuntu",
                    "--",
                    "env",
                    "-i",
                    "HOME=" + self.login,
                    "PATH=" + path,
                    "timeout",
                    "-k",
                    "5",
                    "60",
                    self.codex,
                ]
                + a
                for a in (ARGS_P, ARGS_NO_P)
            ],
        )
        self.assertEqual(self.seen("home"), [self.login] * 2, "HOME")
        self.assertEqual(self.seen("path"), [path] * 2, "PATH")
        self.assertEqual(self.seen("stdin"), ["/dev/null"] * 2, "stdin")
        # Names alone: bash itself adds PWD, SHLVL and _.
        self.assertEqual(
            sorted(set(self.seen("name")) - {"PWD", "SHLVL", "_", "OLDPWD"}),
            ["HOME", "PATH"],
            "The names in Codex's environment",
        )

    def test_codex_runs_in_a_folder_ubuntu_made_which_is_removed_the_same_way(self):
        self.install(0, "installed, checked", [P_IN, NOP_IN])
        folders = self.seen("pwd")
        self.assertEqual(len(set(folders)), 1, "One working folder for both forms")
        self.assertEqual(os.path.dirname(folders[0]), self.tmp, "A folder mktemp made")
        self.assertFalse(os.path.exists(folders[0]), "The working folder was left")
        runs = [c[4:] for c in self.calls() if c[0] == "runuser"]
        self.assertIn(["mktemp", "-d"], runs, "mktemp as ubuntu")
        removals = [r for r in runs if r and r[0] in ("rm", "rmdir") and r[-1] == folders[0]]
        self.assertEqual(len(removals), 1, "The folder's removal as ubuntu")

    def test_an_older_file_of_ours_is_replaced(self):
        write(self.config, OLDER, 0o644)
        self.install(0, "replaced, checked", [P_IN, NOP_IN])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_the_same_file_is_already_there_and_not_written(self):
        write(self.config, STAGED, 0o644)
        os.utime(self.config, (1000000000, 1000000000))
        before = os.stat(self.config)
        self.install(0, "already there, checked", [P_IN, NOP_IN])
        after = os.stat(self.config)
        self.assertEqual((after.st_ino, after.st_mtime_ns), (before.st_ino, before.st_mtime_ns))
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_the_same_bytes_in_another_mode_are_replaced(self):
        for mode in (0o600, 0o664, 0o755):
            write(self.config, STAGED, mode)
            self.forget()
            self.install(0, "replaced, checked", [P_IN, NOP_IN])
            self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)}, "Mode %o" % mode)

    def refused_outright(self, line):
        """A refusal before anything: nothing written, Codex not run."""
        before = self.etc_now()
        self.install(1, line, [])
        self.assertEqual(self.etc_now(), before, "/etc/codex changed")
        self.assertFalse(os.path.exists(os.path.join(self.login, ".cargo")), "~/.cargo was made")

    def test_a_staged_file_without_the_mark_is_refused(self):
        write(self.staged, FOREIGN)
        self.refused_outright(NO_MARK)

    def test_a_staged_file_with_the_mark_on_line_2_only_is_refused(self):
        # (plant cx02-mark-any-line)
        write(self.staged, LINE_TWO)
        self.refused_outright(NO_MARK)

    def test_a_foreign_file_is_left_as_it_is(self):
        # (plant cx04-foreign-overwritten)
        write(self.config, FOREIGN, 0o644)
        self.refused_outright(NOT_OURS)

    def test_an_empty_file_is_foreign(self):
        write(self.config, b"", 0o644)
        self.refused_outright(NOT_OURS)

    def test_a_first_line_that_only_names_agentspace_is_foreign(self):
        # (plant cx28-any-agentspace-is-the-mark)
        write(self.config, b"# My own settings for the agentspace-codex-settings host.\n", 0o644)
        self.refused_outright(NOT_OURS)

    def test_a_file_with_the_mark_on_line_2_only_is_foreign(self):
        # (plant cx02-mark-any-line)
        write(self.config, LINE_TWO, 0o644)
        self.refused_outright(NOT_OURS)

    def test_a_symlink_is_foreign_even_to_a_file_of_ours(self):
        # (plant cx05-symlink-followed)
        elsewhere = os.path.join(self.root, "linked.toml")
        write(elsewhere, OLDER)
        os.makedirs(self.etc)
        os.symlink(elsewhere, self.config)
        self.refused_outright(NOT_OURS)
        self.assertEqual(read_bytes(elsewhere), OLDER, "The link's target")

    def test_a_dangling_symlink_is_foreign(self):
        os.makedirs(self.etc)
        os.symlink(os.path.join(self.root, "nowhere"), self.config)
        self.refused_outright(NOT_OURS)
        self.assertFalse(os.path.exists(os.path.join(self.root, "nowhere")))

    def test_a_folder_at_the_path_is_foreign(self):
        os.makedirs(self.config)
        self.refused_outright(NOT_OURS)

    def test_a_folder_that_takes_no_new_file_could_not_be_written(self):
        os.makedirs(self.etc)
        os.chmod(self.etc, 0o500)
        rc, out, err = self.run_program("install", self.staged)
        self.assertEqual((rc, err), (1, ""))
        self.assertRegex(
            out,
            r"\A/etc/codex/config\.toml could not be written \(install exited "
            r"[1-9][0-9]*\)\n\Z",
        )
        self.assertEqual((self.etc_now(), self.codex_calls()), ({}, []))
        self.check_nothing_left_over()

    def test_a_rename_that_fails_leaves_the_old_file_and_no_new_one(self):
        write(self.config, OLDER, 0o644)
        self.fail_mv("config.toml.agentspace-new", "config.toml")
        self.install(1, "/etc/codex/config.toml could not be replaced (mv exited 7)", [])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(OLDER)})

    def test_cargos_two_folders_are_made_by_ubuntu_before_the_check(self):
        self.install(0, "installed, checked", [P_IN, NOP_IN])
        for name in ("registry", "git"):
            self.assertTrue(os.path.isdir(os.path.join(self.login, ".cargo", name)), name)
        self.assertEqual(self.seen("cargo"), ["there"] * 2, "Made before Codex runs")
        made = [a for c in self.calls() if c[0] == "runuser" and c[4:6] == ["mkdir", "-p"] for a in c[6:] if a != "--"]
        self.assertEqual(
            sorted(made), [os.path.join(self.login, ".cargo", "git"), os.path.join(self.login, ".cargo", "registry")]
        )

    def test_a_cargo_folder_already_there_keeps_its_mode_and_its_files(self):
        registry = os.path.join(self.login, ".cargo", "registry")
        write(os.path.join(registry, "kept"), b"kept\n")
        os.chmod(registry, 0o700)
        self.install(0, "installed, checked", [P_IN, NOP_IN])
        self.assertEqual(stat.S_IMODE(os.lstat(registry).st_mode), 0o700)
        self.assertEqual(os.listdir(registry), ["kept"])
        self.assertTrue(os.path.isdir(os.path.join(self.login, ".cargo", "git")))

    def test_with_no_working_folder_the_file_stays_and_is_not_checked(self):
        script(os.path.join(self.stubs, "mktemp"), "exit 3\n")
        self.answers(nop_in=1)
        self.install(1, NO_WORK % 3, [])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_cargo_folders_that_cannot_be_made_stop_nothing_and_are_not_reported(self):
        write(os.path.join(self.login, ".cargo"), b"A file in the way\n")
        self.install(0, "installed, checked", [P_IN, NOP_IN])

    def test_without_codex_the_file_is_installed_and_not_checked(self):
        os.remove(self.codex)
        write(self.refused, OLDER, 0o644)
        self.install(0, "installed, " + NO_CODEX, [])
        # Nothing moves: the set-aside file stays where it is.
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED), "config.toml.refused": file_of(OLDER)})

    def test_a_codex_that_is_not_executable_is_missing(self):
        os.chmod(self.codex, 0o644)
        write(self.config, OLDER, 0o644)
        self.install(0, "replaced, " + NO_CODEX, [])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})


class Judgement(ProgramBase):
    """install, when a form fails."""

    def set_aside(self, calls):
        self.install(1, SET_ASIDE, calls)
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(STAGED)})

    def test_the_form_with_no_profile_flag_failing_alone_sets_the_file_aside(self):
        # The found fault: `-P agentspace` passes on a file every other command of Codex fails on.
        # (plant cx01-no-bare-check)
        self.answers(nop_in=1)
        self.set_aside([P_IN, NOP_IN, NOP_OUT])

    def test_the_profile_form_failing_alone_sets_the_file_aside(self):
        # With no settings `-P agentspace` always exits 1, so it cannot judge the set-aside.
        # (plant cx03-set-aside-with-flag)
        self.answers(p_in=1)
        self.set_aside([P_IN, NOP_OUT])

    def test_a_timeout_is_a_failure(self):
        write(os.path.join(self.state, "times-out-noP-in"), b"")
        self.set_aside([P_IN, NOP_IN, NOP_OUT])

    def test_failing_with_and_without_them_leaves_everything_as_it_was(self):
        # (plant cx07-not-put-back)
        self.answers(p_in=1, nop_in=1, nop_out=1)
        self.install(0, "installed, " + NEITHER, [P_IN, NOP_OUT])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_the_users_own_broken_settings_are_not_blamed_on_agentspaces_file(self):
        # A ~/.codex/config.toml Codex cannot read fails every form, with our file or without it.
        write(self.own[0], b"this is [not toml\n", 0o600)
        self.own_before = self.own_now()
        self.answers(p_in=1, nop_in=1, p_out=1, nop_out=1)
        for args, verb in ((("install", self.staged), "installed"), (("check",), "in place")):
            self.forget()
            self.says(args, 0, verb + ", " + NEITHER, [P_IN, NOP_OUT])
            self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_failing_either_way_over_an_older_file_says_replaced(self):
        write(self.config, OLDER, 0o644)
        self.answers(p_in=1, nop_in=1, nop_out=1)
        self.install(0, "replaced, " + NEITHER, [P_IN, NOP_OUT])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_after_a_set_aside_the_next_good_install_brings_it_back(self):
        # (plant cx06-refused-kept)
        self.answers(nop_in=1)
        self.set_aside([P_IN, NOP_IN, NOP_OUT])
        self.answers()
        self.forget()
        self.install(0, "installed, checked", [P_IN, NOP_IN])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_an_older_set_aside_file_of_ours_is_overwritten_by_a_newer_one(self):
        write(self.refused, OLDER, 0o644)
        self.answers(nop_in=1)
        self.set_aside([P_IN, NOP_IN, NOP_OUT])

    def not_set_aside(self):
        """A foreign .refused in the way: nothing moves."""
        before = self.etc_now()
        self.answers(nop_in=1)
        self.install(1, FOREIGN_REFUSED, [P_IN, NOP_IN])
        after = self.etc_now()
        self.assertEqual(after.pop("config.toml"), file_of(STAGED))
        self.assertEqual(after, before, "The foreign .refused changed")

    def test_a_foreign_refused_file_is_never_overwritten(self):
        # (plant cx08-foreign-refused-overwritten)
        write(self.refused, FOREIGN, 0o644)
        self.not_set_aside()

    def test_a_refused_file_with_the_mark_on_line_2_only_is_foreign(self):
        write(self.refused, LINE_TWO, 0o644)
        self.not_set_aside()

    def test_a_refused_symlink_is_foreign(self):
        elsewhere = os.path.join(self.root, "linked.toml")
        write(elsewhere, OLDER)
        os.makedirs(self.etc)
        os.symlink(elsewhere, self.refused)
        self.not_set_aside()
        self.assertEqual(read_bytes(elsewhere), OLDER)

    def test_a_refused_folder_is_foreign(self):
        os.makedirs(self.refused)
        self.not_set_aside()

    def test_a_good_check_leaves_a_foreign_refused_file(self):
        write(self.refused, FOREIGN, 0o644)
        self.install(0, "installed, checked", [P_IN, NOP_IN])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED), "config.toml.refused": file_of(FOREIGN)})

    def test_a_set_aside_that_fails_says_so(self):
        self.answers(nop_in=1)
        self.fail_mv("config.toml", "config.toml.refused")
        self.install(1, "/etc/codex/config.toml could not be set aside (mv exited 7)", [P_IN, NOP_IN])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_a_put_back_that_fails_says_so(self):
        self.answers(p_in=1, nop_in=1, nop_out=1)
        self.fail_mv("config.toml.refused", "config.toml")
        self.install(1, "/etc/codex/config.toml could not be put back (mv exited 7)", [P_IN, NOP_OUT])
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(STAGED)})


class Check(ProgramBase):
    """`check`, run at each boot after Codex's update."""

    def test_a_file_of_ours_in_place_is_checked(self):
        write(self.config, OLDER, 0o644)
        write(self.refused, STAGED, 0o644)
        self.check(0, "in place, checked", [P_IN, NOP_IN])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(OLDER)})

    def test_check_makes_cargos_two_folders(self):
        self.check(0, NOT_INSTALLED, [])
        for name in ("registry", "git"):
            self.assertTrue(os.path.isdir(os.path.join(self.login, ".cargo", name)), name)

    def test_without_codex_a_file_in_place_is_not_checked(self):
        os.remove(self.codex)
        write(self.config, OLDER, 0o644)
        self.check(0, "in place, " + NO_CODEX, [])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(OLDER)})

    def test_failing_either_way_leaves_the_file_in_place(self):
        write(self.config, OLDER, 0o644)
        self.answers(p_in=1, nop_in=1, nop_out=1)
        self.check(0, "in place, " + NEITHER, [P_IN, NOP_OUT])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(OLDER)})

    def test_the_form_with_no_profile_flag_failing_alone_sets_the_file_aside(self):
        # (plant cx01-no-bare-check)
        write(self.config, OLDER, 0o644)
        self.answers(nop_in=1)
        self.check(1, SET_ASIDE, [P_IN, NOP_IN, NOP_OUT])
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(OLDER)})

    def left_alone(self):
        before = self.etc_now()
        self.check(0, LEFT_ALONE, [])
        self.assertEqual(self.etc_now(), before, "/etc/codex changed")

    def test_a_foreign_file_is_left_alone(self):
        write(self.config, FOREIGN, 0o644)
        write(self.refused, OLDER, 0o644)
        self.left_alone()

    def test_a_file_with_the_mark_on_line_2_only_is_left_alone(self):
        # (plant cx02-mark-any-line)
        write(self.config, LINE_TWO, 0o644)
        self.left_alone()

    def test_a_symlink_is_left_alone(self):
        # (plant cx05-symlink-followed)
        elsewhere = os.path.join(self.root, "linked.toml")
        write(elsewhere, OLDER)
        os.makedirs(self.etc)
        os.symlink(elsewhere, self.config)
        self.left_alone()

    def test_a_folder_is_left_alone(self):
        os.makedirs(self.config)
        self.left_alone()

    def test_a_set_aside_file_is_put_back_when_codex_takes_it_again(self):
        write(self.refused, OLDER, 0o644)
        self.check(0, "put back, checked", [P_IN, NOP_IN])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(OLDER)})

    def test_without_codex_a_set_aside_file_stays(self):
        os.remove(self.codex)
        write(self.refused, OLDER, 0o644)
        self.check(0, STILL_NO_CODEX, [])
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(OLDER)})

    def test_failing_either_way_a_set_aside_file_goes_back_to_where_it_was(self):
        write(self.refused, OLDER, 0o644)
        self.answers(p_in=1, nop_in=1, nop_out=1)
        self.check(0, STILL_NEITHER, [P_IN, NOP_OUT])
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(OLDER)})

    def test_a_set_aside_file_codex_still_refuses_is_set_aside_again(self):
        write(self.refused, OLDER, 0o644)
        self.answers(nop_in=1)
        self.check(1, SET_ASIDE, [P_IN, NOP_IN, NOP_OUT])
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(OLDER)})

    def test_with_no_working_folder_a_set_aside_file_is_not_moved(self):
        # (plant cx27-work-folder-after-put-back)
        script(os.path.join(self.stubs, "mktemp"), "exit 3\n")
        write(self.refused, OLDER, 0o644)
        self.check(1, NO_WORK % 3, [])
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(OLDER)})
        self.assertFalse(os.path.exists(self.tried), "A run that tried nothing made the stamp")

    def test_a_put_back_that_cannot_be_renamed_says_so(self):
        write(self.refused, OLDER, 0o644)
        self.fail_mv("config.toml.refused", "config.toml")
        self.check(1, "/etc/codex/config.toml could not be put back (mv exited 7)", [])
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(OLDER)})

    def test_with_neither_file_nothing_is_installed(self):
        self.check(0, NOT_INSTALLED, [])
        self.assertEqual(self.etc_now(), {})

    def test_a_foreign_refused_file_alone_counts_as_not_there(self):
        write(self.refused, FOREIGN, 0o644)
        self.check(0, NOT_INSTALLED, [])
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(FOREIGN)})


class ArrivesDuringARun(ProgramBase):
    """Somebody writes a config.toml or a config.toml.refused of their own during a run: it MUST be
    left where it is."""

    RUNS = (("install", 1, NOT_OURS), ("check", 0, LEFT_ALONE))

    def run_over(self, act, code, line, calls):
        write(self.config, STAGED, 0o644)
        self.forget()
        self.says((act, self.staged) if act == "install" else (act,), code, line, calls)

    def test_one_written_before_the_set_aside_is_not_moved(self):
        # (plant cx35-foreign-moved-aside)
        write(os.path.join(self.state, "writes-P-in"), FOREIGN)
        self.answers(p_in=1)
        for act, code, line in self.RUNS:
            self.run_over(act, code, line, [P_IN])
            self.assertEqual(self.etc_now(), {"config.toml": file_of(FOREIGN)}, act)

    def test_one_written_while_ours_is_aside_is_not_overwritten(self):
        # (plant cx36-foreign-overwritten-by-put-back)
        write(os.path.join(self.state, "writes-noP-out"), FOREIGN)
        self.answers(p_in=1, nop_in=1, nop_out=1)
        for act, code, line in self.RUNS:
            self.run_over(act, code, line, [P_IN, NOP_OUT])
            self.assertEqual(
                {n: e[:2] for n, e in self.etc_now().items()},
                {"config.toml": ("file", FOREIGN), "config.toml.refused": ("file", STAGED)},
                act,
            )

    def test_one_written_before_a_check_puts_ours_back_is_not_overwritten(self):
        # (plant cx37-foreign-overwritten-by-retry)
        write(self.refused, OLDER, 0o644)
        self.write_at("mktemp", self.config)
        self.check(0, LEFT_ALONE, [])
        self.assertEqual(
            {n: e[1] for n, e in self.etc_now().items()}, {"config.toml": FOREIGN, "config.toml.refused": OLDER}
        )

    def write_at(self, tool, path):
        """The stand-in for `tool` writes somebody's file at `path`, then runs the real one."""
        theirs = os.path.join(self.state, "theirs")
        write(theirs, FOREIGN)
        script(
            os.path.join(self.stubs, tool),
            '/usr/bin/cp %s %s\nexec /usr/bin/%s "$@"\n' % (shlex.quote(theirs), shlex.quote(path), tool),
        )

    def test_a_refused_file_written_while_ours_is_aside_is_not_put_in_place(self):
        # (plant cx42-foreign-refused-put-in-place)
        write(os.path.join(self.state, "refuses-noP-out"), FOREIGN)
        self.answers(p_in=1, nop_in=1, nop_out=1)
        for act in ("install", "check"):
            self.run_over(act, 1, REFUSED_NOT_OURS, [P_IN, NOP_OUT])
            self.assertEqual({n: e[1] for n, e in self.etc_now().items()}, {"config.toml.refused": FOREIGN}, act)
            os.remove(self.refused)

    def test_a_refused_file_written_before_a_retry_is_not_put_in_place(self):
        # (plant cx43-foreign-refused-retried)
        write(self.refused, OLDER, 0o644)
        self.write_at("mktemp", self.refused)
        self.check(0, NOT_INSTALLED, [])
        self.assertEqual({n: e[1] for n, e in self.etc_now().items()}, {"config.toml.refused": FOREIGN})

    def test_one_written_while_an_install_writes_is_not_overwritten(self):
        # (plant cx44-foreign-overwritten-by-install)
        write(self.config, OLDER, 0o644)
        self.write_at("install", self.config)
        self.install(1, NOT_OURS, [])
        self.assertEqual({n: e[1] for n, e in self.etc_now().items()}, {"config.toml": FOREIGN})


class OnceABoot(ProgramBase):
    """A check tries a set-aside file again once a boot: /run, and so the stamp, is empty at each."""

    def refuses(self):
        self.forget()
        self.check(1, SET_ASIDE, [P_IN, NOP_IN, NOP_OUT])
        self.assertTrue(os.path.isfile(self.tried), "No stamp after a refusal")
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(OLDER)})

    def moves_nothing(self):
        self.forget()
        self.check(0, STILL_TRIED, [])
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(OLDER)})

    def test_a_second_check_in_one_boot_tries_nothing_and_warns_no_more(self):
        # (plant cx21-no-stamp)
        write(self.refused, OLDER, 0o644)
        self.answers(nop_in=1)
        self.refuses()
        self.moves_nothing()
        os.remove(self.tried)
        self.refuses()

    def test_a_check_that_sets_a_file_in_place_aside_counts_as_this_boots_try(self):
        # (plant cx21-no-stamp)
        write(self.config, OLDER, 0o644)
        self.answers(nop_in=1)
        self.refuses()
        self.moves_nothing()

    def test_a_try_that_fails_either_way_counts_too(self):
        # (plant cx21-no-stamp)
        write(self.refused, OLDER, 0o644)
        self.answers(p_in=1, nop_in=1, nop_out=1)
        self.check(0, STILL_NEITHER, [P_IN, NOP_OUT])
        self.moves_nothing()

    def test_an_install_makes_no_stamp_and_heeds_none(self):
        # (plants cx22-install-stamps, cx38-good-install-keeps-the-stamp)
        self.answers(nop_in=1)
        self.install(1, SET_ASIDE, [P_IN, NOP_IN, NOP_OUT])
        self.assertFalse(os.path.exists(self.tried), "An install made the stamp")
        write(self.tried, b"")
        self.answers()
        self.forget()
        self.install(0, "installed, checked", [P_IN, NOP_IN])
        self.assertFalse(os.path.exists(self.tried), "A good install kept the stamp")

    def test_an_install_that_cannot_write_keeps_the_stamp_of_a_file_still_aside(self):
        # (plant cx39-failed-write-loses-the-stamp)
        write(self.refused, OLDER, 0o644)
        write(self.tried, b"")
        self.fail_mv("config.toml.agentspace-new", "config.toml")
        self.install(1, "/etc/codex/config.toml could not be replaced (mv exited 7)", [])
        self.moves_nothing()
        os.chmod(self.etc, 0o500)
        self.forget()
        rc, out, _ = self.run_program("install", self.staged)
        self.assertEqual((rc, "could not be written" in out), (1, True), out)
        os.chmod(self.etc, 0o755)
        self.moves_nothing()

    def test_an_install_that_ends_with_the_file_set_aside_keeps_this_boots_stamp(self):
        # (plant cx31-install-loses-the-stamp)
        write(self.tried, b"")
        self.answers(nop_in=1)
        self.install(1, SET_ASIDE, [P_IN, NOP_IN, NOP_OUT])
        self.assertTrue(os.path.isfile(self.tried), "The install lost this boot's stamp")
        self.forget()
        self.check(0, STILL_TRIED, [])

    def test_a_file_left_in_place_makes_no_stamp(self):
        # (plant cx32-stamp-when-left-in-place)
        write(self.config, OLDER, 0o644)
        self.answers(p_in=1, nop_in=1, nop_out=1)
        self.check(0, "in place, " + NEITHER, [P_IN, NOP_OUT])
        self.assertFalse(os.path.exists(self.tried), "A file left in place made the stamp")

    def test_a_file_in_place_is_checked_whatever_the_stamp(self):
        write(self.tried, b"")
        write(self.config, OLDER, 0o644)
        self.check(0, "in place, checked", [P_IN, NOP_IN])


class Killed(ProgramBase):
    """A run killed with SIGKILL while Codex runs under it: the next run recovers. The stand-in
    outlives the kill, as Codex would, so the next run also shows it does not keep the lock."""

    def kill_at(self, where, *args):
        hold, held = (os.path.join(self.state, n) for n in ("hold-" + where, "held"))
        write(hold, b"")
        self.check_nothing_real_is_reachable()
        run = subprocess.Popen(
            ["/bin/bash", PROGRAM] + list(args),
            env=self.environment(),
            cwd=self.cwd,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        # The session is this case's own, so its group holds only what this run started.
        self.addCleanup(self.end_group, run.pid)
        limit = time.monotonic() + 30
        while not os.path.exists(held):
            self.assertIsNone(run.poll(), "The run ended before the stand-in held")
            self.assertLess(time.monotonic(), limit, "The stand-in never held")
            time.sleep(0.02)
        os.kill(run.pid, signal.SIGKILL)
        run.wait(timeout=30)
        os.killpg(run.pid, 0)
        with open(self.lock) as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                self.fail("What Codex left behind keeps the lock after the run was killed")
        os.remove(hold)
        # A killed run leaves its working folder in /tmp.
        for name in os.listdir(self.tmp):
            shutil.rmtree(os.path.join(self.tmp, name))
        self.forget()
        self.assertFalse(os.path.exists(self.tried), "A killed run made or left the stamp")

    def end_group(self, group):
        try:
            os.killpg(group, signal.SIGKILL)
        except ProcessLookupError:
            pass

    def killed_while_aside(self):
        self.answers(nop_in=1)
        self.kill_at("noP-out", "install", self.staged)
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(STAGED)})
        self.answers()

    def test_the_next_check_puts_back_a_file_a_killed_run_left_aside(self):
        # (plants cx23-lock-kept-by-codex, cx24-check-never-retries)
        self.killed_while_aside()
        self.check(0, "put back, checked", [P_IN, NOP_IN])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_an_earlier_stamp_does_not_hide_a_file_a_killed_install_left_aside(self):
        # (plant cx30-stamp-outlives-a-kill)
        write(self.tried, b"")
        self.killed_while_aside()
        self.check(0, "put back, checked", [P_IN, NOP_IN])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_the_next_install_recovers_a_file_a_killed_run_left_aside(self):
        # (plant cx23-lock-kept-by-codex)
        self.killed_while_aside()
        self.install(0, "installed, checked", [P_IN, NOP_IN])
        self.assertEqual(self.etc_now(), {"config.toml": file_of(STAGED)})

    def test_a_check_killed_while_aside_is_no_try_of_this_boot(self):
        # (plant cx25-stamp-before-judging)
        write(self.refused, OLDER, 0o644)
        self.answers(nop_in=1)
        self.kill_at("noP-out", "check")
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(OLDER)})
        self.check(1, SET_ASIDE, [P_IN, NOP_IN, NOP_OUT])

    def test_an_earlier_stamp_does_not_hide_a_file_a_killed_check_set_aside(self):
        # (plant cx40-check-keeps-an-old-stamp)
        write(self.tried, b"")
        write(self.config, OLDER, 0o644)
        self.answers(nop_in=1)
        self.kill_at("noP-out", "check")
        self.answers()
        self.check(0, "put back, checked", [P_IN, NOP_IN])

    def test_a_put_back_file_a_killed_check_never_judged_is_judged_by_the_next(self):
        write(self.refused, OLDER, 0o644)
        self.answers(nop_in=1)
        self.kill_at("P-in", "check")
        self.assertEqual(self.etc_now(), {"config.toml": file_of(OLDER)})
        self.check(1, SET_ASIDE, [P_IN, NOP_IN, NOP_OUT])
        self.assertEqual(self.etc_now(), {"config.toml.refused": file_of(OLDER)})


class Lock(ProgramBase):
    def test_a_lock_file_that_cannot_be_opened_stops_the_run(self):
        os.makedirs(self.lock)
        write(self.config, OLDER, 0o644)
        for args in (("install", self.staged), ("check",)):
            self.says(args, 1, NO_LOCK_FILE, [])
            self.assertEqual(self.etc_now(), {"config.toml": file_of(OLDER)})

    def test_a_lock_not_got_in_200_seconds_stops_the_run_before_it_reads_anything(self):
        script(os.path.join(self.stubs, "flock"), 'record flock "$@"\nexit 1\n', self.calls_file)
        write(self.config, FOREIGN, 0o644)
        for args in (("install", self.staged), ("check",)):
            self.forget()
            self.says(args, 1, LOCKED, [])
            flocks = [c[1:] for c in self.calls() if c[0] == "flock"]
            self.assertEqual(len(flocks), 1, "One flock call")
            self.assertIn("-w", flocks[0])
            self.assertEqual(flocks[0][flocks[0].index("-w") + 1], "200")
            self.assertEqual([c for c in self.calls() if c[0] == "runuser"], [])
            self.assertEqual(self.etc_now(), {"config.toml": file_of(FOREIGN)})

    def test_a_run_waits_while_another_holds_the_lock(self):
        # (plant cx18-no-lock)
        os.makedirs(os.path.dirname(self.lock))
        with open(self.lock, "w") as held:
            fcntl.flock(held, fcntl.LOCK_EX)
            self.check_nothing_real_is_reachable()
            run = subprocess.Popen(
                ["/bin/bash", PROGRAM, "install", self.staged],
                env=self.environment(),
                cwd=self.cwd,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
            try:
                time.sleep(1.5)
                self.assertIsNone(run.poll(), "It did not wait for the lock")
                self.assertEqual((self.etc_now(), self.codex_calls()), ({}, []), "It acted without the lock")
                fcntl.flock(held, fcntl.LOCK_UN)
                out, err = run.communicate(timeout=60)
            finally:
                if run.poll() is None:
                    run.kill()
                    run.communicate()
        self.assertEqual((run.returncode, out, err), (0, b"installed, checked\n", b""))

    def two_runs(self, first_args, second_args, line):
        """The first is held in Codex, the lock its own, and the second waits until it is gone."""
        hold = os.path.join(self.state, "hold-P-in")
        write(hold, b"")
        self.check_nothing_real_is_reachable()

        def start(args):
            return subprocess.Popen(
                ["/bin/bash", PROGRAM] + list(args),
                env=self.environment(),
                cwd=self.cwd,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                start_new_session=True,
            )

        # Each session is this case's own, so its group holds only what that run started.
        def end(run):
            try:
                os.killpg(run.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            run.communicate()

        first = start(first_args)
        self.addCleanup(end, first)
        limit = time.monotonic() + 30
        while not os.path.exists(os.path.join(self.state, "held")):
            self.assertIsNone(first.poll(), "The run ended before the stand-in held")
            self.assertLess(time.monotonic(), limit, "The stand-in never held")
            time.sleep(0.02)
        os.remove(hold)
        self.forget()
        second = start(second_args)
        self.addCleanup(end, second)
        time.sleep(1.5)
        self.assertIsNone(second.poll(), "The second run did not wait for the first")
        self.assertEqual(self.calls(), [], "The second run acted beside the first")
        os.killpg(first.pid, signal.SIGKILL)
        out, err = second.communicate(timeout=60)
        self.assertEqual((second.returncode, out, err), (0, line.encode() + b"\n", b""))

    def test_a_check_waits_for_an_install(self):
        # A lock both could share would show here.
        # (plants cx18-no-lock, cx26-lock-shared)
        self.two_runs(("install", self.staged), ("check",), "in place, checked")

    def test_a_check_waits_for_a_check(self):
        # (plants cx18-no-lock, cx26-lock-shared)
        write(self.config, OLDER, 0o644)
        self.two_runs(("check",), ("check",), "in place, checked")

    def test_the_stamp_is_read_under_the_lock(self):
        # (plant cx41-stamp-read-before-the-lock)
        write(self.refused, OLDER, 0o644)
        os.makedirs(os.path.dirname(self.lock))
        with open(self.lock, "w") as held:
            fcntl.flock(held, fcntl.LOCK_EX)
            self.check_nothing_real_is_reachable()
            run = subprocess.Popen(
                ["/bin/bash", PROGRAM, "check"],
                env=self.environment(),
                cwd=self.cwd,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
            )
            try:
                time.sleep(1.5)
                write(self.tried, b"")
                fcntl.flock(held, fcntl.LOCK_UN)
                out, _ = run.communicate(timeout=60)
            finally:
                if run.poll() is None:
                    run.kill()
                    run.communicate()
        self.assertEqual((run.returncode, out), (0, STILL_TRIED.encode() + b"\n"))


# install.sh's step.

LINE = "Installed: Codex's settings in /etc/codex/config.toml (%s)"
WARNING = (
    "install.sh: warning: Codex's settings are not as pinned: %s; the host is usable, and the next sync tries again"
)


class StepBase(Stands):
    """install.sh under AGENTSPACE_INSTALL_ONLY=codex, from a folder that holds the script, the
    program and the shipped settings file, and no CA key."""

    def setUp(self):
        super().setUp()
        self.script = os.path.join(self.system, "install.sh")
        shutil.copyfile(SCRIPT, self.script)
        self.assertTrue(os.path.isfile(PROGRAM), "No program at box/system/" + PROGRAM_NAME)
        shutil.copyfile(PROGRAM, os.path.join(self.system, PROGRAM_NAME))
        shutil.copyfile(SETTINGS, self.staged)
        self.installed = os.path.join(self.croot, "usr", "local", "sbin", PROGRAM_NAME)
        self.warnings = os.path.join(self.root, "warnings", "install-warnings")

    def run_step(self):
        env = self.environment(AGENTSPACE_INSTALL_ONLY="codex", AGENTSPACE_INSTALL_WARNINGS=self.warnings)
        # Under umask 077, so a mode the step does not set shows.
        r = self.run_argv(["/bin/bash", "-c", 'umask 077; exec /bin/bash "$0"', self.script], env)
        return (r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace"))

    def installs(self, state):
        rc, out, err = self.run_step()
        self.check_the_login_users_files()
        self.assertEqual((out.splitlines(), err), ([LINE % state], ""))
        self.assertEqual(rc, 0, "The step's exit status")
        self.assertEqual(read_text(self.warnings), "", "The warnings file")
        self.check_nothing_left_over()

    def warns(self, reason):
        """One warning, on stderr and in the warnings file, no Installed line, and exit 0."""
        rc, out, err = self.run_step()
        self.check_the_login_users_files()
        self.assertEqual(rc, 0, "The step MUST NOT change install.sh's exit status")
        self.assertEqual(out, "", "stdout")
        lines = err.splitlines()
        self.assertEqual(len(lines), 1, "Lines on stderr: %r" % err[:600])
        self.assertRegex(lines[0], r"\A" + re.escape(WARNING).replace("%s", reason) + r"\Z")
        self.assertEqual(read_text(self.warnings), lines[0] + "\n", "The warnings file")
        self.check_nothing_left_over()

    def assert_program_as_staged(self):
        self.assertEqual(read_bytes(self.installed), read_bytes(os.path.join(self.system, PROGRAM_NAME)))
        self.assertEqual(stat.S_IMODE(os.lstat(self.installed).st_mode), 0o755, "Its mode")
        self.assertEqual(os.listdir(os.path.dirname(self.installed)), [PROGRAM_NAME])


class Step(StepBase):
    def test_a_fresh_host_gets_the_program_and_the_shipped_settings(self):
        self.installs("installed, checked")
        self.assert_program_as_staged()
        self.assertEqual(self.etc_now(), {"config.toml": file_of(read_bytes(SETTINGS))})
        self.assertEqual(self.codex_calls(), [P_IN, NOP_IN])

    def test_a_second_run_writes_nothing(self):
        self.installs("installed, checked")
        paths = (self.installed, self.config)
        for path in paths:
            os.utime(path, (1000000000, 1000000000))
        before = [(os.stat(p).st_ino, os.stat(p).st_mtime_ns) for p in paths]
        self.installs("already there, checked")
        self.assertEqual([(os.stat(p).st_ino, os.stat(p).st_mtime_ns) for p in paths], before)

    def test_another_program_or_mode_there_is_replaced_by_a_rename(self):
        self.installs("installed, checked")
        for older, mode in ((b"#!/bin/bash\nexit 1\n", 0o755), (None, 0o700), (None, 0o644)):
            if older is not None:
                write(self.installed, older)
            os.chmod(self.installed, mode)
            inode = os.stat(self.installed).st_ino
            self.installs("already there, checked")
            self.assert_program_as_staged()
            self.assertNotEqual(os.stat(self.installed).st_ino, inode, "Mode %o" % mode)

    def test_a_link_at_the_programs_path_is_replaced_by_the_program(self):
        # (plant cx33-program-link-kept)
        elsewhere = os.path.join(self.root, "linked-program")
        shutil.copyfile(PROGRAM, elsewhere)
        os.chmod(elsewhere, 0o755)
        os.makedirs(os.path.dirname(self.installed))
        os.symlink(elsewhere, self.installed)
        self.installs("installed, checked")
        self.assertFalse(os.path.islink(self.installed), "The link is still there")
        self.assert_program_as_staged()

    def test_the_programs_reason_is_the_one_warning(self):
        # (plants cx12-warning-not-in-file, cx13-step-fails-install)
        write(self.config, FOREIGN, 0o644)
        self.warns(re.escape(NOT_OURS))
        self.assertEqual(self.etc_now(), {"config.toml": file_of(FOREIGN)})

    def test_settings_set_aside_are_warned(self):
        self.answers(nop_in=1)
        self.warns(re.escape(SET_ASIDE))
        self.assertEqual(sorted(self.etc_now()), ["config.toml.refused"])

    def test_the_installed_program_is_run_with_the_settings_beside_the_script(self):
        args = os.path.join(self.state, "args")
        write(
            os.path.join(self.system, PROGRAM_NAME),
            "#!/bin/bash\nprintf '%%s\\n' \"$0\" \"$@\" > %s\necho 'a state'\n" % shlex.quote(args),
        )
        self.installs("a state")
        self.assertEqual(read_text(args).splitlines(), [self.installed, "install", self.staged])

    def test_a_codex_that_fails_either_way_is_no_warning(self):
        self.answers(p_in=1, nop_in=1, nop_out=1)
        self.installs("installed, " + NEITHER)

    def test_an_empty_reason_reads_the_exit_status(self):
        # (plant cx13-step-fails-install)
        write(os.path.join(self.system, PROGRAM_NAME), "#!/bin/bash\nexit 5\n")
        self.warns(re.escape(PROGRAM_NAME + " exited 5"))

    def test_a_program_that_cannot_be_written(self):
        folder = os.path.dirname(self.installed)
        os.makedirs(folder)
        os.chmod(folder, 0o500)
        self.warns(
            re.escape("/usr/local/sbin/%s could not be written (install exited " % PROGRAM_NAME) + r"[1-9][0-9]*\)"
        )
        self.assertEqual((self.etc_now(), self.codex_calls()), ({}, []))

    def test_a_program_that_cannot_be_replaced(self):
        os.makedirs(self.installed)
        self.warns(re.escape("/usr/local/sbin/%s could not be replaced (mv exited " % PROGRAM_NAME) + r"[1-9][0-9]*\)")
        self.assertEqual(os.listdir(self.installed), [], "Nothing moved into the folder there")
        self.assertEqual(os.listdir(os.path.dirname(self.installed)), [PROGRAM_NAME], "No .agentspace-new left")
        self.assertEqual((self.etc_now(), self.codex_calls()), ({}, []))


class StepText(unittest.TestCase):
    """install.sh's text, for what the seam cannot show: the host's own path."""

    def lines(self):
        with open(SCRIPT, encoding="utf-8") as fh:
            return fh.read().split("\n")

    def test_the_step_is_called_right_after_the_forwards_step_and_never_fails_the_install(self):
        lines = self.lines()
        self.assertEqual(lines.count("forwards_step"), 1, "One call on the host's path")
        after = [
            line for line in lines[lines.index("forwards_step") + 1 :] if line.strip() and not line.startswith("#")
        ]
        called = after[0]
        self.assertRegex(called, r"\Acodex[a-z_]*_step\Z")
        self.assertEqual(lines.count(called), 1, "One call of the step on the host's path")
        defined = [line for line in lines if line.startswith(called + "()")]
        self.assertEqual(len(defined), 1, "The step's definition")
        self.assertRegex(defined[0], r"\A%s\(\) \{ [a-z_]+ \|\| true; \}\Z" % called)

    def test_the_header_names_the_seam_and_the_step(self):
        header = "\n".join(self.lines()).split("\nset -euo pipefail\n")[0]
        flat = " ".join(header.replace("#", " ").split())
        self.assertIn(SEAM, flat)
        self.assertIn("box/tests", flat)

    def test_no_other_file_sync_installs_or_runs_names_the_seam(self):
        paths = [
            os.path.join(SYSTEM, n) for n in sorted(os.listdir(SYSTEM)) if n not in ("install.sh", PROGRAM_NAME)
        ] + [os.path.join(BOX, "bootstrap.sh")]
        read = [os.path.basename(p) for p in paths]
        for name in ("agentspace-tools", "codex-config.toml", "bootstrap.sh"):
            self.assertIn(name, read)
        self.assertEqual([os.path.basename(p) for p in paths if SEAM in read_text(p)], [])


# agentspace-tools.

CHECK_CALL = ["sudo", "-n", "/usr/local/sbin/agentspace-codex-settings", "check"]
NPM_UPDATE = ["npm", "install", "-g", "@openai/codex@latest"]
TOOLS_LINE = "Tools: Node v24.0.0, npm 10.0.0, codex-cli 0.180.0, uv 0.9.0"
SAFE_TOOLS = ("bash", "awk", "tail", "grep", "sort", "cat", "head", "env")


class Tools(unittest.TestCase):
    """agentspace-tools with a throwaway HOME. PATH is the stand-ins and links to the few real
    tools it needs, so no real sudo, npm or codex is on it."""

    def setUp(self):
        if AS_ROOT:
            self.skipTest("MUST NOT run as root")
        self.root = tempfile.mkdtemp(prefix="codex-tools-test-")
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.stubs, self.safe, self.home, self.tmp = (
            os.path.join(self.root, n) for n in ("stubs", "safe", "home", "tmp")
        )
        for d in (
            self.stubs,
            self.safe,
            self.home,
            self.tmp,
            os.path.join(self.home, ".local", "share", "fnm"),
            os.path.join(self.home, ".local", "bin"),
        ):
            os.makedirs(d, exist_ok=True)
        for name in SAFE_TOOLS:
            os.symlink(shutil.which(name, path=SYSTEM_PATH), os.path.join(self.safe, name))
        self.calls_file = os.path.join(self.root, "calls")
        self.stub("fnm", '[ "$1" != ls-remote ] || echo v24.0.0\n')
        self.stub("node", "echo v24.0.0\n")
        self.stub("npm", '[ "$1" != --version ] || echo 10.0.0\n')
        self.stub("uv", '[ "$1" != --version ] || echo "uv 0.9.0"\n')
        self.stub("codex", 'echo "codex-cli 0.180.0"\n')
        self.sudo(0, "in place, checked")

    def stub(self, name, body):
        script(os.path.join(self.stubs, name), 'record %s "$@"\n%sexit 0\n' % (name, body), self.calls_file)

    def sudo(self, code, line):
        says = "printf '%%s\\n' %s\n" % shlex.quote(line) if line else ""
        script(os.path.join(self.stubs, "sudo"), 'record sudo "$@"\n%sexit %d\n' % (says, code), self.calls_file)

    def run_tools(self):
        path = self.stubs + ":" + self.safe
        for name in ("sudo", "npm", "codex", "fnm", "node", "uv"):
            self.assertEqual(os.path.dirname(shutil.which(name, path=path) or ""), self.stubs, name)
        env = {"PATH": path, "HOME": self.home, "TMPDIR": self.tmp, "LC_ALL": "C"}
        r = subprocess.run(
            [os.path.join(self.safe, "bash"), TOOLS_SCRIPT],
            env=env,
            cwd=self.home,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=60,
        )
        calls = [line.split("\t") for line in read_text(self.calls_file).splitlines()]
        return r.returncode, r.stdout.decode("utf-8", "replace").splitlines(), calls

    def settings_line(self, line):
        rc, out, calls = self.run_tools()
        updates = [i for i, c in enumerate(calls) if c[:4] == NPM_UPDATE]
        sudos = [i for i, c in enumerate(calls) if c[0] == "sudo"]
        self.assertEqual([calls[i] for i in sudos], [CHECK_CALL], "The one sudo call")
        self.assertEqual(len(updates), 1, "npm's update of Codex")
        self.assertLess(updates[0], sudos[0], "The check MUST come after npm's update")
        self.assertEqual(out[-2:], [line, TOOLS_LINE], "The last two lines")
        self.assertEqual(rc, 0, "The script's exit status")

    def test_a_state_is_printed_after_npms_update_and_before_the_tools_line(self):
        # (plant cx14-tools-before-npm)
        self.settings_line("Tools: Codex's settings: in place, checked")

    def test_a_reason_is_a_warning_and_the_script_goes_on(self):
        self.sudo(1, SET_ASIDE)
        self.settings_line("Tools: warning: Codex's settings are not as pinned: " + SET_ASIDE)

    def test_the_check_runs_when_npms_update_failed(self):
        # (plant cx29-npm-failure-skips-check)
        script(
            os.path.join(self.stubs, "npm"),
            'record npm "$@"\n[ "$1" != install ] || exit 1\n[ "$1" != --version ] || echo 10.0.0\nexit 0\n',
            self.calls_file,
        )
        self.settings_line("Tools: Codex's settings: in place, checked")

    def test_an_empty_reason_reads_the_exit_status(self):
        self.sudo(3, "")
        self.settings_line("Tools: warning: Codex's settings are not as pinned: agentspace-codex-settings exited 3")


if __name__ == "__main__":
    unittest.main()
