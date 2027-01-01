# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""On agentspace's EC2 host, runs tests on the Windows test fleet, through the laptop's relay (#0629, D238). Process tool.

RFC 2119 keywords; the capitals are load-bearing. docs/windows-tests.md is the guide.

    uv run scripts/live/windows-fleet-run.py [--spool <dir>] [--runs <dir>] [--repo <dir>] <command> ...

- For Windows it reaches no host by itself. It leaves a job in the spool, `feed` hands it to the relay on the laptop
  (windows-fleet.py), and the relay brings the masked answer back. A job is a script, a wake or a sleep, and nothing else.
- What runs on a host is a pushed commit, which the host fetches from GitHub. Test files, the list and the parts' table are
  read from that commit, never from the checkout.
- It writes every planned piece down before it queues one, so a piece that has no result is named and never left out.
- A tag that was used is refused: no run writes over another's evidence.
- It starts git, and for `here` the heavy gate, locally or over `agentspace ssh`. It reads no credential and no token.

Exit 0: clean. 1: something is not clean, or a host failed, each named. 2: refused before anything ran. 3: not ended in time.
"""

import argparse
import base64
import collections
import concurrent.futures
import hashlib
import json
import os
import pathlib
import re
import shlex
import shutil
import subprocess
import sys
import threading
import time
import uuid
from collections.abc import Callable
from typing import Any, Literal, NoReturn, TypedDict, overload

HERE = pathlib.Path(__file__).resolve().parent
HOST_PROGRAM = HERE / "windows-fleet-host.py"
TABLE = "scripts/live/windows-fleet-parts.json"
WHOLE = (
    "conformance/operator",
    "conformance/lease-cli",
    "conformance/keeper",
    "conformance/schemas",
    "box/windows/tests",
)
CASES = r"(?:-Id|Get-Selected|Invoke-Case)\s+'([^']+)'"
PAUSE = float(os.environ.get("WINDOWS_FLEET_PAUSE") or 8)  # Seconds between two looks at the hosts. The tests set it.
ON_REQUEST = 2000  # A case that a file runs only when it is named waits for a real time limit of half an hour.
TAKEN_IN = 120  # Seconds in which the relay MUST have taken a job, or it is taken back.
HEAD = """$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
"""
# The test user's task runs this. scripts/live/windows-fleet-user.ps1 writes the same two lines.
RUNNER = r"""$python=[IO.File]::ReadAllText('C:\t\python.txt').Trim()
& $python -I C:\t\windows-fleet-host.py --root C:\t serve *>> C:\t\out\runner.log
"""


class Refused(Exception):
    """Nothing was run, and why."""


class Answer(TypedDict):
    """What came back from a host: the exit is None when no answer came."""

    exit: int | None
    seconds: float
    text: str


class Folder(TypedDict):
    """What the report counts for one folder of tests."""

    files: set[str]
    short: set[str]
    pieces: int
    ended: int
    n: collections.Counter[str]


# JSON documents: a piece of a run and the run's plan, as plan.json holds them, and a piece's result from its host.
Piece = dict[str, Any]
Plan = dict[str, Any]
Result = dict[str, Any]


def clock(when: float | None = None) -> str:
    return time.strftime("%I:%M%p", time.localtime(when)).lstrip("0").lower()


def put(path: pathlib.Path, data: bytes | str) -> None:
    part = path.with_name(f"{path.name}.{uuid.uuid4().hex[:8]}.part")
    part.write_bytes(data if isinstance(data, bytes) else data.encode())
    os.replace(part, path)


def put_json(path: pathlib.Path, value: object, indent: int | None = None) -> None:
    put(path, json.dumps(value, indent=indent))


def b64(data: bytes | str) -> str:
    return base64.b64encode(data if isinstance(data, bytes) else data.encode()).decode()


# ---- The spool and its feed -------------------------------------------------------------------------------------------


def open_spool(folder: str) -> pathlib.Path:
    spool = pathlib.Path(folder).expanduser().resolve()
    spool.mkdir(mode=0o700, parents=True, exist_ok=True)
    for part in ("jobs", "taken", "out", "runs"):
        (spool / part).mkdir(mode=0o700, exist_ok=True)
    return spool


def feed(spool: pathlib.Path) -> NoReturn:
    """Gives new jobs on stdout and takes results on stdin, a JSON line each. The newest feed serves the spool: an older one,
    whose connection MAY be dead without its knowing, sees another name in feed.id and ends before it takes a job."""
    me, hello = uuid.uuid4().hex, threading.Event()
    relay: dict[str, str | None] = {"id": None}
    later: collections.deque[dict[str, Any]] = (
        collections.deque()
    )  # What the reading thread wants said. It MUST NOT write itself: the relay reads nothing
    put(spool / "feed.id", me)  # while it sends its answers, so each side would wait for the other for ever.

    def tell(document: dict[str, Any]) -> None:
        sys.stdout.write(json.dumps(document) + "\n")
        sys.stdout.flush()

    def greet(document: dict[str, Any]) -> None:
        relay["id"] = document.get("relay")
        put_json(spool / "status.json", document)
        for path in sorted((spool / "taken").glob("*.json")) if relay["id"] else []:  # The trial's relay gives no id.
            try:
                if (spool / "out" / path.name).exists():
                    continue
                job, by = json.loads(path.read_text()), path.with_suffix(".by")
                if by.exists() and by.read_text() == relay["id"]:
                    later.append(job)  # It MAY have been lost on the way. The relay runs no id twice.
                else:
                    keep(
                        {"id": job["id"], "host": job.get("host"), "exit": -4, "seconds": 0},
                        b"The relay was started again; it is not known whether this ran\n",
                    )
            except OSError, ValueError, KeyError:
                continue  # Its asker has the answer and took it away, or it is no job. The others are settled all the same.
        hello.set()

    def keep(result: dict[str, Any], text: bytes) -> None:
        name = os.path.basename(str(result["id"]))
        if (spool / "out" / f"{name}.json").exists():
            return  # The first answer stays.
        put(spool / "out" / f"{name}.txt", text)
        put_json(spool / "out" / f"{name}.json", {k: result[k] for k in ("id", "host", "exit", "seconds")})

    def results() -> None:
        for line in sys.stdin:
            try:
                document: Any = json.loads(line)
                if document.get("done"):
                    keep(document, base64.b64decode(document["out"]))
                elif "status" in document:
                    greet(document)
            except Exception as e:  # noqa: BLE001  # The feed MUST go on reading
                later.append({"note": f"A line could not be read: {type(e).__name__}"})
        os._exit(0)

    threading.Thread(target=results, daemon=True).start()
    beat = 0.0
    while True:
        while later:
            tell(later.popleft())
        # What was under way is settled before anything new goes out, so nothing is given before the relay's hello.
        for path in sorted((spool / "jobs").glob("*.json")) if hello.is_set() else []:
            if (spool / "feed.id").read_text() != me:
                break
            try:
                if relay["id"]:
                    put(spool / "taken" / f"{path.stem}.by", relay["id"])
                os.replace(path, spool / "taken" / path.name)
                job = json.loads((spool / "taken" / path.name).read_text())
            except FileNotFoundError, ValueError:
                continue  # Taken back by the one who left it, or not a job.
            tell(job)
        if (spool / "feed.id").read_text() != me:
            tell({"note": "Another feed serves this spool now"})
            sys.stdout.flush()
            os._exit(0)
        if time.monotonic() - beat > 15 or not beat:
            beat = time.monotonic()
            tell({"beat": 1})
        time.sleep(0.3)


def ask(
    spool: pathlib.Path,
    host: str,
    script: bytes | str | None = None,
    act: str | None = None,
    lane: str = "",
    timeout: float = 600,
) -> Answer:
    """One job for one host, and its answer: exit, seconds and text. The exit is None when no answer came."""
    name = f"{time.strftime('%H%M%S')}-{host}-{uuid.uuid4().hex[:8]}"
    job: dict[str, Any] = {"id": name, "host": host, "lane": lane, "timeout": timeout}
    job.update({"act": act} if act else {"script": b64(script)})  # pyright: ignore[reportArgumentType]  # With no act there is a script
    put_json(spool / "jobs" / f"{name}.json", job)
    began, taken = time.monotonic(), None
    while not (spool / "out" / f"{name}.json").exists():
        now = time.monotonic()
        if taken is None and not (spool / "jobs" / f"{name}.json").exists():
            taken = now
        if taken is None and now - began > TAKEN_IN:
            try:
                (spool / "jobs" / f"{name}.json").unlink()  # So it does not run later, when nobody waits for it.
                return {"exit": None, "seconds": 0, "text": "The laptop's relay did not take this. Does it run?\n"}
            except FileNotFoundError:
                continue
        if taken is not None and now - taken > timeout + 90:
            return {"exit": None, "seconds": 0, "text": "No answer came. It is not known whether this ran\n"}
        time.sleep(0.1)
    answer = json.loads((spool / "out" / f"{name}.json").read_text())
    text = (spool / "out" / f"{name}.txt").read_text("utf-8", "replace")
    # Nobody else reads it, and the looks of one big run are hundreds of megabytes. The job goes first: one with no answer
    # beside it is given again.
    for left in ("taken/{}.json", "taken/{}.by", "out/{}.json", "out/{}.txt"):
        (spool / left.format(name)).unlink(missing_ok=True)
    return {"exit": answer["exit"], "seconds": answer["seconds"], "text": text}


def each[T](hosts: list[str], work: Callable[[str], T]) -> dict[str, T]:
    """The same work for every host at once, and each one's answer."""
    with concurrent.futures.ThreadPoolExecutor(max(1, len(hosts))) as pool:
        return dict(zip(hosts, pool.map(work, hosts), strict=True))


def host_numbers(text: str) -> list[str]:
    hosts: list[str] = []
    for part in text.split(","):
        m = re.fullmatch(r"(\d{2,3})(?:-(\d{2,3}))?", part.strip())
        if not m:
            raise Refused(f"Hosts are given as 11-14,20, and '{part}' is not that")
        first, last = m[1], m[2] or m[1]
        if int(last) < int(first) or len(first) != len(last):
            raise Refused(f"'{part}' is no range of hosts")
        hosts += [str(n).zfill(len(first)) for n in range(int(first), int(last) + 1)]
    return list(dict.fromkeys(hosts))


def show(answers: dict[str, Answer]) -> int:
    """Prints each host's answer, and says whether all of them ended well."""
    for host, answer in answers.items():
        print(
            f"== {host}: {'no answer' if answer['exit'] is None else 'exit ' + str(answer['exit'])}, {answer['seconds']} s"
        )
        print(answer["text"].rstrip())
    return (
        0
        if all(a["exit"] == 0 for a in answers.values())
        else 3
        if any(a["exit"] in (None, -1) for a in answers.values())
        else 1
    )


# ---- What runs on a host, as agent ------------------------------------------------------------------------------------

READY = (
    HEAD
    + r"""
$say=[ordered]@{ ok=$false; why=''; user=''; admin=''; encrypts=''; room=[math]::Round((Get-PSDrive C).Free/1GB); changed=$false; board=$false }
function Out-Say([string]$Why) { $say.why=$Why; 'FLEET-READY ' + ($say | ConvertTo-Json -Compress); exit [int](-not $say.ok) }
$t='C:\t'; $f="$t\windows-fleet-host.py"; $want='@@HASH'; $runner=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('@@RUNNER'))
$task=Get-ScheduledTask -TaskName t-runner -ErrorAction SilentlyContinue
if (-not $task) { Out-Say 'It is not set up: it has no task of the test user' }
# agentspace's own set-up of a host sends the board's token there, at every sync. No test host MAY hold one (D211 R4).
$token='C:\Users\agent\.config\localswim\bot.env'
if ((Test-Path $t) -and (Test-Path -LiteralPath $token)) {
  Remove-Item -LiteralPath $token -Force -ErrorAction SilentlyContinue
  if (Test-Path -LiteralPath $token) { Out-Say "The board's token is there, and could not be deleted" }
  $say.board=$true
}
$running=$task.State -eq 'Running'
$pythonVersion='3.15'
$python=if (Test-Path "$t\python.txt") { [IO.File]::ReadAllText("$t\python.txt").Trim() } else { '' }
# uv's folder is cpython-3.15-windows-..., a link to the one with the whole version in its name.
if ($python -notmatch "\\cpython-$([regex]::Escape($pythonVersion))[.-]") { $python='' }
$same=(Test-Path $f) -and (Get-FileHash $f).Hash -eq $want -and $python -and (Test-Path $python) -and
  (Test-Path "$t\runner.ps1") -and [IO.File]::ReadAllText("$t\runner.ps1") -ceq $runner
if (-not $same) {
  # A piece of v1.18's trial stays in run\ as a .ps1 for ever, so it is at work only while a program runs that file.
  $busy=@(Get-ChildItem "$t\q\*.json","$t\q\*.ps1") + @(if ($running) { Get-ChildItem "$t\run\*.json"
    Get-CimInstance Win32_Process | Where-Object { "$($_.CommandLine)".Contains("$t\run\") } })
  if ($busy.Count) { Out-Say "Its program is another one, and $($busy.Count) pieces of another run wait or run there" }
  if (-not $python -or -not (Test-Path $python)) {
    $uv="$t\bin\uv.exe"; [void][IO.Directory]::CreateDirectory("$t\bin")
    if (-not (Test-Path $uv)) { Copy-Item "$env:USERPROFILE\.local\bin\uv.exe" $uv }
    $env:UV_PYTHON_INSTALL_DIR="$t\python"; & $uv python install --no-bin --no-registry $pythonVersion
    $python="$(& $uv python find --managed-python $pythonVersion | Select-Object -Last 1)".Trim()
    if (-not $python.StartsWith("$t\python\") -or -not (Test-Path $python)) { Out-Say 'Python could not be put there' }
    [IO.File]::WriteAllText("$t\python.txt",$python)
  }
  if ($running) {
    Stop-ScheduledTask -TaskName t-runner
    for ($i=0; $i -lt 60 -and (Get-ScheduledTask -TaskName t-runner).State -eq 'Running'; $i++) { Start-Sleep -Milliseconds 500 }
  }
  [IO.File]::WriteAllBytes("$f.new",[Convert]::FromBase64String('@@PROGRAM')); [IO.File]::Move("$f.new",$f,$true)
  [IO.File]::WriteAllText("$t\runner.ps1",$runner,[Text.UTF8Encoding]::new($false)); $say.changed=$true
}
$mine="program=$want"
if ((Get-ScheduledTask -TaskName t-runner).State -ne 'Running') {
  Remove-Item "$t\out\runner.txt" -Force -ErrorAction SilentlyContinue
  Start-ScheduledTask -TaskName t-runner
}
for ($i=0; $i -lt 180; $i++) {
  $is=try { [IO.File]::ReadAllText("$t\out\runner.txt") } catch { '' }
  if ($is.Contains($mine)) { break }; Start-Sleep -Milliseconds 500
}
foreach ($k in 'user','admin','encrypts') { if ($is -match "(?m)\b$k=(\S+)") { $say[$k]=$Matches[1] } }
if (-not $is.Contains($mine)) { Out-Say 'The test user''s program did not start; C:\t\out\runner.log says why' }
if ((Get-ScheduledTask -TaskName t-runner).State -ne 'Running') { Out-Say 'The test user''s task does not go on running' }
if ($say.admin -ne 'False') { Out-Say 'The test user is an administrator, and the tests MUST NOT run as one' }
if ($say.encrypts -ne 'True') { Out-Say 'Windows does not encrypt for the test user' }
$say.ok=$true; Out-Say ''
"""
)
QUEUE = (
    HEAD
    + r"""
$t='C:\t'; $rows=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('@@ROWS')) | ConvertFrom-Json; $most='@@MOST'
$there=@($rows | Where-Object { $n="$($_.name).json"; (Test-Path "$t\q\$n") -or (Test-Path "$t\run\$n") -or (Test-Path "$t\out\$n") })
if ($there.Count) { "FLEET-THERE $($there.Count)"; exit 1 }
if ($most) { [IO.File]::WriteAllText("$t\most.txt",$most) }
foreach ($r in $rows) { [IO.File]::WriteAllText("$t\q\$($r.name).tmp",$r.entry); [IO.File]::Move("$t\q\$($r.name).tmp","$t\q\$($r.name).json") }
"FLEET-QUEUED $(@($rows).Count)"
"""
)
SAY = (
    HEAD
    + r"""
& ([IO.File]::ReadAllText('C:\t\python.txt').Trim()) -I C:\t\windows-fleet-host.py --root C:\t say '@@TAG'
if ($LASTEXITCODE) { exit 1 }
# A host that slept with work in its queue goes on with it when its task runs again.
if ((Get-ScheduledTask -TaskName t-runner).State -ne 'Running' -and (Get-ChildItem C:\t\q\*.json,C:\t\run\*.json)) {
  Start-ScheduledTask -TaskName t-runner
}
"""
)
LOG = (
    HEAD
    + r"""
& ([IO.File]::ReadAllText('C:\t\python.txt').Trim()) -I C:\t\windows-fleet-host.py --root C:\t log '@@NAME'; exit $LASTEXITCODE
"""
)


def marked(answer: Answer, mark: str) -> Any:
    """The document on the answer's line that begins with the mark, or None."""
    for line in answer["text"].splitlines():
        if line.startswith(mark + " "):
            try:
                return json.loads(line[len(mark) + 1 :])
            except ValueError:
                return None
    return None


def last_words(answer: Answer) -> str:
    """What it said last. Its errors only when it said nothing else, since ssh's greeting of each host comes with them."""
    for part in answer["text"].split("\n[stderr]\n"):
        lines = [x for x in part.splitlines() if x.strip()]
        if lines:
            return lines[-1][:300]
    return "It said nothing"


def ready(spool: pathlib.Path, hosts: list[str]) -> bool:
    program = HOST_PROGRAM.read_bytes()
    script = (
        READY.replace("@@HASH", hashlib.sha256(program).hexdigest())
        .replace("@@RUNNER", b64(RUNNER))
        .replace("@@PROGRAM", b64(program))
    )
    good = True
    for host, answer in each(hosts, lambda h: ask(spool, h, script, lane="ready", timeout=600)).items():
        said = marked(answer, "FLEET-READY")
        if said and said.get("ok"):
            print(
                f"{host}: Ready. It runs as a plain user ({said['user']}), encrypts, and has {said['room']} GB free on C:"
                + (". Its program was put there now" if said.get("changed") else "")
                + (". The board's token was there, and was deleted" if said.get("board") else "")
            )
        else:
            good = False
            print(f"{host}: NOT READY. {said['why'] if said else last_words(answer)}")
    return good


def queue(spool: pathlib.Path, host: str, entries: list[Piece], most: int | None = None) -> Answer:
    rows = b64(json.dumps([{"name": e["name"], "entry": json.dumps(e)} for e in entries]))
    return ask(spool, host, QUEUE.replace("@@ROWS", rows).replace("@@MOST", str(most or "")), lane="queue", timeout=300)


# ---- The commit, the list and the parts -------------------------------------------------------------------------------


@overload
def git(repo: str | pathlib.Path, *args: str, check: Literal[True] = True) -> str: ...
@overload
def git(repo: str | pathlib.Path, *args: str, check: bool) -> str | None: ...
def git(repo: str | pathlib.Path, *args: str, check: bool = True) -> str | None:
    done = subprocess.run(["git", "-C", str(repo), *args], stdin=subprocess.DEVNULL, capture_output=True, check=False)
    if check and done.returncode:
        raise Refused(f"git {args[0]} failed: {done.stderr.decode('utf-8', 'replace').strip()[-300:]}")
    return done.stdout.decode("utf-8", "replace") if done.returncode == 0 else None


def commit(repo: str | pathlib.Path, at: str, pushed: bool = True) -> str:
    if pushed:
        for left in (2, 1, 0):  # Another session of the same repository can hold a lock for a moment.
            if git(repo, "fetch", "--quiet", "origin", check=not left) is not None:
                break
            time.sleep(2)
    sha = (
        git(repo, "rev-parse", "--verify", "--quiet", "--end-of-options", at + "^{commit}", check=False) or ""
    ).strip()
    if not re.fullmatch(r"[0-9a-f]{40}", sha):
        raise Refused(f"'{at}' is no commit here")
    if pushed and not re.search(r"^\s*origin/", git(repo, "branch", "--remotes", "--contains", sha), re.M):
        raise Refused(f"{sha[:8]} is not pushed: no branch of origin has it")
    return sha


def like(pattern: str, text: str) -> bool:
    """PowerShell's -like: *, ? and [a-c], in any letter case. Unlike a shell's, a set has no `!` for "not"."""
    out = ""
    parts = re.findall(r"`.|\[[^\]]+\]|.", pattern, re.S)
    for part in parts:
        if part in "*?":
            out += {"*": ".*", "?": "."}[part]
        elif len(part) > 1 and part[0] == "[":
            out += "[" + re.sub(r"([\\^\[&~|])", r"\\\1", part[1:-1]) + "]"
        else:
            out += re.escape(part[1:] if part[0] == "`" and len(part) > 1 else part)
    return re.fullmatch(out, text, re.S | re.I) is not None


def read_table(repo: str | pathlib.Path, sha: str | None) -> dict[str, Any]:
    text = git(repo, "show", f"{sha}:{TABLE}", check=False) if sha else None
    table: Any = json.loads(text if text is not None else (HERE / "windows-fleet-parts.json").read_text("utf-8"))
    return {"seconds": table.get("seconds", {}), "cut": table.get("cut", {})}


def check_parts(file: str, row: dict[str, Any], text: str | None) -> list[str]:
    """What is wrong with one file's row, from its case names alone: each MUST be in exactly one part."""
    names: list[str] = list(dict.fromkeys(re.findall(row.get("names") or CASES, text or "")))
    asked: list[str] = row.get("on_request", [])
    wrong: list[str] = []
    if text is None:
        return [f"{file}: The commit has no such file"]
    if not names:
        return [f"{file}: No case name was found in it"]
    for name in names:
        by = [p for p in row["parts"] if like(p, name)]
        if name in asked:  # It says "Not run" when a wildcard picks it, and MUST be asked for by nobody.
            if len(by) > 1 or any(p.lower() == name.lower() for p in by):
                wrong.append(f"{file}: The case '{name}' runs on request alone, and is picked by {', '.join(by)}")
        elif len(by) != 1:
            wrong.append(
                f"{file}: The case '{name}' is picked by " + (f"{len(by)} parts: {', '.join(by)}" if by else "no part")
            )
    if len(row.get("seconds", row["parts"])) != len(row["parts"]):
        wrong.append(f"{file}: Its `seconds` are not one for each part")
    wrong += [
        f"{file}: The part '{p}' picks no case"
        for p in row["parts"]
        if not any(like(p, n) for n in names if n not in asked)
    ]
    wrong += [
        f"{file}: The case '{n}' is on request in the table and is not in the file" for n in asked if n not in names
    ]
    return wrong


def read_list(text: str, files: list[str]) -> list[dict[str, Any]]:
    """The list's items, in its order, each once. `files` are the commit's test files."""
    items: list[dict[str, Any]] = []
    for line in text.splitlines():
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        try:
            word, *rest = shlex.split(line)
        except ValueError:
            raise Refused(f"A line of the list cannot be read: {line}") from None
        found: list[dict[str, Any]]
        if word == "crates":
            item: dict[str, Any] = {"kind": "crates", "packages": [], "test": ""}
            rest = iter(rest)
            for flag in rest:
                value = next(rest, None)
                if flag not in ("-p", "--test") or not value:
                    raise Refused(
                        f"`crates` takes -p <crate> and --test <part>, and this line has another thing: {line}"
                    )
                if flag == "-p":
                    item["packages"].append(value)
                else:
                    item["test"] = value
            found = [item]
        else:
            picked = [f for f in files if f == word] or [f for f in files if like(word, f)]
            found = [{"kind": "file", "file": f, "args": rest} for f in picked]
        if not found:
            raise Refused(f"A line of the list matches no test file of the commit: {line}")
        items += [i for i in found if i not in items]
    if not items:
        raise Refused("The list is empty")
    return items


def pieces_of(items: list[dict[str, Any]], table: dict[str, Any], times: int = 1) -> list[Piece]:
    """Every piece, with the seconds it is thought to take. A file that is cut and has no arguments goes in its parts."""
    pieces: list[Piece] = []
    for again in range(times):
        for item in items:
            rows: list[Piece]
            if item["kind"] == "crates":
                rows = [item | {"seconds": table["seconds"].get("crates", 375), "limit": 5400}]
            else:
                seconds, row = table["seconds"].get(item["file"], 60), table["cut"].get(item["file"])
                if row and not item["args"] and not item.get("uncut"):
                    each_one = row.get("seconds") or [round(seconds / len(row["parts"]), 1)] * len(row["parts"])
                    rows = [
                        {"kind": "file", "file": item["file"], "args": [row["flag"], p], "part": p, "seconds": n}
                        for p, n in zip(row["parts"], each_one, strict=True)
                    ]
                else:
                    if row and any(a.lower() in row.get("on_request", []) for a in item["args"]):
                        seconds = ON_REQUEST
                    rows = [item | {"seconds": seconds}]
                for r in rows:
                    r["limit"] = max(1200, int(4 * r["seconds"]))
            pieces += [r | {"again": again} for r in rows]
    return pieces


def split_crates(pieces: list[Piece], folder: pathlib.Path, hosts: int) -> list[Piece]:
    """Only a whole workspace is split. Prior times are hints, never a list of what to run."""
    if hosts < 3:
        return pieces
    result: list[Piece] = []
    for piece in pieces:
        if piece["kind"] != "crates" or piece["packages"] or piece["test"]:
            result.append(piece)
            continue
        times = folder.parent / "windows-fleet-rust.json"
        if not times.is_file():
            times = HERE / times.name
        durations = json.loads(times.read_bytes())
        for index in range(3):
            result.append(piece | {"shard": [index, 3], "durations": durations, "seconds": piece["seconds"] / 3})
    return result


def spread(pieces: list[Piece], hosts: list[str], most: int) -> list[Piece]:
    """Gives each piece its host: crates first, since it takes a whole host, then the longest, each to the host that is
    free soonest. The order here is the order in each host's queue."""
    free, load = {h: [0.0] * most for h in hosts}, dict.fromkeys(hosts, 0.0)
    placed: list[Piece] = []
    for piece in sorted(pieces, key=lambda p: (p["kind"] != "crates", -p["seconds"])):
        slots = most if piece["kind"] == "crates" else 1
        host = min(hosts, key=lambda h: (sorted(free[h])[slots - 1], load[h]))
        free[host].sort()
        until = free[host][slots - 1] + piece["seconds"]
        free[host][:slots] = [until] * slots
        load[host] += piece["seconds"] * slots
        placed.append(piece | {"host": host, "slots": slots})
    return placed


def named(tag: str, placed: list[Piece], tree: str, run: str) -> list[Piece]:
    """Names each piece so that the names' order is the queue's order, and makes the host's entry of it."""
    for n, piece in enumerate(placed):
        what = "crates" if piece["kind"] == "crates" else pathlib.PurePosixPath(piece["file"]).stem
        if piece.get("part"):
            what += "-" + re.sub(r"[^a-z0-9]+", "_", piece["part"].lower()).strip("_")
        piece["name"] = f"{tag}-{n:04d}-{what[:70]}" + (f"-r{piece['again'] + 1}" if piece["again"] else "")
        keys = ("name", "kind", "slots", "limit", "file", "args", "packages", "test", "shard", "durations")
        piece["entry"] = {k: piece[k] for k in keys if k in piece} | {"tree": tree, "run": run}
    return placed


# ---- A run: head, check, wait, report, prove --------------------------------------------------------------------------


def tree_name(sha: str, patch: str | None) -> str:
    if not patch:
        return sha[:8]
    name = re.sub(r"[^A-Za-z0-9._-]", "-", pathlib.Path(patch).name.removesuffix(".patch"))
    return f"{sha[:8]}-{name}"


def head(
    spool: pathlib.Path, hosts: list[str], sha: str, patch: str | None, shell: list[str] | None = None
) -> dict[str, dict[str, str]] | None:
    """Has every host fetch and build the commit. Each one's program hashes, or None when a host has no whole tree."""
    if not ready(spool, hosts):
        return None
    tree, stamp = tree_name(sha, patch), f"{time.strftime('%H%M%S')}{uuid.uuid4().hex[:4]}"
    entry: dict[str, Any] = {
        "name": f"head-{stamp}-{tree}",
        "kind": "tree",
        "slots": 1,
        "limit": 1800,
        "tree": tree,
        "sha": sha,
    }
    if shell:
        entry["pwsh_pin"] = shell
    if patch:
        entry["patch"] = b64(pathlib.Path(patch).read_bytes())
    plan = {
        "hosts": hosts,
        "tag": f"head-{stamp}",
        "pieces": [{"name": entry["name"], "host": h, "entry": entry} for h in hosts],
    }
    if not enqueue(spool, plan):
        return None
    results, _late = wait_for(spool, plan, 32, quiet=True)
    hashes: dict[str, dict[str, str]] = {}
    for host in hosts:
        result = results.get((host, entry["name"]))
        cleared: list[str] = (result or {}).get("cleared") or []
        for line in cleared:
            print(f"{host}: {line}")
        if result and result.get("exit") == 0 and result.get("hashes"):
            hashes[host] = result["hashes"]
            if "build_disk" in result:
                print(f"{host}: Build on {result['build_disk']} in {result['seconds']} s")
        else:
            print(
                f"{host}: NO PROGRAMS of {tree}. " + (" | ".join(result["lines"][-5:]) if result else "No result came")
            )
    if len(hashes) < len(hosts):
        return None
    for name in hashes[hosts[0]]:
        kinds = {h.get(name, "none") for h in hashes.values()}
        print(f"{name}: " + (kinds.pop() if len(kinds) == 1 else "each host built its own"))
    print(f"Every host has {tree}: {', '.join(hosts)}")
    return hashes


def enqueue(spool: pathlib.Path, plan: Plan) -> bool:
    by_host: collections.defaultdict[str, list[Piece]] = collections.defaultdict(list)
    for piece in plan["pieces"]:
        by_host[piece["host"]].append(piece["entry"])
    good = True
    for host, answer in each(list(by_host), lambda h: queue(spool, h, by_host[h], plan.get("most"))).items():
        if "FLEET-QUEUED" not in answer["text"]:
            good = False
            used = "FLEET-THERE" in answer["text"]
            print(f"{host}: NOT QUEUED. " + ("Another run used this tag there" if used else last_words(answer)))
    return good


def wait_for(
    spool: pathlib.Path,
    plan: Plan,
    minutes: float,
    quiet: bool = False,
    known: dict[tuple[str, str], Result] | None = None,
) -> tuple[dict[tuple[str, str], Result], list[str]]:
    """Looks at the hosts until each planned piece has its result, or is known to have none, or the minutes are over.
    Gives the results by host and name, and the hosts that did not end in time."""
    left: collections.defaultdict[str, set[str]] = collections.defaultdict(set)
    results: dict[tuple[str, str], Result] = dict(known or {})
    for piece in plan["pieces"]:
        if (piece["host"], piece["name"]) not in results:
            left[piece["host"]].add(piece["name"])
    empty: collections.Counter[str] = collections.Counter()
    until, said = time.monotonic() + minutes * 60, ""
    silent: dict[str, str] = {}
    while left:

        def look(host: str) -> Answer:
            return ask(spool, host, SAY.replace("@@TAG", plan["tag"]), lane="say", timeout=120)

        for host, answer in each(list(left), look).items():
            document = marked(answer, "FLEET-JSON")
            if not document:  # Asleep, or cut off. The next look tells, and the time limit ends it.
                if silent.get(host) != last_words(answer):
                    silent[host] = last_words(answer)
                    print(f"{clock()} {host}: No word of its pieces. {silent[host]}", flush=True)
                if answer["exit"] == -3:  # The fleet has no such host any more.
                    del left[host]
                continue
            for result in document.get("results", []):
                if result.get("name") in left[host] and result.get("run", plan.get("run")) == plan.get("run"):
                    results[host, result["name"]] = result
                    left[host].discard(result["name"])
            empty[host] = 0 if document.get("queued") or document.get("running") else empty[host] + 1
            if not left[host] or empty[host] >= 3:  # Nothing of it waits or runs there, so no result will come.
                del left[host]
        words = f"{len(results)} of {len(plan['pieces'])} pieces ended" + (
            f"; {', '.join(left)} still at work" if left else ""
        )
        if not quiet and words != said:
            print(f"{clock()} {words}", flush=True)
            said = words
        if left and time.monotonic() > until:
            break
        if left:
            time.sleep(PAUSE * max(1, len(left) / 8))  # Each look is an ssh for each host, on the laptop somebody uses.
    return results, sorted(left)


def is_clean(piece: Piece, result: Result | None) -> bool:
    if not result or result.get("ended") != "itself" or result.get("exit") != 0 or not result.get("summary"):
        return False
    if piece["kind"] == "crates":
        programs: list[Result] = result.get("programs") or []
        if not programs or any(
            not p.get("result") or p.get("late") or p.get("exit") != 0 or p.get("failed") != 0 for p in programs
        ):
            return False
        for key in ("passed", "ignored"):
            if key in result and sum(p.get(key, 0) for p in programs) != result[key]:
                return False
    return result.get("passed", 0) > 0 and result.get("failed") == 0 and result.get("skipped", 0) == 0


def judge(
    plan: Plan, results: dict[str, Result]
) -> tuple[list[Piece], list[Piece], list[tuple[str, str, list[Piece]]]]:
    """Every planned piece as clean, not clean or without a result, and the files whose parts do not add up."""
    bad: list[Piece] = []
    missing: list[Piece] = []
    sums: list[tuple[str, str, list[Piece]]] = []
    for piece in plan["pieces"]:
        result = results.get(piece["name"])
        if not result:
            missing.append(piece)
        elif not is_clean(piece, result):
            bad.append(piece)
    groups: collections.defaultdict[tuple[str, int], list[Piece]] = collections.defaultdict(list)
    for piece in plan["pieces"]:
        if piece.get("part"):
            groups[piece["file"], piece["again"]].append(piece)
    for (file, _), pieces in groups.items():
        whole = plan["whole"].get(file)
        got = [results[p["name"]] for p in pieces if results.get(p["name"])]
        total = sum(r.get(k, 0) for r in got for k in ("passed", "failed", "skipped"))
        if len(got) == len(pieces) and total != whole:
            sums.append((file, f"Does not add up: its parts give {total} results, the whole file {whole}", pieces))
    shards: collections.defaultdict[int, list[Piece]] = collections.defaultdict(list)
    for piece in plan["pieces"]:
        if "shard" in piece:
            shards[piece["again"]].append(piece)
    for again, pieces in shards.items():
        got = [results.get(p["name"]) or {} for p in pieces]
        inventories: list[list[str]] = [r.get("inventory") or [] for r in got]
        wanted = {name for inventory in inventories for name in inventory}
        seen = collections.Counter(p["name"] for r in got for p in r.get("programs", []))
        problems: list[str] = []
        if not wanted or any(len(names) != len(wanted) or set(names) != wanted for names in inventories):
            problems.append("Missing or inconsistent Cargo inventory")
        for name in sorted(wanted | set(seen)):
            if name not in wanted or seen[name] != 1:
                problems.append(f"{name} ran {seen[name]} times" if name in wanted else f"Unexpected program {name}")
        if problems:
            sums.append((f"crates run {again + 1}", ", ".join(problems), pieces))
    return bad, missing, sums


def words_of(piece: Piece) -> str:
    if piece["kind"] == "crates":
        return " ".join(
            ["crates", *[f"-p {p}" for p in piece["packages"]], *([f"--test {piece['test']}"] if piece["test"] else [])]
        )
    return " ".join([piece["file"], *piece["args"]])


def report(plan: Plan, saved: dict[str, Any]) -> tuple[str, bool]:
    """The pull request's text, and whether the run is clean."""
    results = saved["results"]
    bad, missing, sums = judge(plan, results)
    n = len(plan["hosts"])
    out = [
        f"**Windows check of {plan['sha']}**",
        "",
        f"Ran on {n} Windows test host{'s' if n > 1 else ''} as a plain local user with a password, tag `{plan['tag']}`, from {plan['began']} to "
        f"{saved['ended']}." + (f" With the patch `{plan['patch']}`." if plan.get("patch") else ""),
        "",
    ]
    rows: collections.defaultdict[str, Folder] = collections.defaultdict(
        lambda: {"files": set(), "short": set(), "pieces": 0, "ended": 0, "n": collections.Counter()}
    )
    programs = 0
    rust: collections.Counter[str] = collections.Counter()
    for piece in plan["pieces"]:
        result: Result = results.get(piece["name"]) or {}
        if piece["kind"] == "crates":
            programs += len(result.get("programs") or [])
            rust.update({k: result.get(k, 0) for k in ("passed", "failed")})
            each_one: list[Result] = result.get("programs") or []
            rust["ignored"] += result.get("ignored", sum(p.get("ignored", 0) for p in each_one))
        else:
            row = rows[piece["file"].rpartition("/")[0]]
            row["files"].add(piece["file"])
            row["pieces"] += 1
            if result:
                row["ended"] += 1
            else:
                row["short"].add(piece["file"])  # A part of it has no result, so it is not counted as a file that ran.
            row["n"].update({k: result.get(k, 0) for k in ("passed", "failed", "skipped")})
    if rows:

        def of(some: int, every: int) -> str:
            return str(some) if some == every else f"{some} of {every}"

        out += [
            "| Folder | Files with a result | Pieces with a result | Passed | Failed | Skipped |",
            "|---|---|---|---|---|---|",
        ]
        for folder, row in sorted(rows.items()):
            n = row["n"]
            ran = of(len(row["files"] - row["short"]), len(row["files"]))
            out.append(
                f"| `{folder}` | {ran} | {of(row['ended'], row['pieces'])} | {n['passed']:,} | {n['failed']} | {n['skipped']} |"
            )
        out.append("")
    if any(p["kind"] == "crates" for p in plan["pieces"]):
        out += [
            "| Crates | Programs | Passed | Failed | Ignored |",
            "|---|---|---|---|---|",
            f"| Test programs | {programs} | {rust['passed']:,} | {rust['failed']} | {rust['ignored']} |",
            "",
        ]
    out += ["Programs, by SHA-256:", ""]
    every: list[dict[str, str]] = list(plan["hashes"].values())
    for name in every[0] if every else {}:
        same = len({h.get(name) for h in every}) == 1
        out.append(f"- `{name}`: " + (f"`{every[0][name]}`" if same else "Each host built its own"))
    if bad or sums:
        out += ["", "Not clean:", ""]
        for piece in bad:
            result = results[piece["name"]]
            ends: dict[str | None, str] = {
                "limit": "ended at its limit",
                "host stopped": "cut off when the host stopped",
            }
            how = ends.get(result.get("ended"), f"exit {result.get('exit')}")
            if result.get("ended") == "itself" and not result.get("summary"):
                how += ", no summary line"
            counts = f"{result.get('passed', 0)} passed, {result.get('failed', 0)} failed, {result.get('skipped', 0)} skipped"
            out.append(f"- `{piece['name']}` on host {piece['host']}, `{words_of(piece)}`: {how}, {counts}")
            lines: list[str] = result.get("lines") or []
            if lines:
                more = ["  And more, in the log"] if len(lines) > 15 else []
                out += ["", "  ```", *["  " + x.replace("```", "'''") for x in lines[:15]], *more, "  ```"]
        out += [f"- `{file}`: {text}" for file, text, _ in sums]
    if missing:
        out += ["", "No result:", "", *[f"- `{p['name']}` on host {p['host']}, `{words_of(p)}`" for p in missing]]
    left_out = sorted({x for r in results.values() for x in r.get("lines", []) if x.startswith("Not run: ")})
    if left_out:
        out += ["", "Not run by default:", "", *[f"- {x}" for x in left_out]]
    names = {p["name"] for p in bad + missing} | {p["name"] for _, _, pieces in sums for p in pieces}
    out += [
        "",
        f"**Verdict: NOT CLEAN: {len(names)} of {len(plan['pieces'])} pieces.**" if names else "**Verdict: clean.**",
        "",
    ]
    return "\n".join(out), not names


def proof(plan: Plan, saved: dict[str, Any], logs: dict[str, str]) -> tuple[str, bool]:
    """Whether each file gives the same result lines whole and in its parts. Which part gives a line MAY differ."""
    good, out = True, [f"**Whole and in parts, at {plan['sha']}**", ""]
    kept = re.compile(r"(?:PASS|FAIL|SKIPPED) ")
    for file in plan["proves"]:
        counts: dict[str, collections.Counter[str]] = {}
        trouble: list[str] = []
        for kind in ("whole", "parts"):
            counts[kind] = collections.Counter()
            for piece in plan["pieces"]:
                if piece["file"] == file and bool(piece.get("part")) == (kind == "parts"):
                    result: Result | None = saved["results"].get(piece["name"])
                    if not is_clean(piece, result):
                        trouble.append(
                            f"`{words_of(piece)}` is not clean" if result else f"`{words_of(piece)}` has no result"
                        )
                    counts[kind].update(x.rstrip() for x in logs.get(piece["name"], "").splitlines() if kept.match(x))
        whole, parts = counts["whole"].total(), counts["parts"].total()
        same = whole > 0 and counts["whole"] == counts["parts"] and not trouble
        good = good and same
        verdict = f'the same. `"whole":{whole}`' if same else "**NOT THE SAME**"
        out.append(f"- `{file}`: {whole} result lines whole, {parts} in its parts: {verdict}")
        out += [f"  - {x}" for x in trouble]
        out += [
            f"  - {n} times in the whole file alone: {x[:300]}"
            for x, n in list((counts["whole"] - counts["parts"]).items())[:15]
        ]
        out += [
            f"  - {n} times in the parts alone: {x[:300]}"
            for x, n in list((counts["parts"] - counts["whole"]).items())[:15]
        ]
    return "\n".join([*out, ""]), good


def finish(spool: pathlib.Path, folder: pathlib.Path, minutes: float) -> int:
    """Waits for a run's pieces, then writes its results, its report and the logs of what is not clean. A result that an
    earlier wait saved stays: its host MAY be asleep or gone by now."""
    plan: Plan = json.loads((folder / "plan.json").read_text("utf-8"))
    known: dict[tuple[str, str], Result] = {}
    if (folder / "results.json").is_file():
        known = {
            (r["host"], name): r
            for name, r in json.loads((folder / "results.json").read_text("utf-8"))["results"].items()
        }
    found, late = wait_for(spool, plan, minutes, known=known)
    saved: dict[str, Any] = {
        "tag": plan["tag"],
        "sha": plan["sha"],
        "ended": f"{clock()}{', not ended' if late else ''}",
        "results": {name: result | {"host": host} for (host, name), result in found.items()},
    }
    put_json(folder / "results.json", saved, indent=1)
    if any("shard" in p for p in plan["pieces"]) and not any(judge(plan, saved["results"])):
        # A later run can use these times even when it tests a different commit.
        durations = {
            program["name"]: program["seconds"]
            for piece in plan["pieces"]
            if "shard" in piece
            for program in saved["results"][piece["name"]]["programs"]
            if "seconds" in program
        }
        put_json(folder.parent / "windows-fleet-rust.json", durations)
    if not plan.get("proves"):  # Before the logs, which take minutes when much is not clean.
        text, good = report(plan, saved)
        put(folder / "report.md", text)
        print("\n" + text, flush=True)
    (folder / "logs").mkdir(exist_ok=True)
    wanted = [
        p
        for p in plan["pieces"]
        if p["name"] in saved["results"]
        and not (folder / "logs" / f"{p['name']}.log").exists()
        and (plan.get("proves") or not is_clean(p, saved["results"][p["name"]]))
    ]
    with concurrent.futures.ThreadPoolExecutor(8) as pool:

        def fetch(p: Piece) -> Answer:
            return ask(spool, p["host"], LOG.replace("@@NAME", p["name"]), lane=f"log-{p['name'][-20:]}", timeout=180)

        for piece, answer in zip(wanted, pool.map(fetch, wanted), strict=True):
            if answer["exit"] == 0:
                put(folder / "logs" / f"{piece['name']}.log", answer["text"])
            else:
                print(f"{piece['name']}: Its log did not come. {last_words(answer)}")
    if plan.get("proves"):
        text, good = proof(plan, saved, logs_of(folder))
        put(folder / "report.md", text)
        print("\n" + text)
    if late:
        print(f"Not ended in time on {', '.join(late)}. Go on with: wait {plan['tag']}")
    return 3 if late else 0 if good else 1  # pyright: ignore[reportPossiblyUnboundVariable]  # A branch gave it


def logs_of(folder: pathlib.Path) -> dict[str, str]:
    return {p.stem: p.read_text("utf-8", "replace") for p in (folder / "logs").glob("*.log")}


def run_folder(a: argparse.Namespace, spool: pathlib.Path, new: bool = False) -> pathlib.Path:
    # The relay's mask takes 12 digits for an account, also in a piece's name, and its result would be nobody's.
    if not re.fullmatch(r"[a-z0-9-]{1,40}", a.tag) or re.search(r"\d{12}", a.tag):
        raise Refused("A tag is 1 to 40 of a-z, 0-9 and -, with no 12 digits in a row")
    folder = (pathlib.Path(a.runs).expanduser() if a.runs else spool / "runs") / a.tag
    if new and folder.exists():
        raise Refused(f"The tag '{a.tag}' was used already, and no run writes over another's results")
    if not new and not (folder / "plan.json").is_file():
        raise Refused(f"No run has the tag '{a.tag}'")
    return folder


def check(a: argparse.Namespace, spool: pathlib.Path, proves: list[str] | None = None) -> int:
    hosts, folder = host_numbers(a.hosts), run_folder(a, spool, new=True)
    if a.patch and not pathlib.Path(a.patch).is_file():
        raise Refused("There is no such patch")
    if a.most < 1 or a.times < 1:
        raise Refused("--most and --times are 1 or more")
    sha = commit(a.repo, a.at)
    table = read_table(a.repo, sha)
    listed = git(a.repo, "ls-tree", "-r", "--name-only", "-z", sha).split("\0")
    files = [f for f in listed if re.fullmatch(r"(?:.*/)?test-[^/]*\.ps1", f)]
    if proves:
        text = "\n".join(proves)
    elif a.list == "whole":
        text = "\n".join([*[f"{folder_}/test-*.ps1" for folder_ in WHOLE], "crates"])
    else:
        try:
            text = sys.stdin.read() if a.list == "-" else pathlib.Path(a.list).read_text("utf-8")
        except OSError:
            raise Refused(f"The list {a.list} cannot be read") from None
    items = read_list(text, files)
    if proves and any(i.get("file") not in table["cut"] for i in items):
        raise Refused("A file that is to be proved is not cut in the table")
    cut = [i["file"] for i in items if i["kind"] == "file" and not i["args"] and i["file"] in table["cut"]]
    wrong = [w for f in cut for w in check_parts(f, table["cut"][f], git(a.repo, "show", f"{sha}:{f}"))]
    if wrong:
        raise Refused("The parts' table is wrong:\n" + "\n".join(wrong))
    if proves:
        items = [i | {"uncut": True} for i in items] + items
    if a.wake and show(each(hosts, lambda h: ask(spool, h, act="wake", timeout=2700))):
        return 1
    run = uuid.uuid4().hex
    shell = [*a.powershell, run] if a.powershell else None
    hashes = head(spool, hosts, sha, a.patch, shell)
    if hashes is None:
        return 1
    tree = tree_name(sha, a.patch)
    work = split_crates(pieces_of(items, table, a.times), folder, len(hosts))
    pieces = named(a.tag, spread(work, hosts, a.most), tree, run)
    if shell:
        for piece in pieces:
            piece["entry"]["pwsh_pin"] = shell
    plan = {
        "tag": a.tag,
        "run": run,
        "sha": sha,
        "tree": tree,
        "patch": pathlib.Path(a.patch).name if a.patch else None,
        "hosts": hosts,
        "most": a.most,
        "began": f"{clock()} on {time.strftime('%Y-%m-%d')}",
        "hashes": hashes,
        "whole": {f: table["cut"][f].get("whole") for f in cut},
        "proves": [i["file"] for i in items if i.get("uncut")] if proves else None,
        "pieces": pieces,
    }
    try:
        folder.mkdir(parents=True)
    except FileExistsError:
        raise Refused(f"The tag '{a.tag}' was taken by another run a moment ago") from None
    put_json(folder / "plan.json", plan, indent=1)
    print(f"{len(pieces)} pieces for {len(hosts)} host{'s' if len(hosts) > 1 else ''}, in {folder}")
    queued = enqueue(spool, plan)
    if a.no_wait:
        return 0 if queued else 1
    return finish(spool, folder, a.minutes) or (0 if queued else 1)


def parts(a: argparse.Namespace) -> int:
    sha = commit(a.repo, a.at or "HEAD", pushed=False)
    table = read_table(a.repo, sha if a.at else None)
    wrong = [
        w
        for f, row in table["cut"].items()
        for w in check_parts(f, row, git(a.repo, "show", f"{sha}:{f}", check=False))
    ]
    print("\n".join(wrong) if wrong else f"Each case of {len(table['cut'])} files is in exactly one part, at {sha[:8]}")
    return 2 if wrong else 0


# A fresh checkout for check.py (xtask anchors needs Git), or for the runner that makes its own git archive.
# The second host has a clone already. Only the command goes over ssh. The host fetches the commit itself.
LINUX_RUN = r"""
set -eu
root=/data/fast-scratch
export PATH="$root/bin:$PATH"
mountpoint -q "$root"
cd "$root/agentspace"
sha=$1 name=$2 kind=$3
shift 3
flock "$root/linux-fetch.lock" git fetch --quiet --prune --no-write-fetch-head origin
git branch -r --contains "$sha" --format='%(refname)' | grep -q '^refs/remotes/origin/'
out="$root/linux-runs"
mkdir -p "$out"
work=$(mktemp -d "$root/run.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
git clone --quiet --shared --no-checkout . "$work/tree"
cd "$work/tree"
git checkout --quiet --detach "$sha"
export TMPDIR="$work"
if [[ "$kind" == check ]]; then
    export CARGO_TARGET_DIR="$work/target"
    bash scripts/heavy-gate.sh --out "$out" --name "$name" --slots 2 -- uv run check.py
    tail -n 1 "$out/$name.out"
else
    uv run scripts/live/windows-fleet-run.py here --at "$sha" --out "$out" --name "$name" "$@"
fi
"""


def remote_linux(a: argparse.Namespace, sha: str, out: pathlib.Path) -> int:
    """Only a count line may come back to the caller. Errors can include a profile, an alias or an address."""
    if not re.fullmatch(r"(?=.{3,30}$)[a-z0-9]+(?:-[a-z0-9]+)*", a.host):
        raise Refused("Give a Linux hostname as shown by project show")
    args = [sha, a.name, "check" if a.check else "rust"]
    if a.most is not None:
        args += ["--most", str(a.most)]
    for package in a.package:
        args += ["-p", package]
    command = shlex.join(["agentspace-touch", "--", "bash", "-c", LINUX_RUN, "fleet", *args])
    out.mkdir(parents=True, exist_ok=True)
    try:
        result = (out / f"{a.name}.remote").open("x", encoding="utf-8")
    except FileExistsError:
        raise Refused("The run name was used already in that folder") from None
    with result:
        done = subprocess.run(
            ["agentspace", "ssh", a.host, command], stdin=subprocess.DEVNULL, capture_output=True, check=False
        )
        pattern = (
            r"[1-9][0-9]* passed, 0 failed, 0 could not run, [0-9]+ not run, in [0-9]+ seconds"
            if a.check
            else r"TOTAL [1-9][0-9]* programs in [0-9]+ s: [1-9][0-9]* passed, 0 failed, [0-9]+ ignored; not clean: 0"
        )
        lines = done.stdout.decode("utf-8", "replace").splitlines()
        summaries = [line for line in lines if re.fullmatch(pattern, line)]
        code = done.returncode
        text = f"Commit {sha}, remote exit {code}."
        if code == 75:
            text += " The reply was lost. The command may have run."
        elif not code and len(summaries) == 1:
            text += "\n" + summaries[0]
        else:
            code = code or 1
            text += " No clean result. Check the gate files under /data/fast-scratch/linux-runs on the second host."
        print(text, file=result)
        print(text)
        return code


def here(a: argparse.Namespace) -> int:
    """The crates' tests or check.py on Linux, through that machine's heavy gate."""
    if not re.fullmatch(r"[0-9]{3,4}-[A-Za-z0-9._-]+", a.name):
        raise Refused("Give three or four digits, a dash, then letters, digits, dots, underscores or dashes")
    if a.most is not None and a.most < 1:
        raise Refused("--most is 1 or more")
    if a.check and (not a.host or a.most is not None or a.package):
        raise Refused("--check needs --host and takes neither --most nor -p")
    out = pathlib.Path(a.out).resolve()
    source, target, said = out / f"{a.name}-src", out / f"{a.name}-target", out / f"{a.name}.json"
    if any(p.exists() for p in (source, target, said, out / f"{a.name}.remote", out / f"{a.name}.start")):
        raise Refused(f"The name {a.name} was used already in that folder")
    sha = commit(a.repo, a.at, pushed=False)
    if a.host is not None:
        return remote_linux(a, sha, out)
    most = a.most or os.process_cpu_count() or 1
    print(f"Running up to {most} test programs at a time")
    source.mkdir(parents=True)
    try:
        packed = subprocess.Popen(
            ["git", "-C", str(a.repo), "archive", sha], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE
        )
        unpacked = subprocess.run(["tar", "-x", "-C", str(source)], stdin=packed.stdout, check=False).returncode
        packed.stdout.close()  # pyright: ignore[reportOptionalMemberAccess]  # It was opened with a pipe
        if packed.wait() or unpacked or not (source / "Cargo.toml").is_file():
            raise Refused("The commit could not be unpacked")
        target.mkdir()
        command = [
            "bash",
            str(pathlib.Path(a.repo) / "scripts" / "heavy-gate.sh"),
            "--out",
            str(out),
            "--name",
            a.name,
            "--slots",
            "2",
            "--",
            "python3",
            "-I",
            str(HOST_PROGRAM),
            "crates",
            "--tree",
            str(source),
            "--target",
            str(target),
            "--out",
            str(said),
            "--most",
            str(most),
        ]
        for package in a.package:
            command += ["-p", package]
        code = subprocess.run(
            command, stdin=subprocess.DEVNULL, env=dict(os.environ, CARGO_TARGET_DIR=str(target)), check=False
        ).returncode
    finally:
        shutil.rmtree(source, ignore_errors=True)
        shutil.rmtree(target, ignore_errors=True)
    if (out / f"{a.name}.out").is_file():
        print((out / f"{a.name}.out").read_text("utf-8", "replace")[-20000:].rstrip())
    print(f"Commit {sha}, exit {code}")
    return code if code in (0, 1) else 2 if code in (2, 125) else 1


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument(
        "--spool",
        default=os.environ.get("WINDOWS_FLEET_SPOOL") or "~/.windows-fleet",
        help="where jobs and answers lie",
    )
    ap.add_argument("--runs", help="where the runs' folders go (default <spool>/runs)")
    ap.add_argument("--repo", default=str(HERE.parent.parent), help="the checkout that knows the commits")
    commands = ap.add_subparsers(dest="command", required=True)

    def command(name: str, words: str, hosts: bool = True) -> argparse.ArgumentParser:
        c = commands.add_parser(name, help=words, description=words)
        if hosts:
            c.add_argument("hosts", help="such as 11-14,20")
        return c

    command("feed", "Started by the laptop's relay: gives jobs, takes results", hosts=False)
    c = command("script", "Runs a PowerShell script from standard input on each host, as agent")
    c.add_argument("--lane", default="", help="scripts of one lane run one after another on a host")
    c.add_argument("--timeout", type=int, default=600, help="seconds (default 600)")
    command("wake", "Leases each host and waits until it answers")
    command("sleep", "Releases each host's leases, so it stops")
    command("ready", "Puts the host's program there and starts the test user's task")
    c = command("head", "Has each host fetch and build a pushed commit")
    c.add_argument("--at", required=True, metavar="SHA")
    c.add_argument("--patch", metavar="FILE", help="a plant: the tree is then one of its own")
    for name, words in (
        ("check", "Runs a list of tests at a pushed commit, spread over the hosts"),
        ("prove", "Shows that files give the same results whole and in their parts"),
    ):
        c = command(name, words)
        c.add_argument("--at", required=True, metavar="SHA")
        c.add_argument("--tag", required=True, help="the run's name, used once: a-z, 0-9 and -")
        c.add_argument("--most", type=int, default=8, help="pieces at a time on a host (default 8)")
        c.add_argument("--minutes", type=float, default=60, help="how long to wait (default 60)")
        c.add_argument("--no-wait", action="store_true", help="queue it and leave; go on with wait")
        c.add_argument("--wake", action="store_true", help="wake the hosts first")
        c.add_argument("--patch", metavar="FILE")
        c.set_defaults(times=1, powershell=None)
        if name == "check":
            c.add_argument(
                "--powershell",
                nargs=2,
                metavar=("VERSION", "SHA256"),
                help="test with this verified Windows x64 zip in a private folder",
            )
            c.add_argument("--times", type=int, default=1, help="each piece this many times")
            c.add_argument("--list", default="whole", metavar="whole|FILE|-", help="what to run (default whole)")
        else:
            c.add_argument("files", nargs="+")
    c = command("wait", "Goes on waiting for a check", hosts=False)
    c.add_argument("tag")
    c.add_argument("--minutes", type=float, default=60)
    c = command("report", "Writes a check's report again", hosts=False)
    c.add_argument("tag")
    c.add_argument("--out", metavar="FILE")
    command("parts", "Checks the parts' table alone", hosts=False).add_argument("--at", metavar="SHA")
    c = command("here", "Runs Linux checks through the heavy gate here or on a second host", hosts=False)
    for flag in ("--at", "--out", "--name"):
        c.add_argument(flag, required=True)
    c.add_argument("--most", type=int, help="Test programs at once (default one per available CPU on the test host)")
    c.add_argument("--host", help="A second Linux host with fast scratch, reached through agentspace ssh")
    c.add_argument("--check", action="store_true", help="Run check.py alone on the second host")
    c.add_argument("-p", "--package", action="append", default=[], metavar="CRATE")
    a = ap.parse_args()
    try:
        if a.command == "parts":
            return parts(a)
        if a.command == "here":
            return here(a)
        spool = open_spool(a.spool)
        if a.command == "feed":
            return feed(spool)
        if a.command == "script":
            text, hosts = sys.stdin.buffer.read(), host_numbers(a.hosts)
            return show(each(hosts, lambda h: ask(spool, h, text, lane=a.lane, timeout=a.timeout)))
        if a.command in ("wake", "sleep"):
            return show(
                each(
                    host_numbers(a.hosts),
                    lambda h: ask(spool, h, act=a.command, timeout=2700 if a.command == "wake" else 600),
                )
            )
        if a.command == "ready":
            return 0 if ready(spool, host_numbers(a.hosts)) else 1
        if a.command == "head":
            hosts, sha = host_numbers(a.hosts), commit(a.repo, a.at)
            if a.patch and not pathlib.Path(a.patch).is_file():
                raise Refused("There is no such patch")
            return 0 if head(spool, hosts, sha, a.patch) else 1
        if a.command in ("check", "prove"):
            return check(a, spool, proves=getattr(a, "files", None))
        folder = run_folder(a, spool)
        if a.command == "wait":
            return finish(spool, folder, a.minutes)
        if not (folder / "results.json").is_file():
            raise Refused(f"The run '{a.tag}' has no results yet: wait {a.tag}")
        plan, saved = (json.loads((folder / f"{n}.json").read_text("utf-8")) for n in ("plan", "results"))
        text, good = proof(plan, saved, logs_of(folder)) if plan.get("proves") else report(plan, saved)
        put(pathlib.Path(a.out).resolve() if a.out else folder / "report.md", text)
        print(text)
        return 0 if good else 1
    except Refused as e:
        print(f"Refused: {e}.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.stdout.reconfigure(line_buffering=True)  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # A real one has it
    sys.exit(main())
