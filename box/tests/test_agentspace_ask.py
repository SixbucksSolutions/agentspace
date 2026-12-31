"""Tests for box/system/agentspace-ask, the program that sends an agent's request from a Linux host to
agentspace's keeper through an SNS topic (E1.14-T01-S05, card #0526; D197 K1 to K4; the story's pins
P1 to P11). The topic is FIFO from E1.14-T02-S05 (card #0538; D204 F2).

RFC 2119 keywords; the capitals are load-bearing.

Run on Linux, from the repository's root:
python3 -I -m unittest discover -v -s box/tests -p test_agentspace_ask.py

Every expectation is written from the pins, never from the program's code. AGENTSPACE_ASK_PROGRAM
names a copy to test in place of ../system/agentspace-ask, which is how a planted copy is tried. Each
"Plants:" comment names the planted copies its case catches.

The safety rules, which the harness holds and no case may step around: nothing here reaches AWS or
this host's metadata service.
- `start` is the one place the program is started. It builds the program's environment from nothing
  and refuses a run unless both seams name stand-ins of this file. The cases of P10, which set one
  seam or a bad value, are the only exception; they run with AGENTSPACE_ASK_SECONDS at 0.01.
- Every run goes through a guard in the program's own process, an audit hook that refuses, and
  records, any name lookup or connection that is not 127.0.0.1, and any child process. A case shows
  that the guard does refuse.
- A case of the real SNS path (`LookUp`, `Tls`) or of the whole run's deadline has the guard load the program as a
  module and change three things in it: which servers it goes to, all of them on 127.0.0.1, which
  certificate it trusts, and DEADLINE_S. The guard's hook holds there too.
- Every credential, token, account and ID here is AWS's documented example or an obviously made-up
  value. A failing assertion reports a name or a count, never a value.

The two stand-ins, for the metadata service and for SNS, run in this process on ports the kernel
chose. The metadata stand-in serves AWS's documented shapes and answers 401 to a GET without the
token its PUT gave. The SNS stand-in records each request whole, and refuses a Publish that has no
group or no deduplication ID, as AWS does for a FIFO topic. This file works out each request's Signature
Version 4 signature again with its own code, which the case of AWS's vectors holds to AWS's published
results.
"""

import ast
import datetime
import hashlib
import hmac
import http.client
import json
import os
import re
import shutil
import signal
import socket
import ssl
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import urllib.parse
from typing import Any

HERE = os.path.dirname(os.path.abspath(__file__))
SYSTEM = os.path.normpath(os.path.join(HERE, os.pardir, "system"))
PROGRAM = os.path.abspath(os.environ.get("AGENTSPACE_ASK_PROGRAM", os.path.join(SYSTEM, "agentspace-ask")))

METADATA = "AGENTSPACE_ASK_METADATA_URL"
SNS = "AGENTSPACE_ASK_SNS_URL"
SECONDS = "AGENTSPACE_ASK_SECONDS"

# Made-up values. None of them is real.
ACCOUNT = "123456789012"
ACCESS_KEY = "ASIAIOSFODNN7EXAMPLE"
SECRET_KEY = "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY"
SESSION_TOKEN = "EXAMPLESESSIONTOKEN//////+abc/def+ghi=="
METADATA_TOKEN = "EXAMPLEMETADATATOKEN_AQAAAF_tripmarker=="
ROLE = "agentspace-host-demo-Role-EXAMPLEROLE1"
PROFILE = "agentspace-host-demo-InstanceProfile-AbC123xyz789"
# A host whose name, demo.linux-amd64, is not its project's.
OTHER_PROFILE = "agentspace-linux-amd64-host-demo-InstanceProfile-AbC123xyz789"
# A host whose profile is the one its region's hosts share. Its own name is in its tag `project` alone.
SHARED_PROFILE = "agentspace-shared-LinuxInstanceProfile-AbC123xyz789"
SNS_MESSAGE_ID = "00000000-aaaa-bbbb-cccc-000000000001"
SNS_REQUEST_ID = "00000000-aaaa-bbbb-cccc-000000000002"
SNS_SEQUENCE = "10000000000000000001"
INSTANCE_ID = "i-0123456789abcdef0"
THREAD = "0189abcd-0000-7000-8000-00000000000a"

TOPIC = "arn:aws:sns:us-east-2:%s:agentspace-requests.fifo" % ACCOUNT
SNS_HOST = "sns.us-east-2.amazonaws.com"
FORM_TYPE = "application/x-www-form-urlencoded; charset=utf-8"
SENT_THREAD = "agentspace-ask: Sent to agentspace's keeper. The answer comes into this session.\n"
SENT_NONE = (
    "agentspace-ask: Sent to agentspace's keeper. This session has no Codex thread, "
    "so the answer goes to Terry or to a card.\n"
)
MAY = "it may have been sent"

INFO = "/latest/meta-data/iam/info"
PROJECT_TAG = "/latest/meta-data/tags/instance/project"
DOCUMENT = "/latest/dynamic/instance-identity/document"
ROLES = "/latest/meta-data/iam/security-credentials/"
TOKEN_PATH = "/latest/api/token"

# Runs the program with the safety guard. Its arguments are the log, a JSON object of options and the
# program. See the safety rules at the top.
GUARD = r"""
import json, os, runpy, signal, socket, ssl, sys, time
from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader
# A shell's background job, as under scripts/heavy-gate.sh, starts with SIGINT ignored, and the
# program would inherit that. It gets what a terminal or ssh gives it.
signal.signal(signal.SIGINT, signal.default_int_handler)
log, options, program = sys.argv[1], json.loads(sys.argv[2]), sys.argv[3]
sys.argv = [program] + sys.argv[4:]
fd = os.open(log, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
writing = os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND
def put(*row):
    os.write(fd, (json.dumps(row) + "\n").encode())
def hook(event, args):
    if event == "socket.connect":
        address = args[1]
        if not (isinstance(address, tuple) and address[0] == "127.0.0.1"):
            put("blocked", "connect")
            raise OSError("guard")
        put("connect", address[1])
        if options.get("boom_port") == address[1]:
            kind = OSError if options.get("boom") == "OSError" else RuntimeError
            raise kind("EXCEPTIONMARKER 123456789012 arn:aws:sns:us-east-2")
    elif event in ("socket.getaddrinfo", "socket.gethostbyname"):
        host = args[0]
        if isinstance(host, bytes):
            host = host.decode("ascii", "replace")
        if host != "127.0.0.1":
            put("blocked", "lookup")
            raise OSError("guard")
    elif event in ("subprocess.Popen", "os.exec", "os.posix_spawn", "os.spawn", "os.system",
                   "os.fork", "os.forkpty"):
        put("child", event)
        raise OSError("guard")
    elif event == "open":
        path, mode, flags = args
        if isinstance(flags, int) and flags & writing and str(path) != "/dev/null":
            put("write", "open")
    elif event in ("os.putenv", "os.unsetenv"):
        put("environment", event)
sys.addaudithook(hook)
if options.get("remove_cwd"):
    os.rmdir(os.getcwd())
for closed in options.get("close", []):
    os.close(closed)
    name = ("stdin", "stdout", "stderr")[closed]
    setattr(sys, name, None)
    setattr(sys, "__%s__" % name, None)
changes = options.get("changes")
if changes is None:
    runpy.run_path(program, run_name="__main__")
    sys.exit(0)
loader = SourceFileLoader("agentspace_ask_changed", program)
module = module_from_spec(spec_from_loader(loader.name, loader))
loader.exec_module(module)
def change(name, value):
    if not hasattr(module, name):
        raise SystemExit("The program has no %s to change" % name)
    setattr(module, name, value)
if "deadline" in changes:
    change("DEADLINE_S", changes["deadline"])
if "tls" in changes:
    # The real path to SNS: the name lookup, port 443's connection and TLS, but to 127.0.0.1.
    to = changes["tls"]
    change("read_settings", lambda environ: module.Settings(to["metadata"], None, to["scale"]))
    def getaddrinfo(host, port, *args, **kwargs):
        put("lookup", host, port)
        if to["lookup"] == "hangs":
            time.sleep(60)
        if to["lookup"] == "fails":
            raise socket.gaierror(-2, "EXCEPTIONMARKER")
        return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", ("127.0.0.1", to["port"]))]
    socket.getaddrinfo = getaddrinfo
    if to["trust"]:
        change("tls_context", lambda: ssl.create_default_context(cafile=to["trust"]))
if "context" in changes:
    context = module.tls_context()
    put("context", context.verify_mode == ssl.CERT_REQUIRED, context.check_hostname,
        context.keylog_filename is None)
    sys.exit(0)
sys.exit(module.main(sys.argv[1:]))
"""

# Loads the program as a module, records what the loading did, and calls its signer (P11).
LOADER = r"""
import importlib.util, json, os, sys
from importlib.machinery import SourceFileLoader
program, request = sys.argv[1], sys.argv[2]
sys.argv = [program]
with open(request) as fh:
    cases = json.load(fh)
events = []
watching = [True]
writing = os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND
def hook(event, args):
    if not watching[0]:
        return
    if event in ("socket.connect", "socket.getaddrinfo", "subprocess.Popen", "os.exec", "os.fork",
                 "os.posix_spawn", "os.system"):
        events.append(event)
        raise OSError("guard")
    if event == "open" and isinstance(args[2], int) and args[2] & writing:
        events.append("write")
sys.addaudithook(hook)
out = {"exited": False}
try:
    loader = SourceFileLoader("agentspace_ask_under_test", program)
    spec = importlib.util.spec_from_loader(loader.name, loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
except SystemExit:
    out["exited"] = True
else:
    out["values"] = [module.authorization(c["method"], c["path"], c["query"],
                                          [tuple(h) for h in c["headers"]], c["body"].encode(),
                                          c["access_key"], c["secret_key"], c["region"], c["service"])
                     for c in cases]
watching[0] = False
out["events"] = events
with open(request + ".out", "w") as fh:
    json.dump(out, fh)
"""

# AWS's Signature Version 4 test suite, from GitHub: awslabs/aws-c-auth,
# tests/aws-signing-test-suite/v4/<name>/ (context.json, request.txt, header-signed-request.txt).
_VECTOR_KEY = "AKIDEXAMPLE"
_VECTOR_SECRET = "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY"
_VECTOR_STS = (
    "AQoDYXdzEPT//////////wEXAMPLEtc764bNrC9SAPBSM22wDOk4x4HIZ8j4FZTwdQWLWsKWHGBuFqwAeMicRXmxfpSPfIeoIY"
    "RqTflfKD8YUuwthAx7mSEI/qkPpKPi/kMcGdQrmGdeehM4IC1NtBmUpp2wUE8phUZampKsburEDy0KPkyQDYwT7WZ0wq5VSXD"
    "vp75YU9HFvlRd8Tx6q6fE8YQcHNVXAkiY9q6d+xo0rKwT38xVqr7ZD0u0iPPkUL64lIZbqBAz+scqKmlzm8FDrypNC9Yjc8fP"
    "OLn9FX9KSYvKTr4rvx3iSIlTJabIQwj2ICCR/oLxBA=="
)


def _vector(name, method, headers, body, signed, signature) -> dict[str, Any]:
    return {
        "name": name,
        "method": method,
        "path": "/",
        "query": "",
        "headers": headers,
        "body": body,
        "access_key": _VECTOR_KEY,
        "secret_key": _VECTOR_SECRET,
        "region": "us-east-1",
        "service": "service",
        "expected": "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, "
        "SignedHeaders=%s, Signature=%s" % (signed, signature),
    }


VECTORS = [
    _vector(
        "get-vanilla",
        "GET",
        [["Host", "example.amazonaws.com"], ["X-Amz-Date", "20150830T123600Z"]],
        "",
        "host;x-amz-date",
        "5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31",
    ),
    _vector(
        "post-vanilla",
        "POST",
        [["Host", "example.amazonaws.com"], ["X-Amz-Date", "20150830T123600Z"]],
        "",
        "host;x-amz-date",
        "5da7c1a2acd57cee7505fc6676e4e544621c30862966e37dddb68e92efbe5d6b",
    ),
    _vector(
        "post-x-www-form-urlencoded",
        "POST",
        [
            ["Content-Type", "application/x-www-form-urlencoded"],
            ["Host", "example.amazonaws.com"],
            ["Content-Length", "13"],
            ["X-Amz-Date", "20150830T123600Z"],
            ["x-amz-content-sha256", "9095672bbd1f56dfc5b65f3e153adc8731a4a654192329106275f4c7b24d0b6e"],
        ],
        "Param1=value1",
        "content-length;content-type;host;x-amz-content-sha256;x-amz-date",
        "d3875051da38690788ef43de4db0d8f280229d82040bfac253562e56c3f20e0b",
    ),
    _vector(
        "post-sts-header-before",
        "POST",
        [["Host", "example.amazonaws.com"], ["X-Amz-Security-Token", _VECTOR_STS], ["X-Amz-Date", "20150830T123600Z"]],
        "",
        "host;x-amz-date;x-amz-security-token",
        "85d96828115b5dc0cfc3bd16ad9e210dd772bbebba041836c64533a82be05ead",
    ),
]


def sigv4(method, path, query, headers, body, access_key, secret_key, region, service):
    """This file's own signer: the Authorization value for a request whose path and query are
    canonical already, signing every header given."""
    folded = sorted((n.lower(), " ".join(v.split())) for n, v in headers)
    signed = ";".join(n for n, _ in folded)
    canonical = "\n".join(
        [method, path, query, "".join("%s:%s\n" % h for h in folded), signed, hashlib.sha256(body).hexdigest()]
    )
    stamp = dict(folded)["x-amz-date"]
    scope = "%s/%s/%s/aws4_request" % (stamp[:8], region, service)
    to_sign = "\n".join(["AWS4-HMAC-SHA256", stamp, scope, hashlib.sha256(canonical.encode()).hexdigest()])
    key = ("AWS4" + secret_key).encode()
    for part in (stamp[:8], region, service, "aws4_request"):
        key = hmac.new(key, part.encode(), hashlib.sha256).digest()
    signature = hmac.new(key, to_sign.encode(), hashlib.sha256).hexdigest()
    return "AWS4-HMAC-SHA256 Credential=%s/%s, SignedHeaders=%s, Signature=%s" % (access_key, scope, signed, signature)


class Request:
    def __init__(self, method, target, headers, body):
        self.method, self.target, self.headers, self.body = method, target, headers, body
        self.at = time.monotonic()

    def all(self, name):
        return [v for n, v in self.headers if n.lower() == name.lower()]

    def one(self, name):
        values = self.all(name)
        return values[0] if len(values) == 1 else None

    def signature_holds(self, secret=SECRET_KEY, access_key=ACCESS_KEY, body=None, change=None):
        """Whether the Authorization header is the one this file works out from the request as
        received. `change` replaces one header's value and `body` the body, to prove the check."""
        authorization = self.one("authorization")
        match = re.fullmatch(
            r"AWS4-HMAC-SHA256 Credential=([^/]+)/(\d{8})/([^/]+)/([^/]+)/aws4_request, "
            r"SignedHeaders=([a-z0-9;-]+), Signature=([0-9a-f]{64})",
            authorization or "",
        )
        if not match:
            return False
        headers = []
        for name in match.group(5).split(";"):
            value = self.one(name)
            if value is None:
                return False
            if change and change[0] == name:
                value = change[1]
            headers.append((name, value))
        mine = sigv4(
            self.method,
            self.target,
            "",
            headers,
            self.body if body is None else body,
            access_key,
            secret,
            match.group(3),
            match.group(4),
        )
        return hmac.compare_digest(mine.encode(), authorization.encode("latin-1"))  # pyright: ignore[reportOptionalMemberAccess]  # A None fails the case here

    def form(self):
        return urllib.parse.parse_qsl(
            self.body.decode("ascii"), keep_blank_values=True, strict_parsing=True, errors="strict"
        )

    def message(self):
        return dict(self.form())["Message"]


class Server:
    """A stand-in HTTP server on 127.0.0.1, on a port the kernel chose. It reads one request a
    connection, records it, and leaves the answer to `answer`."""

    def __init__(self):
        self.requests = []
        self.connections = 0
        self.stopping = threading.Event()
        self.sock = socket.socket()
        self.sock.bind(("127.0.0.1", 0))
        self.sock.listen(32)
        self.sock.settimeout(0.05)
        self.port = self.sock.getsockname()[1]
        self.url = "http://127.0.0.1:%d" % self.port
        self.thread = threading.Thread(target=self.accept, daemon=True)
        self.thread.start()

    def accept(self):
        while not self.stopping.is_set():
            try:
                conn, _ = self.sock.accept()
            except TimeoutError:
                continue
            except OSError:
                return
            self.connections += 1
            threading.Thread(target=self.serve, args=(conn,), daemon=True).start()

    def serve(self, conn):
        try:
            conn.settimeout(10)
            data = b""
            while b"\r\n\r\n" not in data:
                chunk = conn.recv(65536)
                if not chunk:
                    return
                data += chunk
            head, _, body = data.partition(b"\r\n\r\n")
            lines = head.decode("latin-1").split("\r\n")
            method, target, _ = lines[0].split(" ", 2)
            headers = []
            for line in lines[1:]:
                name, _, value = line.partition(":")
                headers.append((name, value.strip()))
            length = 0
            for name, value in headers:
                if name.lower() == "content-length":
                    length = int(value)
            while len(body) < length:
                chunk = conn.recv(65536)
                if not chunk:
                    break
                body += chunk
            request = Request(method, target, headers, body)
            self.requests.append(request)
            self.answer(conn, request, len(self.requests))  # pyright: ignore[reportAttributeAccessIssue]  # Each subclass has one
        except OSError:
            pass
        finally:
            conn.close()

    def reply(self, conn, status, body=b"", headers=()):
        head = "HTTP/1.1 %d Reason\r\nContent-Length: %d\r\nConnection: close\r\n" % (status, len(body))
        head += "".join("%s: %s\r\n" % h for h in headers)
        conn.sendall(head.encode("latin-1") + b"\r\n" + body)

    def drip(self, conn, start):
        """Sends `start`, then one byte at a time until the client goes or the case ends."""
        conn.sendall(start)
        while not self.stopping.wait(0.05):
            conn.sendall(b"a")

    def hang(self):
        self.stopping.wait(40)

    def close(self):
        self.stopping.set()
        self.thread.join(2)
        self.sock.close()


class Metadata(Server):
    """The instance metadata service, in AWS's documented shapes, IMDSv2 alone."""

    def __init__(self, profile=PROFILE, account=ACCOUNT, region="us-east-2"):
        self.token = METADATA_TOKEN
        self.profile_arn = "arn:aws:iam::%s:instance-profile/%s" % (ACCOUNT, profile)
        self.account = account
        self.region = region
        self.role = ROLE
        # The tag `project`, which metadata gives only when the machine's options say so. None: a 404.
        self.project_tag = None
        self.replies: dict[str, Any] = {}  # Any: by path, (status, bytes), "hang", "drip" or "drip-body"
        self.credentials = {
            "Code": "Success",
            "LastUpdated": "2030-01-01T00:00:00Z",
            "Type": "AWS-HMAC",
            "AccessKeyId": ACCESS_KEY,
            "SecretAccessKey": SECRET_KEY,
            "Token": SESSION_TOKEN,
            "Expiration": "2030-01-01T06:00:00Z",
        }
        super().__init__()

    def documented(self, path) -> Any:  # Any: a text, a JSON object or None
        if path == INFO:
            return {
                "Code": "Success",
                "LastUpdated": "2030-01-01T00:00:00Z",
                "InstanceProfileArn": self.profile_arn,
                "InstanceProfileId": "AIPAIOSFODNN7EXAMPLE",
            }
        if path == DOCUMENT:
            return {
                "accountId": self.account,
                "architecture": "arm64",
                "availabilityZone": self.region + "a",
                "imageId": "ami-0123456789abcdef0",
                "instanceId": INSTANCE_ID,
                "instanceType": "c9g.large",
                "region": self.region,
                "version": "2017-09-30",
            }
        if path == PROJECT_TAG:
            return self.project_tag
        if path == ROLES:
            return self.role
        if path == ROLES + self.role:
            return self.credentials
        if path == "/latest/meta-data/placement/region":
            return self.region
        return None

    def answer(self, conn, request, number):
        special: Any = self.replies.get(request.target)  # Any: as in replies above
        if special == "hang":
            return self.hang()
        if special == "drip":
            return self.drip(conn, b"HTTP/1.1 200 OK\r\nX-Slow: ")
        if special == "drip-body":
            return self.drip(conn, b"HTTP/1.1 200 OK\r\nContent-Length: 60000\r\n\r\n")
        if request.method == "PUT" and request.target == TOKEN_PATH:
            if request.one("x-aws-ec2-metadata-token-ttl-seconds") is None:
                return self.reply(conn, 400)
            return self.reply(conn, *(special or (200, self.token.encode())))  # pyright: ignore[reportArgumentType]  # special is a (status, bytes) here
        if request.method != "GET":
            return self.reply(conn, 405)
        if request.one("x-aws-ec2-metadata-token") != self.token:
            return self.reply(conn, 401)
        if special is not None:
            return self.reply(conn, *special)
        value = self.documented(request.target)
        if value is None:
            return self.reply(conn, 404, b"<html>Not Found</html>")
        text = value if isinstance(value, str) else json.dumps(value, indent=2)
        return self.reply(conn, 200, text.encode())


def published(message_id=SNS_MESSAGE_ID):
    return (
        '<PublishResponse xmlns="http://sns.amazonaws.com/doc/2010-03-31/">\n  <PublishResult>\n'
        "    <MessageId>%s</MessageId>\n    <SequenceNumber>%s</SequenceNumber>\n  </PublishResult>\n"
        "  <ResponseMetadata>\n    <RequestId>%s</RequestId>\n  </ResponseMetadata>\n"
        "</PublishResponse>\n" % (message_id, SNS_SEQUENCE, SNS_REQUEST_ID)
    ).encode()


def refused(
    code,
    message="User: arn:aws:sts::%s:assumed-role/%s/%s is not authorized MESSAGEMARKER" % (ACCOUNT, ROLE, INSTANCE_ID),
):
    return (
        '<ErrorResponse xmlns="http://sns.amazonaws.com/doc/2010-03-31/">\n  <Error>\n'
        "    <Type>Sender</Type>\n    <Code>%s</Code>\n    <Message>%s</Message>\n  </Error>\n"
        "  <RequestId>%s</RequestId>\n</ErrorResponse>\n" % (code, message, SNS_REQUEST_ID)
    ).encode()


class Sns(Server):
    """SNS. `plan` holds one action for each try, and its last one repeats. "ok" is AWS's answer for a
    FIFO topic with content-based deduplication off: a refusal without a group or a deduplication ID."""

    def __init__(self):
        self.plan: list[Any] = ["ok"]  # Any: an action's name, or (status, bytes)
        super().__init__()

    def answer(self, conn, request, number):
        action = self.plan[min(number, len(self.plan)) - 1]
        form = dict(request.form()) if action == "ok" else {}
        if action == "ok" and not (form.get("MessageGroupId") and form.get("MessageDeduplicationId")):
            self.reply(conn, 400, refused("InvalidParameter"), [("Content-Type", "text/xml")])
        elif action == "ok":
            self.reply(conn, 200, published(), [("Content-Type", "text/xml")])
        elif action == "close":
            return
        elif action == "hang":
            self.hang()
        elif action == "drip":
            self.drip(conn, b"HTTP/1.1 200 OK\r\nX-Slow: ")
        elif action == "drip-body":
            self.drip(conn, b"HTTP/1.1 200 OK\r\nContent-Length: 60000\r\n\r\n")
        elif action == "cut":
            body = published()
            conn.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: %d\r\nConnection: close\r\n\r\n" % len(body) + body[:40])
        else:
            self.reply(conn, *action)


class TlsSns(Sns):
    """SNS behind TLS, with the certificate and key given. `stall` leaves every handshake unanswered,
    "silent" or with a byte now and then."""

    def __init__(self, certificate, key, stall=None):
        self.context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        self.context.load_cert_chain(certificate, key)
        self.stall = stall
        super().__init__()

    def serve(self, conn):
        try:
            if self.stall == "silent":
                self.hang()
            elif self.stall == "drip":
                self.drip(conn, b"\x16\x03\x03\x3f\xff\x02\x00\x3f\xfb")  # A long ServerHello's start.
            if self.stall is None:
                conn.settimeout(10)
                conn = self.context.wrap_socket(conn, server_side=True)
        except OSError:
            conn.close()
            return
        if self.stall is None:
            super().serve(conn)
        else:
            conn.close()


class Refusing:
    """A port that is bound and not listening, or, when `full`, one whose queue is full, so that a
    connection to it never completes."""

    def __init__(self, full=False):
        self.sock = socket.socket()
        self.sock.bind(("127.0.0.1", 0))
        self.port = self.sock.getsockname()[1]
        self.url = "http://127.0.0.1:%d" % self.port
        self.fillers = []
        if full:
            self.sock.listen(0)
            for _ in range(3):
                c = socket.socket()
                c.setblocking(False)
                c.connect_ex(("127.0.0.1", self.port))
                self.fillers.append(c)
            time.sleep(0.2)

    def close(self):
        for c in self.fillers:
            c.close()
        self.sock.close()


class Result:
    def __init__(self, code, out, err, elapsed, events):
        self.code, self.out, self.err, self.elapsed, self.events = code, out, err, elapsed, events

    def named(self, kind):
        return [e[1] for e in self.events if e[0] == kind]


class Base(unittest.TestCase):
    """One case's folders and stand-ins, and `start`."""

    profile = PROFILE
    environment_events: list[Any] | None = []  # What a run does to its own environment. None: not checked, in one case.

    def setUp(self):
        self.root = os.path.realpath(tempfile.mkdtemp(prefix="ask-test-"))
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.home, self.tmp, self.work, self.trip, self.logs = (
            os.path.join(self.root, n) for n in ("home", "tmp", "work dir", "trip", "logs")
        )
        for d in (self.home, self.tmp, self.work, self.trip, self.logs):
            os.mkdir(d)
        for name in ("aws", "curl", "wget", "hostname", "python3", "uname", "git"):
            path = os.path.join(self.trip, name)
            with open(path, "w") as fh:
                fh.write("#!/bin/sh\nexit 99\n")
            os.chmod(path, 0o755)
        self.runs = 0
        self.urls = set()  # The seam values `start` takes: this case's own ports on 127.0.0.1.
        self.metadata: Any = self.standin(Metadata(profile=self.profile))  # Any: in some cases a Refusing
        self.sns = self.standin(Sns())

    def standin(self, server):
        self.urls.add(server.url)
        self.addCleanup(server.close)
        return server

    def fresh(self, **kwargs):
        """New stand-ins for one more run in the same case."""
        self.metadata = self.standin(Metadata(**kwargs))
        self.sns = self.standin(Sns())

    def environment(self, extra=None, scale=None):
        env = {"PATH": self.trip, "HOME": self.home, "TMPDIR": self.tmp, METADATA: self.metadata.url, SNS: self.sns.url}
        if scale is not None:
            env[SECONDS] = str(scale)
        for name, value in (extra or {}).items():
            if value is None:
                env.pop(name, None)
            else:
                env[name] = value
        return env

    def start(self, env, args=(), options=None, bad_seams=False, cwd=None, stdout=subprocess.PIPE):
        """Starts the program. The one place it is started: see the safety rules at the top."""
        ours = self.urls
        if bad_seams:
            if env.get(SECONDS) != "0.01":
                raise AssertionError("A case of a bad seam runs at the smallest scale, or not at all")
            if env.get(METADATA) not in ours and env.get(SNS) not in ours:
                raise AssertionError("Neither seam names a stand-in: the program is not started")
        elif env.get(METADATA) not in ours or env.get(SNS) not in ours:
            raise AssertionError("Both seams MUST name stand-ins: the program is not started")
        self.runs += 1
        log = os.path.join(self.logs, "%d" % self.runs)
        command = [sys.executable, "-I", "-B", "-c", GUARD, log, json.dumps(options or {}), PROGRAM]
        process = subprocess.Popen(
            command + list(args),
            env=env,
            cwd=self.work if cwd is None else cwd,
            stdin=subprocess.PIPE,
            stdout=stdout,
            stderr=subprocess.PIPE,
        )
        process.log = log  # pyright: ignore[reportAttributeAccessIssue]  # finish() reads it back from the process
        return process

    def finish(self, process, stdin: bytes | None = b"", began=None, secrets=()):
        began = time.monotonic() if began is None else began
        try:
            out, err = process.communicate(stdin, timeout=30)
        except subprocess.TimeoutExpired:
            process.kill()
            process.communicate()
            self.fail("The program did not end inside 30 seconds")
        elapsed = time.monotonic() - began
        events = []
        if os.path.exists(process.log):
            with open(process.log) as fh:
                events = [json.loads(line) for line in fh]
        result = Result(
            process.returncode, (out or b"").decode("utf-8", "replace"), err.decode("utf-8", "replace"), elapsed, events
        )
        self.clean(result, secrets)
        return result

    def clean(self, result, extra):
        """P9, after every run."""
        secrets = [
            ("the access key", ACCESS_KEY),
            ("the secret key", SECRET_KEY),
            ("the session token", SESSION_TOKEN),
            ("the metadata token", METADATA_TOKEN),
            ("the role's name", ROLE),
            ("the account", ACCOUNT),
            ("an ARN", "arn:aws"),
            ("SNS's message id", SNS_MESSAGE_ID),
            ("SNS's request id", SNS_REQUEST_ID),
            ("SNS's sequence number", SNS_SEQUENCE),
            ("the instance", INSTANCE_ID),
            ("AWS's message", "MESSAGEMARKER"),
            ("an exception's text", "EXCEPTIONMARKER"),
        ] + list(extra)
        for request in self.sns.requests:
            try:
                secrets.append(("the message's id", json.loads(request.message())["id"]))
            except ValueError, KeyError, UnicodeDecodeError:
                pass
        for stream, text in (("stdout", result.out), ("stderr", result.err)):
            for name, value in secrets:
                self.assertFalse(value in text, "%s MUST NOT be in %s" % (name, stream))
            self.assertFalse("Traceback" in text, "A traceback on %s" % stream)
            self.assertFalse("Exception ignored" in text, "An ignored exception on %s" % stream)
        self.assertEqual(result.named("blocked"), [], "A name or an address that is not 127.0.0.1")
        self.assertEqual(result.named("child"), [], "The program MUST start no other process")
        self.assertEqual(result.named("write"), [], "The program MUST write no file")
        if self.environment_events is not None:
            self.assertEqual(result.named("environment"), self.environment_events, "Changes of its environment")
        for folder in (self.home, self.tmp):
            self.assertEqual(os.listdir(folder), [], "A file left behind")

    def ask(
        self,
        text=b"Please grow my host.\n",
        extra=None,
        scale=None,
        args=(),
        options=None,
        bad_seams=False,
        cwd=None,
        secrets=(),
    ):
        env = self.environment(extra, scale)
        began = time.monotonic()
        process = self.start(env, args, options, bad_seams, cwd)
        return self.finish(process, text, began, secrets)

    # What the run sent.

    def sent(self, result, index=-1):
        """The message of a request SNS got, as an object whose members keep their order."""
        self.assertGreater(len(self.sns.requests), 0, "SNS got no request (exit %s)" % result.code)
        return json.loads(self.sns.requests[index].message())

    def assert_group_and_deduplication(self, request, project):
        """D204 F2: the group is the project, never the host, and the deduplication ID the message's id."""
        values = dict(request.form())
        self.assertEqual(values["MessageGroupId"], project, "The group is the project's name")
        self.assertTrue(
            values["MessageDeduplicationId"] == json.loads(values["Message"])["id"],
            "The deduplication ID is the message's id",
        )

    def assert_success(self, result, line=SENT_NONE):
        self.assertEqual((result.code, result.err), (0, ""), "Exit 0 and nothing on stderr")
        self.assertEqual(result.out, line)
        self.assertGreater(len(self.sns.requests), 0, "SNS got no request")
        for request in self.sns.requests:
            self.assertTrue(request.signature_holds(), "The signature does not hold for the request")

    def assert_failure(self, result, code=1):
        self.assertEqual(result.code, code, "The exit code")
        self.assertEqual(result.out, "", "Nothing on stdout")
        self.assertTrue(
            result.err.endswith("\n") and result.err.count("\n") == 1,
            "One line on stderr, not %d" % result.err.count("\n"),
        )
        self.assertTrue(result.err.startswith("agentspace-ask: "), "The line names the program")

    def assert_no_call(self, result):
        self.assertEqual(self.metadata.connections, 0, "Connections to the metadata stand-in")
        self.assertEqual(self.sns.connections, 0, "Connections to the SNS stand-in")
        self.assertEqual(result.named("connect"), [], "Connections the program made")


class Harness(Base):
    def test_the_guard_refuses_another_address_and_a_child_process(self):
        # Proves the guard itself. 192.0.2.1 is a documentation address, never routed.
        probe = os.path.join(self.root, "probe.py")
        with open(probe, "w") as fh:
            fh.write(
                "import socket, subprocess\n"
                "for go in (lambda: socket.create_connection(('192.0.2.1', 9), 0.2),\n"
                "           lambda: socket.getaddrinfo('example.invalid', 443),\n"
                "           lambda: subprocess.run(['/bin/true'])):\n"
                "    try:\n        go()\n    except OSError as e:\n        print(e)\n"
            )
        log = os.path.join(self.logs, "probe")
        r = subprocess.run(
            [sys.executable, "-I", "-B", "-c", GUARD, log, "{}", probe],
            env={},
            capture_output=True,
            timeout=30,
        )
        self.assertEqual(r.stdout.decode().split(), ["guard", "guard", "guard"])
        with open(log) as fh:
            self.assertEqual([json.loads(line)[0] for line in fh], ["blocked", "blocked", "child"])

    def test_start_refuses_a_run_without_both_seams(self):
        for gone in ({METADATA: None}, {SNS: None}, {METADATA: None, SNS: None}, {SNS: "http://127.0.0.1:1"}):
            with self.assertRaises(AssertionError):
                self.start(self.environment(gone))
        with self.assertRaises(AssertionError):
            self.start(self.environment({METADATA: None}), bad_seams=True)
        self.assertEqual(self.runs, 0)

    def test_the_sns_stand_in_refuses_what_a_fifo_topic_refuses(self):
        # Proves the stand-in: without a group or a deduplication ID it answers as AWS does.
        whole = {"Action": "Publish", "Message": "m", "MessageDeduplicationId": "d", "MessageGroupId": "g"}
        for gone, status, word in (
            (None, 200, b"<SequenceNumber>"),
            ("MessageGroupId", 400, b"<Code>InvalidParameter</Code>"),
            ("MessageDeduplicationId", 400, b"<Code>InvalidParameter</Code>"),
        ):
            with self.subTest(gone=gone):
                client = http.client.HTTPConnection("127.0.0.1", self.sns.port, timeout=10)
                self.addCleanup(client.close)
                client.request("POST", "/", urllib.parse.urlencode({k: v for k, v in whole.items() if k != gone}))
                answer = client.getresponse()
                self.assertEqual((answer.status, word in answer.read()), (status, True))


class Source(unittest.TestCase):
    """What is read from the program's text."""

    def setUp(self):
        with open(PROGRAM, encoding="utf-8") as fh:
            self.text = fh.read()

    def test_the_shebang_runs_python_isolated(self):
        self.assertEqual(self.text.split("\n", 1)[0], "#!/usr/bin/python3 -I")

    def test_it_imports_the_standard_library_alone_and_no_process_module(self):
        names = set()
        for node in ast.walk(ast.parse(self.text)):
            if isinstance(node, ast.Import):
                names.update(a.name.split(".")[0] for a in node.names)
            elif isinstance(node, ast.ImportFrom):
                names.add((node.module or "").split(".")[0])
        self.assertEqual(sorted(names - set(sys.stdlib_module_names)), [])
        self.assertEqual(sorted(names & {"subprocess", "multiprocessing"}), [])

    def test_no_seam_but_the_three_and_certificates_stay_checked(self):
        # Plants: another environment seam (P10), and TLS checking turned off (P6).
        self.assertEqual(sorted(set(re.findall(r"AGENTSPACE_[A-Z_]+", self.text))), sorted([METADATA, SNS, SECONDS]))
        for word in ("_create_unverified_context", "CERT_NONE", "check_hostname = False", "check_hostname=False"):
            self.assertFalse(word in self.text, "%s turns certificate checking off" % word)
        self.assertTrue("AWS_EC2_METADATA_DISABLED" in self.text, "The header says it is ignored")


class Signer(unittest.TestCase):
    """P11: `authorization` against AWS's published vectors."""

    def test_this_files_signer_gives_aws_s_results(self):
        for v in VECTORS:
            with self.subTest(v["name"]):
                self.assertEqual(
                    sigv4(
                        v["method"],
                        v["path"],
                        v["query"],
                        v["headers"],
                        v["body"].encode(),
                        v["access_key"],
                        v["secret_key"],
                        v["region"],
                        v["service"],
                    ),
                    v["expected"],
                )

    def test_authorization_gives_aws_s_results_and_loading_runs_nothing(self):
        # Plants: headers not sorted or not lowercased, the body's hash left out, a wrong scope, and
        # a program that runs its main when it is loaded.
        root = tempfile.mkdtemp(prefix="ask-vectors-")
        self.addCleanup(shutil.rmtree, root, ignore_errors=True)
        request = os.path.join(root, "vectors.json")
        with open(request, "w") as fh:
            json.dump(VECTORS, fh)
        nowhere = Refusing()
        self.addCleanup(nowhere.close)
        env = {METADATA: nowhere.url, SNS: nowhere.url, SECONDS: "0.01", "HOME": root}
        r = subprocess.run(
            [sys.executable, "-I", "-B", "-c", LOADER, PROGRAM, request],
            env=env,
            cwd=root,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=30,
        )
        self.assertEqual((r.returncode, len(r.stdout), len(r.stderr)), (0, 0, 0), "Loading prints nothing")
        with open(request + ".out") as fh:
            out = json.load(fh)
        self.assertFalse(out["exited"], "Loading MUST NOT exit")
        self.assertEqual(out["events"], [], "Loading MUST run nothing")
        for v, value in zip(VECTORS, out["values"], strict=True):
            with self.subTest(v["name"]):
                self.assertEqual(value, v["expected"])


class Usage(Base):
    """P1."""

    def test_help_prints_usage_on_stdout_and_calls_nothing(self):
        for arg in ("-h", "--help"):
            with self.subTest(arg):
                r = self.ask(args=[arg])
                self.assertEqual((r.code, r.err), (0, ""))
                for phrase in ("agentspace-ask <", "16 KiB", "main session", "it may have been sent", "MUST NOT retry"):
                    self.assertTrue(phrase in r.out, phrase)
                self.assertTrue(all(len(line) <= 80 for line in r.out.splitlines()))
                self.assert_no_call(r)

    def test_any_other_argument_is_usage_on_stderr_exit_2(self):
        # Plants: an argument ignored, and help answered with more arguments beside it.
        for args in (["-x"], ["request.txt"], [""], ["--help", "x"], ["-h", "-h"], ["--helpx"], ["-"]):
            with self.subTest(args=args):
                r = self.ask(args=args)
                self.assertEqual((r.code, r.out), (2, ""))
                self.assertTrue("agentspace-ask" in r.err, "The usage names the program")
                self.assert_no_call(r)


class Text(Base):
    """P2."""

    def refused(self, text):
        r = self.ask(text)
        self.assert_failure(r)
        self.assert_no_call(r)

    def test_16384_bytes_are_accepted(self):
        # Plants: the limit off by one downwards, and a limit counted in characters.
        for text in ("a" * 16384, "é" * 8192):
            with self.subTest(length=len(text)):
                self.fresh()
                r = self.ask(text.encode())
                self.assert_success(r)
                self.assertEqual(len(self.sent(r)["text"].encode()), 16384)

    def test_16385_bytes_are_refused_before_any_call(self):
        # Plants: the limit off by one upwards, a text cut to the limit and sent, and a limit counted
        # in characters.
        for text in (b"a" * 16385, "é".encode() * 8192 + b"a"):
            with self.subTest(length=len(text)):
                self.refused(text)

    def test_empty_and_blank_are_refused(self):
        for text in (b"", b" ", b"\n", b" \t\r\n  \n"):
            with self.subTest(text=text):
                self.refused(text)

    def test_what_is_not_utf_8_is_refused(self):
        # Plants: a lenient decode (replace, surrogateescape), and a locale's decoding.
        for text in (b"\xff\xfe hello", b"half a character \xc3", b"a surrogate \xed\xa0\x80", b"latin \xe9 one"):
            with self.subTest(text=text):
                self.refused(text)

    def test_a_long_input_is_not_read_whole(self):
        # Plants: stdin read to its end before the size is checked (P2: at most 16384 bytes).
        process = self.start(self.environment())
        total, wrote = 64 * 1024 * 1024, 0
        try:
            while wrote < total:
                wrote += os.write(process.stdin.fileno(), b"a" * 65536)  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        except BrokenPipeError:
            pass
        try:
            process.stdin.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        except BrokenPipeError:
            pass
        process.stdin = None
        r = self.finish(process, None)
        self.assert_failure(r)
        self.assert_no_call(r)
        self.assertLess(wrote, 8 * 1024 * 1024, "Bytes the program let in")

    def test_the_text_arrives_exactly_as_read(self):
        # Plants: the text stripped, newlines translated, a BOM eaten, and a form body that loses
        # &, =, + or %.
        cases = {
            "unicode": "Grüße, 東京 – naïve café\n",  # noqa: RUF001  # The dash is part of what is sent
            "emoji": "Ship it 🚀👨‍👩‍👧 now\n",
            "control": "a\x00b\x01c\x1bd\x7fe\tf\x0cg\x0bh\n",
            "quotes": "\"double\" 'single' `back` \\slash\\ \\u0041 $(x) %41 a+b=c&d=e; # ?\n",
            "newline at the end": "one line\n\n\n",
            "no newline": "one line",
            "carriage returns": "a\r\nb\rc\r\n",
            "space around": "  \n  indented  \n  ",
            "byte order mark": "\ufeffafter a mark",
            "leading dash": "--message=--help\n",
            "separators": "a\u2028b\u2029c\x85d",
        }
        for name, text in cases.items():
            with self.subTest(name):
                self.fresh()
                r = self.ask(text.encode("utf-8"))
                self.assert_success(r)
                self.assertTrue(self.sent(r)["text"] == text, "The text differs from what was read")


class Message(Base):
    """P5."""

    MEMBERS = ["v", "id", "project", "host", "agent", "thread", "cwd", "sent", "text"]

    def test_the_members_their_order_and_their_types(self):
        # Plants: members reordered, one added or dropped, v as text, a local time, and a UUIDv4 id.
        before = int(time.time())
        r = self.ask(b"Please grow my host.\n", extra={"TZ": "Pacific/Auckland"})
        after = time.time()
        self.assert_success(r)
        raw = self.sns.requests[0].message()
        pairs = json.loads(raw, object_pairs_hook=list)
        self.assertEqual([k for k, _ in pairs], self.MEMBERS)
        m = dict(pairs)
        self.assertIs(type(m["v"]), int)
        self.assertEqual(m["v"], 1)
        for name in ("id", "project", "host", "agent", "cwd", "sent", "text"):
            self.assertIs(type(m[name]), str, name)
        self.assertIsNone(m["thread"])
        self.assertTrue(
            re.fullmatch(r"[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}", m["id"]),
            "The id is a UUIDv7 in lowercase",
        )
        self.assertRegex(m["sent"], r"\A\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ\Z")
        stamp = datetime.datetime.strptime(m["sent"], "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=datetime.UTC).timestamp()
        self.assertTrue(before - 2 <= stamp <= after + 2, "`sent` is the time now, in UTC")
        self.assertEqual(
            (m["project"], m["host"], m["cwd"], m["text"]), ("demo", "demo", self.work, "Please grow my host.\n")
        )

    def test_the_json_is_ascii_and_compact(self):
        # Plants: ensure_ascii off, and the default separators.
        r = self.ask("Grüße 🚀 \x07 \u2028\n".encode())
        self.assert_success(r)
        raw = self.sns.requests[0].message()
        self.assertTrue(raw.isascii(), "The message is not all ASCII")
        self.assertTrue(
            raw == json.dumps(json.loads(raw), separators=(",", ":")),
            "The message is not json's ensure_ascii with compact separators",
        )

    def test_each_run_has_a_new_id_that_sorts_after_the_last(self):
        # Plants: a UUIDv4 id, whose order is chance and whose first 48 bits are no time.
        ids = []
        for run in range(6):
            self.fresh()
            before = time.time_ns() // 1_000_000
            r = self.ask()
            after = time.time_ns() // 1_000_000
            self.assert_success(r)
            ids.append(self.sent(r)["id"])
            made = int(ids[-1].replace("-", "")[:12], 16)
            self.assertTrue(before <= made <= after, "Run %d's id holds the time it was made, in ms" % run)
        self.assertEqual(len(set(ids)), 6)
        self.assertTrue(ids == sorted(ids), "The ids of runs made one after the other sort in that order")

    def test_agent_and_thread_come_from_the_environment(self):
        # Plants: CLAUDECODE taken before CODEX_THREAD_ID, an empty variable counted as set, a thread
        # not lowercased, a thread not checked, and a check that lets a newline through.
        upper = THREAD.upper()
        cases = [
            ({}, "other", None),
            ({"CLAUDECODE": "1"}, "claude-code", None),
            ({"CLAUDECODE": ""}, "other", None),
            ({"CODEX_THREAD_ID": ""}, "other", None),
            ({"CODEX_THREAD_ID": "", "CLAUDECODE": "1"}, "claude-code", None),
            ({"CODEX_THREAD_ID": THREAD}, "codex", THREAD),
            ({"CODEX_THREAD_ID": upper}, "codex", THREAD),
            ({"CODEX_THREAD_ID": upper, "CLAUDECODE": "1"}, "codex", THREAD),
            ({"CODEX_THREAD_ID": "not-a-uuid"}, "codex", None),
            ({"CODEX_THREAD_ID": "not-a-uuid", "CLAUDECODE": "1"}, "codex", None),
            ({"CODEX_THREAD_ID": THREAD + "\n"}, "codex", None),
            ({"CODEX_THREAD_ID": " " + THREAD}, "codex", None),
            ({"CODEX_THREAD_ID": THREAD + "0"}, "codex", None),
            ({"CODEX_THREAD_ID": "x" + THREAD}, "codex", None),
            ({"CODEX_THREAD_ID": "{%s}" % THREAD}, "codex", None),
            ({"CODEX_THREAD_ID": "urn:uuid:" + THREAD}, "codex", None),
            ({"CODEX_THREAD_ID": THREAD.replace("-", "")}, "codex", None),
            ({"CODEX_THREAD_ID": THREAD.replace("a", "g")}, "codex", None),
        ]
        for number, (env, agent, thread) in enumerate(cases):
            with self.subTest(case=number):
                self.fresh()
                r = self.ask(extra=env)
                self.assert_success(r, SENT_NONE if thread is None else SENT_THREAD)
                m = self.sent(r)
                self.assertEqual((m["agent"], m["thread"]), (agent, thread))

    def test_a_working_folder_that_is_not_utf_8_is_replaced(self):
        # Plants: surrogates left in the JSON, and a crash on such a folder.
        folder = os.fsencode(self.root) + b"/odd \xff name \xc3\xa9"
        os.mkdir(folder)
        r = self.ask(cwd=folder)
        self.assert_success(r)
        self.assertEqual(self.sent(r)["cwd"], folder.decode("utf-8", "replace"))

    def test_a_working_folder_that_cannot_be_read_is_an_empty_string(self):
        gone = os.path.join(self.root, "gone")
        os.mkdir(gone)
        r = self.ask(cwd=gone, options={"remove_cwd": True})
        self.assert_success(r)
        self.assertEqual(self.sent(r)["cwd"], "")


class HostName(Base):
    """P4."""

    LONG = "a" + "b" * 30 + "c"

    def test_both_forms_give_the_project_and_the_host(self):
        # Plants: the two forms' host names swapped, a greedy or an unanchored match that cuts a
        # project such as a-host-b, the second form tried first, and the host's name as the group.
        cases = []
        for project in ("demo", "a-host-b", "host", "instanceprofile", "x-instanceprofile-y", self.LONG, "a", "p2"):
            cases.append(("agentspace-host-%s-InstanceProfile-AbC123" % project, project, project))
            for platform in ("windows-amd64", "linux-amd64"):
                cases.append(
                    (
                        "agentspace-%s-host-%s-InstanceProfile-Z9" % (platform, project),
                        project,
                        "%s.%s" % (project, platform),
                    )
                )
        cases.append(("agentspace-host-amd64-host-demo-InstanceProfile-Q1", "amd64-host-demo", "amd64-host-demo"))
        self.assertEqual(len(self.LONG), 32)
        for profile, project, host in cases:
            with self.subTest(profile=profile):
                self.fresh(profile=profile)
                r = self.ask()
                self.assert_success(r)
                m = self.sent(r)
                self.assertEqual((m["project"], m["host"]), (project, host))
                self.assert_group_and_deduplication(self.sns.requests[0], project)

    def test_named_stacks_keep_the_project_as_the_group_from_either_source(self):
        # A short pair fits the former project pattern, and the longest does not. Neither is one project.
        for stack, project, host in (
            ("agentspace-host-demo--build", "demo", "demo.linux-arm64.build"),
            ("agentspace-host-a-host-b--dev", "a-host-b", "a-host-b.linux-arm64.dev"),
            ("agentspace-linux-amd64-host-demo--0789-win-test-01", "demo", "demo.linux-amd64.0789-win-test-01"),
            ("agentspace-windows-amd64-host-p--gpu", "p", "p.windows-amd64.gpu"),
            (f"agentspace-host-{self.LONG}--{'b' * 30}", self.LONG, f"{self.LONG}.linux-arm64.{'b' * 30}"),
        ):
            for shared in (False, True):
                with self.subTest(stack=stack, shared=shared):
                    if shared:
                        r = self.shared(stack)
                    else:
                        self.fresh(profile=f"{stack}-InstanceProfile-A1")
                        r = self.ask()
                    self.assert_success(r)
                    m = self.sent(r)
                    self.assertEqual((m["project"], m["host"]), (project, host))
                    self.assert_group_and_deduplication(self.sns.requests[0], project)
                    self.assertEqual(sum(q.target == PROJECT_TAG for q in self.metadata.requests), int(shared))

    def test_a_broken_pair_never_falls_back_to_a_project_or_another_source(self):
        stacks = [
            "agentspace-linux-arm64-host-demo--build",
            "agentspace-windows-arm64-host-demo--build",
            f"agentspace-{'a' * 70}-amd64-host-demo--build",
        ]
        for pair in (
            "--build",
            "demo--",
            "demo--ab",
            "demo---build",
            "demo--build-",
            "demo--build--again",
            "demo--Build",
            "demo--build.1",
            "demo--build_1",
            f"{self.LONG}x--build",
            f"demo--{'b' * 31}",
        ):
            stacks.extend((f"agentspace-host-{pair}", f"agentspace-linux-amd64-host-{pair}"))
        for stack in stacks:
            with self.subTest(stack=stack):
                self.fresh(profile=f"{stack}-InstanceProfile-A1")
                self.metadata.project_tag = "agentspace-host-demo"
                r = self.ask()
                self.assert_failure(r)
                self.assertIn("name could not be read from its instance profile", r.err)
                self.assertFalse(any(q.target == PROJECT_TAG for q in self.metadata.requests))
                self.assertEqual(self.sns.connections, 0, "Nothing is sent")
                r = self.shared(stack)
                self.assert_failure(r)
                self.assertIn("name could not be read from its project tag", r.err)
                self.assertEqual(self.sns.connections, 0, "Nothing is sent")

    def test_any_other_name_is_refused_and_nothing_is_sent(self):
        # Plants: a match not anchored at either end, `$` that lets a newline through, an upper case
        # or an over-long project accepted, and a guess in place of a refusal.
        names = [
            "xagentspace-host-demo-InstanceProfile-A1",
            "x-agentspace-host-demo-InstanceProfile-A1",
            "agentspace-host-demo-InstanceProfile-A1-x",
            "agentspace-host-demo-InstanceProfile-A1 ",
            "agentspace-host-demo-InstanceProfile-A1\n",
            "agentspace-linux-amd64-host-demo-InstanceProfile-A1\n",
            "agentspace-host-de\nmo-InstanceProfile-A1",
            "agentspace-host-demo\n-InstanceProfile-A1",
            "agentspace-host-Demo-InstanceProfile-A1",
            "agentspace-Linux-amd64-host-demo-InstanceProfile-A1",
            "agentspace-host-demo-InstanceProfile-",
            "agentspace-host-demo-InstanceProfile",
            "agentspace-host-demo-instanceprofile-A1",
            "agentspace-host-demo-Role-A1",
            "agentspace-host-demo",
            "agentspace-InstanceProfile-A1",
            "agentspace-requests-InstanceProfile-A1",
            "otherstack-host-demo-InstanceProfile-A1",
            "agentspace-linux-host-demo-InstanceProfile-A1",
            "agentspace-host--InstanceProfile-A1",
            "agentspace-host--demo-InstanceProfile-A1",
            "agentspace-host-demo--InstanceProfile-A1",
            "agentspace-host-de_mo-InstanceProfile-A1",
            "agentspace-host-de.mo-InstanceProfile-A1",
            "agentspace-host-%sd-InstanceProfile-A1" % self.LONG,
            "agentspace-host-demo-InstanceProfile-A_1",
            "a-path/agentspace-host-demo-InstanceProfile-A1",
            "",
        ]
        for number, profile in enumerate(names):
            with self.subTest(number=number, profile=profile):
                self.fresh(profile=profile)
                r = self.ask()
                self.assert_failure(r)
                if any(c.isspace() for c in profile):
                    # IAM allows no white space in a name, so such an ARN is also a body that is not
                    # in the documented form (P3), and either refusal is right.
                    self.assertRegex(r.err, r"name could not be read|could not read [^.;]*name|metadata service")
                else:
                    self.assertRegex(r.err, r"name could not be read|could not read [^.;]*name")
                self.assertEqual(self.sns.connections, 0, "Nothing is sent")

    def shared(self, tag, replies=()):
        self.fresh(profile=SHARED_PROFILE)
        self.metadata.project_tag = tag
        self.metadata.replies.update(replies)
        return self.ask()

    def test_a_shared_profile_takes_the_name_from_the_tag(self):
        # Plants: the tag not asked for, the tag's value taken as the project, and the two forms swapped.
        for tag, project, host in (
            ("agentspace-host-demo", "demo", "demo"),
            ("agentspace-host-a-host-b", "a-host-b", "a-host-b"),
            ("agentspace-host-%s" % self.LONG, self.LONG, self.LONG),
            ("agentspace-linux-amd64-host-demo", "demo", "demo.linux-amd64"),
            ("agentspace-linux-amd64-host-a-host-b", "a-host-b", "a-host-b.linux-amd64"),
        ):
            with self.subTest(tag=tag):
                r = self.shared(tag)
                self.assert_success(r)
                m = self.sent(r)
                self.assertEqual((m["project"], m["host"]), (project, host))
                self.assert_group_and_deduplication(self.sns.requests[0], project)
                asked = [q for q in self.metadata.requests if q.target == PROJECT_TAG]
                self.assertEqual(len(asked), 1)
                self.assertTrue(asked[0].one("x-aws-ec2-metadata-token") == METADATA_TOKEN, "A GET without the token")

    def test_a_shared_profile_with_no_such_tag_is_refused_and_nothing_is_sent(self):
        # Plants: a guess from the shared profile's own name, a match not anchored at either end, and a 404
        # told as a host with no role.
        for number, tag in enumerate(
            (
                None,
                "",
                "demo",
                "agentspace-shared",
                "agentspace-host-",
                "agentspace-host-Demo",
                "agentspace-host-demo\n",
                " agentspace-host-demo",
                "xagentspace-host-demo",
                "agentspace-host-demo-",
                "agentspace-linux-host-demo",
                "agentspace-host-%sd" % self.LONG,
            )
        ):
            with self.subTest(number=number):
                r = self.shared(tag)
                self.assert_failure(r)
                self.assertRegex(r.err, r"name could not be read from its project tag")
                self.assertEqual(self.sns.connections, 0, "Nothing is sent")
        for number, answer in enumerate(((500, b"agentspace-host-demo"), (200, b"\xff"))):
            with self.subTest(answer=number):
                r = self.shared("agentspace-host-demo", {PROJECT_TAG: answer})
                self.assert_failure(r)
                self.assertRegex(r.err, r"instance metadata service")
                self.assertEqual(self.sns.connections, 0, "Nothing is sent")

    def test_a_host_with_a_profile_of_its_own_is_not_asked_for_the_tag(self):
        # Plants: the tag read on every host, whose metadata has no tags, or trusted over the profile.
        for profile in (
            PROFILE,
            "agentspace-shared-WindowsInstanceProfile-A1",
            "agentspace-shared-LinuxInstanceProfile-A_1",
            "xagentspace-shared-LinuxInstanceProfile-A1",
            "agentspace-shared-LinuxInstanceProfile-",
        ):
            with self.subTest(profile=profile):
                self.fresh(profile=profile)
                self.metadata.project_tag = "agentspace-host-other"
                r = self.ask()
                self.assertNotIn(PROJECT_TAG, [q.target for q in self.metadata.requests])
                if profile == PROFILE:
                    self.assert_success(r)
                    self.assertEqual(self.sent(r)["project"], "demo")
                else:
                    self.assert_failure(r)
                    self.assertRegex(r.err, r"name could not be read from its instance profile")
                    self.assertEqual(self.sns.connections, 0, "Nothing is sent")


class Service(Base):
    """P3."""

    def test_imdsv2_with_a_60_second_token_on_every_get(self):
        # Plants: a GET without the token (the stand-in answers 401), and another token lifetime.
        r = self.ask()
        self.assert_success(r)
        asked = self.metadata.requests
        self.assertEqual((asked[0].method, asked[0].target), ("PUT", TOKEN_PATH))
        self.assertEqual(asked[0].one("x-aws-ec2-metadata-token-ttl-seconds"), "60")
        self.assertEqual(
            sorted({(q.method, q.target) for q in asked[1:]}),
            sorted({("GET", INFO), ("GET", DOCUMENT), ("GET", ROLES), ("GET", ROLES + ROLE)}),
        )
        for q in asked[1:]:
            self.assertTrue(q.one("x-aws-ec2-metadata-token") == METADATA_TOKEN, "A GET without the token")

    def test_aws_ec2_metadata_disabled_is_ignored(self):
        r = self.ask(extra={"AWS_EC2_METADATA_DISABLED": "true"})
        self.assert_success(r)

    def message_with_the_service_down(self):
        down = self.standin(Refusing())
        saved, self.metadata = self.metadata, down
        env = self.environment()
        self.metadata = saved
        r = self.finish(self.start(env), b"hello\n")
        self.assert_failure(r)
        self.assertTrue("instance metadata service" in r.err, "It names the metadata service")
        self.assertEqual(self.sns.connections, 0)
        return r.err

    def test_metadata_down(self):
        self.message_with_the_service_down()

    def one(self, change, secrets=()):
        self.fresh()
        change(self.metadata)
        r = self.ask(secrets=secrets)
        self.assert_failure(r)
        self.assertEqual(self.sns.connections, 0, "Nothing is sent")
        return r

    def test_a_404_means_the_host_has_no_role(self):
        # Plants: the no-role case told as a broken metadata service.
        down = self.message_with_the_service_down()
        for path in (INFO, ROLES, ROLES + ROLE):
            with self.subTest(path=path.replace(ROLE, "<role>")):
                r = self.one(lambda m: m.replies.__setitem__(path, (404, b"<html>Not Found</html>")))
                self.assertTrue("role" in r.err, "It says the host has no role")
                self.assertFalse("instance metadata service" in r.err, "It has its own message")
                self.assertNotEqual(r.err, down)

    def assert_metadata_message(self, r):
        self.assertTrue("instance metadata service" in r.err, "It names the metadata service")

    def test_another_status_is_the_metadata_message(self):
        # Plants: a status not checked, so an error's body is read as the answer.
        for path, status in (
            (TOKEN_PATH, 403),
            (TOKEN_PATH, 404),
            (TOKEN_PATH, 500),
            (INFO, 401),
            (INFO, 500),
            (DOCUMENT, 404),
            (DOCUMENT, 503),
            (ROLES, 500),
            (ROLES + ROLE, 500),
            (ROLES + ROLE, 302),
        ):
            with self.subTest(path=path.replace(ROLE, "<role>"), status=status):
                body = json.dumps(Service.value_of(self.metadata, path)).strip('"').encode()
                r = self.one(lambda m: m.replies.__setitem__(path, (status, body)))
                self.assert_metadata_message(r)

    @staticmethod
    def value_of(metadata, path):
        return metadata.token if path == TOKEN_PATH else metadata.documented(path)

    def test_a_body_not_in_the_documented_form(self):
        # Plants: a parse error that escapes, a member not checked, and a Code not read.
        good = {path: self.metadata.documented(path) for path in (INFO, DOCUMENT, ROLES + ROLE)}

        def without(path, member):
            value = dict(good[path])
            del value[member]
            return (path, json.dumps(value).encode())

        def with_(path, member, value):
            return (path, json.dumps(dict(good[path], **{member: value})).encode())

        cases = {
            "info junk": (INFO, b"<html>junk</html>"),
            "info empty": (INFO, b""),
            "info a list": (INFO, b"[1]"),
            "info a string": (INFO, b'"InstanceProfileArn"'),
            "info not utf-8": (INFO, b"\xff\xfe{}"),
            "info no arn": without(INFO, "InstanceProfileArn"),
            "info arn a number": with_(INFO, "InstanceProfileArn", 5),
            "info arn no profile": with_(INFO, "InstanceProfileArn", "arn:aws:iam::123456789012:role/x"),
            "document junk": (DOCUMENT, b"{"),
            "document no account": without(DOCUMENT, "accountId"),
            "document account a list": with_(DOCUMENT, "accountId", ["123456789012"]),
            "role empty": (ROLES, b""),
            "credentials junk": (ROLES + ROLE, b"not json"),
            "credentials failed": with_(ROLES + ROLE, "Code", "AssumeRoleUnauthorizedAccess"),
            "credentials no code": without(ROLES + ROLE, "Code"),
            "credentials no key": without(ROLES + ROLE, "AccessKeyId"),
            "credentials no secret": without(ROLES + ROLE, "SecretAccessKey"),
            "credentials no token": without(ROLES + ROLE, "Token"),
            "credentials token a number": with_(ROLES + ROLE, "Token", 7),
        }
        for name, (path, body) in cases.items():
            with self.subTest(name):
                r = self.one(lambda m: m.replies.__setitem__(path, (200, body)))
                if name != "info arn no profile":
                    self.assert_metadata_message(r)

    def test_a_body_past_64_kib_is_not_taken(self):
        # Plants: the body read without a limit.
        value = dict(self.metadata.documented(INFO), Padding="p" * 100000)
        r = self.one(lambda m: m.replies.__setitem__(INFO, (200, json.dumps(value).encode())))
        self.assert_metadata_message(r)

    def test_an_account_that_is_not_12_digits(self):
        # Plants: the account not checked, `$` that lets a newline through, and a check that takes
        # any script's digits.
        for number, account in enumerate(
            (
                "12345678901",
                "1234567890123",
                "12345678901a",
                "",
                "123456789012\n",
                " 123456789012",
                "１２３４５６７８９０１２",  # noqa: RUF001  # Digits that are not ASCII, on purpose
                "123456789012:x",
            )
        ):
            with self.subTest(number=number):
                r = self.one(lambda m: setattr(m, "account", account))
                self.assert_metadata_message(r)

    def test_a_role_name_that_is_not_one(self):
        # Plants: the role's name put into a path or a header unchecked.
        for number, role in enumerate(
            ("bad role", "a/b", "../info", "x" * 65, "rôle", "a\nb", "r\r\nX-Injected: 1", "role?x=1", "a#b", "%2e%2e")
        ):
            with self.subTest(number=number):
                r = self.one(lambda m: setattr(m, "role", role))
                self.assert_metadata_message(r)
                for q in self.metadata.requests:
                    self.assertFalse(q.all("x-injected"), "A header the role's name planted")
                    self.assertIn(q.target, (TOKEN_PATH, INFO, DOCUMENT, ROLES), "No path from such a name")

    def test_a_role_name_of_64_allowed_characters_is_taken(self):
        role = "a_+=,.@-" + "Z9" * 28
        self.assertEqual(len(role), 64)
        self.metadata.role = role
        r = self.ask(secrets=[("the role's name", role)])
        self.assert_success(r)

    def test_a_value_with_cr_or_lf_never_reaches_a_header(self):
        # Plants: a value put into a header as it came. The folded form is one http.client lets
        # through.
        def token(value):
            return lambda m: setattr(m, "token", value)

        def credential(name, value):
            return lambda m: m.credentials.__setitem__(name, value)

        planted = "PLANTEDVALUE"
        cases = {
            "metadata token folded": token(planted + "\r\n folded"),
            "metadata token two lines": token(planted + "\r\nX-Injected: 1"),
            "session token folded": credential("Token", planted + "\r\n folded"),
            "session token newline": credential("Token", planted + "\n\tfolded"),
            "session token two lines": credential("Token", planted + "\r\nX-Injected: 1"),
            "access key folded": credential("AccessKeyId", planted + "\r\n folded"),
        }
        for name, change in cases.items():
            with self.subTest(name):
                self.one(change, secrets=[("the planted value", planted)])
                for q in self.metadata.requests + self.sns.requests:
                    self.assertFalse(q.all("x-injected"), "A planted header arrived")
                    for header, value in q.headers:
                        self.assertFalse(
                            planted in value or "folded" in value,
                            "A value with CR or LF reached the header %s" % header,
                        )
                        self.assertNotIn(header[:1], (" ", "\t"), "A folded header line arrived")

    def test_no_answer_ends_in_3_seconds_a_call(self):
        # Plants: no timeout on the metadata calls, or another one.
        self.metadata.replies[TOKEN_PATH] = "hang"
        r = self.ask()
        self.assert_failure(r)
        self.assert_metadata_message(r)
        self.assertEqual(self.sns.connections, 0)
        self.assertGreater(r.elapsed, 2.5, "The wait for an answer, in seconds")
        self.assertLess(r.elapsed, 9, "The wait for an answer, in seconds")

    def test_the_scale_shortens_the_metadata_wait(self):
        self.metadata.replies[INFO] = "hang"
        r = self.ask(scale=0.1)
        self.assert_failure(r)
        self.assert_metadata_message(r)
        self.assertLess(r.elapsed, 2.5, "The wait for an answer at a tenth, in seconds")


class Publish(Base):
    """P6, P8 and A1."""

    def test_the_request_is_the_pinned_one(self):
        # Plants: another path, host, content type, parameter or topic, the old topic's name, the group
        # or the deduplication ID left out, a header left unsigned or the token unsent, and another
        # scope.
        r = self.ask(secrets=[("the message's group", "demo")])
        self.assert_success(r)
        self.assertEqual(len(self.sns.requests), 1)
        q = self.sns.requests[0]
        self.assertEqual((q.method, q.target), ("POST", "/"))
        self.assertEqual(q.all("host"), [SNS_HOST])
        self.assertEqual(q.all("content-type"), [FORM_TYPE])
        self.assertTrue(q.all("x-amz-security-token") == [SESSION_TOKEN], "The session token's header")
        stamp = q.one("x-amz-date")
        self.assertRegex(stamp or "", r"\A\d{8}T\d{6}Z\Z")
        when = datetime.datetime.strptime(stamp, "%Y%m%dT%H%M%SZ").replace(tzinfo=datetime.UTC)
        self.assertLess(abs(when.timestamp() - time.time()), 60)
        match = re.fullmatch(
            r"AWS4-HMAC-SHA256 Credential=([^/]+)/([^,]+), SignedHeaders=([^,]+), "
            r"Signature=[0-9a-f]{64}",
            q.one("authorization") or "",
        )
        self.assertIsNotNone(match, "The Authorization header's form")
        self.assertTrue(match.group(1) == ACCESS_KEY, "The access key in the Credential")  # pyright: ignore[reportOptionalMemberAccess]  # The line above asserted a match
        self.assertEqual(match.group(2), "%s/us-east-2/sns/aws4_request" % stamp[:8])  # pyright: ignore[reportOptionalMemberAccess]  # The line above asserted a match
        self.assertEqual(match.group(3), "content-type;host;x-amz-date;x-amz-security-token")  # pyright: ignore[reportOptionalMemberAccess]  # The line above asserted a match
        self.assertEqual(int(q.one("content-length")), len(q.body))
        self.assertRegex(q.body.decode("ascii"), r"\A[A-Za-z0-9_.~%+&=*-]+\Z", "Percent-encoded")
        form = q.form()
        self.assertEqual(
            sorted(k for k, _ in form),
            ["Action", "Message", "MessageDeduplicationId", "MessageGroupId", "TopicArn", "Version"],
        )
        values = dict(form)
        self.assertEqual((values["Action"], values["Version"]), ("Publish", "2010-03-31"))
        self.assertTrue(values["TopicArn"] == TOPIC, "The topic is us-east-2's agentspace-requests.fifo")
        self.assert_group_and_deduplication(q, "demo")

    def test_the_signature_check_sees_one_changed_byte(self):
        # Proves this file's verifier: it holds for the request, and not for a changed one.
        r = self.ask()
        self.assert_success(r)
        q = self.sns.requests[0]
        self.assertTrue(q.signature_holds())
        self.assertFalse(q.signature_holds(body=q.body[:-1] + bytes([q.body[-1] ^ 1])))
        stamp = q.one("x-amz-date")
        other = stamp[:-2] + str((int(stamp[-2]) + 1) % 10) + "Z"  # One second's digit, always changed.
        self.assertFalse(q.signature_holds(change=("x-amz-date", other)))
        self.assertFalse(q.signature_holds(change=("x-amz-security-token", SESSION_TOKEN + "x")))
        self.assertFalse(q.signature_holds(change=("host", "sns.us-west-2.amazonaws.com")))
        self.assertFalse(q.signature_holds(secret=SECRET_KEY + "x"))

    def test_metadata_of_another_region_still_calls_us_east_2(self):
        # A1. Plants: the region taken from the instance's metadata.
        self.fresh(region="us-west-2")
        r = self.ask()
        self.assert_success(r)
        q = self.sns.requests[0]
        self.assertEqual(q.all("host"), [SNS_HOST])
        self.assertTrue(dict(q.form())["TopicArn"] == TOPIC, "The topic's region")
        self.assertTrue("/us-east-2/sns/aws4_request," in q.one("authorization"), "The scope's region")

    def test_the_account_is_the_metadata_s(self):
        other = "210987654321"
        self.fresh(account=other)
        r = self.ask(secrets=[("the account", other)])
        self.assert_success(r)
        self.assertTrue(
            dict(self.sns.requests[0].form())["TopicArn"] == TOPIC.replace(ACCOUNT, other), "The topic's account"
        )

    def test_the_success_lines(self):
        # P8, both lines exactly, and nothing on stderr.
        for env, line in (
            ({"CODEX_THREAD_ID": THREAD}, SENT_THREAD),
            ({"CLAUDECODE": "1"}, SENT_NONE),
            ({}, SENT_NONE),
            ({"CODEX_THREAD_ID": "x"}, SENT_NONE),
        ):
            with self.subTest(env=sorted(env)):
                self.fresh()
                self.assert_success(self.ask(extra=env), line)


class Tries(Base):
    """P7."""

    def run_plan(self, plan, scale=0.2, **kwargs):
        self.fresh()
        self.sns.plan = plan
        return self.ask(scale=scale, **kwargs)

    def assert_may(self, r):
        self.assert_failure(r)
        self.assertTrue(MAY in r.err, "The line says it may have been sent")
        self.assertFalse("nothing was sent" in r.err, "It MUST NOT say nothing was sent")

    def test_a_403_is_one_try_with_its_code_and_without_aws_s_message(self):
        # Plants: a 4xx retried, the Message shown (it holds ARNs; `clean` looks for it).
        r = self.run_plan([(403, refused("AuthorizationError"))])
        self.assert_failure(r)
        self.assertEqual(
            r.err, "agentspace-ask: AWS refused the request (HTTP 403, AuthorizationError); nothing was sent.\n"
        )
        self.assertEqual(len(self.sns.requests), 1)

    def test_a_refusal_s_code_is_shown_only_when_it_is_plain(self):
        cases = [
            (404, b"<html>Not Found</html>", "no code"),
            (400, b"", "no code"),
            (400, refused("Invalid Parameter"), "no code"),
            (403, refused("arn:aws:iam::123456789012:x"), "no code"),
            (400, refused("A" * 65), "no code"),
            (400, refused("A" * 64), "A" * 64),
            (400, refused("AWS.SimpleQueueService.NonExistent1"), "AWS.SimpleQueueService.NonExistent1"),
            (429, refused("Throttled"), "Throttled"),
            (401, b"\xff\xfe", "no code"),
        ]
        for number, (status, body, code) in enumerate(cases):
            with self.subTest(number=number, status=status):
                r = self.run_plan([(status, body)])
                self.assert_failure(r)
                self.assertEqual(
                    r.err, "agentspace-ask: AWS refused the request (HTTP %d, %s); nothing was sent.\n" % (status, code)
                )
                self.assertEqual(len(self.sns.requests), 1, "Tries for a status that is not a 5xx")

    def test_a_redirect_is_not_followed(self):
        # Plants: a redirect followed, to a server that would get the signed request.
        for status in (301, 302, 303, 307, 308):
            with self.subTest(status=status):
                other = self.standin(Sns())
                r = self.run_plan([(status, b"", [("Location", other.url + "/")])])
                self.assert_failure(r)
                self.assertEqual(
                    r.err, "agentspace-ask: AWS refused the request (HTTP %d, no code); nothing was sent.\n" % status
                )
                self.assertEqual((len(self.sns.requests), other.connections), (1, 0))

    def test_a_500_then_a_200_is_success_with_one_message_signed_anew(self):
        # Plants: a new id or a new message per try, the first try's signature sent again, and the
        # wait of 1 second left out.
        self.sns.plan = [(500, refused("InternalError")), "ok"]
        r = self.ask()
        self.assert_success(r)
        self.assertEqual(len(self.sns.requests), 2)
        first, second = self.sns.requests
        self.assertTrue(first.body == second.body, "The same message and id on each try")
        self.assertNotEqual(first.one("x-amz-date"), second.one("x-amz-date"), "Signed anew")
        self.assertGreater(second.at - first.at, 0.95, "The wait before the second try, in seconds")

    def test_every_try_carries_the_same_id_deduplication_id_and_group(self):
        # D204 F2, on a host whose name is not its project's. Plants: a new deduplication ID for each
        # try, and the host's name as the group.
        self.fresh(profile=OTHER_PROFILE)
        self.sns.plan = [(500, refused("InternalError")), "close", "ok"]
        r = self.ask(scale=0.2)
        self.assert_success(r)
        self.assertEqual(len(self.sns.requests), 3)
        self.assertEqual(self.sent(r)["host"], "demo.linux-amd64")
        for request in self.sns.requests:
            self.assert_group_and_deduplication(request, "demo")
        self.assertEqual(len({json.loads(q.message())["id"] for q in self.sns.requests}), 1, "Ids")

    def test_three_tries_with_1_then_3_seconds_between_them(self):
        # Plants: more or fewer tries, one wait for both, and the waits not scaled.
        r = self.run_plan([(503, b"")], scale=0.5)
        self.assert_may(r)
        self.assertEqual(len(self.sns.requests), 3)
        a, b, c = self.sns.requests
        self.assertTrue(a.body == b.body == c.body, "The same message and id on each try")
        self.assertTrue(0.45 < b.at - a.at < 1.3, "The first wait at half: %.2f s" % (b.at - a.at))
        self.assertTrue(1.4 < c.at - b.at < 2.6, "The second wait at half: %.2f s" % (c.at - b.at))

    def test_500_three_times_may_have_been_sent(self):
        for status in (500, 502, 599):
            with self.subTest(status=status):
                r = self.run_plan([(status, refused("InternalError"))])
                self.assert_may(r)
                self.assertEqual(len(self.sns.requests), 3)

    def test_a_third_try_can_succeed(self):
        r = self.run_plan([(500, b""), "close", "ok"])
        self.assert_success(r)
        self.assertEqual(len(self.sns.requests), 3)

    def test_after_a_try_that_may_have_arrived_a_4xx_says_so(self):
        # Plants: "nothing was sent" after a try whose request was read.
        for first in ("close", (500, b""), "cut"):
            with self.subTest(first=str(first)):
                r = self.run_plan([first, (403, refused("AuthorizationError"))])
                self.assert_may(r)
                self.assertEqual(len(self.sns.requests), 2, "The 403 is not tried again")

    def test_a_connection_closed_after_the_request_is_tried_again(self):
        r = self.run_plan(["close"])
        self.assert_may(r)
        self.assertEqual(len(self.sns.requests), 3)

    def test_a_cut_off_answer_is_tried_again(self):
        # Plants: half an answer taken as success, or as final.
        r = self.run_plan(["cut", "ok"])
        self.assert_success(r)
        self.assertEqual(len(self.sns.requests), 2)
        r = self.run_plan(["cut"])
        self.assert_may(r)
        self.assertEqual(len(self.sns.requests), 3)

    def test_a_200_with_no_message_id_may_have_been_sent(self):
        # Plants: any 200 taken as success, and such a 200 tried again.
        for number, body in enumerate(
            (b"", b"<PublishResponse></PublishResponse>", b"OK", refused("AuthorizationError"))
        ):
            with self.subTest(number=number):
                r = self.run_plan([(200, body)])
                self.assert_may(r)
                self.assertEqual(len(self.sns.requests), 1)

    def test_another_2xx_is_not_success(self):
        r = self.run_plan([(204, b"")])
        self.assert_failure(r)
        self.assertEqual(len(self.sns.requests), 1)

    def unreachable(self, full):
        nowhere = self.standin(Refusing(full))
        env = self.environment({SNS: nowhere.url}, scale=0.1)
        r = self.finish(self.start(env), b"hello\n")
        self.assert_failure(r)
        self.assertRegex(
            r.err,
            r"\Aagentspace-ask: .*could not reach Amazon SNS \([A-Za-z][A-Za-z -]{0,39}\); "
            r"nothing was sent\.\n\Z",
        )
        self.assertFalse(MAY in r.err)
        self.assertEqual(r.named("connect").count(nowhere.port), 3, "Tries to connect")
        return r

    def test_a_refused_connection_sent_nothing(self):
        # Plants: a connection failure told as "may have been sent", or not tried again.
        self.unreachable(False)

    def test_a_connect_that_times_out_sent_nothing(self):
        # Plants: every time-out told as "may have been sent".
        r = self.unreachable(True)
        self.assertLess(r.elapsed, 9)

    def test_an_exception_s_text_is_never_shown(self):
        # Plants: the reason made from an exception's text, and a failure that prints a traceback.
        for kind in ("OSError", "RuntimeError"):
            with self.subTest(kind=kind):
                self.fresh()
                r = self.ask(scale=0.1, options={"boom_port": self.sns.port, "boom": kind})
                self.assert_failure(r)
                self.assertEqual(len(self.sns.requests), 0)


class Deadline(Base):
    """P7's time limits, scaled."""

    def test_a_server_that_never_answers(self):
        # Plants: no timeout on a try. At a tenth, a try is 1 s and the whole run at most 6 s.
        self.sns.plan = ["hang"]
        r = self.ask(scale=0.1)
        self.assert_failure(r)
        self.assertTrue(MAY in r.err)
        self.assertEqual(len(self.sns.requests), 3)
        a, b = self.sns.requests[0], self.sns.requests[1]
        self.assertTrue(1.0 < b.at - a.at < 2.5, "A try and its wait at a tenth: %.2f s" % (b.at - a.at))
        self.assertLess(r.elapsed, 10, "The whole run at a tenth, in seconds")

    def drip(self, plan):
        self.fresh()
        self.sns.plan = [plan]
        r = self.ask(scale=0.1)
        self.assert_failure(r)
        self.assertTrue(MAY in r.err, "The line says it may have been sent")
        self.assertLess(r.elapsed, 12, "The whole run, whose deadline is 6 s, in seconds")

    def test_an_answer_whose_headers_never_end(self):
        # Plants: the deadline left out, so that a byte now and then holds the run for ever.
        self.drip("drip")

    def test_an_answer_whose_body_never_ends(self):
        self.drip("drip-body")

    def test_a_metadata_answer_that_never_ends(self):
        for how in ("drip", "drip-body"):
            with self.subTest(how=how):
                self.fresh()
                self.metadata.replies[INFO] = how
                r = self.ask(scale=0.1)
                self.assert_failure(r)
                self.assertFalse(MAY in r.err, "Nothing was sent")
                self.assertEqual(self.sns.connections, 0)
                self.assertLess(r.elapsed, 12, "The whole run, whose deadline is 6 s, in seconds")


class WholeRun(Base):
    """P7's one deadline for the whole run. Each call's own time-out is left as it is, and DEADLINE_S is
    lowered below it, so nothing but the deadline can end these runs in time."""

    def within(self, seconds, **kwargs):
        return self.ask(options={"changes": {"deadline": seconds}}, **kwargs)

    def test_it_ends_a_metadata_call(self):
        # Plants: a metadata call held by its own 3 seconds alone.
        self.metadata.replies[TOKEN_PATH] = "hang"
        r = self.within(1)
        self.assert_failure(r)
        self.assertFalse(MAY in r.err, "Nothing was sent")
        self.assertLess(r.elapsed, 2.5, "The whole run, whose deadline is 1 s, in seconds")

    def test_it_ends_a_try(self):
        # Plants: a try held by its own 10 seconds alone.
        self.sns.plan = ["hang"]
        r = self.within(2)
        self.assert_failure(r)
        self.assertTrue(MAY in r.err, "The line says it may have been sent")
        self.assertEqual(len(self.sns.requests), 1)
        self.assertLess(r.elapsed, 5, "The whole run, whose deadline is 2 s, in seconds")

    def test_no_wait_runs_past_it(self):
        # Plants: a wait taken whatever is left. The second wait, 3 s, would end after the deadline.
        self.sns.plan = [(503, b"")]
        r = self.within(3)
        self.assert_failure(r)
        self.assertTrue(MAY in r.err, "The line says it may have been sent")
        self.assertEqual(len(self.sns.requests), 2)
        self.assertLess(r.elapsed, 2.9, "The whole run, whose deadline is 3 s, in seconds")


class RealPath(Base):
    """P6 and P7 on the way to the real SNS, which a run with the seams set never takes. It holds no case."""

    def by_name(self, trust=None, lookup=None, scale=1.0, **kwargs):
        to = {"metadata": self.metadata.port, "port": self.sns.port, "trust": trust, "lookup": lookup, "scale": scale}
        r = self.ask(options={"changes": {"tls": to}}, **kwargs)
        for host, port in {tuple(e[1:]) for e in r.events if e[0] == "lookup"}:
            self.assertEqual((host, port), (SNS_HOST, 443), "The name looked up")
        return r

    def assert_not_reached(self, r, reason):
        self.assert_failure(r)
        self.assertEqual(
            r.err, "agentspace-ask: The host could not reach Amazon SNS (%s); nothing was sent.\n" % reason
        )
        self.assertEqual(len(self.sns.requests), 0, "Requests the server read")


class LookUp(RealPath):
    def test_a_name_lookup_that_hangs_is_bounded(self):
        # Plants: the lookup waited for, which no time-out of Python's ends, and waited for at exit.
        r = self.by_name(lookup="hangs", scale=0.1)
        self.assert_not_reached(r, "the name lookup timed out")
        self.assertLess(r.elapsed, 9, "Three tries of 1 s and their waits, in seconds")

    def test_a_name_lookup_that_fails(self):
        r = self.by_name(lookup="fails", scale=0.1)
        self.assert_not_reached(r, "the name lookup failed")
        self.assertEqual(len([e for e in r.events if e[0] == "lookup"]), 3, "Tries")

    def test_the_program_s_own_context_checks_the_certificate_and_the_name(self):
        # Plants: verification or the host name check turned off, and a file for TLS's keys. The guard
        # runs Python isolated, as the program's first line does.
        r = self.ask(options={"changes": {"context": True}}, extra={"SSLKEYLOGFILE": os.path.join(self.tmp, "keys")})
        self.assertEqual([e[1:] for e in r.events if e[0] == "context"], [[True, True, True]])


class Tls(RealPath):
    """TLS and the certificate, against a server on 127.0.0.1. The certificates are made here, for one
    run, by openssl."""

    @classmethod
    def setUpClass(cls):
        openssl = shutil.which("openssl", path="/usr/bin:/bin")
        if openssl is None:
            raise unittest.SkipTest("There is no openssl here to make a certificate with")
        cls.folder = tempfile.mkdtemp(prefix="ask-tls-")
        cls.addClassCleanup(shutil.rmtree, cls.folder, ignore_errors=True)
        cls.pairs = {}
        for name in (SNS_HOST, "sns.us-east-2.example.invalid"):
            pair = [os.path.join(cls.folder, name + end) for end in (".crt", ".key")]
            subprocess.run(
                [
                    openssl,
                    "req",
                    "-x509",
                    "-newkey",
                    "ec",
                    "-pkeyopt",
                    "ec_paramgen_curve:prime256v1",
                    "-nodes",
                    "-days",
                    "2",
                    "-subj",
                    "/CN=" + name,
                    "-addext",
                    "subjectAltName=DNS:" + name,
                    "-out",
                    pair[0],
                    "-keyout",
                    pair[1],
                ],
                env={"HOME": cls.folder},
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=True,
                timeout=60,
            )
            cls.pairs[name] = pair

    def serve(self, name=SNS_HOST, stall=None):
        self.sns.close()
        self.sns = self.standin(TlsSns(*self.pairs[name], stall))  # pyright: ignore[reportCallIssue]  # Each pair is a certificate and its key

    def test_a_trusted_certificate_with_the_right_name_is_accepted(self):
        self.serve()
        r = self.by_name(self.pairs[SNS_HOST][0])
        self.assert_success(r)
        self.assertEqual(len(self.sns.requests), 1)

    def test_an_untrusted_certificate_is_refused_and_nothing_is_sent(self):
        # Plants: verification off, and such a failure told as "may have been sent".
        self.serve()
        r = self.by_name(scale=0.1)
        self.assert_not_reached(r, "the server's TLS certificate was not accepted")
        self.assertEqual(self.sns.connections, 3, "Tries")

    def test_the_environment_cannot_add_a_certificate(self):
        # Plants: SSL_CERT_FILE or SSL_CERT_DIR left to OpenSSL (P6: the system's certificates).
        self.serve()
        env = {"SSL_CERT_FILE": self.pairs[SNS_HOST][0], "SSL_CERT_DIR": self.folder}
        self.environment_events = None  # It takes both out of its own environment.
        r = self.by_name(scale=0.1, extra=env)
        self.assert_not_reached(r, "the server's TLS certificate was not accepted")

    def test_a_trusted_certificate_with_another_name_is_refused(self):
        # Plants: the host name check off, or the name left out of the call.
        name = "sns.us-east-2.example.invalid"
        self.serve(name)
        r = self.by_name(self.pairs[name][0], scale=0.1)
        self.assert_not_reached(r, "the server's TLS certificate was not accepted")

    def test_a_handshake_that_never_ends_is_bounded(self):
        # Plants: no time-out on the handshake. At a tenth, a try is 1 s.
        for stall in ("silent", "drip"):
            with self.subTest(stall=stall):
                self.serve(stall=stall)
                r = self.by_name(self.pairs[SNS_HOST][0], scale=0.1)
                self.assert_not_reached(r, "the TLS connection timed out")
                self.assertEqual(self.sns.connections, 3, "Tries")
                self.assertLess(r.elapsed, 9, "Three tries of 1 s and their waits, in seconds")

    def test_a_server_that_speaks_no_tls(self):
        # The stand-in without TLS, which reads the handshake as a request that never ends.
        self.sns.serve = lambda conn: (conn.sendall(b"HTTP/1.1 400 No\r\n\r\n"), conn.close())  # pyright: ignore[reportAttributeAccessIssue]  # The case replaces what it does
        r = self.by_name(self.pairs[SNS_HOST][0], scale=0.1)
        self.assert_not_reached(r, "the TLS connection failed")


class Secrets(Base):
    """P9. `clean` holds its printing rules after every run of every case."""

    def test_no_proxy_is_used(self):
        # Plants: urllib's openers, and a proxy read from the environment.
        proxy = self.standin(Sns())
        env = dict.fromkeys(
            ("http_proxy", "https_proxy", "all_proxy", "HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"), proxy.url
        )
        r = self.ask(extra=env)
        self.assert_success(r)
        self.assertEqual(proxy.connections, 0, "Connections to the proxy")
        self.assertEqual(len(self.sns.requests), 1)

    def test_a_failure_nobody_foresaw_is_one_line(self):
        # Plants: a traceback, and a value in the line. A token that no header can carry, a secret
        # that does not encode and a body nested past Python's limit.
        cases = {
            "session token outside latin-1": lambda m: m.credentials.__setitem__("Token", "EXAMPLEVALUE\u0100"),
            "secret with a surrogate": lambda m: m.credentials.__setitem__("SecretAccessKey", "EXAMPLEVALUE\ud800"),
            "a nested body": lambda m: m.replies.__setitem__(INFO, (200, b"[" * 60000)),
        }
        for name, change in cases.items():
            with self.subTest(name):
                self.fresh()
                change(self.metadata)
                r = self.ask(scale=0.2, secrets=[("a made-up value", "EXAMPLEVALUE")])
                self.assert_failure(r)

    def test_sigint_while_it_reads_ends_it_with_one_line(self):
        # Plants: a KeyboardInterrupt left to the interpreter.
        process = self.start(self.environment())
        end = time.monotonic() + 15
        while not os.path.exists(process.log) and time.monotonic() < end:  # pyright: ignore[reportAttributeAccessIssue]  # start() set it
            time.sleep(0.02)
        time.sleep(1)  # The program's imports are done, and it waits on stdin, which stays open.
        began = time.monotonic()
        process.send_signal(signal.SIGINT)
        process.wait(15)
        r = self.finish(process, b"", began)
        self.assertEqual((r.code, r.out), (1, ""))
        self.assertTrue(r.err.endswith("\n") and r.err.count("\n") == 1, "One line on stderr")
        self.assertTrue("nothing was sent" in r.err)
        self.assert_no_call(r)

    def test_sigint_ends_it_with_one_line(self):
        self.sns.plan = ["hang"]
        process = self.start(self.environment())
        process.stdin.write(b"hello\n")  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        process.stdin.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        process.stdin = None
        end = time.monotonic() + 15
        while not self.sns.requests and time.monotonic() < end:
            time.sleep(0.02)
        self.assertEqual(len(self.sns.requests), 1, "The request reached the stand-in")
        time.sleep(0.2)
        began = time.monotonic()
        process.send_signal(signal.SIGINT)
        r = self.finish(process, None, began)
        self.assertIn(r.code, (1, 130, -signal.SIGINT))
        self.assertNotEqual(r.code, -signal.SIGINT, "It ends with a line, not by the signal alone")
        self.assertEqual(r.out, "")
        self.assertTrue(r.err.endswith("\n") and r.err.count("\n") == 1, "One line on stderr")
        self.assertTrue(MAY in r.err, "The request had gone out, so it may have been sent")
        self.assertLess(r.elapsed, 5)

    def test_sigint_after_it_was_sent_is_no_traceback(self):
        # Plants: the success line written where a KeyboardInterrupt is not caught. A full pipe holds
        # the program at that line until the signal has come.
        read, write = os.pipe()
        try:
            os.set_blocking(write, False)
            filled = 0
            try:
                while True:
                    filled += os.write(write, b"x" * 4096)
            except BlockingIOError:
                pass
            os.set_blocking(write, True)
            process = self.start(self.environment(), stdout=write)
        finally:
            os.close(write)
        self.addCleanup(os.close, read)
        process.stdin.write(b"hello\n")  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        process.stdin.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was started with a pipe
        process.stdin = None
        end = time.monotonic() + 15
        while not self.sns.requests and time.monotonic() < end:
            time.sleep(0.02)
        time.sleep(1)  # The answer is read, and the program waits to write its line.
        process.send_signal(signal.SIGINT)
        time.sleep(0.3)
        out = b""
        while len(out) < filled:
            out += os.read(read, 65536)
        r = self.finish(process, None)
        self.assertEqual((r.code, r.err), (0, ""), "It was sent")
        self.assertTrue((out + os.read(read, 65536))[filled:] == SENT_NONE.encode(), "The one line")

    def test_a_reader_that_is_gone_prints_no_traceback(self):
        # Plants: a BrokenPipeError left to the interpreter.
        for args, text in (((), b"hello\n"), (("--help",), b"")):
            with self.subTest(args=args):
                self.fresh()
                read, write = os.pipe()
                os.close(read)
                try:
                    process = self.start(self.environment(), args, stdout=write)
                finally:
                    os.close(write)
                r = self.finish(process, text)
                self.assertIn(r.code, (0, 1, -signal.SIGPIPE))
                self.assertLessEqual(r.err.count("\n"), 1)

    def test_closed_streams_print_no_traceback(self):
        # Plants: a sys.stdout of None written to, and stdin's error left to the interpreter.
        for closed, code in (([1], 0), ([2], 0), ([1, 2], 0), ([0], 1), ([0, 1, 2], 1)):
            with self.subTest(closed=closed):
                self.fresh()
                r = self.ask(options={"close": closed})
                self.assertEqual(r.code, code)
                self.assertEqual(r.err.count("\n"), 1 if closed == [0] else 0, "Lines on stderr")
                self.assertEqual(len(self.sns.requests), 1 - code)


class Seams(Base):
    """P10."""

    def refused(self, env):
        env = self.environment(env, scale=0.01)
        r = self.finish(self.start(env, bad_seams=True), b"hello\n")
        self.assert_failure(r)
        self.assert_no_call(r)

    def test_one_seam_alone_is_refused(self):
        # Plants: real credentials sent to a stand-in, or made-up ones to AWS. The guard refuses
        # and records a call to either real service.
        for gone in (METADATA, SNS):
            for value in (None, ""):
                with self.subTest(missing=gone, empty=value == ""):
                    self.refused({gone: value})

    def test_any_other_value_is_refused(self):
        # Plants: a seam read with a loose pattern, a prefix test, or `$` in place of the end.
        other = str.maketrans("0123456789", "٠١٢٣٤٥٦٧٨٩")
        for name in (METADATA, SNS):
            server = self.metadata if name == METADATA else self.sns
            port = server.port
            values = [
                "http://127.0.0.1",
                "http://127.0.0.1:",
                "http://127.0.0.1:0",
                "http://127.0.0.1:65536",
                "http://127.0.0.1:%d/" % port,
                "http://127.0.0.1:%d/x" % port,
                "http://127.0.0.1:%d " % port,
                "http://127.0.0.1:%d\n" % port,
                " http://127.0.0.1:%d" % port,
                "http://127.0.0.1:%dx" % port,
                "http://127.0.0.1:+%d" % port,
                "http://localhost:%d" % port,
                "http://127.0.0.2:%d" % port,
                "https://127.0.0.1:%d" % port,
                "HTTP://127.0.0.1:%d" % port,
                "127.0.0.1:%d" % port,
                "http://user@127.0.0.1:%d" % port,
                "http://127.0.0.1:%d@example.invalid" % port,
                "http://127.0.0.1.example.invalid:%d" % port,
                "http://127.0.0.1:" + str(port).translate(other),
                "1",
                "https://" + SNS_HOST,
            ]
            for number, value in enumerate(values):
                with self.subTest(seam=name, number=number):
                    self.refused({name: value})

    def test_a_port_of_1_and_of_65535_are_values(self):
        # The range's ends pass the check: the run goes on to the call, and only that fails. Port 1
        # and 65535 are on 127.0.0.1, where nothing is expected to listen.
        for port in (1, 65535):
            with self.subTest(port=port):
                env = self.environment({SNS: "http://127.0.0.1:%d" % port}, scale=0.2)
                self.urls.add(env[SNS])  # A port of 127.0.0.1, which `start` may then take.
                r = self.finish(self.start(env), b"hello\n")
                self.assert_failure(r)
                self.assertTrue("could not reach Amazon SNS" in r.err, "The value was taken")


if __name__ == "__main__":
    unittest.main()
