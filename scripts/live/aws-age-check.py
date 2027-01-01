# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""The check of every kind of AWS call agentspace makes, on a sign-in of a known age (#0541; D215 C1 to C4,
D216 P7 and L6). Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing.

A person runs it on the laptop, signed in to AWS:

    uv run scripts\live\aws-age-check.py [--region <region>] [--dry-run | --clean-up <run>]

- It makes REAL things in AWS: a network, a host, a disk, a topic, a queue and a role, all named for this run.
  The host lives for about half an hour. It removes them all at the end, whatever happened, and its last line
  says whether anything is left in the region it names. After a closed window, a power cut or a line that names
  something not removed, it MUST be run again with --clean-up <run>, and the --region, that its first line gave.
- --dry-run starts no program and prints every call.
- One run is NOT proof that the sign-in lasts. Nobody MAY say so until a run at more than 12 hours and a run at
  more than 28 hours, on one sign-in, have both passed (D216 L6), each with its control refused (D215 C3).
- It MUST NOT run in us-east-2, where agentspace's live queue, topic and hosts are.
- It makes nothing while an earlier run's things are in the region: it names each such run, for a person to
  remove with --clean-up.
- A thing that does not carry this run's own name MUST NOT be deleted or changed, so every delete goes through
  one guard, and the removal finds things by their names, never by what the run remembers.
- Every call MUST run as the sign-in whose age is given. So it refuses to start while a variable of the AWS CLI's
  gives it keys, or while the profile the calls would run as is not the one signed in to.
- The session of a role MUST NOT be written, printed or logged, and every line is masked before it is written.
- A story that brings a new kind of AWS call MUST add it here, as a step of STEPS, and to aws-calls.json.
  scripts/test-aws-age-check.py compares that list with the source.

Exit 0: every listed call worked, the control was judged, no newer sign-in came, and nothing is left; or
--clean-up found something and removed it all. Exit 1: anything else that ran, and any line that could not be
written. Exit 2: refused before anything was made.
"""

import argparse
import base64
import datetime
import ipaddress
import itertools
import json
import os
import pathlib
import re
import secrets
import shutil
import signal
import string
import struct
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable
from typing import Any, NamedTuple, NoReturn, TypeGuard, cast

HERE = pathlib.Path(__file__).resolve().parent
INFRA = HERE.parent.parent / "infra"
CALLS = HERE / "aws-calls.json"

WINDOWS = os.name == "nt"
AWS_EXE = r"C:\Program Files\Amazon\AWSCLIV2\aws.exe"
PLUGIN_FOLDER = r"C:\Program Files\Amazon\SessionManagerPlugin\bin"

DEFAULT_REGION = "us-east-1"
LIVE_REGION = "us-east-2"
STACKS = "agentspace-stacks"
RUN_COMMAND = "agentspace-run-command"
REQUESTS = "agentspace-requests.fifo"
IMAGE = "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id"
FIRST_TYPE, SECOND_TYPE = "c9g.large", "m9g.large"
PREFIX = "agentspace-check-"
A_RUN = "[0-9]{8}[a-z]{2}"
A_REGION = "[a-z]{2}(?:-[a-z]{2,12}){1,3}-[0-9]{1,2}"
# IAM has no regions, so the role says in its description which one its run was in.
ROLE_WORDS = "agentspace's check of its AWS calls, in "

WORKED, REFUSED, FAILED, NOT_MADE = "Worked", "Refused", "Failed", "Not made"

# Waits are counted in reads, a pause apart.
READS = 60
STACK_READS = 180
# A message or a command that does not come through is sent this often in all.
MESSAGES, SENDS = 6, 5
# How a command ends that never ran to its end on the host, such as one sent while its agent restarted.
PASSING = {"Undeliverable", "DeliveryTimedOut", "Terminated", "TimedOut", "Cancelled"}

# Keys that the AWS CLI takes before any profile.
KEYS = ("AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN", "AWS_SECURITY_TOKEN")
# What the AWS CLI would mix into a session, taken out as crates/agentspace-run/src/session.rs does.
NOT_THE_SESSIONS = ("AWS_SECURITY_TOKEN", "AWS_CREDENTIAL_EXPIRATION", "AWS_ACCOUNT_ID")
ROLE_ARN = re.compile(r"arn:[!-9;-~]+:iam::[0-9]{12}:role/(?:[!-~]*[!-.0-~])")

# As JSON, which CloudFormation takes too: as YAML, a ": " in the description made it no template at all, so AWS
# was never asked and the control could not be judged (the first real run, 2026-12-27).
CONTROL_TEMPLATE = (
    json.dumps(
        {
            "AWSTemplateFormatVersion": "2010-09-09",
            "Description": "agentspace's check of its AWS calls: one topic, asked as the plain sign-in.",
            "Resources": {"Topic": {"Type": "AWS::SNS::Topic"}},
        },
        indent=2,
    )
    + "\n"
)

# The role this makes lets nobody in but EC2, and its policy denies everything, so it gives nothing.
TRUST = {
    "Version": "2012-10-17",
    "Statement": [{"Effect": "Allow", "Principal": {"Service": "ec2.amazonaws.com"}, "Action": "sts:AssumeRole"}],
}
CHANGED_TRUST = {
    "Version": "2012-10-17",
    "Statement": [
        {"Sid": "Changed", "Effect": "Allow", "Principal": {"Service": "ec2.amazonaws.com"}, "Action": "sts:AssumeRole"}
    ],
}
POLICY = {"Version": "2012-10-17", "Statement": [{"Effect": "Deny", "Action": "*", "Resource": "*"}]}
# AWS's own policy, attached for the moment it takes to list it and take it off. It gives a right to read, so it
# goes on only while POLICY is there, whose denial wins over it, and it is the first thing a removal takes away.
READ_ONLY = "arn:" + "aws:iam::aws:policy/AmazonSSMReadOnlyAccess"


class Refuse(Exception):
    """Nothing was made, and nothing will be: exit 2, with these words."""


class Cut(Exception):
    """A signal came, so no further step starts. Raised by the steps' own calls, never by the handler."""


# A JSON value that is looked into further, so that what it holds has a type.
Json = dict[str, Any] | list[Any] | str | int | float | bool | None


def is_list(value: object) -> TypeGuard[list[Any]]:
    return isinstance(value, list)


def is_object(value: object) -> TypeGuard[dict[str, Any]]:
    """A JSON object, whose names are all text."""
    return isinstance(value, dict)


def dig(value: Any, *path: str | int) -> Any:
    """The member at `path`, or None when any part of the way is not there or not of its form."""
    for part in path:
        if isinstance(part, int):
            value = value[part] if is_list(value) and len(value) > part else None
        else:
            value = value.get(part) if is_object(value) else None
    return value


def items(value: Any, *path: str | int) -> list[Any]:
    found = dig(value, *path)
    return found if is_list(found) else []


def text_at(value: Any, *path: str | int) -> str | None:
    found = dig(value, *path)
    return found if isinstance(found, str) and found else None


# ---------------------------------------------------------------------------------------------------------
# The mask
# ---------------------------------------------------------------------------------------------------------

MASKS = [
    re.compile(p, re.IGNORECASE)
    for p in (
        r"\b[a-z][a-z0-9+.-]*://\S+",  # URLs
        r"\barn:[^\s\"'<>()\[\]{}]+",  # ARNs
        # Windows homes, and the same as a POSIX shell on Windows writes them
        (
            r"(?:[A-Z]:|(?<![\w.])(?:/mnt|/cygdrive)?/[A-Z])[\\/]+Users[\\/]+"
            r"(?:[^\\/:\"'<>|\r\n]+[\\/]+)*[^\\/\s:\"'<>|]*"
        ),
        r"(?<![\w.])/(?:home|Users)/[^\s:\"'<>]+",  # Other homes
        r"(?<![\w./])/root(?:/[^\s:\"'<>]*)?(?!\w)",
        r"[\w.+%-]+@[\w-]+(?:\.[\w-]+)+",  # Email addresses
        r"[\w.-]*\b(?:amazonaws\.com(?:\.cn)?|(?:compute|ec2)\.internal)\b",  # AWS's host names
        r"\bip-\d{1,3}-\d{1,3}-\d{1,3}-\d{1,3}\b",
        r"\b(?:user|assumed-role)/[^\s\"']+",  # User names
        r"\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b",  # UUIDs
        r"\b(?:A3T[A-Z0-9]|A[A-Z]IA|AROA|AIDA|AGPA|AIPA|ANPA|ANVA)[A-Z0-9]{12,}\b",  # Access key and other IDs
        r"\b[a-z]{1,20}-(?:[0-9a-f]{17}|[0-9a-f]{8})\b",  # Resource IDs
        r"(?<!\d)(?:\d{12}|\d{4}-\d{4}-\d{4})(?!\d)",  # Account numbers
    )
]
IPV6 = re.compile(r"(?<![\w:.])[0-9A-Fa-f:.]*:[0-9A-Fa-f:.]*:[0-9A-Fa-f:.]*(?!\w)")
IPV4 = re.compile(r"(?<![\d.])(?:\d{1,3}\.){3}\d{1,3}(?!\d)")
LONG_RUN = re.compile(r"[A-Za-z0-9+/=_-]{24,}")
# AWS's own words stay readable: hyphened ones, its error codes (UnrecognizedClientException) and its
# statuses (UPDATE_ROLLBACK_FAILED). A key or a token is none of these.
WORD = r"(?:[a-z]{1,20}\d{0,2}|(?:[A-Z][a-z]{2,14})+|[A-Z]{1,15}|\d{1,8}[a-z]?)"
PLAIN = re.compile(rf"-*(?:{WORD}(?:-+{WORD})*)?-*|[A-Z]{{2,12}}(?:_[A-Z]{{2,12}})+")


def home_folders() -> list[str]:
    found = {os.environ.get("USERPROFILE", ""), os.environ.get("HOME", "")}
    try:
        found.add(str(pathlib.Path.home()))
    except RuntimeError, OSError:
        pass
    return sorted((f.rstrip("\\/") for f in found if len(f.rstrip("\\/")) > 3), key=len, reverse=True)


class Mask:
    """Takes out of a line what names the account, its things or the person. The names that this check gives
    its things stay, this run's and any other's."""

    def __init__(self, run: str) -> None:
        self.own = re.compile(
            rf"({PREFIX}(?:{re.escape(run)}|{A_RUN})(?:-(?:network|host|requests|control|disk))?(?![A-Za-z0-9]))"
        )
        self.homes = [re.compile(re.escape(home) + r"[^\s:\"'<>]*", re.IGNORECASE) for home in home_folders()]
        self.profile: re.Pattern[str] | None = None

    def hide_profile(self, name: str) -> None:
        """From here on the profile signed in to is taken out too: a person's own word, unless it is `default`."""
        if name != "default":
            self.profile = re.compile(rf"(?<!\w){re.escape(name)}(?!\w)", re.IGNORECASE)

    def __call__(self, text: str) -> str:
        text = " ".join(re.sub(r"[\x00-\x1f\x7f-\x9f]", " ", text).split())
        for pattern in self.homes + MASKS:
            text = pattern.sub("<...>", text)
        text = IPV6.sub(self._ipv6, text)
        text = IPV4.sub("<...>", text)
        text = LONG_RUN.sub(self._long_run, text)
        if self.profile:
            text = "".join(p if i % 2 else self.profile.sub("<...>", p) for i, p in enumerate(self.own.split(text)))
        return text.encode("ascii", "replace").decode("ascii")

    @staticmethod
    def _ipv6(match: re.Match[str]) -> str:
        found = match.group()
        address = found.rstrip(".") if found.endswith("::") else found.rstrip(".:")
        try:
            ipaddress.IPv6Address(address)
        except ValueError:
            return found
        return "<...>" + found[len(address) :]

    def _long_run(self, match: re.Match[str]) -> str:
        # The odd parts are the run's own names, each read apart from what AWS adds to one.
        parts = self.own.split(match.group())
        return "".join(p if i % 2 or PLAIN.fullmatch(p) else "<...>" for i, p in enumerate(parts))


# ---------------------------------------------------------------------------------------------------------
# What an answer says
# ---------------------------------------------------------------------------------------------------------

REFUSALS = re.compile(
    "AccessDenied|not authorized|UnauthorizedOperation|InvalidClientTokenId|UnrecognizedClient|AuthFailure|"
    "ExpiredToken|Unable to locate credentials|aws login",
    re.IGNORECASE,
)


def is_refusal(text: str) -> bool:
    low = text.lower()
    return bool(REFUSALS.search(text)) or ("security token" in low and ("invalid" in low or "expired" in low))


class Answer:
    """What one AWS CLI process answered. `code` is None when it did not end by itself."""

    def __init__(self, code: int | None, out: str = "", err: str = "", role_not_taken: bool = False) -> None:
        self.code, self.out, self.err, self.role_not_taken = code, out, err, role_not_taken

    @property
    def ok(self) -> bool:
        return self.code == 0

    @property
    def json(self) -> Any:
        """The answer, or None for one that is empty or not JSON."""
        try:
            return json.loads(self.out)
        except ValueError:
            return None

    @property
    def reason(self) -> str:
        return self.err.strip() or self.out.strip() or f"The AWS CLI failed with exit code {self.code} and said nothing"

    @property
    def result(self) -> str:
        if self.ok:
            return WORKED
        return REFUSED if self.role_not_taken or is_refusal(self.reason) else FAILED


# ---------------------------------------------------------------------------------------------------------
# The AWS CLI's settings, read as crates/agentspace-run/src/lib.rs's settings_file and is_profile_header do
# ---------------------------------------------------------------------------------------------------------


def settings_file() -> pathlib.Path | None:
    named = os.environ.get("AWS_CONFIG_FILE")
    if named is not None:
        return pathlib.Path(named) if named else None
    home = os.environ.get("USERPROFILE" if WINDOWS else "HOME")
    return pathlib.Path(home) / ".aws" / "config" if home else None


def is_profile_header(line: str, profile: str) -> bool:
    if not line.startswith("[") or "]" not in line:
        return False
    header = line[1 : line.rindex("]")].rstrip(" \t")
    if not header.startswith("profile"):
        return False
    rest = header[len("profile") :]
    name = rest.lstrip(" \t")
    if name == rest:
        return False
    if len(name) > 1 and name[0] in "\"'" and name[-1] == name[0]:
        name = name[1:-1]
    return name == profile


def has_profile(profile: str) -> bool:
    """Whether the settings hold the profile's header. Nothing else read from the file leaves this function."""
    path = settings_file()
    try:
        text = path.read_bytes().decode("utf-8", "replace") if path else ""
    except OSError, ValueError:
        return False
    return any(is_profile_header(line, profile) for line in re.split(r"[\r\n]", text))


# ---------------------------------------------------------------------------------------------------------
# One AWS CLI process
# ---------------------------------------------------------------------------------------------------------


def aws_program() -> list[str]:
    """The start of the command line, or Refuse."""
    named = os.environ.get("AGENTSPACE_AWS_CMD", "")
    if named.strip():
        path = os.path.abspath(named)
        if not os.path.isfile(path):
            raise Refuse("AGENTSPACE_AWS_CMD names nothing that can be run")
        return [sys.executable, path] if path.lower().endswith(".py") else [path]
    if WINDOWS and os.path.isfile(AWS_EXE):
        return [AWS_EXE]
    found = shutil.which("aws")
    if not found:
        raise Refuse("The AWS CLI is not installed")
    return [found]


def child_environment(session: dict[str, str] | None = None) -> dict[str, str]:
    env = dict(os.environ)
    if WINDOWS:
        env["PATH"] = PLUGIN_FOLDER + os.pathsep + env.get("PATH", "")
    # The AWS CLI would else write the code page's encoding to a pipe.
    env["AWS_CLI_OUTPUT_ENCODING"] = "UTF-8"
    env["AWS_PAGER"] = ""
    if session:
        # As the product gives it: AWS_PROFILE stays, since the keys win over it.
        for name in NOT_THE_SESSIONS:
            env.pop(name, None)
        env.update(session)
    return env


class Job:
    """On Windows, the process of one call and all that it starts, as the system itself keeps them together. The
    Session Manager plugin is started by the AWS CLI, and MUST end with it."""

    refused = False  # Of the class: whether Windows ever put a call in no job, which is said.

    def __init__(self, child: subprocess.Popen[bytes]) -> None:
        import ctypes
        from ctypes import wintypes

        # Windows alone has WinDLL, so what it gives has no type here.
        kernel = cast("Any", ctypes.WinDLL("kernel32", use_last_error=True))  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # Windows alone has it
        for name, answer, *takes in (
            ("CreateJobObjectW", wintypes.HANDLE, ctypes.c_void_p, wintypes.LPCWSTR),
            ("AssignProcessToJobObject", wintypes.BOOL, wintypes.HANDLE, wintypes.HANDLE),
            ("TerminateJobObject", wintypes.BOOL, wintypes.HANDLE, wintypes.UINT),
            ("CloseHandle", wintypes.BOOL, wintypes.HANDLE),
        ):
            function = getattr(kernel, name)
            function.restype, function.argtypes = answer, takes
        self.kernel = kernel
        self.handle = kernel.CreateJobObjectW(None, None)
        # By the handle that Popen holds, never by the process's number. One that has ended already is not taken.
        if (
            not (self.handle and kernel.AssignProcessToJobObject(self.handle, int(cast("Any", child)._handle)))  # noqa: SLF001  # Popen gives its handle no other way
            and child.poll() is None
        ):
            Job.refused = True

    def end(self) -> None:
        if self.handle:
            self.kernel.TerminateJobObject(self.handle, 1)

    def close(self) -> None:
        if self.handle:
            self.kernel.CloseHandle(self.handle)
            self.handle = None


def end_child(child: subprocess.Popen[bytes], job: Job | None) -> None:
    """Ends the process, which has not been waited for, and what it started.

    A process MUST NOT be ended by a number that can be somebody else's by then: a system gives a number out
    again, Windows within seconds. So on Windows it goes by handles alone. `taskkill /T` MUST NOT come back: it
    finds children by their parent's number, and would take a stranger whose parent, long ended, once had the
    number of ours. Elsewhere the number is the child's own, and its group's, until the child is waited for, so
    both signals are sent before that.
    """
    if WINDOWS:
        if job:
            job.end()
        # By Popen's own handle, for a child that no job took. One that is just ending can refuse it.
        try:
            child.kill()
        except OSError:
            pass
    else:
        for number, seconds in ((signal.SIGTERM, 5), (signal.SIGKILL, 0)):
            try:
                os.killpg(child.pid, number)
            except ProcessLookupError, PermissionError:
                break
            end = time.monotonic() + seconds
            # WNOWAIT looks and leaves the child as it is.
            while time.monotonic() < end and not os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT):
                time.sleep(0.05)
    try:
        child.wait(10)
    except subprocess.TimeoutExpired:
        pass


def run_process(
    command: list[str], env: dict[str, str], bound: float, until: bytes | None, watch: Callable[[], bool]
) -> Answer:
    """Runs one AWS CLI process and returns its answer.

    The output goes to memory alone, since one of these answers is a session. With `until`, the process keeps an
    open stdin and is ended as soon as its output holds those bytes, which is then a success. `watch` is called
    many times a second; when it answers True the process is ended and Cut is raised.
    """
    # Ctrl+C reaches every process of the console's group, so a child gets a group of its own. Ctrl+Break and the
    # window's closing reach every process on the console, whatever its group, so on Windows it gets no console
    # of ours either: a short call MUST be let end, and one of the removal's MUST NOT be cut.
    group: dict[str, Any] = (  # Popen's options, which differ by system.
        {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP | subprocess.CREATE_NO_WINDOW}  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # Windows alone has it
        if WINDOWS
        else {"start_new_session": True}
    )
    try:
        child = cast(
            "subprocess.Popen[bytes]",  # With `**group`, pyright cannot tell that it is opened for bytes.
            subprocess.Popen(
                command,
                env=env,
                stdin=subprocess.PIPE if until else subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                **group,
            ),
        )
    except OSError:
        return Answer(None, err="The AWS CLI could not be started")
    job = None
    out, err = bytearray(), bytearray()

    def read(stream: Any, into: bytearray) -> None:  # Any: a pipe's reader has read1, and IO[bytes] does not say it
        try:
            while True:
                chunk = stream.read1(65536)
                if not chunk:
                    return
                into.extend(chunk)
        except OSError, ValueError:
            return

    readers = [
        threading.Thread(target=read, args=pair, daemon=True) for pair in ((child.stdout, out), (child.stderr, err))
    ]
    ended_for = None
    try:
        # At once, since what the child starts before it is in the job is not.
        job = Job(child) if WINDOWS else None
        for reader in readers:
            reader.start()
        deadline = time.monotonic() + bound
        while ended_for is None:
            try:
                child.wait(0.1)
                break
            except subprocess.TimeoutExpired:
                pass
            if until and until in out:
                ended_for = "found"
            elif watch():
                ended_for = "cut"
            elif time.monotonic() > deadline:
                ended_for = "time"
    finally:
        # A child MUST NOT outlive its call, whatever is raised here.
        if child.poll() is None:
            end_child(child, job)
        if job:
            # On Windows what a call started MUST NOT outlive it, also when the call ended first. Elsewhere its
            # group may be another's once it has been waited for, so there it is left.
            job.end()
            job.close()
        for reader in readers:
            if reader.ident is not None:
                reader.join(5)
        for stream, reader in ((child.stdout, readers[0]), (child.stderr, readers[1]), (child.stdin, None)):
            if stream and not (reader and reader.is_alive()):
                try:
                    stream.close()
                except OSError:
                    pass
    if until and until in out:
        return Answer(0)
    if ended_for == "cut":
        raise Cut
    if ended_for == "time":
        return Answer(None, err=f"No answer in {bound:g} seconds")
    out_text, err_text = out.decode("utf-8", "replace"), err.decode("utf-8", "replace")
    if until:
        # A session that ended without the bytes looked for is a failure, whatever its exit code.
        return Answer(child.returncode or 1, out_text, err_text or "The session ended with no answer from sshd")
    return Answer(child.returncode, out_text, err_text)


# ---------------------------------------------------------------------------------------------------------
# The list, and the steps
# ---------------------------------------------------------------------------------------------------------

# Every step, in order: its method, its kind and case, what it needs, and the repeated reads it makes for
# another case. A step with no kind of its own has no line. A case is settled, and its line printed, after the
# last step that names it. A need is a fact that an earlier step found, in the words its line gives.


class Step(NamedTuple):
    method: str
    kind: str | None = None
    case: str | None = None
    needs: tuple[str, ...] = ()
    reads: tuple[str, ...] = ()


HOST, NETWORK, REQUESTS_STACK = "a host's stack", "a network's stack", "the requests stack"
DISKS = ("ec2 describe-volumes",)
# AWS can show a disk so for more than half an hour after it took the delete. Nothing can use it or bring it back from then on.
DISK_GOING = ("deleting", "deleted")
# A tag the disk is made with, for the delete of one.
OLD_TAG = "agentspace-new-name"
DISK_HOST = "aws-age-check"

STEPS = (
    Step("identity", "sts get-caller-identity"),
    Step("left_before"),
    Step("look_ups"),
    Step("zones", "ec2 describe-availability-zones"),
    Step("offerings", "ec2 describe-instance-type-offerings"),
    Step("control"),
    Step("network_made", "cloudformation deploy", "a network's stack made", ("a zone",)),
    Step("network_changed", "cloudformation deploy", "a network's stack changed", (NETWORK, "a second zone")),
    Step("image", "ssm get-parameter"),
    Step(
        "host_made",
        "cloudformation deploy",
        "a host's stack made",
        (NETWORK, "the network's IDs", "a zone that offers both types", "an image"),
    ),
    Step("host_read", "cloudformation describe-stacks"),
    Step("host_events", "cloudformation describe-stack-events"),
    Step("host_resources", "cloudformation list-stack-resources"),
    Step("rollback_asked", "cloudformation continue-update-rollback", None, (HOST,)),
    Step("instance", "ec2 describe-instances", None, ("a host",)),
    Step("root_status", "ec2 describe-volume-status", None, ("a host's root disk",)),
    Step("root_disk", "ec2 describe-volumes", None, ("a host's root disk",)),
    Step("host_named", "ec2 create-tags", None, ("a host",)),
    Step("host_online", "ssm describe-instance-information", None, ("a host",)),
    Step("command_sent", "ssm send-command", None, ("a host online",)),
    Step("command_read", "ssm get-command-invocation", None, ("a command sent",), ("ssm send-command",)),
    Step("session", "ssm start-session", None, ("a host online",)),
    Step("disk_made", "ec2 create-volume", None, ("a host's zone",), DISKS),
    Step("disk_tag_deleted", "ec2 delete-tags", None, ("a disk",), DISKS),
    Step("disk_attached", "ec2 attach-volume", None, ("a free disk",), DISKS),
    Step("disk_grown", "ec2 modify-volume", None, ("a disk",), DISKS),
    Step("disk_growth_read", "ec2 describe-volumes-modifications", None, ("a disk asked to grow",)),
    Step("disk_detached", "ec2 detach-volume", None, ("an attached disk",), DISKS),
    Step("snapshot_made", "ec2 create-snapshot", None, ("a free disk",), DISKS),
    Step("disk_deleted", "ec2 delete-volume", None, ("a free disk",), DISKS),
    Step("snapshot_read", "ec2 describe-snapshots", None, ("a snapshot",)),
    Step("disk_restored", "ec2 create-volume", "a disk restored", ("a completed snapshot", "source gone"), DISKS),
    Step("snapshot_deleted", "ec2 delete-snapshot", None, ("a completed snapshot",), ("ec2 describe-snapshots",)),
    Step("host_stopped", "ec2 stop-instances", None, ("a host",)),
    Step("host_seen_stopped", "ec2 wait instance-stopped", None, ("a host asked to stop",)),
    Step("host_resized", "ec2 modify-instance-attribute", None, ("a host seen stopped",)),
    Step("host_started", "ec2 start-instances", None, ("a host",), ("ec2 describe-instances",)),
    Step("host_changed", "cloudformation deploy", "a host's stack changed, its role and its type", (HOST,)),
    Step(
        "requests_made",
        "cloudformation deploy",
        "the requests stack made",
        ("a region seen to hold no requests topic or queue",),
    ),
    Step("queue_found", "sqs get-queue-url", None, (REQUESTS_STACK,)),
    Step("published", "sns publish", None, (REQUESTS_STACK,)),
    Step("received", "sqs receive-message", None, ("the queue's URL", "a request sent"), ("sns publish",)),
    Step("message_deleted", "sqs delete-message", None, ("a request received",)),
    Step("role_made", "iam create-role"),
    Step("role_read", "iam get-role", None, ("a role",)),
    Step("role_changed", "iam update-role", None, ("a role",)),
    Step("role_trust_changed", "iam update-assume-role-policy", None, ("a role",)),
    Step("role_policy_written", "iam put-role-policy", None, ("a role",)),
    Step("role_policy_read", "iam get-role-policy", None, ("a role's policy",)),
    Step("role_policies_listed", "iam list-role-policies", None, ("a role",)),
    Step("policy_attached", None, None, ("a role's policy",)),
    Step("attached_policies_listed", "iam list-attached-role-policies", None, ("a role",)),
    Step("policy_detached", "iam detach-role-policy", None, ("an attached policy",)),
    Step("role_policy_deleted", "iam delete-role-policy", None, ("a role's policy", "the attached policy off")),
    Step("role_deleted", "iam delete-role", None, ("a role",)),
)

DELETE, DELETE_WAIT = "cloudformation delete-stack", "cloudformation wait stack-delete-complete"
# The cases the removal settles, by the stack's part. The control's delete is on no list.
DELETE_CASES = {"host": HOST, "requests": REQUESTS_STACK, "network": NETWORK}
STACK_PARTS = ("host", "requests", "network", "control")
# Calls that go on until the very end, and are settled there.
ENDING = {"sts assume-role": "the role's name", "configure get": "a profile", "signin list-sessions": "a region"}


def read_list() -> dict[str, tuple[str, list[str]]]:
    """The list as {kind: (route, [case])}. It and STEPS MUST name the same cases, or nothing is asked."""
    try:
        listed: dict[str, tuple[str, list[str]]] = {
            c["kind"]: (c["route"], list(c["cases"])) for c in json.loads(CALLS.read_text("utf-8"))["calls"]
        }
    except OSError, ValueError, KeyError, TypeError:
        raise Refuse("The list of calls, aws-calls.json, could not be read") from None
    made = {(s.kind, s.case or (listed.get(s.kind, ("", [""]))[1] + [""])[0]) for s in STEPS if s.kind}
    made |= {(DELETE, case) for case in DELETE_CASES.values()} | {(DELETE_WAIT, NETWORK)}
    made |= {(kind, listed[kind][1][0]) for kind in ENDING if kind in listed}
    wanted = {(kind, case) for kind, (_, cases) in listed.items() for case in cases}
    apart = sorted(made ^ wanted)
    if apart:
        raise Refuse("aws-calls.json and the steps of this script do not agree: " + ", ".join(apart[0]))
    return listed


def host_template_before_requests(text: str) -> str | None:
    """infra/agentspace.yaml without its `agentspace-requests` policy, so that adding it back changes the role."""
    block = re.compile(r"^        - PolicyName: agentspace-requests\n(?:          .*\n)+", re.MULTILINE)
    changed, count = block.subn("", text)
    return changed if count == 1 else None


def made_up_public_key() -> str:
    """An ssh-ed25519 public key of random bytes, whose private key nobody has."""
    name = b"ssh-ed25519"
    blob = struct.pack(">I", len(name)) + name + struct.pack(">I", 32) + os.urandom(32)
    return f"{name.decode()} {base64.b64encode(blob).decode()}"


def clock_text(moment: datetime.datetime) -> str:
    return f"{moment.hour % 12 or 12}:{moment.minute:02d}{'am' if moment.hour < 12 else 'pm'}"


def number_from[T](name: str, default: T) -> float | T:
    try:
        value = float(os.environ.get(name, ""))
    except ValueError:
        return default
    return value if 0 <= value < 1e6 else default


def region_words(region: str) -> str:
    return "" if region == DEFAULT_REGION else f" --region {region}"


def region_of(role: Any) -> str | None:
    """The region that a role of this check says its run was in, or None."""
    said = re.fullmatch(f"{ROLE_WORDS}({A_REGION})(?:, changed)?", text_at(role, "Description") or "")
    return said.group(1) if said else None


class Check:
    dry = False
    unwritten = False  # Of the class: main answers for a line that any of them could not write.

    def __init__(self, region: str, run: str, aws: list[str]) -> None:
        self.region, self.run, self.aws = region, run, aws
        self.own = f"{PREFIX}{run}"
        self.host_name = f"agentspace-host-{self.own}"
        self.mask = Mask(run)
        self.region_words = region_words(region)
        self.pause_seconds = number_from("AGENTSPACE_CHECK_PAUSE", 10.0)
        self.call_seconds = number_from("AGENTSPACE_CHECK_CALL_SECONDS", None)
        self.listed: dict[str, tuple[str, list[str]]] = {}
        self.facts: dict[str, Any] = {}  # What each step found: of many kinds, by the words of the need
        self.notes: dict[tuple[str, str], dict[str, tuple[str, str]]] = {}
        self.settled: dict[tuple[str, str], str] = {}
        self.templates: dict[str, str] = {}
        self.issued_at: int | None = None
        self.started_age = 0.0  # Set by run_all, before anything reads it.
        self.profile = "default"  # The profile signed in to.
        self.legacy_disks = False  # Only --clean-up accepts disks made before D259 H9.
        self.disk_conflict = False
        self.found = False  # Whether the removal saw anything of this run.
        self.signals = self.signals_said = 0
        self.removing = False  # From here on a signal cuts nothing short.
        self.reporting = False  # Whether cases have lines: not under --clean-up or --dry-run.
        self.unexpected = False
        self.control_judged = False
        self.stacks_profile = self.run_command_profile = False

    # --- Lines ---------------------------------------------------------------------------------------------

    def say(self, line: str) -> None:
        # A closed window or pipe MUST NOT stop the removal.
        try:
            sys.stdout.write(self.mask(line) + "\n")
            sys.stdout.flush()
        except OSError, ValueError, AttributeError:
            Check.unwritten = True
            try:
                sys.stdout = open(os.devnull, "w")
            except OSError:
                pass

    def age_text(self, age: float) -> str:
        minutes = max(0, int(age)) // 60
        return f"{minutes // 60} h {minutes % 60:02d} min"

    def age(self) -> float:
        return time.time() - cast("int", self.issued_at)  # It is read before any line tells an age.

    def the_case(self, kind: str, case: str | None = None) -> tuple[str, str]:
        return kind, case or self.listed[kind][1][0]

    def note(self, kind: str, result: str, reason: str = "", case: str | None = None, part: str = "") -> None:
        """What one call of a case came to. A refusal stays; else the last call of each part counts."""
        parts = self.notes.setdefault(self.the_case(kind, case), {})
        if parts.get(part, ("",))[0] != REFUSED:
            parts[part] = (result, reason)

    def note_answer(self, kind: str, answer: Answer, case: str | None = None, part: str = "") -> None:
        self.note(kind, answer.result, "" if answer.ok else answer.reason, case, part)

    def settle(self, kind: str, case: str | None = None, otherwise: str = "nothing was asked") -> None:
        key = kind, case = self.the_case(kind, case)
        if key in self.settled or not self.reporting:
            return
        noted = self.notes.get(key, {}).values()
        worst = [n for wanted in (REFUSED, FAILED, NOT_MADE, WORKED) for n in noted if n[0] == wanted]
        result, reason = worst[0] if worst else (NOT_MADE, otherwise)
        self.settled[key] = result
        route = self.listed[kind][0]
        through = {
            "settings": "from the settings",
            STACKS: f"through {STACKS}" if self.stacks_profile else "as the sign-in",
            RUN_COMMAND: f"through {RUN_COMMAND}" if self.run_command_profile else "as the sign-in",
        }.get(route, "as the sign-in")
        line = f"{result}, sign-in {self.age_text(self.age())} old: {kind}, {case}, {through}"
        self.say(line if result == WORKED else f"{line}: {self.mask(reason)[:300]}")

    # --- Signals -------------------------------------------------------------------------------------------

    def listen(self):
        """The handler only counts: raising or printing in it could break a removal half way."""

        def heard(_number: int, _frame: object) -> None:
            self.signals += 1

        for name in ("SIGINT", "SIGTERM", "SIGHUP", "SIGBREAK"):
            number = getattr(signal, name, None)
            if number is not None:
                try:
                    signal.signal(number, heard)
                except OSError, ValueError:
                    pass

    def answer_signals(self):
        if self.removing and self.signals > self.signals_said:
            self.signals_said = self.signals
            self.say("Still removing")

    @property
    def cut_now(self):
        return self.signals > 0 and not self.removing

    def pause(self):
        end = time.monotonic() + self.pause_seconds
        while True:
            self.answer_signals()
            if self.cut_now:
                raise Cut
            left = end - time.monotonic()
            if left <= 0:
                return
            time.sleep(min(left, 0.2))

    # --- Calls ---------------------------------------------------------------------------------------------

    def call(
        self,
        kind: str,
        *args: str,
        region: str | None = None,
        profile: str | None = None,
        session: dict[str, str] | None = None,
        until: bytes | None = None,
    ) -> Answer:
        """One AWS CLI call, its arguments in the order the programs give them (docs/operator.md)."""
        service, operation, *waiter = kind.split()
        line = [service, operation]
        if kind != "configure get":
            line += ["--region", region or self.region]
        plain = kind in ("configure get", "cloudformation deploy", "ssm start-session")
        if not plain and (service, operation) != ("ec2", "wait"):
            line += ["--output", "json"]
        if profile:
            line += ["--profile", profile]
        line += [*waiter, *args]
        if self.cut_now:
            raise Cut
        self.answer_signals()
        return self.start(kind, line, session, until, long=bool(waiter) or kind == "cloudformation deploy")

    def start(
        self, _kind: str, line: list[str], session: dict[str, str] | None, until: bytes | None, long: bool
    ) -> Answer:
        def watch() -> bool:
            self.answer_signals()
            # A short call is let end, so that what it made is known to AWS under its name.
            return self.cut_now and (long or until is not None)

        bound = self.call_seconds if self.call_seconds is not None else (2400 if long else 120)
        return run_process(self.aws + line, child_environment(session), bound, until, watch)

    def take_role(self) -> tuple[dict[str, str] | None, str | None]:
        """A new session of agentspace-stacks as (environment, None), or (None, why it could not be taken)."""
        name = self.call("configure get", "role_arn", "--profile", STACKS)
        role = name.out.strip()
        if not name.ok or not (self.dry or ROLE_ARN.fullmatch(role)):
            why = name.err.strip() or (
                f"The role_arn of the profile {STACKS} is not the ARN of a role"
                if role
                else f"The profile {STACKS} has no role_arn"
            )
            self.note("configure get", FAILED, why, part="role")
            return None, why
        self.note("configure get", WORKED, part="role")
        taken = self.call(
            "sts assume-role", "--role-arn", role, "--role-session-name", "agentspace", "--duration-seconds", "3600"
        )
        if not taken.ok:
            # Its stdout is never read into a reason, since it is where a session comes.
            taken = Answer(taken.code, err=taken.err)
            self.note_answer("sts assume-role", taken)
            return None, taken.reason
        members = ("AccessKeyId", "SecretAccessKey", "SessionToken")
        values = [text_at(taken.json, "Credentials", member) for member in members]
        if not all(value and re.fullmatch("[!-~]+", value) for value in values):
            why = "The answer of sts assume-role is not of its form"
            self.note("sts assume-role", FAILED, why)
            return None, why
        self.note("sts assume-role", WORKED)
        session = dict(zip(("AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN"), values, strict=True))
        return cast("dict[str, str]", session), None  # Each was just seen to be text.

    def call_stack(self, kind: str, *args: str, as_sign_in: bool) -> Answer:
        """A deploy, a delete or a rollback gone on with, in a new session of the role unless `as_sign_in` or the profile is not there."""
        if as_sign_in or not self.stacks_profile:
            return self.call(kind, *args)
        session, why = self.take_role()
        if session is None:
            return Answer(None, err=f"The role {STACKS} could not be taken: {why}", role_not_taken=True)
        return self.call(kind, *args, session=session)

    # --- The identity and the age --------------------------------------------------------------------------

    def find_profile(self):
        """The profile signed in to. This asks AWS nothing."""
        for profile, held in ((STACKS, self.stacks_profile), (RUN_COMMAND, self.run_command_profile)):
            if held:
                answer = self.call("configure get", "source_profile", "--profile", profile)
                # The AWS CLI says nothing of a value that is not there.
                if answer.code is None or (not answer.ok and answer.err.strip()):
                    raise Refuse("The profile signed in to could not be read, so nothing was asked")
                if answer.out.strip():
                    self.profile = answer.out.strip()
                    break
        self.mask.hide_profile(self.profile)

    def refuse_another_identity(self):
        """Every call MUST run as the sign-in whose age is given, for a clean-up too: another account's empty
        answer would read as nothing left. A line names the variable alone, never what it holds."""
        for name in KEYS:
            if os.environ.get(name):
                raise Refuse(
                    f"{name} is set, so the calls would not run as the sign-in, and nothing was asked. "
                    "Run this without it"
                )
        try:
            self.find_profile()
        except Cut:
            raise Refuse("Interrupted before anything was asked") from None
        # Either one: which of the two the AWS CLI takes first is its own matter.
        named = [name for name in ("AWS_PROFILE", "AWS_DEFAULT_PROFILE") if os.environ.get(name)]
        for name in named:
            if os.environ[name] != self.profile:
                raise Refuse(f"{name} names another profile than the one signed in to, so nothing was asked")
        if not named and self.profile != "default":
            raise Refuse(
                "AWS_PROFILE is not set, and the profile signed in to is not the default one, so nothing "
                "was asked. Set it to the source_profile of the settings"
            )

    def read_age(self) -> tuple[int | None, str | None, str | None]:
        """When the newest sign-in was issued and by which client, as (seconds, client, None), or (None, None, why
        it could not be read) (P7)."""
        profile = ["--profile", self.profile] if self.profile != "default" else []
        answer = self.call("configure get", "region", *profile)
        region = answer.out.strip()
        if not answer.ok or not region:
            why = "The profile signed in to has no region"
            self.note("configure get", FAILED, why, part="region")
            return None, None, why
        self.note("configure get", WORKED, part="region")
        listed = self.call("signin list-sessions", region=region)
        if not listed.ok:
            self.note_answer("signin list-sessions", listed)
            return None, None, listed.reason
        active = [entry for entry in items(listed.json, "items") if dig(entry, "status") == "ACTIVE"]
        times = [dig(entry, "issuedAt") for entry in active]
        why = None
        if not times:
            why = "AWS lists no sign-in that is ACTIVE"
        elif not all(type(t) is int and t > 0 for t in times):
            why = "A sign-in's issuedAt is not whole seconds"
        elif max(times) > time.time() + 300:
            why = "The newest sign-in is later than this machine's clock"
        self.note("signin list-sessions", FAILED if why else WORKED, why or "")
        if why:
            return None, None, why
        return max(times), client_of(active[times.index(max(times))]), None

    # --- The steps -----------------------------------------------------------------------------------------

    def ask(
        self,
        kind: str,
        *args: str,
        tries: int = 1,
        again: str | None = None,
        **options: Any,  # Any: what `call` takes
    ) -> Answer:
        """A step's own call, noted. A failure that `again` finds passing is asked again, up to `tries` times."""
        left = tries
        while True:
            left -= 1
            answer = self.call(kind, *args, **options)
            self.note_answer(kind, answer)
            if answer.result != FAILED or left <= 0 or (again and not re.search(again, answer.reason)):
                return answer
            self.pause()

    def want[T](self, kind: str, value: T, member: str) -> T:
        """`value`, or None with the case noted as failed, for an answer that lacks what it is asked for."""
        if value is None:
            self.note(kind, FAILED, f"The answer held no {member}")
        return value

    def fact(self, name: str, value: object = True) -> None:
        if value is not None:
            self.facts[name] = value

    def identity(self):
        answer = self.ask("sts get-caller-identity")
        if answer.ok:
            self.want("sts get-caller-identity", text_at(answer.json, "Account"), "Account")

    def left_before(self):
        """An earlier run's things MUST stop this one: they cost money, and a person may take this run's last line
        for theirs. Nothing of them is removed here, since that run may still be under way. The answers name
        everything in the account, so a name without the prefix MUST go no further than `names`."""
        found: list[tuple[str, str]] = []
        regions: dict[str | None, str | None] = {}
        for what, kind, args, member, name_at in (
            ("stack", "cloudformation describe-stacks", (), "Stacks", "StackName"),
            (
                "disk",
                "ec2 describe-volumes",
                ("--filters", f"Name=tag:agentspace-project,Values={PREFIX}*"),
                "Volumes",
                None,
            ),
            (
                "disk",
                "ec2 describe-snapshots",
                ("--owner-ids", "self", "--filters", f"Name=tag:agentspace-project,Values={PREFIX}*"),
                "Snapshots",
                None,
            ),
            ("role", "iam list-roles", (), "Roles", "RoleName"),
        ):
            answer = self.call(kind, *args)
            things: Json = dig(answer.json, member) if answer.ok else None
            names = (
                [None]
                if not isinstance(things, list)
                else [
                    text_at(thing, name_at) if name_at else self.disk_name(thing)
                    for thing in things
                    if dig(thing, "StackStatus") != "DELETE_COMPLETE" and dig(thing, "State") not in DISK_GOING
                ]
            )
            if None in names:
                why = self.mask(f"The answer held no {member} that can be read" if answer.ok else answer.reason)
                raise Refuse(f"What an earlier run left could not be looked for, so nothing was made: {why[:300]}")
            found += [(what, name) for name in names if name and name.startswith(PREFIX)]
            if what == "role":
                regions = {text_at(role, "RoleName"): region_of(role) for role in items(answer.json, member)}
        if not found:
            return
        runs: dict[str, set[str]] = {}
        for what, name in sorted(found):
            # A host's own role has a name of CloudFormation's making: its stack's, `Role`, and a random end.
            part = {"stack": f"-(?:{'|'.join(STACK_PARTS)})", "disk": "-disk", "role": "(?:-host-Role-[A-Za-z0-9]+)?"}[
                what
            ]
            known = re.fullmatch(f"{PREFIX}({A_RUN}){part}", name)
            if known:
                runs.setdefault(known.group(1), set()).add(what)
            else:
                self.say(f"The {what} {name} is of no run that --clean-up knows, so a person MUST look at it")
        for run, whats in sorted(runs.items()):
            # A role is in every region, so a run that shows here by its roles alone may have more in another.
            where = self.region_words
            if whats == {"role"}:
                region = regions.get(PREFIX + run)
                where = region_words(region) if region else " and the --region its first line gave, if any"
            self.say(
                f"Run {run} left something, or is still under way. Once it has ended, run this with "
                f"--clean-up {run}{where}"
            )
        raise Refuse("Things of an earlier run are there, so nothing was made")

    @staticmethod
    def disk_tags(disk: Any, *, legacy: bool) -> tuple[str | None, bool]:
        """The project and whether its name and host tags agree, for discovery and every later read."""
        tags = items(disk, "Tags")

        def values(key: str) -> list[str | None]:
            return [text_at(tag, "Value") for tag in tags if text_at(tag, "Key") == key]

        projects = values("agentspace-project")
        if len(projects) != 1 or not (project := projects[0]):
            return None, False
        hosts = values("agentspace-host")
        matches = values("Name") == [f"{project}-disk"] and (hosts == [DISK_HOST] or (legacy and not hosts))
        return project, matches

    def disk_name(self, disk: Any) -> str | None:
        """Only recommend clean-up for a volume it can claim, including an older run's untagged one."""
        project, matches = self.disk_tags(disk, legacy=True)
        return f"{project}-disk" if matches else project

    def list_topics(self) -> tuple[list[str] | None, str | None]:
        """(the ARN of every topic in the region, None), or (None, why) for an answer that does not say."""
        answer = self.call("sns list-topics")
        listed: Json = dig(answer.json, "Topics") if answer.ok else None
        names = [text_at(topic, "TopicArn") for topic in listed] if isinstance(listed, list) else [None]
        if None in names:
            return None, "The answer held no Topics that can be read" if answer.ok else answer.reason
        return [name for name in names if name], None

    def requests_names(self) -> tuple[str | None, str | None]:
        """(what already has the requests stack's one name, None), or (None, why that is not known), or two Nones
        when AWS says that nothing has it."""
        queue = self.call("sqs get-queue-url", "--queue-name", REQUESTS)
        if queue.ok and text_at(queue.json, "QueueUrl"):
            return f"A queue named {REQUESTS} is already in {self.region}", None
        no_queue = not queue.ok and re.search("NonExistentQueue|QueueDoesNotExist|queue does not exist", queue.reason)
        if not no_queue and queue.result != WORKED:
            self.note_answer("sqs get-queue-url", queue)
        topics, why = self.list_topics()
        if any(name.endswith(f":{REQUESTS}") for name in topics or []):
            return f"A topic named {REQUESTS} is already in {self.region}", None
        if not no_queue:
            why = "The answer held no QueueUrl" if queue.ok else queue.reason
        return None, f"Whether a queue or a topic named {REQUESTS} is there could not be read: {why}" if why else None

    def look_ups(self):
        """A live queue or topic of the requests stack's name MUST stop the run: its stack would take the name,
        and its delete would then take the live one. An answer that does not say is a reason not to make it."""
        there, unread = self.requests_names()
        if there:
            raise Refuse(f"{there}, so nothing was made")
        if not unread:
            self.fact("a region seen to hold no requests topic or queue")

    def zones(self):
        kind = "ec2 describe-availability-zones"
        answer = self.ask(kind, "--filters", "Name=state,Values=available", "Name=zone-type,Values=availability-zone")
        if answer.ok:
            names = sorted(filter(None, (text_at(z, "ZoneName") for z in items(answer.json, "AvailabilityZones"))))
            if self.want(kind, names or None, "zone"):
                self.fact("zones", names)
                self.fact("a zone", names[0])
                self.fact("a second zone", names[1] if len(names) > 1 else None)

    def offerings(self):
        kind = "ec2 describe-instance-type-offerings"
        answer = self.ask(
            kind,
            "--location-type",
            "availability-zone",
            "--filters",
            f"Name=instance-type,Values={FIRST_TYPE},{SECOND_TYPE}",
        )
        if not answer.ok:
            return
        found = {
            (text_at(o, "Location"), text_at(o, "InstanceType")) for o in items(answer.json, "InstanceTypeOfferings")
        }
        if not self.want(kind, found or None, "offering"):
            return
        zones = self.facts.get("zones", [])
        both = [z for z in zones if (z, FIRST_TYPE) in found and (z, SECOND_TYPE) in found]
        if both:
            self.fact("a zone that offers both types", both[0])
            self.fact("a zone", both[0])
            self.fact("a second zone", next((z for z in zones if z != both[0]), None))

    def deploy(
        self,
        part: str,
        template: str,
        overrides: list[str],
        operation: str,
        iam: bool = False,
        as_sign_in: bool = False,
    ) -> tuple[str, str]:
        """One `cloudformation deploy` of this run's stack, as (result, reason). A stack is made once and
        changed at most once in a run, so `operation`, CREATE or UPDATE, tells its events apart."""
        stack = self.guard(f"{self.own}-{part}")
        args = ["--stack-name", stack, "--template-file", self.templates[template]]
        if iam:
            args += ["--capabilities", "CAPABILITY_IAM"]
        # As the product gives it: the value that the template sets on its own things.
        project = {"host": self.host_name, "network": "agentspace-network", "requests": "agentspace"}.get(part, stack)
        args += ["--no-fail-on-empty-changeset", "--tags", f"project={project}"]
        if overrides:
            args += ["--parameter-overrides", *overrides]
        answer = self.call_stack("cloudformation deploy", *args, as_sign_in=as_sign_in)
        if answer.ok:
            return WORKED, ""
        event = None if answer.role_not_taken else self.failed_event(stack, operation)
        reason = event or answer.reason
        if part == "network" and re.search("VpcLimitExceeded|maximum number of VPCs", reason):
            return FAILED, f"The region has no room for another VPC: {reason}"
        return REFUSED if is_refusal(event or "") else answer.result, reason

    def failed_event(self, stack: str, operation: str) -> str | None:
        """Why the stack's newest `operation` failed: the oldest failure's reason, as
        crates/agentspace-sync/src/deploy_events.rs reads it. None when the events do not say."""
        answer = self.stack_events(stack)
        oldest = None
        for event in items(answer.json, "StackEvents") if answer.ok else []:
            status = text_at(event, "ResourceStatus") or ""
            if (
                text_at(event, "ResourceType") == "AWS::CloudFormation::Stack"
                and dig(event, "PhysicalResourceId") == dig(event, "StackId")
                and status in ("CREATE_IN_PROGRESS", "UPDATE_IN_PROGRESS", "DELETE_IN_PROGRESS")
            ):
                return oldest if status == f"{operation}_IN_PROGRESS" else None
            if status.endswith("_FAILED"):
                oldest = text_at(event, "ResourceStatusReason") or oldest
        return None

    def stack_events(self, stack: str) -> Answer:
        return self.call(
            "cloudformation describe-stack-events",
            "--stack-name",
            stack,
            "--max-items",
            "100",
            "--cli-connect-timeout",
            "5",
            "--cli-read-timeout",
            "10",
        )

    def control(self):
        """A stack asked as the plain sign-in, which an old sign-in is refused (D215 C3)."""
        try:
            result, reason = self.deploy("control", "control", [], "CREATE", as_sign_in=True)
        except Cut:
            self.say_control("Control: could not be judged: interrupted")
            raise
        if result == WORKED:
            self.control_judged = True
            self.say_control("Control: not refused, so this run shows nothing about the role")
        elif result == REFUSED:
            self.control_judged = True
            self.say_control("Control: refused to the plain sign-in, as an old sign-in is: ", reason)
        else:
            self.say_control("Control: could not be judged: ", reason)

    def say_control(self, line: str, reason: str = "") -> None:
        if self.reporting:
            self.say(line + self.mask(reason)[:300])
        self.fact("the control's line")

    def deploy_case(self, case: str, fact: str | None, *args: Any, **options: bool) -> None:  # Any: `deploy`'s own
        result, reason = self.deploy(*args, **options)
        self.note("cloudformation deploy", result, reason, case)
        if result == WORKED and fact:
            self.fact(fact)

    def network_zones(self, *zones: str) -> list[str]:
        slots = list(zones) + [""] * (6 - len(zones))
        return [f"Zone{number}={zone}" for number, zone in enumerate(slots, 1)]

    def network_made(self):
        self.deploy_case(
            "a network's stack made", NETWORK, "network", "network", self.network_zones(self.facts["a zone"]), "CREATE"
        )
        if NETWORK not in self.facts:
            return
        # No line of its own: the case is a host's stack. A read that fails is that case's failure too.
        for read in range(3):
            if read:
                self.pause()
            answer = self.call("cloudformation describe-stacks", "--stack-name", f"{self.own}-network")
            if not answer.ok:
                self.note_answer("cloudformation describe-stacks", answer)
            outputs = self.outputs(answer)
            if "VpcId" in outputs and "Subnet1" in outputs:
                self.fact("the network's IDs", (outputs["VpcId"], outputs["Subnet1"]))
                return

    @staticmethod
    def outputs(answer: Answer) -> dict[str | None, str | None]:
        found = items(answer.json, "Stacks", 0, "Outputs") if answer.ok else []
        return {text_at(o, "OutputKey"): text_at(o, "OutputValue") for o in found if text_at(o, "OutputValue")}

    def network_changed(self):
        self.deploy_case(
            "a network's stack changed",
            None,
            "network",
            "network",
            self.network_zones(self.facts["a zone"], self.facts["a second zone"]),
            "UPDATE",
        )

    def image(self):
        answer = self.ask("ssm get-parameter", "--name", IMAGE)
        if answer.ok:
            self.fact(
                "an image",
                self.want("ssm get-parameter", text_at(answer.json, "Parameter", "Value"), "Parameter.Value"),
            )

    def host_made(self):
        case = "a host's stack made"
        if self.templates.get("first host") is None:
            self.note(
                "cloudformation deploy",
                FAILED,
                "The policy agentspace-requests was not found exactly once "
                "in infra/agentspace.yaml, so no host was made",
                case,
            )
            return
        network, subnet = self.facts["the network's IDs"]
        self.deploy_case(
            case,
            HOST,
            "host",
            "first host",
            [
                f"SshPublicKey={'<a made-up key>' if self.dry else made_up_public_key()}",
                f"SubnetId={subnet}",
                f"VpcId={network}",
                f"HostName={self.host_name}",
                "CaPublicKey=",
                f"ImageId={self.facts['an image']}",
                f"InstanceType={FIRST_TYPE}",
            ],
            "CREATE",
            iam=True,
        )

    def host_read(self):
        """Asked of a stack that failed too, since reading it is its own case. Only one that was made has a host."""
        kind, stack = "cloudformation describe-stacks", f"{self.own}-host"
        answer = self.call(kind, "--stack-name", stack)
        if not answer.ok and "does not exist" in answer.reason and HOST not in self.facts:
            self.note(kind, NOT_MADE, f"needs {HOST}")
            return
        self.note_answer(kind, answer)
        self.fact("a host's stack to read")
        if answer.ok and HOST in self.facts:
            self.fact("a host", self.want(kind, self.outputs(answer).get("InstanceId"), "InstanceId"))

    def host_events(self):
        kind = "cloudformation describe-stack-events"
        if "a host's stack to read" not in self.facts:
            self.note(kind, NOT_MADE, f"needs {HOST}")
            return
        answer = self.stack_events(f"{self.own}-host")
        self.note_answer(kind, answer)
        if answer.ok:
            self.want(kind, items(answer.json, "StackEvents") or None, "event")

    def host_resources(self):
        kind = "cloudformation list-stack-resources"
        if "a host's stack to read" not in self.facts:
            self.note(kind, NOT_MADE, f"needs {HOST}")
            return
        answer = self.call(kind, "--stack-name", f"{self.own}-host")
        self.note_answer(kind, answer)
        if answer.ok and not is_list(dig(answer.json, "StackResourceSummaries")):
            self.note(kind, FAILED, "No list of stack resources")

    def rollback_asked(self):
        """Asked of a stack that is as it should be, which AWS answers with a ValidationError and no change: whether
        the call is allowed is what this can show, and never what it does for a stack that is stuck."""
        kind = "cloudformation continue-update-rollback"
        answer = self.call_stack(kind, "--stack-name", self.guard(f"{self.own}-host"), as_sign_in=False)
        if answer.result == FAILED and "(ValidationError)" in answer.reason:
            self.note(kind, WORKED)
        elif answer.ok:
            self.note(kind, FAILED, "AWS took it for a stack that was not stuck")
        else:
            self.note_answer(kind, answer)

    def read_instance(self):
        """The host's instance as AWS gives it, or None; noted."""
        kind = "ec2 describe-instances"
        answer = self.ask(kind, "--instance-ids", self.facts["a host"])
        if not answer.ok:
            return None
        return self.want(kind, dig(answer.json, "Reservations", 0, "Instances", 0), "instance")

    def instance(self):
        found = self.read_instance()
        if found is None:
            return
        zone = text_at(found, "Placement", "AvailabilityZone")
        self.fact("a host's zone", self.want("ec2 describe-instances", zone, "zone"))
        disks = items(found, "BlockDeviceMappings")
        root = [d for d in disks if dig(d, "DeviceName") == dig(found, "RootDeviceName")] or disks
        self.fact("a host's root disk", text_at(root, 0, "Ebs", "VolumeId"))

    def root_status(self):
        kind = "ec2 describe-volume-status"
        answer = self.ask(kind, "--volume-ids", self.facts["a host's root disk"])
        if answer.ok:
            self.want(kind, items(answer.json, "VolumeStatuses") or None, "disk status")

    def root_disk(self):
        kind = "ec2 describe-volumes"
        answer = self.ask(kind, "--volume-ids", self.facts["a host's root disk"])
        if answer.ok:
            self.want(kind, items(answer.json, "Volumes") or None, "disk")

    def host_named(self):
        self.ask(
            "ec2 create-tags",
            "--resources",
            self.facts["a host"],
            "--tags",
            f"Key=Name,Value={self.own}-host",
            "Key=agentspace,Value=true",
        )

    def host_online(self):
        kind = "ssm describe-instance-information"
        for read in range(READS):
            if read:
                self.pause()
            answer = self.ask(kind, "--filters", f"Key=InstanceIds,Values={self.facts['a host']}")
            if answer.result == REFUSED:
                return
            if answer.ok and dig(answer.json, "InstanceInformationList", 0, "PingStatus") == "Online":
                self.fact("a host online")
                return
        self.note(kind, FAILED, f"The host was not Online in {READS} reads")

    def command_sent(self, tries: int = 3) -> str:
        kind = "ssm send-command"
        # The host's first boot updates it, which can restart the agent, so a send is asked again.
        answer = self.ask(
            kind,
            "--instance-ids",
            self.facts["a host"],
            "--document-name",
            "AWS-RunShellScript",
            "--comment",
            "agentspace check: uptime",
            "--parameters",
            "commands=uptime",
            profile=RUN_COMMAND if self.run_command_profile else None,
            tries=tries,
        )
        if answer.ok:
            self.fact("a command sent", self.want(kind, text_at(answer.json, "Command", "CommandId"), "CommandId"))
        return answer.result

    def command_read(self):
        """A command that never ran to its end is sent again, so that a restart of the host's agent does not
        spend a run that waited a day for its sign-in's age."""
        for turn in range(SENDS):
            if turn:
                self.pause()
                result = self.command_sent(tries=1)
                if result == REFUSED:
                    return
                if result == FAILED:
                    continue
            if not self.command_passed_by():
                return

    def command_passed_by(self) -> bool:
        """Reads the command to its end, and answers whether another send may do better. AWS answers a send it
        will refuse with success, and the refusal comes in the result (D195 R4). So that is the send's line, and
        the read, which said so, worked."""
        kind, sent = "ssm get-command-invocation", "ssm send-command"
        status = None
        for read in range(READS):
            if read:
                self.pause()
            answer = self.ask(kind, "--command-id", self.facts["a command sent"], "--instance-id", self.facts["a host"])
            if answer.result == REFUSED:
                return False
            status = text_at(answer.json, "Status") if answer.ok else None
            if status not in (None, "Pending", "InProgress", "Delayed", "Cancelling"):
                break
        else:
            if status is None:
                self.note(kind, FAILED, f"No result could be read in {READS} reads")
            self.note(sent, FAILED, f"The command had not ended in {READS} reads")
            return False
        if status == "Success":
            return False
        detail = text_at(answer.json, "StatusDetails") or status
        refused = status == "Failed" and detail == "AccessDenied"
        self.note(sent, REFUSED if refused else FAILED, f"The command ended {status}, {detail}")
        return bool(PASSING & {status, detail.replace(" ", "")}) and "AccessDenied" not in answer.out

    def session(self):
        # sshd speaks first, so its greeting shows the whole way there and back. No key is offered.
        self.ask(
            "ssm start-session",
            "--target",
            self.facts["a host"],
            "--document-name",
            "AWS-StartSSHSession",
            "--parameters",
            "portNumber=22",
            until=b"SSH-2.0-",
            tries=10,
        )

    # The disk. Every read is by its tag, as the removal's is.

    def owns_disk(self, disk: Any) -> bool:
        """Every tag that identifies this run MUST agree before a change, even during clean-up."""
        project, matches = self.disk_tags(disk, legacy=self.legacy_disks)
        if project == self.own and not matches:
            self.disk_conflict = True
        return project == self.own and matches

    def own_disks(self, answer: Answer) -> list[Any] | None:
        """The volumes in the answer whose own tags say this run, or None for an answer that does not say."""
        volumes = dig(answer.json, "Volumes") if answer.ok else None
        if not is_list(volumes):
            return None
        return [v for v in volumes if text_at(v, "VolumeId") and self.owns_disk(v)]

    def disk_for_change(self, kind: str) -> Any:
        """Recheck the selected volume before each change. A saved ID alone proves no ownership."""
        answer = self.list_disks()
        self.note_answer("ec2 describe-volumes", answer)
        for disk in self.own_disks(answer) or []:
            if disk["VolumeId"] == self.facts["a disk"]:
                return disk
        self.note(kind, FAILED, "The selected disk could not be verified as this run's")
        return None

    def list_disks(self):
        return self.call("ec2 describe-volumes", "--filters", f"Name=tag:agentspace-project,Values={self.own}")

    @staticmethod
    def attachments(disk: Any) -> list[Any]:
        return [a for a in items(disk, "Attachments") if dig(a, "State") != "detached"]

    def is_free(self, disk: Any) -> bool:
        return dig(disk, "State") in ("available", "error") and not self.attachments(disk)

    def wait_for_disk(self, kind: str, what: str, test: Callable[[list[Any]], object]) -> list[Any] | None:
        """Reads until `test` finds the disk as it should be; else the step, `kind`, failed."""
        for read in range(READS):
            if read:
                self.pause()
            answer = self.list_disks()
            self.note_answer("ec2 describe-volumes", answer)
            if answer.result == REFUSED:
                break
            disks = self.own_disks(answer)
            if disks is not None and test(disks):
                return disks
        self.note(kind, FAILED, f"The disk was not seen {what}")
        return None

    @staticmethod
    def on_the_way_out(disks: list[Any]) -> bool:
        return all(dig(disk, "State") in DISK_GOING for disk in disks)

    def disk_made(self):
        kind = "ec2 create-volume"
        answer = self.ask(
            kind,
            "--availability-zone",
            self.facts["a host's zone"],
            "--volume-type",
            "gp3",
            "--size",
            "32",
            "--iops",
            "16000",
            "--throughput",
            "1000",
            "--encrypted",
            "--tag-specifications",
            f"ResourceType=volume,Tags=[{{Key=Name,Value={self.own}-disk}},"
            f"{{Key=agentspace-project,Value={self.own}}},{{Key=agentspace-host,Value={DISK_HOST}}},"
            f"{{Key={OLD_TAG},Value={self.own}}}]",
        )
        if not answer.ok:
            return
        disks = self.wait_for_disk(kind, "available", lambda ds: ds and dig(ds[0], "State") == "available")
        if disks:
            self.fact("a disk", disks[0]["VolumeId"])
            self.fact("a free disk")

    def disk_tag_deleted(self):
        # By its key alone, as disk -Rename deletes one: whatever its value is.
        kind = "ec2 delete-tags"
        if self.disk_for_change(kind) is None:
            return
        if self.ask(kind, "--resources", self.facts["a disk"], "--tags", f"Key={OLD_TAG}").ok:
            self.wait_for_disk(
                kind,
                "without its tag",
                lambda ds: ds and OLD_TAG not in [text_at(tag, "Key") for tag in items(ds[0], "Tags")],
            )

    def disk_attached(self):
        kind, host = "ec2 attach-volume", self.facts["a host"]
        if self.disk_for_change(kind) is None:
            return
        answer = self.ask(kind, "--volume-id", self.facts["a disk"], "--instance-id", host, "--device", "/dev/sdf")
        if not answer.ok:
            return
        del self.facts["a free disk"]
        self.fact("an attached disk")
        self.wait_for_disk(
            kind,
            "attached",
            lambda ds: any(
                dig(a, "State") == "attached" and dig(a, "InstanceId") == host for d in ds for a in self.attachments(d)
            ),
        )

    def disk_grown(self):
        kind = "ec2 modify-volume"
        if self.disk_for_change(kind) is None:
            return
        if self.ask(kind, "--volume-id", self.facts["a disk"], "--size", "33").ok:
            self.fact("a disk asked to grow", self.facts["a disk"])
            self.wait_for_disk(kind, "grown", lambda ds: ds and dig(ds[0], "Size") == 33)

    def disk_growth_read(self):
        kind, state = "ec2 describe-volumes-modifications", None
        for read in range(READS):
            if read:
                self.pause()
            answer = self.ask(kind, "--filters", f"Name=volume-id,Values={self.facts['a disk asked to grow']}")
            if answer.result == REFUSED:
                return
            state = text_at(answer.json, "VolumesModifications", 0, "ModificationState") if answer.ok else None
            if state in ("optimizing", "completed"):
                return
            if state == "failed":
                break
        self.note(kind, FAILED, f"The disk's change was last seen {state or 'unread'}")

    def disk_detached(self):
        kind = "ec2 detach-volume"
        if self.disk_for_change(kind) is None:
            return
        if self.ask(kind, "--volume-id", self.facts["a disk"]).ok:
            if self.wait_for_disk(kind, "detached", lambda ds: ds and self.is_free(ds[0])):
                self.fact("a free disk")

    def disk_deleted(self):
        kind = "ec2 delete-volume"
        disk = self.disk_for_change(kind)
        if disk is None:
            return
        answer = self.delete_disk(disk)
        self.note_answer(kind, answer)
        # AWS can show a disk as deleting for more than ten minutes after it took the call. The disk is of no
        # more use from then on, which is all that the restore after it needs to show.
        if answer.ok and self.wait_for_disk(kind, "gone", self.on_the_way_out) is not None:
            self.fact("source gone")

    def snapshot_made(self):
        kind = "ec2 create-snapshot"
        disk = self.disk_for_change(kind)
        if disk is None or not self.is_free(disk):
            self.note(kind, FAILED, "The source could not be verified as free")
            return
        answer = self.ask(
            kind,
            "--volume-id",
            disk["VolumeId"],
            "--tag-specifications",
            f"ResourceType=snapshot,Tags=[{{Key=Name,Value={self.own}-disk}},"
            f"{{Key=agentspace-project,Value={self.own}}},{{Key=agentspace-host,Value={DISK_HOST}}},"
            "{Key=agentspace-platform,Value=linux/arm64},{Key=agentspace-name,Value=age-check},"
            "{Key=agentspace-copy,Value=age-check}]",
        )
        if answer.ok:
            if snapshot := text_at(answer.json, "SnapshotId"):
                self.fact("a snapshot", snapshot)
            else:
                self.note(kind, FAILED, "No snapshot ID was returned")

    def own_snapshots(self) -> list[Any] | None:
        kind = "ec2 describe-snapshots"
        answer = self.call(kind, "--owner-ids", "self", "--filters", f"Name=tag:agentspace-project,Values={self.own}")
        self.note_answer(kind, answer)
        rows = dig(answer.json, "Snapshots") if answer.ok else None
        if not is_list(rows):
            return None
        ours: list[Any] = []
        for row in rows:
            project, matches = self.disk_tags(row, legacy=False)
            tags = items(row, "Tags")
            if project != self.own:
                if any(
                    text_at(tag, "Key") == "agentspace-project" and text_at(tag, "Value") == self.own for tag in tags
                ):
                    self.disk_conflict = True
                    return None
                continue
            if (
                not matches
                or not re.fullmatch(
                    r"<snapshot>" if self.dry else r"snap-[0-9a-f]{17}", text_at(row, "SnapshotId") or ""
                )
                or any(
                    [text_at(tag, "Value") for tag in tags if text_at(tag, "Key") == key] != [value]
                    for key, value in (
                        ("agentspace-platform", "linux/arm64"),
                        ("agentspace-name", "age-check"),
                        ("agentspace-copy", "age-check"),
                    )
                )
            ):
                self.disk_conflict = True
                return None
            ours.append(row)
        return ours

    def current_copy(self):
        return next(
            (
                row
                for row in self.own_snapshots() or []
                if row["SnapshotId"] == self.facts["a snapshot"]
                and dig(row, "VolumeId") == self.facts["a disk"]
                and dig(row, "State") == "completed"
            ),
            None,
        )

    def snapshot_read(self):
        for read in range(READS):
            if read:
                self.pause()
            if self.current_copy():
                self.fact("a completed snapshot")
                return
        self.note("ec2 describe-snapshots", FAILED, "The snapshot was not seen completed", part="completion")

    def disk_restored(self):
        kind, case = "ec2 create-volume", "a disk restored"
        if not self.current_copy():
            self.note(kind, FAILED, "The copy could not be verified", case)
            return
        answer = self.call(
            kind,
            "--availability-zone",
            self.facts["a host's zone"],
            "--volume-type",
            "gp3",
            "--size",
            "33",
            "--iops",
            "3000",
            "--throughput",
            "125",
            "--encrypted",
            "--snapshot-id",
            self.facts["a snapshot"],
            "--tag-specifications",
            f"ResourceType=volume,Tags=[{{Key=Name,Value={self.own}-disk}},"
            f"{{Key=agentspace-project,Value={self.own}}},{{Key=agentspace-host,Value={DISK_HOST}}}]",
        )
        self.note_answer(kind, answer, case)
        if not answer.ok:
            return
        for read in range(READS):
            if read:
                self.pause()
            listed = self.list_disks()
            self.note_answer("ec2 describe-volumes", listed)
            if any(
                dig(disk, "SnapshotId") == self.facts["a snapshot"]
                and dig(disk, "State") == "available"
                and dig(disk, "Size") == 33
                and disk["VolumeId"] == text_at(answer.json, "VolumeId")
                for disk in self.own_disks(listed) or []
            ):
                return
        self.note(kind, FAILED, "The disk was not seen available from the copy", case)

    def delete_snapshot(self, snapshot: str) -> Answer | None:
        # Each removal MUST check ownership again, including after an interrupted run.
        if not any(row["SnapshotId"] == snapshot for row in self.own_snapshots() or []):
            return None
        self.guard(self.own)
        return self.call("ec2 delete-snapshot", "--snapshot-id", snapshot)

    def snapshot_deleted(self):
        kind = "ec2 delete-snapshot"
        answer = self.delete_snapshot(self.facts["a snapshot"])
        if answer is None:
            self.note(kind, FAILED, "The selected snapshot could not be verified as this run's")
        else:
            self.note_answer(kind, answer)

    def find_snapshots(self):
        copies = self.look_twice(self.own_snapshots)
        self.found = self.found or bool(copies)
        return copies

    def remove_snapshots(self):
        for row in self.find_snapshots() or []:
            self.delete_snapshot(row["SnapshotId"])

    def host_stopped(self):
        if self.ask("ec2 stop-instances", "--instance-ids", self.facts["a host"]).ok:
            self.fact("a host asked to stop")

    def host_seen_stopped(self):
        if self.ask("ec2 wait instance-stopped", "--instance-ids", self.facts["a host"]).ok:
            self.fact("a host seen stopped")

    def host_resized(self):
        self.ask(
            "ec2 modify-instance-attribute",
            "--instance-id",
            self.facts["a host"],
            "--instance-type",
            f"Value={SECOND_TYPE}",
        )

    def host_started(self):
        kind = "ec2 start-instances"
        if not self.ask(kind, "--instance-ids", self.facts["a host"]).ok:
            return
        for read in range(READS):
            if read:
                self.pause()
            if dig(self.read_instance(), "State", "Name") == "running":
                return
        self.note(kind, FAILED, f"The host was not seen running in {READS} reads")

    def host_changed(self):
        # The shipped template puts the agentspace-requests policy into the role, and the type changes too.
        self.deploy_case(
            "a host's stack changed, its role and its type",
            None,
            "host",
            "host",
            [f"InstanceType={SECOND_TYPE}"],
            "UPDATE",
            iam=True,
        )

    def requests_made(self):
        # The first look is half an hour old, and somebody can have made the live ones in this region since.
        there, unread = self.requests_names()
        if there or unread:
            self.note("cloudformation deploy", NOT_MADE, str(there or unread), "the requests stack made")
            return
        self.deploy_case("the requests stack made", REQUESTS_STACK, "requests", "requests", [], "CREATE")

    def queue_found(self):
        kind = "sqs get-queue-url"
        answer = self.ask(kind, "--queue-name", REQUESTS, tries=6)
        if answer.ok:
            self.fact("the queue's URL", self.want(kind, text_at(answer.json, "QueueUrl"), "QueueUrl"))

    def published(self):
        # The stack gives no output, and look_ups saw no topic of this name before it was made, so it is this run's.
        for read in range(6):
            if read:
                self.pause()
            topic = next((name for name in self.list_topics()[0] or [] if name.endswith(f":{REQUESTS}")), None)
            if topic:
                break
        else:
            self.note("sns publish", NOT_MADE, "needs the requests topic, which was not listed")
            return
        if self.publish(topic, 1):
            self.fact("a request sent", topic)

    def publish(self, topic: str, number: int) -> bool:
        # AWS drops a message whose deduplication ID it has seen, delivered or not.
        return self.ask(
            "sns publish",
            "--topic-arn",
            topic,
            "--message",
            self.own,
            "--message-group-id",
            self.own,
            "--message-deduplication-id",
            f"{self.own}-{number}",
        ).ok

    def received(self):
        """The queue's policy can take a minute to hold, and SNS drops what the queue refuses until then. So the
        request is sent again after each read that found nothing."""
        kind = "sqs receive-message"
        for read in range(1, MESSAGES + 1):
            answer = self.ask(
                kind,
                "--queue-url",
                self.facts["the queue's URL"],
                "--max-number-of-messages",
                "10",
                "--wait-time-seconds",
                "20",
                "--visibility-timeout",
                "60",
                "--message-system-attribute-names",
                "MessageGroupId",
            )
            if answer.result == REFUSED:
                return
            for message in items(answer.json, "Messages") if answer.ok else []:
                if dig(message, "Body") == self.own and text_at(message, "ReceiptHandle"):
                    self.fact("a request received", message["ReceiptHandle"])
                    return
            if not answer.ok:
                self.pause()
            elif read < MESSAGES:
                self.publish(self.facts["a request sent"], read + 1)
        self.note(kind, FAILED, f"The request had not come in {MESSAGES} reads")

    def message_deleted(self):
        # One argument, as scripts/watch-requests.ps1 gives it: a handle can start with a hyphen.
        self.ask(
            "sqs delete-message",
            "--queue-url",
            self.facts["the queue's URL"],
            f"--receipt-handle={self.facts['a request received']}",
        )

    # The role. IAM can take some seconds to know what it was just told, so its calls are asked again.

    def ask_iam(self, operation: str, *args: str) -> Answer:
        return self.ask(
            f"iam {operation}",
            "--role-name",
            self.own,
            *args,
            tries=6,
            again="NoSuchEntity|DeleteConflict|ConcurrentModification",
        )

    def role_made(self):
        if self.ask(
            "iam create-role",
            "--role-name",
            self.own,
            "--assume-role-policy-document",
            compact(TRUST),
            "--description",
            ROLE_WORDS + self.region,
        ).ok:
            self.fact("a role")

    def role_read(self):
        answer = self.ask_iam("get-role")
        if answer.ok:
            self.want("iam get-role", text_at(answer.json, "Role", "RoleName"), "Role")

    def role_changed(self):
        self.ask_iam("update-role", "--description", f"{ROLE_WORDS}{self.region}, changed")

    def role_trust_changed(self):
        self.ask_iam("update-assume-role-policy", "--policy-document", compact(CHANGED_TRUST))

    def role_policy_written(self):
        if self.ask_iam("put-role-policy", "--policy-name", self.own, "--policy-document", compact(POLICY)).ok:
            self.fact("a role's policy")

    def role_policy_read(self):
        answer = self.ask_iam("get-role-policy", "--policy-name", self.own)
        if answer.ok:
            self.want("iam get-role-policy", dig(answer.json, "PolicyDocument"), "PolicyDocument")

    def role_policies_listed(self):
        kind = "iam list-role-policies"
        answer = self.ask_iam("list-role-policies")
        if answer.ok:
            self.want(kind, dig(answer.json, "PolicyNames"), "PolicyNames")

    def policy_attached(self):
        """The product does not make this call, so it is not on the list: it gives the next two something to read
        and to take off."""
        for turn in range(6):
            if turn:
                self.pause()
            answer = self.call("iam attach-role-policy", "--role-name", self.own, "--policy-arn", READ_ONLY)
            if answer.ok:
                self.fact("an attached policy")
                return
            if "NoSuchEntity" not in answer.reason:
                break
        self.note("iam detach-role-policy", NOT_MADE, f"needs an attached policy: {answer.reason}")  # pyright: ignore[reportPossiblyUnboundVariable]  # The loop runs 6 times
        # An attach that gave no answer can still have been made.
        if self.detach_policy():
            self.fact("the attached policy off")

    def attached_policies_listed(self):
        kind = "iam list-attached-role-policies"
        answer = self.ask_iam("list-attached-role-policies")
        if answer.ok:
            self.want(kind, dig(answer.json, "AttachedPolicies"), "AttachedPolicies")

    def policy_detached(self):
        if self.ask_iam("detach-role-policy", "--policy-arn", READ_ONLY).ok:
            self.fact("the attached policy off")

    def role_policy_deleted(self):
        self.guard(self.own)
        self.ask_iam("delete-role-policy", "--policy-name", self.own)

    def role_deleted(self):
        self.guard(self.own)
        self.ask_iam("delete-role")

    # --- The removal ---------------------------------------------------------------------------------------
    #
    # It finds everything by this run's names, so it is the same after success, a failure, a signal and a cut of
    # the power. It never uses self.facts.

    def guard(self, name: str) -> str:
        """`name`, when it is one of this run's own. No delete and no change MUST go round this."""
        if not re.fullmatch(re.escape(self.own) + "(-(network|host|requests|control|disk))?", name):
            raise ValueError("not a name of this run")
        return name

    def delete_disk(self, disk: Any) -> Answer:
        tags = {text_at(t, "Key"): text_at(t, "Value") for t in items(disk, "Tags")}
        self.guard(tags.get("Name") or "")
        self.guard(tags.get("agentspace-project") or "")
        if not self.owns_disk(disk):
            raise ValueError("The disk does not belong to this run")
        return self.call("ec2 delete-volume", "--volume-id", disk["VolumeId"])

    def look[T](self, read: Callable[[], T | None]) -> T | None:
        """What `read` answers, asked up to 3 times while it answers None, which is that it could not tell."""
        for turn in range(3):
            if turn:
                self.pause()
            found = read()
            if found is not None:
                return found
        return None

    def look_twice[T](self, read: Callable[[], T | None]) -> T | None:
        """As `look`, and once more when nothing was there: AWS can take a moment to list a new thing."""
        found = self.look(read)
        if found is not None and not found:
            self.pause()
            found = self.look(read)
        return found

    def stack_state(self, stack: str) -> str | None:
        """The stack's status, `gone`, or None when that could not be read."""

        def read() -> str | None:
            answer = self.call("cloudformation describe-stacks", "--stack-name", stack)
            if not answer.ok:
                return "gone" if "does not exist" in answer.reason else None
            status = text_at(answer.json, "Stacks", 0, "StackStatus")
            if status == "DELETE_COMPLETE":
                return "gone"
            self.found = True
            return status

        return self.look(read)

    def wait_for_stack(self, stack: str, done: Callable[[str], bool]) -> str | None:
        """The stack's status once `done` takes it, or the last one read."""
        state = self.stack_state(stack)
        for _ in range(STACK_READS):
            if state is None or done(state):
                break
            self.pause()
            state = self.stack_state(stack)
        return state

    def delete_stack(self, part: str, as_sign_in: bool) -> tuple[str, str]:
        """One delete of this run's stack, followed to its end, as (result, reason)."""
        stack = self.guard(f"{self.own}-{part}")
        # AWS refuses the delete of a stack in an update, a rolled back one included.
        state = self.wait_for_stack(stack, lambda s: not (s.startswith("UPDATE_") and s.endswith("_IN_PROGRESS")))
        if state == "gone":
            return WORKED, ""
        if state is None:
            return FAILED, "The stack could not be looked up"
        if state != "DELETE_IN_PROGRESS":
            answer = self.call_stack(DELETE, "--stack-name", stack, as_sign_in=as_sign_in)
            if not answer.ok:
                return answer.result, answer.reason
            self.pause()
        if part == "network":
            self.note_answer(DELETE_WAIT, self.call(DELETE_WAIT, "--stack-name", stack))
        state = self.wait_for_stack(stack, lambda s: s in ("gone", "DELETE_FAILED"))
        if state == "gone":
            return WORKED, ""
        reason = (
            self.failed_event(stack, "DELETE") if state == "DELETE_FAILED" else None
        ) or f"The stack was left {state or 'unread'}"
        return REFUSED if is_refusal(reason) else FAILED, reason

    def remove_stack(self, part: str) -> None:
        """The stack deleted by its own route, twice if need be, since a second delete often works where the
        first failed; then once by the other route. Its case is what its own route came to."""
        case = DELETE_CASES.get(part)
        state = self.stack_state(f"{self.own}-{part}")
        if state == "gone":
            return
        if state is None:
            # Not known to be there, so nothing is asked; the look at the end says that it is not seen gone.
            if case:
                self.note(DELETE, FAILED, "The stack could not be looked up", case)
            return
        own_route = part == "control"
        routes = [own_route, not own_route] if self.stacks_profile else [True]
        for number, as_sign_in in enumerate(routes):
            result, reason = self.delete_stack(part, as_sign_in)
            first = reason if result == FAILED and not number else None
            if first:
                result, reason = self.delete_stack(part, as_sign_in)
            if case and not number:
                self.note(DELETE, result, reason, case)
                self.settle(DELETE, case)
            if first and result == WORKED:
                self.say(f"The first delete of {self.own}-{part} failed: {self.mask(first)[:300]}")
            if result == WORKED:
                break
        if part == "network":
            self.settle(DELETE_WAIT)

    def find_disks(self):
        disks = self.look_twice(lambda: self.own_disks(self.list_disks()))
        self.found = self.found or bool(disks)
        return disks and [disk for disk in disks if dig(disk, "State") not in DISK_GOING]

    def remove_disks(self):
        for disk in self.find_disks() or []:
            self.remove_disk(disk["VolumeId"])

    def remove_disk(self, volume: str) -> None:
        """Detached, deleted and seen on its way out. Each read is a new one, and its tags are read again with it."""
        detach_asked = delete_asked = False
        for read in range(READS):
            if read:
                self.pause()
            disks = self.own_disks(self.list_disks())
            if disks is None:
                continue
            disk = next((d for d in disks if d["VolumeId"] == volume), None)
            if disk is None or dig(disk, "State") in DISK_GOING:
                return
            if self.is_free(disk):
                if not delete_asked:
                    delete_asked = self.delete_disk(disk).ok
            elif self.attachments(disk) and not detach_asked:
                detach_asked = self.call("ec2 detach-volume", "--volume-id", volume).ok

    def role_there(self) -> bool | None:
        """Whether the role is there, or None when that could not be read."""
        answer = self.call("iam get-role", "--role-name", self.own)
        self.found = self.found or answer.ok
        return True if answer.ok else False if "NoSuchEntity" in answer.reason else None

    def detach_policy(self) -> bool:
        """Whether the attached policy is known to be off. The detach is asked without a look, so that a look that
        is refused cannot keep it on. Of a role or a policy that is not there AWS says so, and nothing is changed."""
        name = self.guard(self.own)
        answer = self.call("iam detach-role-policy", "--role-name", name, "--policy-arn", READ_ONLY)
        self.found = self.found or answer.ok
        if answer.ok or "NoSuchEntity" in answer.reason:
            return True
        listed = self.call("iam list-attached-role-policies", "--role-name", name)
        attached: Json = dig(listed.json, "AttachedPolicies") if listed.ok else None
        return isinstance(attached, list) and READ_ONLY not in [text_at(p, "PolicyArn") for p in attached]

    def remove_role(self):
        if self.look_twice(self.role_there) is False:
            return
        name = self.guard(self.own)
        for turn in range(6):
            if turn:
                self.pause()
            # The denial goes last: without it the attached policy would give its right.
            if not self.detach_policy():
                continue
            listed = self.call("iam list-role-policies", "--role-name", name)
            for policy in items(listed.json, "PolicyNames") if listed.ok else []:
                if policy == name:
                    self.call("iam delete-role-policy", "--role-name", name, "--policy-name", policy)
            answer = self.call("iam delete-role", "--role-name", name)
            if answer.ok or "NoSuchEntity" in answer.reason or answer.result == REFUSED:
                return

    def things(self) -> list[tuple[str, Callable[[], object], Callable[[], object]]]:
        """Everything a run makes, in the order it is removed: its name, how it goes, and whether it is gone."""

        def stack(part: str) -> tuple[str, Callable[[], object], Callable[[], object]]:
            name = f"{self.own}-{part}"
            return name, lambda: self.remove_stack(part), lambda: self.stack_state(name) == "gone"

        return [
            (f"{self.own}-disk", self.remove_disks, lambda: self.find_disks() == []),
            (f"{self.own}-copy", self.remove_snapshots, lambda: self.find_snapshots() == []),
            *map(stack, STACK_PARTS),
            (self.own, self.remove_role, lambda: self.look_twice(self.role_there) is False),
        ]

    def safely[T](self, action: Callable[[], T]) -> T | None:
        """`action`'s answer, or None: an error in one removal MUST NOT keep the others from being made."""
        try:
            return action()
        except Exception as error:  # noqa: BLE001  # The other removals MUST still be made
            self.say_unexpected(error)
            return None

    def say_unexpected(self, error: Exception) -> None:
        # The type alone: an error's text can hold what it was given, a session among it.
        self.unexpected = True
        self.say(f"Unexpected error: {type(error).__name__}")

    def remove_everything(self) -> list[str]:
        """Removes all and returns the names not seen gone. A second round takes what the first could not, such
        as a disk that the host held, or a stack that a cut deploy made after it was looked for."""
        self.removing = True
        self.say(f"Removing what run {self.run} made, which can take many minutes")
        self.signals_said = min(self.signals, 1)
        # First, and again with its role: the stacks take many minutes, and it is the one thing that gives a right.
        self.safely(self.detach_policy)
        left = self.things()
        for _ in range(2):
            for _name, remove, _gone in left:
                self.safely(remove)
            left = [thing for thing in left if self.safely(thing[2]) is not True]
            if not left:
                break
        self.answer_signals()
        return [name for name, _, _ in left]

    # --- A run ---------------------------------------------------------------------------------------------

    def prepare_templates(self, folder: str) -> None:
        try:
            shipped, network, requests = (
                (INFRA / f"{name}.yaml").read_text("utf-8")
                for name in ("agentspace", "agentspace-network", "agentspace-requests")
            )
        except OSError, ValueError:
            raise Refuse("The templates in infra could not be read") from None
        for name, text in (
            ("host", shipped),
            ("first host", host_template_before_requests(shipped)),
            ("network", network),
            ("requests", requests),
            ("control", CONTROL_TEMPLATE),
        ):
            if text is not None:
                path = pathlib.Path(folder) / (name.replace(" ", "-") + ".yaml")
                path.write_bytes(text.encode("utf-8"))
                self.templates[name] = str(path)

    def begin(self):
        self.stacks_profile, self.run_command_profile = has_profile(STACKS), has_profile(RUN_COMMAND)
        self.refuse_another_identity()
        self.say(
            f"Run {self.run} in {self.region}, begun {clock_text(datetime.datetime.now().astimezone())}. If this window "
            f"closes, run it again with --clean-up {self.run}{self.region_words}"
        )

    def take_steps(self) -> str | None:
        """Every step that can be made. Returns why the rest were not, or None."""
        last_of: dict[tuple[str, str], int] = {}
        for number, step in enumerate(STEPS):
            own = [(step.kind, step.case)] if step.kind else []
            for kind, case in own + [(kind, None) for kind in step.reads]:
                last_of[self.the_case(kind, case)] = number
        try:
            for number, step in enumerate(STEPS):
                if self.cut_now:
                    raise Cut
                missing = next((need for need in step.needs if need not in self.facts), None)
                if missing is None:
                    getattr(self, step.method)()
                elif step.kind and self.the_case(step.kind, step.case) not in self.notes:
                    self.note(step.kind, NOT_MADE, f"needs {missing}", step.case)
                for (kind, case), last in last_of.items():
                    if last == number:
                        self.settle(kind, case)
        except Cut:
            return "interrupted"
        except Refuse:
            raise
        except Exception as error:  # noqa: BLE001  # What was made MUST still be removed
            self.say_unexpected(error)
            return "an unexpected error came first"
        return None

    def run_all(self) -> int:
        self.reporting = True
        self.begin()
        try:
            self.issued_at, client, why = self.read_age()
        except Cut:
            raise Refuse("Interrupted before anything was made") from None
        if self.issued_at is None:
            raise Refuse(f"The sign-in's age could not be read: {self.mask(str(why))[:300]}")
        self.started_age = self.age()
        self.say(f"The newest ACTIVE sign-in is {self.age_text(self.started_age)} old, made by {client}")
        # Silence MUST NOT look like the end: a person who closes the window leaves a host running.
        self.say("A stack can take many minutes with no line. The run has ended when it says what is left")
        undone = self.take_steps()
        self.safely(lambda: self.settle_undone(undone))
        left = self.remove_everything()
        for case in DELETE_CASES.values():
            self.settle(DELETE, case, undone or f"needs {case}")
        self.settle(DELETE_WAIT, None, undone or f"needs {NETWORK}")
        return self.finish(left)

    def settle_undone(self, undone: str | None) -> None:
        for step in STEPS:
            if step.kind:
                self.settle(step.kind, step.case, undone or "nothing was asked")
        if "the control's line" not in self.facts:
            self.say_control(f"Control: could not be judged: {undone or 'nothing was asked'}")

    def finish(self, left: list[str]) -> int:
        again = self.safely(self.read_age)
        other = again[0] if again and again[0] != self.issued_at else None
        for kind, need in ENDING.items():
            missing = f"No profile {STACKS}" if kind == "sts assume-role" and not self.stacks_profile else None
            self.settle(kind, None, missing or f"needs {need}")
        # A case that none of the above settled would else have no line.
        for kind, (_, cases) in self.listed.items():
            for case in cases:
                self.settle(kind, case)
        self.answer_signals()
        worked = sum(result == WORKED for result in self.settled.values())
        self.say(
            f"{worked} of {len(self.settled)} worked, on a sign-in {self.age_text(self.started_age)} old at the "
            f"start and {self.age_text(self.age())} at the end"
        )
        if not self.stacks_profile:
            self.say(
                f"No profile {STACKS}: the stacks were asked as the plain sign-in, so this run shows nothing "
                "about the role"
            )
        if self.started_age < 12 * 3600:
            self.say("The sign-in was under 12 hours old, so this run shows nothing about an old one")
        if other:
            self.say(
                "A newer sign-in came during the run, so this run shows nothing sure about the old one"
                if other > cast("int", self.issued_at)  # run_all read it, or refused.
                else "The sign-in was no longer ACTIVE at the end, so this run shows nothing sure about it"
            )
        if self.signals:
            self.say("Interrupted")
        self.say_left(left)
        good = (
            worked == len(self.settled)
            and self.control_judged
            and not other
            and not self.signals
            and not self.unexpected
            and not self.disk_conflict
            and not left
        )
        return 0 if good else 1

    def say_left(self, left: list[str]) -> None:
        if Job.refused:
            self.say(
                "Windows would not hold a call and what it started together, so a program that a call started, "
                "such as session-manager-plugin.exe, can still run on this machine"
            )
        if self.disk_conflict:
            self.say(f"A disk marked for {self.own} has conflicting tags. A person MUST inspect it in {self.region}")
            if not left:
                return
        if left:
            network = f"{self.own}-network"
            # Its VPC carries the live network's tags, so a person could take the one for the other.
            by_hand = f". Delete the stack {network}, never its VPC by hand" if network in left else ""
            self.say(
                f"Not removed: {', '.join(left)} in {self.region}. Run it again with --clean-up "
                f"{self.run}{self.region_words}{by_hand}"
            )
        elif self.reporting or self.found:
            self.say(f"Nothing of run {self.run} is left in {self.region}")
        else:
            self.say(
                f"Nothing of run {self.run} was found in {self.region}. A run's first line gives its number and "
                "its region"
            )

    def refuse_another_region(self):
        """The run's role alone says which region the run was in. A clean-up in another one would remove it, find
        nothing else, and so lose the one trace of a host that still runs."""
        try:
            answer = self.call("iam get-role", "--role-name", self.own)
        except Cut:
            raise Refuse("Interrupted before anything was removed") from None
        region = region_of(dig(answer.json, "Role")) if answer.ok else None
        if region and region != self.region:
            raise Refuse(
                f"Run {self.run} was in {region}, so nothing was removed. Run this again with --clean-up "
                f"{self.run} --region {region}"
            )

    def clean_up(self) -> int:
        self.begin()
        self.refuse_another_region()
        self.legacy_disks = True
        left = self.remove_everything()
        self.say_left(left)
        return 1 if left or self.unexpected or self.disk_conflict or not self.found else 0


def client_of(entry: Any) -> str:
    """What made the sign-in, in words. AWS documents CLI and MCP. It is said beside the age and decides nothing."""
    client = text_at(entry, "clientType") or ""
    return client if re.fullmatch("[A-Za-z0-9_-]{1,20}", client) else "an unnamed client"


def compact(document: object) -> str:
    return json.dumps(document, separators=(",", ":"))


# ---------------------------------------------------------------------------------------------------------
# --dry-run: the same steps and the same removal over made-up answers, so its lines cannot drift from the calls
# ---------------------------------------------------------------------------------------------------------


class DryRun(Check):
    dry = True

    def __init__(self, region: str) -> None:
        super().__init__(region, "<run>", [])
        self.pause_seconds = 0
        self.stacks_profile = self.run_command_profile = True
        self.stacks: set[str | None] = set()
        self.snapshot: dict[str, Any] = {}
        self.disk: dict[str, Any] = {}  # Empty while there is none.
        self.role, self.message = False, None
        self.templates = {
            name: f"<the template of {words}>"
            for name, words in (
                ("network", "a network"),
                ("first host", "a host, with no agentspace-requests policy"),
                ("host", "a host"),
                ("requests", "the requests stack"),
                ("control", "one topic"),
            )
        }

    def say(self, line: str) -> None:
        """Nothing: a dry run has no results."""

    def show(self, route: str, line: list[str]) -> None:
        words = (f"'{w}'" if '"' in w else f'"{w}"' if " " in w or not w else w for w in line)
        try:
            print(f"{route}: aws {' '.join(words)}", flush=True)
        except OSError, ValueError, AttributeError:
            Check.unwritten = True
            sys.stdout = open(os.devnull, "w")

    def start(
        self,
        kind: str,
        line: list[str],
        session: dict[str, str] | None,
        until: bytes | None,  # noqa: ARG002  # Check's form, which `call` calls
        long: bool,  # noqa: ARG002  # Check's form, which passes it by name
    ) -> Answer:
        profile = line[line.index("--profile") + 1] if kind == "ssm send-command" and "--profile" in line else None
        self.show("settings" if kind == "configure get" else STACKS if session else profile or "sign-in", line)
        given = dict(itertools.pairwise(line))
        return self.made_up(kind, line, given)

    def made_up(self, kind: str, line: list[str], given: dict[str, str]) -> Answer:
        stack = given.get("--stack-name")
        if kind == "cloudformation deploy":
            self.stacks.add(stack)
        elif kind == DELETE:
            self.stacks.discard(stack)
        elif kind == "cloudformation describe-stacks" and stack and stack not in self.stacks:
            return Answer(255, err="does not exist")
        elif kind == "sqs get-queue-url" and f"{self.own}-requests" not in self.stacks:
            return Answer(255, err="NonExistentQueue")
        elif kind == "iam get-role" and not self.role:
            return Answer(255, err="NoSuchEntity")
        elif kind == "iam create-role":
            self.role = True
        elif kind == "iam delete-role":
            self.role = False
        elif kind == "ec2 create-snapshot":
            self.snapshot = dict(self.disk, SnapshotId="<snapshot>", State="completed")
            self.snapshot["Tags"] = [
                *self.disk["Tags"],
                {"Key": "agentspace-copy", "Value": "age-check"},
                {"Key": "agentspace-name", "Value": "age-check"},
                {"Key": "agentspace-platform", "Value": "linux/arm64"},
            ]
        elif kind == "ec2 delete-snapshot":
            self.snapshot = {}
        elif kind == "ec2 create-volume":
            self.disk = {
                "VolumeId": "<disk>",
                "SnapshotId": given.get("--snapshot-id"),
                "State": "available",
                "Size": int(given["--size"]),
                "Tags": [
                    {"Key": "Name", "Value": f"{self.own}-disk"},
                    {"Key": "agentspace-project", "Value": self.own},
                    {"Key": "agentspace-host", "Value": DISK_HOST},
                    {"Key": OLD_TAG, "Value": self.own},
                ],
            }
        elif kind == "ec2 delete-tags":
            self.disk["Tags"] = [tag for tag in self.disk["Tags"] if tag["Key"] != OLD_TAG]
        elif kind == "ec2 attach-volume":
            self.disk.update(State="in-use", Attachments=[{"InstanceId": "<instance>", "State": "attached"}])
        elif kind == "ec2 modify-volume":
            self.disk["Size"] = 33
        elif kind == "ec2 detach-volume":
            self.disk.update(State="available", Attachments=[])
        elif kind == "ec2 delete-volume":
            self.disk = {}
        elif kind == "configure get":
            return Answer(
                0,
                {"role_arn": "<role>", "source_profile": "<profile signed in to>"}.get(
                    line[2], "<region signed in to>"
                ),
            )
        zones = ["<zone 1>", "<zone 2>"]
        answers: dict[str, Any] = {  # What AWS would say, a JSON document each
            "signin list-sessions": {"items": [{"issuedAt": int(time.time()), "status": "ACTIVE"}]},
            "iam list-roles": {"Roles": []},
            "sts get-caller-identity": {"Account": "<account>"},
            "sts assume-role": {
                "Credentials": dict.fromkeys(("AccessKeyId", "SecretAccessKey", "SessionToken"), "<session>")
            },
            "sns list-topics": {
                "Topics": [{"TopicArn": f"<topic>:{REQUESTS}"}] * (f"{self.own}-requests" in self.stacks)
            },
            "ec2 describe-availability-zones": {"AvailabilityZones": [{"ZoneName": z} for z in zones]},
            "ec2 describe-instance-type-offerings": {
                "InstanceTypeOfferings": [
                    {"Location": z, "InstanceType": t} for z in zones for t in (FIRST_TYPE, SECOND_TYPE)
                ]
            },
            "cloudformation describe-stacks": {
                "Stacks": [
                    {
                        "StackStatus": "CREATE_COMPLETE",
                        "Outputs": [
                            {"OutputKey": key, "OutputValue": value}
                            for key, value in (
                                ("VpcId", "<network>"),
                                ("Subnet1", "<subnet>"),
                                ("InstanceId", "<instance>"),
                            )
                        ],
                    }
                ]
                * bool(stack)
            },
            "cloudformation describe-stack-events": {"StackEvents": [{}]},
            "cloudformation list-stack-resources": {"StackResourceSummaries": []},
            "ssm get-parameter": {"Parameter": {"Value": "<image>"}},
            "ec2 describe-instances": {
                "Reservations": [
                    {
                        "Instances": [
                            {
                                "State": {"Name": "running"},
                                "Placement": {"AvailabilityZone": zones[0]},
                                "BlockDeviceMappings": [{"Ebs": {"VolumeId": "<root disk>"}}],
                            }
                        ]
                    }
                ]
            },
            "ec2 create-snapshot": self.snapshot,
            "ec2 describe-snapshots": {"Snapshots": [self.snapshot] if self.snapshot else []},
            "ec2 create-volume": self.disk,
            "ec2 describe-volume-status": {"VolumeStatuses": [{"VolumeId": "<root disk>"}]},
            "ec2 describe-volumes": {"Volumes": [self.disk] if self.disk else []},
            "ec2 describe-volumes-modifications": {"VolumesModifications": [{"ModificationState": "completed"}]},
            "ssm describe-instance-information": {"InstanceInformationList": [{"PingStatus": "Online"}]},
            "ssm send-command": {"Command": {"CommandId": "<command>"}},
            "ssm get-command-invocation": {"Status": "Success"},
            "sqs get-queue-url": {"QueueUrl": "<queue>"},
            "sqs receive-message": {"Messages": [{"Body": self.own, "ReceiptHandle": "<receipt>"}]},
        }
        return Answer(0, json.dumps(answers.get(kind, {})))

    def run_all(self) -> int:
        self.find_profile()
        self.issued_at, _, _ = self.read_age()
        self.take_steps()
        self.remove_everything()
        self.read_age()
        return 1 if self.unexpected else 0


# ---------------------------------------------------------------------------------------------------------


class Arguments(argparse.ArgumentParser):
    def error(self, message: str) -> NoReturn:
        raise Refuse(
            f"{message[:1].upper()}{message[1:]}. Usage: aws-age-check.py [--region <region>] "
            "[--dry-run | --clean-up <run>]"
        )


def parse(argv: list[str]) -> argparse.Namespace:
    parser = Arguments(
        prog="aws-age-check.py",
        allow_abbrev=False,
        description="Makes every kind of AWS call agentspace makes, on throwaway things alone, and "
        "says which worked. It makes a real host for about half an hour.",
    )
    parser.add_argument("--region", default=DEFAULT_REGION, help=f"{DEFAULT_REGION} unless given; never {LIVE_REGION}")
    one = parser.add_mutually_exclusive_group()
    one.add_argument("--dry-run", action="store_true", help="Print each call, and make none")
    one.add_argument("--clean-up", metavar="<run>", help="Remove what that run left, and nothing else")
    given = parser.parse_args(argv)
    if given.region.lower() == LIVE_REGION:
        raise Refuse(f"Refused: {LIVE_REGION} holds agentspace's live topic, queue and hosts, so nothing was asked")
    if not re.fullmatch(A_REGION, given.region):
        raise Refuse("The region is not of the form us-east-1")
    if given.clean_up is not None and not re.fullmatch(A_RUN, given.clean_up):
        raise Refuse("The run is not of its form, 8 digits and 2 letters, as a run's first line gives it")
    return given


def new_run() -> str:
    return time.strftime("%m%d%H%M", time.gmtime()) + "".join(secrets.choice(string.ascii_lowercase) for _ in "ab")


def main(argv: list[str]) -> int:
    code = run(argv)
    # Whoever reads the lines has not seen them all, so no other answer would be the whole of it.
    return 1 if Check.unwritten else code


def run(argv: list[str]) -> int:
    check = Check(DEFAULT_REGION, new_run(), [])
    try:
        given = parse(argv)
        if given.dry_run:
            check = DryRun(given.region)
            check.listed = read_list()
            return check.run_all()
        listed = read_list()
        check = Check(given.region, given.clean_up or check.run, aws_program())
        check.listed = listed
        check.listen()
        if given.clean_up:
            return check.clean_up()
        folder = tempfile.mkdtemp(prefix="aws-age-check-")
        try:
            check.prepare_templates(folder)
            return check.run_all()
        finally:
            shutil.rmtree(folder, ignore_errors=True)
    except Refuse as refusal:
        Check.say(check, str(refusal))
        return 2
    except Exception as error:  # noqa: BLE001  # The last line is this program's own, and masked
        # Every error of a step or a removal is caught where it is; this one came before anything was made, or
        # after everything was looked for.
        Check.say(check, f"Unexpected error: {type(error).__name__}")
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
