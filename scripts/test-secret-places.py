#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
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

import argparse
import bz2
import getpass
import gzip
import hashlib
import importlib.util
import io
import json
import lzma
import os
import random
import shutil
import string
import struct
import subprocess
import sys
import tarfile
import tempfile
import time
import unittest
import zipfile
import zlib
from typing import Any, Literal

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
        "private-key in JSON": (
            "private-key",
            '{"k": "-----BEGIN ' + "RSA PRIVATE" + " KEY-----\\n" + made(64) + '\\n"}\n',
        ),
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
HARMLESS = (
    "\n".join(
        (
            "TOKEN=$OTHER",
            "PASSWORD=${X}",
            "password: <your password>",
            "PasswordAuthentication no",
            "PermitRootLogin=no",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPublicKeyIsNoSecretAtAll0000 someone",
            "sk-ssh-ed25519@openssh.com AAAA",
            "tskey-auth-",
            "-----BEGIN PRIVATE KEY-----",
            "-----BEGIN CERTIFICATE-----",
            "lock_passwd: True",
            "passwd: files",
            "GITHUB_TOKEN=*)",
            "GH_TOKEN=$gh_token",
            "export GH_TOKEN",
            "SECRET_FILE=/run/secrets/x/y",
            "token = self.token",
            "tokens = tokens[2:]",
            '"x-aws-ec2-metadata-token-ttl-seconds": "21600"',
            "# input_password = secret",
            "if line.startswith('LOCALSWIM_TOKEN=', [x]): y('z')",
            "Install: libsecret-1-0:arm64 (0.21, automatic)",
            "config-set_passwords: running config-set_passwords with frequency once-per-instance",
            "https://example.test/a:b@c",
            "Authorization: Bearer $TOKEN",
            "",
        )
    )
    + "\n"
)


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
        self.env = {
            "PATH": "/usr/bin:/bin",
            "HOME": self.home,
            "USERPROFILE": self.home,
            "LANG": "C.UTF-8",
            "STANDIN": self.folder,
            "PYTHONDONTWRITEBYTECODE": "1",
        }
        self.said = []
        del PLANTED[:]

    def clear(self):
        for at, _folders, files in os.walk(self.folder):
            for name in files:
                if not os.path.islink(os.path.join(at, name)):
                    os.chmod(os.path.join(at, name), 0o600)
        shutil.rmtree(self.folder)

    def tearDown(self):
        said = "\n".join(self.said)
        leaks = sum(any(part[i : i + 8] in said for i in range(len(part) - 7)) for part in PLANTED)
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
        code, out, err = self.run_program(
            [PYTHON, "-I", os.path.join(LIVE, "secret-places-linux.py"), "--root", at, "--rules", self.rules(), *extra]
        )
        self.assertEqual((code, err), (0, ""), "The collector failed")
        self.assertEqual(len(out.splitlines()), 1, "The document is one line")
        self.assertTrue(out.startswith("SECRET-PLACES ") and out.isascii(), "The line's start, and ASCII")
        return json.loads(out[len("SECRET-PLACES ") :])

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
        return self.run_program(
            [PYTHON, "-I", os.path.join(LIVE, "secret-places.py"), "look", project, "--out", self.path(out), *extra]
        )


STANDIN = r"""#!/usr/bin/python3 -I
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
"""


def entry(place, kind, **more):
    return dict(
        {"systems": ["arm"], "kind": kind, "place": place, "needed": False, "reason": "Made up for a test."}, **more
    )


def listed(*entries, skip=()):
    return {"skip": list(skip), "places": list(entries)}


def document(finds, system="linux", **more) -> dict[str, Any]:
    sections = {
        "linux": ("packages", "copies", "walk", "git", "units", "processes", "journal"),
        "windows": (
            "copies",
            "walk",
            "git",
            "environment",
            "processes",
            "services",
            "tasks",
            "registry",
            "cmdkey",
            "powershell-log",
        ),
    }
    doc = {
        "v": "1",
        "system": system,
        "files_read": "9",
        "count": str(len(finds)),
        "finds": finds,
        "unread_more": "0",
        "notes": [],
        "sections": dict.fromkeys(sections[system], "ok"),
        "end": "end",
    }
    doc.update(more)
    return doc


def a_find(kind, place, owner="", mode="", group="", size="1"):
    return {"kind": kind, "place": place, "owner": owner, "group": group, "mode": mode, "size": size}


def tar_of(files, mode: Literal["w"] = "w"):
    """A tar of the named contents."""
    made_tar = io.BytesIO()
    with tarfile.open(fileobj=made_tar, mode=mode) as tar:
        for name, body in files.items():
            body = body.encode() if isinstance(body, str) else body
            info = tarfile.TarInfo(name)
            info.size = len(body)
            tar.addfile(info, io.BytesIO(body))
    return made_tar.getvalue()


def zip_of(files):
    made_zip = io.BytesIO()
    with zipfile.ZipFile(made_zip, "w", zipfile.ZIP_DEFLATED) as z:
        for name, body in files.items():
            z.writestr(name, body)
    return made_zip.getvalue()


def ar_of(files):
    """An ar archive of the named contents, a .deb's form."""
    out = b"!<arch>\n"
    for name, body in files.items():
        out += f"{name:<16}{0:<12}{0:<6}{0:<6}{100644:<8}{len(body):<10}`\n".encode() + body + b"\n" * (len(body) % 2)
    return out


def pack_of(objects):
    """A git pack. An object is (type, contents), type 6 a change against the first one and 7 against a named one."""
    out = b"PACK" + struct.pack(">II", 2, len(objects))
    first = len(out)
    for kind, body in objects:
        at, size = len(out), len(body)
        head, size = [kind << 4 | size & 15], size >> 4
        while size:
            head[-1] |= 0x80
            head.append(size & 0x7F)
            size >>= 7
        out += bytes(head)
        if kind == 6:
            back = at - first
            number = [back & 0x7F]
            while back := back >> 7:
                back -= 1
                number.insert(0, 0x80 | back & 0x7F)
            out += bytes(number)
        elif kind == 7:
            out += b"b" * 20
        out += zlib.compress(body)
    return out + hashlib.sha1(out, usedforsecurity=False).digest()


def loose(body, kind=b"blob"):
    return zlib.compress(kind + b" %d\0" % len(body) + body, 1)


def encrypted_zip(body):
    """A zip whose one file says that it is encrypted."""
    data = bytearray(zip_of({"a": body}))
    data[6] |= 1
    data[data.index(b"PK\x01\x02") + 8] |= 1
    return bytes(data)


# Formats that no collector opens. Each is its mark and nothing that could be read.
SHUT = {
    "cpio": b"070701" + b"0" * 104,
    "cpio-crc": b"070702" + b"0" * 104,
    "cpio-old": b"070707" + b"0" * 70,
    "squashfs": b"hsqs" + b"\1" * 90,
    "lz4": b"\x04\x22\x4d\x18" + b"\1" * 40,
    "lz4-old": b"\x02\x21\x4c\x18" + b"\1" * 40,
    "rpm": b"\xed\xab\xee\xdb" + b"\1" * 40,
    "rar": b"Rar!\x1a\x07\x01\0" + b"\1" * 40,
    "lzop": b"\x89LZO\0\r\n" + b"\1" * 40,
    "compress": b"\x1f\x9d\x90" + b"\1" * 40,
    "7z": b"7z\xbc\xaf\x27\x1c" + b"\0" * 40,
    "cab": b"MSCF\0\0\0\0" + b"\0" * 40,
}


def carriers(planted):
    """Scripts and programs that carry a packed file behind their own text, by a name."""
    script, elf = b'#!/bin/sh\ntail -c +40 "$0" | tar xz\nexit 0\n', b"\x7fELF\2\1\1\0" + b"\0" * 200
    return {
        "script-tar-gz": script + gzip.compress(tar_of({"x": planted["github classic"][1]})),
        "script-gzip-and-more": script + gzip.compress(planted["npm"][1].encode()) + b"\ntrailing text\n" * 3,
        "script-zip": script + zip_of({"a": planted["anthropic"][1]}),
        "script-xz": script + lzma.compress(planted["slack"][1].encode()),
        "program-zip": elf + zip_of({"a": planted["pypi"][1]}),
        "windows-program-gzip": b"MZ" + b"\0" * 100 + gzip.compress(planted["jwt"][1].encode()),
    }


CARRIED = {
    "script-tar-gz": "github-token",
    "script-gzip-and-more": "npm-token",
    "script-zip": "anthropic-key",
    "script-xz": "slack-token",
    "program-zip": "pypi-token",
    "windows-program-gzip": "jwt",
}
# A program's own code holds these marks, with nothing behind them that opens.
CHANCE = (
    b"\x7fELF\2\1\1\0"
    + b"\0" * 64
    + b"PK\x03\x04\0\0 PK\x05\x06 \x1f\x8b\x08\0\0\0\0\0\x02\x03"
    + b"\xff" * 64
    + b"\xfd7zXZ\0 and more"
)
# The same, with a zip's end that points to nothing that is there.
CHANCE_END = CHANCE + b"PK\x05\x06" + b"\0" * 4 + b"\x01\0\x01\0" + struct.pack("<II", 46, 0) + b"\0\0"


def packed_formats():
    """A file of each packed format, by a name that says nothing."""
    return {
        "gzip": gzip.compress(b"x\n"),
        "xz": lzma.compress(b"x\n"),
        "bzip2": bz2.compress(b"x\n"),
        "zip": zip_of({"a": "x\n"}),
        "tar": tar_of({"a": "x\n"}),
        "zstd": bytes.fromhex("28b52ffd2002110000780a"),
        "deb": ar_of({"debian-binary": b"2.0\n"}),
        "lzma": lzma.compress(b"x\n", format=lzma.FORMAT_ALONE),
        **SHUT,
    }


def history_lines(value):
    """Commands that give a secret as it is written. None of the values has a shape of its own."""
    return {
        "echo": "echo " + value + " | sometool login",
        "echo quoted": "echo '" + value + "' | docker load",
        "echo to stdin": "echo hunter" + "2x | docker login --password-stdin",
        "password": "mysql --pass" + "word " + value,
        "token": "glab auth login --tok" + "en=" + value,
        "auth key": "sudo tailscale up --auth" + "-key " + value,
        "user": "curl -u admin:" + value + " http://h.test/",
        "sshpass": "sshpass -p " + value + " ssh u@h.test",
        "sshpass attached": "sshpass -v -p'" + value + "' scp a h:",
        "mysql": "mysql -u root -p" + value + " shop",
        "mysqldump": "mysqldump -h db.test -p'" + value + "' shop",
        "long user": "curl --user=admin:" + value + " http://h.test/",
    }


HARMLESS_HISTORY = (
    "\n".join(
        (
            'x --token "$TOKEN"',
            "x --token $TOKEN",
            "x --password-file /etc/x/pass",
            "x --token-file=/run/x/y",
            'echo "$GH_TOKEN" | gh auth login --with-token',
            "gh auth login --with-token < /home/ubuntu/t",
            "sudo -u ubuntu ls",
            "docker run -u 1000:1000 alpine",
            "echo performance | sudo tee /sys/x/y",
            "date -u +%H:%M",
            "x --token-ttl 21600",
            "x --password <password>",
            "mysql --password",
            "echo /home/ubuntu/some/long/path/v2 | xargs ls",
            "id -u root",
            "aws secretsmanager get-secret-value --secret-id agentspace-bot-1",
            'sshpass -p "$PW" ssh h',
            "sshpass -e ssh -p 2222 h",
            "sshpass -f /etc/x/pass ssh -p 2222 h",
            "mysql -u root -p shopdatabase",
            "mysql -P 3306 -h db.test",
            'mysql -p"$PW" shop',
            "mkdir -p mysqlbackup",
            "sudo tailscale up --auth-key=file:/x",
            "x --max-tokens 4096",
            "chown -R u:users x",
            "echo deb http://example.test/apt stable main | sudo tee /etc/apt/x.list",
            "git log --oneline | head",
        )
    )
    + "\n"
)


class Linux(Tree):
    def test_every_shape_is_found_where_no_list_has_it(self):
        planted = shapes()
        for n, (_name, (_kind, text)) in enumerate(planted.items()):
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
        names = [
            ".credentials.json",
            "auth.json",
            "bot.env",
            "hosts.yml",
            ".git-credentials",
            ".netrc",
            ".npmrc",
            ".pypirc",
            "id_ed25519",
            "x.pem",
            "x.key",
            "id_ed25519-cert.pub",
            "credentials",
            ".aws/config",
            ".docker/config.json",
            "leases.json",
        ]
        for name in names:
            self.put("/home/ubuntu/n/" + name, "x\n")
        found = self.found(self.collect())
        for name in names:
            with self.subTest(name):
                self.assertTrue(("secret-file", "/home/ubuntu/n/" + name) in found, "Not told by its name: " + name)

    def test_a_secret_across_a_chunk_border_is_found(self):
        planted = shapes()
        for n, name in enumerate(("github classic", "private-key", "env assignment", "yaml assignment")):
            _kind, text = planted[name]
            for i, back in enumerate((3, 20, 45)):
                pad = "a" * (CHUNK * (1 + i % 2) - back - 1) + "\n"
                self.put(f"/srv/border/{n}-{back}", pad + text + "z" * 100)
        found = self.found(self.collect())
        for n, name in enumerate(("github classic", "private-key", "env assignment", "yaml assignment")):
            for back in (3, 20, 45):
                with self.subTest(f"{name}, {back} bytes before a border"):
                    self.assertTrue(
                        (planted[name][0], f"/srv/border/{n}-{back}") in found, "Missed at a border: " + name
                    )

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
        for one in (
            ("github-token", "/var/log/wide.log"),
            ("npm-token", "/var/log/packed.1.gz"),
            ("anthropic-key", "/home/ubuntu/setup.tar.gz"),
            ("leftover", "/home/ubuntu/setup.tar.gz"),
        ):
            self.assertTrue(one in found, "Not found: " + " ".join(one))

    def test_processes_units_git_and_the_journal(self):
        planted = shapes()
        value = made(30)
        self.put("/proc/41/cmdline", b"/usr/bin/tool\0--token\0" + value.encode() + b"\0")
        self.put("/proc/41/environ", b"HOME=/x\0GH_TOKEN=" + made(30).encode() + b"\0EMPTY_SECRET=\0")
        self.put("/proc/42/cmdline", b"sshd: ubuntu@pts/0\0" + planted["github classic"][1].encode())
        self.put("/proc/42/environ", b"")
        self.put("/etc/systemd/system/x.service", f'[Service]\nEnvironment="API_TOKEN={made(30)}" LANG=C\n')
        self.put(
            "/home/ubuntu/.gitconfig",
            '[credential]\n\thelper = store\n[http "https://x.test/"]\n'
            f"\textraheader = Authorization: Basic {made(40)}\n",
        )
        journal = self.path("journal.txt")
        with open(journal, "w") as f:
            f.write("a line\n" + planted["slack"][1])
        doc = self.collect(extra=("--journal", journal))
        found = self.found(doc)
        for one in (
            ("secret-assignment", "Command line of tool"),
            ("environment-name", "Environment of tool, variable GH_TOKEN"),
            ("github-token", "Command line of sshd"),
            ("environment-name", "Unit /etc/systemd/system/x.service, variable API_TOKEN"),
            ("git-credential-helper", "/home/ubuntu/.gitconfig"),
            ("git-extraheader", "/home/ubuntu/.gitconfig"),
            ("authorization-header", "/home/ubuntu/.gitconfig"),
            ("slack-token", "Journal"),
        ):
            self.assertTrue(one in found, "Not found: " + " ".join(one))
        self.lacks(json.dumps(doc), "EMPTY_SECRET")

    def shipped(self, package, files, listed=None, before=""):
        """A package's lists: its files, and each one's sum as it was shipped."""
        self.put(f"/var/lib/dpkg/info/{package}.list", "".join(f + "\n" for f in (listed or files)))
        self.put(
            f"/var/lib/dpkg/info/{package}.md5sums",
            "".join(
                f"{hashlib.md5(body.encode() if isinstance(body, str) else body, usedforsecurity=False).hexdigest()}"
                f"  {before}{name.lstrip('/')}\n"
                for name, body in files.items()
            ),
        )

    def test_a_packages_sums_that_begin_with_a_dot_are_read_too(self):
        planted = shapes()["github classic"][1]
        self.shipped("gh", {"/usr/bin/gh": planted}, before="./")
        self.put("/usr/bin/gh", planted)
        self.put("/usr/bin/other", planted)
        self.assertEqual([p for _k, p in self.found(self.collect())], ["/usr/bin/other"])

    def test_packages_and_tool_trees_are_passed_over(self):
        planted = shapes()["github classic"][1]
        self.shipped(
            "p",
            {"/usr/share/doc/p/example": planted, "/bin/p": planted},
            listed=("/usr/share/doc/p/example", "/usr/share/p/changed", "/bin/p"),
        )
        self.put("/var/lib/dpkg/info/p.conffiles", "/usr/share/p/changed\n")
        for name in (
            "/usr/share/doc/p/example",
            "/usr/share/p/changed",
            "/usr/share/p/unowned",
            "/usr/bin/p",
            "/home/ubuntu/.rustup/toolchains/t/x",
            "/usr/lib/node_modules/m/test.pem",
        ):
            self.put(name, planted)
        os.makedirs(self.path("root/usr/bin"), exist_ok=True)
        os.symlink("/etc", self.path("root/srv-link"))
        os.mkfifo(self.path("root/var/pipe"))
        doc = self.collect()
        self.assertEqual(
            sorted(p for k, p in self.found(doc) if k == "github-token"),
            ["/usr/share/p/changed", "/usr/share/p/unowned"],
            "The files that are read",
        )
        self.assertTrue(any(n.startswith("Skipped by rule: ") for n in doc["notes"]), "A skipped tree is told")

    def test_a_packages_file_that_is_not_as_shipped_is_read(self):
        planted = shapes()["github classic"][1]
        shipped: dict[str, str] = dict.fromkeys(
            ("/usr/bin/changed", "/usr/share/p/changed.gz", "/bin/merged"), "as shipped\n"
        )
        shipped["/usr/share/p/same"] = planted
        self.shipped("p", shipped, listed=(*shipped, "/usr/share/p/nosum"))
        for name in ("/usr/bin/changed", "/usr/share/p/nosum", "/usr/share/p/same", "/usr/bin/merged"):
            self.put(name, planted)
        self.put("/usr/share/p/changed.gz", gzip.compress(planted.encode()))
        found = self.found(self.collect())
        self.assertEqual(
            sorted(p for k, p in found if k == "github-token"),
            ["/usr/bin/changed", "/usr/bin/merged", "/usr/share/p/changed.gz", "/usr/share/p/nosum"],
            "What differs, or has no sum, is read",
        )
        self.assertTrue(
            ("leftover", "/usr/share/p/changed.gz") in found, "A changed packed file is no longer the package's"
        )

    def test_two_packages_that_shipped_one_path(self):
        self.shipped("a", {"/usr/bin/p": "the first's\n"})
        self.shipped("b", {"/usr/bin/p": shapes()["npm"][1]})
        self.put("/usr/bin/p", shapes()["github classic"][1])
        self.put("/usr/bin/q", "x\n")
        self.assertTrue(("github-token", "/usr/bin/p") in self.found(self.collect()), "Neither's, so it is read")

    def test_package_files_that_were_not_compared_in_time_are_not_judged(self):
        self.shipped("p", {"/usr/bin/p": "x\n"})
        self.put("/usr/bin/p", shapes()["npm"][1])
        self.put("/etc/x", "x\n")
        look = self.look_in_process()
        look.module.MOST_COMPARE = -1
        code, out = self.judge(look.document(), listed())
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "Not judged: Files of installed packages was not read: they were not all compared")

    def test_a_format_that_is_not_opened_is_not_judged(self):
        for name, body in SHUT.items():
            self.put("/srv/" + name, body)
        code, out = self.judge(self.collect(), listed(entry("^/srv/[a-z0-9-]+$", "leftover", owner=ME, mode="0644")))
        self.assertEqual(code, 2, "Not judged")
        for name in SHUT:
            with self.subTest(name):
                self.has(out, f"/srv/{name} was not read: its format is not opened")

    def test_what_ar_lzma_and_git_keep_is_read(self):
        planted = shapes()
        token = lambda name: planted[name][1].encode()
        self.put(
            "/srv/a.deb",
            ar_of(
                {"debian-binary": b"2.0\n", "data.tar.gz": gzip.compress(tar_of({"etc/x": token("github classic")}))}
            ),
        )
        self.put("/srv/b.lzma", lzma.compress(token("npm") * 3, format=lzma.FORMAT_ALONE))
        git = "/home/ubuntu/r/.git/objects/"
        self.put(git + "ab/" + "1" * 38, loose(token("slack")))
        self.put(git + "cd/" + "2" * 38, loose(gzip.compress(token("pypi"))))
        self.put(
            git + "pack/p1.pack", pack_of([(3, b"a first file\n" * 40), (6, token("anthropic")), (7, token("jwt"))])
        )
        self.put(git + "pack/p2.pack", pack_of([(3, gzip.compress(token("tailscale")))]))
        self.put("/srv/c.tar.gz", gzip.compress(tar_of({"o": loose(token("openai"))})))
        self.put("/usr/lib/x/lib.a", ar_of({"one.o": b"\x7fELF" + b"\0" * 9, "two.o": b"text\n"}))
        self.put("/srv/d.a", ar_of({"one.o": gzip.compress(token("aws key id"))}))
        found = self.found(self.collect())
        for one in (
            ("github-token", "/srv/a.deb"),
            ("npm-token", "/srv/b.lzma"),
            ("slack-token", git + "ab/" + "1" * 38),
            ("pypi-token", git + "cd/" + "2" * 38),
            ("anthropic-key", git + "pack/p1.pack"),
            ("jwt", git + "pack/p1.pack"),
            ("tailscale-key", git + "pack/p2.pack"),
            ("openai-key", "/srv/c.tar.gz"),
            ("aws-key-id", "/srv/d.a"),
            ("leftover", "/srv/a.deb"),
            ("leftover", "/srv/b.lzma"),
        ):
            self.assertTrue(one in found, "Not found: " + " ".join(one))
        self.assertEqual([p for k, p in found if k == "unread"], [], "All of them are read whole")
        self.assertEqual(
            [p for k, p in found if k == "leftover" and (p.startswith(git) or p.endswith(".a"))],
            [],
            "A git object and a static library are no leftovers",
        )

    def test_a_cut_git_object_pack_or_ar_is_not_judged(self):
        body = bytes(random.Random(2).randbytes(30000))
        self.put("/srv/object", loose(body)[:-9000])
        self.put("/srv/pack", pack_of([(3, body)])[:-9000])
        self.put("/srv/pack-short", pack_of([(3, b"x\n")])[:12] + b"\x32")
        self.put("/srv/ar", ar_of({"a": body})[:-9000])
        code, out = self.judge(self.collect(), listed())
        self.assertEqual(code, 2, "Not judged")
        for name in ("object", "pack", "pack-short", "ar"):
            with self.subTest(name):
                self.has(out, f"/srv/{name} was not read: it is damaged or cut")

    def test_what_a_script_or_a_program_carries_is_read(self):
        files = carriers(shapes())
        for name, body in files.items():
            self.put("/home/ubuntu/bin/" + name, body)
        self.put("/usr/local/bin/chance", CHANCE, 0o755)
        self.put("/usr/local/bin/chance-end", CHANCE_END, 0o755)
        self.put("/srv/no-mark", b"#!/bin/sh\necho done\n")
        found = self.found(self.collect())
        for name, kind in CARRIED.items():
            with self.subTest(name):
                self.assertTrue((kind, "/home/ubuntu/bin/" + name) in found, "Not found: " + name)
        self.assertEqual([p for k, p in found if k in ("unread", "leftover")], [], "Chance marks are no packed files")

    def test_a_script_that_carries_a_cut_file_is_not_judged(self):
        body = bytes(random.Random(3).randbytes(30000))
        self.put("/srv/cut", b"#!/bin/sh\nexit\n" + gzip.compress(body)[:-9000])
        self.put("/srv/cut-zip", b"#!/bin/sh\nexit\n" + zip_of({"a": "x\n" * 99})[:-30])
        self.put("/srv/shut", b"#!/bin/sh\nexit\n" + encrypted_zip("x\n"))
        code, out = self.judge(self.collect(), listed())
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "/srv/cut was not read: it carries a packed file that is damaged or cut")
        self.has(out, "/srv/cut-zip was not read: it carries a zip that is damaged or cut")
        self.has(out, "/srv/shut was not read: it holds an encrypted file")

    def test_an_encrypted_zip_is_not_judged(self):
        self.put("/srv/z", encrypted_zip("x\n"))
        code, out = self.judge(self.collect(), listed(entry("^/srv/z$", "leftover", owner=ME, mode="0644")))
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "/srv/z was not read: it holds an encrypted file")

    def test_a_file_that_grew_while_it_was_read_is_not_judged(self):
        self.put("/etc/growing", "x\n")
        look = self.look_in_process()
        look.module.MOST_FILE, look.module.CHUNK = 100, 50
        real_open = look.open
        look.open = lambda path: io.BytesIO(b"y" * 500) if path == "/etc/growing" else real_open(path)
        code, out = self.judge(look.document(), listed())
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "/etc/growing was not read: it grew past the size limit while it was read")

    def test_an_environment_that_is_unreadable_or_cut_is_not_judged(self):
        self.put("/etc/x", "x\n")
        self.environ(7, "shut", {"A": "b"})
        os.chmod(self.path("root/proc/7/environ"), 0)
        self.environ(8, "huge", {"A": "b" * (1 << 20)})
        self.put("/proc/9/cmdline", b"long\0" + b"a" * (1 << 17))
        self.put("/proc/9/environ", b"")
        code, out = self.judge(self.collect(), listed())
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "Not judged: Process 7 was not read: its command line or environment could not be read")
        self.has(out, "Not judged: Environment of huge was not read: read in part")
        self.has(out, "Not judged: Command line of long was not read: read in part")

    def test_settings_that_were_read_in_part_are_not_judged(self):
        self.put("/home/ubuntu/.gitconfig", "# x\n" * ((1 << 18) + 5))
        code, out = self.judge(self.collect(), listed())
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "/home/ubuntu/.gitconfig was not read: its settings were read in part")

    def test_a_size_is_told_only_for_what_is_left_over_or_was_not_read(self):
        planted = shapes()["github classic"][1]
        self.put("/srv/a.pem", planted)
        self.put("/srv/b.gz", gzip.compress(b"x\n"))
        self.put("/srv/c", b"\0" * ((32 << 20) + 1))
        self.put("/home/ubuntu/.config/localswim/bot.env", gzip.compress(b"x\n"), 0o600)
        doc = self.collect()
        sizes = {(f["kind"], f["place"]): f["size"] for f in doc["finds"]}
        self.assertEqual([sizes["github-token", "/srv/a.pem"], sizes["secret-file", "/srv/a.pem"]], ["", ""], "No size")
        self.assertTrue(sizes["leftover", "/srv/b.gz"] and sizes["unread", "/srv/c"], "Sizes of these two kinds")
        self.assertEqual(sizes["leftover", "/home/ubuntu/.config/localswim/bot.env"], "", "A token file's size")
        for find in doc["finds"]:
            find["size"] = "12345"
        out = self.judge(doc, listed())[1]
        for line in out.splitlines():
            if "12345 bytes" in line:
                self.assertTrue(": leftover," in line or " was not read: " in line, "A size in another kind's line")
        self.has(out, "12345 bytes")

    def test_what_was_not_read_is_not_judged(self):
        self.put("/srv/large.bin", b"\0" * ((32 << 20) + 1))
        self.put("/etc/locked", "x\n", 0)
        os.makedirs(self.path("root/etc/shut"))
        os.chmod(self.path("root/etc/shut"), 0)
        self.addCleanup(os.chmod, self.path("root/etc/shut"), 0o700)
        self.put("/etc/read", "x\n")
        code, out = self.judge(self.collect(), listed())
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "Not judged: /srv/large.bin was not read: past the size limit of 32 MiB (owner ")
        self.has(out, "Not judged: /etc/locked was not read: it could not be read")
        self.has(out, "Not judged: /etc/shut/ was not read: the folder could not be listed")
        self.has(out, "Not judged: 3 places were not read, so this is no verdict on the whole host.")
        self.lacks(out, "Verdict")

    def test_a_large_file_is_still_told_by_its_name(self):
        self.put("/etc/read", "x\n")
        self.put("/srv/large.pem", b"\0" * ((32 << 20) + 1))
        code, out = self.judge(self.collect(), listed())
        self.has(out, "/srv/large.pem: secret-file, it is not on the list")
        self.has(out, "Verdict: 1 SECRETS OUT OF PLACE. 1 places were not read.")
        self.assertEqual(code, 1, "A fault is told as a fault")

    def test_a_listed_unread_place_is_clean_and_excuses_nothing_else(self):
        self.put("/etc/read", "x\n")
        self.put("/swapfile", b"\0" * ((32 << 20) + 1), 0o600)
        places = listed(entry("^/swapfile$", "unread", owner=ME, mode="0600"))
        code, out = self.judge(self.collect(), places)
        self.assertEqual(code, 0, "A listed place that is not read")
        self.has(out, "Verdict: no secret out of its place. 1 files read, 1 places on the list.")
        os.chmod(self.path("root/swapfile"), 0o644)
        code, out = self.judge(self.collect(), places)
        self.assertEqual(code, 2, "Listed, but not as it is")
        self.has(out, "its mode is 0644, wider than 0600")
        self.put("/srv/x", shapes()["npm"][1])
        code, out = self.judge(self.collect(), listed(entry("^/srv/x$", "unread")))
        self.assertEqual(code, 1, "An unread entry excuses no secret")

    def test_a_cut_list_of_unread_places_says_how_many_more(self):
        self.put("/etc/read", "x\n")
        for n in range(130):
            self.put(f"/srv/locked/{n:03}", "x\n", 0)
        code, out = self.judge(self.collect(), listed())
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "Not judged: 30 more places were not read")
        self.has(out, "Not judged: 130 places were not read")

    def test_a_cut_journal_is_not_judged(self):
        self.put("/etc/read", "x\n")
        journal = self.path("journal.txt")
        with open(journal, "wb") as f:
            f.truncate((100 << 20) + 5)
        code, out = self.judge(self.collect(extra=("--journal", journal)), listed())
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "Not judged: Journal was not read: read in part, its first 100 MiB")

    def look_in_process(self):
        """The collector's Look itself, over a made-up tree, for what a program's run cannot make happen."""
        spec = importlib.util.spec_from_file_location("collector", os.path.join(LIVE, "secret-places-linux.py"))
        assert spec and spec.loader
        collector = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(collector)
        root = self.path("root")
        self.assertTrue(root.startswith(self.folder + os.sep), "A collector runs over a made-up tree alone")
        os.makedirs(os.path.join(root, "proc"), exist_ok=True)
        args = argparse.Namespace(root=root, rules=self.rules(), deadline=60.0, journal=None)
        look = collector.Look(args)
        look.module = collector
        return look

    def test_a_file_that_is_gone_before_it_is_read_is_a_note(self):
        self.put("/etc/x", "x\n")
        self.put("/etc/gone", "x\n")
        look = self.look_in_process()
        real_open = look.open

        def opening(path):
            if path == "/etc/gone":
                raise FileNotFoundError
            return real_open(path)

        look.open = opening
        code, out = self.judge(look.document(), listed())
        self.assertEqual(code, 0, "No fault, and judged")
        self.has(out, "Note: Gone before it was read: /etc/gone")

    def test_an_archive_that_is_cut_damaged_too_deep_or_too_big_is_not_judged(self):
        whole = gzip.compress(bytes(random.Random(1).randbytes(200000)))
        self.put("/srv/cut", whole[:-200])
        self.put("/srv/deep", gzip.compress(tar_of({"a.gz": gzip.compress(gzip.compress(b"x\n"))})))
        self.put("/srv/big", gzip.compress(bytes((128 << 20) + 5), 1))
        two = bytearray(tar_of({"a": "x\n", "b": "y\n"}))
        two[1024:1030] = b"broken"
        self.put("/srv/broken", gzip.compress(bytes(two)))
        self.put("/srv/shut", b"7z\xbc\xaf\x27\x1c" + b"\0" * 40)
        code, out = self.judge(
            self.collect(), listed(entry("^/srv/(cut|deep|big|broken|shut)$", "leftover", owner=ME, mode="0644"))
        )
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "/srv/cut was not read: it is damaged or cut")
        self.has(out, "/srv/deep was not read: an archive inside an archive inside it is not opened")
        self.has(out, "/srv/big was not read: it unpacks past the bound of 128 MiB")
        self.has(out, "/srv/broken was not read: it is damaged")
        self.has(out, "/srv/shut was not read: its format is not opened")

    def test_an_archive_is_told_by_its_first_bytes(self):
        for name, body in packed_formats().items():
            self.put(f"/srv/plain-{name}", body)
        found = self.found(self.collect())
        for name in packed_formats():
            with self.subTest(name):
                self.assertTrue(("leftover", f"/srv/plain-{name}") in found, "Not told by its first bytes: " + name)

    def test_what_a_packed_file_holds_is_read(self):
        planted = shapes()
        self.put("/srv/one", zip_of({"a": planted["github classic"][1]}))
        self.put("/srv/two", gzip.compress(tar_of({"in.gz": gzip.compress(planted["npm"][1].encode())})))
        self.put("/srv/three", lzma.compress(planted["slack"][1].encode()))
        self.put("/srv/four", bz2.compress(planted["pypi"][1].encode()))
        self.put("/srv/five", tar_of({"in.zip": zip_of({"a": planted["anthropic"][1]})}))
        self.put("/srv/six", gzip.compress(tar_of({"hosts.yml": "oauth_" + "token: " + made(32) + "\n"})))
        self.put("/srv/seven", gzip.compress(gzip.compress(planted["jwt"][1].encode())))
        found = self.found(self.collect())
        for one in (
            ("github-token", "/srv/one"),
            ("npm-token", "/srv/two"),
            ("slack-token", "/srv/three"),
            ("pypi-token", "/srv/four"),
            ("anthropic-key", "/srv/five"),
            ("secret-assignment", "/srv/six"),
            ("jwt", "/srv/seven"),
        ):
            self.assertTrue(one in found, "Not found: " + " ".join(one))
        self.assertFalse(any(kind == "unread" for kind, _ in found), "All of them are read whole")

    def test_a_packages_own_archive_is_no_leftover(self):
        self.put("/var/lib/dpkg/info/p.list", "/var/lib/p/data.gz\n")
        self.put("/var/lib/p/data.gz", gzip.compress(b"x\n"))
        self.put("/var/lib/p/other", gzip.compress(b"x\n"))
        leftovers = sorted(place for kind, place in self.found(self.collect()) if kind == "leftover")
        self.assertEqual(leftovers, ["/var/lib/p/other"], "The package's own file is the package's")

    def test_the_set_ups_folders(self):
        self.put("/srv/.agentspace-setup.AbCdEf1234/setup.sh", "x\n")
        for name in ("archive", "events", "output", "lock", "other"):
            self.put("/run/agentspace-setup/" + name, "x\n", 0o600)
        os.makedirs(self.path("root/run/agentspace-setup/kept"))
        doc = self.collect()
        found = self.found(doc)
        for name in ("/srv/.agentspace-setup.AbCdEf1234", "/run/agentspace-setup/other", "/run/agentspace-setup/kept"):
            self.assertTrue(("leftover", name) in found, "Not told: " + name)
        for one in doc["finds"]:
            one.update(owner="root", group="root")
        code, out = self.judge(doc)
        self.assertEqual(code, 1, "Three leftovers")
        self.has(out, "Verdict: 3 SECRETS OUT OF PLACE.")

    def test_the_shipped_list_and_what_a_normal_host_keeps_packed(self):
        host = [
            a_find("leftover", place, "root", "0644", "root")
            for place in (
                "/var/log/syslog.2.gz",
                "/var/log/apt/history.log.1.gz",
                "/var/log/apt/eipp.log.xz",
                "/var/log/auth.log.1.gz",
                "/var/log/amazon/ssm/x.log-20261228.gz",
                "/var/backups/alternatives.tar.0",
                "/var/backups/alternatives.tar.1.gz",
                "/var/backups/dpkg.status.1.gz",
                "/etc/console-setup/cached_UTF-8_del.kmap.gz",
                "/etc/console-setup/Uni2-Fixed16.psf.gz",
                "/var/lib/fwupd/metadata/lvfs/firmware.xml.zst",
                "/boot/initrd.img-7.0.0-1021-aws",
            )
        ]
        host += [
            a_find("unread", "/boot/initrd.img-7.0.0-1021-aws", "root", "0644", "root"),
            a_find("unread", "/swapfile", "root", "0600", "root"),
        ]
        code, out = self.judge(document(host))
        self.assertEqual(code, 0, "A new Linux host's own packed files:\n" + out)
        for place in (
            "/var/log/setup.tar.gz",
            "/var/backups/home.tar.gz",
            "/home/ubuntu/syslog.1.gz",
            "/boot/x.gz",
            "/etc/console-setup/x.tar.gz",
            "/var/lib/cloud/x.1.gz",
        ):
            with self.subTest(place):
                self.assertEqual(
                    self.judge(document([a_find("leftover", place, "root", "0644", "root")]))[0], 1, "A fault"
                )

    def test_the_shipped_list_and_what_windows_holds_locked(self):
        profile = "C:\\Users\\agent\\"
        held = [
            "C:\\pagefile.sys",
            "C:\\swapfile.sys",
            "C:\\hiberfil.sys",
            "C:\\DumpStack.log.tmp",
            profile + "NTUSER.DAT",
            profile + "ntuser.dat.LOG1",
            profile + "NTUSER.DAT{0a1b2c3d-1111-2222-3333-444455556666}.TM.blf",
            profile + "AppData\\Local\\Microsoft\\Windows\\UsrClass.dat",
            "C:\\Windows\\ServiceProfiles\\NetworkService\\NTUSER.DAT",
            "C:\\Recovery\\WindowsRE\\Winre.wim",
            "C:\\ProgramData\\Microsoft\\Crypto\\RSA\\MachineKeys\\f686aace6942fb7f7ceb231212eef4a4_<uuid>",
            "C:\\ProgramData\\Microsoft\\Windows\\CapabilityAccessManager\\CapabilityAccessManager.db-wal",
            "C:\\Windows\\System32\\LogFiles\\WMI\\RtBackup\\EtwRTWFP-IPsec Diagnostics.etl",
            "C:\\Windows\\System32\\LogFiles\\Sum\\Current.mdb",
        ]
        for place in held:
            with self.subTest(place):
                doc = document([a_find("unread", place)], "windows")
                self.assertEqual(self.judge(doc, project=WINDOWS_PROJECT)[0], 0, "A place that Windows holds locked")
                doc = document([a_find("secret-file", place, "agent", "agent")], "windows")
                self.assertEqual(self.judge(doc, project=WINDOWS_PROJECT)[0], 1, "Such an entry excuses no secret")
        for place in (
            profile + "notes.dat",
            "C:\\ProgramData\\pagefile.sys",
            profile + "NTUSER.DAT.bak",
            "C:\\Windows\\System32\\LogFiles\\setup.log",
            "C:\\ProgramData\\Microsoft\\Crypto\\RSA\\MachineKeys\\0123456789abcdef0123456789abcdef_<uuid>",
            "C:\\Users\\Administrator\\NTUSER.DAT",
            "C:\\Users\\someone\\ntuser.dat.LOG1",
        ):
            with self.subTest(place):
                self.assertEqual(
                    self.judge(document([a_find("unread", place)], "windows"), project=WINDOWS_PROJECT)[0],
                    2,
                    "Not judged",
                )

    def environ(self, pid, program, variables, *words):
        self.put(f"/proc/{pid}/cmdline", b"\0".join([program.encode(), *[w.encode() for w in words]]) + b"\0")
        self.put(f"/proc/{pid}/environ", "".join(f"{k}={v}\0" for k, v in variables.items()))

    def test_variables_values_and_names(self):
        planted = shapes()["github classic"][1].strip().split()[1]
        secret = {
            name: made(20)
            for name in ("MY_PAT", "DB_CONNECTION_STRING", "BASIC_AUTH", "AWS_CREDENTIALS", "SQL_CONN_STR", "GH_TOKEN")
        }
        harmless = {
            "SSH_AUTH_SOCK": "/tmp/ssh-AbC123/agent.42",
            "XAUTHORITY": "/home/ubuntu/.Xauthority",
            "PATH": "/usr/local/bin:/usr/bin",
            "TOKEN_FILE": "/run/x/token",
            "AUTH_MODE": "oauth-device",
            "CREDENTIALS_DIRECTORY": "/run/credentials/x.service",
            "SECRET_NAME": "agentspace-bot",
            "PATIENCE": "a-long-wait-9",
            "AUTHOR_NAME": "someone",
            "NEEDS_PASSWORD": "false",
            "API_TOKEN": "$OTHER",
        }
        self.environ(5, "tool", dict(secret, DATA=planted, **harmless))
        look = {"SESSION_TOKEN": made(20), "SHAPED": planted}
        self.environ(6, "sudo", look, "python3", "-I", "-", "--rules", "{}")
        found = self.found(self.collect())
        for name in secret:
            with self.subTest(name):
                self.assertTrue(
                    ("environment-name", f"Environment of tool, variable {name}") in found, "Missed: " + name
                )
        for name in harmless:
            with self.subTest(name):
                self.assertFalse(
                    ("environment-name", f"Environment of tool, variable {name}") in found, "Told: " + name
                )
        self.assertTrue(("github-token", "Environment of tool, variable DATA") in found, "A value's shape")
        self.assertFalse(("environment-name", "Environment of sudo, variable SESSION_TOKEN") in found, "The look's own")
        self.assertTrue(("github-token", "Environment of sudo, variable SHAPED") in found, "A shape is told even so")

    def test_units_variables_and_environment_files(self):
        planted = shapes()["npm"][1].strip()
        self.put("/var/lib/dpkg/info/p.list", "/usr/share/p/env\n")
        self.put("/usr/share/p/env", f"# x\nDATA={planted}\nexport MY_PAT='{made(20)}'\nPLAIN=1\n")
        self.put(
            "/etc/systemd/system/y.service",
            f"[Service]\nEnvironment=DATA={planted}\n"
            "EnvironmentFile=-/usr/share/p/env\nEnvironmentFile=-/usr/share/p/none\n",
        )
        found = self.found(self.collect())
        unit = "Unit /etc/systemd/system/y.service"
        for one in (
            ("npm-token", unit + ", variable DATA"),
            ("npm-token", unit + ", file /usr/share/p/env, variable DATA"),
            ("environment-name", unit + ", file /usr/share/p/env, variable MY_PAT"),
        ):
            self.assertTrue(one in found, "Not found: " + " ".join(one))

    def test_a_copy_of_a_token_files_value_is_found_anywhere_else(self):
        bot, hub, short = made(30), made(30), made(9)
        source = "/home/ubuntu/.config/localswim/bot.env"
        github = "/home/ubuntu/.config/agentspace/github.env"
        self.put(source, "LOCALSWIM_URL=http://127.0.0.1:8811\nLOCALSWIM_" + "TOKEN=" + bot + "\n", 0o600)
        self.put(github, "GITHUB_" + "TOKEN='" + hub + "'\nOTHER_" + "TOKEN=" + short + "\n", 0o600)
        self.put("/tmp/note", f"see {bot} here\n")
        self.put("/var/log/x.log", f"http://127.0.0.1:8811 {hub}\n")
        self.put("/var/log/short.log", short + "\n")
        self.put("/srv/packed", gzip.compress(tar_of({"a": hub})))
        self.put("/srv/wide", bot.encode("utf-16"))
        self.put("/tmp/name-" + bot, "x\n")
        self.put("/tmp/name-" + bot + ".tar", "x\n")
        self.environ(5, "tool", {"DATA": bot}, hub)
        self.put("/etc/systemd/system/z.service", f"[Service]\nEnvironment=DATA={hub}\n")
        journal = self.path("journal.txt")
        with open(journal, "w") as f:
            f.write("said " + bot + "\n")
        doc = self.collect(extra=("--journal", journal))
        found = self.found(doc)
        of_bot, of_hub = f"a copy of {source}'s value", f"a copy of {github}'s value"
        for one in (
            (of_bot, "/tmp/note"),
            (of_hub, "/var/log/x.log"),
            (of_hub, "/srv/packed"),
            (of_bot, "/srv/wide"),
            (of_bot, "Environment of tool, variable DATA"),
            (of_hub, "Command line of tool"),
            (of_hub, "Unit /etc/systemd/system/z.service, variable DATA"),
            (of_bot, "Journal"),
            ("leftover", "/tmp/name-<value>.tar"),
        ):
            self.assertTrue(one in found, "Not found: " + " ".join(one))
        self.assertEqual(
            sorted(p for k, p in found if k.startswith("a copy of ") and p in (source, github)),
            [],
            "A token file is no copy of itself",
        )
        self.assertEqual(
            [f["size"] for f in doc["finds"] if f["place"] in (source, github)],
            [""] * len([f for f in doc["finds"] if f["place"] in (source, github)]),
            "A token file's size is not told",
        )
        self.assertEqual([k for k, p in found if p == "/var/log/short.log"], [], "A value under 12 characters")
        code, out = self.judge(doc, listed())
        self.assertEqual(code, 1, "Copies are faults")
        self.has(out, "/tmp/note: " + of_bot + ", it is not on the list")

    def test_a_secret_that_a_command_is_given(self):
        value = made(12) + "x" + made(12)
        lines = history_lines(value)
        for n, (_name, line) in enumerate(lines.items()):
            self.put(f"/home/u{n}/.bash_history", "ls -l\n" + line + "\n")
        self.put("/home/ubuntu/.bash_history", HARMLESS_HISTORY)
        self.environ(5, "tool", {}, "--pass" + "word", value)
        self.environ(6, "other", {}, "--token-file", "/etc/x/token", "--secret-name", "agentspace")
        found = self.found(self.collect())
        for n, name in enumerate(lines):
            with self.subTest(name):
                self.assertTrue(("secret-assignment", f"/home/u{n}/.bash_history") in found, "Missed: " + name)
        self.assertEqual(sorted(k for k, p in found if p == "/home/ubuntu/.bash_history"), [], "Harmless commands")
        self.assertTrue(("secret-assignment", "Command line of tool") in found, "A process's own command line")
        self.assertFalse(("secret-assignment", "Command line of other") in found, "A path and a name are no secrets")

    def test_a_secret_given_to_a_command_in_a_script_a_log_or_the_journal(self):
        value = made(12) + "x" + made(12)
        option = "--pass" + "word "
        files = {
            "/var/log/cloud-init-output.log": "+ tool login " + option + value + "\n",
            "/var/log/auth.log": "sudo: ubuntu : COMMAND=/usr/bin/tool login " + option + value + "\n",
            "/var/lib/cloud/instance/scripts/part-001": "sshpass -p " + value + " ssh u@h.test\n",
            "/var/lib/cloud/instance/user-data.txt": "  - curl -u bob:" + value + " https://h.test\n",
            "/srv/s/run": "#!/bin/sh\nmysql -u root -p" + value + " shop\n",
            "/srv/s/run.yml": "run: tool " + option + value + "\n",
            "/srv/s/run.sh": "echo hunter" + "2x | docker login --password-stdin\n",
        }
        for name, text in files.items():
            self.put(name, text)
        self.put("/var/log/old.1.gz", gzip.compress(("+ tool " + option + value + "\n").encode()))
        self.put("/var/log/wide.log", b"plain line\n" * 600 + ("+ tool " + option + value + "\r\n").encode("utf-16-le"))
        journal = self.path("journal.txt")
        with open(journal, "w") as f:
            f.write("COMMAND=/usr/bin/tool login " + option + value + "\n")
        found = self.found(self.collect(extra=("--journal", journal)))
        for name in (*files, "/var/log/old.1.gz", "/var/log/wide.log", "Journal"):
            with self.subTest(name):
                self.assertTrue(("secret-assignment", name) in found, "Missed: " + name)

    def test_a_usage_text_a_variable_or_a_message_in_a_script_or_a_log_is_no_secret(self):
        lines = (
            "\n".join(
                (
                    "tool --password <password>",
                    "tool --password PASSWORD",
                    "tool --password=...",
                    "usage: x [--token TOKEN]",
                    'tool --password "$PW"',
                    "tool --token $(cat /x/y)",
                    'f"--token {token}"',
                    "curl -u user:password http://h.test",
                    "error: --password option requires an argument",
                    "no --token given",
                    "systemctl --no-ask-password start foo",
                    "adduser --disabled-password builder",
                    "sudo -u ubuntu:staff ls",
                    'curl -u "$U:$P" http://h.test',
                    "sshpass -p <password> ssh h",
                    "Install: sshpass:arm64 (1.09)",
                    "tool --api-key <KEY>",
                )
            )
            + "\n"
        )
        self.put("/var/log/usage.log", lines)
        self.put("/srv/s/usage.sh", lines)
        journal = self.path("journal.txt")
        with open(journal, "w") as f:
            f.write(lines)
        self.assertEqual(sorted(self.found(self.collect(extra=("--journal", journal)))), [], "No secret is in these")

    def test_wide_text_after_a_files_start_is_read(self):
        value = made(30)
        self.put("/var/log/x.log", b"plain line\n" * 600 + ("API_" + "TOKEN=" + value + "\r\n").encode("utf-16-le"))
        self.put("/srv/far", b"a line\n" * (CHUNK // 3) + shapes()["github classic"][1].encode("utf-16-le"))
        found = self.found(self.collect())
        self.assertTrue(("secret-assignment", "/var/log/x.log") in found, "Appended after a plain start")
        self.assertTrue(("github-token", "/srv/far") in found, "Appended past the first block")

    def test_nodes_own_settings_are_read(self):
        at = "/home/ubuntu/.local/share/fnm/node-versions/v24.1.0/installation/"
        planted = shapes()["npm"][1]
        for name in ("etc/npmrc", "lib/node_modules/m/x", "bin/x", "include/x", "share/x"):
            self.put(at + name, planted)
        self.assertEqual(sorted(p for k, p in self.found(self.collect()) if k == "npm-token"), [at + "etc/npmrc"])

    def test_more_names_that_say_so(self):
        names = ("GH_PAT", "TS_AUTHKEY", "SSHPASS", "PASSPHRASE", "PRIVATE_KEY")
        for name in names:
            self.put("/etc/n/" + name, name + "=" + made(30) + "\n")
        self.environ(7, "tool", {name: made(30) for name in names})
        stores = ["/srv/k/a" + end for end in (".pfx", ".p12", ".p8", ".jks", ".keystore")]
        for store in stores:
            self.put(store, "x\n")
        found = self.found(self.collect())
        for name in names:
            with self.subTest(name):
                self.assertTrue(("secret-assignment", "/etc/n/" + name) in found, "Assignment missed: " + name)
                self.assertTrue(
                    ("environment-name", "Environment of tool, variable " + name) in found, "Variable: " + name
                )
        for store in stores:
            self.assertTrue(("secret-file", store) in found, "Not told by its name: " + store)

    def test_a_file_that_is_renamed_during_the_walk_is_read(self):
        planted = shapes()["github classic"][1]
        old = self.put("/srv/r/b", planted)
        self.put("/srv/r/a", "x\n")
        look = self.look_in_process()
        real_open = look.open

        def opening(path):
            if path == "/srv/r/a" and os.path.exists(old):
                os.rename(old, self.path("root/srv/r/c"))
            return real_open(path)

        look.open = opening
        doc = look.document()
        self.assertTrue(("github-token", "/srv/r/c") in self.found(doc), "Its new name is read")
        self.assertTrue("Gone before it was read: /srv/r/b" in doc["notes"], "Its old name is a note")

    def test_the_journals_messages_and_command_lines_are_both_read(self):
        value = made(30)
        look = self.look_in_process()
        look.root, asked = "/", []
        said = {"--output=cat": "a message\n", "--field=_CMDLINE": "tool --pass" + "word " + value + "\n"}

        class Child:
            def __init__(self, args, **_):
                asked.append(args[0] + " " + args[-1])
                self.stdout = io.BytesIO(said[args[-1]].encode())

            def wait(self, *_):
                return 0

            def poll(self):
                return 0

            def kill(self):
                pass

        real = look.module.subprocess.Popen
        look.module.subprocess.Popen = Child
        try:
            look.journal()
        finally:
            look.module.subprocess.Popen = real
        self.assertEqual(asked, ["journalctl --output=cat", "journalctl --field=_CMDLINE"])
        self.assertEqual([(f["kind"], f["place"]) for f in look.finds], [("secret-assignment", "Journal")])

    def test_a_name_that_holds_a_secret_is_told_without_it(self):
        self.put("/tmp/agentspace-" + "gh" + "p_" + made(70) + ".tar", "x\n")
        self.put("/tmp/agentspace-API_" + "TOKEN=" + made(40), "x\n")
        found = self.found(self.collect())
        self.assertTrue(("leftover", "/tmp/agentspace-<value>.tar") in found, "The name, without the value")
        self.assertTrue(
            ("leftover", "/tmp/agentspace-API_TOKEN=<value>") in found, "The name, without what it is given"
        )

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
        return listed(
            entry("^/home/ubuntu/\\.config/localswim/bot\\.env$", ["secret-assignment", "secret-file"], **more)
        )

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
        host = [
            a_find("private-key", "/etc/ssh/ssh_host_ed25519_key", "root", "0600", "root"),
            a_find("secret-assignment", "/home/ubuntu/.config/localswim/bot.env", "ubuntu", "0600", "ubuntu"),
            a_find("github-token", "/home/ubuntu/.config/agentspace/github.env", "ubuntu", "0600", "ubuntu"),
            a_find("aws-key-id", "/var/lib/cloud/instances/<i>/obj.pkl", "root", "0400", "root"),
        ]
        code, out = self.judge(document(host))
        self.assertEqual(code, 0, "A new Linux host's own places")
        self.has(out, "4 places on the list.")
        for place in (
            "/home/ubuntu/.claude/.credentials.json",
            "/home/ubuntu/.codex/auth.json",
            "/home/ubuntu/.config/gh/hosts.yml",
        ):
            code, out = self.judge(document(host + [a_find("secret-file", place, "ubuntu", "0600", "ubuntu")]))
            self.assertEqual(code, 1, "A sign-in on a host that nobody signed in on: " + place)
        rules = ["SYSTEM", "Administrators"]
        windows = [
            a_find("private-key", "C:\\ProgramData\\ssh\\ssh_host_rsa_key", "SYSTEM", ";".join(rules)),
            a_find(
                "secret-assignment", "C:\\Users\\agent\\.config\\localswim\\bot.env", "agent", "agent;Administrators"
            ),
            a_find(
                "git-credential-helper",
                "C:\\Program Files\\Git\\etc\\gitconfig",
                "SYSTEM",
                "SYSTEM;Administrators;Users",
            ),
        ]
        sign_in = a_find("auto-sign-in", "Registry Winlogon AutoAdminLogon", size="")
        self.assertEqual(self.judge(document(windows, "windows"), project=WINDOWS_PROJECT)[0], 0, "A new Windows host")
        self.assertEqual(
            self.judge(document(windows + [sign_in], "windows"), project="v0651-gpu-01a")[0], 0, "A GPU host"
        )
        self.assertEqual(
            self.judge(document(windows + [sign_in], "windows"), project=WINDOWS_PROJECT)[0],
            1,
            "Auto sign-in with no GPU",
        )
        for bad in (
            a_find("auto-sign-in", "Registry Winlogon DefaultPassword", size=""),
            a_find("secret-file", "C:\\Users\\agent\\.config\\localswim\\bot.env", "agent", "agent;Users"),
            a_find("secret-file", "C:\\Users\\agent\\.config\\localswim\\bot.env", "agent", ""),
            a_find("secret-file", "C:\\Users\\agent\\.config\\localswim\\bot.env", "other", "agent"),
        ):
            self.assertEqual(
                self.judge(document([bad], "windows"), project="v0651-gpu-01a")[0],
                1,
                "A fault: " + bad["place"] + " " + bad["mode"] + " " + bad["owner"],
            )

    def test_the_shipped_list_and_who_may_read_the_profiles_stores(self):
        local = "\\AppData\\Local\\Microsoft\\"
        stores = {
            "wpndatabase": local + "Windows\\Notifications\\wpndatabase.db-wal",
            "edge": local + "Edge\\User Data\\Default\\Secure Preferences",
            "hive": "\\NTUSER.DAT",
        }
        base = ["SYSTEM", "Administrators"]

        def code(place, readers, owner="SYSTEM"):
            doc = document([a_find("secret-assignment", place, owner, ";".join(readers))], "windows")
            return self.judge(doc, project=WINDOWS_PROJECT)[0]

        for store, tail in stores.items():
            with self.subTest(store):
                default = "C:\\Users\\Default" + tail
                self.assertEqual(code(default, base + ["Users", "Everyone"]), 0, "The profile that Windows ships")
                for user, place in (
                    ("Administrator", "C:\\Users\\Administrator" + tail),
                    ("agent", "C:\\Users\\agent" + tail),
                ):
                    self.assertEqual(code(place, base + [user]), 0 if (store, user) != ("hive", "agent") else 1, user)
                    for wide in ("Users", "Everyone"):
                        self.assertEqual(code(place, base + [wide]), 1, f"{wide} may read {user}'s")
                self.assertEqual(code("C:\\Users\\someone" + tail, base), 1, "Another profile's")
        hive = "C:\\Users\\Administrator\\ntuser.dat"  # Windows writes the logs' names so.
        for log in (".LOG1", ".LOG2"):
            with self.subTest(log):
                self.assertEqual(code(hive + log, [*base, "Administrator"]), 0, "What was last written to the hive")
                self.assertEqual(code(hive + log, [*base, "Users"]), 1, "Users may read it")
                self.assertEqual(code(hive + log, base, "agent"), 1, "Another owner's")
                for kind in ("private-key", "github-token", "aws-key-id", "jwt", "secret-file"):
                    doc = document([a_find(kind, hive + log, "SYSTEM", ";".join(base))], "windows")
                    self.assertEqual(self.judge(doc, project=WINDOWS_PROJECT)[0], 1, "A find of another kind: " + kind)
        for place in (hive + ".LOG3", hive + ".LOG1.bak", "C:\\Users\\Default\\NTUSER.DAT.LOG1"):
            self.assertEqual(code(place, base), 1, "Not on the list: " + place)
        system = "C:\\Windows\\System32\\config\\systemprofile" + stores["wpndatabase"]
        self.assertEqual(code(system, base), 0, "The system's own")
        self.assertEqual(code(system, base + ["Users"]), 1, "Users may read the system's")

    def test_the_lists_refusals(self):
        good = entry("^/etc/x$", "secret-file", owner="root", mode="0600")
        without = lambda key: {k: v for k, v in good.items() if k != key}
        bad = {
            "no reason": listed(without("reason")),
            "an empty reason": listed(dict(good, reason=" ")),
            "an unknown member": listed(dict(good, extra=1)),
            "an unknown part": dict(listed(), more=[]),
            "no mode for a file": listed(without("mode")),
            "no owner for a file": listed(without("owner")),
            "no anchor": listed(dict(good, place="/etc/x")),
            "everything": listed(dict(good, place="^.*$")),
            "every path": listed(dict(good, place="^/.*$")),
            "all of home": listed(dict(good, place="^/home/.*$")),
            "a kind there is not": listed(dict(good, kind="other")),
            "a system there is not": listed(dict(good, systems=["x"])),
            "both systems": listed(dict(good, systems=["arm", "win"])),
            "a skip of everything": listed(skip=[{"systems": ["arm"], "place": "^/", "reason": "x"}]),
            "a skip with no reason": listed(skip=[{"systems": ["arm"], "place": "^/snap/"}]),
            "cut": '{"skip": [], "places": [',
            "an unread entry with a mode and no owner": listed(dict(without("owner"), kind="unread")),
            "an entry that is unread and more, with no owner": listed(
                dict(without("owner"), kind=["unread", "leftover"])
            ),
            "a copy of a value": listed(dict(good, kind="a copy of /x's value")),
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
        self.assertEqual(
            asked["args"], ["script", PROJECT, "--timeout", "90", "--spool", self.path("spool")], "The call"
        )
        self.assertLess(asked["bytes"], 60000, "Past this bash keeps the text in a file on the host")
        self.assertEqual(self.keep(self.path("out.json"))["project"], PROJECT, "The project is kept")
        code, out, _ = self.run_program(
            [PYTHON, "-I", os.path.join(LIVE, "secret-places.py"), "judge", self.path("out.json")]
        )
        self.assertEqual(code, 1, "The planted token is a fault")
        self.has(out, "/srv/x: github-token, it is not on the list")

    def test_the_document_passes_the_mask(self):
        source = os.path.join(HERE, "live", "windows-fleet.py")
        spec = importlib.util.spec_from_file_location("fleet", source)
        assert spec and spec.loader
        fleet = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(fleet)
        for name, (_, text) in shapes().items():
            self.put("/home/ubuntu/token: " + name.replace(" ", "-"), text)
        self.put("/var/lib/cloud/instances/i-1234567890abcdef0/obj.pkl", "x\n")
        doc = self.collect()
        line = json.dumps(doc, separators=(",", ":"))
        masked = json.loads(fleet.mask(line))
        self.assertEqual(
            [(f["kind"], f["mode"], f["owner"]) for f in masked["finds"]],
            [(f["kind"], f["mode"], f["owner"]) for f in doc["finds"]],
            "The mask leaves the finds whole",
        )
        self.assertEqual(self.judge(masked, listed())[0], 1, "A masked document is judged")

    def test_refusals(self):
        self.standin(answer="")
        for name in (
            "agentspace",
            "v0651-arm-01",
            "v0651-arm-01m",
            "v651-arm-01a",
            "v0651-mac-01a",
            "v0651-arm-01a ",
            "xpired",
            "V0651-ARM-01A",
        ):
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
        failed = "SECRET-PLACES " + json.dumps(
            document([], sections=dict(document([])["sections"], walk="failed OSError"))
        )
        answers = {
            "nothing": {"answer": ""},
            "cut": {"answer": whole[:80]},
            "twice": {"answer": whole, "times": 2},
            "a failed exit": {"answer": whole, "exit": 1},
            "a failed part": {"answer": failed + "\n"},
            "too long": {"answer": "x" * 1000 + "\n", "times": 3001},
            "a crash": {"answer": "SECRET-PLACES-FAILED MemoryError\n", "exit": 3},
        }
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

    def look_win(self, prefix="", system="", access="", roots=True):
        # The folders without which the walk has failed.
        for folder in ("Users", "ProgramData", "Windows/Temp") if roots else ():
            os.makedirs(self.path("win", folder), exist_ok=True)
        given = (
            "$SecretPlacesSystem = @{" + system + "}\n"
            "$spAccess = @{" + access + "}\n"
            "$SecretPlacesAccess = { param($p) if ($spAccess.ContainsKey($p)) { $spAccess[$p] } "
            "else { @{ owner = 'agent'; readers = 'agent;Administrators' } } }\n"
        )
        self.standin(root="win", prefix=given + prefix)
        code, out, err = self.look(WINDOWS_PROJECT, "win.json")
        self.assertEqual((code, err), (0, ""), "The look: " + out)
        return self.keep(self.path("win.json"))

    def test_systemtemp_is_read_as_temp_is(self):
        self.put_win("Windows/SystemTemp/k.txt", shapes()["npm"][1])
        self.put_win("Windows/SystemTemp/old.zip", "x\n")
        found = self.found(self.look_win())
        self.assertTrue(("npm-token", "C:\\Windows\\SystemTemp\\k.txt") in found, "Not read")
        self.assertTrue(("leftover", "C:\\Windows\\SystemTemp\\old.zip") in found, "No leftover")

    def test_a_commands_secret_in_scripts_logs_and_systems_managers_folder(self):
        word = made(12) + "7q"
        ssm = "ProgramData/Amazon/SSM/InstanceData/i-made/document/orchestration/c1/"
        told = {
            "ProgramData/s.ps1": "Set-Thing\nnet user agent " + word + " /add\n",
            "ProgramData/t.cmd": "rem\r\n--pass" + "word " + word + "\r\n",
            "ProgramData/u.json": '{"run": "curl -u agent:' + word + ' https://x.invalid"}\n',
            "ProgramData/v.log": "+ tool login --auth-key " + word + "\n",
            "ProgramData/w.py": "ConvertTo-SecureString '" + word + "' -AsPlainText -Force\n",
            ssm + "RunShellScript/_script": "echo " + word + " | tool login --password-stdin\n",
            ssm + "RunPowerShellScript/stdout": "tool --to" + "ken " + word + "\n",
        }
        quiet = {
            "ProgramData/a.ps1": 'net user agent $password /add\nx --password "$word"\ncurl -u "${u}:${p}" y\n',
            "ProgramData/b.txt": "Usage: net user username password\n  --password <value>  --token TOKEN\n"
            "  --password Specifies the word\n  [--api-key KEY]\n",
            "ProgramData/c.py": "args += ['--auth-key=' + key]\n",
            "ProgramData/no.dat": "x --password " + word + "\n",
        }
        for name, text in dict(told, **quiet).items():
            self.put_win(name, text)
        sysprep = ssm + "RunSysprep/x/_script.ps1"
        self.put_win(sysprep, "net user builder " + word + "\n")
        found = self.found(
            self.look_win(
                system="cmdkey = 0",
                access="'C:\\"
                + sysprep.replace("/", "\\")
                + "' = @{ owner = 'SYSTEM'; readers = 'SYSTEM;Administrators' }",
            )
        )
        places = {p for k, p in found if k == "secret-assignment"}
        self.assertEqual(sorted(places), sorted("C:\\" + n.replace("/", "\\") for n in [*told, sysprep]))
        code, out = self.judged()[:2]
        self.assertEqual(code, 1, "The others are faults")
        self.lacks(out, "RunSysprep")

    def test_agentspaces_own_files_give_no_commands_secret(self):
        files = [os.path.join(at, n) for at, _, names in os.walk(os.path.join(REPO, "box", "windows")) for n in names]
        files.append(os.path.join(REPO, "infra", "agentspace.yaml"))
        listed_files = ", ".join(quoted(f) for f in files)
        out = self.ps(
            f"foreach ($f in @({listed_files})) {{ if (Test-SecretPlacesCommandSecret "
            "([IO.File]::ReadAllText($f)) $true) { Split-Path -Leaf $f } }\n"
        )
        self.assertEqual(out.strip(), "", "A false find")

    def test_text_that_turns_wide_after_the_start_is_read(self):
        token = shapes()["github classic"][1]
        lead = "plain line\n" * 600
        self.put_win("ProgramData/turns.log", lead.encode() + token.encode("utf-16-le"))
        self.put_win("ProgramData/later.log", b"a" * (CHUNK + 5000) + b"\n" + token.encode("utf-16-le"))
        self.put_win(
            "Users/agent/AppData/ConsoleHost_history.txt",
            lead.encode() + ("x --pass" + "word " + made(20) + "\n").encode("utf-16-le"),
        )
        found = self.found(self.look_win())
        for name in ("turns.log", "later.log"):
            self.assertTrue(("github-token", "C:\\ProgramData\\" + name) in found, "Missed: " + name)
        self.assertTrue(("secret-assignment", "C:\\Users\\agent\\AppData\\ConsoleHost_history.txt") in found, "History")

    def test_keys_and_npmrc_among_installed_programs(self):
        planted = shapes()
        public = "-----BEGIN CERTIFICATE-----\n" + "A" * 64 + "\n-----END CERTIFICATE-----\n"
        for name, text in {
            "nodejs/etc/npmrc": planted["npm"][1],
            "NICE/DCV/conf/a.pem": planted["private-key"][1],
            "NICE/DCV/b.pfx": "x\n",
            "Git/ssl/cacert.pem": public,
            "Git/bin/tool.exe": planted["npm"][1],
            "Amazon/x/c.yml": planted["npm"][1],
            "Amazon/x/d.conf": planted["npm"][1],
            "Amazon/x/e.toml": planted["npm"][1],
            "Amazon/x/f.pem": planted["private-key"][1],
        }.items():
            self.put_win("Program Files/" + name, text)
        found = self.found(self.look_win())
        at = "C:\\Program Files\\"
        for kind, name in (
            ("npm-token", "nodejs\\etc\\npmrc"),
            ("private-key", "NICE\\DCV\\conf\\a.pem"),
            ("secret-file", "NICE\\DCV\\b.pfx"),
            ("npm-token", "Amazon\\x\\c.yml"),
            ("npm-token", "Amazon\\x\\d.conf"),
            ("npm-token", "Amazon\\x\\e.toml"),
            ("private-key", "Amazon\\x\\f.pem"),
        ):
            self.assertTrue((kind, at + name) in found, "Not found: " + name)
        self.assertEqual(sorted(p for _, p in found if "cacert" in p or "tool.exe" in p), [])

    def test_a_programs_folder_that_cannot_be_listed_is_not_judged(self):
        self.put_win("ProgramData/x", "x\n")
        self.put_win("Program Files/Other/x", "x\n")
        shut = self.path("win", "Program Files", "Other")
        os.chmod(shut, 0)
        try:
            self.look_win(system="cmdkey = 0")
        finally:
            os.chmod(shut, 0o700)
        code, out, _ = self.judged()
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "C:\\Program Files\\Other\\ was not read")

    def test_more_names_that_say_a_secret(self):
        word = made(20)
        lines = (
            "SSH" + "PASS=" + word,
            "PASS" + "PHRASE=" + word,
            "PRIVATE" + "_KEY=" + word,
            "TS_AUTH" + "KEY=" + word,
            "GH_" + "PAT=" + word,
        )
        for n, line in enumerate(lines):
            self.put_win(f"ProgramData/n/{n}.env", line + "\n")
        for name in ("a.pfx", "b.p12", "c.jks"):
            self.put_win("ProgramData/" + name, "x\n")
        environment = ", ".join(
            f"@{{ scope = 'User'; name = '{n}'; value = '{word}' }}" for n in ("SSHPASS", "X_PASSPHRASE")
        )
        found = self.found(self.look_win(system=f"cmdkey = 0; environment = @({environment})"))
        for n in range(len(lines)):
            self.assertTrue(("secret-assignment", f"C:\\ProgramData\\n\\{n}.env") in found, f"Name {n}")
        for name in ("a.pfx", "b.p12", "c.jks"):
            self.assertTrue(("secret-file", "C:\\ProgramData\\" + name) in found, "Not named: " + name)
        for name in ("SSHPASS", "X_PASSPHRASE"):
            self.assertTrue(("environment-name", "User environment, variable " + name) in found, "Missed: " + name)

    def test_a_root_that_is_missing_or_shut(self):
        self.put_win("ProgramData/x", "x\n")
        notes = self.look_win(system="cmdkey = 0")["notes"]
        self.assertTrue("C:\\Windows\\Panther\\ is not there, so nothing of it was read" in notes, "No note")
        self.put("Windows/Panther/y", "x\n", 0o644, "win")
        os.chmod(self.path("win", "Windows", "Panther"), 0)
        os.remove(self.path("win.json"))
        try:
            found = self.found(self.look_win(system="cmdkey = 0"))
        finally:
            os.chmod(self.path("win", "Windows", "Panther"), 0o700)
        self.assertTrue(("unread", "C:\\Windows\\Panther\\") in found, "A shut root")
        for gone in ("Users", "ProgramData", "Windows/Temp"):
            shutil.rmtree(self.path("win", gone))
            os.remove(
                self.path("win.json"),
            ) if os.path.exists(self.path("win.json")) else None
            self.standin(root="win", prefix="$SecretPlacesSystem = @{ cmdkey = 0 }\n")
            code, out, _ = self.look(WINDOWS_PROJECT, "win.json")
            self.has(out, "walk (DirectoryNotFoundException)")
            self.assertEqual(code, 2, gone)
            os.makedirs(self.path("win", gone))

    def test_notes_of_what_was_not_looked_at(self):
        self.put_win("ProgramData/x", "x\n")
        system = (
            "cmdkey = 0; drives = @('D:\\', 'E:\\'); processes = @(@{ name = 'a'; command = '' }, "
            "@{ name = 'b'; command = 'b.exe' })"
        )
        notes = "\n".join(self.look_win(system=system)["notes"])
        for part in (
            "Other fixed drives, not read: 2",
            "SOFTWARE and SYSTEM hives were not searched",
            "Processes whose command line could not be read, or is empty: 1",
        ):
            self.has(notes, part)

    def test_every_shape_and_what_is_no_secret(self):
        planted = shapes()
        for n, (_name, (_kind, text)) in enumerate(planted.items()):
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
        self.assertEqual(
            sorted(p for _, p in found if p.startswith(("C:\\ProgramData\\harmless", "C:\\ProgramData\\repo"))),
            [],
            "What is no secret, and agentspace's own files",
        )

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
        system = (
            "processes = @(@{ name = 'tool.exe'; command = 'tool.exe --password " + made(20) + "' }); "
            "services = @(@{ name = 'svc'; command = 'svc.exe " + planted["slack"][1].strip() + "' }); "
            "tasks = @(@{ name = 'job'; command = 'x.exe " + planted["github fine"][1].strip() + "' }); "
            "environment = @(@{ scope = 'Machine'; name = 'API_TOKEN'; value = '" + made(20) + "' }, "
            "@{ scope = 'User'; name = 'EMPTY_SECRET'; value = '' }); "
            "winlogon = @{ auto = '1'; password = $true }; cmdkey = 2"
        )
        doc = self.look_win(system=system)
        found = self.found(doc)
        for one in (
            ("secret-assignment", bot),
            ("secret-file", bot),
            ("git-credential-helper", "C:\\Program Files\\Git\\etc\\gitconfig"),
            ("leftover", "C:\\Windows\\Temp\\setup.zip"),
            ("leftover", "C:\\Windows\\Temp\\agentspace-<value>.zip"),
            ("leftover", "C:\\relay\\old.tar.gz"),
            ("leftover", "C:\\Users\\agent\\.agentspace-system"),
            ("jwt", "C:\\Windows\\System32\\config\\systemprofile\\h.txt"),
            ("dpapi-file", "C:\\ProgramData\\agentspace\\blob"),
            ("secret-assignment", "Command line of tool.exe"),
            ("slack-token", "Command line of service svc"),
            ("github-token", "Arguments of task job"),
            ("environment-name", "Machine environment, variable API_TOKEN"),
            ("auto-sign-in", "Registry Winlogon AutoAdminLogon"),
            ("auto-sign-in", "Registry Winlogon DefaultPassword"),
            ("stored-credential", "Cmdkey's entries"),
        ):
            self.assertTrue(one in found, "Not found: " + " ".join(one))
        places = {p for _, p in found}
        self.assertFalse(
            any(p.startswith(("C:\\Program Files\\Other", "C:\\Windows\\System32\\drivers")) for p in places),
            "A skipped tree was read",
        )
        self.assertFalse(any("EMPTY_SECRET" in p for p in places), "A variable with no value")

    def test_a_listed_place_and_one_that_others_may_read(self):
        self.put_win("Users/agent/.config/localswim/bot.env", "LOCALSWIM_" + "TOKEN=" + made(32) + "\n")
        judge = [PYTHON, "-I", os.path.join(LIVE, "secret-places.py"), "judge", self.path("win.json")]
        self.look_win(system="cmdkey = 0")
        code, out, _ = self.run_program(judge)
        self.assertEqual(code, 0, "A listed place")
        os.remove(self.path("win.json"))
        bot = quoted("C:\\Users\\agent\\.config\\localswim\\bot.env")
        self.look_win(
            system="cmdkey = 0", access=bot + " = @{ owner = 'agent'; readers = 'agent;Administrators;Users' }"
        )
        code, out, _ = self.run_program(judge)
        self.assertEqual(code, 1, "Others may read it")
        self.has(out, "bot.env: secret-assignment, Users may read it, past agent, Administrators")

    def ps(self, code):
        """The collector's own functions, for what a whole run cannot make happen. Gives what was printed."""
        script = self.path("part.ps1")
        with open(script, "w") as f:
            f.write(
                "$ErrorActionPreference = 'Stop'; $SecretPlacesNoMain = $true\n"
                f". {quoted(os.path.join(LIVE, 'secret-places-windows.ps1'))}\n"
                "$state = @{ Clock = [Diagnostics.Stopwatch]::StartNew() }\n"
                "$have = [Collections.Generic.HashSet[string]]::new()\n"
                "$missed = [Collections.Generic.HashSet[string]]::new()\n" + code
            )
        status, out, err = self.run_program([PWSH, "-NoProfile", "-NonInteractive", "-File", script])
        self.assertEqual((status, err), (0, ""), "The part's run: " + err[:600])
        return out

    def packed(self, data, form, setting=""):
        """What a packed stream's reading could not read, under a bound that the test sets."""
        with open(self.path("part.bin"), "wb") as f:
            f.write(data)
        return self.ps(
            f"{setting}\n$data = [IO.MemoryStream]::new([IO.File]::ReadAllBytes({quoted(self.path('part.bin'))}))\n"
            f"Search-SecretPlacesPacked $state $data '{form}' $have $missed ([long[]]@($spMostUnpacked)) 1\n"
            "$missed -join '; '"
        )

    def test_an_archive_with_too_many_files_or_past_the_bound(self):
        few, three = "$spMostMembers = 3", {f"f{n}": "x\n" for n in range(9)}
        self.has(self.packed(zip_of(three), "zip", few), "it holds more files than are opened")
        self.has(self.packed(tar_of(three), "tar", few), "it holds more files than are opened")
        self.has(self.packed(ar_of(dict.fromkeys(three, b"x\n")), "ar", few), "it holds more files than are opened")
        small = "$spMostUnpacked = 1000; $spPastBound = 'past the bound'"
        big = bytes(random.Random(4).randbytes(3 << 20))  # More than one of the reading's chunks.
        self.has(self.packed(zip_of({"a": big}), "zip", small), "past the bound")
        self.has(self.packed(gzip.compress(big), "gzip", small), "past the bound")
        self.has(self.packed(loose(big), "zlib", small), "past the bound")
        self.assertEqual(self.packed(zip_of(three), "zip").strip(), "", "All of it is read")

    def test_a_format_that_is_not_opened_or_is_cut_is_not_judged(self):
        body = bytes(random.Random(2).randbytes(30000))
        shut = dict(
            SHUT,
            lzma=lzma.compress(b"x\n", format=lzma.FORMAT_ALONE),
            pack=pack_of([(3, b"x\n")]),
            flat=zlib.compress(b"no git object\n"),
        )
        for name, data in shut.items():
            self.put_win("ProgramData/shut-" + name, data)
        cut = {
            "object": loose(body)[:-9000],
            "ar": ar_of({"a": body})[:-9000],
            "carried": b"#!/bin/sh\nexit\n" + gzip.compress(body)[:12] + b"\xde\xad" * 9,
            "carried-zip": b"#!/bin/sh\nexit\n" + zip_of({"a": "x\n" * 99})[:-30],
            "carried-xz.sh": b"#!/bin/sh\nexit\n" + lzma.compress(b"x\n"),
            # .NET opens this as a zip with no file in it, and says nothing.
            "prefixed-zip": b"PK\x03\x04" + b"\0" * 40 + zip_of({"a": "x\n" * 99}),
        }
        for name, data in cut.items():
            self.put_win("ProgramData/cut-" + name, data)
        self.look_win(system="cmdkey = 0")
        out = self.judged()[1]
        for name in shut:
            with self.subTest(name):
                expected = "it is no git object" if name == "flat" else "its format is not opened"
                self.has(out, f"C:\\ProgramData\\shut-{name} was not read: {expected}")
        for name, why in (
            ("object", "it is damaged or cut"),
            ("ar", "it is damaged or cut"),
            ("carried", "it carries a packed file that is damaged or cut"),
            ("carried-zip", "it carries a zip that is damaged or cut"),
            ("carried-xz.sh", "it carries a packed file that is not opened"),
            ("prefixed-zip", "it is damaged or cut"),
        ):
            with self.subTest(name):
                self.has(out, f"C:\\ProgramData\\cut-{name} was not read: {why}")

    def test_what_ar_git_and_a_script_or_a_program_keep_is_read(self):
        planted = shapes()
        token = lambda name: planted[name][1].encode()
        for name, body in carriers(planted).items():
            self.put_win("ProgramData/carried/" + name, body)
        self.put_win("ProgramData/chance.exe", b"MZ" + CHANCE)
        self.put_win("ProgramData/chance-end.exe", b"MZ" + CHANCE_END)
        self.put_win("ProgramData/a.deb", ar_of({"data.tar.gz": gzip.compress(tar_of({"x": token("github classic")}))}))
        self.put_win("ProgramData/object", loose(token("slack")))
        self.put_win("ProgramData/packed-object", loose(gzip.compress(token("npm"))))
        self.put_win("ProgramData/objects.tar.gz", gzip.compress(tar_of({"o": loose(token("openai"))})))
        self.put_win("Users/agent/lib.a", ar_of({"one.o": b"MZ" + b"\0" * 9}))
        found = self.found(self.look_win(system="cmdkey = 0"))
        for name, kind in CARRIED.items():
            with self.subTest(name):
                if name != "script-xz":  # .NET opens no xz, so it is told as not read.
                    self.assertTrue((kind, "C:\\ProgramData\\carried\\" + name) in found, "Not found: " + name)
        for kind, name in (
            ("github-token", "a.deb"),
            ("slack-token", "object"),
            ("npm-token", "packed-object"),
            ("openai-key", "objects.tar.gz"),
        ):
            self.assertTrue((kind, "C:\\ProgramData\\" + name) in found, "Not found: " + name)
        self.assertEqual(
            [p for k, p in found if k == "unread"],
            ["C:\\ProgramData\\carried\\script-xz"],
            "All the others are read whole",
        )
        self.assertEqual(
            sorted(p for k, p in found if k == "leftover"),
            ["C:\\ProgramData\\objects.tar.gz"],
            "No git object or static library is a leftover",
        )

    def test_git_settings_cmdkey_and_a_token_files_size(self):
        self.put_win("ProgramData/x", "x\n")
        self.put("Program Files/Git/etc/gitconfig", "x\n", 0, "win")
        self.put_win("Users/agent/.config/localswim/bot.env", gzip.compress(b"x\n"))
        doc = self.look_win(system="cmdkey = -1")
        out = self.judged()[1]
        self.has(out, "Program Files\\Git\\etc\\gitconfig was not read: its git settings could not be read")
        self.has(out, "Not judged: Cmdkey's entries was not read: cmdkey did not list them")
        sizes = [f["size"] for f in doc["finds"] if f["place"].endswith("\\bot.env")]
        self.assertEqual(sizes, [""] * len(sizes), "A token file's size")
        self.assertTrue(sizes, "The token file is a find")

    def test_a_size_is_told_only_for_what_is_left_over_or_was_not_read(self):
        self.put_win("ProgramData/a.pem", shapes()["github classic"][1])
        self.put_win("ProgramData/b", gzip.compress(b"x\n"))
        self.put_win("ProgramData/large.bin", b"\0" * ((32 << 20) + 1))
        doc = self.look_win(system="cmdkey = 0")
        sizes = {(f["kind"], f["place"].rsplit("\\", 1)[-1]): f["size"] for f in doc["finds"]}
        self.assertEqual([sizes["github-token", "a.pem"], sizes["secret-file", "a.pem"]], ["", ""], "No size")
        self.assertTrue(sizes["leftover", "b"] and sizes["unread", "large.bin"], "Sizes of these two kinds")

    def test_the_folders_of_set_up_logs_and_agents_are_read(self):
        planted = shapes()["github classic"][1]
        read = [
            "Windows/System32/Sysprep/unattend.xml",
            "Windows/Setup/Scripts/SetupComplete.cmd",
            "Windows/System32/LogFiles/a/b.log",
            "Windows/debug/NetSetup.LOG",
            "ProgramData/Microsoft/DiagnosticLogCSP/Collectors/trace.etl",
            "Program Files/Amazon/SSM/a.log",
            "Program Files/Amazon/x/config.json",
            "Program Files/Amazon/x/y.ps1",
            "Program Files/Amazon/x/a.log.1",
            "Program Files (x86)/Amazon/b.XML",
            "Program Files/Amazon/n.txt",
        ]
        passed = [
            "Windows/System32/drivers/x.log",
            "Windows/Setup/State/x.ini",
            "Windows/System32/config/x",
            "ProgramData/Microsoft/DiagnosticLogCSP/Collectors/DeviceProvisioning-OOBE-Diagnostics-GetLogs.cab",
            "Program Files/Amazon/SSM/agent.exe",
            "Program Files/Amazon/x/noextension",
            "Program Files/Other/a.log",
        ]
        for name in read + passed:
            self.put_win(name, planted)
        found = self.found(self.look_win(system="cmdkey = 0"))
        seen = {p for k, p in found if k == "github-token"}
        for name in read:
            with self.subTest(name):
                self.assertTrue("C:\\" + name.replace("/", "\\") in seen, "Not read: " + name)
        self.assertEqual(len(seen), len(read), "Only these are read")

    def literals(self):
        """PowerShell that gives a secret as it is written, by a name."""
        word = "Zq!" + made(14)
        return {
            "assignment": "$password = '" + word + "'",
            "double quoted": '$apiKey = "' + word + '"',
            "a property": "$x.ClientSecret = '" + word + "'",
            "a variable of the host": "$env:GH_TOKEN='" + word + "'",
            "a table": "@{ Passwd = '" + word + "' }",
            "a key": "$h['api_key'] = '" + word + "'",
            "single quoted dollar": "$plainPassword = 'pa$" + word + "'",
            "a doubled quote": "$token = 'Ab''" + word + "'",
            "net user": "net user agent " + word,
            "net user add": 'net.exe user /add "a b" "' + word + '" /y',
            "net by its path": '& "C:\\Windows\\System32\\net1.exe" user agent ' + word,
            "secure string": "ConvertTo-SecureString '" + word + "' -AsPlainText -Force",
            "secure string named": 'ConvertTo-SecureString -AsPlainText -Force -String "' + word + '"',
            "secure string piped": "$s = '" + word + "' | ConvertTo-SecureString -AsPlainText -Force",
        }

    HARMLESS_CODE = (
        "$password = $securePassword",
        "$password = New-Password 20",
        '$password = "$env:COMPUTERNAME-$id"',
        "$password = [System.Web.Security.Membership]::GeneratePassword(20, 4)",
        "$passwordPtr = [IntPtr]::Zero",
        "$tokenType = 'System.Security.SecureString'",
        "$token = '{0}-{1}-{2}'",
        "$secret = '<the secret>'",
        "$passwordPrompt = 'Type it here'",
        "$password = 'Enter the password for agent:'",
        "$tokenName = 'agentspace-bot'",
        "$SecretId = 'agentspace-bot-1'",
        "$tokenPath = 'C:\\ProgramData\\x\\token'",
        "$token = 'LOCALSWIM_TOKEN'",
        "$x.PublicKeyToken = '31bf3856ad364e35'",
        "if ($l.StartsWith('LOCALSWIM_TOKEN=', $o)) { $t = $l.IndexOf('=') }",
        "$token = 'https://h.test/token'",
        "$secret = 'short'",
        "net user agent $password",
        "net user agent *",
        "net user agent /delete",
        "# net user accounts are made by the set-up",
        "net user agent (New-Password)",
        "ConvertTo-SecureString $plain -AsPlainText -Force",
        "ConvertTo-SecureString 'Zq0123456789abcdef'",
        'ConvertTo-SecureString "$plain" -AsPlainText -Force',
        "tailscale up --auth-key=file:$keyPath",
    )

    def logged(self, texts):
        given = ", ".join(f"@{{ text = {quoted(text)}; from = 's{n}' }}" for n, text in enumerate(texts))
        found = self.found(
            self.look_win(system=f"cmdkey = 0; 'powershell-log' = @{{ texts = @({given}); cut = $false }}")
        )
        return {int(p.rsplit(" of s", 1)[1]) for k, p in found if k == "secret-assignment" and "script block log" in p}

    def test_a_literal_in_the_script_block_log_is_told(self):
        self.put_win("ProgramData/x", "x\n")
        planted = self.literals()
        told = self.logged(planted.values())
        for n, name in enumerate(planted):
            with self.subTest(name):
                self.assertTrue(n in told, "Missed: " + name)

    def test_code_in_the_script_block_log_is_no_secret(self):
        self.put_win("ProgramData/x", "x\n")
        self.assertEqual(
            [self.HARMLESS_CODE[n] for n in sorted(self.logged(self.HARMLESS_CODE))], [], "Told as secrets"
        )

    def test_agentspaces_own_powershell_in_the_log_is_no_secret(self):
        self.put_win("ProgramData/x", "x\n")
        sources = []
        for folder, _, names in os.walk(os.path.join(REPO, "box")):
            sources += [os.path.join(folder, n) for n in sorted(names) if n.endswith(".ps1")]
        sources.append(os.path.join(REPO, "infra", "agentspace.yaml"))
        texts = []
        for source in sources:
            with open(source, encoding="utf-8-sig") as f:
                texts.append(f.read())
        self.assertGreater(len(texts), 25, "The sources are there")
        self.assertEqual([os.path.basename(sources[n]) for n in sorted(self.logged(texts))], [], "Told as secrets")

    def test_the_commands_that_give_a_password_in_histories_and_command_lines(self):
        planted = {name: text for name, text in self.literals().items() if name.startswith(("net ", "secure"))}
        history = "Users/u{}/AppData/Roaming/Microsoft/Windows/PowerShell/PSReadLine/ConsoleHost_history.txt"
        for n, line in enumerate(planted.values()):
            self.put_win(history.format(n), line + "\n")
        self.put_win(history.format(99), "\n".join(x for x in self.HARMLESS_CODE if x.startswith(("net ", "Convert"))))
        processes = ", ".join(f"@{{ name = 'p{n}'; command = {quoted(c)} }}" for n, c in enumerate(planted.values()))
        found = self.found(self.look_win(system=f"cmdkey = 0; processes = @({processes})"))
        for n, name in enumerate(planted):
            with self.subTest(name):
                self.assertTrue(
                    ("secret-assignment", "C:\\" + history.format(n).replace("/", "\\")) in found, "History"
                )
                self.assertTrue(("secret-assignment", f"Command line of p{n}") in found, "Command line")
        self.assertFalse(any("\\u99\\" in p for _, p in found), "Harmless commands")

    def test_the_classic_log_and_the_services_variables(self):
        step = "C:\\x\\orchestration\\ab-1\\RunShellScript\\_script.ps1"
        word = "Zq!" + made(14)
        stubs = f"""
function Get-WinEvent {{ param([hashtable]$FilterHashtable, [int]$MaxEvents)
  if ($FilterHashtable.LogName -ceq 'Windows PowerShell') {{
    if (($FilterHashtable.Id -join ',') -cne '400,800') {{ throw 'ids' }}
    @{{ Properties = @(@{{ Value = 'Available' }}, @{{ Value = {quoted("HostApplication=powershell -File " + step)} }},
        @{{ Value = {quoted("x.exe --password " + word)} }}) }}
  }} elseif ($FilterHashtable.LogName -like 'Microsoft*') {{
    1..$MaxEvents | ForEach-Object {{ @{{ Properties = @(0, 0, @{{ Value = 'Get-Date' }}, 0, @{{ Value = '' }}) }} }}
  }}
}}
function Get-ChildItem {{
  $key = [pscustomobject]@{{ PSChildName = 'svc' }}
  $key | Add-Member -MemberType ScriptMethod -Name GetValue -Value {{ 'PLAIN=1'; 'API_TOKEN={word}' }} -PassThru
}}
"""
        out = self.ps(
            stubs + "$spMostEvents = 3\n$log = Get-SecretPlacesLogTexts\n"
            "$classic = @($log.texts | Where-Object classic)\n"
            '"cut $($log.cut) texts $($log.texts.Count) classic $($classic.Count) from $($classic[0].from)"\n'
            '"command $(Test-SecretPlacesCommandSecret ($classic[0].text -split "`n")[2])"\n'
            'Get-SecretPlacesServiceVariables | ForEach-Object { "$($_.scope)|$($_.name)|$($_.value.Length)" }\n'
        )
        self.assertEqual(
            out.split("\n")[:4],
            [
                "cut True texts 4 classic 1 from RunShellScript",
                "command True",
                "Service svc|PLAIN|1",
                f"Service svc|API_TOKEN|{len(word)}",
            ],
        )
        self.put_win("ProgramData/x", "x\n")
        texts = f"@(@{{ text = {quoted('x --password ' + word)}; from = 'S'; classic = $true }})"
        system = (
            f"cmdkey = 0; 'powershell-log' = @{{ texts = {texts}; cut = $false }}; environment = @("
            f"@{{ scope = 'Service svc'; name = 'API_TOKEN'; value = '{word}' }}, @{{ unread = 2 }})"
        )
        found = self.found(self.look_win(system=system))
        for one in (
            ("secret-assignment", "PowerShell's classic log of S"),
            ("environment-name", "Service svc environment, variable API_TOKEN"),
            ("unread", "Services' registry keys"),
        ):
            self.assertTrue(one in found, "Not found: " + " ".join(one))

    def test_a_missing_powershell_7_log_is_told_and_another_missing_log_fails(self):
        def read(name, error):
            stub = f"""
function Get-WinEvent {{ param([hashtable]$FilterHashtable, [int]$MaxEvents)
  if ($FilterHashtable.LogName -ceq '{name}') {{
    throw [Management.Automation.ErrorRecord]::new([Exception]::new('made up'),
      '{error},Microsoft.PowerShell.Commands.GetWinEventCommand', 'ObjectNotFound', $null)
  }}
  @{{ Properties = @(0, 0, @{{ Value = 'Get-Date' }}, 0, @{{ Value = '' }}) }}
}}
"""
            return self.ps(
                stub + "try { $log = Get-SecretPlacesLogTexts\n"
                '"texts $($log.texts.Count) cut $($log.cut) absent $($log.absent)" }\n'
                "catch { \"failed $($_.FullyQualifiedErrorId -replace ',.*')\" }\n"
            ).strip()

        seven, others = "PowerShellCore/Operational", ("Microsoft-Windows-PowerShell/Operational", "Windows PowerShell")
        self.assertEqual(read(seven, "NoMatchingLogsFound"), "texts 2 cut False absent True")
        for name in others:
            self.assertEqual(read(name, "NoMatchingLogsFound"), "failed NoMatchingLogsFound", name)
        for name in (seven, *others):
            self.assertEqual(read(name, "NoMatchingEventsFound"), "texts 2 cut False absent False", name)

    def test_a_document_says_that_the_host_has_no_powershell_7_log(self):
        self.put_win("ProgramData/x", "x\n")
        note = "The host has no PowerShellCore/Operational, PowerShell 7's log, so nothing of it was read"
        for more, times in (("; absent = $true", 1), ("; absent = $false", 0), ("", 0)):
            with self.subTest(more):
                system = "cmdkey = 0; 'powershell-log' = @{ texts = @('Get-Date'); cut = $false" + more + " }"
                doc = self.look_win(system=system)
                code, out, _ = self.judged()
                os.remove(self.path("win.json"))
                self.assertEqual((doc["notes"].count(note), doc["finds"]), (times, []))
                self.assertEqual(doc["sections"]["powershell-log"], "ok")
                self.assertEqual((code, out.count("Note: " + note)), (0, times), "A clean host stays clean")

    def test_every_document_says_that_no_process_environment_was_read(self):
        self.put_win("ProgramData/x", "x\n")
        self.assertTrue(
            "A process's own environment cannot be read on Windows, so none was"
            in self.look_win(system="cmdkey = 0")["notes"],
            "The note",
        )

    def judged(self):
        return self.run_program([PYTHON, "-I", os.path.join(LIVE, "secret-places.py"), "judge", self.path("win.json")])

    def test_what_was_not_read_is_not_judged(self):
        self.put_win("ProgramData/large.bin", b"\0" * ((32 << 20) + 1))
        self.put("ProgramData/locked", "x\n", 0, "win")
        self.put_win("pagefile.sys", b"\0" * ((32 << 20) + 1))
        self.put_win("ProgramData/cut", gzip.compress(random.Random(1).randbytes(200000))[:-200])
        self.put_win("ProgramData/shut", b"7z\xbc\xaf\x27\x1c" + b"\0" * 40)
        self.put_win("ProgramData/deep", gzip.compress(tar_of({"a.gz": gzip.compress(gzip.compress(b"x\n"))})))
        for n in range(105):
            self.put("ProgramData/many/" + f"{n:03}", "x\n", 0, "win")
        self.look_win(system="cmdkey = 0")
        code, out, _ = self.judged()
        self.assertEqual(code, 1, "The packed files are leftovers")
        self.has(out, "C:\\ProgramData\\cut was not read: it is damaged or cut")
        self.has(out, "C:\\ProgramData\\shut was not read: its format is not opened")
        self.has(out, "C:\\ProgramData\\deep was not read: an archive inside an archive inside it is not opened")
        self.has(out, "more places were not read")
        self.lacks(out, "Not judged: C:\\pagefile.sys")

    def test_a_large_and_a_locked_file_alone_are_not_judged(self):
        self.put_win("ProgramData/read", "x\n")
        self.put_win("ProgramData/large.bin", b"\0" * ((32 << 20) + 1))
        self.put("ProgramData/locked", "x\n", 0, "win")
        self.look_win(system="cmdkey = 0")
        code, out, _ = self.judged()
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "C:\\ProgramData\\large.bin was not read: past the size limit of 32 MiB")
        self.has(out, "C:\\ProgramData\\locked was not read: it could not be read")

    def test_packed_files_and_the_set_ups_folder(self):
        planted = shapes()
        for name, body in packed_formats().items():
            self.put_win("ProgramData/plain-" + name, body)
        self.put_win("ProgramData/one", zip_of({"a": planted["github classic"][1]}))
        self.put_win("ProgramData/two", gzip.compress(tar_of({"in.gz": gzip.compress(planted["npm"][1].encode())})))
        self.put_win("ProgramData/five", tar_of({"in.zip": zip_of({"a": planted["anthropic"][1]})}))
        self.put_win("ProgramData/.agentspace-setup.AbCdEf1234/setup.ps1", "x\n")
        found = self.found(self.look_win(system="cmdkey = 0"))
        for name in packed_formats():
            with self.subTest(name):
                self.assertTrue(("leftover", "C:\\ProgramData\\plain-" + name) in found, "First bytes: " + name)
        for kind, name in (
            ("github-token", "one"),
            ("npm-token", "two"),
            ("anthropic-key", "five"),
            ("leftover", ".agentspace-setup.AbCdEf1234"),
        ):
            self.assertTrue((kind, "C:\\ProgramData\\" + name) in found, "Not found: " + name)

    def test_variables_copies_and_commands(self):
        planted = shapes()["github classic"][1].strip().split()[1]
        bot, hub, short = made(30), made(30), made(9)
        source = "C:\\Users\\agent\\.config\\localswim\\bot.env"
        yml = "C:\\Users\\agent\\.config\\agentspace\\gh\\hosts.yml"
        self.put_win("Users/agent/.config/localswim/bot.env", "LOCALSWIM_" + "TOKEN=" + bot + "\n")
        self.put_win("Users/agent/.config/agentspace/gh/hosts.yml", "github.com:\n    oauth_" + "token: " + hub + "\n")
        self.put_win("ProgramData/note", f"see {bot} and {hub}\n")
        self.put_win("Users/u0/.config/localswim/bot.env", "LOCALSWIM_" + "TOKEN=" + short + "\n")
        self.put_win("ProgramData/short", short + "\n")
        lines = history_lines(made(12) + "x" + made(12))
        history = "AppData/Roaming/Microsoft/Windows/PowerShell/PSReadLine/ConsoleHost_history.txt"
        for n, line in enumerate(lines.values()):
            self.put_win(f"Users/u{n}/{history}", line + "\n")
        self.put_win("Users/agent/.bash_history", HARMLESS_HISTORY)
        secret = {name: made(20) for name in ("MY_PAT", "DB_CONNECTION_STRING", "BASIC_AUTH", "AWS_CREDENTIALS")}
        harmless = {"PATH": "C:\\Windows;C:\\x", "TOKEN_FILE": "C:\\x\\y", "AUTH_MODE": "oauth-device"}
        variables = dict(secret, DATA=planted, COPIED=bot, **harmless)
        environment = ", ".join(
            "@{ scope = 'User'; name = " + quoted(k) + "; value = " + quoted(v) + " }" for k, v in variables.items()
        )
        system = (
            f"cmdkey = 0; environment = @({environment}); "
            "processes = @(@{ name = 'tool.exe'; command = 'tool.exe --token " + made(20) + "' })"
        )
        found = self.found(self.look_win(system=system))
        for name in secret:
            with self.subTest(name):
                self.assertTrue(("environment-name", "User environment, variable " + name) in found, "Missed: " + name)
        for name in harmless:
            with self.subTest(name):
                self.assertFalse(("environment-name", "User environment, variable " + name) in found, "Told: " + name)
        for one in (
            ("github-token", "User environment, variable DATA"),
            (f"a copy of {source}'s value", "User environment, variable COPIED"),
            (f"a copy of {source}'s value", "C:\\ProgramData\\note"),
            (f"a copy of {yml}'s value", "C:\\ProgramData\\note"),
            ("secret-assignment", "Command line of tool.exe"),
        ):
            self.assertTrue(one in found, "Not found: " + " ".join(one))
        for n, name in enumerate(lines):
            with self.subTest(name):
                self.assertTrue(
                    ("secret-assignment", f"C:\\Users\\u{n}\\" + history.replace("/", "\\")) in found, "Missed: " + name
                )
        self.assertEqual(sorted(k for k, p in found if p == "C:\\Users\\agent\\.bash_history"), [], "Harmless commands")
        self.assertEqual([k for k, p in found if p == "C:\\ProgramData\\short"], [], "A value under 12 characters")

    def test_agentspaces_own_folder_and_the_script_block_log(self):
        planted = shapes()
        for name in ("Program Files/agentspace", "Program Files (x86)/agentspace"):
            self.put_win(name + "/kept.txt", planted["github classic"][1])
        self.put_win("Program Files/Other/example", planted["npm"][1])
        log = quoted(planted["slack"][1].strip())
        system = "cmdkey = 0; 'powershell-log' = @{ texts = @('Get-Date', " + log + "); cut = $false }"
        found = self.found(self.look_win(system=system))
        for one in (
            ("github-token", "C:\\Program Files\\agentspace\\kept.txt"),
            ("github-token", "C:\\Program Files (x86)\\agentspace\\kept.txt"),
            ("slack-token", "PowerShell's script block log"),
        ):
            self.assertTrue(one in found, "Not found: " + " ".join(one))
        self.assertFalse(("npm-token", "C:\\Program Files\\Other\\example") in found, "Another program's folder")
        _code, out, _ = self.judged()
        self.has(out, "Note: The other event logs, in C:\\Windows\\System32\\winevt\\Logs, were not read")

    def test_the_script_block_log_tells_whose_script_it_is_and_takes_no_code_for_a_secret(self):
        self.put_win("ProgramData/x", "x\n")
        code = quoted("$x.PublicKeyToken = '31bf3856" + "ad364e35'; $plainPassword = $securePassword")
        literal = quoted("$plainPassword = 'Zq" + made(18) + "'")
        option = quoted("tool --password " + made(20))
        texts = (f"@{{ text = {code}; from = 'RunShellScript' }}", f"@{{ text = {option}; from = 'RunSysprep' }}")
        system = "cmdkey = 0; 'powershell-log' = @{ texts = @(%s); cut = $false }"
        found = self.found(self.look_win(system=system % ", ".join(texts)))
        self.assertEqual(
            sorted(p for _k, p in found if "script block log" in p), ["PowerShell's script block log of RunSysprep"]
        )
        self.assertEqual(self.judged()[0], 0, "Amazon's own step")
        texts = f"@{{ text = {option}; from = 'RunShellScript' }}"
        os.remove(self.path("win.json"))
        self.look_win(system=system % texts)
        self.assertEqual(self.judged()[0], 1, "Another step's command")
        os.remove(self.path("win.json"))
        self.look_win(system=system % f"@{{ text = {literal}; from = 'RunShellScript' }}")
        self.assertEqual(self.judged()[0], 1, "Another step's literal")

    def test_a_programs_words_cost_no_time_and_hide_no_assignment(self):
        self.put_win(
            "ProgramData/words.exe", "\0token secret password api_key " * 100000 + "db_password = '" + made(20) + "'\n"
        )
        self.put_win(
            "ProgramData/assembly.txt", "Version=10.0, Culture=neutral, PublicKeyToken=31bf3856" + "ad364e35\n"
        )
        began = time.monotonic()
        found = self.found(self.look_win())
        self.assertLess(time.monotonic() - began, 30)
        self.assertTrue(("secret-assignment", "C:\\ProgramData\\words.exe") in found)
        self.assertEqual([k for k, p in found if p == "C:\\ProgramData\\assembly.txt"], [])

    def test_a_cut_script_block_log_is_not_judged(self):
        self.put_win("ProgramData/x", "x\n")
        self.look_win(system="cmdkey = 0; 'powershell-log' = @{ texts = @('Get-Date'); cut = $true }")
        code, out, _ = self.judged()
        self.assertEqual(code, 2, "Not judged")
        self.has(out, "Not judged: PowerShell's script block log was not read: read in part")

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
