"""Every place where a run that changes the sshd files can be cut off, and what the next run finds (#0672).

A run of install.sh's sshd step, or of agentspace-sshd-restore, is ended before and after each program that it starts: by a
kill of the whole group, as a power cut or the end of an ssh session leaves it, and by a signal to one process or to the
group, which a program may answer. Then one of the two runs again. THE ONE RULE is held against each: the live files are one
whole set, never a mix, and the kept set is another.

Everything is in throwaway folders. The programs are wrapped by one that counts, and each run is a session of its own, so
that a kill reaches nothing else.
"""

import collections
import concurrent.futures
import os
import shutil
import signal
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SYSTEM = os.path.join(HERE, "..", "system")
PUB, CA, LOGINS = NAMES = ("agentspace_ca.pub", "50-agentspace-ca.conf", "51-agentspace-logins.conf")
SETTINGS = """permitrootlogin no
trustedusercakeys /etc/ssh/agentspace_ca.pub
clientalivecountmax 5
clientaliveinterval 15
logingracetime 30
persourcepenaltyexemptlist 127.0.0.1
acceptenv LANG
acceptenv AGENTSPACE_NO_PROOF
allowusers ubuntu
"""
# Counts the call, and ends the run at the asked one: b before it and a after it, by KILL to all of the run; p by TERM to the
# run's first process alone, g by TERM to its group, and t by TERM to the call's own parent, which is `timeout` for sshd and
# systemctl, all as the call begins. The run is a session of its own, whose
# number is its first process's, and `timeout` puts what it runs in a group of its own.
WRAP = """#!/bin/bash
d={d} name=${{0##*/}}
read -r n <$d/count; n=$((n + 1)); echo $n >$d/count
printf '%s %s\\n' "$name" "$*" >>$d/steps
read -r at <$d/at; read -r run <$d/run
if [ "$at" = "b$n" ]; then kill -KILL -- -$run; kill -KILL 0; fi
if [ "$at" = "p$n" ]; then kill -TERM $run; fi
if [ "$at" = "g$n" ]; then kill -TERM -- -$run; fi
if [ "$at" = "t$n" ]; then kill -TERM $PPID; fi
if [ -x "$d/stub/$name" ]; then "$d/stub/$name" "$@"; rc=$?; else "/usr/bin/$name" "$@"; rc=$?; fi
if [ "$at" = "a$n" ]; then kill -KILL -- -$run; kill -KILL 0; fi
exit $rc
"""
STUBS = {
    # A set with the word REFUSED in it is one that sshd does not take.
    "sshd": """root=$AGENTSPACE_SSHD_ROOT
if [ ! -d "$root/run/sshd" ]; then exit 255; fi
if [ "$1" = -T ]; then /usr/bin/cat $d/settings; exit 0; fi
if /usr/bin/grep -qs REFUSED "$root/etc/ssh/agentspace_ca.pub" "$root"/etc/ssh/sshd_config.d/*.conf; then exit 1; fi""",
    # What ssh.service runs with is what is live at its last reload.
    "systemctl": """root=$AGENTSPACE_SSHD_ROOT
case "$*" in
  *MainPID*) echo 4242 ;;
  *ExecStart*) echo '{ path=/usr/sbin/sshd ; argv[]=/usr/sbin/sshd -D $SSHD_OPTS ; ignore_errors=no }' ;;
  reload-or-restart*) /usr/bin/cat "$root/etc/ssh/agentspace_ca.pub" "$root"/etc/ssh/sshd_config.d/*.conf >$d/running 2>/dev/null ;;
esac
exit 0""",
    # A full disk: cp makes its target, or empties one that is there, and then finds no room. A link needs none, but the new
    # files lie on another disk.
    "cp": """if [ ! -e $d/full ]; then exec /usr/bin/cp "$@"; fi
: >"${@: -1}"; echo "cp: No space left on device" >&2; exit 1""",
    "ln": """if [ -e $d/full ] && [[ "${@: -2:1}" == */tmp/tmp.* ]]; then echo "ln: Invalid cross-device link" >&2; exit 1; fi
exec /usr/bin/ln "$@" """,
    # The first program after the step: it notes the signals that it was started without.
    "dpkg-query": "/usr/bin/grep SigIgn /proc/self/status >$d/unheard; exit 1",
    "apt-get": "exit 97",
}
WRAPPED = ("mv", "rm", "install", "sync", "mkdir", "mktemp", "cmp", "flock", "ssh-keygen", *STUBS)


class Host:
    """A throwaway host: its live files say `old`, its kept set `kept`, and the staged ones `new`."""

    key = ""

    def __init__(self, folder, old=NAMES, kept=None, staged="new", mark="", old_mark="", settings=SETTINGS):
        self.top = tempfile.mkdtemp(prefix="host-", dir=folder)
        self.root, self.d, self.bin, self.system = (os.path.join(self.top, n) for n in ("root", "d", "bin", "system"))
        self.state = self.root + "/var/lib/agentspace"
        self.kept, self.open = self.state + "/sshd-previous", self.state + "/sshd-open"
        folders = ("etc/ssh/sshd_config.d", "var/lib/agentspace", "run/sshd", "proc/4242", "usr/local/sbin")
        for p in (self.d + "/stub", self.bin, self.system, self.top + "/tmp", *(self.root + "/" + f for f in folders)):
            os.makedirs(p)
        for name, text in STUBS.items():
            self.write(self.d + "/stub/" + name, "#!/bin/bash\nd=" + self.d + "\n" + text + "\n", 0o755)
        for name in WRAPPED:
            self.write(self.bin + "/" + name, WRAP.format(d=self.d), 0o755)
        self.write(self.d + "/settings", settings)
        self.sets = []
        self.write(self.root + "/proc/4242/cmdline", "sshd: /usr/sbin/sshd -D [listener] 0 of 10-100 startups")
        for name in ("install.sh", "agentspace-sshd-restore"):
            shutil.copyfile(os.path.join(SYSTEM, name), self.system + "/" + name)
        self.restore = self.root + "/usr/local/sbin/agentspace-sshd-restore"
        shutil.copyfile(self.system + "/agentspace-sshd-restore", self.restore)
        os.chmod(self.restore, 0o755)
        self.stage("old", old_mark)
        for name in old:
            shutil.copyfile(self.system + "/" + name, self.live(name))
        self.stage(staged, mark)
        if kept is not None:
            os.mkdir(self.kept, 0o700)
            for name in kept:
                self.write(self.kept + "/" + name, (self.key + " " if name == PUB else "") + "kept " + name + "\n")
            self.write(self.kept + "/absent", "".join(n + "\n" for n in NAMES if n not in kept))

    def write(self, path, text, mode=0o644):
        with open(path, "w") as fh:
            fh.write(text)
        os.chmod(path, mode)

    def stage(self, word, mark=""):
        """Puts files that say the word where install.sh reads its own."""
        self.write(self.system + "/" + PUB, self.key + " " + word + "\n")
        for name in (CA, LOGINS):
            self.write(self.system + "/" + name, word + " " + name + " " + mark + "\n")

    def live(self, name):
        return self.root + "/etc/ssh/" + ("" if name == PUB else "sshd_config.d/") + name

    def run(self, what, at=""):
        """Runs `install` or `restore`, ended at the point `at`; its exit status."""
        self.write(self.d + "/count", "0\n")
        self.write(self.d + "/steps", "")
        self.write(self.d + "/at", at + "\n")
        program = self.system + "/install.sh" if what == "install" else self.restore
        r = subprocess.run(
            ["/bin/bash", "-c", 'echo $$ >"$1"; exec /bin/bash "$2"', "-", self.d + "/run", program],
            env={
                "PATH": self.bin + ":/usr/bin:/bin",
                "HOME": self.top,
                "TMPDIR": self.top + "/tmp",
                "LC_ALL": "C",
                "AGENTSPACE_SSHD_ROOT": self.root,
                "AGENTSPACE_INSTALL_ONLY": "sshd",
                "AGENTSPACE_INSTALL_WARNINGS": self.top + "/warnings",
            },
            cwd=self.top,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=60,
            start_new_session=True,
        )
        self.err = r.stderr
        return r.returncode

    def disk(self, full):
        """Fills the disk, or makes room on it."""
        if full:
            self.write(self.d + "/full", "")
        elif os.path.exists(self.d + "/full"):
            os.remove(self.d + "/full")

    def hold(self):
        """Notes each file of the sets that are there. It is held open, so that its bytes can be read after it is deleted."""
        for folder in (self.kept, self.open):
            for name in os.listdir(folder) if os.path.isdir(folder) else ():
                fh = open(folder + "/" + name, "rb")
                self.sets.append((fh, fh.read(), folder + "/" + name))

    def changed(self):
        """The files of the noted sets whose bytes are not the ones from before."""
        found = []
        for fh, data, path in self.sets:
            fh.seek(0)
            if fh.read() != data:
                found.append(path)
        return found

    def done(self):
        for fh, _, _ in self.sets:
            fh.close()
        shutil.rmtree(self.top, ignore_errors=True)

    def steps(self):
        with open(self.d + "/steps") as fh:
            return fh.read().splitlines()

    @staticmethod
    def word(path):
        """The word that a file says, or `-` when it is not there."""
        if not os.path.exists(path):
            return "-"
        with open(path) as fh:
            words = fh.read().split()
        found = [w for w in ("old", "kept", "newer", "new") if w in words]
        return found[0] if found else "cut"

    def files(self):
        return "/".join(self.word(self.live(n)) for n in NAMES)

    def kept_files(self):
        if not os.path.isdir(self.kept):
            return "none"
        with open(self.kept + "/absent") as fh:
            absent = fh.read().split()
        return "/".join("-" if n in absent else self.word(self.kept + "/" + n) for n in NAMES)

    def running(self):
        """The words that ssh.service runs with, or `none` when nothing reloaded it."""
        if not os.path.exists(self.d + "/running"):
            return "none"
        with open(self.d + "/running") as fh:
            words = fh.read().split()
        return "+".join(w for w in ("old", "kept", "newer", "new") if w in words)

    def left(self):
        """What a run left: an open change, or a file or folder on its way."""
        names = [f for f in os.listdir(self.state) if f != "sshd-previous"]
        for folder in (self.root + "/etc/ssh", self.root + "/etc/ssh/sshd_config.d"):
            names += [f for f in os.listdir(folder) if f not in (*NAMES, "sshd_config.d")]
        return ",".join(sorted(names)) or "nothing"


OLD, KEPT, NEW, NEWER = ("/".join([w] * 3) for w in ("old", "kept", "new", "newer"))
NO_LOGINS = "old/old/-"
KEPT_NO_LOGINS = "kept/kept/-"
OTHER_DROP_IN = SETTINGS.replace("allowusers ubuntu", "allowusers daemon")


class CutBase(unittest.TestCase):
    """Ends one run at every point, and looks at what the next ones leave."""

    @classmethod
    def setUpClass(cls):
        if os.geteuid() == 0:
            raise unittest.SkipTest("MUST NOT run as root: a step that left the seam would reach the real sshd files")
        cls.folder = tempfile.mkdtemp(prefix="sshd-cut-")
        cls.addClassCleanup(shutil.rmtree, cls.folder, ignore_errors=True)
        key = os.path.join(cls.folder, "key")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "test", "-f", key], check=True)
        with open(key + ".pub") as fh:
            Host.key = fh.read().strip()

    def every(
        self, first, then, allowed, kinds="ba", full=(False, False), if_open=None, left=("nothing",), cut=None, **host
    ):
        """Ends `first` at every point and runs each of `then`, `newer` and `old` being an install of files that say so. The
        live files, the kept set and the last exit status MUST be one of `allowed`, and nothing is left beside them. ssh.service runs with the files that are live, or was
        never reloaded. `if_open` is what is allowed when the first run left its change open, and `left` what may be left. `cut`
        ends an install before the first run, right after its call that holds that word. NO RUN CHANGES A BYTE OF A SET THAT IS THERE. `full` says whether the disk is full for the first run and
        for the next ones. `refused` in `then` is an install of files that sshd does not take."""
        whole = Host(self.folder, **host)
        self.addCleanup(whole.done)
        before = ""
        if cut:
            whole.run("install")
            before = "a%d" % next(i for i, step in enumerate(whole.steps(), 1) if cut in step)
            whole = Host(self.folder, **host)
            self.addCleanup(whole.done)
            whole.run("install", before)
        whole.disk(full[0])
        whole.run(first)
        points = [k + str(i + 1) for i in range(len(whole.steps())) for k in kinds]
        self.assertGreater(len(points), 20, "the run was seen")

        def one(at):
            h = Host(self.folder, **host)
            try:
                if cut:
                    h.run("install", before)
                h.hold()
                h.disk(full[0])
                h.run(first, at)
                here = if_open if if_open and os.path.exists(h.open) else allowed
                changed = h.changed()
                h.hold()
                h.disk(full[1])
                step = h.steps()[-1].replace(h.root, "")
                rc = 0
                for what in then:
                    if what in ("newer", "old"):
                        h.stage(what)
                    if what == "refused":
                        h.stage("newer", "REFUSED")
                    rc = h.run("restore" if what == "restore" else "install")
                    changed += h.changed()
                    h.hold()
                right = (h.files(), h.kept_files(), rc) in here and h.left() in left and not changed
                right = right and h.running() in ("none", h.files().split("/")[0])
                return right, (h.files(), h.kept_files(), rc, h.running(), h.left()), at + " " + step, h.err[-300:]
            finally:
                h.done()

        with concurrent.futures.ThreadPoolExecutor(8) as pool:
            got = list(pool.map(one, points))
        ends = dict(collections.Counter(g[1] for g in got))
        if os.environ.get("AGENTSPACE_CUT_SHOW"):
            print("\n%s then %s, %d points: %s" % (first, "+".join(then), len(got), ends))
        self.assertEqual([g[1:] for g in got if not g[0]], [], "of %d points; all ends: %s" % (len(got), ends))


class InstallCut(CutBase):
    """An install is killed, on a host with a kept set."""

    def test_then_a_restore(self):
        # Before the change is open, the restore goes back to the kept set; while it is, to the files from right before.
        self.every("install", ["restore"], {(OLD, KEPT, 0), (KEPT, KEPT, 0), (OLD, OLD, 0)}, kept=NAMES)

    def test_then_an_install(self):
        self.every("install", ["install"], {(NEW, OLD, 0)}, kept=NAMES)

    def test_then_an_install_of_newer_files(self):
        self.every("install", ["newer"], {(NEWER, OLD, 0), (NEWER, NEW, 0)}, kept=NAMES)

    def test_then_an_install_of_the_old_files(self):
        # ssh.service may run with the new files by then, so a run that finds nothing to change reloads it all the same.
        self.every("install", ["old"], {(OLD, KEPT, 0), (OLD, NEW, 0)}, kept=NAMES)

    def test_then_an_install_of_files_that_sshd_refuses(self):
        self.every("install", ["refused"], {(OLD, KEPT, 1), (NEW, OLD, 1)}, kept=NAMES)


class InstallCutWithAMissingFile(CutBase):
    """An install is killed on a host that never had one of the files, and has no kept set."""

    def test_then_a_restore(self):
        allowed = {(NO_LOGINS, "none", 1), (NO_LOGINS, "none", 0), (NO_LOGINS, NO_LOGINS, 0)}
        self.every("install", ["restore"], allowed, old=(PUB, CA))

    def test_then_an_install(self):
        self.every("install", ["install"], {(NEW, NO_LOGINS, 0)}, old=(PUB, CA))

    def test_then_an_install_of_newer_files_and_a_restore(self):
        allowed = {(NO_LOGINS, NO_LOGINS, 0), (NEW, NEW, 0)}
        self.every("install", ["newer", "restore"], allowed, old=(PUB, CA))


class RestoreCut(CutBase):
    """A restore is killed."""

    def test_then_an_install(self):
        # The files that a restore was replacing are the ones that somebody wanted to leave, so they are never kept.
        allowed = {(NEW, OLD, 0), (NEW, KEPT, 0)}
        self.every("restore", ["install"], allowed, if_open={(NEW, KEPT, 0)}, kept=NAMES)

    def test_then_a_restore(self):
        self.every("restore", ["restore"], {(KEPT, KEPT, 0)}, kept=NAMES)

    def test_with_a_file_that_the_kept_set_names_absent(self):
        self.every("restore", ["restore"], {(KEPT_NO_LOGINS, KEPT_NO_LOGINS, 0)}, kept=(PUB, CA))

    def test_with_a_file_that_the_kept_set_names_absent_then_an_install(self):
        allowed = {(NEW, OLD, 0), (NEW, KEPT_NO_LOGINS, 0)}
        self.every("restore", ["install"], allowed, if_open={(NEW, KEPT_NO_LOGINS, 0)}, kept=(PUB, CA))


class FailedChecksCut(CutBase):
    """An install whose files are refused, or whose check fails, is killed, its own way back among it."""

    def test_a_failed_check_then_an_install(self):
        self.every("install", ["install"], {(OLD, KEPT, 1)}, kept=NAMES, settings=OTHER_DROP_IN)

    def test_a_failed_check_then_a_restore(self):
        allowed = {(OLD, KEPT, 0), (KEPT, KEPT, 0)}
        self.every("install", ["restore"], allowed, kept=NAMES, settings=OTHER_DROP_IN)

    def test_new_files_that_sshd_refuses_then_a_restore(self):
        self.every("install", ["restore"], {(OLD, "none", 0), (OLD, "none", 1)}, mark="REFUSED")

    def test_old_files_that_sshd_refuses_are_never_kept(self):
        self.every("install", ["install"], {(NEW, KEPT, 0)}, kept=NAMES, old_mark="REFUSED")

    def test_old_files_that_sshd_refuses_then_a_restore(self):
        self.every("install", ["restore"], {(KEPT, KEPT, 0)}, kept=NAMES, old_mark="REFUSED")


class FullDisk(CutBase):
    """The disk has no room for the run that is killed, or for the next one, or for both: files are put in place by links."""

    def test_a_restore_then_a_restore_with_room(self):
        self.every("restore", ["restore"], {(KEPT, KEPT, 0)}, full=(True, False), kept=NAMES)

    def test_a_restore_then_an_install_with_room(self):
        allowed = {(NEW, OLD, 0), (NEW, KEPT, 0)}
        self.every("restore", ["install"], allowed, if_open={(NEW, KEPT, 0)}, full=(True, False), kept=NAMES)

    def test_a_restore_then_a_restore_on_a_full_disk(self):
        self.every("restore", ["restore"], {(KEPT, KEPT, 0)}, full=(False, True), kept=NAMES)

    def test_a_restore_and_the_next_one_on_a_full_disk(self):
        self.every("restore", ["restore"], {(KEPT, KEPT, 0)}, full=(True, True), kept=NAMES)

    def test_an_install_then_a_restore_on_a_full_disk(self):
        allowed = {(OLD, KEPT, 0), (KEPT, KEPT, 0), (OLD, OLD, 0)}
        self.every("install", ["restore"], allowed, full=(False, True), kept=NAMES)

    def test_an_install_on_a_full_disk_then_one_with_room(self):
        self.every("install", ["install"], {(NEW, OLD, 0)}, full=(True, False), kept=NAMES)

    def test_an_install_then_one_on_a_full_disk(self):
        # The new files lie on another disk, so none can be linked, and nothing is changed.
        allowed = {(OLD, KEPT, 1), (NEW, OLD, 1)}
        self.every("install", ["install"], allowed, full=(False, True), kept=NAMES)


class NoGoodFilesFromBefore(CutBase):
    """The files from before an install are ones that sshd refuses, and none are kept: new ones that it takes stay."""

    def test_then_a_restore(self):
        allowed = {(OLD, "none", 1), (NEW, "none", 1)}
        self.every("install", ["restore"], allowed, left=("nothing", "sshd-open"), old_mark="REFUSED")

    def test_whole_new_files_stay_until_the_next_install(self):
        whole = Host(self.folder, old_mark="REFUSED")
        self.addCleanup(whole.done)
        whole.run("install")
        reloaded = next(i for i, step in enumerate(whole.steps(), 1) if "reload-or-restart" in step)
        h = Host(self.folder, old_mark="REFUSED")
        self.addCleanup(h.done)
        h.run("install", "a%d" % reloaded)
        self.assertEqual((h.run("restore"), h.files(), h.running(), h.left()), (1, NEW, "new", "sshd-open"))
        self.assertIn("what that change put in place stays, and the next sync ends it", h.err)
        self.assertEqual((h.run("install"), h.files(), h.kept_files(), h.left()), (0, NEW, "none", "nothing"))

    def test_then_a_restore_and_an_install(self):
        self.every("install", ["restore", "install"], {(NEW, "none", 0)}, old_mark="REFUSED")


class CutTwice(CutBase):
    """An install is killed after its reload, and the next run too."""

    def test_two_installs_then_a_restore(self):
        # The files from right before are never passed over for the older kept set.
        allowed = {(OLD, KEPT, 0), (OLD, OLD, 0)}
        self.every("install", ["restore"], allowed, cut="reload-or-restart", kept=NAMES)

    def test_an_install_and_a_restore_then_a_restore(self):
        allowed = {(OLD, KEPT, 0), (KEPT, KEPT, 0)}
        self.every("restore", ["restore"], allowed, if_open={(OLD, KEPT, 0)}, cut="reload-or-restart", kept=NAMES)

    def test_an_install_and_a_restore_then_an_install(self):
        allowed = {(NEW, OLD, 0)}
        self.every("restore", ["install"], allowed, cut="reload-or-restart", kept=NAMES)


class Order(CutBase):
    """What a power cut needs, and no kill can show: a file is on the disk before a rename makes it count."""

    def steps_of(self, what):
        h = Host(self.folder, kept=NAMES)
        self.addCleanup(h.done)
        self.assertEqual(h.run(what), 0)
        return h, [s.replace(h.root, "") for s in h.steps()]

    def test_each_file_is_on_the_disk_before_it_counts(self):
        for what in ("install", "restore"):
            with self.subTest(what):
                _, steps = self.steps_of(what)
                copies = [i for i, s in enumerate(steps) if s.startswith("cp -pT ")]
                self.assertEqual(len(copies), 6, "three are saved, and three put in place")
                for i in copies:
                    self.assertEqual(steps[i + 1], "sync -d " + steps[i].split(" ")[3])
                state = "/var/lib/agentspace"
                opened = steps.index("mv -T %s/sshd-open.new %s/sshd-open" % (state, state))
                self.assertRegex(
                    steps[opened - 1],
                    r"^sync -d \S*/50-\S* \S*/51-\S* \S*/absent \S*/agentspace_ca\.pub .*/sshd-open\.new$",
                )
                self.assertEqual(steps[opened + 1], "sync -d " + state)
                live = steps.index("sync -d /etc/ssh /etc/ssh/sshd_config.d")
                self.assertGreater(live, max(i for i, s in enumerate(steps) if s.startswith("mv -fT /etc/ssh")))
                ends = [i for i, s in enumerate(steps) if s.startswith("mv -T %s/sshd-open %s" % (state, state))]
                self.assertEqual(len(ends), 1)
                self.assertGreater(ends[0], live)
                self.assertEqual(steps[ends[0] + 1], "sync -d " + state)

    def test_the_lock_names_the_run_and_the_signals_are_heard_again_after_the_step(self):
        h, _ = self.steps_of("install")
        with open(h.root + "/run/agentspace-sshd.lock") as lock, open(h.d + "/run") as run:
            self.assertEqual(lock.read(), run.read())
        with open(h.d + "/unheard") as fh:
            unheard = int(fh.read().split()[1], 16)
        for number in (signal.SIGHUP, signal.SIGINT, signal.SIGQUIT, signal.SIGTERM, signal.SIGTSTP):
            self.assertFalse(unheard >> (number - 1) & 1, number)


class Signalled(CutBase):
    """TERM comes to the first process of a run alone, or to its whole group. It ends the run before it changes anything, or
    the run goes on to its end: none is left half way."""

    def test_an_install_leaves_no_open_change(self):
        self.every("install", [], {(OLD, KEPT, 0), (NEW, OLD, 0)}, kinds="pg", kept=NAMES)

    def test_a_restore_leaves_no_open_change(self):
        self.every("restore", [], {(OLD, KEPT, 0), (KEPT, KEPT, 0)}, kinds="pg", kept=NAMES)

    def test_the_timeout_of_a_call_alone(self):
        # As at a shutdown. sshd is asked again, and a reload that ended so is a failed one.
        self.every("install", [], {(OLD, KEPT, 0), (NEW, OLD, 0)}, kinds="t", kept=NAMES)
        self.every("restore", [], {(OLD, KEPT, 0), (KEPT, KEPT, 0)}, kinds="t", kept=NAMES)
        whole = Host(self.folder, kept=NAMES)
        self.addCleanup(whole.done)
        whole.run("restore")
        h = Host(self.folder, kept=NAMES)
        self.addCleanup(h.done)
        self.assertEqual(h.run("restore", "t%d" % (whole.steps().index("sshd -t") + 1)), 0)
        self.assertEqual((h.files(), h.steps().count("sshd -t")), (KEPT, 2))

    def test_an_install_then_an_install(self):
        self.every("install", ["install"], {(NEW, OLD, 0)}, kinds="pg", kept=NAMES)

    def test_an_install_then_a_restore(self):
        allowed = {(OLD, KEPT, 0), (KEPT, KEPT, 0), (OLD, OLD, 0)}
        self.every("install", ["restore"], allowed, kinds="pg", kept=NAMES)

    def test_a_restore_then_a_restore(self):
        self.every("restore", ["restore"], {(KEPT, KEPT, 0)}, kinds="pg", kept=NAMES)


if __name__ == "__main__":
    unittest.main()
