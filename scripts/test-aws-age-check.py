#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The tests of scripts/live/aws-age-check.py and its list, aws-calls.json (#0541, D215 C1 to C4).

RFC 2119 keywords; the capitals are load-bearing.

Run with `uv run scripts/test-aws-age-check.py -v`. The standard library alone. The tests run side by side in `--jobs <n>` processes of this
file, half the cores unless given; a test's name, such as `AgeTests.test_refused`, runs it alone.

Three parts:
- The source scanner: every kind of AWS call that the checkout's source makes MUST be on the list,
  and the scanner MUST be shown to find each rule's plant, since one that finds nothing reads as
  clean.
- The stand-in for the AWS CLI: state kept as files, strict about arguments, faults planted by
  faults.json. No test MAY reach real AWS: every child gets AGENTSPACE_AWS_CMD, a throwaway home
  and an empty PATH.
- The cases, and the plants that show each important case can fail.

No test prints an environment or a value from one.
"""

import argparse
import ast
import contextlib
import fnmatch
import functools
import importlib.util
import io
import json
import os
import py_compile
import queue
import re
import secrets
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parent.parent
CHECK = ROOT / "scripts" / "live" / "aws-age-check.py"
CALLS = ROOT / "scripts" / "live" / "aws-calls.json"
WINDOWS = os.name == "nt"

# ---------------------------------------------------------------------------------------------
# The source scanner
# ---------------------------------------------------------------------------------------------

# The first word of an AWS CLI operation. It decides what a pair of literals is, and what the net
# looks at, so a new verb of AWS's MUST be added here.
AWS_VERBS = frozenset(
    """accept add allocate assign associate assume attach authorize batch cancel change check
    complete confirm copy create decode delete deploy deregister describe detach disable
    disassociate download enable estimate execute export filter generate get import initiate invoke
    list modify monitor publish purge put reboot receive register reject release remove replace
    request reset resume revoke run search send set simulate start stop subscribe suspend tag
    terminate unassign unmonitor unsubscribe untag update upload validate verify wait""".split()  # noqa: SIM905  # A block of words is easier to read than a list of them
)

# Services whose name, written beside an operation, is a call.
AWS_SERVICES = (  # noqa: SIM905  # A block of words is easier to read than a list of them
    "autoscaling budgets ce cloudformation cloudwatch configure dynamodb ec2 ec2-instance-connect "
    "elbv2 events iam kms lambda logs organizations pricing route53 s3 s3api scheduler "
    "secretsmanager service-quotas signin sns sqs ssm sso sts"
).split()

# Kebab words of the Rust that start with a verb and are not AWS's. A word belongs here only after
# reading the line that holds it.
NOT_AWS_WORDS = frozenset(
    [
        "release-49",  # A name of a release of the CLDR data, in agentspace-zone's table of zones.
        "run-refused",  # A cause word of the host's note.
        "set-up",  # What a provisioning run does to its host, in agentspace-sync's messages.
        "start-again",  # A word of a provisioning run's log, as the next two are.
        "start-failed",  # The cause word of a note of a machine that AWS could not start, too.
        "start-refused",
    ]
)


def strip_rust(text):
    """`text` twice, both as long as it: without comments, and also without the insides of strings
    and characters, so that a brace in either is never counted."""
    code = list(text)
    bare = list(text)

    def blank(out, start, end):
        for k in range(start, end):
            if out[k] != "\n":
                out[k] = " "

    i, n = 0, len(text)
    raw = re.compile(r'(?:b|c)?r(#*)"')
    char = re.compile(r"'(?:\\(?:u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'")
    while i < n:
        c = text[i]
        if text.startswith("//", i):
            end = text.find("\n", i)
            end = n if end < 0 else end
            blank(code, i, end)
            blank(bare, i, end)
            i = end
            continue
        if text.startswith("/*", i):
            depth, k = 1, i + 2
            while k < n and depth:
                if text.startswith("/*", k):
                    depth, k = depth + 1, k + 2
                elif text.startswith("*/", k):
                    depth, k = depth - 1, k + 2
                else:
                    k += 1
            blank(code, i, k)
            blank(bare, i, k)
            i = k
            continue
        if c in "rbc" and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
            found = raw.match(text, i)
            if found:
                close = '"' + found.group(1)
                end = text.find(close, found.end())
                end = n if end < 0 else end
                blank(bare, found.end(), end)
                i = end + len(close)
                continue
        if c == '"':
            k = i + 1
            while k < n and text[k] != '"':
                k += 2 if text[k] == "\\" else 1
            blank(bare, i + 1, k)
            i = k + 1
            continue
        if c == "'":
            found = char.match(text, i)
            if found:
                blank(bare, i + 1, found.end() - 1)
                i = found.end()
                continue
        i += 1
    return "".join(code), "".join(bare)


def matching(bare, at):
    """The index of the bracket that closes the one at `at`, or the end."""
    opening = bare[at]
    closing = {"{": "}", "(": ")", "[": "]"}[opening]
    depth = 0
    for k in range(at, len(bare)):
        if bare[k] == opening:
            depth += 1
        elif bare[k] == closing:
            depth -= 1
            if not depth:
                return k
    return len(bare) - 1


def split_top(code, bare, start, end):
    """`code[start:end]` split at the commas that no bracket holds."""
    parts, depth, last = [], 0, start
    for k in range(start, end):
        if bare[k] in "([{":
            depth += 1
        elif bare[k] in ")]}":
            depth -= 1
        elif bare[k] == "," and not depth:
            parts.append(code[last:k].strip())
            last = k + 1
    parts.append(code[last:end].strip())
    return [p for p in parts if p]


def drop_test_items(code, bare):
    """Both texts with every `#[cfg(test)]` item blanked, and the names of the modules such an item
    declares in another file."""
    code, bare = list(code), list(bare)
    modules = []
    text = "".join(bare)
    if re.search(r"#!\[cfg\(test\)\]", text):
        return " " * len(code), " " * len(bare), modules
    for found in re.finditer(r"#\[cfg\((?:test\b|all\([^\]]*\btest\b)[^\]]*\]", text):
        at = found.end()
        while True:
            more = re.compile(r"\s*#\[").match(text, at)
            if not more:
                break
            at = matching(text, more.end() - 1) + 1
        depth, end = 0, len(text) - 1
        for k in range(at, len(text)):
            if text[k] in "([":
                depth += 1
            elif text[k] in ")]":
                depth -= 1
            elif text[k] == ";" and not depth:
                declared = re.search(r"\bmod\s+(\w+)\s*$", text[at:k])
                if declared:
                    modules.append(declared.group(1))
                end = k
                break
            elif text[k] == "{" and not depth:
                end = matching(text, k)
                break
        for k in range(found.start(), end + 1):
            if code[k] != "\n":
                code[k] = " "
                bare[k] = " "
    return "".join(code), "".join(bare), modules


def rust_sources(root):
    """(relative path, code, bare) of every Rust file that is not test code."""
    files, test_paths = {}, set()
    for path in sorted(Path(root).glob("crates/*/src/**/*.rs")):
        inside = path.relative_to(root).parts[3:]
        if "tests" in inside[:-1] or inside[-1] == "tests.rs" or inside[-1].endswith("_tests.rs"):
            continue
        text = path.read_text(encoding="utf-8")
        code, bare, modules = drop_test_items(*strip_rust(text))
        home = path.parent if path.stem in ("lib", "main", "mod") else path.parent / path.stem
        for module in modules:
            test_paths.add(home / (module + ".rs"))
            test_paths.add(home / module)
        files[path] = (code, bare)
    for path, (code, bare) in files.items():
        if path in test_paths or any(p in test_paths for p in path.parents):
            continue
        yield path.relative_to(root).as_posix(), code, bare


def calls_of(code, bare, name):
    """The arguments of each call `name(...)` or `x.name(...)`, and not the definition's."""
    for found in re.finditer(r"\b" + name + r"\s*\(", bare):
        if re.search(r"\bfn\s+$", bare[: found.start()]):
            continue
        open_at = found.end() - 1
        yield found.start(), split_top(code, bare, open_at + 1, matching(bare, open_at))


def literal(text):
    found = re.fullmatch(r'"([^"\\]*)"', text or "")
    return found.group(1) if found else None


def waiter_of(args_text, code, before):
    """The waiter a `wait` call's arguments begin with, or None."""
    found = re.match(r'&?\s*\[\s*"([a-z0-9-]+)"', args_text or "")
    if found:
        return found.group(1)
    name = re.fullmatch(r"&?\s*(\w+)", args_text or "")
    if name:
        found = None
        for found in re.finditer(r"\blet\s+" + name.group(1) + r'\s*=\s*&?\[\s*"([a-z0-9-]+)"', code[:before]):  # noqa: B007  # The last one is read after the loop
            pass
        if found:
            return found.group(1)
    return None


# The functions and closures whose Call takes its operation from their own caller, each with the
# service it asks, or None where the caller gives that too and PAIR reads both. Each is looked for in
# every file, since its calls can be in another one than its Call. A Call that this does not cover is
# no failure: the net still reads its operation, by its word.
TAUGHT = {"boot_read": "ec2", "change": "ec2", "call": "cloudformation", "ask": None}

SEPARATOR = (
    r"(?:\.(?:into|to_string|to_owned|as_ref)\(\))?"
    r"(?:\s*,\s*|\s*\)\s*\.args?\(\s*)"
)
PAIR = re.compile(
    r'"('
    + "|".join(re.escape(s) for s in AWS_SERVICES)
    + r')"'
    + SEPARATOR
    + r'"([a-z][a-z0-9-]*)"(?:'
    + SEPARATOR
    + r'"([a-z][a-z0-9-]*)")?'
)


def line_of(text, at):
    return text.count("\n", 0, at) + 1


def is_operation(text):
    return bool(re.fullmatch(r"[a-z]+(?:-[a-z0-9]+)*", text or "")) and text.split("-")[0] in AWS_VERBS


def scan_taught_calls(name, code, bare, add, problems):
    """Rule (c): the operation is the first literal that a call of a taught function gives."""
    for helper, service in TAUGHT.items():
        for at, args in calls_of(code, bare, helper) if service else ():
            index = next((i for i, a in enumerate(args) if literal(a) is not None), None)
            operation = literal(args[index]) if index is not None else None
            if not is_operation(operation):
                continue
            if operation == "wait":
                assert index is not None
                waiter = waiter_of(args[index + 1] if len(args) > index + 1 else None, code, at)
                if not waiter:
                    problems.append("{}:{}: A wait whose waiter cannot be read".format(name, line_of(code, at)))
                    continue
                operation = "wait " + waiter
            add(service, operation, name)


def scan_call_blocks(name, code, bare, add, problems, untaught):
    """Rules (a) and (c): every `Call { ... }` of one file."""
    for found in re.finditer(r"\bCall\s*\{", bare):
        head = bare[: found.start()]
        if re.search(r"(\bstruct|\benum|\bimpl|\bfor|\blet|->)\s*$", head):
            continue
        open_at = found.end() - 1
        fields = {}
        for field in split_top(code, bare, open_at + 1, matching(bare, open_at)):
            key, colon, value = field.partition(":")
            key = key.strip()
            fields[key] = value.strip() if colon else key
        if "service" not in fields and "operation" not in fields:
            continue
        where = "{}:{}".format(name, line_of(code, found.start()))
        service = literal(fields.get("service"))
        operation = literal(fields.get("operation"))
        if service and operation:
            if operation == "wait":
                waiter = waiter_of(fields.get("args"), code, found.start())
                if waiter:
                    add(service, "wait " + waiter, name)
                else:
                    problems.append("{}: A wait whose waiter cannot be read".format(where))
            else:
                add(service, operation, name)
            continue
        const = None
        for const in re.finditer(  # noqa: B007  # The last one is read after the loop
            r"\bconst\s+" + re.escape(fields.get("operation", "")) + r'\s*:\s*&str\s*=\s*"([^"]+)"',
            code[: found.start()],
        ):
            pass
        holder = None
        for holder in re.finditer(r"\bfn\s+(\w+)|\blet\s+(\w+)\s*=\s*(?:move\s*)?\|", head):  # noqa: B007  # The last one is read after the loop
            pass
        if service and const:
            add(service, const.group(1), name)
        elif not holder or (holder.group(1) or holder.group(2)) not in TAUGHT:
            untaught.append(where)


def scan_source(root):
    """The kinds in the source under `root`, each with its files; what could not be read; the kebab
    words the net looks at, each with its files; and the Calls that the net alone reads."""
    kinds, problems, words, untaught = {}, [], {}, []

    def add(service, operation, name):
        kinds.setdefault(service + " " + operation, set()).add(name)

    for name, code, bare in rust_sources(root):
        scan_call_blocks(name, code, bare, add, problems, untaught)
        scan_taught_calls(name, code, bare, add, problems)
        for found in PAIR.finditer(code):
            service, operation, third = found.groups()
            if operation.split("-")[0] not in AWS_VERBS:
                continue
            if operation == "wait":
                # A `Call` or a helper gives the waiter elsewhere, and was read above.
                if third:
                    add(service, "wait " + third, name)
                continue
            add(service, operation, name)
        for found in re.finditer(r'"([a-z]+(?:-[a-z0-9]+)+)"', code):
            word = found.group(1)
            if word.split("-")[0] in AWS_VERBS:
                words.setdefault(word, set()).add(name)

    watcher = "scripts/watch-requests.ps1"
    path = Path(root) / watcher
    if path.is_file():
        text = re.sub(r"<#.*?#>", "", path.read_text(encoding="utf-8-sig"), flags=re.S)
        text = "\n".join(l for l in text.splitlines() if not l.lstrip().startswith("#"))
        sites = [m for m in re.finditer(r"\bInvoke-Aws\b", text) if not re.search(r"function\s+$", text[: m.start()])]
        for site in sites:
            found = re.compile(r"Invoke-Aws\s+@\(\s*'([a-z0-9-]+)'\s*,\s*'([a-z0-9-]+)'").match(text, site.start())
            if found:
                add(found.group(1), found.group(2), watcher)
            else:
                problems.append("{}: An Invoke-Aws call that cannot be read".format(watcher))
        if not sites:
            problems.append("{}: No Invoke-Aws call was found".format(watcher))
    else:
        problems.append("{}: The file is not there".format(watcher))

    asker = "box/system/agentspace-ask"
    path = Path(root) / asker
    if path.is_file():
        text = path.read_text(encoding="utf-8")
        actions = re.findall(r'\(\s*"Action"\s*,\s*"([A-Za-z]+)"\s*\)', text)
        for action in actions:
            add("sns", re.sub(r"(?<!^)(?=[A-Z])", "-", action).lower(), asker)
        if not actions or '"sns"' not in text:
            problems.append("{}: Its SNS request was not found".format(asker))
    else:
        problems.append("{}: The file is not there".format(asker))
    return kinds, problems, words, untaught


def source_problems(root, listed):
    """Every reason the source under `root` and the list's `listed` kinds do not agree."""
    kinds, problems, words, _ = scan_source(root)
    for kind in sorted(set(kinds) - set(listed)):
        problems.append(
            "The kind '{}' is made by {} and is not on the list; add it to scripts/live/"
            "aws-calls.json with its route and cases, and make aws-age-check.py call it".format(
                kind, ", ".join(sorted(kinds[kind]))
            )
        )
    known = {k.split(" ")[1] for k in listed} | {k.split(" ")[-1] for k in listed}
    known |= {k.split(" ", 1)[1] for k in kinds}
    known |= {k.split(" ")[-1] for k in kinds}
    for word in sorted(set(words) - known - NOT_AWS_WORDS):
        problems.append(
            "The word '{}' in {} looks like an AWS operation and is not on the list; add its kind "
            "to scripts/live/aws-calls.json, or, when it is not AWS's, to NOT_AWS_WORDS in "
            "scripts/test-aws-age-check.py".format(word, ", ".join(sorted(words[word])))
        )
    return problems


# What a reading by hand found in the whole source. A scanner that loses one of these reads as clean.
# They are held against all the files together, since a call MAY move to another file.
BY_HAND = (
    """
    cloudformation continue-update-rollback, cloudformation delete-stack, cloudformation deploy,
    cloudformation describe-stack-events, cloudformation describe-stacks, cloudformation list-stack-resources,
    cloudformation wait stack-delete-complete, ec2 attach-volume,
    ec2 create-snapshot, ec2 delete-snapshot,
    ec2 create-tags, ec2 create-volume, ec2 delete-tags, ec2 delete-volume, ec2 describe-availability-zones,
    ec2 describe-instance-type-offerings, ec2 describe-instances, ec2 describe-snapshots, ec2 describe-volume-status,
    ec2 describe-volumes,
    ec2 detach-volume, ec2 modify-instance-attribute, ec2 modify-volume, ec2 start-instances, ec2 stop-instances,
    ec2 wait instance-stopped, sns publish, sqs delete-message, sqs get-queue-url,
    sqs receive-message, ssm describe-instance-information, ssm get-command-invocation,
    ssm get-parameter, ssm send-command, ssm start-session, sts get-caller-identity
""".replace("\n    ", " ")
    .strip()
    .split(", ")
)

# ---------------------------------------------------------------------------------------------
# The list, as the pins give it
# ---------------------------------------------------------------------------------------------

STACKS, RUN_ROUTE, SIGN_IN, SETTINGS = (
    "agentspace-stacks",
    "agentspace-run-command",
    "sign-in",
    "settings",
)

PINNED = {
    "cloudformation continue-update-rollback": (
        STACKS,
        ["asked of a stack that is not stuck, since this check cannot make a stuck one"],
    ),
    "cloudformation delete-stack": (STACKS, ["a host's stack", "the requests stack", "a network's stack"]),
    "cloudformation deploy": (
        STACKS,
        [
            "a network's stack made",
            "a network's stack changed",
            "a host's stack made",
            "a host's stack changed, its role and its type",
            "the requests stack made",
        ],
    ),
    "cloudformation describe-stack-events": (SIGN_IN, ["a host's stack"]),
    "cloudformation describe-stacks": (SIGN_IN, ["a host's stack"]),
    "cloudformation list-stack-resources": (SIGN_IN, ["a host's stack"]),
    "cloudformation wait stack-delete-complete": (SIGN_IN, ["a network's stack"]),
    "configure get": (SETTINGS, ["a role and a region read"]),
    "signin list-sessions": (SIGN_IN, 1),
    "sns publish": (SIGN_IN, 1),
    "ssm send-command": (RUN_ROUTE, 1),
    "sts assume-role": (SIGN_IN, 1),
    "sts get-caller-identity": (SIGN_IN, 1),
}
for _op in (  # noqa: SIM905  # A block of words is easier to read than a list of them
    "create-snapshot delete-snapshot "
    "attach-volume create-tags create-volume delete-tags delete-volume describe-availability-zones "
    "describe-instance-type-offerings describe-instances describe-snapshots describe-volume-status describe-volumes detach-volume "
    "describe-volumes-modifications modify-instance-attribute modify-volume start-instances stop-instances"
).split():
    PINNED["ec2 " + _op] = (SIGN_IN, 1)
PINNED["ec2 create-volume"] = (SIGN_IN, 2)
PINNED["ec2 wait instance-stopped"] = (SIGN_IN, 1)
for _op in (  # noqa: SIM905  # A block of words is easier to read than a list of them
    "create-role delete-role delete-role-policy detach-role-policy get-role get-role-policy "
    "list-attached-role-policies list-role-policies put-role-policy update-assume-role-policy "
    "update-role"
).split():
    PINNED["iam " + _op] = (SIGN_IN, 1)
for _op in ("delete-message", "get-queue-url", "receive-message"):
    PINNED["sqs " + _op] = (SIGN_IN, 1)
for _op in ("describe-instance-information", "get-command-invocation", "get-parameter", "start-session"):
    PINNED["ssm " + _op] = (SIGN_IN, 1)


def load_list(path=CALLS):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def listed_cases():
    """(kind, case, route) of every line the check MUST print."""
    return [(c["kind"], case, c["route"]) for c in load_list()["calls"] for case in c["cases"]]


# ---------------------------------------------------------------------------------------------
# The stand-in for the AWS CLI
# ---------------------------------------------------------------------------------------------

# Made-up values, assembled so that no scan takes one for real.
ACCOUNT = "1234" + "5678" + "9012"
AKID_STEM = "EXAMPLE" + "SESS"
SECRET_STEM = "SESSION" + "SECRETVALUE"
TOKEN_STEM = "SESSION" + "TOKENVALUE"
SESSION_MARKS = (AKID_STEM, SECRET_STEM, TOKEN_STEM)
SESSION_VARS = ("AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY", "AWS_SESSION_TOKEN")
# What the AWS CLI would mix into a session.
MIXED_VARS = ("AWS_SECURITY_TOKEN", "AWS_CREDENTIAL_EXPIRATION", "AWS_ACCOUNT_ID")
SIGNED_IN = "signed-in"
REQUESTS = "agentspace-requests.fifo"
ROLE_WORDS = "agentspace's check of its AWS calls, in "
SIGN_IN_REGION = "us-west-2"
IMAGE_PARAMETER = "/aws/service/canonical/ubuntu/server-minimal/26.04/stable/current/arm64/hvm/ebs-gp3/ami-id"


def role_arn(name):
    return "arn:" + "aws:iam::" + ACCOUNT + ":role/" + name


def session_values(number):
    return {
        "AWS_ACCESS_KEY_ID": "ASIA" + AKID_STEM + "%05d" % number,
        "AWS_SECRET_ACCESS_KEY": "wJalr/" + SECRET_STEM + "%03d" % number,
        "AWS_SESSION_TOKEN": "IQoJb3Jp//" + TOKEN_STEM + "%03d" % number + "+wEaCXVz=",
    }


def resource_id(prefix, number):
    return prefix + "-0" + "%016x" % (0xABCDEF000000 + number)


# What the account holds of others. The stand-in refuses each call that names one of these, and no
# output MAY.
LIVE_NETWORK = "agentspace-network"
SOMEBODYS = "somebodys-payroll"
LIVE = (LIVE_NETWORK, SOMEBODYS, resource_id("vpc", 9001), resource_id("subnet", 9002), resource_id("vol", 9003))


def names_live(argument):
    """Which of them an argument names. A network's stack carries the live one's project tag, as the
    product gives it, and that names no thing."""
    return [n for n in LIVE if n in argument and argument != "project=" + LIVE_NETWORK]


def live_things():
    def stack(name, outputs):
        return {
            "region": "us-east-1",
            "id": "arn:" + "aws:cloudformation:us-east-1:" + ACCOUNT + ":stack/" + name + "/9",
            "status": "CREATE_COMPLETE",
            "next": [],
            "events": [],
            "outputs": outputs,
            "parameters": {},
            "types": [],
            "text": "",
        }

    return {
        "stacks": {
            LIVE_NETWORK: stack(LIVE_NETWORK, {"VpcId": LIVE[2], "Subnet1": LIVE[3]}),
            SOMEBODYS: stack(SOMEBODYS, {}),
        },
        "roles": {SOMEBODYS: a_role()},
        "snapshots": {},
        "volumes": {LIVE[4]: a_volume(SOMEBODYS + "-disk", SOMEBODYS)},
    }


# CloudFormation's name of a host's role: its stack's, the role's name in the template, a random end.
HOST_ROLE_END = "-Role-1A2B3C4D5E6F"


def a_role(**more) -> dict[str, Any]:
    return dict({"trust": {}, "policies": {}, "attached": [], "description": ""}, **more)


def a_volume(name, project, **more) -> dict[str, Any]:
    return dict(
        {
            "size": 8,
            "iops": 3000,
            "throughput": 125,
            "type": "gp3",
            "zone": "us-east-1b",
            "region": "us-east-1",
            "tags": {"Name": name, "agentspace-project": project},
            "attachment": None,
            "state": "available",
            "next": [],
        },
        **more,
    )


def iso(seconds):
    return time.strftime("%Y-%m-%dT%H:%M:%S+00:00", time.gmtime(seconds))


def read_json(path, default) -> Any:  # Any: a JSON document
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except FileNotFoundError:
        return default


def write_json(path, value):
    temporary = Path(str(path) + ".new")
    temporary.write_text(json.dumps(value, indent=1), encoding="utf-8")
    for attempt in range(50):
        try:
            os.replace(temporary, path)
            return
        except PermissionError:
            # Windows refuses a replace while a test has the file open.
            if attempt == 49:
                raise
            time.sleep(0.02)


def new_state() -> dict[str, Any]:
    return dict(
        {
            "serial": 0,
            "sessions": 0,
            "instances": {},
            "queues": {},
            "topics": [],
            "commands": {},
            "matched": {},
            "sign_ins": None,
            "foreign_policy": False,
            # A new queue's policy does not hold yet, so what SNS brings it is dropped, this often.
            "denied": 1,
            "seen": [],
        },
        **live_things(),
    )


class Refusal(Exception):
    def __init__(self, text, status=254):
        Exception.__init__(self, text)
        self.text, self.status = text, status


def camel(operation):
    return "".join(w.capitalize() for w in operation.split("-"))


def aws_error(code, operation, message, status=254):
    return Refusal(
        "An error occurred ({}) when calling the {} operation: {}".format(code, camel(operation), message),
        status,
    )


def usage(message):
    return Refusal("usage: aws <command> <subcommand>\naws: error: " + message, 252)


# For each call: the options it needs, the ones it may have, and whether it takes `--output json`.
# A value of "0" is a switch, "1" one value, "+" one or more.
def spec(needs="", may="", output=True):
    def read(text):
        return {w.split(":")[0]: w.split(":")[1] for w in text.split()}

    return read(needs), read(may), output


SPECS = {
    "sts get-caller-identity": spec(),
    "sts assume-role": spec("role-arn:1 role-session-name:1 duration-seconds:1"),
    "signin list-sessions": spec(),
    "sqs get-queue-url": spec("queue-name:1"),
    "sqs receive-message": spec(
        "queue-url:1",
        "max-number-of-messages:1 wait-time-seconds:1 visibility-timeout:1 "
        "message-system-attribute-names:+ attribute-names:+",
    ),
    "sqs delete-message": spec("queue-url:1 receipt-handle:1"),
    "sns list-topics": spec(),
    "sns publish": spec("topic-arn:1 message:1 message-group-id:1 message-deduplication-id:1"),
    "cloudformation deploy": spec(
        "stack-name:1 template-file:1",
        "capabilities:+ no-fail-on-empty-changeset:0 tags:+ parameter-overrides:+",
        output=False,
    ),
    "cloudformation describe-stacks": spec("", "stack-name:1"),
    "cloudformation list-stack-resources": spec("stack-name:1"),
    "cloudformation describe-stack-events": spec(
        "stack-name:1", "max-items:1 cli-connect-timeout:1 cli-read-timeout:1"
    ),
    "cloudformation continue-update-rollback": spec("stack-name:1"),
    "cloudformation delete-stack": spec("stack-name:1"),
    "cloudformation wait": spec("stack-name:1"),
    "ec2 describe-availability-zones": spec("", "filters:+"),
    "ec2 describe-instance-type-offerings": spec("location-type:1 filters:+"),
    "ec2 describe-instances": spec("", "instance-ids:+ filters:+"),
    "ec2 describe-volume-status": spec("volume-ids:+"),
    "ec2 describe-volumes": spec("", "volume-ids:+ filters:+"),
    "ec2 describe-volumes-modifications": spec("filters:+"),
    "ec2 create-tags": spec("resources:+ tags:+"),
    "ec2 delete-tags": spec("resources:+ tags:+"),
    "ec2 create-snapshot": spec("volume-id:1 tag-specifications:+"),
    "ec2 describe-snapshots": spec("owner-ids:1 filters:+"),
    "ec2 delete-snapshot": spec("snapshot-id:1"),
    "ec2 create-volume": spec(
        "availability-zone:1 volume-type:1 size:1 iops:1 throughput:1 encrypted:0 tag-specifications:+", "snapshot-id:1"
    ),
    "ec2 attach-volume": spec("volume-id:1 instance-id:1 device:1"),
    "ec2 modify-instance-attribute": spec("instance-id:1 instance-type:1"),
    "ec2 modify-volume": spec("volume-id:1 size:1", "iops:1 throughput:1 volume-type:1"),
    "ec2 detach-volume": spec("volume-id:1", "instance-id:1 device:1"),
    "ec2 delete-volume": spec("volume-id:1"),
    "ec2 start-instances": spec("instance-ids:+"),
    "ec2 stop-instances": spec("instance-ids:+"),
    "ec2 wait": spec("instance-ids:+", output=False),
    "ssm get-parameter": spec("name:1"),
    "ssm describe-instance-information": spec("filters:+"),
    "ssm send-command": spec("instance-ids:+ document-name:1 parameters:+", "comment:1 timeout-seconds:1"),
    "ssm get-command-invocation": spec("command-id:1 instance-id:1"),
    "ssm start-session": spec("target:1 document-name:1 parameters:+", output=False),
    "iam create-role": spec("role-name:1 assume-role-policy-document:1", "description:1 tags:+"),
    "iam get-role": spec("role-name:1"),
    "iam put-role-policy": spec("role-name:1 policy-name:1 policy-document:1"),
    "iam get-role-policy": spec("role-name:1 policy-name:1"),
    "iam list-role-policies": spec("role-name:1"),
    "iam delete-role-policy": spec("role-name:1 policy-name:1"),
    "iam update-assume-role-policy": spec("role-name:1 policy-document:1"),
    "iam delete-role": spec("role-name:1"),
    "iam list-roles": spec(),
    "iam update-role": spec("role-name:1 description:1"),
    "iam attach-role-policy": spec("role-name:1 policy-arn:1"),
    "iam list-attached-role-policies": spec("role-name:1"),
    "iam detach-role-policy": spec("role-name:1 policy-arn:1"),
}


def parse_call(argv):
    """(kind, region, profile, options, waiter), or a usage refusal. The order is the pins'."""
    if len(argv) < 2:
        raise usage("too few arguments")
    service, operation = argv[0], argv[1]
    if service == "configure":
        rest = argv[3:]
        if operation != "get" or len(argv) < 3 or argv[2].startswith("-"):
            raise usage("only configure get <name>")
        if rest and (len(rest) != 2 or rest[0] != "--profile"):
            raise usage("unknown argument of configure get")
        return "configure get", None, rest[1] if rest else None, {"name": [argv[2]]}, None
    key = service + " " + operation
    if key not in SPECS:
        raise usage("argument operation: invalid choice")
    needs, may, output = SPECS[key]
    rest = argv[2:]
    if len(rest) < 2 or rest[0] != "--region":
        raise usage("--region MUST follow the operation")
    region, rest = rest[1], rest[2:]
    if key == "cloudformation wait":
        output = True
    if output:
        if rest[:2] != ["--output", "json"]:
            raise usage("--output json MUST follow the region")
        rest = rest[2:]
    profile = None
    if rest[:1] == ["--profile"]:
        if key != "ssm send-command" or rest[1:2] != ["agentspace-run-command"]:
            raise usage("--profile is not for this call")
        profile, rest = rest[1], rest[2:]
    waiter = None
    if operation == "wait":
        if not rest:
            raise usage("no waiter")
        waiter, rest = rest[0], rest[1:]
        allowed = {
            "ec2": ["instance-stopped"],
            "cloudformation": [
                "stack-create-complete",
                "stack-update-complete",
                "stack-delete-complete",
                "stack-rollback-complete",
            ],
        }[service]
        if waiter not in allowed:
            raise usage("invalid waiter")
    options, at = {}, 0
    while at < len(rest):
        word = rest[at]
        if not word.startswith("--"):
            raise usage("unknown argument")
        name, equals, value = word[2:].partition("=")
        at += 1
        values = [value] if equals else []
        kind = needs.get(name) or may.get(name)
        if kind is None:
            raise usage("unknown option --" + name)
        if name in options:
            raise usage("--" + name + " is given twice")
        if kind != "0" and not equals:
            while at < len(rest) and not rest[at].startswith("--"):
                values.append(rest[at])
                at += 1
                if kind == "1":
                    break
        if kind != "0" and not values:
            raise usage("--" + name + " expects a value")
        options[name] = values
    for name in needs:
        if name not in options:
            raise usage("the following arguments are required: --" + name)
    return (key + " " + waiter if waiter else key), region, profile, options, waiter


def settings_values(env, profile):
    """The settings file's values of one profile, as `aws configure get` reads them, or None."""
    path = env.get("AWS_CONFIG_FILE")
    values, current, there = {}, None, False
    try:
        lines = Path(path).read_text(encoding="utf-8").splitlines()
    except OSError, TypeError:
        return values
    wanted = "default" if profile in (None, "default") else "profile " + profile
    for line in lines:
        header = re.match(r"^\[(.*)\]", line)
        if header:
            current = header.group(1).strip()
            there = there or current == wanted
        elif current == wanted and "=" in line:
            key, _, value = line.partition("=")
            values[key.strip()] = value.strip()
    return values if there else None


def template_shape(path):
    """A template's text, its resource types, and each parameter with whether it has a default."""
    try:
        text = Path(path).read_text(encoding="utf-8")
    except OSError:
        raise Refusal("Invalid template path", 255) from None
    types = set(re.findall(r"AWS::[A-Za-z0-9]+::[A-Za-z0-9]+", text))
    parameters = {}
    if text.lstrip().startswith("{"):
        for name, body in json.loads(text).get("Parameters", {}).items():
            parameters[name] = "Default" in body
    else:
        inside, name = False, None
        for line in text.splitlines():
            if re.match(r"^\S", line):
                inside = line.startswith("Parameters:")
                continue
            found = re.match(r"^  (\w+):\s*$", line)
            if inside and found:
                name = found.group(1)
                parameters[name] = False
            elif inside and name and re.match(r"^    Default:", line):
                parameters[name] = True
    return text, types, parameters


class StandIn:
    def __init__(self, folder, argv, env):
        self.folder, self.argv, self.env = Path(folder), argv, env
        self.id = secrets.token_hex(8)
        self.state: dict[str, Any] = read_json(self.folder / "state.json", None) or new_state()
        self.faults: list[dict[str, Any]] = read_json(self.folder / "faults.json", [])

    def save(self):
        write_json(self.folder / "state.json", self.state)

    def log(self, entry):
        with open(self.folder / "log.jsonl", "a", encoding="utf-8") as out:
            out.write(json.dumps(entry) + "\n")

    def serial(self):
        self.state["serial"] += 1
        return self.state["serial"]

    def session(self):
        """(the names of the session variables set, the number of the session they are)."""
        names = [n for n in SESSION_VARS if self.env.get(n)]
        if not names:
            return names, None
        for number in range(1, self.state["sessions"] + 1):
            if all(self.env.get(n) == v for n, v in session_values(number).items()):
                return names, number
        return names, "unknown"

    # One call, from its arguments to its exit code.
    def run(self):
        names, session = self.session()
        entry = {
            "phase": "start",
            "id": self.id,
            "args": self.argv,
            "vars": names,
            "session": session,
            "mixed": [n for n in MIXED_VARS if n in self.env],
        }
        if not WINDOWS:
            entry["pgrp"] = os.getpgrp()
        try:
            kind, region, profile, options, _waiter = parse_call(self.argv)
        except Refusal as refusal:
            entry["kind"] = None
            self.log(entry)
            sys.stderr.write(refusal.text + "\n")
            return refusal.status
        stack = options.get("stack-name", [""])[0]
        entry.update(kind=kind, region=region, stack=stack)
        self.region = region
        if kind == "cloudformation deploy":
            template = Path(options["template-file"][0])
            text = template.read_text(encoding="utf-8") if template.is_file() else ""
            entry["requests_policy"] = "PolicyName: agentspace-requests" in text
            entry["tags"] = options.get("tags", [])
            entry["template_projects"] = sorted(set(re.findall(r"\{ Key: project, Value: ([^}]*?) \}", text)))
        self.log(entry)
        status = 0
        try:
            if any(names_live(argument) for argument in self.argv):
                raise aws_error("LiveThing", "call", "That is not the check's.")
            if session == "unknown" or (names and len(names) != 3):
                raise aws_error("InvalidClientTokenId", "call", "The token is invalid.")
            fault = self.fault(kind, stack, session)
            out = self.do(kind, region, profile, options, fault)
            self.save()
            if out is not None:
                print(out if isinstance(out, str) else json.dumps(out, indent=4), flush=True)
        except Refusal as refusal:
            self.save()
            sys.stderr.write("\n" + refusal.text + "\n")
            status = refusal.status
        self.log({"phase": "end", "id": self.id, "kind": kind, "status": status})
        return status

    def fault(self, kind, stack, session):
        for index, rule in enumerate(self.faults):
            if rule["kind"] != kind:
                continue
            if "stack" in rule and not stack.endswith(rule["stack"]):
                continue
            if "session" in rule and rule["session"] != (session is not None):
                continue
            count = self.state["matched"].get(str(index), 0) + 1
            self.state["matched"][str(index)] = count
            if count < rule.get("first", 1) or count > rule.get("last", 10**9):
                continue
            return rule
        return None

    def fill(self, text, stack):
        run = ""
        for argument in self.argv:
            found = re.search(r"agentspace-check-(\d{8}[a-z]{2})", argument)
            if found:
                run = found.group(1)
        return text.replace("{stack}", stack).replace("{run}", run)

    def hang(self, kind, seconds, mark):
        """Say where the call is, then stay there, unless the test says to end."""
        self.save()
        (self.folder / ("mark-" + mark)).write_text(self.id, encoding="utf-8")
        stay(self.folder, seconds)
        self.state = read_json(self.folder / "state.json", self.state)

    def do(self, kind, region, profile, options, fault):
        one = {k: v[0] for k, v in options.items() if v}
        stack = one.get("stack-name", "")
        action = fault.get("do") if fault else None
        if action == "error":
            operation = kind.split(" ")[1]
            message = self.fill(fault["message"], stack)
            if fault.get("code"):
                raise aws_error(fault["code"], operation, message, fault.get("exit", 254))
            raise Refusal(message, fault.get("exit", 255))
        if action == "answer":
            return fault["value"]
        if action == "hang" and kind != "cloudformation deploy":
            self.hang(kind, fault.get("seconds", 60), fault.get("mark", "hang"))
        if action == "slow":
            self.hang(kind, fault.get("seconds", 2), fault.get("mark", "slow"))
        service, operation = kind.split(" ")[:2]
        handler = getattr(self, "do_" + service + "_" + operation.replace("-", "_"))
        if service == "cloudformation" and operation == "deploy":
            return handler(region, one, options, fault)
        if operation == "wait":
            return handler(region, one, options, fault, kind.split(" ")[2])
        return (
            handler(region, one, options, fault)
            if service == "cloudformation"
            else handler(region, one, options, profile)
            if service in ("configure", "ssm")
            else handler(region, one, options)
        )

    # Settings, sts and signin.
    def do_configure_get(self, region, one, options, profile):
        values = settings_values(
            self.env, profile or self.env.get("AWS_PROFILE") or self.env.get("AWS_DEFAULT_PROFILE")
        )
        if values is None:
            raise Refusal("The config profile ({}) could not be found".format(profile), 255)
        value = values.get(one["name"])
        if value is None:
            raise Refusal("", 1)
        return value

    def do_sts_get_caller_identity(self, region, one, options):
        return {
            "UserId": "AIDA" + "EXAMPLEUSERID",
            "Account": ACCOUNT,
            "Arn": "arn:" + "aws:iam::" + ACCOUNT + ":user/exampleoperator",
        }

    def do_sts_assume_role(self, region, one, options):
        if one["role-arn"] != role_arn("agentspace-stacks") or (one["role-session-name"], one["duration-seconds"]) != (
            "agentspace",
            "3600",
        ):
            raise aws_error("AccessDenied", "assume-role", "Not the role of the pins.")
        self.state["sessions"] += 1
        values = session_values(self.state["sessions"])
        return {
            "Credentials": {
                "AccessKeyId": values["AWS_ACCESS_KEY_ID"],
                "SecretAccessKey": values["AWS_SECRET_ACCESS_KEY"],
                "SessionToken": values["AWS_SESSION_TOKEN"],
                "Expiration": iso(time.time() + 3600),
            },
            "AssumedRoleUser": {"AssumedRoleId": "AROAEXAMPLE:agentspace", "Arn": role_arn("x")},
        }

    def do_signin_list_sessions(self, region, one, options):
        items = self.state["sign_ins"] if region == SIGN_IN_REGION else []
        return {"items": items}

    # sqs and sns. A queue and a topic are kept as `<region>/<name>`.
    def queue_url(self, name, region):
        return "https://sqs.{}.amazonaws.com/{}/{}".format(region, ACCOUNT, name)

    def topic_arn(self, name, region):
        return "arn:" + "aws:sns:{}:{}:{}".format(region, ACCOUNT, name)

    def queue_by_url(self, url, operation):
        assert self.region
        name = self.region + "/" + url.rsplit("/", 1)[-1]
        if name not in self.state["queues"]:
            raise aws_error(
                "AWS.SimpleQueueService.NonExistentQueue",
                operation,
                "The specified queue does not exist.",
            )
        return self.state["queues"][name]

    def do_sqs_get_queue_url(self, region, one, options):
        url = self.queue_url(one["queue-name"], region)
        self.queue_by_url(url, "get-queue-url")
        return {"QueueUrl": url}

    def do_sns_list_topics(self, region, one, options):
        here = [t.split("/") for t in self.state["topics"]]
        return {"Topics": [{"TopicArn": self.topic_arn(t, r)} for r, t in here if r == region]}

    def do_sns_publish(self, region, one, options):
        name = region + "/" + one["topic-arn"].rsplit(":", 1)[-1]
        if name not in self.state["topics"]:
            raise aws_error("NotFound", "publish", "Topic does not exist")
        # One seen before is answered as any other, and brought to nobody.
        new = one["message-deduplication-id"] not in self.state["seen"]
        self.state["seen"].append(one["message-deduplication-id"])
        dropped = new and self.state["denied"] > 0
        self.state["denied"] -= dropped
        for to in [self.state["queues"][name]] if new and not dropped else []:
            number = self.serial()
            to["messages"].append(
                {"MessageId": "m%d" % number, "ReceiptHandle": "r%d" % number, "Body": one["message"]}
            )
        return {"MessageId": "m%d" % self.serial(), "SequenceNumber": "1"}

    def do_sqs_receive_message(self, region, one, options):
        queue = self.queue_by_url(one["queue-url"], "receive-message")
        queue["reads"] = queue.get("reads", 0) + 1
        # The first read comes before the delivery, as a real one can.
        if queue["reads"] < 2 or not queue["messages"]:
            return ""
        return {"Messages": queue["messages"][:1]}

    def do_sqs_delete_message(self, region, one, options):
        queue = self.queue_by_url(one["queue-url"], "delete-message")
        kept = [m for m in queue["messages"] if m["ReceiptHandle"] != one["receipt-handle"]]
        if len(kept) == len(queue["messages"]):
            raise aws_error("ReceiptHandleIsInvalid", "delete-message", "The handle is not valid.")
        queue["messages"] = kept

    # CloudFormation.
    def find_stack(self, name):
        for key, stack in self.state["stacks"].items():
            if name in (key, stack["id"]) and stack["region"] == self.region:
                return key, stack
        return None, None

    def step(self, thing, key="status"):
        """A read moves a thing one state on."""
        if thing.get("next"):
            thing[key] = thing["next"].pop(0)

    def settle_stack(self, name):
        stack = self.state["stacks"].get(name)
        if stack and stack["status"] == "GONE":
            self.remove_stack(name)

    def remove_stack(self, name):
        stack = self.state["stacks"].pop(name)
        self.state["roles"].pop(name + HOST_ROLE_END, None)
        if stack.get("instance"):
            instance = self.state["instances"][stack["instance"]]
            instance.update(state="terminated", next=[])
            for volume in self.state["volumes"].values():
                if volume.get("attachment") and volume["attachment"]["instance"] == stack["instance"]:
                    volume.update(attachment=None, state="available", next=[])
        if "AWS::SQS::Queue" in stack["types"]:
            name = stack["region"] + "/" + REQUESTS
            self.state["queues"].pop(name, None)
            self.state["topics"] = [t for t in self.state["topics"] if t != name]

    def event(self, name, stack, status, reason=None, logical=None):
        number = self.serial()
        event = {
            "StackId": stack["id"],
            "EventId": "e%d" % number,
            "StackName": name,
            "LogicalResourceId": logical or name,
            "PhysicalResourceId": logical or stack["id"],
            "ResourceType": "AWS::CloudFormation::Stack" if not logical else "AWS::SNS::Topic",
            "Timestamp": iso(time.time()),
            "ResourceStatus": status,
        }
        if reason:
            event["ResourceStatusReason"] = reason
        stack["events"].insert(0, event)

    def do_cloudformation_deploy(self, region, one, options, fault):
        name = one["stack-name"]
        text, types, declared = template_shape(one["template-file"])
        given = dict(p.partition("=")[::2] for p in options.get("parameter-overrides", []))
        stack = self.find_stack(name)[1]
        creating = stack is None
        action = fault.get("do") if fault else None
        if stack and (stack["status"] == "ROLLBACK_COMPLETE" or "IN_PROGRESS" in stack["status"]):
            raise aws_error(
                "ValidationError",
                "create-change-set",
                "Stack is in {} state and can not be updated.".format(stack["status"]),
            )
        if any(t.startswith("AWS::IAM::") for t in types) and not options.get("capabilities"):
            raise aws_error(
                "InsufficientCapabilitiesException",
                "create-change-set",
                "Requires capabilities : [CAPABILITY_IAM]",
            )
        unknown = sorted(set(given) - set(declared))
        if unknown:
            raise aws_error(
                "ValidationError",
                "create-change-set",
                "Parameters: {} do not exist in the template".format(unknown),
            )
        values = dict((stack or {}).get("parameters", {}))
        values.update(given)
        missing = sorted(p for p, has in declared.items() if not has and p not in values)
        if missing:
            raise aws_error(
                "ValidationError",
                "create-change-set",
                "Parameters: {} must have values".format(missing),
            )
        if not creating and stack["text"] == text and stack["parameters"] == values:
            if "no-fail-on-empty-changeset" in options:
                return "No changes to deploy. Stack {} is up to date".format(name)
            raise Refusal("No changes to deploy. Stack is up to date", 255)
        if creating:
            stack = {
                "id": "arn:"
                + "aws:cloudformation:{}:{}:stack/{}/{}".format(region, ACCOUNT, name, "%08d" % self.serial()),
                "events": [],
                "outputs": {},
                "parameters": {},
                "types": [],
                "text": "",
                "region": region,
            }
            self.state["stacks"][name] = stack
        verb = "CREATE" if creating else "UPDATE"
        stack.update(status=verb + "_IN_PROGRESS", next=[])
        self.event(name, stack, verb + "_IN_PROGRESS", "User Initiated")
        failure = None
        if action == "deploy_fail":
            failure = self.fill(fault["message"], name)
        elif "AWS::EC2::Instance" in types:
            failure = self.check_host(stack, values, creating)
        if failure:
            self.event(name, stack, verb + "_FAILED", failure, "Resource")
            self.event(name, stack, verb + "_FAILED", "Resource creation cancelled", "Other")
            ending = "ROLLBACK_COMPLETE" if creating else "UPDATE_ROLLBACK_COMPLETE"
            stack.update(status=ending, types=sorted(types))
            self.event(name, stack, ending)
            raise Refusal(
                "Failed to create/update the stack. Run the following command\n"
                "to fetch the list of events leading up to the failure\n"
                "aws cloudformation describe-stack-events --stack-name " + name,
                255,
            )
        stack.update(parameters=values, types=sorted(types), text=text)
        self.make_resources(name, stack, types, values)
        if action == "hang":
            # The operation goes on in AWS whatever becomes of the CLI.
            stack["next"] = [verb + "_IN_PROGRESS"] * 2 + [verb + "_COMPLETE"]
            self.hang("cloudformation deploy", fault.get("seconds", 60), fault.get("mark", "hang"))
            return None
        stack["status"] = verb + "_COMPLETE"
        self.event(name, stack, verb + "_COMPLETE")
        return "Waiting for changeset to be created..\nSuccessfully created/updated stack - " + name

    def check_host(self, stack, values, creating):
        if not creating:
            return None
        subnets = {}
        for other in self.state["stacks"].values():
            if other["outputs"].get("VpcId") == values["VpcId"]:
                for key, value in other["outputs"].items():
                    if key.startswith("Subnet"):
                        subnets[value] = other["outputs"]["Zone" + key[6:]]
        if values["SubnetId"] not in subnets:
            return "The subnet ID does not exist in that VPC"
        if values["ImageId"] != resource_id("ami", 7):
            return "The image id does not exist"
        stack["zone"] = subnets[values["SubnetId"]]
        return None

    def make_resources(self, name, stack, types, values):
        if "AWS::IAM::Role" in types:
            self.state["roles"][name + HOST_ROLE_END] = a_role(policies={"agentspace": {}})
        if "AWS::EC2::VPC" in types:
            outputs = stack["outputs"]
            outputs.setdefault("VpcId", resource_id("vpc", self.serial()))
            for slot in range(1, 7):
                zone = values.get("Zone%d" % slot)
                if zone and "Subnet%d" % slot not in outputs:
                    outputs["Zone%d" % slot] = zone
                    outputs["Subnet%d" % slot] = resource_id("subnet", self.serial())
        if "AWS::EC2::Instance" in types:
            kind = values.get("InstanceType", "m9g.xlarge")
            if stack.get("instance"):
                self.state["instances"][stack["instance"]]["type"] = kind
            else:
                number = self.serial()
                instance = resource_id("i", number)
                stack["instance"] = instance
                stack["outputs"]["InstanceId"] = instance
                self.state["instances"][instance] = {
                    "state": "running",
                    "next": [],
                    "type": kind,
                    "zone": stack["zone"],
                    "root": resource_id("vol", number),
                    "ping": 0,
                    "region": stack["region"],
                    "tags": {"project": values.get("HostName", "")},
                }
        if "AWS::SQS::Queue" in types:
            self.state["queues"].setdefault(stack["region"] + "/" + REQUESTS, {"messages": []})
        if "AWS::SNS::Topic" in types and "AWS::SQS::Queue" in types:
            if stack["region"] + "/" + REQUESTS not in self.state["topics"]:
                self.state["topics"].append(stack["region"] + "/" + REQUESTS)

    def describe_one(self, name, stack):
        return {
            "StackId": stack["id"],
            "StackName": name,
            "StackStatus": stack["status"],
            "Outputs": [{"OutputKey": k, "OutputValue": v} for k, v in stack["outputs"].items()],
            "Parameters": [{"ParameterKey": k, "ParameterValue": v} for k, v in stack["parameters"].items()],
        }

    def no_stack(self, operation, name):
        return aws_error("ValidationError", operation, "Stack with id {} does not exist".format(name))

    def do_cloudformation_describe_stacks(self, region, one, options, fault):
        if "stack-name" not in one:
            return {
                "Stacks": [
                    self.describe_one(name, stack)
                    for name, stack in self.state["stacks"].items()
                    if stack["region"] == region
                ]
            }
        name, stack = self.find_stack(one["stack-name"])
        if stack:
            self.step(stack)
            self.settle_stack(name)
            name, stack = self.find_stack(one["stack-name"])
        if not stack:
            raise self.no_stack("describe-stacks", one["stack-name"])
        return {"Stacks": [self.describe_one(name, stack)]}

    def do_cloudformation_describe_stack_events(self, region, one, options, fault):
        _name, stack = self.find_stack(one["stack-name"])
        if not stack:
            raise self.no_stack("describe-stack-events", one["stack-name"])
        return {"StackEvents": stack["events"]}

    def do_cloudformation_list_stack_resources(self, region, one, options, fault):
        _name, stack = self.find_stack(one["stack-name"])
        if not stack:
            raise self.no_stack("list-stack-resources", one["stack-name"])
        return {"StackResourceSummaries": [{"ResourceStatus": "CREATE_COMPLETE"}]}

    def do_cloudformation_continue_update_rollback(self, region, one, options, fault):
        name, stack = self.find_stack(one["stack-name"])
        if not stack:
            raise self.no_stack("continue-update-rollback", one["stack-name"])
        if fault and fault.get("do") == "taken":
            return
        raise aws_error(
            "ValidationError",
            "continue-update-rollback",
            "Stack {} is in {} state and cannot continue a rollback".format(name, stack["status"]),
        )

    def do_cloudformation_delete_stack(self, region, one, options, fault):
        name, stack = self.find_stack(one["stack-name"])
        if not stack:
            return
        if stack["status"].startswith("UPDATE") and "IN_PROGRESS" in stack["status"]:
            raise aws_error(
                "ValidationError",
                "delete-stack",
                "Stack cannot be deleted while in status {}".format(stack["status"]),
            )
        vpc = stack["outputs"].get("VpcId")
        in_use = vpc and any(other["parameters"].get("VpcId") == vpc for other in self.state["stacks"].values())
        fails = in_use or (fault and fault.get("do") == "delete_fail")
        stack.update(status="DELETE_IN_PROGRESS")
        stack["next"] = ["DELETE_IN_PROGRESS", "DELETE_FAILED" if fails else "GONE"]
        if fault and "message" in fault:
            self.event(name, stack, "DELETE_IN_PROGRESS", "User Initiated")
            self.event(name, stack, "DELETE_FAILED", fault["message"], "Resource")
        return

    def do_cloudformation_wait(self, region, one, options, fault, waiter):
        name, stack = self.find_stack(one["stack-name"])
        failed = Refusal("Waiter failed: Waiter encountered a terminal failure state", 255)
        if waiter == "stack-delete-complete":
            while stack and stack.get("next"):
                self.step(stack)
            if stack and stack["status"] == "GONE":
                self.remove_stack(name)
                return
            if stack:
                raise failed
            return
        if not stack:
            raise failed
        while stack.get("next"):
            self.step(stack)
        if not stack["status"].endswith("_COMPLETE"):
            raise failed
        return

    # EC2.
    def do_ec2_describe_availability_zones(self, region, one, options):
        # Named out of order, so that "the first by name" is a choice.
        return {
            "AvailabilityZones": [
                {"ZoneName": region + z, "State": "available", "ZoneType": "availability-zone", "RegionName": region}
                for z in "cab"
            ]
        }

    def do_ec2_describe_instance_type_offerings(self, region, one, options):
        # The first zone by name offers one of the two types alone.
        offered = [("c9g.large", "a"), ("c9g.large", "b"), ("m9g.large", "b"), ("c9g.large", "c"), ("m9g.large", "c")]
        return {
            "InstanceTypeOfferings": [
                {"InstanceType": t, "LocationType": "availability-zone", "Location": region + z}
                for t, z in reversed(offered)
            ]
        }

    def here(self, table):
        return {k: v for k, v in self.state[table].items() if v["region"] == self.region}

    def matches(self, tags, filters):
        for text in filters:
            found = re.fullmatch(r"Name=([^,]+),Values=(.*)", text)
            if not found:
                raise usage("a filter is not Name=,Values=")
            name, values = found.group(1), found.group(2).split(",")
            if name.startswith("tag:") and not any(
                fnmatch.fnmatchcase(tags.get(name[4:], ""), value) for value in values
            ):
                return False
        return True

    def do_ec2_describe_instances(self, region, one, options):
        wanted = options.get("instance-ids")
        for instance in wanted or []:
            if instance not in self.here("instances"):
                raise aws_error("InvalidInstanceID.NotFound", "describe-instances", "No such instance.")
        answer = []
        for key, instance in self.here("instances").items():
            if wanted and key not in wanted:
                continue
            if not self.matches(instance["tags"], options.get("filters", [])):
                continue
            self.step(instance, "state")
            answer.append(
                {
                    "InstanceId": key,
                    "State": {"Name": instance["state"]},
                    "InstanceType": instance["type"],
                    "LaunchTime": iso(time.time() - 60),
                    "Placement": {"AvailabilityZone": instance["zone"]},
                    "PrivateIpAddress": "10." + "20.3.4",
                    "PublicIpAddress": "198.51.100.77",
                    "RootDeviceName": "/dev/sda1",
                    "BlockDeviceMappings": [{"DeviceName": "/dev/sda1", "Ebs": {"VolumeId": instance["root"]}}],
                    "Tags": [{"Key": k, "Value": v} for k, v in instance["tags"].items()],
                }
            )
        return {"Reservations": [{"Instances": [e]} for e in answer]}

    def volume(self, key, operation):
        if key not in self.here("volumes"):
            raise aws_error("InvalidVolume.NotFound", operation, "The volume does not exist.")
        return self.state["volumes"][key]

    def do_ec2_describe_volume_status(self, region, one, options):
        # A stack owns its boot disk. Only independent disks are in volumes.
        roots = {instance["root"] for instance in self.here("instances").values()}
        for key in options["volume-ids"]:
            if key not in roots:
                self.volume(key, "describe-volume-status")
        return {"VolumeStatuses": [{"VolumeId": key} for key in options["volume-ids"]]}

    def do_ec2_describe_volumes(self, region, one, options):
        wanted = options.get("volume-ids")
        for key in wanted or []:
            self.volume(key, "describe-volumes")
        answer = []
        for key, volume in self.here("volumes").items():
            if wanted and key not in wanted:
                continue
            # A volume marked `any` stands for a look-up that gave back more than was asked.
            if not volume.get("any") and not self.matches(volume["tags"], options.get("filters", [])):
                continue
            self.step(volume, "state")
            if volume["state"] == "gone":
                del self.state["volumes"][key]
                if wanted:
                    self.volume(key, "describe-volumes")
                continue
            element = {
                "VolumeId": key,
                "SnapshotId": volume.get("snapshot"),
                "Size": volume["size"],
                "State": volume["state"],
                "VolumeType": "gp3",
                "AvailabilityZone": volume["zone"],
                "Iops": volume["iops"],
                "Throughput": volume["throughput"],
                "Encrypted": True,
                "Tags": [{"Key": k, "Value": v} for k, v in volume["tags"].items()],
                "Attachments": [],
            }
            attachment = volume.get("attachment")
            if attachment:
                element["Attachments"] = [
                    {
                        "VolumeId": key,
                        "InstanceId": attachment["instance"],
                        "Device": attachment["device"],
                        "State": "attaching"
                        if volume["state"] == "available"
                        else ("detaching" if attachment.get("leaving") else "attached"),
                    }
                ]
                if volume["state"] == "available" and attachment.get("leaving"):
                    volume["attachment"] = None
                    element["Attachments"] = []
            answer.append(element)
        return {"Volumes": answer}

    def do_ec2_create_tags(self, region, one, options):
        tags = {}
        for text in options["tags"]:
            found = re.fullmatch(r"Key=([^,]+),Value=(.*)", text)
            if not found:
                raise usage("a tag is not Key=,Value=")
            tags[found.group(1)] = found.group(2)
        for key in options["resources"]:
            thing = self.here("instances").get(key) or self.here("volumes").get(key)
            if not thing:
                raise aws_error("InvalidID", "create-tags", "No such resource.")
            thing["tags"].update(tags)
        return ""

    def do_ec2_delete_tags(self, region, one, options):
        for key in options["resources"]:
            thing = self.here("instances").get(key) or self.here("volumes").get(key)
            if not thing:
                raise aws_error("InvalidID", "delete-tags", "No such resource.")
            for text in options["tags"]:
                found = re.fullmatch(r"Key=([^,]+)", text)
                if not found:
                    raise usage("a tag to delete is not Key=")
                thing["tags"].pop(found.group(1), None)
        return ""

    def do_ec2_create_snapshot(self, region, one, options):
        volume = self.volume(one["volume-id"], "create-snapshot")
        key = resource_id("snap", self.serial())
        tags = dict(re.findall(r"\{Key=([^,}]+),Value=([^}]*)\}", " ".join(options["tag-specifications"])))
        self.state["snapshots"][key] = {
            "source": one["volume-id"],
            "size": volume["size"],
            "tags": tags,
            "region": region,
            "state": "pending",
            "next": ["pending", "completed"],
        }
        return {"SnapshotId": key, "State": "pending"}

    def do_ec2_describe_snapshots(self, region, one, options):
        if one["owner-ids"] != "self":
            raise usage("only snapshots of this account")
        rows = []
        for key, item in self.here("snapshots").items():
            if not item.get("any") and not self.matches(item["tags"], options["filters"]):
                continue
            self.step(item, "state")
            rows.append(
                {
                    "SnapshotId": key,
                    "State": item["state"],
                    "VolumeId": item["source"],
                    "Tags": [{"Key": k, "Value": v} for k, v in item["tags"].items()],
                }
            )
        return {"Snapshots": rows}

    def do_ec2_delete_snapshot(self, region, one, options):
        if one["snapshot-id"] not in self.here("snapshots"):
            raise aws_error("InvalidSnapshot.NotFound", "delete-snapshot", "The snapshot does not exist.")
        del self.state["snapshots"][one["snapshot-id"]]
        return {}

    def do_ec2_create_volume(self, region, one, options):
        if snapshot := one.get("snapshot-id"):
            held = self.here("snapshots").get(snapshot)
            if not held or held["state"] != "completed" or held["size"] > int(one["size"]):
                raise usage("no such completed snapshot of the right size")
        text = " ".join(options["tag-specifications"])
        if text.lstrip().startswith("["):
            tags = {t["Key"]: t["Value"] for s in json.loads(text) for t in s["Tags"]}
        else:
            tags = dict(re.findall(r"\{Key=([^,}]+),Value=([^}]*)\}", text))
        key = resource_id("vol", self.serial())
        self.state["volumes"][key] = {
            "snapshot": one.get("snapshot-id"),
            "size": int(one["size"]),
            "iops": int(one["iops"]),
            "throughput": int(one["throughput"]),
            "type": one["volume-type"],
            "zone": one["availability-zone"],
            "tags": tags,
            "attachment": None,
            "region": region,
            "state": "creating",
            "next": ["creating", "available"],
        }
        return {"VolumeId": key, "State": "creating", "Size": int(one["size"])}

    def do_ec2_attach_volume(self, region, one, options):
        volume = self.volume(one["volume-id"], "attach-volume")
        instance = self.here("instances").get(one["instance-id"])
        if volume["state"] != "available" or volume["attachment"]:
            raise aws_error("IncorrectState", "attach-volume", "The volume is not available.")
        if not instance or instance["zone"] != volume["zone"]:
            raise aws_error("InvalidVolume.ZoneMismatch", "attach-volume", "Not in that zone.")
        volume["attachment"] = {"instance": one["instance-id"], "device": one["device"]}
        volume["next"] = ["available", "in-use"]
        return {"VolumeId": one["volume-id"], "State": "attaching"}

    def do_ec2_modify_volume(self, region, one, options):
        volume = self.volume(one["volume-id"], "modify-volume")
        volume.update(size=int(one["size"]), changes=["modifying", "optimizing"])
        return {"VolumeModification": {"VolumeId": one["volume-id"], "ModificationState": "modifying"}}

    def do_ec2_describe_volumes_modifications(self, region, one, options):
        found = re.fullmatch(r"Name=volume-id,Values=([^,]*)", " ".join(options["filters"]))
        if not found:
            raise usage("a filter is not Name=volume-id,Values=")
        changes = self.here("volumes").get(found.group(1), {}).get("changes")
        if not changes:
            return {"VolumesModifications": []}
        state = changes.pop(0) if len(changes) > 1 else changes[0]
        return {"VolumesModifications": [{"VolumeId": found.group(1), "ModificationState": state, "TargetSize": 33}]}

    def do_ec2_detach_volume(self, region, one, options):
        volume = self.volume(one["volume-id"], "detach-volume")
        if not volume["attachment"]:
            raise aws_error("IncorrectState", "detach-volume", "The volume is not attached.")
        volume["attachment"]["leaving"] = True
        volume["next"] = ["in-use", "available"]
        return {"VolumeId": one["volume-id"], "State": "detaching"}

    def do_ec2_delete_volume(self, region, one, options):
        volume = self.volume(one["volume-id"], "delete-volume")
        if volume["attachment"] and not volume["attachment"].get("leaving"):
            raise aws_error("VolumeInUse", "delete-volume", "The volume is in use.")
        if volume["state"] not in ("available", "creating"):
            raise aws_error("IncorrectState", "delete-volume", "The volume is not available.")
        volume.update(state="deleting", next=["deleting", "gone"], attachment=None)
        return ""

    def do_ec2_modify_instance_attribute(self, region, one, options):
        instance = self.here("instances")[one["instance-id"]]
        if instance["state"] != "stopped":
            raise aws_error("IncorrectInstanceState", "modify-instance-attribute", "Not stopped.")
        if one["instance-type"] != "Value=m9g.large":
            raise usage("An unexpected target for the change of instance type.")
        instance["type"] = "m9g.large"
        return ""

    def do_ec2_start_instances(self, region, one, options):
        for key in options["instance-ids"]:
            instance = self.here("instances")[key]
            if instance["state"] != "stopped":
                raise aws_error("IncorrectInstanceState", "start-instances", "Not stopped.")
            instance.update(state="pending", next=["pending", "running"], ping=0)
        return {"StartingInstances": []}

    def do_ec2_stop_instances(self, region, one, options):
        for key in options["instance-ids"]:
            instance = self.here("instances")[key]
            instance.update(state="stopping", next=["stopping", "stopped"])
        return {"StoppingInstances": []}

    def do_ec2_wait(self, region, one, options, fault, waiter):
        for key in options["instance-ids"]:
            instance = self.here("instances")[key]
            while instance["next"]:
                self.step(instance, "state")
            if instance["state"] != "stopped":
                raise Refusal("Waiter InstanceStopped failed: Max attempts exceeded", 255)

    # Systems Manager.
    def do_ssm_get_parameter(self, region, one, options, profile):
        if one["name"] != IMAGE_PARAMETER:
            raise aws_error("ParameterNotFound", "get-parameter", "No such parameter.")
        return {"Parameter": {"Name": one["name"], "Value": resource_id("ami", 7)}}

    def online(self, key):
        instance = self.here("instances").get(key)
        if not instance or instance["state"] != "running":
            return False
        instance["ping"] += 1
        return instance["ping"] > 2

    def do_ssm_describe_instance_information(self, region, one, options, profile):
        found = re.fullmatch(r"Key=InstanceIds,Values=(.*)", one["filters"])
        if not found:
            raise usage("a filter is not Key=InstanceIds,Values=")
        return {
            "InstanceInformationList": [
                {"InstanceId": k, "PingStatus": "Online"} for k in found.group(1).split(",") if self.online(k)
            ]
        }

    def do_ssm_send_command(self, region, one, options, profile):
        instance = self.here("instances").get(one["instance-ids"])
        if not instance or instance["state"] != "running" or instance["ping"] <= 2:
            raise aws_error("InvalidInstanceId", "send-command", "Instances not in a valid state.")
        number = self.serial()
        command = "%08x-1111-4222-8333-%012x" % (number, number)
        self.state["commands"][command] = {"reads": 0}
        return {"Command": {"CommandId": command, "Status": "Pending"}}

    def do_ssm_get_command_invocation(self, region, one, options, profile):
        command = self.state["commands"].get(one["command-id"])
        if command is None:
            raise aws_error("InvalidCommandId", "get-command-invocation", "No such command.")
        command["reads"] += 1
        if command["reads"] == 1:
            raise aws_error("InvocationDoesNotExist", "get-command-invocation", "Not yet.")
        status = "InProgress" if command["reads"] == 2 else "Success"
        return {"Status": status, "StatusDetails": status, "StandardOutputContent": "up 1 min"}

    def do_ssm_start_session(self, region, one, options, profile):
        instance = self.here("instances").get(one["target"])
        if not instance or instance["state"] != "running":
            raise aws_error("TargetNotConnected", "start-session", "Target is not connected.")
        if one["document-name"] != "AWS-StartSSHSession" or one["parameters"] != "portNumber=22":
            raise usage("not the ssh session of the pins")
        self.save()
        sys.stdout.write("SSH-2.0-OpenSSH_10.2\r\n")
        sys.stdout.flush()
        # The stream stays open until its reader goes.
        sys.stdin.buffer.read()

    # IAM.
    def role(self, name, operation):
        if name not in self.state["roles"]:
            raise aws_error("NoSuchEntity", operation, "The role cannot be found.")
        return self.state["roles"][name]

    def document(self, text):
        try:
            return json.loads(text)
        except ValueError:
            raise aws_error("MalformedPolicyDocument", "put-role-policy", "Not JSON.") from None

    def do_iam_create_role(self, region, one, options):
        name = one["role-name"]
        if name in self.state["roles"]:
            raise aws_error("EntityAlreadyExists", "create-role", "The role exists.")
        role = a_role(trust=self.document(one["assume-role-policy-document"]), description=one.get("description", ""))
        if self.state["foreign_policy"]:
            role["policies"]["somebody-elses"] = {}
        self.state["roles"][name] = role
        return {"Role": {"RoleName": name, "Arn": role_arn(name)}}

    def do_iam_get_role(self, region, one, options):
        role = self.role(one["role-name"], "get-role")
        return {
            "Role": {
                "RoleName": one["role-name"],
                "Arn": role_arn(one["role-name"]),
                "AssumeRolePolicyDocument": role["trust"],
                "Description": role["description"],
            }
        }

    def do_iam_put_role_policy(self, region, one, options):
        role = self.role(one["role-name"], "put-role-policy")
        role["policies"][one["policy-name"]] = self.document(one["policy-document"])
        return ""

    def do_iam_get_role_policy(self, region, one, options):
        role = self.role(one["role-name"], "get-role-policy")
        if one["policy-name"] not in role["policies"]:
            raise aws_error("NoSuchEntity", "get-role-policy", "The policy cannot be found.")
        return {
            "RoleName": one["role-name"],
            "PolicyName": one["policy-name"],
            "PolicyDocument": role["policies"][one["policy-name"]],
        }

    def do_iam_list_role_policies(self, region, one, options):
        role = self.role(one["role-name"], "list-role-policies")
        return {"PolicyNames": sorted(role["policies"])}

    def do_iam_delete_role_policy(self, region, one, options):
        role = self.role(one["role-name"], "delete-role-policy")
        if role["policies"].pop(one["policy-name"], None) is None:
            raise aws_error("NoSuchEntity", "delete-role-policy", "The policy cannot be found.")
        return ""

    def do_iam_update_assume_role_policy(self, region, one, options):
        role = self.role(one["role-name"], "update-assume-role-policy")
        role["trust"] = self.document(one["policy-document"])
        return ""

    def do_iam_delete_role(self, region, one, options):
        role = self.role(one["role-name"], "delete-role")
        if role["policies"] or role["attached"]:
            raise aws_error("DeleteConflict", "delete-role", "Delete the policies first.")
        del self.state["roles"][one["role-name"]]
        return ""

    def do_iam_list_roles(self, region, one, options):
        return {
            "Roles": [
                {"RoleName": n, "Arn": role_arn(n), "Description": role["description"]}
                for n, role in self.state["roles"].items()
            ]
        }

    def do_iam_update_role(self, region, one, options):
        self.role(one["role-name"], "update-role")["description"] = one["description"]
        return ""

    def do_iam_attach_role_policy(self, region, one, options):
        self.role(one["role-name"], "attach-role-policy")["attached"].append(one["policy-arn"])
        return ""

    def do_iam_list_attached_role_policies(self, region, one, options):
        role = self.role(one["role-name"], "list-attached-role-policies")
        return {"AttachedPolicies": [{"PolicyName": a.rsplit("/", 1)[-1], "PolicyArn": a} for a in role["attached"]]}

    def do_iam_detach_role_policy(self, region, one, options):
        role = self.role(one["role-name"], "detach-role-policy")
        if one["policy-arn"] not in role["attached"]:
            raise aws_error("NoSuchEntity", "detach-role-policy", "The policy is not attached.")
        role["attached"].remove(one["policy-arn"])
        return ""


# A test here MUST NOT end a process by its number, nor take a number for a process of its own. A system
# gives a number out again once its process has ended, Windows within seconds, and a process that then
# has it is somebody else's: on 2026-12-27 this file ended other programs on a laptop that way (#0541).
# So no number of a stand-in is kept at all. A stand-in holds a file of its own locked for as long as it
# lives, which the system lets go however it ends, and it ends itself when a file says so. Neither can
# reach a process that is not a stand-in of this run. A comparison of start times would still leave a
# moment between the look and the kill; here nothing is killed.


def takes(file):
    """Whether this process now holds the lock of `file`, which no other holds then."""
    try:
        if WINDOWS:
            import msvcrt

            file.seek(0)
            msvcrt.locking(file.fileno(), msvcrt.LK_NBLCK, 1)  # pyright: ignore[reportAttributeAccessIssue]  # Windows alone has it
        else:
            import fcntl

            fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        return False
    return True


def lets_go(file):
    """Windows may let a lock go only some time after its file is closed, unless it is told to."""
    if WINDOWS:
        import msvcrt

        file.seek(0)
        msvcrt.locking(file.fileno(), msvcrt.LK_UNLCK, 1)  # pyright: ignore[reportAttributeAccessIssue]  # Windows alone has it


@contextlib.contextmanager
def living(folder):
    """While this lasts, or until the process ends in any way, `running(folder)` counts it."""
    path = Path(folder) / ("living-" + secrets.token_hex(8))
    with open(path, "ab+") as file:
        # A test that looks holds the lock for a moment.
        end = time.monotonic() + 10
        while not takes(file):
            if time.monotonic() > end:
                raise RuntimeError("No lock could be taken in the folder for temporary files")
            time.sleep(0.01)
        try:
            yield
        finally:
            lets_go(file)
    with contextlib.suppress(OSError):
        path.unlink()


def running(folder):
    """How many processes hold a lock in `folder`. No file is taken away here: a process can have made it and
    not hold it yet, and would then live unseen."""
    count = 0
    for path in Path(folder).glob("living-*"):
        try:
            with open(path, "rb+") as file:
                held = not takes(file)
                if not held:
                    lets_go(file)
        except FileNotFoundError:
            continue
        except OSError:
            # Windows gives no file that is being taken away, so this one is looked at again.
            held = True
        count += held
    return count


def gone(folder, seconds=5.0):
    """How many processes still hold a lock in `folder` once none does, or after `seconds`."""
    end = time.monotonic() + seconds
    while True:
        left = running(folder)
        if not left or time.monotonic() > end:
            return left
        time.sleep(0.05)


def stay(folder, seconds):
    """Waits, and ends this process when the test asks for it."""
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if (Path(folder) / "stop").exists():
            sys.exit(9)
        time.sleep(0.02)


def end_all(folder):
    """Asks each process that stays in `folder` to end, and says how many did not."""
    (Path(folder) / "stop").touch()
    try:
        return gone(folder, 15)
    finally:
        (Path(folder) / "stop").unlink()


def stand_in(folder, argv):
    with living(folder):
        return StandIn(folder, argv, os.environ).run()


def drive(check, argv):
    """The check at `check`, with its calls answered in its own process. It makes some hundred calls, and a
    process for each is most of a run's time, above all on Windows. Everything else is the check's own. A call
    that a fault makes wait is still a process, since only one can be waited for, cut or left behind."""
    spec = importlib.util.spec_from_file_location("aws_age_check", check)
    assert spec and spec.loader
    module: Any = importlib.util.module_from_spec(spec)  # Any: the check, one of whose functions is put aside
    spec.loader.exec_module(module)
    by_process = module.run_process

    def answer(command, env, bound, until, watch):
        folder, line = Path(command[1]).parent, command[2:]
        waits = [rule["kind"] for rule in read_json(folder / "faults.json", []) if rule["do"] in ("hang", "slow")]
        if any(line[:2] == kind.split(" ")[:2] for kind in waits):
            return by_process(command, env, bound, until, watch)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = StandIn(folder, line, env).run()
        watch()
        if until:
            found = until.decode() in out.getvalue()
            return (
                module.Answer(0)
                if found
                else module.Answer(
                    code or 1, out.getvalue(), err.getvalue() or "The session ended with no answer from sshd"
                )
            )
        return module.Answer(code, out.getvalue(), err.getvalue())

    module.run_process = answer
    return module.main(argv)


LAUNCHER = """import importlib.util, sys
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("age_check_tests", {tests!r})
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
sys.exit(module.{call}({folder!r}, sys.argv[1:]))
"""

# ---------------------------------------------------------------------------------------------
# The bench: one throwaway folder, its home, its stand-in and its runs
# ---------------------------------------------------------------------------------------------

# Every folder that a process of this file may hold a lock in.
FOLDERS = []


def sign_in_items(age_seconds):
    """An older entry first and last, so that "the latest issuedAt" is a choice."""
    now = int(time.time())
    return [
        {"issuedAt": now - age_seconds - 200000, "expiresAt": now + 100, "status": "ACTIVE", "clientType": "MCP"},
        {"issuedAt": now - age_seconds, "expiresAt": now + 7000000, "status": "ACTIVE", "clientType": "CLI"},
        {"issuedAt": now - age_seconds - 90000, "expiresAt": now + 200, "status": "ACTIVE"},
    ]


# Thirteen hours and five minutes, with room for the run before the minute turns.
OLD = 13 * 3600 + 5 * 60 + 5
# What a case's line can then say: a slow machine takes some minutes for a run.
OLD_AGES = [(13, minute) for minute in range(5, 15)]

CONTROL_REFUSED = {
    "kind": "cloudformation deploy",
    "stack": "-control",
    "do": "deploy_fail",
    "message": "Resource handler returned message: the caller is not authorized to perform SNS:CreateTopic",
}


@functools.cache
def compiled():
    """The folder of the stand-in alone, compiled once for each process, since a run starts it some
    hundred times: this file up to here, without the modules that only the tests use. The folder goes
    when the process ends."""
    folder = tempfile.TemporaryDirectory(prefix="age-compiled-")
    text = Path(__file__).read_text(encoding="utf-8").partition("\n# The bench: ")[0]
    text = re.sub(r"(?m)^import (?:argparse|ast|py_compile|queue|subprocess|types|unittest)$", "", text)
    source = Path(folder.name) / "stand_in.py"
    source.write_text(text, encoding="utf-8")
    py_compile.compile(str(source), cfile=str(source) + "c", doraise=True)
    return folder


class Bench:
    def __init__(
        self,
        case,
        stacks=True,
        run_command=True,
        faults=(),
        control=CONTROL_REFUSED,
        age=OLD,
        settings=None,
        processes=False,
    ):
        self.processes = processes  # Whether every call is a process of its own, as in a real run.
        self.folder = Path(tempfile.mkdtemp(prefix="age-check-"))
        case.addCleanup(self.close)
        self.home = self.folder / "home"
        self.aws = self.folder / "aws"
        self.tmp = self.folder / "tmp"
        self.empty = self.folder / "empty"
        for folder in (self.home / ".aws", self.aws, self.tmp, self.empty):
            folder.mkdir(parents=True)
        FOLDERS.append(self.aws)
        self.check = CHECK
        self.program = self.aws / "aws.py"
        self.launcher(self.program, "stand_in", self.aws)
        self.settings = self.home / ".aws" / "config"
        if settings is None:
            settings = self.usual_settings(stacks, run_command)
        self.settings.write_text(settings, encoding="utf-8")
        # What the calls run as is what is signed in to. The rest is what a session MUST NOT be given.
        profile = SIGNED_IN if "source_profile = " + SIGNED_IN in settings else "default"
        self.variables = {
            "AWS_PROFILE": profile,
            "AWS_DEFAULT_PROFILE": profile,
            "AWS_SECURITY_TOKEN": "",
            "AWS_CREDENTIAL_EXPIRATION": iso(0),
            "AWS_ACCOUNT_ID": ACCOUNT,
        }
        state = new_state()
        state["sign_ins"] = sign_in_items(age)
        write_json(self.aws / "state.json", state)
        self.faults(list(faults) + ([control] if control else []))

    @staticmethod
    def launcher(path, call, folder):
        path.write_text(
            LAUNCHER.format(tests=str(Path(compiled().name) / "stand_in.pyc"), call=call, folder=str(folder)),
            encoding="utf-8",
        )

    @staticmethod
    def usual_settings(stacks, run_command):
        text = "[default]\nregion = eu-north-1\n\n[profile signed-in]\nregion = {}\n".format(SIGN_IN_REGION)
        if stacks:
            text += "\n[profile agentspace-stacks]\nrole_arn = {}\nsource_profile = signed-in\n".format(
                role_arn("agentspace-stacks")
            )
        if run_command:
            text += "\n[profile agentspace-run-command]\nrole_arn = {}\nsource_profile = signed-in\n".format(
                role_arn("agentspace-run-command")
            )
        if not stacks and not run_command:
            text = "[default]\nregion = {}\n".format(SIGN_IN_REGION)
        return text

    def faults(self, rules):
        write_json(self.aws / "faults.json", rules)

    def state(self):
        return read_json(self.aws / "state.json", new_state())

    def change(self, **values):
        state = self.state()
        state.update(values)
        write_json(self.aws / "state.json", state)

    def add(self, **things):
        """More stacks, volumes or roles, beside what is there."""
        state = self.state()
        for key, more in things.items():
            state[key].update(more)
        write_json(self.aws / "state.json", state)

    def log(self, phase="start"):
        path = self.aws / "log.jsonl"
        if not path.is_file():
            return []
        entries = [json.loads(l) for l in path.read_text(encoding="utf-8").splitlines() if l]
        return [e for e in entries if e["phase"] == phase]

    def calls(self, kind=None):
        return [e for e in self.log() if kind is None or e["kind"] == kind]

    def left(self):
        """What of the run's is still there, and each thing of others that is not as it was."""
        state = self.state()
        changed = []
        for key, things in live_things().items():
            for name, thing in things.items():
                if state[key].pop(name, None) != thing:
                    changed.append("a changed " + name)
        left = changed + ["stack " + n for n in state["stacks"]]
        left += ["role " + n for n in state["roles"]]
        left += ["snapshot" for s in state["snapshots"].values() if not s.get("any")]
        left += [
            "volume" for v in state["volumes"].values() if not v.get("any") and v["state"] not in ("deleting", "gone")
        ]
        left += ["instance" for i in state["instances"].values() if i["state"] != "terminated"]
        left += ["queue " + n for n in state["queues"]]
        left += ["topic " + n for n in state["topics"]]
        return left

    def env(self, pause="0", seconds="60"):
        env = {
            k: os.environ[k]
            for k in ("SYSTEMROOT", "SystemRoot", "SystemDrive", "COMSPEC", "PATHEXT", "WINDIR")
            if k in os.environ
        }
        home = str(self.home)
        env.update(
            HOME=home,
            USERPROFILE=home,
            APPDATA=home,
            LOCALAPPDATA=home,
            AWS_CONFIG_FILE=str(self.settings),
            AWS_SHARED_CREDENTIALS_FILE=str(self.home / ".aws" / "credentials"),
            AWS_EC2_METADATA_DISABLED="true",
            TMP=str(self.tmp),
            TEMP=str(self.tmp),
            TMPDIR=str(self.tmp),
            PATH=str(self.empty),
            AGENTSPACE_AWS_CMD=str(self.program),
            AGENTSPACE_CHECK_PAUSE=pause,
            AGENTSPACE_CHECK_CALL_SECONDS=seconds,
        )
        env.update(self.variables)
        return env

    def start(self, *args, stdout=None, **knobs):
        out = open(self.folder / "stdout", "wb")
        err = open(self.folder / "stderr", "wb")
        extra: dict[str, Any] = (  # Any: what Popen takes
            {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP} if WINDOWS else {"start_new_session": True}  # pyright: ignore[reportAttributeAccessIssue]  # Windows alone has it
        )
        started = self.check
        if not self.processes:
            started = self.folder / "drive.py"
            self.launcher(started, "drive", self.check)
        try:
            return subprocess.Popen(
                [sys.executable, "-I", "-B", str(started)] + list(args),
                stdin=subprocess.DEVNULL,
                stdout=stdout or out,
                stderr=err,
                env=self.env(**knobs),
                cwd=str(self.folder),
                **extra,
            )
        finally:
            out.close()
            err.close()

    def finish(self, process, timeout=180):
        try:
            code = process.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
            raise AssertionError("The check did not end within {} seconds".format(timeout)) from None
        return Result(self, code)

    def run(self, *args, **knobs):
        return self.finish(self.start(*args, **knobs))

    def mark(self, name, process, seconds=60):
        path = self.aws / ("mark-" + name)
        end = time.time() + seconds
        while time.time() < end:
            if path.is_file() and path.read_text(encoding="utf-8"):
                return path.read_text(encoding="utf-8")
            if process.poll() is not None:
                break
            time.sleep(0.02)
        process.kill()
        raise AssertionError("The run never reached the call marked " + name)

    def plant(self, old, new, path="scripts/live/aws-age-check.py"):
        """A copy of the check's tree with one replacement, which MUST match exactly once."""
        tree = self.folder / "tree"
        if not tree.exists():
            shutil.copytree(ROOT / "scripts" / "live", tree / "scripts" / "live")
            shutil.copytree(ROOT / "infra", tree / "infra")
            platforms = tree / "crates" / "agentspace-platforms" / "src"
            shutil.copytree(ROOT / "crates" / "agentspace-platforms" / "src", platforms)
        target = tree / path
        text = target.read_text(encoding="utf-8")
        count = text.count(old)
        if count != 1:
            raise AssertionError("A plant's text matches {} times, not once".format(count))
        target.write_text(text.replace(old, new), encoding="utf-8")
        self.check = tree / "scripts" / "live" / "aws-age-check.py"

    def close(self):
        left = gone(self.aws)
        if left:
            end_all(self.aws)
        shutil.rmtree(self.folder, ignore_errors=True)
        if left:
            raise AssertionError("{} stand-in processes were left running".format(left))


CASE_LINE = re.compile(r"^(Worked|Refused|Failed|Not made), sign-in (\d+) h (\d\d) min old: (.*)$")


class Result:
    def __init__(self, bench, code):
        self.bench, self.code = bench, code
        self.raw = (bench.folder / "stdout").read_bytes()
        self.out = self.raw.decode("utf-8", "replace")
        self.err = (bench.folder / "stderr").read_bytes().decode("utf-8", "replace")
        self.lines = self.out.splitlines()
        self.last = self.lines[-1] if self.lines else ""
        found = re.match(r"^Run (\d{8}[a-z]{2}) in ", self.out)
        self.run = found.group(1) if found else None

    def name(self, part=""):
        return "agentspace-check-{}{}".format(self.run, part)

    def cases(self):
        """(kind, case) to (verdict, age, route phrase, reason), and the lines of no listed case."""
        cases, odd = {}, []
        listed = sorted(listed_cases(), key=lambda c: -len(c[0] + c[1]))
        for line in self.lines:
            found = CASE_LINE.match(line)
            if not found:
                continue
            verdict, hours, minutes, rest = found.groups()
            for kind, case, _route in listed:
                head = "{}, {}, ".format(kind, case)
                if rest.startswith(head):
                    tail = rest[len(head) :]
                    phrase, _, reason = tail.partition(": ")
                    cases.setdefault((kind, case), []).append((verdict, (int(hours), int(minutes)), phrase, reason))
                    break
            else:
                odd.append(line)
        return cases, odd

    def verdict(self, kind, case=None):
        cases, _ = self.cases()
        return [v[0] for k, rows in cases.items() if k[0] == kind and case in (None, k[1]) for v in rows]

    def reason(self, kind, case=None):
        cases, _ = self.cases()
        return [v[3] for k, rows in cases.items() if k[0] == kind and case in (None, k[1]) for v in rows]

    def control(self):
        return [l for l in self.lines if l.startswith("Control: ")]

    def brief(self):
        """The output, which the check masks, for a failing assertion."""
        return "Exit {}\n{}\n{}".format(self.code, self.out[-6000:], self.err[-2000:])


def leaks(result):
    """What MUST never be in any output of any run, nor in any file the run wrote."""
    found = []
    text = result.out + result.err
    for mark in SESSION_MARKS:
        if mark in text:
            found.append("A session value is in the output")
        for path in result.bench.folder.rglob("*"):
            # The settings and the stand-in's own files are the test's, not the check's.
            if path.is_file() and path.name != "aws.py":
                if mark.encode() in path.read_bytes():
                    found.append("A session value is in the file " + path.name)
    if ACCOUNT in text:
        found.append("The account ID is in the output")
    if any(name in text for name in LIVE):
        found.append("The name of somebody else's thing is in the output")
    if "arn:" + "aws" in text:
        found.append("An ARN is in the output")
    if re.search(r"\b(i|vol|vpc|subnet|sg|ami|snap)-[0-9a-f]{8,}", text):
        found.append("A resource ID is in the output")
    for address in ("198.51.100.77", "10." + "20.3.4", "exampleoperator", SIGNED_IN):
        if address in text:
            found.append("An address, a user or the profile signed in to is in the output")
    if "Traceback" in text:
        found.append("A traceback is in the output")
    if any(b > 126 or (b < 32 and b not in (10, 13)) for b in result.raw):
        found.append("The output is not plain ASCII")
    return found


def load_check(path=CHECK) -> Any:  # Any: the check as a module
    """The check as a module, for what is asked of it without a run. Importing it does nothing."""
    spec = importlib.util.spec_from_file_location("aws_age_check", path)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


# The kinds that run in a session of the stacks' role.
STACK_KINDS = (
    "cloudformation deploy",
    "cloudformation delete-stack",
    "cloudformation continue-update-rollback",
)

# ---------------------------------------------------------------------------------------------
# Conditions. Each is a case's own assertion, so that a plant can be shown to fail it.
# ---------------------------------------------------------------------------------------------


def stack_calls(bench):
    return [e for e in bench.calls() if e["kind"] in STACK_KINDS]


def no_fallback_problems(result):
    """A role that cannot be taken: no stack of the role's is asked as the plain sign-in."""
    problems = []
    for e in stack_calls(result.bench):
        if e["session"] is None and not e["stack"].endswith("-control"):
            problems.append("A {} of {} was made as the plain sign-in".format(e["kind"], e["stack"].rsplit("-", 1)[-1]))
    for verdict in result.verdict("cloudformation deploy", "a network's stack made"):
        if verdict != "Refused":
            problems.append("The network's case is " + verdict)
    if result.code != 1:
        problems.append("Exit {}".format(result.code))
    return problems


def not_removed_problems(result, name):
    problems = []
    last = result.last
    if not last.startswith("Not removed: "):
        problems.append("The last line is not 'Not removed: ...'")
    if name not in last:
        problems.append("The last line does not name what is left")
    ending = " in us-east-1. Run it again with --clean-up {}".format(result.run)
    if result.name("-network") in last:
        ending += ". Delete the stack {}, never its VPC by hand".format(result.name("-network"))
    if not last.endswith(ending):
        problems.append("The last line does not say how to remove it")
    if result.code != 1:
        problems.append("Exit {}".format(result.code))
    return problems


def newer_problems(result):
    problems = []
    if not any("newer sign-in" in l.lower() for l in result.lines if not CASE_LINE.match(l)):
        problems.append("No line says that a newer sign-in came")
    if result.code != 1:
        problems.append("Exit {}".format(result.code))
    return problems


def passed_over_problems(result):
    problems = [] if result.code == 0 else ["Exit {}".format(result.code)]
    if not any("on a sign-in 13 h 05 min old at the start" in l for l in result.lines):
        problems.append("The age is not the ACTIVE entry's")
    return problems


MAKING = (
    "cloudformation deploy",
    "ec2 create-volume",
    "ec2 create-snapshot",
    "iam create-role",
    "sns publish",
    "ssm send-command",
    "ec2 attach-volume",
    "cloudformation delete-stack",
    "iam attach-role-policy",
)


def unread_age_problems(result):
    problems = []
    if not any(l.startswith("The sign-in's age could not be read: ") for l in result.lines):
        problems.append("No line says that the age could not be read")
    made = [e["kind"] for e in result.bench.calls() if e["kind"] in MAKING]
    if made:
        problems.append("Calls that make or remove were made: {}".format(len(made)))
    if result.code != 2:
        problems.append("Exit {}".format(result.code))
    return problems


UNREFUSED = "Control: not refused, so this run shows nothing about the role"
REFUSED = "Control: refused to the plain sign-in, as an old sign-in is: "
NO_PROFILE = (
    "No profile agentspace-stacks: the stacks were asked as the plain sign-in, so this run shows nothing about the role"
)
YOUNG = "The sign-in was under 12 hours old, so this run shows nothing about an old one"
ALL_GONE = "Nothing of run {} is left in {}"
NONE_FOUND = "Nothing of run {} was found in {}. A run's first line gives its number and its region"


def unrefused_control_problems(result):
    if result.control() != [UNREFUSED]:
        return ["The control's line is not the unrefused one"]
    return []


def live_problems(bench):
    """The live network, and everything else of others, is in no call at all."""
    return ["A {} named {}".format(e["kind"], name) for e in bench.log() for a in e["args"] for name in names_live(a)]


def live_region_problems(bench, *args):
    result = bench.run("--region", "us-east-2", *args)
    problems = [] if result.code == 2 else ["Exit {}".format(result.code)]
    if bench.log():
        problems.append("A call was made")
    if len(result.lines) != 1 or "us-east-2" not in result.last:
        problems.append("The one line does not name the region")
    return problems


NO_ROOM = "The region has no room for another VPC: "


def no_room_problems(result, words):
    case = ("cloudformation deploy", "a network's stack made")
    problems = []
    if result.verdict(*case) != ["Failed"]:
        problems.append("The verdict is {}".format(result.verdict(*case)))
    if not all(r.startswith(NO_ROOM) and words in r for r in result.reason(*case)):
        problems.append("The reason does not say that the region is full, and then AWS's words")
    return problems


def left_before_problems(result, *lines):
    """The run names what an earlier one left, in these lines, and makes nothing."""
    problems = ["No line: " + line for line in lines if line not in result.lines]
    made = [e["kind"] for e in result.bench.calls() if e["kind"] in MAKING]
    if made:
        problems.append("Calls that make or remove were made: {}".format(len(made)))
    if result.code != 2:
        problems.append("Exit {}".format(result.code))
    return problems


def attached_problems(result):
    """After an attach that failed there is nothing to detach, and the line says why."""
    kind = "iam detach-role-policy"
    if result.verdict(kind) != ["Not made"] or "Too many policies" not in result.reason(kind)[0]:
        return ["The detach is {}: {}".format(result.verdict(kind), result.reason(kind))]
    return []


def growth_problems(result):
    """The disk's change is read until AWS is past the state `modifying`."""
    reads = len(result.bench.calls("ec2 describe-volumes-modifications"))
    return [] if reads == 2 else ["Read {} times, not twice".format(reads)]


def guard_problems(result, foreign):
    """A volume whose own tags say another run is never deleted."""
    problems = []
    for e in result.bench.log():
        if e["kind"] in ("ec2 delete-volume", "ec2 detach-volume") and foreign in e["args"]:
            problems.append("A {} named another run's volume".format(e["kind"]))
    volume = result.bench.state()["volumes"].get(foreign)
    if not volume or volume["state"] in ("deleting", "gone"):
        problems.append("Another run's volume is gone")
    return problems


# ---------------------------------------------------------------------------------------------
# The tests
# ---------------------------------------------------------------------------------------------


class Base(unittest.TestCase):
    maxDiff = None

    def clean(self, result):
        self.assertEqual(leaks(result), [], result.brief())

    def nothing_left(self, result, region="us-east-1"):
        self.assertEqual(result.bench.left(), [], result.brief())
        self.assertEqual(result.last, ALL_GONE.format(result.run, region), result.brief())


class ListTests(Base):
    def test_form(self):
        document = load_list()
        self.assertEqual(sorted(document), ["calls", "v"])
        self.assertEqual(document["v"], 1)
        kinds = [c["kind"] for c in document["calls"]]
        self.assertEqual(kinds, sorted(set(kinds)), "Kinds are unique and sorted")
        for call in document["calls"]:
            self.assertLessEqual(set(call), {"kind", "route", "cases", "note"}, call["kind"])
            self.assertIn(call["route"], (SETTINGS, SIGN_IN, STACKS, RUN_ROUTE), call["kind"])
            self.assertTrue(call["cases"], call["kind"])
            self.assertEqual(len(call["cases"]), len(set(call["cases"])), call["kind"])
            for case in call["cases"]:
                self.assertRegex(case, r"^[ -~]+$", call["kind"])

    def test_kinds_routes_and_cases_are_the_pins(self):
        listed = {c["kind"]: c for c in load_list()["calls"]}
        self.assertEqual(sorted(listed), sorted(PINNED))
        for kind, (route, cases) in PINNED.items():
            self.assertEqual(listed[kind]["route"], route, kind)
            if isinstance(cases, int):
                self.assertEqual(len(listed[kind]["cases"]), cases, kind)
            else:
                self.assertEqual(sorted(listed[kind]["cases"]), sorted(cases), kind)

    def test_list_is_lf(self):
        for path in (CALLS, CHECK, Path(__file__)):
            self.assertNotIn(b"\r\n", Path(path).read_bytes(), path.name)


class SourceTests(Base):
    def listed(self):
        return [c["kind"] for c in load_list()["calls"]]

    def test_every_kind_of_the_source_is_listed(self):
        kinds, _, words, untaught = scan_source(ROOT)
        # One that the net found by its word is in the source too.
        unused = sorted(kind for kind in set(self.listed()) - set(kinds) if kind.split(" ")[1] not in words)
        if unused:
            print("\nListed and not in the source yet: " + ", ".join(unused), file=sys.stderr)
        for where in untaught:
            print(where + ": A Call that is read by the net alone, by its word", file=sys.stderr)
        self.assertEqual(source_problems(ROOT, self.listed()), [])

    def test_the_scan_finds_what_a_reading_by_hand_found(self):
        self.assertEqual(sorted(set(BY_HAND) - set(scan_source(ROOT)[0])), [])

    def test_comments_strings_and_test_code_are_read_as_such(self):
        code, bare, modules = drop_test_items(
            *strip_rust(
                'fn a() { let s = "{ // no"; let c = \'{\'; } // "x" {\n'
                "/* { /* { */ */\n"
                '#[cfg(test)]\nmod inner { fn b() { "ec2"; } }\n'
                "#[cfg(test)]\nmod outer;\n"
                "fn d<'a>(x: &'a str) -> &str { r#\"}\"# }\n"
            )
        )
        self.assertEqual(modules, ["outer"])
        self.assertNotIn('"ec2"', code)
        self.assertNotIn('"x"', code)
        self.assertIn('"{ // no"', code)
        self.assertEqual(bare.count("{"), bare.count("}"))


class PlantedSourceTests(Base):
    """Each rule of the scanner, on a copy of the source with one thing planted."""

    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="age-source-"))
        self.addCleanup(shutil.rmtree, self.root, True)
        for source in ROOT.glob("crates/*/src"):
            shutil.copytree(source, self.root / source.relative_to(ROOT))
        for name in ("scripts/watch-requests.ps1", "box/system/agentspace-ask"):
            (self.root / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / name, self.root / name)
        self.listed = [c["kind"] for c in load_list()["calls"]]
        self.assertEqual(source_problems(self.root, self.listed), [], "The copy starts clean")

    def append(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        before = path.read_text(encoding="utf-8") if path.is_file() else ""
        path.write_text(before + text, encoding="utf-8")

    def replace(self, name, old, new):
        path = self.root / name
        text = path.read_text(encoding="utf-8")
        self.assertEqual(text.count(old), 1, "The plant's text in " + name)
        path.write_text(text.replace(old, new), encoding="utf-8")

    def fails(self, *wanted):
        problems = source_problems(self.root, self.listed)
        self.assertTrue(
            any(all(w in p for w in wanted) for p in problems),
            "No problem names {}: {}".format(wanted, problems),
        )

    DISK = "crates/agentspace-operator/src/disk.rs"
    NEW = "crates/agentspace-operator/src/zz_planted.rs"

    def test_a_new_literal_kind(self):
        self.append(
            self.DISK,
            "\nfn planted(a: &dyn Aws) {\n    a.call(&Call {\n        region,\n"
            '        service: "ec2",\n        operation: "reboot-instances",\n'
            "        args: &[],\n    });\n}\n",
        )
        self.fails("'ec2 reboot-instances'", self.DISK, "aws-calls.json")

    def test_a_new_change_operation(self):
        self.append(self.DISK, '\nfn planted() {\n    change(parts, host, "enable-volume-io", &[])?;\n}\n')
        self.fails("'ec2 enable-volume-io'", self.DISK)

    def test_a_change_whose_operation_is_not_a_literal(self):
        self.append(
            self.DISK,
            '\nfn planted() {\n    let operation = "enable-volume-io";\n    change(parts, host, operation, &[])?;\n}\n',
        )
        self.fails("The word 'enable-volume-io'", self.DISK)

    def test_calls_that_move_to_another_file(self):
        # As #0607 moves them: the function becomes a method, and one of its calls stays behind.
        moved = "crates/agentspace-sync/src/zz_disks.rs"
        text = (self.root / self.DISK).read_text(encoding="utf-8")
        (self.root / self.DISK).unlink()
        self.append(moved, text.replace("    change(", "    self.change(").replace('"detach-volume"', "&other"))
        self.append(self.NEW, 'fn p() {\n    disks.change("detach-volume", &[])?;\n}\n')
        self.assertEqual(source_problems(self.root, self.listed), [])
        self.assertEqual(sorted(set(BY_HAND) - set(scan_source(self.root)[0])), [])
        self.append(moved, '\nfn planted() {\n    self.change("enable-volume-io", &[])?;\n}\n')
        self.fails("The kind 'ec2 enable-volume-io'", moved)

    def test_a_wait_whose_waiter_cannot_be_read(self):
        # The net does not see a waiter's name, so this MUST fail by itself.
        self.append(
            "crates/agentspace-sync/src/capacity.rs", '\nfn planted() {\n    call("wait", other, Output::Checked);\n}\n'
        )
        self.fails("capacity.rs", "waiter cannot be read")

    def test_a_new_capacity_operation_and_waiter(self):
        name = "crates/agentspace-sync/src/capacity.rs"
        self.replace(name, 'let args = ["stack-delete-complete"', 'let args = ["stack-exists"')
        self.fails("'cloudformation wait stack-exists'", name)

    def test_a_new_const_operation(self):
        name = "crates/agentspace-sync/src/zone.rs"
        self.replace(
            name,
            'const OPERATION: &str = "describe-instances";',
            'const OPERATION: &str = "describe-spot-price-history";',
        )
        self.fails("The kind 'ec2 describe-spot-price-history'", name)

    def test_a_new_kind_in_a_new_file(self):
        self.append(self.NEW, 'const A: [&str; 2] = ["iam", "list-users"];\n')
        self.fails("'iam list-users'", self.NEW)

    def test_a_pair_written_as_arguments(self):
        self.append(self.NEW, 'fn p(c: &mut Command) {\n    c.arg("configure").arg("list");\n}\n')
        self.fails("'configure list'", self.NEW)

    def test_a_new_file_whose_operation_is_not_a_literal(self):
        self.append(
            self.NEW,
            "fn p(op: &str) {\n    aws.call(&Call {\n        region,\n"
            '        service: "iam",\n        operation: op,\n        args: &[],\n'
            "    });\n}\n",
        )
        self.assertEqual(source_problems(self.root, self.listed), [], "No failure by itself")
        self.assertIn(self.NEW + ":2", scan_source(self.root)[3], "But it is named")
        self.append(self.NEW, 'fn q() {\n    p("list-users");\n}\n')
        self.fails("The word 'list-users'", self.NEW)

    def test_a_word_the_other_rules_cannot_see(self):
        self.append(self.NEW, 'const OP: &str = "terminate-instances";\n')
        self.fails("'terminate-instances'", self.NEW)

    def test_a_new_call_of_the_watcher(self):
        name = "scripts/watch-requests.ps1"
        self.append(name, "\n$x = Invoke-Aws @('sqs', 'purge-queue', '--queue-url', $u)\n")
        self.fails("'sqs purge-queue'", name)

    def test_a_call_of_the_watcher_in_another_form(self):
        self.append("scripts/watch-requests.ps1", "\n$x = Invoke-Aws $arguments\n")
        self.fails("watch-requests.ps1", "cannot be read")

    def test_a_new_action_of_the_host(self):
        name = "box/system/agentspace-ask"
        self.replace(name, '("Action", "Publish")', '("Action", "PublishBatch")')
        self.fails("'sns publish-batch'", name)

    def test_test_code_and_comments_are_left_out(self):
        call = 'const A: [&str; 2] = ["iam", "list-users"];\n'
        for name in (
            "crates/agentspace-operator/src/tests.rs",
            "crates/agentspace-operator/src/zz_tests.rs",
            "crates/agentspace-operator/src/zz/tests/a.rs",
        ):
            self.append(name, call)
        self.append(self.DISK, "\n// " + call + "/* " + call + " */\n#[cfg(test)]\nmod zz {\n    " + call + "}\n")
        self.append("crates/agentspace-operator/src/lib.rs", "\n#[cfg(test)]\nmod zz_helper;\n")
        self.append("crates/agentspace-operator/src/zz_helper.rs", call)
        self.assertEqual(source_problems(self.root, self.listed), [])


class StandInTests(Base):
    """The stand-in is strict: a check that calls wrongly MUST NOT pass against it."""

    def ask(self, *args):
        bench = Bench(self)
        done = subprocess.run(
            [sys.executable, str(bench.program)] + list(args),
            env=bench.env(),
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=60,
        )
        return done.returncode

    def test_strictness(self):
        good = ["ec2", "describe-volumes", "--region", "us-east-1", "--output", "json"]
        self.assertEqual(self.ask(*good), 0)
        for bad in (
            ["ec2", "describe-volumez", "--region", "us-east-1", "--output", "json"],
            good + ["--unknown", "x"],
            ["ec2", "describe-volumes", "--output", "json", "--region", "us-east-1"],
            ["ec2", "describe-volumes", "--region", "us-east-1"],
            ["ec2", "delete-volume", "--region", "us-east-1", "--output", "json"],
            good + ["--profile", "agentspace-run-command"],
            ["configure", "get", "region", "--region", "us-east-1"],
        ):
            self.assertEqual(self.ask(*bad), 252, bad)


class ClassCleanup:
    """What a Bench needs of a test case, for one that a whole class shares."""

    def __init__(self, case):
        self.addCleanup = case.addClassCleanup


class WholeRunTests(Base):
    """One run against a world where only the control is refused, and variations on it."""

    shared = None

    @classmethod
    def whole(cls):
        if cls.shared is None:
            cls.shared = Bench(ClassCleanup(cls), processes=True).run()
        return cls.shared

    def test_lines(self):
        result = self.whole()
        self.clean(result)
        self.assertEqual(result.code, 0, result.brief())
        self.assertRegex(
            result.lines[0],
            r"^Run \d{8}[a-z]{2} in us-east-1, begun \d{1,2}:\d\d(am|pm)\. If this window closes, "
            r"run it again with --clean-up \d{8}[a-z]{2}$",
        )
        self.assertEqual(result.lines[0].count(result.run), 2)
        self.assertRegex(result.lines[1], r"^The newest ACTIVE sign-in is 13 h \d\d min old, made by CLI$")
        # Two words before the long silences, so that nobody closes the window on a host that runs.
        self.assertEqual(
            result.lines[2], "A stack can take many minutes with no line. The run has ended when it says what is left"
        )
        at = result.lines.index("Removing what run {} made, which can take many minutes".format(result.run))
        deleted = next(n for n, line in enumerate(result.lines) if ": cloudformation delete-stack, " in line)
        self.assertLess(at, deleted)
        self.assertGreater(at, next(n for n, line in enumerate(result.lines) if ": iam delete-role, " in line))
        now = time.gmtime()
        assert result.run
        month, day, hour = (int(result.run[at : at + 2]) for at in (0, 2, 4))
        self.assertEqual((month, day), (now.tm_mon, now.tm_mday), "The run is named by the UTC day")
        self.assertIn((now.tm_hour - hour) % 24, (0, 1), "And by the UTC hour")
        cases, odd = result.cases()
        self.assertEqual(odd, [], result.brief())
        phrases = {
            SETTINGS: "from the settings",
            SIGN_IN: "as the sign-in",
            STACKS: "through agentspace-stacks",
            RUN_ROUTE: "through agentspace-run-command",
        }
        for kind, case, route in listed_cases():
            rows = cases.get((kind, case), [])
            self.assertEqual(len(rows), 1, "{}, {}\n{}".format(kind, case, result.brief()))
            verdict, age, phrase, reason = rows[0]
            self.assertEqual(
                (verdict, phrase, reason),
                ("Worked", phrases[route], ""),
                "{}, {}\n{}".format(kind, case, result.brief()),
            )
            self.assertIn(age, OLD_AGES, result.brief())
        count = len(listed_cases())
        summary = [l for l in result.lines if " worked, on a sign-in " in l]
        self.assertEqual(len(summary), 1, result.brief())
        self.assertRegex(
            summary[0],
            r"^{0} of {0} worked, on a sign-in 13 h 05 min old at the start and .+ at the end$".format(count),
        )
        self.assertEqual(len(result.control()), 1, result.brief())
        self.assertTrue(result.control()[0].startswith(REFUSED), result.brief())
        self.assertIn("not authorized", result.control()[0])
        for line in (NO_PROFILE, YOUNG, "Interrupted"):
            self.assertNotIn(line, result.lines)
        self.nothing_left(result)

    def test_calls(self):
        result = self.whole()
        bench = result.bench
        self.assertEqual(result.code, 0, result.brief())
        log = bench.log()
        self.assertEqual([e["args"][:2] for e in log if e["kind"] is None], [], "No usage error")
        listed = {c["kind"] for c in load_list()["calls"]}
        made = {e["kind"] for e in log}
        self.assertEqual(sorted(listed - made), [], "Every listed kind is called")
        self.assertLessEqual(
            made - listed, {"sns list-topics", "iam list-roles", "iam attach-role-policy"}, "Nothing else is"
        )
        self.assertEqual(live_problems(bench), [])

        # A session of its own for every stack call of the role's, and no other call with one.
        sessions = []
        for at, e in enumerate(log):
            stack_call = e["kind"] in STACK_KINDS
            if stack_call and not e["stack"].endswith("-control"):
                self.assertEqual(e["vars"], list(SESSION_VARS), e["args"][:2])
                self.assertEqual(e["mixed"], [], "Nothing is mixed into the session")
                sessions.append(e["session"])
                self.assertEqual(
                    log[at - 1]["args"],
                    [
                        "sts",
                        "assume-role",
                        "--region",
                        "us-east-1",
                        "--output",
                        "json",
                        "--role-arn",
                        role_arn("agentspace-stacks"),
                        "--role-session-name",
                        "agentspace",
                        "--duration-seconds",
                        "3600",
                    ],
                )
                self.assertEqual(
                    log[at - 2]["args"],
                    ["configure", "get", "role_arn", "--profile", "agentspace-stacks"],
                )
            else:
                self.assertEqual(e["vars"], [], e["args"][:2])
                self.assertIn("AWS_ACCOUNT_ID", e["mixed"], "The bench sets what is taken out")
            if e["kind"] == "ssm send-command":
                self.assertEqual(e["args"][4:8], ["--output", "json", "--profile", "agentspace-run-command"])
            elif e["kind"] != "configure get":
                self.assertNotIn("--profile", e["args"], e["args"][:2])
            if e["kind"] == "signin list-sessions":
                self.assertEqual(e["region"], SIGN_IN_REGION)
            elif e["kind"] != "configure get":
                self.assertEqual(e["region"], "us-east-1", e["args"][:2])
        self.assertNotIn("unknown", sessions)
        self.assertEqual(len(sessions), len(set(sessions)), "No session is used twice")

        kinds = [e["kind"] for e in log]
        first_making = min(at for at, k in enumerate(kinds) if k in MAKING)
        for before in (
            "signin list-sessions",
            "sts get-caller-identity",
            "sqs get-queue-url",
            "sns list-topics",
            "cloudformation describe-stacks",
            "ec2 describe-volumes",
            "iam list-roles",
        ):
            self.assertLess(kinds.index(before), first_making, before)
        self.assertEqual(kinds.count("signin list-sessions"), 2, "At the start and the end")

    def test_what_is_made(self):
        result = self.whole()
        bench = result.bench
        self.assertEqual(result.code, 0, result.brief())
        deploys = bench.calls("cloudformation deploy")
        names = [e["stack"] for e in deploys]
        self.assertEqual(
            names,
            [result.name(p) for p in ("-control", "-network", "-network", "-host", "-host", "-requests")],
            "The control, the network twice, the host twice, the requests stack",
        )

        def overrides(e):
            args = e["args"]
            if "--parameter-overrides" not in args:
                return {}
            found = {}
            for word in args[args.index("--parameter-overrides") + 1 :]:
                if word.startswith("--"):
                    break
                key, _, value = word.partition("=")
                found[key] = value
            return found

        made, changed = overrides(deploys[1]), overrides(deploys[2])
        self.assertEqual(made.get("Zone1"), "us-east-1b", "The first zone that offers both types")
        self.assertEqual([made.get("Zone%d" % n) for n in range(2, 7)], [""] * 5)
        self.assertNotIn(changed.get("Zone2"), ("", None, "us-east-1b"))

        host = overrides(deploys[3])
        self.assertEqual(host.get("HostName"), "agentspace-host-" + result.name())
        self.assertEqual(host.get("InstanceType"), "c9g.large")
        self.assertEqual(host.get("CaPublicKey"), "")
        self.assertRegex(host.get("SshPublicKey", ""), r"^ssh-ed25519 [A-Za-z0-9+/=]+( \S+)?$")
        self.assertFalse(deploys[3]["requests_policy"], "Made without the requests policy")
        self.assertEqual(overrides(deploys[4]).get("InstanceType"), "m9g.large")
        self.assertTrue(deploys[4]["requests_policy"], "Changed to the shipped template")

        for e in deploys:
            # The value that the template sets, or the stack's own name where it sets none.
            wanted = [
                v.replace("!Ref HostName", "agentspace-host-" + result.name()) for v in e["template_projects"]
            ] or [e["stack"]]
            self.assertEqual(e["tags"], ["project=" + v for v in wanted], e["stack"])

        offerings = bench.calls("ec2 describe-instance-type-offerings")[0]["args"]
        self.assertEqual(
            offerings[6:],
            ["--location-type", "availability-zone", "--filters", "Name=instance-type,Values=c9g.large,m9g.large"],
        )

        self.assertEqual(len(bench.calls("ec2 create-snapshot")), 1)
        self.assertEqual(len(bench.calls("ec2 delete-snapshot")), 1)
        self.assertEqual(len(bench.calls("ec2 create-volume")), 2)
        restored = bench.calls("ec2 create-volume")[1]["args"]
        self.assertIn("--snapshot-id", restored)
        self.assertEqual(restored[restored.index("--size") + 1], "33")
        volume = bench.calls("ec2 create-volume")[0]["args"]
        for name, value in (
            ("--volume-type", "gp3"),
            ("--size", "32"),
            ("--iops", "16000"),
            ("--throughput", "1000"),
            ("--availability-zone", "us-east-1b"),
        ):
            self.assertEqual(volume[volume.index(name) + 1], value, name)
        self.assertIn("--encrypted", volume)
        tags = " ".join(volume)
        self.assertIn(result.name("-disk"), tags)
        self.assertIn("agentspace-project", tags)
        self.assertIn("{Key=agentspace-host,Value=aws-age-check}", tags)
        change = bench.calls("ec2 modify-instance-attribute")[0]["args"]
        self.assertEqual(change[change.index("--instance-type") + 1], "Value=m9g.large")
        resize = bench.calls("ec2 modify-volume")[0]["args"]
        self.assertEqual(resize[resize.index("--size") + 1], "33")
        for e in bench.calls():
            for flag in ("--role-name", "--policy-name"):
                if flag in e["args"]:
                    self.assertEqual(e["args"][e["args"].index(flag) + 1], result.name(), flag)
        for kind, words in (("iam create-role", "us-east-1"), ("iam update-role", "us-east-1, changed")):
            args = bench.calls(kind)[0]["args"]
            self.assertEqual(args[args.index("--description") + 1], ROLE_WORDS + words)

    def test_a_request_that_was_dropped_is_sent_again(self):
        sent = [e["args"][-1] for e in self.whole().bench.calls("sns publish")]
        self.assertEqual(len(sent), 2)
        self.assertEqual(len(set(sent)), 2, "Each with a deduplication ID of its own")

    def test_the_change_of_the_disk_is_read_to_its_end(self):
        self.assertEqual(growth_problems(self.whole()), [])

    def test_the_attached_policy_is_there_for_one_call(self):
        log = [e for e in self.whole().bench.log() if e["kind"] != "configure get"]
        at = next(n for n, e in enumerate(log) if e["kind"] == "iam attach-role-policy")
        self.assertEqual(
            [e["kind"].split(" ")[1] for e in log[at - 1 : at + 4]],
            [
                "list-role-policies",
                "attach-role-policy",
                "list-attached-role-policies",
                "detach-role-policy",
                "delete-role-policy",
            ],
            "On while the policy that denies everything is there, and off after one read",
        )
        arn = "arn:" + "aws:iam::aws:policy/AmazonSSMReadOnlyAccess"
        for e in (log[at], log[at + 2]):
            self.assertEqual(e["args"][-2:], ["--policy-arn", arn])


class VariedRunTests(Base):
    """A whole run against another template, region or settings file."""

    def test_the_shipped_template_without_one_requests_policy_fails_in_words(self):
        bench = Bench(self)
        bench.plant("- PolicyName: agentspace-requests", "- PolicyName: renamed", "infra/agentspace.yaml")
        result = bench.run()
        self.clean(result)
        self.assertEqual(result.code, 1, result.brief())
        self.assertNotIn("Worked", result.verdict("cloudformation deploy", "a host's stack made"))
        self.assertIn(
            "agentspace-requests",
            " ".join(result.reason("cloudformation deploy", "a host's stack made")),
            result.brief(),
        )
        self.nothing_left(result)

    def test_another_region(self):
        bench = Bench(self)
        result = bench.run("--region", "eu-west-1")
        self.clean(result)
        self.assertEqual(result.code, 0, result.brief())
        self.assertTrue(result.lines[0].endswith("--clean-up {} --region eu-west-1".format(result.run)), result.brief())
        regions = {e["region"] for e in bench.calls() if e["kind"] not in ("configure get", "signin list-sessions")}
        self.assertEqual(regions, {"eu-west-1"})
        self.nothing_left(result, "eu-west-1")

    def test_no_run_command_profile(self):
        bench = Bench(self, run_command=False)
        result = bench.run()
        self.assertEqual(result.code, 0, result.brief())
        self.assertNotIn("--profile", bench.calls("ssm send-command")[0]["args"])
        cases, _ = result.cases()
        for (kind, _case), rows in cases.items():
            if kind == "ssm send-command":
                self.assertEqual(rows[0][2], "as the sign-in", result.brief())
        self.nothing_left(result)


class NewCallTests(Base):
    """The calls that #0604 and #0607 bring, and the words for a region that is full."""

    ATTACH_FAULT = {
        "kind": "iam attach-role-policy",
        "do": "error",
        "code": "LimitExceeded",
        "message": "Too many policies",
    }

    def test_an_attach_that_fails(self):
        result = Bench(self, faults=[self.ATTACH_FAULT]).run()
        self.clean(result)
        self.assertEqual(attached_problems(result), [], result.brief())
        self.assertEqual(result.verdict("iam list-attached-role-policies"), ["Worked"], result.brief())
        self.assertEqual(result.verdict("iam delete-role-policy"), ["Worked"], result.brief())
        self.assertEqual(result.code, 1, result.brief())
        self.nothing_left(result)

    def test_nothing_is_attached_to_a_role_without_the_denial(self):
        bench = Bench(self, faults=[{"kind": "iam put-role-policy", "do": "error", "code": "Odd", "message": "no"}])
        result = bench.run()
        self.assertEqual(bench.calls("iam attach-role-policy"), [], result.brief())
        self.assertEqual(result.verdict("iam detach-role-policy"), ["Not made"], result.brief())
        self.nothing_left(result)

    REFUSED_DETACH = {"kind": "iam detach-role-policy", "do": "error", "code": "AccessDenied", "message": "no"}

    def test_the_denial_stays_while_the_attached_policy_does(self):
        bench = Bench(self, faults=[self.REFUSED_DETACH])
        result = bench.run()
        self.clean(result)
        self.assertEqual(result.verdict("iam detach-role-policy"), ["Refused"], result.brief())
        self.assertEqual(result.verdict("iam delete-role-policy"), ["Not made"], result.brief())
        self.assertEqual(bench.calls("iam delete-role-policy"), [])
        role = bench.state()["roles"][result.name()]
        self.assertEqual((list(role["policies"]), len(role["attached"])), ([result.name()], 1))
        self.assertEqual(not_removed_problems(result, result.name()), [], result.brief())

    def test_a_change_of_a_disk_that_fails(self):
        result = Bench(
            self,
            faults=[
                {
                    "kind": "ec2 describe-volumes-modifications",
                    "do": "answer",
                    "value": {"VolumesModifications": [{"ModificationState": "failed"}]},
                }
            ],
        ).run()
        kind = "ec2 describe-volumes-modifications"
        self.assertEqual(result.verdict(kind), ["Failed"], result.brief())
        self.assertIn("failed", result.reason(kind)[0])
        self.nothing_left(result)

    FULL = {
        "kind": "cloudformation deploy",
        "stack": "-network",
        "do": "deploy_fail",
        "message": "The maximum number of VPCs has been reached. (Service: Ec2)",
    }

    def test_a_region_with_no_room_for_a_network(self):
        for fault, words in (
            (self.FULL, "The maximum number of VPCs has been reached"),
            (dict(self.FULL, do="error", code="VpcLimitExceeded", message="Five are there"), "Five are there"),
        ):
            with self.subTest(words=words):
                result = Bench(self, faults=[fault]).run()
                self.clean(result)
                self.assertEqual(no_room_problems(result, words), [], result.brief())
                self.assertEqual(result.code, 1, result.brief())
                self.nothing_left(result)


class LeftBeforeTests(Base):
    """What an earlier run left is named, and stops the next run before it makes anything."""

    A, B, C, ODD = "12260101ab", "12250303cd", "12240505ef", "agentspace-check-by-hand"
    # Known by a role alone: its words name another region, this one, and none of the known form.
    D, E, F = "12230707ij", "12220808kl", "12210909mn"
    # Known by what CloudFormation left of a host's stack.
    G = "12201010op"

    def bench(self, region="us-east-1"):
        bench = Bench(self)
        stack = dict(live_things()["stacks"][SOMEBODYS], region=region)
        role = a_role()
        own = "agentspace-check-"

        def volume(name, project):
            return a_volume(name, project, region=region)

        bench.add(
            stacks={
                own + self.A + "-host": stack,
                self.ODD: stack,
                own + "12200202zz-host": dict(stack, status="DELETE_COMPLETE"),
            },
            volumes={
                resource_id("vol", 9101): volume(own + self.A + "-disk", own + self.A),
                resource_id("vol", 9102): volume(own + self.B + "-disk", own + self.B),
                resource_id("vol", 9103): volume("other", own + "12230606gh"),
            },
            roles={
                own + self.C: role,
                own + self.A + "-odd": role,
                "x-" + own + self.B: role,
                own + "AKIA" + "IOSFODNN7EXAMPLE": role,
                own + self.D: a_role(description=ROLE_WORDS + "eu-west-1, changed"),
                own + self.E: a_role(description=ROLE_WORDS + "us-east-1"),
                own + self.F: a_role(description=ROLE_WORDS + "eu-west-1 & more"),
                own + self.A + "-host" + HOST_ROLE_END: role,
                own + self.G + "-host" + HOST_ROLE_END: role,
            },
        )
        return bench

    HEAD = "Run {} left something, or is still under way. Once it has ended, run this with --clean-up {}"
    LAST = "Things of an earlier run are there, so nothing was made"

    UNSAID = " and the --region its first line gave, if any"

    def lines(self):
        odd = "The {} {} is of no run that --clean-up knows, so a person MUST look at it"
        return [
            odd.format("stack", self.ODD),
            odd.format("role", "agentspace-check-" + self.A + "-odd"),
            odd.format("disk", "agentspace-check-12230606gh"),
            self.HEAD.format(self.A, self.A),
            self.HEAD.format(self.B, self.B),
            self.HEAD.format(self.C, self.C) + self.UNSAID,
            self.HEAD.format(self.D, self.D) + " --region eu-west-1",
            self.HEAD.format(self.E, self.E),
            self.HEAD.format(self.F, self.F) + self.UNSAID,
            self.HEAD.format(self.G, self.G) + self.UNSAID,
            self.LAST,
        ]

    def test_a_foreign_disk_needs_inspection_instead_of_repeated_clean_up(self):
        bench = Bench(self)
        project = "agentspace-check-" + self.A
        disk = a_volume(project + "-disk", project)
        disk["tags"]["agentspace-host"] = "other"
        bench.add(volumes={resource_id("vol", 9101): disk})
        result = bench.run()
        self.clean(result)
        self.assertEqual(result.last, self.LAST)
        self.assertIn("a person MUST look at it", result.out)
        self.assertNotIn("--clean-up " + self.A, result.out)

    def test_a_disk_on_its_way_out_stops_no_run(self):
        """AWS showed a deleted disk as deleting for more than half an hour, on 2026-12-31."""
        project = "agentspace-check-" + self.A
        for state, code in (("deleting", 0), ("available", 2)):
            with self.subTest(state=state):
                bench = Bench(self)
                disk = a_volume(project + "-disk", project, state=state)
                disk["tags"]["agentspace-host"] = "aws-age-check"
                bench.add(volumes={resource_id("vol", 9101): disk})
                self.assertEqual(bench.run().code, code)

    def test_what_earlier_runs_left(self):
        bench = self.bench()
        before = bench.state()
        result = bench.run()
        self.clean(result)
        self.assertEqual(left_before_problems(result, *self.lines()), [], result.brief())
        self.assertEqual(result.last, self.LAST)
        self.assertEqual([l for l in result.lines if "12200202zz" in l], [], "One that is deleted")
        self.assertNotIn("IOSFODNN7", result.out, "Somebody's text is masked")
        self.assertEqual(result.out.count(" is of no run that "), 4, "A host's own role is of its run")
        for key in ("stacks", "volumes", "roles"):
            self.assertEqual(bench.state()[key], before[key], "Nothing is changed")

    def test_another_region_is_named(self):
        result = self.bench("eu-west-1").run("--region", "eu-west-1")
        for run in (self.B, self.D):
            self.assertIn(self.HEAD.format(run, run) + " --region eu-west-1", result.lines)
        self.assertIn(self.HEAD.format(self.E, self.E), result.lines, "Its role names the default")

    LOOKS = (
        ("cloudformation describe-stacks", "Stacks"),
        ("ec2 describe-volume-status", "VolumeStatuses"),
        ("ec2 describe-volumes", "Volumes"),
        ("iam list-roles", "Roles"),
    )
    UNREAD = "What an earlier run left could not be looked for, so nothing was made: "

    def test_a_look_that_fails(self):
        for kind, member in self.LOOKS:
            for fault in (
                {"do": "error", "code": "AccessDenied", "message": "no"},
                {"do": "answer", "value": "not json {"},
                {"do": "answer", "value": {member: 5}},
                {"do": "answer", "value": {member: [{"Odd": SOMEBODYS}]}},
            ):
                with self.subTest(kind=kind, fault=fault):
                    result = Bench(self, faults=[dict(fault, kind=kind)]).run()
                    self.clean(result)
                    self.assertEqual(left_before_problems(result), [], result.brief())
                    self.assertTrue(result.last.startswith(self.UNREAD), result.brief())

    def test_clean_up_does_not_look_for_other_runs(self):
        bench = self.bench()
        result = bench.run("--clean-up", self.A)
        self.clean(result)
        self.assertEqual((result.code, result.last), (0, ALL_GONE.format(self.A, "us-east-1")), result.brief())
        self.assertEqual(bench.calls("iam list-roles"), [])
        text = json.dumps(bench.state())
        self.assertNotIn(self.A + "-host", text)
        self.assertNotIn(self.A + "-disk", text)
        self.assertIn(self.B + "-disk", text, "The other runs' things stay")


class RefusalTests(Base):
    def refused_role(self, bench):
        result = bench.run()
        self.clean(result)
        self.assertEqual(no_fallback_problems(result), [], result.brief())
        self.assertEqual(
            result.verdict("cloudformation deploy", "the requests stack made"), ["Refused"], result.brief()
        )
        self.assertEqual(result.verdict("cloudformation deploy", "a host's stack made"), ["Not made"], result.brief())
        self.assertTrue(result.reason("cloudformation deploy", "a host's stack made")[0])
        self.assertEqual(result.verdict("iam create-role"), ["Worked"], result.brief())
        self.nothing_left(result)

    ROLE_FAULT = {
        "kind": "sts assume-role",
        "do": "error",
        "code": "AccessDenied",
        "message": "User is not authorized to perform: sts:AssumeRole",
    }

    def test_a_refused_role(self):
        self.refused_role(Bench(self, faults=[self.ROLE_FAULT]))

    def test_a_half_made_profile(self):
        text = Bench.usual_settings(False, True) + "\n[profile agentspace-stacks]\n"
        self.refused_role(Bench(self, settings=text))

    def test_refused_stacks(self):
        bench = Bench(
            self,
            faults=[
                {
                    "kind": "cloudformation deploy",
                    "session": True,
                    "do": "error",
                    "code": "AccessDenied",
                    "message": "User is not authorized to do that",
                }
            ],
        )
        result = bench.run()
        self.clean(result)
        self.assertEqual(result.code, 1, result.brief())
        for case in ("a network's stack made", "the requests stack made"):
            self.assertEqual(result.verdict("cloudformation deploy", case), ["Refused"], result.brief())
        for kind in ("iam delete-role", "sts get-caller-identity"):
            self.assertEqual(result.verdict(kind), ["Worked"], result.brief())
        self.assertEqual(result.verdict("ec2 create-volume"), ["Not made", "Not made"], result.brief())
        for kind in ("ec2 create-snapshot", "ssm send-command", "sns publish"):
            self.assertEqual(result.verdict(kind), ["Not made"], result.brief())
        cases, _ = result.cases()
        self.assertEqual(len(cases), len(listed_cases()), result.brief())
        self.nothing_left(result)

    PHRASES = [
        ("sts get-caller-identity", "AccessDenied", "no"),
        ("ec2 create-tags", "UnauthorizedOperation", "You are not allowed."),
        ("ec2 modify-instance-attribute", "UnauthorizedOperation", "no"),
        ("ec2 modify-volume", "InvalidClientTokenId", "no"),
        ("cloudformation describe-stack-events", "UnrecognizedClientException", "no"),
        ("ec2 start-instances", "AuthFailure", "no"),
        ("iam get-role", "ExpiredToken", "no"),
        ("iam get-role-policy", "Odd", "The security token included in the request is invalid."),
        ("iam update-assume-role-policy", "Odd", "The security token in the request is expired"),
        ("iam list-role-policies", "Odd", "That user is NOT AUTHORIZED to do it"),
        (
            "ssm start-session",
            None,
            "Unable to locate credentials. You can configure credentials by running aws configure.",
        ),
    ]
    PHRASES_TOO = [
        ("sts get-caller-identity", "Odd", "accessdenied for you"),
        ("ec2 create-tags", None, "Your session has ended. Please reauthenticate using aws login."),
    ]

    def phrases(self, table, extra=()):
        faults = []
        for kind, code, message in list(table) + list(extra):
            rule = {"kind": kind, "do": "error", "message": message, "code": code}
            if kind in ("iam list-role-policies", "iam get-role"):
                # The removal reads these too, and a look-up that fails counts as not removed.
                rule.update(first=1, last=1)
            faults.append(rule)
        result = Bench(self, faults=faults).run()
        self.clean(result)
        self.assertEqual(result.code, 1, result.brief())
        for kind, code, _message in table:
            self.assertEqual(result.verdict(kind), ["Refused"], "{} {}\n{}".format(kind, code, result.brief()))
        return result

    def test_each_phrase_of_a_refusal(self):
        self.phrases(self.PHRASES)

    def test_a_refusal_in_any_case_and_a_failure_that_is_none(self):
        result = self.phrases(self.PHRASES_TOO, [("iam get-role", "ValidationError", "The name is too long")])
        self.assertEqual(result.verdict("iam get-role"), ["Failed"], result.brief())
        self.assertIn("The name is too long", result.reason("iam get-role")[0])
        self.nothing_left(result)

    def test_a_run_command_that_ends_access_denied(self):
        bench = Bench(
            self,
            faults=[
                {
                    "kind": "ssm get-command-invocation",
                    "do": "answer",
                    "value": {"Status": "Failed", "StatusDetails": "AccessDenied"},
                }
            ],
        )
        result = bench.run()
        self.assertEqual(result.code, 1, result.brief())
        self.assertIn(
            "Refused", result.verdict("ssm send-command") + result.verdict("ssm get-command-invocation"), result.brief()
        )
        self.nothing_left(result)

    def test_a_repeated_read_that_was_once_refused_is_refused(self):
        bench = Bench(
            self,
            faults=[
                {
                    "kind": "ssm describe-instance-information",
                    "do": "error",
                    "code": "AccessDenied",
                    "message": "no",
                    "first": 1,
                    "last": 1,
                }
            ],
        )
        result = bench.run()
        self.assertEqual(result.verdict("ssm describe-instance-information"), ["Refused"], result.brief())
        self.assertEqual(result.code, 1, result.brief())
        self.nothing_left(result)

    def test_answers_that_are_not_what_was_asked(self):
        # Each of these is asked once, so its case is what that answer came to.
        for kind, value in (
            ("ec2 describe-availability-zones", "not json {"),
            ("ec2 describe-instance-type-offerings", {"InstanceTypeOfferings": 5}),
            ("ssm get-parameter", {"Parameter": []}),
        ):
            with self.subTest(kind=kind):
                bench = Bench(self, faults=[{"kind": kind, "do": "answer", "value": value}])
                result = bench.run()
                self.clean(result)
                self.assertEqual(result.code, 1, result.brief())
                self.assertNotIn("Unexpected error", result.out)
                self.assertEqual(result.verdict(kind), ["Failed"], result.brief())
                self.nothing_left(result)

    def test_a_call_that_does_not_end(self):
        bench = Bench(self, faults=[{"kind": "sts get-caller-identity", "do": "hang", "seconds": 60}])
        began = time.time()
        result = bench.run(seconds="5")
        self.assertLess(time.time() - began, 55, "The bound ended it")
        self.assertEqual(result.verdict("sts get-caller-identity"), ["Failed"], result.brief())
        self.assertEqual(result.code, 1, result.brief())
        self.nothing_left(result)


class WaitTests(Base):
    """What a host or a queue is not ready for yet MUST NOT spend a run that waited a day."""

    @staticmethod
    def ends(status, detail, **more):
        return dict(
            {
                "kind": "ssm get-command-invocation",
                "do": "answer",
                "value": {"Status": status, "StatusDetails": detail},
            },
            **more,
        )

    def test_a_host_that_comes_back_late(self):
        # Four commands are lost, each in its own way, and nine sessions find no agent.
        lost = (
            ("Failed", "Undeliverable"),
            ("TimedOut", "DeliveryTimedOut"),
            ("Failed", "Terminated"),
            ("Cancelled", "Cancelled"),
        )
        bench = Bench(
            self,
            faults=[self.ends(*pair, last=1) for pair in lost]
            + [{"kind": "ssm start-session", "do": "error", "code": "TargetNotConnected", "message": "no", "last": 9}],
        )
        result = bench.run()
        self.assertEqual(result.code, 0, result.brief())
        self.assertEqual(len(bench.calls("ssm send-command")), 5)
        self.assertEqual(len(bench.calls("ssm start-session")), 10)
        self.nothing_left(result)

    def test_a_command_that_never_comes_through(self):
        for end, sends, verdict in (
            (("TimedOut", "Execution Timed Out"), 5, "Failed"),
            (("Failed", "Failed"), 1, "Failed"),
            (("Cancelled", "AccessDenied"), 1, "Failed"),
        ):
            with self.subTest(end=end):
                bench = Bench(self, faults=[self.ends(*end)])
                result = bench.run()
                self.assertEqual(result.verdict("ssm send-command"), [verdict], result.brief())
                self.assertIn(end[1], result.reason("ssm send-command")[0])
                self.assertEqual(len(bench.calls("ssm send-command")), sends)
                self.assertEqual(result.code, 1, result.brief())

    def test_a_queue_that_never_lets_the_topic_in(self):
        bench = Bench(self)
        bench.change(denied=99)
        result = bench.run()
        self.assertEqual(result.verdict("sqs receive-message"), ["Failed"], result.brief())
        self.assertEqual(result.verdict("sns publish"), ["Worked"], result.brief())
        self.assertEqual([len(bench.calls(k)) for k in ("sns publish", "sqs receive-message")], [6, 6])
        self.nothing_left(result)


class HalfMadeTests(Base):
    def test_rollback_complete(self):
        bench = Bench(
            self,
            faults=[
                {
                    "kind": "cloudformation deploy",
                    "stack": "-host",
                    "do": "deploy_fail",
                    "message": "The instance type is not supported here",
                    "first": 1,
                    "last": 1,
                }
            ],
        )
        result = bench.run()
        self.clean(result)
        self.assertEqual(result.code, 1, result.brief())
        self.assertEqual(result.verdict("cloudformation deploy", "a host's stack made"), ["Failed"], result.brief())
        reason = result.reason("cloudformation deploy", "a host's stack made")[0]
        self.assertIn("The instance type is not supported here", reason, "The oldest event's")
        self.assertNotIn("cancelled", reason)
        self.assertEqual(result.verdict("ec2 create-volume"), ["Not made", "Not made"], result.brief())
        self.assertEqual(result.verdict("iam create-role"), ["Worked"], result.brief())
        self.nothing_left(result)

    def delete_failed(self, bench):
        result = bench.run()
        self.clean(result)
        self.assertEqual(not_removed_problems(result, result.name("-host")), [], result.brief())
        self.assertIn(result.name("-network"), result.last, result.brief())
        self.assertNotIn(result.name("-requests"), result.last)
        self.assertNotIn("Worked", result.verdict("cloudformation delete-stack", "a host's stack"), result.brief())
        return result

    DELETE_FAULT = {"kind": "cloudformation delete-stack", "stack": "-host", "do": "delete_fail"}

    def test_delete_failed(self):
        bench = Bench(self, faults=[self.DELETE_FAULT])
        result = self.delete_failed(bench)
        tries = [
            e["session"] is not None
            for e in bench.calls("cloudformation delete-stack")
            if e["stack"] == result.name("-host")
        ]
        self.assertIn(False, tries, "Tried once as the sign-in")
        self.assertIn(True, tries)

    def test_a_delete_refused_through_the_role_is_tried_as_the_sign_in(self):
        bench = Bench(
            self,
            faults=[
                {
                    "kind": "cloudformation delete-stack",
                    "session": True,
                    "do": "error",
                    "code": "AccessDenied",
                    "message": "no",
                }
            ],
        )
        result = bench.run()
        self.assertEqual(result.code, 1, result.brief())
        self.assertEqual(result.verdict("cloudformation delete-stack", "a host's stack"), ["Refused"], result.brief())
        self.nothing_left(result)

    def test_a_rollback_is_asked_of_a_stack_that_is_not_stuck(self):
        """AWS's word that the stack is in no state for it shows that the call is allowed. A refusal, a rollback
        that AWS took, and any other failure are no such thing."""
        kind = "cloudformation continue-update-rollback"
        for fault, verdict in (
            (None, "Worked"),
            ({"do": "error", "code": "AccessDenied", "message": "no"}, "Refused"),
            ({"do": "error", "code": "Throttling", "message": "Rate exceeded"}, "Failed"),
            ({"do": "taken"}, "Failed"),
        ):
            bench = Bench(self, faults=[{"kind": kind, **fault}] if fault else [])
            result = bench.run()
            self.assertEqual(result.verdict(kind), [verdict], result.brief())
            self.assertEqual(result.code, 0 if verdict == "Worked" else 1, result.brief())
            asked = [e["args"][-2:] for e in bench.calls(kind)]
            self.assertEqual(asked, [["--stack-name", result.name("-host")]])
            self.nothing_left(result)

    def test_a_volume_that_will_not_go(self):
        result = self.stuck_volume(Bench(self, faults=[self.VOLUME_FAULT]))
        self.assertEqual(not_removed_problems(result, result.name("-disk")), [], result.brief())
        self.assertNotIn("Worked", result.verdict("ec2 delete-volume"))

    VOLUME_FAULT = {"kind": "ec2 delete-volume", "do": "error", "code": "VolumeInUse", "message": "no"}

    def stuck_volume(self, bench):
        result = bench.run()
        self.clean(result)
        self.assertEqual(bench.left(), ["volume"], result.brief())
        return result

    def test_clean_up_after_a_run_that_left_something(self):
        bench = Bench(self, faults=[self.VOLUME_FAULT])
        first = self.stuck_volume(bench)
        bench.faults([])
        result = bench.run("--clean-up", first.run)
        self.clean(result)
        self.assertEqual(result.code, 0, result.brief())
        self.nothing_left(result)

    def killed_at(self, kind):
        result, before = self.cleaned_after_a_kill(Bench(self), kind)
        self.assertEqual(result.code, 0, result.brief())
        self.nothing_left(result)
        made = [
            e["kind"]
            for e in result.bench.log()[before:]
            if e["kind"] in MAKING and e["kind"] != "cloudformation delete-stack"
        ]
        self.assertEqual(made, [], "A clean-up makes nothing")
        return result, before

    def cleaned_after_a_kill(self, bench, kind):
        """The clean-up of a run killed in its first `kind`, and how many calls came before it."""
        bench.faults([{"kind": kind, "do": "hang"}])
        process = bench.start()
        bench.mark("hang", process)
        process.kill()
        process.wait()
        self.assertEqual(running(bench.aws), 1, "The call outlives the run that is killed")
        self.assertEqual(end_all(bench.aws), 0)
        first = Result(bench, -9)
        self.assertTrue(first.run, "The first line was flushed before the run was killed")
        self.assertTrue(bench.left(), "The killed run left something")
        bench.faults([])
        before = len(bench.log())
        result = bench.run("--clean-up", first.run)
        self.clean(result)
        return result, before

    def test_clean_up_of_a_run_killed_with_a_volume(self):
        self.killed_at("ec2 modify-volume")

    def test_clean_up_of_a_run_killed_with_a_role(self):
        self.killed_at("iam update-assume-role-policy")

    def test_clean_up_of_a_run_killed_with_an_attached_policy(self):
        result, before = self.killed_at("iam list-attached-role-policies")
        # Its settings and the look at the run's region change nothing.
        first = next(e for e in result.bench.log()[before:] if e["kind"] not in ("configure get", "iam get-role"))
        self.assertEqual(first["kind"], "iam detach-role-policy", "Before the stacks, not after them")

    def test_a_first_delete_that_failed_is_said(self):
        why = "A made-up reason for arn:" + "aws:iam::" + ACCOUNT + ":role/x " + "word " * 80
        result = Bench(self, faults=[dict(self.DELETE_FAULT, last=1, message=why)]).run()
        self.clean(result)
        self.assertEqual(result.code, 0, result.brief())
        at = next(n for n, l in enumerate(result.lines) if ": cloudformation delete-stack, a host's" in l)
        self.assertTrue(result.lines[at].startswith("Worked, "), result.brief())
        head = "The first delete of {} failed: ".format(result.name("-host"))
        said = result.lines[at + 1]
        self.assertTrue(said.startswith(head + "A made-up reason for <...> word"), result.brief())
        self.assertLessEqual(len(said), len(head) + 300)
        self.assertEqual(result.out.count("The first delete of "), 1)
        self.nothing_left(result)


class CleanUpTests(Base):
    """--clean-up of a run whose things are put there, so that each rule of the removal has one case."""

    RUN = "12270101ab"
    OWN = "agentspace-check-" + RUN
    VOLUME = resource_id("vol", 9201)
    ATTACHED = {"attachment": {"instance": resource_id("i", 9202), "device": "/dev/sdf"}, "state": "in-use"}
    READ_ONLY = "arn:" + "aws:iam::aws:policy/AmazonSSMReadOnlyAccess"

    def cleaned(self, faults=(), args=(), bench=None, **things):
        bench = bench or Bench(self, faults=faults)
        bench.add(**things)
        result = bench.run("--clean-up", self.RUN, *args)
        self.clean(result)
        return result

    def all_gone(self, result, region="us-east-1"):
        self.assertEqual(result.code, 0, result.brief())
        self.nothing_left(result, region)

    def a_disk(self, **more):
        return {self.VOLUME: a_volume(self.OWN + "-disk", self.OWN, **more)}

    def a_run_role(self, **more):
        return {self.OWN: a_role(policies={self.OWN: {}}, **more)}

    def test_nothing_there(self):
        result = self.cleaned()
        self.assertEqual(result.code, 1, result.brief())
        self.assertEqual(result.last, NONE_FOUND.format(self.RUN, "us-east-1"), result.brief())

    def test_another_region_than_the_runs(self):
        result = self.cleaned(volumes=self.a_disk(region="eu-west-1"))
        self.assertEqual(result.code, 1, result.brief())
        self.assertEqual(result.last, NONE_FOUND.format(self.RUN, "us-east-1"), result.brief())
        self.assertEqual(result.bench.left(), ["volume"])
        result = self.cleaned(args=("--region", "eu-west-1"), bench=result.bench)
        self.all_gone(result, "eu-west-1")

    def test_a_role_of_another_region_is_kept(self):
        # It is the one trace of what the run left there.
        words = "agentspace's check of its AWS calls, in eu-west-1"
        bench = Bench(self)
        for description in (words, words + ", changed"):
            result = self.cleaned(bench=bench, roles=self.a_run_role(description=description))
            self.assertEqual(result.code, 2, result.brief())
            self.assertEqual(
                result.last,
                "Run {0} was in eu-west-1, so nothing was removed. Run this again with "
                "--clean-up {0} --region eu-west-1".format(self.RUN),
                result.brief(),
            )
            self.assertEqual(bench.left(), ["role " + self.OWN], result.brief())
        self.all_gone(self.cleaned(args=("--region", "eu-west-1"), bench=bench), "eu-west-1")

    def test_a_disk_that_something_holds_is_detached(self):
        self.all_gone(self.cleaned(volumes=self.a_disk(**self.ATTACHED)))

    def test_a_named_disk_of_this_run_is_removed(self):
        disks = self.a_disk(**self.ATTACHED)
        disks[self.VOLUME]["tags"]["agentspace-host"] = "aws-age-check"
        self.all_gone(self.cleaned(volumes=disks))

    def test_a_sibling_or_malformed_host_tag_prevents_even_a_detach(self):
        for host in ("build", "", "architect", "bad--name"):
            with self.subTest(host=host):
                disks = self.a_disk(**self.ATTACHED)
                disks[self.VOLUME]["tags"]["agentspace-host"] = host
                result = self.cleaned(volumes=disks, roles=self.a_run_role())
                self.assertEqual(result.code, 1)
                self.assertIn("A person MUST inspect", result.last)
                self.assertFalse(result.bench.calls("ec2 detach-volume"))
                self.assertFalse(result.bench.calls("ec2 delete-volume"))
                self.assertTrue(result.bench.state()["volumes"][self.VOLUME] == disks[self.VOLUME])

    def test_a_disk_of_another_name_is_left_as_it_is(self):
        # Only a disk with both of this run's tags is its own, and a detach is a change too.
        disks = {self.VOLUME: a_volume("somebody", self.OWN, **self.ATTACHED)}
        result = self.cleaned(volumes=disks)
        self.assertEqual(result.bench.state()["volumes"][self.VOLUME], disks[self.VOLUME], result.brief())
        self.assertNotIn("Unexpected error", result.out)

    def test_a_role_with_both_its_policies(self):
        self.all_gone(self.cleaned(roles=self.a_run_role(attached=[self.READ_ONLY])))

    def test_a_detach_that_is_refused(self):
        # With the policy on, the denial stays; with it seen off, the role goes.
        fault = NewCallTests.REFUSED_DETACH
        self.all_gone(self.cleaned(faults=[fault], roles=self.a_run_role()))
        result = self.cleaned(faults=[fault], roles=self.a_run_role(attached=[self.READ_ONLY]))
        self.assertEqual(result.bench.calls("iam delete-role-policy"), [])
        self.assertEqual(not_removed_problems(result, self.OWN), [], result.brief())

    def test_a_disk_conflict_and_a_failed_role_removal_are_both_said(self):
        disks = self.a_disk()
        disks[self.VOLUME]["tags"]["agentspace-host"] = "build"
        result = self.cleaned(
            volumes=disks, faults=[NewCallTests.REFUSED_DETACH], roles=self.a_run_role(attached=[self.READ_ONLY])
        )
        self.assertEqual(result.code, 1)
        self.assertIn("A person MUST inspect", result.out)
        self.assertIn("--clean-up", result.last)
        self.assertFalse(result.bench.calls("ec2 delete-volume"))

    def test_a_role_that_cannot_be_looked_up_is_not_gone(self):
        # AWS refuses every look and every delete of it, and says nothing of whether it is there.
        faults = [
            {"kind": "iam " + operation, "do": "error", "code": "AccessDenied", "message": "no"}
            for operation in ("get-role", "delete-role")
        ]
        result = self.cleaned(faults=faults, roles=self.a_run_role())
        self.assertEqual(not_removed_problems(result, self.OWN), [], result.brief())

    def test_a_role_that_is_not_listed_at_first(self):
        # The look at its region and both looks of the first round miss it, so the look at the end and the second
        # round are what find it. A look that asked once would miss it there too.
        self.all_gone(
            self.cleaned(
                faults=[{"kind": "iam get-role", "do": "error", "code": "NoSuchEntity", "message": "no", "last": 3}],
                roles=self.a_run_role(),
            )
        )

    def test_a_look_up_that_fails_counts_as_not_removed(self):
        result = self.cleaned(
            faults=[
                {
                    "kind": "cloudformation describe-stacks",
                    "do": "error",
                    "code": "Throttling",
                    "message": "Rate exceeded",
                }
            ]
        )
        self.assertEqual(result.code, 1, result.brief())
        self.assertTrue(result.last.startswith("Not removed: "), result.brief())


class GuardTests(Base):
    FOREIGN = "vol-0" + "f" * 16

    def foreign_volume(self, bench):
        bench.add(
            volumes={
                self.FOREIGN: a_volume("agentspace-check-01010101zz-disk", "agentspace-check-01010101zz", any=True)
            }
        )
        result = bench.run("--clean-up", "12270101ab")
        self.clean(result)
        return result

    def test_a_snapshot_of_another_project_or_host_is_never_deleted(self):
        for project, host in (("someone-else", "aws-age-check"), ("agentspace-check-12270101ab", "not-this-host")):
            with self.subTest(host=host):
                bench = Bench(self)
                tags = {
                    "Name": project + "-disk",
                    "agentspace-project": project,
                    "agentspace-host": host,
                    "agentspace-copy": "age-check",
                    "agentspace-name": "age-check",
                    "agentspace-platform": "linux/arm64",
                }
                bench.add(
                    snapshots={
                        resource_id("snap", 99): {
                            "tags": tags,
                            "any": True,
                            "region": "us-east-1",
                            "state": "completed",
                            "source": self.FOREIGN,
                        }
                    }
                )
                result = bench.run("--clean-up", "12270101ab")
                self.assertTrue(bench.calls("ec2 describe-snapshots"), result.brief())
                self.assertFalse(bench.calls("ec2 delete-snapshot"), result.brief())
                self.assertTrue(bench.state()["snapshots"])

    def test_another_runs_volume_is_never_deleted(self):
        result = self.foreign_volume(Bench(self))
        self.assertEqual(guard_problems(result, self.FOREIGN), [], result.brief())

    def test_a_policy_this_run_did_not_name_is_never_deleted(self):
        bench = Bench(self)
        bench.change(foreign_policy=True)
        result = bench.run()
        self.clean(result)
        deleted = [e["args"] for e in bench.calls("iam delete-role-policy") if "somebody-elses" in e["args"]]
        self.assertEqual(deleted, [], result.brief())
        self.assertEqual(not_removed_problems(result, result.name()), [], result.brief())


class AgeTests(Base):
    def unread(self, faults=(), settings=None, items=None):
        bench = Bench(self, faults=faults, settings=settings)
        if items is not None:
            bench.change(sign_ins=items)
        result = bench.run()
        self.clean(result)
        self.assertEqual(unread_age_problems(result), [], result.brief())
        self.assertEqual(bench.left(), [])
        cases, _ = result.cases()
        self.assertNotIn(
            "Worked",
            [r[0] for k, rows in cases.items() for r in rows if k[0] not in ("configure get", "signin list-sessions")],
        )
        return result

    def test_no_region(self):
        text = Bench.usual_settings(True, True).replace("region = " + SIGN_IN_REGION + "\n", "")
        self.unread(settings=text.replace("region = eu-north-1\n", ""))

    def test_refused(self):
        self.unread(faults=[{"kind": "signin list-sessions", "do": "error", "code": "AccessDenied", "message": "no"}])

    def test_no_entry(self):
        self.unread(items=[])

    def test_no_items(self):
        self.unread(faults=[{"kind": "signin list-sessions", "do": "answer", "value": {}}])

    def test_not_json(self):
        self.unread(faults=[{"kind": "signin list-sessions", "do": "answer", "value": "oops"}])

    def test_a_fraction_of_a_second(self):
        self.unread(items=[{"issuedAt": time.time() - 50000.5, "status": "ACTIVE"}])

    def test_a_time_written_as_text(self):
        self.unread(items=[{"issuedAt": "2026-12-27T09:07:30Z", "status": "ACTIVE"}])

    def test_an_entry_with_no_time(self):
        self.unread(items=[{"status": "ACTIVE"}])

    def test_a_time_later_than_the_clock(self):
        self.unread(items=[{"issuedAt": int(time.time()) + 3600, "status": "ACTIVE"}])

    def test_what_made_the_sign_in(self):
        said = load_check().client_of
        for client in ("CLI", "MCP", "a_new-Client2", "x" * 20):
            self.assertEqual(said({"clientType": client}), client)
        for entry in (
            {},
            {"clientType": None},
            {"clientType": 7},
            {"clientType": ""},
            None,
            {"clientType": "x" * 21},
            {"clientType": "a b"},
            {"clientType": "CLI\n"},
        ):
            self.assertEqual(said(entry), "an unnamed client", entry)

    NONE_ACTIVE = "The sign-in's age could not be read: AWS lists no sign-in that is ACTIVE"

    def test_none_that_is_active(self):
        # Exactly ACTIVE: another state, another case of the word, and none at all are not it.
        for status in ("EXPIRED", "active", "ACTIVE ", None, True):
            with self.subTest(status=status):
                items = [dict(e, status=status) for e in sign_in_items(OLD)]
                self.assertEqual(self.unread(items=items).last, self.NONE_ACTIVE)

    def test_an_entry_with_no_status(self):
        items = sign_in_items(OLD)
        for entry in items:
            del entry["status"]
        self.assertEqual(self.unread(items=items).last, self.NONE_ACTIVE)

    def passed_over(self, bench):
        """The run of a list with two newer entries that are no sign-in, one of them of no form."""
        bench.change(
            sign_ins=sign_in_items(OLD)
            + [{"issuedAt": int(time.time()) - 60, "status": "REVOKED"}, {"issuedAt": "2026-12-27T09:07:30Z"}]
        )
        return bench.run()

    def test_a_newer_entry_that_is_not_active_is_passed_over(self):
        # At the start by its age, and at the end by the exit code.
        result = self.passed_over(Bench(self))
        self.assertEqual(passed_over_problems(result), [], result.brief())
        self.nothing_left(result)

    def test_a_newer_entry_at_the_end_that_is_not_active_is_passed_over(self):
        late = sign_in_items(OLD) + [{"issuedAt": int(time.time()) - 60, "status": "REVOKED"}]
        result = Bench(
            self,
            faults=[
                {"kind": "signin list-sessions", "do": "answer", "value": {"items": late}, "first": 2},
                CONTROL_REFUSED,
            ],
        ).run()
        self.assertEqual(result.code, 0, result.brief())

    def test_a_sign_in_no_longer_active_at_the_end(self):
        result = Bench(
            self,
            faults=[
                {
                    "kind": "signin list-sessions",
                    "do": "answer",
                    "first": 2,
                    "value": {"items": sign_in_items(OLD + 90000)},
                }
            ],
        ).run()
        self.assertEqual(result.code, 1, result.brief())
        self.assertIn("The sign-in was no longer ACTIVE at the end", result.out)
        self.assertNotIn("newer sign-in", result.out)

    def test_under_twelve_hours(self):
        bench = Bench(self)
        bench.change(sign_ins=[{"issuedAt": int(time.time()) - 3605, "status": "ACTIVE"}])
        result = bench.run()
        self.assertEqual(result.code, 0, result.brief())
        self.assertRegex(result.lines[1], "made by an unnamed client$")
        self.assertIn(YOUNG, result.lines, result.brief())
        cases, _ = result.cases()
        self.assertLessEqual(
            {r[1] for rows in cases.values() for r in rows}, {(1, minute) for minute in range(10)}, result.brief()
        )
        self.nothing_left(result)

    def newer_midway(self, bench):
        newer = {"items": sign_in_items(60)}
        bench.faults(
            [
                {"kind": "signin list-sessions", "do": "answer", "value": newer, "first": 2},
                CONTROL_REFUSED,
            ]
        )
        result = bench.run()
        self.clean(result)
        return result

    def test_a_newer_sign_in_midway(self):
        result = self.newer_midway(Bench(self))
        self.assertEqual(newer_problems(result), [], result.brief())
        self.nothing_left(result)

    def test_an_age_that_cannot_be_read_at_the_end(self):
        bench = Bench(
            self,
            faults=[
                {"kind": "signin list-sessions", "do": "error", "code": "InternalError", "message": "no", "first": 2}
            ],
        )
        result = bench.run()
        self.assertEqual(result.code, 1, result.brief())
        self.nothing_left(result)


class ControlTests(Base):
    def unrefused(self, bench):
        result = bench.run()
        self.clean(result)
        return result

    def test_not_refused(self):
        result = self.unrefused(Bench(self, control=None))
        self.assertEqual(unrefused_control_problems(result), [], result.brief())
        self.assertEqual(result.code, 0, result.brief())
        self.nothing_left(result)

    def test_refused_in_its_error_text(self):
        bench = Bench(
            self,
            control={
                "kind": "cloudformation deploy",
                "stack": "-control",
                "do": "error",
                "code": "AccessDenied",
                "message": "User cannot do that",
            },
        )
        result = bench.run()
        self.assertEqual(len(result.control()), 1, result.brief())
        self.assertTrue(result.control()[0].startswith(REFUSED), result.brief())
        self.assertEqual(result.code, 0, result.brief())
        self.nothing_left(result)

    def test_failed_for_another_reason(self):
        bench = Bench(
            self,
            control={
                "kind": "cloudformation deploy",
                "stack": "-control",
                "do": "error",
                "code": "LimitExceededException",
                "message": "Too many stacks",
            },
        )
        result = bench.run()
        self.assertEqual(len(result.control()), 1, result.brief())
        self.assertTrue(result.control()[0].startswith("Control: could not be judged: "), result.brief())
        self.assertIn("Too many stacks", result.control()[0])
        self.assertEqual(result.code, 1, result.brief())
        self.nothing_left(result)

    def test_the_controls_template_is_one(self):
        """AWS reads it before it judges the call, so one that cannot be read leaves the control unjudged."""
        template = json.loads(load_check().CONTROL_TEMPLATE)
        self.assertEqual(template["Resources"], {"Topic": {"Type": "AWS::SNS::Topic"}})
        self.assertLessEqual(set(template), {"AWSTemplateFormatVersion", "Description", "Resources"})

    def test_the_control_is_asked_as_the_sign_in(self):
        bench = Bench(self, control=None)
        bench.run()
        first = [e for e in bench.calls("cloudformation deploy") if e["stack"].endswith("-control")]
        self.assertEqual([e["vars"] for e in first], [[]])


class ProfileTests(Base):
    def test_no_stacks_profile(self):
        bench = Bench(self, stacks=False)
        result = bench.run()
        self.clean(result)
        self.assertEqual(result.code, 1, result.brief())
        self.assertIn(NO_PROFILE, result.lines, result.brief())
        self.assertEqual(result.verdict("sts assume-role"), ["Not made"], result.brief())
        self.assertEqual(bench.calls("sts assume-role"), [])
        self.assertEqual([e["vars"] for e in bench.calls() if e["vars"]], [])
        cases, _ = result.cases()
        for (kind, _case), rows in cases.items():
            if kind in STACK_KINDS:
                self.assertEqual((rows[0][0], rows[0][2]), ("Worked", "as the sign-in"), result.brief())
        self.nothing_left(result)


class RefusedToStartTests(Base):
    def refused(self, bench, *args):
        result = bench.run(*args)
        self.clean(result)
        self.assertEqual(result.code, 2, result.brief())
        self.assertEqual([e["kind"] for e in bench.calls() if e["kind"] in MAKING], [])
        return result

    def test_us_east_2(self):
        for args in ((), ("--dry-run",), ("--clean-up", "12270101ab")):
            self.assertEqual(live_region_problems(Bench(self), *args), [], args)

    def test_usage(self):
        for args in (
            ["--bogus"],
            ["--clean-up", "nonsense"],
            ["--clean-up"],
            ["--dry-run", "--clean-up", "12270101ab"],
        ):
            bench = Bench(self)
            self.refused(bench, *args)
            self.assertEqual(bench.log(), [], args)

    def test_no_aws(self):
        bench = Bench(self)
        bench.program = bench.aws / "nothing-here"
        self.refused(bench)

    BOTH = ((), ("--clean-up", "12270101ab"))

    def test_keys_in_the_environment(self):
        for name in SESSION_VARS + ("AWS_SECURITY_TOKEN",):
            for args in self.BOTH:
                with self.subTest(name=name, args=args):
                    bench = Bench(self)
                    bench.variables[name] = "planted-value"
                    result = self.refused(bench, *args)
                    self.assertEqual(bench.log(), [])
                    self.assertTrue(result.last.startswith(name + " is set"), result.brief())
                    self.assertNotIn("planted-value", result.out + result.err)

    def test_another_profile_than_the_one_signed_in_to(self):
        for variables, name in (
            ({"AWS_PROFILE": "elsewhere"}, "AWS_PROFILE"),
            ({"AWS_DEFAULT_PROFILE": "elsewhere"}, "AWS_DEFAULT_PROFILE"),
            ({"AWS_PROFILE": SIGNED_IN, "AWS_DEFAULT_PROFILE": "elsewhere"}, "AWS_DEFAULT_PROFILE"),
            ({}, "AWS_PROFILE"),
        ):
            for args in self.BOTH:
                with self.subTest(variables=variables, args=args):
                    bench = Bench(self)
                    bench.variables = variables
                    result = self.refused(bench, *args)
                    self.assertEqual([e["kind"] for e in bench.calls()], ["configure get"])
                    self.assertTrue(result.last.startswith(name + " "), result.brief())
                    self.assertNotIn("elsewhere", result.out + result.err)

    def test_the_profile_signed_in_to_in_either_variable_or_by_default(self):
        for stacks, variables in (
            (True, {"AWS_DEFAULT_PROFILE": SIGNED_IN}),
            (True, {"AWS_PROFILE": SIGNED_IN}),
            (False, {}),
        ):
            bench = Bench(self, stacks=stacks, run_command=stacks)
            bench.variables = variables
            result = bench.run("--clean-up", "12270101ab")
            self.assertEqual(result.last, NONE_FOUND.format(result.run, "us-east-1"), result.brief())

    def test_a_profile_that_cannot_be_read(self):
        self.refused(
            Bench(self, faults=[{"kind": "configure get", "do": "error", "message": "The settings cannot be parsed"}])
        )

    def test_a_queue_already_there(self):
        bench = Bench(self)
        bench.change(queues={"us-east-1/" + REQUESTS: {"messages": []}})
        result = self.refused(bench)
        self.assertIn("agentspace-requests", result.out + result.err)

    def test_a_topic_already_there(self):
        bench = Bench(self)
        bench.change(topics=["us-east-1/" + REQUESTS])
        result = self.refused(bench)
        self.assertIn("agentspace-requests", result.out + result.err)

    def test_a_look_up_that_cannot_tell_makes_no_requests_stack(self):
        # The stack would take a live queue's or topic's name, and its delete would take the live one.
        # Looked for at the start, and again right before the stack is asked for.
        unread = {"do": "error", "code": "AccessDenied", "message": "no"}
        queue = {"QueueUrl": "https://sqs.us-east-1.amazonaws.com/" + ACCOUNT + "/" + REQUESTS}
        topic = {"TopicArn": "arn:" + "aws:sns:us-east-1:" + ACCOUNT + ":" + REQUESTS}
        for kind, first, fault, words in (
            ("sqs get-queue-url", 1, unread, "needs "),
            ("sns list-topics", 1, unread, "needs "),
            ("sqs get-queue-url", 2, unread, "could not be read: "),
            ("sns list-topics", 2, unread, "could not be read: "),
            ("sqs get-queue-url", 2, {"do": "answer", "value": queue}, "A queue named " + REQUESTS),
            ("sns list-topics", 2, {"do": "answer", "value": {"Topics": [topic]}}, "A topic named " + REQUESTS),
        ):
            with self.subTest(kind=kind, first=first, words=words):
                bench = Bench(self, faults=[dict(fault, kind=kind, first=first)])
                result = bench.run()
                self.clean(result)
                self.assertEqual(result.code, 1, result.brief())
                self.assertEqual(
                    [e["stack"] for e in bench.calls("cloudformation deploy") if e["stack"].endswith("-requests")], []
                )
                self.assertEqual(
                    result.verdict("cloudformation deploy", "the requests stack made"), ["Not made"], result.brief()
                )
                self.assertIn(words, result.reason("cloudformation deploy", "the requests stack made")[0])
                self.nothing_left(result)


class DryRunTests(Base):
    def test_dry_run(self):
        bench = Bench(self)
        result = bench.run("--dry-run")
        self.assertEqual(result.code, 0, result.brief())
        self.assertEqual(bench.log(), [], "No process is started")
        # The policy of AWS's own names no account.
        result.out = result.out.replace("arn:" + "aws:iam::aws:policy/", "")
        result.out = result.out.replace("--tags project=" + LIVE_NETWORK, "")
        self.assertEqual(leaks(result), [])
        calls = []
        for line in result.lines:
            found = re.match(r"^(settings|sign-in|agentspace-stacks|agentspace-run-command): aws (.+)$", line)
            self.assertTrue(found, "Not '<route>: aws <arguments>': " + line)
            assert found
            calls.append((found.group(1), found.group(2).split()))
        for kind, route, _cases in [(c["kind"], c["route"], c["cases"]) for c in load_list()["calls"]]:
            words = kind.split(" ")
            named = [r for r, a in calls if a[:2] == words[:2] and (len(words) < 3 or words[2] in a)]
            self.assertIn(route, named, kind)


class SignalTests(Base):
    """A signal ends a long call, lets a short one finish, and the removal runs."""

    def signals(self):
        if WINDOWS:
            return [signal.CTRL_BREAK_EVENT]  # pyright: ignore[reportAttributeAccessIssue]  # Windows alone has it
        return [signal.SIGINT, signal.SIGTERM, signal.SIGHUP]

    def send(self, process, number):
        """To the check's whole group, as a terminal does. Its number is its own until it has been waited for,
        so this MUST be sent to a process that is not known to have ended."""
        self.assertIsNone(process.poll(), "The run had ended before the signal")
        if WINDOWS:
            process.send_signal(number)
        else:
            os.killpg(process.pid, number)

    def interrupted(self, result):
        self.clean(result)
        self.assertEqual(result.code, 1, result.brief())
        self.assertIn("Interrupted", result.lines, result.brief())
        cases, odd = result.cases()
        self.assertEqual(odd, [], result.brief())
        self.assertEqual(sorted(cases), sorted((k, c) for k, c, _ in listed_cases()), result.brief())
        self.assertEqual([k for k, rows in cases.items() if len(rows) != 1], [], result.brief())
        self.assertTrue(
            any(r[0] == "Not made" and r[3] == "interrupted" for rows in cases.values() for r in rows), result.brief()
        )
        self.nothing_left(result)

    def test_in_a_deploy(self):
        for number in self.signals():
            with self.subTest(signal=int(number)):
                bench = Bench(self, faults=[{"kind": "cloudformation deploy", "stack": "-host", "do": "hang"}])
                process = bench.start()
                bench.mark("hang", process)
                early = (bench.folder / "stdout").read_text(encoding="utf-8")
                self.assertIn("sts get-caller-identity", early, "Each line is flushed")
                began = time.time()
                self.send(process, number)
                result = bench.finish(process)
                self.assertLess(time.time() - began, 45, "The deploy was ended, not waited for")
                self.assertEqual(gone(bench.aws), 0)
                self.assertEqual(bench.calls("ssm send-command"), [], "No further step starts")
                self.interrupted(result)

    def test_in_a_short_call(self):
        bench = Bench(self, faults=[{"kind": "ec2 create-tags", "do": "slow", "seconds": 3}])
        process = bench.start()
        child = bench.mark("slow", process)
        self.send(process, self.signals()[0])
        result = bench.finish(process)
        ended = [e for e in bench.log("end") if e["id"] == child]
        self.assertEqual([e["status"] for e in ended], [0], "The short call was let end")
        self.assertEqual(bench.calls("ssm send-command"), [], "No further step starts")
        self.assertEqual(result.verdict("ec2 create-tags"), ["Worked"], result.brief())
        # Windows has no call that reads another process's group, so this is shown on Linux alone;
        # there the CTRL_BREAK above, which reaches the check's group only, shows the same.
        if not WINDOWS:
            groups = [e["pgrp"] for e in bench.log() if e["id"] == child]
            self.assertEqual(len(groups), 1)
            self.assertNotEqual(groups[0], process.pid, "A child has a process group of its own")
        self.interrupted(result)

    def test_in_a_session(self):
        bench = Bench(self, faults=[{"kind": "ssm start-session", "do": "hang"}])
        process = bench.start()
        bench.mark("hang", process)
        began = time.monotonic()
        self.send(process, self.signals()[0])
        result = bench.finish(process)
        self.assertLess(time.monotonic() - began, 45, "The session was ended, not waited for")
        self.assertEqual(result.verdict("ssm start-session"), ["Not made"], result.brief())
        self.interrupted(result)

    def test_while_a_policy_is_attached(self):
        bench = Bench(self, faults=[{"kind": "iam list-attached-role-policies", "do": "slow", "seconds": 2}])
        process = bench.start()
        bench.mark("slow", process)
        self.send(process, self.signals()[0])
        result = bench.finish(process)
        kinds = [e["kind"] for e in bench.log()]
        after = kinds[kinds.index("iam list-attached-role-policies") + 1 :]
        self.assertEqual(after[0], "iam detach-role-policy", "Before the stacks, not after them")
        self.interrupted(result)

    def test_a_second_signal(self):
        bench = Bench(
            self,
            faults=[
                {"kind": "ec2 create-tags", "do": "slow", "seconds": 2},
                {
                    "kind": "cloudformation delete-stack",
                    "stack": "-host",
                    "do": "slow",
                    "seconds": 3,
                    "mark": "removing",
                    "first": 1,
                    "last": 1,
                },
            ],
        )
        process = bench.start()
        bench.mark("slow", process)
        self.send(process, self.signals()[0])
        bench.mark("removing", process)
        self.send(process, self.signals()[0])
        result = bench.finish(process)
        self.assertIn("Still removing", result.out + result.err, result.brief())
        self.interrupted(result)

    def test_in_the_removal_alone(self):
        bench = Bench(
            self, faults=[{"kind": "cloudformation delete-stack", "stack": "-host", "do": "slow", "seconds": 2}]
        )
        process = bench.start()
        bench.mark("slow", process)
        self.send(process, self.signals()[0])
        result = bench.finish(process)
        self.assertIn("Interrupted", result.lines, result.brief())
        self.assertEqual({r[0] for rows in result.cases()[0].values() for r in rows}, {"Worked"})
        self.assertEqual(result.code, 1, result.brief())
        self.nothing_left(result)

    def test_in_a_change_of_a_stack_which_is_waited_for_before_its_delete(self):
        bench = Bench(
            self, faults=[{"kind": "cloudformation deploy", "stack": "-network", "do": "hang", "first": 2, "last": 2}]
        )
        process = bench.start()
        bench.mark("hang", process)
        self.send(process, self.signals()[0])
        result = bench.finish(process)
        refused = [e for e in bench.log("end") if e["kind"] == "cloudformation delete-stack" and e["status"] != 0]
        self.assertEqual(refused, [], "Not deleted while it was being changed")
        self.interrupted(result)

    def test_the_end_lines_are_in_order(self):
        bench = Bench(
            self,
            stacks=False,
            age=3600 + 5,
            faults=[
                {"kind": "ec2 create-tags", "do": "slow", "seconds": 2},
                {"kind": "signin list-sessions", "do": "answer", "value": {"items": sign_in_items(60)}, "first": 2},
            ],
        )
        process = bench.start()
        bench.mark("slow", process)
        self.send(process, self.signals()[0])
        result = bench.finish(process)
        self.assertEqual(result.code, 1, result.brief())
        end = result.lines[-6:]
        self.assertIn(" worked, on a sign-in 1 h 00 min old at the start", end[0], result.brief())
        self.assertEqual(end[1:3], [NO_PROFILE, YOUNG], result.brief())
        self.assertIn("newer sign-in", end[3].lower(), result.brief())
        self.assertEqual(end[4:], ["Interrupted", ALL_GONE.format(result.run, "us-east-1")], result.brief())

    def test_the_removal_order(self):
        bench = Bench(self, faults=[{"kind": "ec2 modify-volume", "do": "slow", "seconds": 2}])
        process = bench.start()
        bench.mark("slow", process)
        self.send(process, self.signals()[0])
        result = bench.finish(process)
        self.interrupted(result)
        order = []
        for e in bench.calls():
            if e["kind"] == "ec2 delete-volume":
                order.append("volume")
            elif e["kind"] == "cloudformation delete-stack":
                order.append(e["stack"].rsplit("-", 1)[-1])
            elif e["kind"] == "iam delete-role":
                order.append("role")
        wanted = ["volume", "host", "requests", "network", "control", "role"]
        # What was never made has no delete, and the control MAY go as soon as it is judged.
        order = [o for at, o in enumerate(order) if o not in order[:at] and o != "control"]
        self.assertEqual(order, [w for w in wanted if w in order], result.brief())
        self.assertEqual(order[:2], ["volume", "host"], result.brief())


class UnexpectedTests(Base):
    """An error the check did not look for, planted in one step and in one removal."""

    RUN = CleanUpTests.RUN
    UNSAID = "text-that-must-stay-unsaid"

    def raised(self, old):
        bench = Bench(self)
        bench.plant(old, old + '        raise KeyError("{}")\n'.format(self.UNSAID))
        result = bench.run()
        self.clean(result)
        self.assertEqual(result.code, 1, result.brief())
        self.assertIn("Unexpected error: KeyError", result.lines, result.brief())
        self.assertNotIn(self.UNSAID, result.out + result.err)
        return result

    def test_in_a_step(self):
        result = self.raised("    def host_named(self):\n")
        self.assertEqual(sorted(result.cases()[0]), sorted((k, c) for k, c, _ in listed_cases()), result.brief())
        self.nothing_left(result)

    def test_in_a_clean_up(self):
        bench = Bench(self)
        old = "    def remove_disks(self):\n"
        bench.plant(old, old + "        raise KeyError()\n")
        result = CleanUpTests.cleaned(self, bench=bench, roles={CleanUpTests.OWN: a_role()})  # pyright: ignore[reportArgumentType]  # It takes any test
        self.assertIn("Unexpected error: KeyError", result.lines, result.brief())
        self.assertEqual(result.code, 1, result.brief())
        self.nothing_left(result)

    def test_a_line_that_cannot_be_written(self):
        bench = Bench(self)
        process = bench.start(stdout=subprocess.PIPE)
        assert process.stdout
        self.assertIn(b" in us-east-1, begun ", process.stdout.readline())
        process.stdout.close()
        result = bench.finish(process)
        self.assertEqual(result.code, 1, result.brief())
        self.assertEqual(bench.left(), [], "And the removal goes on")
        self.assertEqual({e["status"] for e in bench.log("end") if e["kind"] == "ec2 delete-volume"}, {0})

    def test_in_a_removal(self):
        # The volume's removal fails; the others MUST still be made.
        result = self.raised("    def remove_disks(self):\n")
        self.assertEqual(result.bench.left(), ["volume"], result.brief())
        self.assertIn(result.name("-disk"), result.last, result.brief())


# ---------------------------------------------------------------------------------------------
# The mask
# ---------------------------------------------------------------------------------------------


def shaped():
    """(what a message holds, what of it MUST NOT be seen), each shape of the pins' section 6."""
    hex17 = "0a1b2c3d4e5f60718"
    pairs = [
        ("arn:" + "aws:iam::" + "2109" + "8765" + "4321" + ":role/some-role", "arn:" + "aws"),
        ("2109" + "8765" + "4321", "2109" + "8765"),
    ]
    for prefix in ("i", "vol", "vpc", "subnet", "sg", "eni", "igw", "rtb", "ami", "snap", "lt"):
        pairs.append((prefix + "-" + hex17, hex17))
    pairs += [
        ("fs-" + "9f8e7d6c", "9f8e7d6c"),
        ("AKIA" + "IOSFODNN7EXAMPLE", "IOSFODNN7"),
        ("3a9c5e21-6b7d-4c8e-" + "9f01-2d3e4f5a6b7c", "6b7d-4c8e"),
        ("203.0.113.25", "203.0.113"),
        ("10." + "1.2.3", "10." + "1.2.3"),
        ("2001:db8:85a3::8a2e:370:7334", "8a2e"),
        ("fe80::1ff:fe23:4567:890a", "fe23"),
        ("someone.else@example.com", "someone.else"),
        ("https://signin.example.com/start?x=1", "signin.example"),
        ("queue.us-east-1.amazonaws.com", "amazonaws"),
        ("node7.us-west-2.compute.internal", "compute.internal"),
        ("user/exampleperson", "exampleperson"),
        ("/home/examplehome/.aws/config", "examplehome"),
        ("C:\\Users\\otherhome\\thing.txt", "otherhome"),
        ("/Users/thirdhome/x", "thirdhome"),
        ("/c/Users/fourthhome/x", "fourthhome"),
        ("AbCdEfGhIjKlMnOpQrStUvWx12", "GhIjKlMn"),
        ("c2VjcmV0/dmFsdWU+aGVyZQ==abc1234567", "dmFsdWU"),
    ]
    return pairs


class MaskTests(Base):
    # Operations whose failure stops little else, so that every message is printed.
    CARRIERS = [
        "sts get-caller-identity",
        "ec2 create-tags",
        "ec2 modify-volume",
        "ec2 start-instances",
        "iam get-role",
        "iam get-role-policy",
        "iam update-assume-role-policy",
    ]

    def planted(self):
        """The faults, the values that MUST NOT be seen, and the end mark of each message."""
        pairs = shaped()
        groups = [pairs[n::9] for n in range(9)]
        faults, marks = [], []
        for n, group in enumerate(groups):
            mark = "endmark{}".format(n)
            marks.append(mark)
            named = " in agentspace-check-{run}-host "
            message = " ".join(value for value, _ in group) + named + mark
            if len(message) > 290:
                raise AssertionError("A planted message would be cut")
            if n < len(self.CARRIERS):
                kind = self.CARRIERS[n]
                rule: dict[str, Any] = {"kind": kind, "do": "error", "code": "AccessDenied", "message": message}
                if not kind.startswith("iam"):
                    # The run's name is filled only from a call that names the run.
                    rule["message"] = message.replace(named, " in ")
                if kind == "iam get-role":
                    rule.update(first=1, last=1)
                faults.append(rule)
            elif n == 7:
                faults.append(
                    {
                        "kind": "cloudformation deploy",
                        "stack": "-host",
                        "first": 2,
                        "do": "deploy_fail",
                        "message": message,
                    }
                )
            else:
                faults.append(
                    {
                        "kind": "cloudformation deploy",
                        "stack": "-control",
                        "do": "error",
                        "code": "AccessDenied",
                        "message": message,
                    }
                )
        return faults, [core for _, core in pairs], marks

    def masked(self, bench):
        faults, cores, marks = self.planted()
        bench.faults(faults)
        result = bench.run()
        seen = [core for core in cores if core in result.out + result.err]
        missing = [m for m in marks if m not in result.out]
        return result, seen, missing

    def test_every_shape(self):
        result, seen, missing = self.masked(Bench(self))
        self.assertEqual(missing, [], "Each message was printed\n" + result.brief())
        self.assertEqual(seen, [], result.brief())
        self.clean(result)
        self.assertIn("<", " ".join(result.reason("sts get-caller-identity")))
        self.assertIn(
            result.name("-host"), " ".join(result.reason("iam get-role")), "The run's own names stay readable"
        )
        control = " ".join(result.control())
        self.assertIn(result.name("-host"), control, "The control's reason names the run")
        self.assertEqual(result.bench.left(), [], result.brief())

    def test_control_characters_and_the_cut(self):
        run_of_text = "Zq9Xw8Vu7Ts6Rr5Qp4On3Ml2Kj1Hg0Fe9Dc8Ba7"
        # By processes, since what one writes is bytes that need not be text.
        bench = Bench(
            self,
            processes=True,
            faults=[
                {
                    "kind": "sts get-caller-identity",
                    "do": "error",
                    "code": "AccessDenied",
                    "message": "a\x1b[31mred\x07bell\r\nnext\ttab caf\u00e9 for (signed-in) end",
                },
                {"kind": "ec2 create-tags", "do": "error", "code": "AccessDenied", "message": "word " * 200},
                {"kind": "iam get-role", "do": "error", "code": None, "message": "x " * 145 + run_of_text},
            ],
        )
        result = bench.run()
        self.clean(result)
        self.assertEqual(len(result.reason("sts get-caller-identity")), 1, result.brief())
        self.assertIn("next tab", result.reason("sts get-caller-identity")[0], result.brief())
        for kind in ("ec2 create-tags", "iam get-role"):
            reason = result.reason(kind)[0]
            self.assertLessEqual(len(reason), 300, kind)
            self.assertGreater(len(reason), 200, kind)
        self.assertNotIn(run_of_text[:6], result.out, "Masked before it was cut")

    def test_the_kinds_are_not_masked(self):
        bench = Bench(
            self,
            faults=[
                {
                    "kind": "iam get-role",
                    "do": "error",
                    "code": "AccessDenied",
                    "message": "ssm describe-instance-information and update-assume-role-policy too",
                }
            ],
        )
        result = bench.run()
        self.assertIn("describe-instance-information", result.reason("iam get-role")[0])


class MaskUnitTests(Base):
    """The mask by itself, one shape at a time, so that no shape hides behind another."""

    RUN = "12270101ab"

    def mask(self, text):
        return load_check().Mask(self.RUN)(text)

    def test_each_shape(self):
        seen = [core for value, core in shaped() if core in self.mask("Seen: " + value + " here.")]
        self.assertEqual(seen, [])

    def test_names_and_words_stay(self):
        own = "agentspace-check-" + self.RUN
        for text in [own] + [own + p for p in ("-network", "-host", "-requests", "-control", "-disk")]:
            self.assertIn(text, self.mask("The stack " + text + " is busy"), text)
        for kind, case, _ in listed_cases():
            line = "{}, {}".format(kind, case)
            self.assertEqual(self.mask(line), line)

    def test_the_profile_signed_in_to(self):
        own = "agentspace-check-" + self.RUN + "-host"
        for profile, text, wanted in (
            ("my-work", "The profile (my-work) of My-Work's my-works", "The profile (<...>) of <...>'s my-works"),
            ("agentspace", own + " of agentspace", own + " of <...>"),
            ("default", "The default one", "The default one"),
        ):
            mask = load_check().Mask(self.RUN)
            mask.hide_profile(profile)
            self.assertEqual(mask(text), wanted)


class EventUnitTests(Base):
    def test_a_failure_of_another_operation_is_not_this_ones(self):
        module = load_check()
        check = module.Check("us-east-1", "12270101ab", [])
        stack = {"ResourceType": "AWS::CloudFormation::Stack", "PhysicalResourceId": "s", "StackId": "s"}
        events = [
            {"ResourceStatus": "UPDATE_FAILED", "ResourceStatusReason": "Later"},
            {"ResourceStatus": "UPDATE_FAILED", "ResourceStatusReason": "Oldest"},
            dict(stack, ResourceStatus="UPDATE_IN_PROGRESS"),
            {"ResourceStatus": "CREATE_FAILED", "ResourceStatusReason": "Before"},
            dict(stack, ResourceStatus="CREATE_IN_PROGRESS"),
        ]
        check.stack_events = lambda _stack: module.Answer(0, json.dumps({"StackEvents": events}))
        self.assertEqual(check.failed_event("x", "UPDATE"), "Oldest")
        for operation in ("CREATE", "DELETE"):
            self.assertIsNone(check.failed_event("x", operation), operation)


class WindowsUnitTests(Base):
    def test_a_child_is_out_of_reach_of_the_consoles_ctrl_break(self):
        module, asked = load_check(), {}

        def popen(_command, **options):
            asked.update(options)
            raise OSError

        module.WINDOWS = True
        module.subprocess = types.SimpleNamespace(
            CREATE_NEW_PROCESS_GROUP=0x200, CREATE_NO_WINDOW=0x8000000, PIPE=-1, DEVNULL=-3, Popen=popen
        )
        module.run_process(["x"], {}, 1, None, lambda: False)
        self.assertEqual(asked["creationflags"], 0x8000200)


class EndingTests(Base):
    """What the check ends: the process of its call and what that started, and nothing else."""

    CODE = (
        "import subprocess, sys; sys.path.insert(0, sys.argv[1]); import stand_in\n"
        "context = stand_in.living(sys.argv[2]); context.__enter__()\n"
        "if len(sys.argv) > 3:\n"
        "    subprocess.Popen([sys.executable, '-c', sys.argv[3]] + sys.argv[1:3], stdout=-3, stderr=-3)\n"
        "print(1, flush=True)\n"
        "stand_in.stay(sys.argv[2], 60)\n"
    )

    def folder(self):
        folder = tempfile.mkdtemp(prefix="age-ending-")
        FOLDERS.append(folder)
        self.addCleanup(shutil.rmtree, folder, True)
        self.addCleanup(end_all, folder)
        return folder

    def command(self, folder, *more):
        return [sys.executable, "-c", self.CODE, compiled().name, folder, *more]

    def test_a_call_that_is_cut_takes_what_it_started_and_no_more(self):
        module, ours, others = load_check(), self.folder(), self.folder()
        other = subprocess.Popen(self.command(others), stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
        self.addCleanup(other.wait)
        self.addCleanup(end_all, others)
        assert other.stdout
        self.addCleanup(other.stdout.close)
        other.stdout.readline()
        with self.assertRaises(module.Cut):
            module.run_process(self.command(ours, self.CODE), dict(os.environ), 60, None, lambda: running(ours) == 2)
        self.assertEqual(gone(ours), 0, "The call and the process it started have ended")
        self.assertEqual(running(others), 1, "A process that is not the call's goes on")

    def test_a_call_that_ends_one_process_alone_fails_that(self):
        folder = self.folder()
        old, new = (
            ("            job.end()\n", "            pass\n")
            if WINDOWS
            else ("os.killpg(child.pid, number)", "child.send_signal(number)")
        )
        text = CHECK.read_text(encoding="utf-8")
        self.assertEqual(text.count(old), 2 if WINDOWS else 1)
        copy = Path(folder) / "loosened.py"
        copy.write_text(text.replace(old, new), encoding="utf-8")
        module = load_check(copy)
        with self.assertRaises(module.Cut):
            module.run_process(
                self.command(folder, self.CODE), dict(os.environ), 60, None, lambda: running(folder) == 2
            )
        self.assertEqual(gone(folder, 1), 1, "The process that the call started goes on")
        self.assertEqual(end_all(folder), 0)

    @unittest.skipUnless(WINDOWS, "Elsewhere what a call left is not looked for once the call has ended")
    def test_what_a_call_that_ended_itself_left_is_ended(self):
        module, folder = load_check(), self.folder()
        code = self.CODE.replace("stand_in.stay(sys.argv[2], 60)", "import time; time.sleep(1)")
        answer = module.run_process(
            [sys.executable, "-c", code, compiled().name, folder, self.CODE], dict(os.environ), 60, None, lambda: False
        )
        self.assertTrue(answer.ok)
        self.assertEqual(gone(folder), 0)

    @unittest.skipIf(WINDOWS, "Windows ends a job at once, with nothing that a process can pass over")
    def test_a_call_that_passes_over_the_first_signal_is_ended(self):
        module, folder = load_check(), self.folder()
        code = "import signal; signal.signal(signal.SIGTERM, signal.SIG_IGN)\n" + self.CODE
        with self.assertRaises(module.Cut):
            module.run_process(
                [sys.executable, "-c", code, compiled().name, folder],
                dict(os.environ),
                60,
                None,
                lambda: running(folder) == 1,
            )
        self.assertEqual(gone(folder), 0)

    def session(self, code):
        module = load_check()
        return module.run_process([sys.executable, "-c", code], dict(os.environ), 60, b"SSH-2.0-", lambda: False)

    def test_a_session_has_an_open_stdin_and_is_ended_at_its_greeting(self):
        began = time.monotonic()
        answer = self.session(
            "import sys, threading, time\nreader = threading.Thread(target=sys.stdin.read, daemon=True)\n"
            "reader.start(); reader.join(0.5)\n"
            "print('SSH-2.0-x' if reader.is_alive() else 'closed', flush=True); time.sleep(60)"
        )
        self.assertTrue(answer.ok)
        self.assertLess(time.monotonic() - began, 40)

    def test_a_session_with_no_greeting_fails_whatever_its_exit_code(self):
        answer = self.session("print('something else')")
        self.assertFalse(answer.ok)
        self.assertEqual(answer.reason, "The session ended with no answer from sshd")

    def test_neither_file_ends_a_process_by_a_number_that_can_be_anothers(self):
        """Of what the code says, its plants included, its comments and docstrings aside."""
        for path in (CHECK, Path(__file__)):
            tree = ast.parse(path.read_text(encoding="utf-8"))
            names = [node.attr for node in ast.walk(tree) if isinstance(node, ast.Attribute)]
            by_os = [
                node.attr
                for node in ast.walk(tree)
                if isinstance(node, ast.Attribute) and isinstance(node.value, ast.Name) and node.value.id == "os"
            ]
            self.assertNotIn("kill", by_os, path.name)
            self.assertEqual(by_os.count("killpg"), 1, "To a child that is not waited for yet, " + path.name)
            said = {
                node.value.value
                for node in ast.walk(tree)
                if isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant)
            }
            words = [
                node.value
                for node in ast.walk(tree)
                if isinstance(node, ast.Constant) and isinstance(node.value, str) and node.value not in said
            ]
            for word in ("task" + "kill", "Terminate" + "Process", "Open" + "Process", "os." + "kill("):
                self.assertNotIn(word, names, path.name)
                self.assertEqual([w[:80] for w in words if word in w], [], path.name)


class GuardUnitTests(Base):
    def test_cached_disk_is_rechecked_before_every_change(self):
        module = load_check()
        for change in ("disk_tag_deleted", "disk_attached", "disk_grown", "disk_detached", "disk_deleted"):
            for new_owner in ("other", "bad--host", None):
                with self.subTest(change=change, new_owner=new_owner):
                    run = module.DryRun("us-east-1")
                    run.listed = module.read_list()
                    run.show = lambda *_: None
                    run.facts.update({"a host": "<instance>", "a host's zone": "<zone>"})
                    run.disk_made()
                    self.assertIn("a disk", run.facts)
                    if new_owner is None:
                        run.disk["VolumeId"] = "<another disk>"
                    else:
                        host = next(t for t in run.disk["Tags"] if t["Key"] == "agentspace-host")
                        host["Value"] = new_owner
                    calls = []
                    run.show = lambda _route, line: calls.append(line[1])
                    getattr(run, change)()
                    self.assertEqual(calls, ["describe-volumes"])

    def test_a_disk_that_aws_still_shows_as_deleting_is_gone_enough_for_the_restore(self):
        out = load_check().Check.on_the_way_out
        self.assertTrue(out([]) and out([{"State": "deleting"}, {"State": "deleted"}]))
        for state in ("available", "in-use", "error", None):
            self.assertFalse(out([{"State": "deleting"}, {"State": state}]), state)

    def test_only_this_runs_names_pass_the_guard(self):
        check = load_check().Check("us-east-1", "12270101ab", [])
        own = "agentspace-check-12270101ab"
        for name in (own, own + "-network", own + "-host", own + "-requests", own + "-control", own + "-disk"):
            self.assertEqual(check.guard(name), name)
        for name in (
            "",
            "agentspace-requests",
            "agentspace-network",
            "agentspace-host-xpired",
            "agentspace-check-12270101zz-host",
            own + "x",
            own + "-host-x",
            "x" + own,
        ):
            with self.assertRaises(ValueError, msg=name):
                check.guard(name)


# ---------------------------------------------------------------------------------------------
# The plants: each important rule broken in a copy, and its case's own condition then failing
# ---------------------------------------------------------------------------------------------


class PlantTests(Base):
    def sound(self, result):
        """A planted run that merely crashed proves nothing."""
        text = result.out + result.err
        self.assertNotIn("Traceback", text, result.brief())
        self.assertNotIn("Unexpected error", text, result.brief())
        self.assertTrue(result.run, result.brief())
        self.assertTrue(
            result.last == ALL_GONE.format(result.run, "us-east-1") or result.last.startswith("Not removed: "),
            result.brief(),
        )

    def test_no_mask(self):
        bench = Bench(self)
        bench.plant(
            "        for pattern in self.homes + MASKS:\n",
            "        return text\n        for pattern in self.homes + MASKS:\n",
        )
        result, seen, _missing = MaskTests("test_every_shape").masked(bench)
        self.sound(result)
        self.assertNotEqual(seen, [], result.brief())

    def test_a_last_line_that_says_all_is_gone(self):
        bench = Bench(self, faults=[HalfMadeTests.DELETE_FAULT])
        bench.plant("        if left:\n            network = ", "        if False:\n            network = ")
        result = bench.run()
        self.sound(result)
        self.assertNotEqual(not_removed_problems(result, result.name("-host")), [], result.brief())

    def test_a_fall_back_to_the_plain_sign_in(self):
        bench = Bench(self, faults=[RefusalTests.ROLE_FAULT])
        bench.plant(
            '            return Answer(None, err=f"The role {STACKS} could not be taken: {why}", '
            "role_not_taken=True)\n",
            "            return self.call(kind, *args)\n",
        )
        result = bench.run()
        self.sound(result)
        self.assertNotEqual(no_fallback_problems(result), [], result.brief())

    def test_a_newer_sign_in_not_looked_for(self):
        bench = Bench(self)
        bench.plant(
            "        other = again[0] if again and again[0] != self.issued_at else None\n", "        other = None\n"
        )
        result = AgeTests("test_a_newer_sign_in_midway").newer_midway(bench)
        self.sound(result)
        self.assertNotEqual(newer_problems(result), [], result.brief())

    def test_an_unread_age_taken_as_new(self):
        bench = Bench(self)
        bench.change(sign_ins=[])
        bench.plant(
            "        if self.issued_at is None:\n            raise Refuse(",
            "        if self.issued_at is None:\n            self.issued_at = int(time.time())\n"
            "        if False:\n            raise Refuse(",
        )
        result = bench.run()
        self.sound(result)
        self.assertNotEqual(unread_age_problems(result), [], result.brief())

    def test_a_control_always_called_refused(self):
        bench = Bench(self, control=None)
        bench.plant(
            'self.say_control("Control: not refused, so this run shows nothing about the role")',
            'self.say_control("Control: refused to the plain sign-in, as an old sign-in is: x")',
        )
        result = bench.run()
        self.sound(result)
        self.assertNotEqual(unrefused_control_problems(result), [], result.brief())

    def test_an_entry_that_is_not_active_taken_as_the_sign_in(self):
        bench = Bench(self)
        bench.plant(' if dig(entry, "status") == "ACTIVE"]', ' if type(dig(entry, "issuedAt")) is int]')
        result = AgeTests("test_no_entry").passed_over(bench)
        self.sound(result)
        self.assertNotEqual(passed_over_problems(result), [], result.brief())

    def test_the_live_region_let_in(self):
        for args in ((), ("--dry-run",), ("--clean-up", "12270101ab")):
            bench = Bench(self)
            bench.plant("if given.region.lower() == LIVE_REGION:", "if False:")
            self.assertNotEqual(live_region_problems(bench, *args), [], args)

    def test_the_live_network_read(self):
        bench = Bench(self)
        bench.plant('"--stack-name", f"{self.own}-network")', '"--stack-name", "agentspace-network")')
        self.sound(bench.run())
        self.assertNotEqual(live_problems(bench), [])

    def test_a_full_region_not_said(self):
        bench = Bench(self, faults=[NewCallTests.FULL])
        bench.plant('"VpcLimitExceeded|maximum number of VPCs"', '"never"')
        result = bench.run()
        self.sound(result)
        self.assertNotEqual(no_room_problems(result, "maximum"), [], result.brief())

    def test_no_look_for_what_an_earlier_run_left(self):
        case = LeftBeforeTests("test_what_earlier_runs_left")
        self.addCleanup(case.doCleanups)
        bench = case.bench()
        bench.plant("        if not found:\n            return\n", "        return\n")
        result = bench.run()
        self.sound(result)
        self.assertNotEqual(left_before_problems(result, *case.lines()), [], result.brief())

    def test_a_look_that_failed_taken_as_nothing_left(self):
        bench = Bench(self, faults=[{"kind": "iam list-roles", "do": "error", "code": "AccessDenied", "message": "no"}])
        bench.plant(
            "                [None]\n                if not isinstance(things, list)\n",
            "                []\n                if not isinstance(things, list)\n",
        )
        result = bench.run()
        self.sound(result)
        self.assertNotEqual(left_before_problems(result), [], result.brief())

    def test_a_failed_attach_passed_over(self):
        bench = Bench(self, faults=[NewCallTests.ATTACH_FAULT])
        bench.plant(
            '            if "NoSuchEntity" not in answer.reason:\n                break\n',
            '            self.fact("an attached policy")\n            return\n',
        )
        result = bench.run()
        self.sound(result)
        self.assertNotEqual(attached_problems(result), [], result.brief())

    def test_a_disks_change_read_once(self):
        bench = Bench(self)
        bench.plant('if state in ("optimizing", "completed"):', "if state:")
        result = bench.run()
        self.sound(result)
        self.assertNotEqual(growth_problems(result), [], result.brief())

    def test_a_removal_that_leaves_the_policy_on(self):
        bench = Bench(self)
        bench.plant(
            '        answer = self.call("iam detach-role-policy", "--role-name", name, "--policy-arn", READ_ONLY)\n',
            "        answer = Answer(0)\n",
        )
        case = HalfMadeTests("test_delete_failed")
        result, _ = case.cleaned_after_a_kill(bench, "iam list-attached-role-policies")
        self.sound(result)
        self.assertTrue(result.last.startswith("Not removed: "), result.brief())
        self.assertIn("role " + result.name(), bench.left())

    FILTER = " and self.owns_disk(v)"

    def test_the_guard_holds_when_the_look_up_gives_too_much(self):
        bench = Bench(self)
        bench.plant(self.FILTER, "")
        result = GuardTests("test_another_runs_volume_is_never_deleted").foreign_volume(bench)
        self.assertEqual(guard_problems(result, GuardTests.FOREIGN), [], result.brief())

    def test_no_guard_on_a_delete(self):
        bench = Bench(self)
        bench.plant(self.FILTER, "")
        bench.plant('            raise ValueError("not a name of this run")\n', "            return name\n")
        bench.plant("if not self.owns_disk(disk):", "if False:")
        result = GuardTests("test_another_runs_volume_is_never_deleted").foreign_volume(bench)
        self.sound(result)
        self.assertNotEqual(guard_problems(result, GuardTests.FOREIGN), [], result.brief())


class SideBySideTests(Base):
    """The runner itself, on a small file of tests that uses it."""

    SMALL = """import importlib.util, os, subprocess, sys, tempfile, time, unittest
spec = importlib.util.spec_from_file_location("runner", {runner!r})
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)


class SmallTests(unittest.TestCase):
    def test_good(self):
        print("Said by a good one")

    def test_other(self):
        pass

{more}

class ZzNoStandInLeftTests(runner.ZzNoStandInLeftTests):
    def test_no_stand_in_is_left(self):
        print("Looked in", os.getpid())
        super().test_no_stand_in_is_left()


if __name__ == "__main__":
    sys.exit(runner.main(sys.argv[1:], sys.modules["__main__"]))
"""
    DIES = "    def test_dies(self):\n        os._exit(3)\n"
    # Its pipe is closed for a while before it ends, as Windows does at times for a worker that dies.
    DIES_SLOWLY = "    def test_dies(self):\n        os.close(1)\n        time.sleep(0.5)\n        os._exit(3)\n"
    MISSING = "    if '--worker' not in sys.argv:\n        def test_not_in_a_worker(self):\n            pass\n"
    # A process that stays in a folder of the runner's until it is told to end.
    STAYS = (
        "        code = 'import sys; sys.path.insert(0, sys.argv[1]); import stand_in; '\n"
        "        code += 'context = stand_in.living(sys.argv[2]); context.__enter__(); '\n"
        "        code += 'print(1, flush=True); stand_in.stay(sys.argv[2], 60)'\n"
        "        child = subprocess.Popen([sys.executable, '-c', code, runner.compiled().name, folder],\n"
        "                                 stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)\n"
        "        child.stdout.readline()\n"
    )
    LEAKS = (
        "    def test_leaks(self):\n        folder = tempfile.mkdtemp()\n"
        "        runner.FOLDERS.append(folder)\n" + STAYS
    )
    # A process that is no stand-in, whose number the log of a run holds: what a number given out again is.
    NOT_OURS = (
        "    def test_not_ours(self):\n        folder = tempfile.mkdtemp()\n"
        + STAYS
        + "        self.addCleanup(child.wait)\n        self.addCleanup(runner.end_all, folder)\n"
        "        bench = runner.Bench(self)\n"
        "        with open(bench.aws / 'log.jsonl', 'a') as log:\n"
        "            print(runner.json.dumps({'phase': 'start', 'pid': child.pid}), file=log)\n"
        "        bench.close()\n"
        "        would = os.path.exists(os.path.join(tempfile.gettempdir(), 'would-end'))\n"
        "        self.assertFalse(would, 'A process that is not ours was ended')\n"
        "        self.assertEqual(runner.gone(folder, 1), 1, 'A process that is not ours was ended')\n"
    )
    # The fault of 2026-12-27, put back but for the kill itself, which MUST NOT stand here even as a plant: it
    # writes down which numbers it would have ended.
    BY_NUMBER = (
        "        left = gone(self.aws)\n        if left:\n",
        (
            "        left = gone(self.aws)\n        for entry in self.log():\n"
            "            with open(Path(tempfile.gettempdir()) / 'would-end', 'a') as out:\n"
            "                print(entry['pid'], file=out)\n        if left:\n"
        ),
    )

    def small(self, more="", loosened=None, args=("--jobs", "2")):
        folder = Path(tempfile.mkdtemp(prefix="age-runner-"))
        self.addCleanup(shutil.rmtree, folder, True)
        runner = folder / "scripts" / "runner.py"
        runner.parent.mkdir()
        text = Path(__file__).read_text(encoding="utf-8")
        if loosened:
            # A plant of one line stands here too, and one of several lines is written otherwise here.
            self.assertEqual(text.count(loosened[0]), 1 if "\n" in loosened[0] else 2)
            text = text.replace(loosened[0], loosened[1])
        runner.write_text(text, encoding="utf-8")
        small = folder / "small.py"
        small.write_text(self.SMALL.format(runner=str(runner), more=more), encoding="utf-8")
        done = subprocess.run(
            [sys.executable, "-I", "-B", str(small)] + list(args),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=120,
            env=dict(os.environ, TMP=str(folder), TEMP=str(folder), TMPDIR=str(folder)),
        )
        # Python ends a line of a child's text with \r\n on Windows.
        return done.returncode, done.stdout.decode("utf-8", "replace").replace("\r\n", "\n")

    def test_all_good(self):
        code, out = self.small()
        self.assertEqual(code, 0, out)
        self.assertRegex(out, r"\nRan 3 tests in \d+s\s+OK\s*$")
        self.assertIn("Said by a good one", out)
        self.assertEqual(len(set(re.findall(r"Looked in (\d+)", out))), 2, "Each worker looks\n" + out)

    def test_a_failure_with_its_output(self):
        code, out = self.small("    def test_bad(self):\n        self.fail('Planted words')\n")
        self.assertEqual(code, 1, out)
        self.assertRegex(out, r"FAILED: SmallTests\.test_bad\n-+\nTraceback")
        self.assertIn("Planted words", out)
        self.assertRegex(out, r"\nRan 4 tests in \d+s\s+FAILED: SmallTests\.test_bad\s*$")

    def dies(self, loosened=None, more=DIES):
        code, out = self.small(more, loosened)
        self.assertIn("\nRan 4 tests", out)
        return code == 1 and "FAILED: SmallTests.test_dies" in out and "exit code 3" in out

    def missing(self, loosened=None):
        code, out = self.small(self.MISSING, loosened)
        self.assertIn("\nRan 4 tests", out)
        return code == 1 and "SmallTests.test_not_in_a_worker" in out.splitlines()[-1]

    def test_a_worker_that_dies(self):
        self.assertTrue(self.dies())
        self.assertTrue(self.dies(more=self.DIES_SLOWLY))

    def test_a_test_with_no_result(self):
        self.assertTrue(self.missing())

    def test_a_process_that_one_worker_left(self):
        code, out = self.small(self.LEAKS)
        self.assertEqual(code, 1, out)
        self.assertIn("ZzNoStandInLeftTests.test_no_stand_in_is_left", out.splitlines()[-1])

    def not_ours(self, loosened=None):
        code, out = self.small(self.NOT_OURS, loosened)
        self.assertIn("\nRan 4 tests", out)
        if code:
            self.assertIn("A process that is not ours was ended", out)
        return code == 0

    def test_a_process_that_is_not_ours_is_left_alone(self):
        self.assertTrue(self.not_ours())

    def test_the_kill_by_number_put_back_fails_that(self):
        self.assertFalse(self.not_ours(self.BY_NUMBER))

    def test_a_loosened_runner_fails_these(self):
        self.assertFalse(self.dies(('"bad": [[name, words] for name in unit]', '"bad": []')))
        self.assertFalse(self.dies(("process.wait(5)", "process.kill()"), self.DIES_SLOWLY))
        self.assertFalse(self.missing(("in sorted(asked - ended - named)]", "in ()]")))

    def test_beside_others(self):
        code, out = self.small(args=("--jobs", "2", "--beside-others"))
        self.assertEqual(code, 0, out)
        count, harmed = re.search(r"\nOthers: (\d+) processes ran beside the test, (\d+) harmed\s*$", out).groups()  # pyright: ignore[reportOptionalMemberAccess]  # With none, the test fails
        self.assertGreater(int(count), 8, out)
        self.assertEqual(harmed, "0", out)

    def test_others_that_are_ended_are_seen(self):
        others = Others()
        others.staying[0].kill()
        others.staying[0].wait()
        self.assertEqual(len(others.end()), 2, "It had ended, and not as it should")

    def test_a_name_runs_that_test_alone(self):
        code, out = self.small(self.DIES, args=("SmallTests.test_other",))
        self.assertEqual(code, 0, out)
        self.assertIn("Ran 1 test ", out)


class ZzNoStandInLeftTests(unittest.TestCase):
    """Last by name: nothing this file started is still running."""

    def test_no_stand_in_is_left(self):
        left = [folder for folder in FOLDERS if gone(folder)]
        for folder in left:
            end_all(folder)
        self.assertEqual(len(left), 0)


# ---------------------------------------------------------------------------------------------
# The tests side by side
# ---------------------------------------------------------------------------------------------

# A test sends Ctrl+Break. On Windows that goes to processes of the sender's console, so each process that
# runs tests MUST have a console that nothing else is on: not the person's, and not another run's.
OWN_CONSOLE = {"creationflags": subprocess.CREATE_NO_WINDOW} if WINDOWS else {}  # pyright: ignore[reportAttributeAccessIssue]  # Windows alone has it

LAST = "ZzNoStandInLeftTests"
# The longest tests start first, so that none is left to run alone at the end.
LONG = (
    "SignalTests.test_in_a_deploy",
    "RefusalTests.test_answers",
    "WholeRunTests",
    "RefusedToStartTests.test_a_look_up",
    "PlantTests",
)


class Collected(unittest.TestResult):
    """What a worker says of its tests: those that ended, and each failure with its text."""

    def __init__(self):
        super().__init__()
        self.ended = []

    def stopTest(self, test):
        super().stopTest(test)
        self.ended.append(name_of(test))


def name_of(test):
    return test.id().replace("__main__.", "", 1)


def worker(module):
    """Runs each list of names that a line of stdin gives, and answers each with one line."""
    answers = sys.stdout
    for line in sys.stdin:
        suite = unittest.defaultTestLoader.loadTestsFromNames(json.loads(line), module)
        result, said = Collected(), io.StringIO()
        sys.stdout = sys.stderr = said
        try:
            suite.run(result)
        finally:
            sys.stdout, sys.stderr = answers, sys.__stderr__
        bad = [[name_of(test), text] for test, text in result.failures + result.errors]
        answers.write(json.dumps({"ended": result.ended, "bad": bad, "said": said.getvalue()}) + "\n")
        answers.flush()
    return 0


def units_of(module):
    """The tests' names in lists that each run whole in one worker, and the last test's name. The
    tests of a class that shares one run are one list."""
    units, last = [], []
    for suite in unittest.defaultTestLoader.loadTestsFromModule(module):
        assert isinstance(suite, unittest.TestSuite)
        tests = list(suite)
        names = [name_of(test) for test in tests]
        if names and names[0].startswith(LAST):
            last = names
        elif tests and hasattr(tests[0], "shared"):
            units.append(names)
        else:
            units += [[name] for name in names]
    units.sort(key=lambda unit: not unit[0].startswith(LONG))
    return units, last


def side_by_side(module, jobs, verbose):
    """Runs every test of `module` in `jobs` workers and prints one summary. Returns the exit code."""
    began = time.monotonic()
    units, last = units_of(module)
    waiting, lock = queue.Queue(), threading.Lock()
    asked = {name for unit in units for name in unit + last}
    ended, bad = set(), []
    for unit in units:
        waiting.put(unit)

    def start():
        return subprocess.Popen(
            [sys.executable, "-I", "-B", str(Path(module.__file__).resolve()), "--worker"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            encoding="utf-8",
            **OWN_CONSOLE,
        )

    def ask(process, unit):
        """Whether the worker answered. One that did not has failed what it was asked."""
        since = time.monotonic()
        # No test takes near this long. The worker goes by its handle, and then fails what it was asked.
        limit = threading.Timer(900, process.kill)
        limit.start()
        answer: dict[str, Any]
        try:
            process.stdin.write(json.dumps(unit) + "\n")
            process.stdin.flush()
            answer = json.loads(process.stdout.readline())
        except OSError, ValueError:
            # Its pipe closes a little before it has ended, and a kill in between would hide its own exit code.
            try:
                process.wait(5)
            except subprocess.TimeoutExpired:
                process.kill()
            words = "The worker ended with exit code {} and no result".format(process.wait())
            answer = {"ended": [], "bad": [[name, words] for name in unit], "said": ""}
        finally:
            limit.cancel()
        with lock:
            ended.update(answer["ended"])
            bad.extend(answer["bad"])
            sys.stderr.write(answer["said"])
            if verbose:
                failed = {name for name, _ in answer["bad"]}
                for name in unit:
                    print(
                        name,
                        "...",
                        "FAILED" if name in failed else "ok",
                        "({:.1f}s)".format(time.monotonic() - since),
                        flush=True,
                    )
        return process.returncode is None

    def end(process):
        for stream in (process.stdin, process.stdout):
            try:
                stream.close()
            except OSError:
                pass
        process.wait()

    def drive():
        process = start()
        try:
            while True:
                try:
                    unit = waiting.get_nowait()
                except queue.Empty:
                    break
                if not ask(process, unit):
                    end(process)
                    process = start()
            # Each worker looks for what it left itself.
            if last:
                ask(process, last)
        finally:
            end(process)

    drivers = [threading.Thread(target=drive, daemon=True) for _ in range(jobs)]
    for driver in drivers:
        driver.start()
    for driver in drivers:
        while driver.is_alive():
            driver.join(0.5)
    named = {name for name, _ in bad}
    bad += [[name, "The test was asked for and has no result"] for name in sorted(asked - ended - named)]
    for name, text in bad:
        print("\n{}\nFAILED: {}\n{}\n{}".format("=" * 70, name, "-" * 70, text.rstrip()))
    print("\nRan {} tests in {:.0f}s\n".format(len(asked), time.monotonic() - began))
    print("FAILED: {}".format(", ".join(sorted({name for name, _ in bad}))) if bad else "OK")
    return 1 if bad else 0


class Others:
    """Processes that are not the test's, for `--beside-others`: ones that come and go, so that the system gives the
    numbers of the test's own out again, and ones that stay for some seconds and are started all along, so that
    they are what gets such a number and is alive when somebody looks for it. Each MUST end by itself, with its
    own exit code. On 2026-12-27 the test ended such ones on a laptop, and nothing in it looked. None harmed is
    evidence and no proof."""

    CODE = "import sys; sys.stdin.read(); sys.exit(7)"
    STAYS, MOST = 8.0, 12  # Seconds, past the 5 that a stand-in is given; and how many at once a thread.

    def __init__(self):
        self.over, self.count, self.harmed, self.lock = threading.Event(), 0, [], threading.Lock()
        self.staying = [self.start() for _ in range(8)]
        self.threads = [threading.Thread(target=self.churn, daemon=True) for _ in range(4)]
        for thread in self.threads:
            thread.start()

    def start(self):
        """One that ends when its stdin does."""
        return subprocess.Popen([sys.executable, "-I", "-S", "-c", self.CODE], stdin=subprocess.PIPE, **OWN_CONSOLE)

    def harm(self, line):
        with self.lock:
            self.harmed.append(line)

    def let_end(self, process):
        if process.poll() is not None:
            self.harm("One had ended before it was let to, with exit code {}".format(process.returncode))
        with contextlib.suppress(OSError):
            process.stdin.close()
        code = process.wait()
        with self.lock:
            self.count += 1
        if code != 7:
            self.harm("One ended with exit code {}".format(code))

    def churn(self):
        kept = []
        try:
            while not self.over.is_set():
                self.let_end(self.start())
                if len(kept) < self.MOST:
                    kept.append((time.monotonic() + self.STAYS, self.start()))
                while kept and kept[0][0] < time.monotonic():
                    self.let_end(kept.pop(0)[1])
        except Exception as error:
            # A thread that ends without a word would read as none harmed.
            self.harm("No more could be started: {}".format(type(error).__name__))
        for _, process in kept:
            self.let_end(process)

    def end(self):
        """What was harmed, one line each."""
        self.over.set()
        for thread in self.threads:
            thread.join()
        for process in self.staying:
            self.let_end(process)
        return self.harmed


def main(argv, module):
    parser = argparse.ArgumentParser(allow_abbrev=False)
    parser.add_argument("--jobs", type=int, default=min(8, max(1, (os.cpu_count() or 2) // 2)))
    parser.add_argument("-v", "--verbose", action="store_true")
    parser.add_argument("--worker", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--alone", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument(
        "--beside-others",
        action="store_true",
        help="Run beside processes that are not the test's, and fail when one of them is ended",
    )
    parser.add_argument("names", nargs="*", help="Run these tests alone, one after another")
    given = parser.parse_args(argv)
    if given.jobs < 1:
        parser.error("--jobs MUST be 1 or more")
    if given.worker:
        return worker(module)
    if given.beside_others:
        others = Others()
        code = main([word for word in argv if word != "--beside-others"], module)
        harmed = others.end()
        print("Others: {} processes ran beside the test, {} harmed".format(others.count, len(harmed)))
        for line in harmed[:20]:
            print(line)
        return 1 if harmed else code
    if given.names and WINDOWS and not given.alone:
        done = subprocess.run(
            [sys.executable, "-I", "-B", str(Path(module.__file__).resolve()), "--alone"] + argv,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            **OWN_CONSOLE,
        )
        print(done.stdout.decode("utf-8", "replace"))
        return done.returncode
    if given.names:
        done = unittest.main(module, argv=sys.argv[:1] + given.names, exit=False, verbosity=2 if given.verbose else 1)
        return 0 if done.result.wasSuccessful() else 1
    return side_by_side(module, given.jobs, given.verbose)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:], sys.modules["__main__"]))
