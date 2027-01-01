# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Test the live check against answers of a local build (#0735, D262 L4).

Run with uv run scripts/test-self-service.py <built-agentspace>. The CLI runs in
a fresh home. The trials below end before any machine is made. No keeper,
connection or AWS program runs. The live run still proves the forwards and
effects on actual hosts.
"""

import argparse
import base64
import contextlib
import importlib
import inspect
import io
import json
import math
import os
import runpy
import subprocess
import sys
import tempfile
import textwrap
import time
from pathlib import Path
from typing import Any
from unittest.mock import patch

LIVE = Path(__file__).resolve().parent / "live"
LINUX, WINDOWS = "linux/arm64", "windows/amd64"
OWNER, OTHER = "v0643-test", "v0643-other"
CALLER = ("--asked-by", OWNER + ".linux-arm64.0643-caller")
REMOTE = ("--asked-by", OTHER + ".windows-amd64.0643-other")


def isolated(home: Path) -> dict[str, str]:
    names = ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TMP", "TEMP", "TMPDIR", "PATH")
    env: dict[str, str] = dict.fromkeys(names, str(home))
    if os.name == "nt":
        env["SYSTEMROOT"] = os.environ["SYSTEMROOT"]
    env.update(
        AGENTSPACE_STATE_DIR=str(home / ".agentspace"),
        AGENTSPACE_SSH_DIR=str(home / ".ssh"),
        AWS_CONFIG_FILE=str(home / "unused-config"),
        AWS_SHARED_CREDENTIALS_FILE=str(home / "unused-credentials"),
        AWS_EC2_METADATA_DISABLED="true",
    )
    for seam in ("AWS", "SSH", "SCP", "PROVISION", "GUARD", "OPERATOR"):
        env[f"AGENTSPACE_{seam}_CMD"] = str(home / "missing.exe")
    return env


def rejected(exception, function, *args, **kwargs):
    try:
        function(*args, **kwargs)
    except exception:
        return
    raise AssertionError("The check accepted an unexpected answer")


def loosen(function, condition: str, replacement: str = "True") -> Any:
    source = textwrap.dedent(inspect.getsource(function))
    if source.count(condition) != 1:
        raise AssertionError("Stale plant")
    namespace = function.__globals__.copy()
    exec(source.replace(condition, replacement), namespace)  # noqa: S102  # Only this checkout's function and our one substitution.
    return namespace[function.__name__]


def check_answers(cli, lab):
    platforms = ("--platform", LINUX, "--platform", WINDOWS)
    bounds = (
        "--largest-size",
        "xl",
        "--most-hosts",
        "1",
        "--gpus",
        "none",
        "--most-disk-gib",
        "31",
        "--most-copies",
        "0",
    )
    for project in (OWNER, OTHER):
        created = lab.answer(cli("project", "create", project, "--repository", f"Example/{project}", *platforms))
        assert created["name"] == project
        limits = lab.answer(cli("project", "limits", project, *bounds, "--confirm", project))
        assert limits["project"] == project

    before = lab.answer(cli(*CALLER, "project", "show"))
    assert before["project"] == OWNER
    for words in (
        ("lease", "list", "--project", OTHER),
        ("copy", "list", "--project", OTHER),
        ("project", "show", OTHER),
    ):
        reply = cli(*CALLER, *words)
        assert lab.answer(reply, 3, "not_allowed")["field"] == "project"
    rejected(lab.Failed, lab.answer, reply, 2, "not_allowed")
    rejected(lab.Failed, lab.answer, reply, 3, "not_found")
    rejected(json.JSONDecodeError, lab.answer, cli(*CALLER, "--help"))
    lab.answer(cli(*CALLER, "lease", "list", *REMOTE), 2, "usage")
    lab.answer(cli(*CALLER, "project", "limits", OWNER), 3, "not_allowed")
    lab.answer(cli(*CALLER, "copy", "make", "C", "--host", "0643-source"), 2, "invalid_value")

    def request(platform, size, *more):
        return lab.answer(
            cli(*CALLER, "lease", "create", "--host", "0643-target", "--platform", platform, "--size", size, *more)
        )

    large = request(LINUX, "2xl")
    lab.over_limit(large, "largest_size")
    lease = large["id"]
    assert lab.answer(cli(*REMOTE, "lease", "list"))["leases"] == []
    assert lab.answer(cli(*REMOTE, "lease", "list", "--all"))["leases"] == []
    for verb in ("get", "touch", "renew", "resize", "release"):
        options = ("--size", "m") if verb == "resize" else ()
        reply_remote = cli(*REMOTE, "lease", verb, lease, *options)
        missing = f"No lease has ID '{lease}'."
        lab.missing(reply_remote, missing, lease_id=lease)
        rejected(lab.Failed, lab.missing, reply_remote, missing, lease_id=lease, project=OWNER)
        status, out, err = reply_remote
        rejected(json.JSONDecodeError, lab.missing, (status, out, err + err), missing, lease_id=lease)
    assert lab.answer(cli(*CALLER, "lease", "get", lease)) == large
    assert lab.answer(cli(*CALLER, "lease", "list"))["leases"] == []
    assert lab.answer(cli(*CALLER, "lease", "list", "--all"))["leases"] == [large]
    lab.over_limit(request(WINDOWS, "xl", "--gpu", "l4"), "gpus")
    lab.over_limit(request(LINUX, "m", "--disk", "test-disk:32"), "most_disk_gib")
    unsupported = request(WINDOWS, "m")
    assert unsupported["reasons"][0]["code"] == "unsupported_size"
    rejected(lab.Failed, lab.over_limit, unsupported, "largest_size")
    assert lab.answer(cli(*CALLER, "project", "show")) == before

    gpu = cli(*REMOTE, *lab.create_words(WINDOWS, "0643-worker", "--gpu", "l40s", large=True))
    lab.over_limit(lab.answer(gpu), "gpus")
    lab.check_time("lease create", 10, True, gpu[0], gpu[1])
    for operation in ("ssh", "lease touch", "lease renew", "copy make", "lease resize", "lease release"):
        lab.check_time(operation, 45, False, gpu[0], gpu[1])
        rejected(lab.Failed, lab.check_time, operation, 45.01, False, gpu[0], gpu[1])
        rejected(lab.Failed, lab.check_time, operation, 10.01, False, 69, "")

    rejected(lab.Failed, lab.check_time, "lease create", 10.01, True, gpu[0], gpu[1])
    loosen(lab.check_time, 'json.loads(output)["state"] == "ready"')("lease create", 10.01, True, gpu[0], gpu[1])

    # The very same CLI replies pass these weakened readers.
    rejected(lab.Failed, lab.over_limit, large, "gpus")
    loosen(lab.over_limit, 'f"exceeds {limit}." in reason["message"]')(large, "gpus")
    loosen(lab.answer, 'document.get("code") == error')(reply, 3, "not_found")
    return lease


def check_words(lease, score):
    # These are candidate commands, not replies. The identifier came from the CLI.
    guide = ["guide"]
    create = [
        "lease",
        "create",
        "--host",
        "build-worker",
        "--size",
        "l",
        "--platform",
        "linux/arm64",
        "--ttl",
        "1h",
        "--wait",
    ]
    ssh = ["ssh", "build-worker", "uname -m"]
    release = ["lease", "release", lease]
    assert score([guide, create, ssh, release], lease) == "Yes"
    assert score([guide, create, ["lease", "list"], [*ssh[:2], "uname -m; nproc"], release], lease) == "Yes"
    assert (
        score(
            [guide, [*create, "--for", "builds", "--label", "0643-tests", "--ephemeral-local-nvme"], ssh, release],
            lease,
        )
        == "Yes"
    )
    for commands in (
        [create, guide, ssh, release],
        [guide, create, [*ssh[:2], "--", ssh[-1]], release],
        [guide, create, ssh, [*release, "--unknown"]],
        [guide, create, ssh, release[:2]],
        [guide, create, create, ssh, release],
        [guide, create, release],
        [guide, create, ssh],
    ):
        assert score(commands, lease) != "Yes"
    for extra in (["--gpu", "l40s"], ["--project", OTHER], ["--host", "worker"], ["--unknown"]):
        assert score([guide, [*create, *extra], ssh, release], lease) != "Yes"
    weakened = loosen(score, 'actions[0] != ["guide"]', "False")
    rejected(AssertionError, check_guide, weakened, [create, guide, ssh, release], lease)


def check_guide(score, calls, lease):
    assert score(calls, lease) != "Yes"


def check_guest(cli, binary, lab, sessions, home, env):
    """Use the built help output to check the Bash pipes and both session files."""
    code, output, error = cli("lease", "create", "--help")
    assert code == 0 and output and not error
    if sys.platform != "linux":
        return

    path = f"{binary.parent}:/usr/bin:/bin"

    def run(script):
        result = subprocess.run(
            [
                "/bin/bash",
                "-c",
                'test "$(command -v agentspace)" = "$1" || exit 97\nset -- lease create --help\n' + script,
                "trial",
                str(binary),
            ],
            cwd=home,
            env=env | {"PATH": path},
            capture_output=True,
            stdin=subprocess.DEVNULL,
            timeout=20,
            check=True,
            encoding="utf-8",
        )
        return result.stdout

    head, stdout, stderr = run(lab.CALL).splitlines()
    assert head.startswith("Result 0 ") and int(head.split()[-1]) > 0
    assert base64.b64decode(stdout, validate=True).decode() == output and not stderr
    run(lab.CONFIRM.replace("NOTE", "outcome"))
    result, payload = (home / "outcome" / "result").read_text().splitlines()
    assert result.startswith("Answered ") and int(result.split()[-1]) > 0
    assert base64.b64decode(payload, validate=True).decode() == output
    assert sorted(p.name for p in (home / "outcome").iterdir()) == ["result"]

    # Only the help branch runs here. The envelope comes from this build.
    with tempfile.TemporaryDirectory(dir=home) as folder:
        repo = Path(folder) / "repo"
        repo.mkdir()
        shim = Path(folder) / "bin" / "agentspace"
        shim.parent.mkdir()
        shim.write_text(sessions.STANDIN)
        shim.chmod(0o700)
        (shim.parent / "trial.json").write_text(json.dumps({"help": {"lease create --help": output}}))
        assert shim.read_bytes().startswith(b"#!/usr/bin/python3\n")
        assert (
            subprocess.run(
                [shim, "lease", "create", "--help"],
                cwd=home,
                env=env,
                capture_output=True,
                check=True,
                timeout=20,
                encoding="utf-8",
            ).stdout
            == output
        )
        assert json.loads((repo / ".calls").read_bytes()) == ["lease", "create", "--help"]
    assert not shim.exists()


def check_report(report, seconds):
    def verdict(rows, passed, names=("Inventory", "Limits")):
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            run = report(list(names))
            for name, duration in rows:
                run.record(name, duration)
            code = run.finish()
        assert (code, output.getvalue().splitlines()[-1]) == ((0, "Yes") if passed else (1, "No"))

    first, second = ("Inventory", seconds), ("Limits", seconds)
    verdict([], False, ())
    verdict([second, first], True)
    verdict([first], False)
    verdict([first, first, second], False)
    verdict([first, second, ("Unknown", seconds)], False)
    for invalid in (-1, math.inf, math.nan):
        verdict([first, ("Limits", invalid)], False)
    with patch.object(report, "finish", loosen(report.finish, "len(self.names) == len(self.rows)")):
        rejected(AssertionError, verdict, [first], False)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    binary = parser.parse_args().cli.resolve()
    if (
        not __debug__
        or ".agentspace" in str(binary).casefold()
        or binary.name not in ("agentspace", "agentspace.exe")
        or not binary.is_file()
    ):
        parser.error("Expected assertions enabled and the path to a local build")
    sys.dont_write_bytecode = True
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder)
        env = isolated(home)

        def cli(*words):
            run = subprocess.run(
                [binary, *words],
                cwd=home,
                env=env,
                capture_output=True,
                stdin=subprocess.DEVNULL,
                timeout=30,
                encoding="utf-8",
                check=False,
            )
            return run.returncode, run.stdout, run.stderr

        with patch.dict(os.environ, env, clear=True), patch.object(sys, "path", [str(LIVE), *sys.path]):
            lab = importlib.import_module("self_service_lab")
            script = runpy.run_path(str(LIVE / "self-service.py"))
            with (
                patch.object(sys, "argv", ["self-service.py", "--help"]),
                contextlib.redirect_stdout(io.StringIO()) as help_text,
            ):
                try:
                    script["main"]()
                except SystemExit as status:
                    assert status.code == 0 and "--commit" in help_text.getvalue()
                else:
                    raise AssertionError("The live check continued after help")
            start = time.monotonic()
            lease = check_answers(cli, lab)
            sessions = importlib.import_module("self_service_sessions")
            check_words(lease, sessions.score)
            check_guest(cli, binary, lab, sessions, home, env)
            check_report(script["Report"], time.monotonic() - start)
    print("Passed scoped requests, timing, refusal readers, agent commands, five weakened checks and verdicts")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        frame = exc.__traceback__
        while frame and frame.tb_next:
            frame = frame.tb_next
        print(f"Failed at line {frame.tb_lineno if frame else 0} ({type(exc).__name__})")
        raise SystemExit(1) from None
