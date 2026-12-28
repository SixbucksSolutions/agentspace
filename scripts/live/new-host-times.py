# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
r"""Makes new hosts with the programs of a commit, or of two at the same moment, times them, and retires them (#0651, D244 B8
and B9, D245 P5). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing. docs/new-host-times.md is the guide.

On the laptop, by agentspace's keeper:
    uv run scripts\live\new-host-times.py relay --from <ssh-name>        until Ctrl+C
    uv run scripts\live\new-host-times.py here status | retire --all
On agentspace's EC2 host, by a dev lead or the architect:
    uv run scripts/live/new-host-times.py make --card 0647 --system arm --commit <new> --against <old>
    uv run scripts/live/new-host-times.py size | restart | update | script | times | status | retire ...

- The relay takes jobs from the spool on the EC2 host by the way of windows-fleet.py: its feed, its mask and its lanes. This
  program changes neither of the two files.
- It knows only the hosts that it made, by names of its own form, v<card>-<arm|amd|win|gpu>-<nn><letter>, in a file of its own.
  Any other name is refused. So no job can name a project that somebody works in.
- Each host has a home of its own on the laptop, with its own leases, hosts, projects and CA. No commit's program reads or
  writes the laptop's real ones, and the installed guard and keeper do not know these hosts. SO NOTHING BUT THIS PROGRAM ENDS
  THEM: it retires a host 4 hours after it was made, while it runs, and refuses every other work on it from then on.
- That home reaches the AWS sign-in by a link to the real folder. This program never deletes a home: it takes the links away,
  each as a link, and leaves the rest where it is.
- The ssh folder is the real one, since OpenSSH reads no other. The programs write there only files named for the project, and
  they leave `config` alone when it has agentspace's line, so the relay refuses to start without that line, and stops when the
  file changes.
- A build is of a commit that a branch of origin has, from GitHub's archive of it.

Exit 0: all done. 1: a host failed, each named. 2: refused before anything was done. 3: no answer in time.
"""

import argparse
import base64
import datetime
import hashlib
import importlib.util
import io
import json
import os
import pathlib
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
import uuid
import zipfile

HERE = pathlib.Path(__file__).resolve().parent


def beside(name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


sys.dont_write_bytecode = True
fleet, spool_of = beside("windows-fleet"), beside("windows-fleet-run")
spool_of.Refused = fleet.Refused  # One kind of refusal for both.
Refused, Trouble, say, clock, mask = fleet.Refused, fleet.Trouble, fleet.say, fleet.clock, fleet.mask
WINDOWS, END = os.name == "nt", ".exe" if os.name == "nt" else ""
SYSTEMS = {"arm": ("linux/arm64", "m"), "amd": ("linux/amd64", "m"), "win": ("windows/amd64", "xl"), "gpu": ("windows/amd64", "xl")}
NAME = re.compile(r"v[0-9]{4}-(arm|amd|win|gpu)-[0-9]{2}[a-z]")
SHA = re.compile(r"[0-9a-f]{40}")
SIZES = ("xs", "s", "m", "l", "xl", "2xl", "4xl")
REPOSITORY = "SixbucksSolutions/agentspace"
MOST_AGE = 4 * 3600
FREE = 200 * 10**9  # AGENTS.md, The laptop's disk.
READY_SECONDS = 45 * 60
# A test's seams alone.
ARCHIVE = os.environ.get("NEW_HOSTS_ARCHIVE") or f"https://github.com/{REPOSITORY}/archive/"
CARGO = os.environ.get("NEW_HOSTS_CARGO") or "cargo"
AWS = os.environ.get("NEW_HOSTS_AWS") or (r"C:\Program Files\Amazon\AWSCLIV2\aws.exe" if WINDOWS else "aws")
PAUSE = float(os.environ.get("NEW_HOSTS_PAUSE") or 1)
ROOM = int(os.environ.get("NEW_HOSTS_FREE") or FREE)

# A script goes over ssh's standard input and is run only when it came whole.
BASH = ("bash -c 'f=$(mktemp) || exit 97; cat > \"$f\"; if [ \"$(tail -c 10 \"$f\")\" != \"#fleet-end\" ]; then rm -f \"$f\"; "
        "echo \"The script came cut off, and nothing of it was run\"; exit 98; fi; "
        "bash \"$f\" < /dev/null; c=$?; rm -f \"$f\"; exit $c'")
# A bare host has Windows PowerShell 5.1 alone, which reads a file without a byte order mark in its own code page.
BOOT51 = r"""$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'
$u=New-Object Text.UTF8Encoding($false); try { [Console]::OutputEncoding=$u } catch { }
$t=(New-Object IO.StreamReader([Console]::OpenStandardInput(),$u)).ReadToEnd()
if (-not $t.EndsWith('#fleet-end')) { 'The script came cut off, and nothing of it was run'; exit 98 }
$f=[IO.Path]::GetTempPath() + [guid]::NewGuid().ToString('N') + '.ps1'
[IO.File]::WriteAllText($f,$t,(New-Object Text.UTF8Encoding($true))); $c=99
$ErrorActionPreference='Continue'
try { & "$PSHOME\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $f 2>&1 | ForEach-Object { [Console]::Out.WriteLine([string]$_) }; $c=$LASTEXITCODE } finally { [IO.File]::Delete($f) }
exit $c
"""
POWERSHELL51 = "powershell -NoProfile -NonInteractive -EncodedCommand " + base64.b64encode(BOOT51.encode("utf-16-le")).decode()


# ---- Links, and nothing else, are taken away from a home --------------------------------------------------------------

def is_link(path):
    """A symbolic link or a Windows junction, told from the folder it leads to without following it."""
    try:
        seen = os.lstat(path)
    except FileNotFoundError:
        return False
    return stat.S_ISLNK(seen.st_mode) or getattr(seen, "st_reparse_tag", 0) == getattr(stat, "IO_REPARSE_TAG_MOUNT_POINT", 0xA0000003)


def make_link(link, target):
    if os.path.lexists(link):
        raise Trouble("Its home has something at a link's place already")
    if WINDOWS:
        import _winapi
        _winapi.CreateJunction(str(target), str(link))
    else:
        os.symlink(target, link, target_is_directory=True)
    if not is_link(link):
        raise Trouble("A link to a real folder could not be told as one, so nothing more is done with its home")


def drop_link(link):
    """Takes the link itself away. What is there and is no link is never touched."""
    if not os.path.lexists(link):
        return
    if not is_link(link):
        raise Trouble("Something that is no link is at a link's place in its home, and was left alone")
    if WINDOWS:
        os.rmdir(link)  # RemoveDirectory on a junction removes the junction. It fails on a folder that holds anything.
    else:
        os.unlink(link)


def drop_tree(folder, inside):
    """Deletes a build's sources. It stops at a link of any kind, and at a folder that is not below `inside`."""
    folder, inside = pathlib.Path(folder), pathlib.Path(inside)
    if is_link(folder) or inside.resolve() not in folder.resolve().parents:
        raise Trouble("A build's sources are not where they should be, and were left alone")
    for root, folders, _ in os.walk(folder):
        if any(is_link(os.path.join(root, d)) for d in folders):
            raise Trouble("A build's sources hold a link to another folder, and were left alone")
    shutil.rmtree(folder)


# ---- The programs that are started ------------------------------------------------------------------------------------

def run(command, env=None, cwd=None, given=b"", seconds=120):
    """windows-fleet.py's run, with an environment and a folder. The output goes to files: a detached program would hold a pipe."""
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        process = subprocess.Popen([str(c) for c in command], stdin=subprocess.PIPE, stdout=out, stderr=err, env=env, cwd=cwd)
        fleet.running.add(process)
        try:
            process.communicate(given, timeout=seconds)
            code = process.returncode
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            code = None
        finally:
            fleet.running.discard(process)
        texts = []
        for f in (out, err):
            f.seek(0)
            texts.append(f.read().decode("utf-8", "replace"))
        return code, *texts


def ended(code):
    return "no end in time" if code is None else f"exit {code}"


def last_line(*texts):
    for text in texts:
        lines = [x.strip() for x in text.splitlines() if x.strip()]
        if lines:
            return mask(lines[-1])[:400]
    return "it said nothing"


# ---- The hosts' file --------------------------------------------------------------------------------------------------

def host_name(host):
    """The host's name as the operator writes it (docs/state.md, A host's platform and names)."""
    return host["project"] if host["platform"] == "linux/arm64" else f"{host['project']}.{host['platform'].replace('/', '-')}"


class Hosts:
    """What this program made, in <work>/hosts.json, and nothing else. `hosts` is what the relay of windows-fleet.py asks for."""

    def __init__(self, work, most=16, most_gpu=2):
        self.work, self.most, self.most_gpu = pathlib.Path(work).resolve(), most, most_gpu
        self.path, self.lock, self.busy = self.work / "hosts.json", threading.RLock(), {}
        self.work.mkdir(parents=True, exist_ok=True)

    def hosts(self):
        with self.lock:
            try:
                found = json.loads(fleet.text_of(self.path))["hosts"]
                for name, host in found.items():
                    if not NAME.fullmatch(name) or host["project"] != name or host["platform"] != SYSTEMS[host["system"]][0] \
                            or name.split("-")[1] != host["system"] or host["state"] not in ("making", "made", "retired") \
                            or not SHA.fullmatch(host["commit"]) or not isinstance(host["bare"], bool):
                        raise ValueError
                    datetime.datetime.fromisoformat(host["made"]).timestamp()
                return found
            except FileNotFoundError:
                return {}
            except (OSError, ValueError, KeyError, TypeError, AttributeError):
                raise Refused("The hosts' file is cut off, or names something that this program did not make")

    def write(self, hosts):
        part = self.path.with_name(f"hosts.json.{uuid.uuid4().hex[:8]}.part")
        with open(part, "w", encoding="utf-8") as f:
            json.dump({"hosts": hosts}, f, indent=1)
            f.flush()
            os.fsync(f.fileno())
        for left in range(50, -1, -1):
            try:
                return os.replace(part, self.path)
            except PermissionError:
                if not left:
                    raise
                time.sleep(0.1)

    def change(self, name, **what):
        with self.lock:
            hosts = self.hosts()
            hosts[name] |= what
            self.write(hosts)
            return hosts[name]

    def reserve(self, wanted):
        """Names for new hosts, `wanted` being (card, system, letter, commit, size, bare), all of them or none."""
        with self.lock:
            hosts = self.hosts()
            there = [h for h in hosts.values() if h["state"] != "retired"]
            gpus = sum(h["system"] == "gpu" for h in there) + sum(w[1] == "gpu" for w in wanted)
            if len(there) + len(wanted) > self.most or gpus > self.most_gpu:
                raise Refused(f"{len(there)} hosts are there, and at most {self.most} MAY be at a time, {self.most_gpu} of them with a GPU")
            numbers, names = {}, []
            for card, system, letter, commit, size, bare in wanted:
                if (card, system) not in numbers:
                    used = [int(n[-3:-1]) for n in hosts if n.startswith(f"v{card}-{system}-")]
                    numbers[card, system] = max(used, default=0) + 1
                    if numbers[card, system] > 99:
                        raise Refused(f"Card {card} has used all its numbers of {system}")
                name = f"v{card}-{system}-{numbers[card, system]:02d}{letter}"
                hosts[name] = {"project": name, "system": system, "platform": SYSTEMS[system][0], "commit": commit, "size": size,
                               "bare": bare, "state": "making", "made": datetime.datetime.now().astimezone().isoformat(timespec="seconds")}
                names.append(name)
            self.write(hosts)
            return names

    def take(self, name, what):
        """One work at a time on a host."""
        with self.lock:
            if name in self.busy:
                raise Refused(f"{name} is at work already: {self.busy[name]}")
            self.busy[name] = what

    def give(self, name):
        with self.lock:
            self.busy.pop(name, None)

    def one(self, name, old=False):
        host = self.hosts().get(name) if isinstance(name, str) else None
        if not host or host["state"] == "retired":
            raise Refused("This program made no such host, or has retired it")
        if not old and age(host) > MOST_AGE:
            raise Refused(f"{name} is older than 4 hours, so it can only be retired")
        return host


def age(host):
    return time.time() - datetime.datetime.fromisoformat(host["made"]).timestamp()


# ---- A build of a commit ----------------------------------------------------------------------------------------------

class Builds:
    def __init__(self, work):
        self.folder, self.lock = pathlib.Path(work).resolve() / "b", threading.Lock()

    def bin(self, sha):
        """The folder of the commit's programs, built when they are not there. One build at a time."""
        if not SHA.fullmatch(sha or ""):
            raise Refused("A commit is given whole, as 40 digits")
        there = self.folder / sha[:12]
        with self.lock:
            if (there / "whole").exists():
                return there / "bin"
            spool_of.commit(HERE.parents[1], sha)
            there.mkdir(parents=True, exist_ok=True)
            if shutil.disk_usage(there).free < ROOM:
                raise Refused(f"The disk has less than {ROOM // 10**9} GB free, so nothing is built (AGENTS.md)")
            for old in there.iterdir():
                drop_tree(old, self.folder) if old.is_dir() and not is_link(old) else old.unlink()
            began = time.monotonic()
            say(f"{clock()} {sha[:8]}: Its programs are being built")
            with urllib.request.urlopen(f"{ARCHIVE}{sha}.zip", timeout=300) as answer:
                archive = zipfile.ZipFile(io.BytesIO(answer.read()))
            archive.extractall(there / "s")
            tree = there / "s" / f"agentspace-{sha}"
            code, out, err = run([CARGO, "xtask", "dist", "--release"], cwd=tree, seconds=5400)
            if code != 0:
                raise Trouble(f"The build of {sha[:8]}: {ended(code)}: {last_line(err, out)}")
            shutil.copytree(tree / "target" / "dist", there / "bin")
            for program in ("agentspace", "agentspace-operator", "agentspace-ssh-proxy"):
                if not (there / "bin" / f"{program}{END}").is_file():
                    raise Trouble(f"The build of {sha[:8]} gave no {program}")
            (there / "whole").write_text(sha + "\n")
            try:
                drop_tree(there / "s", self.folder)
            except (OSError, Trouble) as e:  # Windows can hold a new file for a moment. The programs are whole all the same.
                say(f"{clock()} {sha[:8]}: Its sources are left there: {type(e).__name__}")
            say(f"{clock()} {sha[:8]}: Built in {time.monotonic() - began:.0f} s")
            return there / "bin"


# ---- One host ---------------------------------------------------------------------------------------------------------

def real_home():
    return pathlib.Path(os.path.expanduser("~"))


def has_include(config):
    """Whether the real ssh configuration has agentspace's line above its first block, so that no program writes the file."""
    try:
        lines = config.read_bytes().removeprefix(b"\xef\xbb\xbf").split(b"\n")
    except OSError:
        return False
    for line in (x.strip(b" \t\r") for x in lines):
        if re.fullmatch(rb"(?i:include)[ \t]+agentspace\.d/\*", line):
            return True
        if re.match(rb"(?i:host|match)([ \t=]|$)", line):
            return False
    return False


class Host:
    LINKS = (".aws", "go")  # The sign-in, and Go's module cache, which each run's build of the board's program reads.

    def __init__(self, hosts, builds, name):
        self.hosts, self.name, self.host = hosts, name, hosts.hosts()[name]
        self.home = hosts.work / "h" / name
        self.bin = builds.bin(self.host["commit"])
        self.platform, self.stack = self.host["platform"], host_name(self.host)
        self.ssh = real_home() / ".ssh"
        self.env = {k: v for k, v in os.environ.items() if not k.upper().startswith(("AGENTSPACE_", "NEW_HOSTS_", "WINDOWS_FLEET_"))}
        self.env |= {"USERPROFILE": str(self.home), "AGENTSPACE_SSH_DIR": str(self.ssh), "AWS_PAGER": ""}
        if not WINDOWS or "HOME" in self.env:
            self.env["HOME"] = str(self.home)

    # -- Its home

    def make_home(self):
        real = real_home()
        self.home.mkdir(parents=True)
        for link in self.LINKS:
            if (real / link).is_dir():
                make_link(self.home / link, real / link)
            elif link == ".aws":
                raise Trouble("The laptop has no AWS sign-in")
        for part in (".ssh/id_ed25519.pub", ".claude/CLAUDE.md", ".agentspace/regions.json", ".agentspace/stack-parameters.json"):
            (self.home / part).parent.mkdir(exist_ok=True)
            if (real / part).is_file():
                shutil.copyfile(real / part, self.home / part)
        self.operator("ca", seconds=120)
        self.lease_cli("project", "create", self.name, "--platform", self.platform, "--repository", f"SixbucksSolutions/{self.name}")

    # -- Its programs

    def operator(self, *args, seconds=300, env=None, words=None):
        code, out, err = run([self.bin / f"agentspace-operator{END}", *args], env=self.env | (env or {}), cwd=self.home, seconds=seconds)
        if code != 0:
            raise Trouble(f"{words or args[0]}: {ended(code)}: {last_line(err, out)}")
        return out + err

    def lease_cli(self, *args, seconds=300):
        words = " ".join(args[:2])
        code, out, err = run([self.bin / f"agentspace{END}", *args], env=self.env, cwd=self.home, seconds=seconds)
        try:
            if code == 0:
                return json.loads(out)
            why = json.loads(err.strip().splitlines()[-1])["error"]["message"]
        except (ValueError, KeyError, IndexError, TypeError):
            why = "the answer is no JSON document" if code == 0 else last_line(err, out)
        raise Trouble(f"{words}: {ended(code)}: {mask(why)}")

    def leases(self):
        found = self.lease_cli("lease", "list", "--project", self.name).get("leases")
        if not isinstance(found, list):
            raise Trouble("lease list: The answer has no leases in it")
        return found

    def release(self):
        for lease in self.leases():
            if lease["state"] in ("ready", "pending", "expired"):
                self.lease_cli("lease", "release", lease["id"])

    def state(self):
        said = self.operator("status", "-Host", self.name, "-Platform", self.platform, words="status")
        found = re.search(r"^State\s+(\S+)", said, re.M)
        return found[1] if found else "not known"

    def stopped(self):
        """Releases it and waits until AWS says that it has stopped, so that every timing begins at the same place."""
        began = time.monotonic()
        self.release()
        while (state := self.state()) != "stopped":
            if time.monotonic() - began > 15 * 60:
                raise Trouble(f"It is {state} 15 minutes after its release")
            time.sleep(5 * PAUSE)
        return round(time.monotonic() - began, 1)

    # -- Its log

    @property
    def log(self):
        return self.home / ".agentspace" / "hosts" / self.stack / "provision.log"

    def steps(self, skip=0):
        """The log's lines past the first `skip`, each with the seconds since the one before."""
        try:
            lines = fleet.text_of(self.log).split("\n")[:-1]
        except OSError:
            return []
        rows, before = [], None
        for line in lines[skip:]:
            m = re.match(r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ) (\S+) (\S+?);?(?: (.*))?$", line)
            if not m:
                continue
            at = datetime.datetime.strptime(m[1], "%Y-%m-%dT%H:%M:%SZ")
            row = {"at": m[1], "step": m[2], "outcome": m[3], "more": mask(m[4] or "")[:300],
                   "s": round((at - before).total_seconds()) if before else 0}
            part = re.match(r"name=(\S+) seconds=(\d+)", m[4] or "") if m[3] == "part" else None
            if part:  # Parts run beside each other, and all are told at the step's end, so each says its own seconds.
                row |= {"outcome": f"part {part[1]}", "s": int(part[2])}
            else:
                before = at
            rows.append(row)
        return rows

    def log_length(self):
        try:
            return len(fleet.text_of(self.log).split("\n")) - 1
        except OSError:
            return 0

    # -- Its timings

    def lease(self, size, gpu=""):
        """Seconds from `lease create` to `ready`, and from there to the first command that ssh answers."""
        skip = self.log_length()
        args = ["--project", self.name, "--platform", self.platform, "--size", size, "--ttl", "5h", "--wait"]
        began = time.monotonic()
        lease = self.lease_cli("lease", "create", *args, *(["--gpu", gpu] if gpu else []), seconds=READY_SECONDS)
        while lease.get("state") == "pending":
            if time.monotonic() - began > READY_SECONDS:
                raise Trouble("Its lease was not ready within 45 minutes")
            asked = time.monotonic()
            lease = self.lease_cli("lease", "get", lease["id"], "--wait", seconds=READY_SECONDS)
            time.sleep(max(0.0, 2 * PAUSE - (time.monotonic() - asked)))
        if lease.get("state") != "ready":
            why = "; ".join(str(r.get("message")) for r in lease.get("reasons") or [] if isinstance(r, dict))
            raise Trouble(f"Its lease is {lease.get('state')}. {mask(why)}".strip())
        ready = time.monotonic()
        code, out, err = self.ssh_run("exit 0", seconds=300)
        if code != 0:
            raise Trouble(f"ssh to a ready host: {ended(code)}: {last_line(err, out)}")
        answered = time.monotonic()
        for _ in range(60):  # The run writes its end a moment after the lease is ready.
            steps = self.steps(skip)
            if any(s["step"] == "run" and s["outcome"] in ("done", "failed") for s in steps):
                break
            time.sleep(PAUSE)
        return {"ready_s": round(ready - began, 1), "answer_s": round(answered - ready, 1), "steps": steps}

    def bare(self):
        """A host on which the template's first boot alone has run: a full run whose ssh and scp fail at once, so that it ends at
        its first copy, with the stack made, the machine answering and the operator's alias written."""
        no = self.home / ("no-ssh.cmd" if WINDOWS else "no-ssh")
        no.write_text("@exit /b 97\r\n" if WINDOWS else "#!/bin/sh\nexit 97\n", newline="")
        no.chmod(0o700)
        began = time.monotonic()
        try:
            self.operator("provision", "-Host", self.name, "-Platform", self.platform, seconds=READY_SECONDS,
                          env={"AGENTSPACE_SSH_CMD": str(no), "AGENTSPACE_SCP_CMD": str(no)})
            raise Trouble("Its run did not end at its first copy, so it is not bare")
        except Trouble:
            steps = self.steps()
            if not any(s["step"] == "start" and s["outcome"] == "done" for s in steps) or any(s["step"] in ("bootstrap", "record") for s in steps):
                raise
        return {"ready_s": round(time.monotonic() - began, 1), "answer_s": None, "steps": steps}

    def events(self):
        """What AWS did for its stack: the seconds since the first, the resource and its state. A look, so it fails nothing."""
        try:
            hosts = json.loads(fleet.text_of(self.home / ".agentspace" / "hosts.json"))["hosts"]
            stack, region = next((h["stack"], h.get("region", "us-east-2")) for h in hosts if h["project"] == self.name)
            code, out, _ = run([AWS, "cloudformation", "describe-stack-events", "--stack-name", stack, "--region", region,
                                "--output", "json"], env=self.env, cwd=self.home, seconds=120)
            found = [(datetime.datetime.fromisoformat(e["Timestamp"]), e["LogicalResourceId"], e["ResourceStatus"])
                     for e in json.loads(out)["StackEvents"]] if code == 0 else []
        except (OSError, ValueError, KeyError, TypeError, StopIteration):
            return []
        found.sort(key=lambda e: e[0])
        return [[round((at - found[0][0]).total_seconds()), "stack" if what == stack else mask(what), state] for at, what, state in found]

    # -- A command on it

    def ssh_run(self, command, given=b"", seconds=600):
        if self.host["bare"]:
            self.operator("status", "-Host", self.name, "-Platform", self.platform, words="status")  # Its certificate lasts an hour.
            alias = f"agentspace-host.{self.stack}"
        else:
            alias = f"host-001.{self.name}.project.agentspace"
        return run([fleet.SSH, *fleet.OPTIONS, alias, command], env=self.env, cwd=self.home, given=given, seconds=seconds)

    def script(self, text, seconds):
        way = BASH if self.platform.startswith("linux/") else POWERSHELL51 if self.host["bare"] else fleet.BOOTSTRAP
        code, out, err = self.ssh_run(way, given=text.rstrip() + b"\n#fleet-end", seconds=seconds)
        return code, out + ("\n[stderr]\n" + err if err.strip() else "")

    # -- Its end

    def retire(self):
        """Its stack with its disk, by its own operator, then the links of its home. A host that never got a record has no stack."""
        try:
            records = json.loads(fleet.text_of(self.home / ".agentspace" / "hosts.json"))["hosts"]
        except FileNotFoundError:
            records = []
        if any(r.get("project") == self.name for r in records):
            self.release()
            self.operator("retire", "-Host", self.name, "-Platform", self.platform, "-Confirm", self.stack, seconds=3600)
        for link in self.LINKS:
            drop_link(self.home / link)
        self.hosts.change(self.name, state="retired")


# ---- The jobs, on the laptop ------------------------------------------------------------------------------------------

class Work:
    """What the relay does for a job. Every member of a job is looked at before it is used, since the feed MAY hold anything."""

    def __init__(self, work, most=16, most_gpu=2):
        self.all, self.builds = Hosts(work, most, most_gpu), Builds(work)

    def each(self, names, work):
        """The work for each host at the same moment, and one document a host. A host's failure is in its own."""
        rows, gate = {}, threading.Barrier(len(names))

        def one(name):
            row, host = {}, self.all.hosts()[name]
            try:
                row = work(name, gate)
            except (Trouble, Refused) as e:
                row = {"error": str(e)}
            except threading.BrokenBarrierError:
                row = {"error": "Another host of its job failed before the start, so it was not started"}
            except Exception as e:
                row = {"error": f"{type(e).__name__} in the relay"}
            finally:
                if "error" in row:
                    gate.abort()
            host = self.all.hosts()[name]
            rows[name] = {"name": name, "system": host["platform"], "commit": host["commit"], "size": host["size"], "bare": host["bare"]} | row
            say(f"{clock()} {name}: {row.get('error') or 'Ready in %s s' % row['ready_s'] if 'ready_s' in row or 'error' in row else 'Done'}")
        threads = [threading.Thread(target=one, args=(n,), daemon=True) for n in names]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        return [rows[n] for n in names]

    def on(self, names, what, work, old=False):
        if not isinstance(names, list) or not names or len(set(map(str, names))) != len(names):
            raise Refused("The job names no hosts")
        for name in names:
            self.all.one(name, old)
        taken = []
        try:
            for name in names:
                self.all.take(name, what)
                taken.append(name)
            return self.each(names, work)
        finally:
            for name in taken:
                self.all.give(name)

    def make(self, job):
        card, systems, commits, size, bare = (job.get(k) for k in ("card", "systems", "commits", "size", "bare"))
        if not isinstance(card, str) or not re.fullmatch(r"[0-9]{4}", card):
            raise Refused("A card is four digits")
        if not isinstance(systems, list) or not systems or any(s not in SYSTEMS for s in systems) or len(set(systems)) != len(systems):
            raise Refused(f"A system is one of {', '.join(SYSTEMS)}")
        if not isinstance(commits, list) or not 1 <= len(commits) <= 12 or any(not isinstance(c, str) or not SHA.fullmatch(c) for c in commits):
            raise Refused("A commit is given whole, as 40 digits")
        if size not in (None, *SIZES):
            raise Refused(f"A size is one of {', '.join(SIZES)}")
        if bare and any(SYSTEMS[s][0] != "windows/amd64" for s in systems):
            raise Refused("A bare host is a Windows host")
        for commit in dict.fromkeys(commits):
            self.builds.bin(commit)  # Before any name is taken, so that a build that fails makes no host.
        letters = "abcdefghijkl"
        names = self.all.reserve([(card, s, letters[n], c, size or SYSTEMS[s][1], bool(bare)) for s in systems for n, c in enumerate(commits)])

        def work(name, gate):
            host = Host(self.all, self.builds, name)
            host.make_home()
            gate.wait(600)
            say(f"{clock()} {name}: Its lease is asked for" if not host.host["bare"] else f"{clock()} {name}: Its bare run starts")
            row = host.bare() if host.host["bare"] else host.lease(host.host["size"], "l4" if host.host["system"] == "gpu" else "")
            self.all.change(name, state="made")
            return row | {"events": host.events()}
        return self.on(names, "it is being made", work)

    def again(self, job, act):
        size, commit = job.get("size"), job.get("commit")
        if act == "size" and size not in SIZES:
            raise Refused(f"A size is one of {', '.join(SIZES)}")
        if act == "update":
            self.builds.bin(commit)

        def work(name, gate):
            host = Host(self.all, self.builds, name)
            if host.host["bare"]:
                raise Refused("A bare host has no lease")
            stop = host.stopped()
            if act == "size":
                self.all.change(name, size=size)
            if act == "update":
                self.all.change(name, commit=commit)
            host = Host(self.all, self.builds, name)
            gate.wait(1200)
            return {"stop_s": stop} | host.lease(host.host["size"], "l4" if host.host["system"] == "gpu" else "")
        return self.on(job.get("hosts"), act, work)

    def retire(self, names):
        return self.on(names, "it is being retired", lambda name, _: Host(self.all, self.builds, name).retire() or {}, old=True)

    def status(self):
        lines = []
        for name, host in sorted(self.all.hosts().items()):
            if host["state"] != "retired":
                old = age(host)
                lines.append(f"{name}  {host['commit'][:8]}  {host['size']:<4} {host['state']:<7} {int(old // 3600)}h {int(old % 3600 // 60):02}m  "
                             f"{'bare  ' if host['bare'] else ''}{self.all.busy.get(name, '')}{'  PAST 4 HOURS' if old > MOST_AGE else ''}".rstrip())
        return lines or ["No host is there"]

    def do(self, job):
        """The exit and the text of one job."""
        act = job.get("act")
        if act == "status":
            return 0, "\n".join(self.status()) + "\n"
        if act == "script":
            name = job.get("name")
            self.all.one(name)
            try:
                text = base64.b64decode(job["script"], validate=True)
                seconds = min(max(float(job.get("timeout", 600)), 1), 3 * 3600)
            except (KeyError, ValueError, TypeError):
                raise Refused("The job holds no script that can be read")
            code, said = Host(self.all, self.builds, name).script(text, seconds)
            return (-1, said + "\n[No end in time. The script MAY still run on the host]\n") if code is None else (code, said)
        if act == "make":
            rows = self.make(job)
        elif act in ("size", "restart", "update"):
            rows = self.again(job, act)
        elif act == "retire":
            rows = self.retire(job.get("hosts"))
        else:
            raise Refused("No such work")
        return int(any("error" in r for r in rows)), "NEW-HOSTS " + json.dumps({"act": act, "rows": rows}) + "\n"

    def old_ones(self):
        """Retires what is past its 4 hours. One that is at work goes when that work has ended."""
        for name, host in self.all.hosts().items():
            if host["state"] != "retired" and age(host) > MOST_AGE and name not in self.all.busy:
                say(f"{clock()} {name}: It is past 4 hours, and is retired now")
                try:
                    self.retire([name])
                except (Refused, Trouble) as e:
                    say(f"{clock()} {name}: NOT RETIRED. {e}")


class Relay(fleet.Relay):
    """windows-fleet.py's relay, with this program's jobs."""

    def __init__(self, work, source, command, config):
        super().__init__(work.all, source, command)
        self.jobs, self.config, self.was = work, config, hashlib.sha256(config.read_bytes()).digest()

    def do(self, job):
        try:
            if hashlib.sha256(self.config.read_bytes()).digest() != self.was and job.get("act") not in ("status", "retire"):
                return -2, "The laptop's ssh configuration has changed since the relay started, so it does no more work. Start it again\n"
            return self.jobs.do(job)
        except Refused as e:
            return 2, f"Refused: {e}.\n"


def relay(a):
    config = real_home() / ".ssh" / "config"
    if not has_include(config):
        raise Refused("The laptop's ssh configuration has no `Include agentspace.d/*` line at its top, so a program would write it")
    if a.source.startswith("-"):
        raise Refused("--from is an ssh name")
    work = Work(a.work, a.most, a.most_gpu)
    for name in work.all.hosts():
        if work.all.hosts()[name]["state"] == "making":
            say(f"{clock()} {name}: An earlier relay ended while it was made. Retire it")

    def watch():
        while True:
            time.sleep(60 * PAUSE)
            try:
                work.old_ones()
            except Exception as e:
                say(f"{clock()} The look for old hosts failed: {type(e).__name__}")
    threading.Thread(target=watch, daemon=True).start()
    return Relay(work, a.source, a.feed_command or f"python3 -I {a.ec2_script} feed", config).serve()


def here(a):
    work = Work(a.work)
    if a.what == "status":
        print("\n".join(work.status()))
        return 0
    names = [n for n, h in work.all.hosts().items() if h["state"] != "retired"] if a.all else a.hosts
    if not names:
        raise Refused("No host is named, and --all is not given")
    rows = work.retire(names)
    return int(any("error" in r for r in rows))


# ---- The EC2 side -----------------------------------------------------------------------------------------------------

def ask(spool, job, timeout):
    """One job, and its answer: the exit, or None when there was none, and the text."""
    name = f"{time.strftime('%H%M%S')}-{job['act']}-{uuid.uuid4().hex[:8]}"
    spool_of.put_json(spool / "jobs" / f"{name}.json", job | {"id": name, "host": job.get("name") or job["act"], "lane": name})
    began, taken, out = time.monotonic(), None, spool / "out" / f"{name}.json"
    while not out.exists():
        now = time.monotonic()
        if taken is None and not (spool / "jobs" / f"{name}.json").exists():
            taken = now
        if taken is None and now - began > spool_of.TAKEN_IN:
            try:
                (spool / "jobs" / f"{name}.json").unlink()
                return None, "The laptop's relay did not take this. Does it run?\n"
            except FileNotFoundError:
                continue
        if taken is not None and now - taken > timeout + 90:
            return None, "No answer came. It is not known whether this ran\n"
        time.sleep(0.2)
    code, text = json.loads(out.read_text())["exit"], out.with_suffix(".txt").read_text("utf-8", "replace")
    for left in ("taken/{}.json", "taken/{}.by", "out/{}.json", "out/{}.txt"):
        (spool / left.format(name)).unlink(missing_ok=True)
    return code, text


def seconds(value):
    return "" if value is None else f"{value:g}"


def table(rows):
    """The hosts side by side, a line a step. A step that comes again in one log is told again."""
    lines = [["Seconds"] + [f"{r['name']} ({r['commit'][:8]}, {r['size']})" for r in rows]]
    for words, key in (("Stop, before the start", "stop_s"), ("**`create` to `ready`**", "ready_s"), ("`ready` to the first ssh", "answer_s")):
        if any(r.get(key) is not None for r in rows):
            lines.append([words] + [seconds(r.get(key)) for r in rows])
    order, cells = [], {}
    for n, r in enumerate(rows):
        seen, place = {}, 0
        for step in r.get("steps") or []:
            key = f"{step['step']} {step['outcome']}"
            seen[key] = seen.get(key, 0) + 1
            key += f" ({seen[key]})" if seen[key] > 1 else ""
            if key in order:
                place = order.index(key) + 1
            else:
                order.insert(place, key)
                place += 1
            cells[key, n] = step["s"]
    lines += [[f"`{key}`"] + [seconds(cells.get((key, n))) for n in range(len(rows))] for key in order]
    text = ["| " + " | ".join(line) + " |" for line in lines]
    text.insert(1, "|" + "---|" * len(lines[0]))
    text += [f"{r['name']}: FAILED. {r['error']}" for r in rows if r.get("error")]
    return "\n".join(text)


def slower(rows):
    """A step of one host that took at least 10 seconds and a fifth more than the same step of the host it was made beside."""
    said = []
    for one in rows:
        for other in rows:
            if one["name"][:-1] != other["name"][:-1] or one is other:
                continue
            a, b = ({f"{s['step']} {s['outcome']}": s["s"] for s in r.get("steps") or []} for r in (one, other))
            said += [f"Slower: {one['name']}, `{k}`, {a[k]} s against {b[k]} s of {other['name']}" for k in a if k in b and a[k] >= max(b[k] + 10, 1.2 * b[k])]
    return said


def told(spool, text):
    """Keeps the answer's document and prints its table."""
    line = next((x for x in text.splitlines() if x.startswith("NEW-HOSTS ")), None)
    if not line:
        print(text.rstrip())
        return
    document = json.loads(line[len("NEW-HOSTS "):])
    rows = document["rows"]
    if document["act"] == "retire":
        print("\n".join(f"{r['name']}: {'NOT RETIRED. ' + r['error'] if r.get('error') else 'Retired'}" for r in rows))
        return
    for r in rows:
        spool_of.put_json(spool / "times" / f"{r['name']}.{document['act']}.{time.strftime('%Y%m%dT%H%M%S')}.json", r, indent=1)
    print("\n".join([table(rows), *slower(rows)]))


def ec2(a):
    if a.command == "feed":
        return spool_of.feed(spool_of.open_spool(a.spool))
    spool = spool_of.open_spool(a.spool)
    (spool / "times").mkdir(exist_ok=True)
    job, timeout = {"act": a.command}, 3 * 3600
    if a.command == "times":
        rows = [json.loads(p.read_text()) for name in a.hosts for p in sorted((spool / "times").glob(f"{name}.*.json"))]
        if not rows:
            raise Refused("No timing of these hosts is in the spool")
        print("\n".join([table(rows), *slower(rows)]))
        return 0
    if a.command == "make":
        commits = [spool_of.commit(a.repo, a.commit)] + ([spool_of.commit(a.repo, a.against)] if a.against else [])
        job |= {"card": a.card, "systems": a.system.split(","), "commits": commits * a.times, "size": a.size, "bare": a.bare}
    elif a.command == "script":
        job |= {"name": a.host, "script": base64.b64encode(sys.stdin.buffer.read()).decode(), "timeout": a.timeout}
        timeout = a.timeout
    elif a.command != "status":
        job |= {"hosts": a.hosts}
        job |= {"size": a.size} if a.command == "size" else {"commit": spool_of.commit(a.repo, a.commit)} if a.command == "update" else {}
    code, text = ask(spool, job, timeout)
    if a.command == "script":
        sys.stdout.write(text)
        return 3 if code is None else code if code >= 0 else 3 if code == -1 else 1
    told(spool, text)
    return 3 if code is None else 2 if code in (2, -2) else min(abs(code), 1)


# ---- The command line -------------------------------------------------------------------------------------------------

def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--spool", default="~/.new-hosts", metavar="DIR", help="on the EC2 host: where jobs and times lie")
    ap.add_argument("--repo", default=str(HERE.parents[1]), metavar="DIR", help="on the EC2 host: the checkout that knows the commits")
    commands = ap.add_subparsers(dest="command", required=True)

    def command(name, words, hosts=False):
        c = commands.add_parser(name, help=words, description=words)
        if hosts:
            c.add_argument("hosts", nargs="+", metavar="HOST")
        return c
    c = command("relay", "On the laptop: takes jobs until Ctrl+C")
    c.add_argument("--from", dest="source", required=True, metavar="SSH-NAME", help="agentspace's EC2 host")
    c.add_argument("--ec2-script", default="/data/d/agentspace/scripts/live/new-host-times.py", metavar="PATH")
    c.add_argument("--feed-command", metavar="TEXT", help="what is run there (default python3 -I <ec2-script> feed)")
    c.add_argument("--most", type=int, default=16, help="hosts at a time (default 16)")
    c.add_argument("--most-gpu", type=int, default=2, help="of them with a GPU (default 2)")
    w = command("here", "On the laptop: looks at the hosts, or retires them, with no relay running")
    w.add_argument("what", choices=("status", "retire"))
    w.add_argument("hosts", nargs="*", metavar="HOST")
    w.add_argument("--all", action="store_true")
    for x in (c, w):
        x.add_argument("--work", default=str(real_home() / "as-new-hosts"), metavar="DIR", help="this program's folder")
    c = command("make", "Makes hosts and times them; every host of one command starts at the same moment")
    c.add_argument("--card", required=True, help="the card they are for, four digits")
    c.add_argument("--system", required=True, help="arm, amd, win or gpu, or some with commas")
    c.add_argument("--commit", required=True, help="a pushed commit, whose programs make host a")
    c.add_argument("--against", help="another, or the same, whose programs make host b")
    c.add_argument("--times", type=int, choices=range(1, 7), default=1, help="so many of each at once")
    c.add_argument("--size", choices=SIZES)
    c.add_argument("--bare", action="store_true", help="Windows: the first boot alone, with nothing of agentspace on it")
    command("size", "Stops hosts, changes their size and times the start", hosts=True).add_argument("--size", choices=SIZES, required=True)
    command("restart", "Stops hosts and times the start", hosts=True)
    command("update", "Stops hosts and times their start with another commit's programs", hosts=True).add_argument("--commit", required=True)
    command("retire", "Destroys hosts with their disks", hosts=True)
    command("times", "Prints the kept timings of hosts, side by side", hosts=True)
    command("status", "One line a host")
    command("feed", "What the relay runs on the EC2 host")
    c = command("script", "Runs standard input on a host: bash on Linux, PowerShell on Windows, 5.1 on a bare one")
    c.add_argument("host", metavar="HOST")
    c.add_argument("--timeout", type=float, default=600)
    a = ap.parse_args()
    try:
        return relay(a) if a.command == "relay" else here(a) if a.command == "here" else ec2(a)
    except Refused as e:
        print(f"Refused: {e}.", file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        say("Ended by Ctrl+C. Hosts that were made are still there: `here status` names them, and `here retire --all` ends them")
        return 0 if a.command == "relay" else 1
    finally:
        for process in list(fleet.running):
            if process.poll() is None:
                process.terminate()


if __name__ == "__main__":
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    sys.exit(main())
