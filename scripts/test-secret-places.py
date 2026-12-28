#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""The tests of the look for secrets on a new host, scripts/live/secret-places* (#0651).

  python3 -I scripts/test-secret-places.py                 Runs every test
  python3 -I scripts/test-secret-places.py <test> ...      Runs those tests, by name

RFC 2119 keywords; the capitals are load-bearing. Linux alone, on agentspace's EC2 host, with pwsh for the Windows
collector. Every collector run is over a made-up tree in a throwaway folder, under TMPDIR when that is not under /tmp,
else under the checkout's target folder: no test MAY run a collector over this machine's own folders. A stand-in takes
the place of new-host-times.py. Every secret here is made up as the test runs. A failure MUST NOT print one: a test
tells a name or a count.

SECRET_PLACES_PROGRAMS names another folder of the programs, to show that a test fails on a loosened copy.
"""

import getpass
import gzip
import importlib.util
import io
import json
import os
import random
import shlex
import shutil
import string
import subprocess
import sys
import tarfile
import tempfile
import unittest

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
LIVE = os.environ.get("SECRET_PLACES_PROGRAMS") or os.path.join(HERE, "live")
PYTHON = "/usr/bin/python3"
PWSH = shutil.which("pwsh")
ME = getpass.getuser()
CHUNK = 1 << 20
PROJECT, WINDOWS_PROJECT = "v0651-arm-01a", "v0651-win-01a"

# Every planted value's secret part, and every text that a run printed or wrote. tearDown searches the second for the first.
PLANTED = []


def made(length, alphabet=string.ascii_letters + string.digits):
    """A made-up secret part, with a digit in it, that no output may hold 8 characters of."""
    part = "".join(random.SystemRandom().choice(alphabet) for _ in range(length - 1)) + "7"
    PLANTED.append(part)
    return part


def shapes():
    """One made-up text of each shape, by a name. The prefixes are joined here so that no scanner takes this file."""
    upper = string.ascii_uppercase + string.digits
    header = "-----BEGIN " + "OPENSSH PRIVATE" + " KEY-----"
    return {
        "private-key": ("private-key", f"{header}\n{made(70)}\n{made(40)}\n-----END X-----\n"),
        "private-key in JSON": ("private-key", '{"k": "-----BEGIN ' + "RSA PRIVATE" + ' KEY-----\\n' + made(64) + '\\n"}\n'),
        "ssh-certificate": ("ssh-certificate", "ssh-ed25519-cert-" + "v01@openssh.com " + "AAAA" + made(160) + " x\n"),
        "github classic": ("github-token", "a " + "gh" + "p_" + made(36) + " b\n"),
        "github fine": ("github-token", "github" + "_pat_" + made(60) + "\n"),
        "anthropic": ("anthropic-key", "key " + "sk-" + "ant-api03-" + made(80) + "\n"),
        "openai": ("openai-key", "key " + "sk-" + "proj-" + made(48) + "\n"),
        "openai session": ("openai-key", "sess" + "-" + made(40) + "\n"),
        "aws key id": ("aws-key-id", "id " + "AK" + "IA" + made(16, upper) + " x\n"),
        "aws temporary key id": ("aws-key-id", "AS" + "IA" + made(16, upper) + "\n"),
        "tailscale": ("tailscale-key", "tsk" + "ey-auth-" + made(17) + "-" + made(24) + "\n"),
        "tailscale node": ("tailscale-node-key", "priv" + "key:" + made(64, "0123456789abcdef") + "\n"),
        "jwt": ("jwt", "t " + "ey" + "J" + made(20) + "." + "ey" + "J" + made(30) + "." + made(40) + "\n"),
        "slack": ("slack-token", "xo" + "xb-1234567890-" + made(24) + "\n"),
        "pypi": ("pypi-token", "py" + "pi-" + made(80) + "\n"),
        "npm": ("npm-token", "np" + "m_" + made(36) + "\n"),
        "authorization": ("authorization-header", "Authorization" + ": Bearer " + made(40) + "\n"),
        "url with a password": ("url-password", "see https://user:" + made(20) + "@host.example.test/x\n"),
        "env assignment": ("secret-assignment", "LOCALSWIM_" + "TOKEN=" + made(32) + "\n"),
        "exported assignment": ("secret-assignment", "export API" + "_KEY='" + made(32) + "'\n"),
        "json assignment": ("secret-assignment", '{"Secret' + 'AccessKey" : "' + made(40) + '"}\n'),
        "yaml assignment": ("secret-assignment", "hosts:\n    oauth_" + "token: " + made(32) + "\n"),
        "ini assignment": ("secret-assignment", "[x]\ndb_pass" + "word = " + made(14) + "\n"),
    }


# What is no secret: public keys, placeholders, settings, code that names a variable, and a shape with nothing in it.
HARMLESS = "\n".join((
    "TOKEN=$OTHER", "PASSWORD=${X}", "password: <your password>", "PasswordAuthentication no", "PermitRootLogin=no",
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPublicKeyIsNoSecretAtAll0000 someone", "sk-ssh-ed25519@openssh.com AAAA",
    "tskey-auth-", "-----BEGIN PRIVATE KEY-----", "-----BEGIN CERTIFICATE-----", "lock_passwd: True", "passwd: files",
    "GITHUB_TOKEN=*)", "GH_TOKEN=$gh_token", "export GH_TOKEN", "SECRET_FILE=/run/secrets/x/y", "token = self.token",
    "tokens = tokens[2:]", '"x-aws-ec2-metadata-token-ttl-seconds": "21600"', "# input_password = secret",
    "if line.startswith('LOCALSWIM_TOKEN=', [x]): y('z')", "Install: libsecret-1-0:arm64 (0.21, automatic)",
    "config-set_passwords: running config-set_passwords with frequency once-per-instance", "https://example.test/a:b@c",
    "Authorization: Bearer $TOKEN", "")) + "\n"


class Tree(unittest.TestCase):
    def setUp(self):
        base = os.environ.get("TMPDIR", "")
        if not base or os.path.abspath(base).startswith("/tmp"):
            base = os.path.join(REPO, "target", "secret-places-tests")
        os.makedirs(base, exist_ok=True)
        self.folder = tempfile.mkdtemp(dir=base)
        self.addCleanup(self.clear)
        self.home = self.path("home")
        os.makedirs(self.home)
        self.env = {"PATH": "/usr/bin:/bin", "HOME": self.home, "USERPROFILE": self.home, "LANG": "C.UTF-8",
                    "STANDIN": self.folder, "PYTHONDONTWRITEBYTECODE": "1"}
        self.said = []
        del PLANTED[:]

    def clear(self):
        for at, folders, files in os.walk(self.folder):
            for name in files:
                if not os.path.islink(os.path.join(at, name)):
                    os.chmod(os.path.join(at, name), 0o600)
        shutil.rmtree(self.folder)

    def tearDown(self):
        said = "\n".join(self.said)
        leaks = sum(any(part[i:i + 8] in said for i in range(len(part) - 7)) for part in PLANTED)
        self.assertEqual(leaks, 0, "Planted values of which a part appeared in an output or a document")

    # ---- Helpers ------------------------------------------------------------------------------------------------------

    def path(self, *parts):
        return os.path.join(self.folder, *parts)

    def put(self, name, content, mode=0o644, root="root"):
        at = self.path(root, name.lstrip("/"))
        os.makedirs(os.path.dirname(at), exist_ok=True)
        with open(at, "wb") as f:
            f.write(content.encode() if isinstance(content, str) else content)
        os.chmod(at, mode)
        return at

    def has(self, text, part):
        self.assertTrue(part in text, "Missing from the output: " + part)

    def lacks(self, text, part):
        self.assertFalse(part in text, "In the output, and should not be: " + part)

    def run_program(self, args, env=None, stdin=None):
        done = subprocess.run(args, capture_output=True, input=stdin, env=env or self.env, cwd=self.folder, timeout=170)
        out, err = done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace")
        self.said += [out, err]
        return done.returncode, out, err

    def keep(self, path):
        with open(path, encoding="utf-8") as f:
            text = f.read()
        self.said.append(text)
        return json.loads(text)

    def rules(self):
        with open(os.path.join(LIVE, "secret-places.json"), encoding="utf-8") as f:
            data = json.load(f)
        return json.dumps({"skip": [r for r in data["skip"] if "arm" in r["systems"]]})

    def collect(self, root="root", extra=()):
        """The Linux collector, over a made-up tree alone."""
        at = self.path(root)
        self.assertTrue(at.startswith(self.folder + os.sep), "A collector runs over a made-up tree alone")
        os.makedirs(os.path.join(at, "proc"), exist_ok=True)
        code, out, err = self.run_program([PYTHON, "-I", os.path.join(LIVE, "secret-places-linux.py"), "--root", at,
                                           "--rules", self.rules(), *extra])
        self.assertEqual((code, err), (0, ""), "The collector failed")
        self.assertEqual(len(out.splitlines()), 1, "The document is one line")
        self.assertTrue(out.startswith("SECRET-PLACES ") and out.isascii(), "The line's start, and ASCII")
        return json.loads(out[len("SECRET-PLACES "):])

    @staticmethod
    def found(doc):
        return {(f["kind"], f["place"]) for f in doc["finds"]}

    def judge(self, doc, places=None, project=PROJECT):
        at = self.path("doc.json")
        with open(at, "w", encoding="utf-8") as f:
            json.dump(dict(doc, project=project), f)
        args = [PYTHON, "-I", os.path.join(LIVE, "secret-places.py"), "judge", at]
        if places is not None:
            listed = self.path("places.json")
            with open(listed, "w", encoding="utf-8") as f:
                f.write(places if isinstance(places, str) else json.dumps(places))
            args += ["--places", listed]
        code, out, _ = self.run_program(args)
        return code, out

    def standin(self, **conf):
        """A program in new-host-times.py's place: it runs the script over the made-up tree, or gives a made-up answer."""
        with open(self.path("conf.json"), "w") as f:
            json.dump(conf, f)
        stubs = self.path("stubs")
        os.makedirs(stubs, exist_ok=True)
        self.put("sudo", "#!/bin/sh\nexit 97\n", 0o755, "stubs")
        self.put("standin.py", STANDIN.replace("@PWSH@", PWSH or "pwsh"), 0o755, "")
        self.env["SECRET_PLACES_TRANSPORT"] = self.path("standin.py")

    def look(self, project=PROJECT, out="out.json", extra=()):
        return self.run_program([PYTHON, "-I", os.path.join(LIVE, "secret-places.py"), "look", project, "--out",
                                 self.path(out), *extra])


STANDIN = r'''#!/usr/bin/python3 -I
import json, os, shlex, subprocess, sys
S = os.environ["STANDIN"]
with open(os.path.join(S, "conf.json")) as f:
    conf = json.load(f)
script = sys.stdin.buffer.read().decode()
with open(os.path.join(S, "asked.json"), "w") as f:
    json.dump({"args": sys.argv[1:], "bytes": len(script.encode())}, f)
if "answer" in conf:
    sys.stdout.write(conf["answer"] * conf.get("times", 1))
    sys.exit(conf.get("exit", 0))
root = os.path.join(S, conf["root"])
env = dict(os.environ, PATH=os.path.join(S, "stubs") + ":/usr/bin:/bin")
if script.startswith("#!/bin/bash"):
    mark = "exec sudo python3 -I - "
    if script.count(mark) != 1:
        sys.exit(96)  # Without its root the collector would read this machine.
    script = script.replace(mark, "exec /usr/bin/python3 -I - --root " + shlex.quote(root) + " ")
    done = subprocess.run(["/bin/bash", "-s"], input=script.encode(), capture_output=True, env=env)
else:
    at = os.path.join(S, "script.ps1")
    with open(at, "w") as f:
        f.write("$SecretPlacesRoot = '" + root + "'\n" + conf.get("prefix", "") + "\n" + script)
    done = subprocess.run(["@PWSH@", "-NoProfile", "-NonInteractive", "-File", at], capture_output=True, env=env)
sys.stdout.buffer.write(done.stdout)
sys.stderr.buffer.write(done.stderr)
sys.exit(done.returncode)
'''


def entry(place, kind, **more):
    return dict({"systems": ["arm"], "kind": kind, "place": place, "needed": False, "reason": "Made up for a test."}, **more)


def listed(*entries, skip=()):
    return {"skip": list(skip), "places": list(entries)}


def document(finds, system="linux", **more):
    sections = {"linux": ("packages", "walk", "git", "units", "processes", "journal"),
                "windows": ("walk", "git", "environment", "processes", "services", "tasks", "registry", "cmdkey")}
    doc = {"v": "1", "system": system, "files_read": "9", "count": str(len(finds)), "finds": finds, "unreadable": [],
           "notes": [], "sections": {name: "ok" for name in sections[system]}, "end": "end"}
    doc.update(more)
    return doc


def a_find(kind, place, owner="", mode="", group="", size="1"):
    return {"kind": kind, "place": place, "owner": owner, "group": group, "mode": mode, "size": size}


class Linux(Tree):
    def test_every_shape_is_found_where_no_list_has_it(self):
        planted = shapes()
        for n, (name, (kind, text)) in enumerate(planted.items()):
            self.put(f"/srv/planted/{n:02}", text)
        doc = self.collect()
        found = self.found(doc)
        code, out = self.judge(doc, listed())
        self.assertEqual(code, 1, "Planted secrets are faults")
        for n, (name, (kind, _)) in enumerate(planted.items()):
            with self.subTest(name):
                self.assertTrue((kind, f"/srv/planted/{n:02}") in found, "Not found: " + name)
                self.has(out, f"/srv/planted/{n:02}: {kind}, it is not on the list (owner {ME}, ")
        self.has(out.splitlines()[-1], "SECRETS OUT OF PLACE.")

    def test_what_is_no_secret_is_not_told(self):
        self.put("/etc/harmless.conf", HARMLESS)
        self.put("/etc/ssl/public.pem", "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n")
        self.put("/home/ubuntu/.ssh/id_ed25519.pub", "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIzz someone\n")
        doc = self.collect()
        self.assertEqual(sorted(self.found(doc)), [], "Harmless text was told")
        code, out = self.judge(doc, listed())
        self.assertEqual(code, 0, "Nothing amiss")
        self.has(out, "Verdict: no secret out of its place. 3 files read, 0 places on the list.")

    def test_agentspaces_own_files_hold_no_secret(self):
        for folder in ("box/system", "box/windows", "scripts/live"):
            for name in os.listdir(os.path.join(REPO, folder)):
                source = os.path.join(REPO, folder, name)
                wanted = not name.startswith(("mask", "windows-fleet", "compare-hosts", "scan"))
                if os.path.isfile(source) and wanted:
                    with open(source, "rb") as f:
                        self.put(f"/usr/local/src/{folder}/{name}", f.read())
        for one in ("box/bootstrap.sh", "infra/agentspace.yaml"):
            with open(os.path.join(REPO, one), "rb") as f:
                self.put("/usr/local/src/" + one, f.read())
        self.assertEqual(sorted(self.found(self.collect())), [], "agentspace's own files were told")

    def test_names_tell_a_file_whatever_it_holds(self):
        names = [".credentials.json", "auth.json", "bot.env", "hosts.yml", ".git-credentials", ".netrc", ".npmrc", ".pypirc",
                 "id_ed25519", "x.pem", "x.key", "id_ed25519-cert.pub", "credentials", ".aws/config", ".docker/config.json",
                 "leases.json"]
        for name in names:
            self.put("/home/ubuntu/n/" + name, "x\n")
        found = self.found(self.collect())
        for name in names:
            with self.subTest(name):
                self.assertTrue(("secret-file", "/home/ubuntu/n/" + name) in found, "Not told by its name: " + name)

    def test_a_secret_across_a_chunk_border_is_found(self):
        planted = shapes()
        for n, name in enumerate(("github classic", "private-key", "env assignment", "yaml assignment")):
            kind, text = planted[name]
            for i, back in enumerate((3, 20, 45)):
                pad = "a" * (CHUNK * (1 + i % 2) - back - 1) + "\n"
                self.put(f"/srv/border/{n}-{back}", pad + text + "z" * 100)
        found = self.found(self.collect())
        for n, name in enumerate(("github classic", "private-key", "env assignment", "yaml assignment")):
            for back in (3, 20, 45):
                with self.subTest(f"{name}, {back} bytes before a border"):
                    self.assertTrue((planted[name][0], f"/srv/border/{n}-{back}") in found, "Missed at a border: " + name)

    def test_wide_text_and_packed_files_are_read(self):
        planted = shapes()
        self.put("/var/log/wide.log", planted["github classic"][1].encode("utf-16"))
        self.put("/var/log/packed.1.gz", gzip.compress(planted["npm"][1].encode()))
        packed = io.BytesIO()
        with tarfile.open(fileobj=packed, mode="w:gz") as tar:
            body = planted["anthropic"][1].encode()
            info = tarfile.TarInfo("secret")
            info.size = len(body)
            tar.addfile(info, io.BytesIO(body))
        self.put("/home/ubuntu/setup.tar.gz", packed.getvalue())
        found = self.found(self.collect())
        for one in (("github-token", "/var/log/wide.log"), ("npm-token", "/var/log/packed.1.gz"),
                    ("anthropic-key", "/home/ubuntu/setup.tar.gz"), ("leftover", "/home/ubuntu/setup.tar.gz")):
            self.assertTrue(one in found, "Not found: " + " ".join(one))

    def test_processes_units_git_and_the_journal(self):
        planted = shapes()
        value = made(30)
        self.put("/proc/41/cmdline", b"/usr/bin/tool\0--token\0" + value.encode() + b"\0")
        self.put("/proc/41/environ", b"HOME=/x\0GH_TOKEN=" + made(30).encode() + b"\0EMPTY_SECRET=\0")
        self.put("/proc/42/cmdline", b"sshd: ubuntu@pts/0\0" + planted["github classic"][1].encode())
        self.put("/proc/42/environ", b"")
        self.put("/etc/systemd/system/x.service", f'[Service]\nEnvironment="API_TOKEN={made(30)}" LANG=C\n')
        self.put("/home/ubuntu/.gitconfig", "[credential]\n\thelper = store\n[http \"https://x.test/\"]\n"
                 f"\textraheader = Authorization: Basic {made(40)}\n")
        journal = self.path("journal.txt")
        with open(journal, "w") as f:
            f.write("a line\n" + planted["slack"][1])
        doc = self.collect(extra=("--journal", journal))
        found = self.found(doc)
        for one in (("secret-assignment", "Command line of tool"), ("environment-name", "Environment of tool, variable GH_TOKEN"),
                    ("github-token", "Command line of sshd"),
                    ("environment-name", "Unit /etc/systemd/system/x.service, variable API_TOKEN"),
                    ("git-credential-helper", "/home/ubuntu/.gitconfig"), ("git-extraheader", "/home/ubuntu/.gitconfig"),
                    ("authorization-header", "/home/ubuntu/.gitconfig"), ("slack-token", "Journal")):
            self.assertTrue(one in found, "Not found: " + " ".join(one))
        self.lacks(json.dumps(doc), "EMPTY_SECRET")

    def test_packages_and_tool_trees_are_passed_over(self):
        planted = shapes()["github classic"][1]
        self.put("/var/lib/dpkg/info/p.list", "/usr/share/doc/p/example\n/usr/share/p/changed\n/bin/p\n")
        self.put("/var/lib/dpkg/info/p.conffiles", "/usr/share/p/changed\n")
        for name in ("/usr/share/doc/p/example", "/usr/share/p/changed", "/usr/share/p/unowned", "/usr/bin/p",
                     "/home/ubuntu/.rustup/toolchains/t/x", "/usr/lib/node_modules/m/test.pem"):
            self.put(name, planted)
        os.makedirs(self.path("root/usr/bin"), exist_ok=True)
        os.symlink("/etc", self.path("root/srv-link"))
        os.mkfifo(self.path("root/var/pipe"))
        doc = self.collect()
        self.assertEqual(sorted(p for k, p in self.found(doc) if k == "github-token"),
                         ["/usr/share/p/changed", "/usr/share/p/unowned"], "The files that are read")
        self.assertTrue(any(n.startswith("Skipped by rule: ") for n in doc["notes"]), "A skipped tree is told")

    def test_a_large_file_and_one_that_cannot_be_read_are_told(self):
        self.put("/srv/large.pem", b"\0" * ((32 << 20) + 1))
        self.put("/etc/locked", "x\n", 0)
        self.put("/etc/read", "x\n")
        doc = self.collect()
        code, out = self.judge(doc, listed())
        self.has(out, "Note: Skipped for its size, past 32 MiB: /srv/large.pem")
        self.has(out, "Unreadable: /etc/locked")
        self.assertTrue(("secret-file", "/srv/large.pem") in self.found(doc), "A large file is still told by its name")
        self.assertEqual(code, 1, "The large file's name is a fault")

    def test_a_name_that_holds_a_secret_is_told_without_it(self):
        self.put("/tmp/agentspace-" + "gh" + "p_" + made(70) + ".tar", "x\n")
        self.put("/tmp/agentspace-API_" + "TOKEN=" + made(40), "x\n")
        found = self.found(self.collect())
        self.assertTrue(("leftover", "/tmp/agentspace-<value>.tar") in found, "The name, without the value")
        self.assertTrue(("leftover", "/tmp/agentspace-API_TOKEN=<value>") in found, "The name, without what it is given")

    def test_a_failed_part_is_not_judged(self):
        self.put("/etc/x", "x\n")
        doc = self.collect(extra=("--journal", self.path("there-is-none")))
        self.assertEqual(doc["sections"]["journal"], "failed FileNotFoundError", "The type's name alone")
        code, out = self.judge(doc, listed())
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "Not judged: A part of the look failed: journal (FileNotFoundError)")
        doc = self.collect(extra=("--deadline", "-1"))
        self.assertEqual(doc["sections"]["walk"], "failed TimeoutError", "Out of time")
        self.assertEqual(self.judge(doc, listed())[0], 2, "Not judged")


class Judge(Tree):
    def one(self, mode=0o600):
        self.put("/home/ubuntu/.config/localswim/bot.env", "LOCALSWIM_" + "TOKEN=" + made(32) + "\n", mode)
        return self.collect()

    def places(self, **more):
        more = dict({"owner": ME, "mode": "0600"}, **more)
        return listed(entry("^/home/ubuntu/\\.config/localswim/bot\\.env$", ["secret-assignment", "secret-file"], **more))

    def test_a_listed_place_passes(self):
        code, out = self.judge(self.one(), self.places())
        self.assertEqual(code, 0, "A listed place")
        self.has(out, "Verdict: no secret out of its place. 1 files read, 1 places on the list.")

    def test_a_wider_mode_fails(self):
        code, out = self.judge(self.one(0o640), self.places())
        self.assertEqual(code, 1, "A wider mode")
        self.has(out, "bot.env: secret-assignment, its mode is 0640, wider than 0600 (owner ")
        self.has(out, "Verdict: 2 SECRETS OUT OF PLACE.")

    def test_a_narrower_mode_passes(self):
        self.assertEqual(self.judge(self.one(0o400), self.places())[0], 0, "A narrower mode")

    def test_another_owner_and_another_group_fail(self):
        doc = self.one()
        code, out = self.judge(doc, self.places(owner="root"))
        self.assertEqual(code, 1, "Another owner")
        self.has(out, f"its owner is {ME}, not root")
        code, out = self.judge(doc, self.places(group="ssl-cert"))
        self.assertEqual(code, 1, "Another group")
        self.has(out, "its group is ")

    def test_another_kind_at_a_listed_place_fails(self):
        self.put("/home/ubuntu/.config/localswim/bot.env", shapes()["anthropic"][1], 0o600)
        code, out = self.judge(self.collect(), self.places())
        self.assertEqual(code, 1, "A kind that the entry does not name")
        self.has(out, "bot.env: anthropic-key, it is not on the list")

    def test_a_needed_place_that_is_missing_is_a_note(self):
        self.put("/etc/x", "x\n")
        code, out = self.judge(self.collect(), self.places(needed=True))
        self.assertEqual(code, 0, "A note is no fault")
        self.has(out, "Note: a place that SHOULD be there was not found: ^/home/ubuntu/")

    def test_the_shipped_list(self):
        with open(os.path.join(LIVE, "secret-places.json"), encoding="utf-8") as f:
            data = json.load(f)
        for one in data["places"] + data["skip"]:
            self.assertTrue(one.get("reason", "").strip(), "Every entry has its reason")
        host = [a_find("private-key", "/etc/ssh/ssh_host_ed25519_key", "root", "0600", "root"),
                a_find("secret-assignment", "/home/ubuntu/.config/localswim/bot.env", "ubuntu", "0600", "ubuntu"),
                a_find("github-token", "/home/ubuntu/.config/agentspace/github.env", "ubuntu", "0600", "ubuntu"),
                a_find("aws-key-id", "/var/lib/cloud/instances/<i>/obj.pkl", "root", "0400", "root")]
        code, out = self.judge(document(host))
        self.assertEqual(code, 0, "A new Linux host's own places")
        self.has(out, "4 places on the list.")
        for place in ("/home/ubuntu/.claude/.credentials.json", "/home/ubuntu/.codex/auth.json",
                      "/home/ubuntu/.config/gh/hosts.yml"):
            code, out = self.judge(document(host + [a_find("secret-file", place, "ubuntu", "0600", "ubuntu")]))
            self.assertEqual(code, 1, "A sign-in on a host that nobody signed in on: " + place)
        rules = ["SYSTEM", "Administrators"]
        windows = [a_find("private-key", "C:\\ProgramData\\ssh\\ssh_host_rsa_key", "SYSTEM", ";".join(rules)),
                   a_find("secret-assignment", "C:\\Users\\agent\\.config\\localswim\\bot.env", "agent",
                          "agent;Administrators"),
                   a_find("git-credential-helper", "C:\\Program Files\\Git\\etc\\gitconfig", "SYSTEM",
                          "SYSTEM;Administrators;Users")]
        sign_in = a_find("auto-sign-in", "Registry Winlogon AutoAdminLogon", size="")
        self.assertEqual(self.judge(document(windows, "windows"), project=WINDOWS_PROJECT)[0], 0, "A new Windows host")
        self.assertEqual(self.judge(document(windows + [sign_in], "windows"), project="v0651-gpu-01a")[0], 0, "A GPU host")
        self.assertEqual(self.judge(document(windows + [sign_in], "windows"), project=WINDOWS_PROJECT)[0], 1,
                         "Auto sign-in with no GPU")
        for bad in (a_find("auto-sign-in", "Registry Winlogon DefaultPassword", size=""),
                    a_find("secret-file", "C:\\Users\\agent\\.config\\localswim\\bot.env", "agent", "agent;Users"),
                    a_find("secret-file", "C:\\Users\\agent\\.config\\localswim\\bot.env", "agent", ""),
                    a_find("secret-file", "C:\\Users\\agent\\.config\\localswim\\bot.env", "other", "agent")):
            self.assertEqual(self.judge(document([bad], "windows"), project="v0651-gpu-01a")[0], 1,
                             "A fault: " + bad["place"] + " " + bad["mode"] + " " + bad["owner"])

    def test_the_lists_refusals(self):
        good = entry("^/etc/x$", "secret-file", owner="root", mode="0600")
        without = lambda key: {k: v for k, v in good.items() if k != key}
        bad = {
            "no reason": listed(without("reason")), "an empty reason": listed(dict(good, reason=" ")),
            "an unknown member": listed(dict(good, extra=1)), "an unknown part": dict(listed(), more=[]),
            "no mode for a file": listed(without("mode")), "no owner for a file": listed(without("owner")),
            "no anchor": listed(dict(good, place="/etc/x")), "everything": listed(dict(good, place="^.*$")),
            "every path": listed(dict(good, place="^/.*$")), "all of home": listed(dict(good, place="^/home/.*$")),
            "a kind there is not": listed(dict(good, kind="other")), "a system there is not": listed(dict(good, systems=["x"])),
            "both systems": listed(dict(good, systems=["arm", "win"])),
            "a skip of everything": listed(skip=[{"systems": ["arm"], "place": "^/", "reason": "x"}]),
            "a skip with no reason": listed(skip=[{"systems": ["arm"], "place": "^/snap/"}]),
            "cut": '{"skip": [], "places": [',
        }
        for name, places in bad.items():
            with self.subTest(name):
                code, out = self.judge(document([]), places)
                self.assertEqual(code, 2, "Refused: " + name)
                self.has(out, "Not judged: ")
        self.assertEqual(self.judge(document([]), listed(good))[0], 0, "A sound list")

    def test_the_documents_refusals(self):
        one = a_find("secret-file", "/etc/x")
        bad = {
            "no end": {k: v for k, v in document([]).items() if k != "end"},
            "a failed part": document([], sections=dict(document([])["sections"], walk="failed OSError")),
            "a missing part": document([], sections={"walk": "ok"}),
            "no file read": document([], files_read="0"),
            "a count that is not the finds": document([one], count="2"),
            "a damaged find": document([{"kind": "secret-file"}]),
            "another system": document([], "windows"),
        }
        for name, doc in bad.items():
            with self.subTest(name):
                self.assertEqual(self.judge(doc, listed())[0], 2, "Not judged: " + name)
        self.assertEqual(self.judge(document([]), listed(), project="agentspace")[0], 2, "Another project")
        judge = [PYTHON, "-I", os.path.join(LIVE, "secret-places.py"), "judge"]
        self.assertEqual(self.run_program(judge + [self.path("there-is-none")])[0], 2, "No document")
        self.put("cut.json", json.dumps(document([]))[:60], root="")
        self.assertEqual(self.run_program(judge + [self.path("cut.json")])[0], 2, "A cut document")


class Look(Tree):
    def test_a_look_and_its_judging_through_the_stand_in(self):
        planted = shapes()["github fine"]
        self.put("/srv/x", planted[1])
        os.makedirs(self.path("root/proc"))
        journal = self.collect()["sections"]["journal"]
        self.assertEqual(journal, "ok", "A made-up tree has no journal to read")
        self.standin(root="root")
        code, out, err = self.look(extra=("--spool", self.path("spool"), "--timeout", "90"))
        self.assertEqual((code, err), (0, ""), "The look")
        self.has(out, "Collected: 1 files read, 1 finds. Written to ")
        with open(self.path("asked.json")) as f:
            asked = json.load(f)
        self.assertEqual(asked["args"], ["script", PROJECT, "--timeout", "90", "--spool", self.path("spool")], "The call")
        self.assertLess(asked["bytes"], 60000, "Past this bash keeps the text in a file on the host")
        self.assertEqual(self.keep(self.path("out.json"))["project"], PROJECT, "The project is kept")
        code, out, _ = self.run_program([PYTHON, "-I", os.path.join(LIVE, "secret-places.py"), "judge", self.path("out.json")])
        self.assertEqual(code, 1, "The planted token is a fault")
        self.has(out, "/srv/x: github-token, it is not on the list")

    def test_the_document_passes_the_mask(self):
        source = os.path.join(HERE, "live", "windows-fleet.py")
        spec = importlib.util.spec_from_file_location("fleet", source)
        fleet = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(fleet)
        for name, (_, text) in shapes().items():
            self.put("/home/ubuntu/token: " + name.replace(" ", "-"), text)
        self.put("/var/lib/cloud/instances/i-1234567890abcdef0/obj.pkl", "x\n")
        doc = self.collect()
        line = json.dumps(doc, separators=(",", ":"))
        masked = json.loads(fleet.mask(line))
        self.assertEqual([(f["kind"], f["mode"], f["owner"]) for f in masked["finds"]],
                         [(f["kind"], f["mode"], f["owner"]) for f in doc["finds"]], "The mask leaves the finds whole")
        self.assertEqual(self.judge(masked, listed())[0], 1, "A masked document is judged")

    def test_refusals(self):
        self.standin(answer="")
        for name in ("agentspace", "v0651-arm-01", "v0651-arm-01m", "v651-arm-01a", "v0651-mac-01a", "v0651-arm-01a ",
                     "xpired", "V0651-ARM-01A"):
            with self.subTest(name):
                code, out, _ = self.look(name)
                self.assertEqual(code, 2, "Refused: " + name)
                self.has(out, "Not judged: A project here is v<4 digits>")
        self.assertFalse(os.path.exists(self.path("asked.json")), "Nothing was run")
        self.put("there.json", "{}", root="")
        self.assertEqual(self.look(out="there.json")[0], 2, "An --out that exists")
        self.assertFalse(os.path.exists(self.path("asked.json")), "Nothing was run")
        self.env["SECRET_PLACES_TRANSPORT"] = self.path("there-is-none.py")
        self.assertEqual(self.look()[0], 2, "No transport")

    def test_an_answer_that_is_cut_missing_or_failed(self):
        whole = "SECRET-PLACES " + json.dumps(document([])) + "\n"
        failed = "SECRET-PLACES " + json.dumps(document([], sections=dict(document([])["sections"], walk="failed OSError")))
        answers = {"nothing": {"answer": ""}, "cut": {"answer": whole[:80]}, "twice": {"answer": whole, "times": 2},
                   "a failed exit": {"answer": whole, "exit": 1}, "a failed part": {"answer": failed + "\n"},
                   "too long": {"answer": "x" * 1000 + "\n", "times": 3001},
                   "a crash": {"answer": "SECRET-PLACES-FAILED MemoryError\n", "exit": 3}}
        for n, (name, conf) in enumerate(answers.items()):
            with self.subTest(name):
                self.standin(**conf)
                code, out, _ = self.look(out=f"{n}.json")
                self.assertEqual(code, 2, "Not judged: " + name)
                self.has(out, "Not judged: ")
                self.lacks(out, "Verdict")
        self.standin(answer=whole)
        self.assertEqual(self.look(out="good.json")[0], 0, "A whole answer")


def quoted(text):
    return "'" + text.replace("'", "''") + "'"


@unittest.skipUnless(PWSH, "pwsh is not here")
class Windows(Tree):
    def put_win(self, name, content):
        return self.put(name, content, root="win")

    def look_win(self, prefix="", system="", access=""):
        given = ("$SecretPlacesSystem = @{" + system + "}\n"
                 "$spAccess = @{" + access + "}\n"
                 "$SecretPlacesAccess = { param($p) if ($spAccess.ContainsKey($p)) { $spAccess[$p] } "
                 "else { @{ owner = 'agent'; readers = 'agent;Administrators' } } }\n")
        self.standin(root="win", prefix=given + prefix)
        code, out, err = self.look(WINDOWS_PROJECT, "win.json")
        self.assertEqual((code, err), (0, ""), "The look: " + out)
        return self.keep(self.path("win.json"))

    def test_every_shape_and_what_is_no_secret(self):
        planted = shapes()
        for n, (name, (kind, text)) in enumerate(planted.items()):
            self.put_win(f"ProgramData/planted/{n:02}", text)
        self.put_win("ProgramData/harmless.txt", HARMLESS)
        border = ("github classic", "private-key", "env assignment", "yaml assignment")
        for n, name in enumerate(border):
            self.put_win(f"ProgramData/border/{n}", "a" * (CHUNK - 20) + "\n" + planted[name][1] + "z" * 100)
        self.put_win("Users/agent/wide.log", planted["github classic"][1].encode("utf-16"))
        for n, folder in enumerate(("box/windows", "scripts/live")):
            for name in os.listdir(os.path.join(REPO, folder)):
                source = os.path.join(REPO, folder, name)
                if os.path.isfile(source) and not name.startswith(("mask", "windows-fleet", "compare-hosts", "scan")):
                    with open(source, "rb") as f:
                        self.put_win(f"ProgramData/repo/{n}/{name}", f.read())
        found = self.found(self.look_win())
        for n, (name, (kind, _)) in enumerate(planted.items()):
            with self.subTest(name):
                self.assertTrue((kind, f"C:\\ProgramData\\planted\\{n:02}") in found, "Not found: " + name)
        for n, name in enumerate(border):
            self.assertTrue((planted[name][0], f"C:\\ProgramData\\border\\{n}") in found, "Missed at a border: " + name)
        self.assertTrue(("github-token", "C:\\Users\\agent\\wide.log") in found, "Wide text")
        self.assertEqual(sorted(p for _, p in found if p.startswith(("C:\\ProgramData\\harmless", "C:\\ProgramData\\repo"))),
                         [], "What is no secret, and agentspace's own files")

    def test_places_owners_and_windows_own_stores(self):
        planted = shapes()
        bot = "C:\\Users\\agent\\.config\\localswim\\bot.env"
        self.put_win("Users/agent/.config/localswim/bot.env", "LOCALSWIM_" + "TOKEN=" + made(32) + "\n")
        self.put_win("Program Files/Git/etc/gitconfig", "[credential]\n\thelper = manager\n")
        self.put_win("Program Files/Other/example", planted["github classic"][1])
        self.put_win("Windows/System32/drivers/x", planted["npm"][1])
        self.put_win("Windows/Temp/setup.zip", "x\n")
        self.put_win("relay/old.tar.gz", gzip.compress(planted["pypi"][1].encode()))
        self.put_win("Users/agent/.agentspace-system/x", "x\n")
        self.put_win("Windows/System32/config/systemprofile/h.txt", planted["jwt"][1])
        self.put_win("Windows/Temp/agentspace-" + "gh" + "p_" + made(70) + ".zip", "x\n")
        self.put_win("ProgramData/agentspace/blob", "01000000d08c9ddf0115d1118c7a00c04fc297eb" + "0" * 40)
        system = ("processes = @(@{ name = 'tool.exe'; command = 'tool.exe --password " + made(20) + "' }); "
                  "services = @(@{ name = 'svc'; command = 'svc.exe " + planted["slack"][1].strip() + "' }); "
                  "tasks = @(@{ name = 'job'; command = 'x.exe " + planted["github fine"][1].strip() + "' }); "
                  "environment = @(@{ scope = 'Machine'; name = 'API_TOKEN'; set = $true }, "
                  "@{ scope = 'User'; name = 'EMPTY_SECRET'; set = $false }); "
                  "winlogon = @{ auto = '1'; password = $true }; cmdkey = 2")
        doc = self.look_win(system=system)
        found = self.found(doc)
        for one in (("secret-assignment", bot), ("secret-file", bot),
                    ("git-credential-helper", "C:\\Program Files\\Git\\etc\\gitconfig"),
                    ("leftover", "C:\\Windows\\Temp\\setup.zip"), ("leftover", "C:\\Windows\\Temp\\agentspace-<value>.zip"),
                    ("leftover", "C:\\relay\\old.tar.gz"),
                    ("leftover", "C:\\Users\\agent\\.agentspace-system"),
                    ("jwt", "C:\\Windows\\System32\\config\\systemprofile\\h.txt"),
                    ("dpapi-file", "C:\\ProgramData\\agentspace\\blob"),
                    ("secret-assignment", "Command line of tool.exe"), ("slack-token", "Command line of service svc"),
                    ("github-token", "Arguments of task job"), ("environment-name", "Machine environment, variable API_TOKEN"),
                    ("auto-sign-in", "Registry Winlogon AutoAdminLogon"),
                    ("auto-sign-in", "Registry Winlogon DefaultPassword"), ("stored-credential", "Cmdkey's entries")):
            self.assertTrue(one in found, "Not found: " + " ".join(one))
        places = {p for _, p in found}
        self.assertFalse(any(p.startswith(("C:\\Program Files\\Other", "C:\\Windows\\System32\\drivers")) for p in places),
                         "A skipped tree was read")
        self.assertFalse(any("EMPTY_SECRET" in p for p in places), "A variable with no value")

    def test_a_listed_place_and_one_that_others_may_read(self):
        self.put_win("Users/agent/.config/localswim/bot.env", "LOCALSWIM_" + "TOKEN=" + made(32) + "\n")
        judge = [PYTHON, "-I", os.path.join(LIVE, "secret-places.py"), "judge", self.path("win.json")]
        self.look_win(system="cmdkey = 0")
        code, out, _ = self.run_program(judge)
        self.assertEqual(code, 0, "A listed place")
        os.remove(self.path("win.json"))
        bot = quoted("C:\\Users\\agent\\.config\\localswim\\bot.env")
        self.look_win(system="cmdkey = 0", access=bot + " = @{ owner = 'agent'; readers = 'agent;Administrators;Users' }")
        code, out, _ = self.run_program(judge)
        self.assertEqual(code, 1, "Others may read it")
        self.has(out, "bot.env: secret-assignment, Users may read it, past agent, Administrators")

    def test_a_failed_part_is_not_judged(self):
        self.put_win("ProgramData/x", "x\n")
        # With nothing given for Windows' own readings, each of them fails here, where there is no Windows.
        self.standin(root="win")
        code, out, _ = self.look(WINDOWS_PROJECT, "win.json")
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "A part of the look failed: ")
        self.has(out, "environment (PlatformNotSupportedException)")


if __name__ == "__main__":
    unittest.main()
