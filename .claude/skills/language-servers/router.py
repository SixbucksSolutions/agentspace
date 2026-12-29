# /// script
# requires-python = ">=3.12"
# dependencies = []
# ///
r"""One language server for Claude Code that hands each file to the real server of its language and checkout.

RFC 2119 keywords; the capitals are load-bearing.

Claude Code starts a plugin's server once, in the folder where the session began, and keeps it when the session enters a
git worktree. A server rooted in the main checkout would then answer for a worktree's file from the wrong code. So this
router starts one real server for each language and checkout, rooted there, at the first use. servers.py lists them.

- LSP over stdin and stdout. stdout MUST carry nothing else. With AGENTSPACE_LSP_LOG set, a log goes to that file.
- The disk is what counts: Claude Code writes a file before it tells of the edit, and a shell command or another agent
  changes files without a word. So before each question and at each edit a server gets the text of every file that has
  changed. When very many have, as after a rebase, it is started anew.
- A question waits until its server has loaded, and gets an error when that takes too long, never an empty answer.
- hook.py shows a subagent the mistakes, from a file that the router writes.
- A server that is not there is said once in a session, and one that nobody has used for a while is ended.
- End of file on stdin, `exit` or a signal ends the router, and first every server that it started. It is the parent of
  what a server leaves behind, such as rust-analyzer's cargo, and ends that too.
- On Linux alone. Elsewhere it has no languages, and says nothing.
"""

import asyncio
import collections
import contextlib
import ctypes
import itertools
import json
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import threading
import time
import urllib.parse
from typing import Any, cast

import hook
import servers
from hook import checkout

HERE = pathlib.Path(__file__).resolve().parent
MANY = 20  # Files changed at once, above which a server is started anew
REPORT = 4  # Seconds that a server has to report on a file that it was told of
SKIPPED = {".git", "target", "node_modules", "__pycache__", ".venv"}
ERROR, MODIFIED = -32803, -32801  # LSP's RequestFailed, and ContentModified, after which one asks again

# Each question that is handed on, and what a server MUST offer for it.
OFFERS = {
    "textDocument/definition": "definitionProvider",
    "textDocument/implementation": "implementationProvider",
    "textDocument/references": "referencesProvider",
    "textDocument/hover": "hoverProvider",
    "textDocument/documentSymbol": "documentSymbolProvider",
    "textDocument/prepareCallHierarchy": "callHierarchyProvider",
    "callHierarchy/incomingCalls": "callHierarchyProvider",
    "callHierarchy/outgoingCalls": "callHierarchyProvider",
    "workspace/symbol": "workspaceSymbolProvider",
}

Message = dict[str, Any]  # A message, or a part of one, as it was read

# What each server is told that its client can do. Nothing here lets it register a thing later or wait to be asked for
# its diagnostics.
CAPABILITIES: Message = {
    "workspace": {
        "configuration": True,
        "workspaceFolders": True,
        "didChangeConfiguration": {},
        "didChangeWatchedFiles": {},
        "symbol": {},
    },
    "textDocument": {
        "synchronization": {"didSave": True},
        "publishDiagnostics": {},
        "definition": {},
        "references": {},
        "implementation": {},
        "hover": {"contentFormat": ["markdown", "plaintext"]},
        "callHierarchy": {},
        "documentSymbol": {"hierarchicalDocumentSymbolSupport": True},
    },
    "window": {"workDoneProgress": True},
    "experimental": {"serverStatusNotification": True},
}


Number = int | str  # What the client gives its question
Place = tuple[str, str | None]  # A language's name and a checkout


class Refused(Exception):
    """Why a question cannot be answered, in words for the reader."""

    def __init__(self, words: str, code: int = ERROR) -> None:
        super().__init__(words)
        self.code = code


def log(line: str) -> None:
    if name := os.environ.get("AGENTSPACE_LSP_LOG"):
        with open(name, "a", encoding="utf-8") as file:
            file.write(f"{time.strftime('%Y-%m-%dT%H:%M:%S%z')} {line}\n")


def frame(message: Message) -> bytes:
    body = json.dumps({"jsonrpc": "2.0", **message}).encode()
    return b"Content-Length: %d\r\n\r\n" % len(body) + body


def length_of(line: bytes, length: int) -> int:
    name, _, value = line.partition(b":")
    return int(value) if name.strip().lower() == b"content-length" else length


# Files


def to_path(uri: str) -> str | None:
    """The path of a file's URI, or None for another kind of URI."""
    parts = urllib.parse.urlsplit(uri)
    if parts.scheme != "file":
        return None
    return os.path.normpath(urllib.parse.unquote(parts.path))


def to_uri(path: str) -> str:
    return pathlib.Path(path).as_uri()


def read(path: str) -> str | None:
    try:
        return pathlib.Path(path).read_text(encoding="utf-8-sig", errors="replace")
    except OSError:
        return None


def committed(path: str, root: str | None) -> set[str]:
    """The lines of a file as the last commit of its checkout has it."""
    shown = subprocess.run(
        ["git", "-C", root or HERE, "show", f"HEAD:{os.path.relpath(path, root)}"],
        capture_output=True,
        stdin=subprocess.DEVNULL,
        check=False,
    )
    return {line.strip() for line in shown.stdout.decode("utf-8-sig", errors="replace").splitlines()}


def snapshot(root: str, endings: tuple[str, ...]) -> dict[str, tuple[int, int]]:
    """The time and size of each file of a checkout with one of these endings, but for the checkouts inside it."""
    found: dict[str, tuple[int, int]] = {}
    for folder, folders, files in os.walk(root):
        folders[:] = [
            one for one in folders if one not in SKIPPED and not os.path.exists(os.path.join(folder, one, ".git"))
        ]
        for path in (os.path.join(folder, one) for one in files if one.endswith(endings)):
            with contextlib.suppress(OSError):  # It went meanwhile
                about = os.stat(path)
                found[path] = (about.st_mtime_ns, about.st_size)
    return found


def adopt() -> None:
    """Makes each process that a server leaves behind a child of the router."""
    ctypes.CDLL(None).prctl(36, 1)  # PR_SET_CHILD_SUBREAPER


def end_orphans(known: set[int]) -> None:
    """Kills and reaps each child of the router that is not one of these servers, and so what they leave in turn.

    Each is a child that the router has not reaped, so its number is still its own when the handle is got."""
    while True:
        read = pathlib.Path(f"/proc/self/task/{os.getpid()}/children").read_text(encoding="ascii")
        orphans = {int(one) for one in read.split()} - known
        if not orphans:
            return
        for one in orphans:
            handle = os.pidfd_open(one)
            signal.pidfd_send_signal(handle, signal.SIGKILL)
            os.close(handle)
            os.waitpid(one, 0)


class Server:
    """One real server: a language in a checkout, or for the files in none."""

    def __init__(self, router: "Router", language: servers.Language, root: str | None) -> None:
        self.router, self.language, self.root = router, language, root
        self.name = f"{language.name} in {root or 'no checkout'}"
        self.began = self.used = time.monotonic()
        self.process: asyncio.subprocess.Process | None = None
        self.offers: Message = {}
        self.problem: str | None = None  # Why it cannot answer, as it says itself
        self.waiting: dict[int, asyncio.Future[Any]] = {}  # The future of each question that it has, by its number
        self.questions: set[asyncio.Task[None]] = set()  # The tasks of the client's questions to it
        # By path: what it has open, and in which version
        self.texts: dict[str, str] = {}
        self.versions: collections.Counter[str] = collections.Counter()
        self.files = snapshot(root, language.watched) if root and language.watched else {}
        self.saved: str | None = None  # The file last saved
        # Edited files that it has not reported on since it was told: when that was, how often
        self.unreported: dict[str, tuple[float, int]] = {}
        self.working: set[Number] = set()  # What it says that it is at work on
        self.loaded = asyncio.Event()
        self.spawned = asyncio.Event()
        self.closing = False
        self.life = asyncio.create_task(self.live())

    def send(self, message: Message) -> None:
        stream = self.process and self.process.stdin
        if stream and not stream.is_closing():
            stream.write(frame(message))

    def in_use(self) -> bool:
        loading = not self.loaded.is_set() and time.monotonic() - self.began < self.router.limits["answer"]
        return bool(self.questions or loading or self.working or self.unreported)

    async def ask(self, method: str, params: Any) -> Any:
        if self.closing and method != "shutdown":
            raise Refused("Its server ended", MODIFIED)
        number = next(self.router.numbers)
        self.waiting[number] = asyncio.get_running_loop().create_future()
        try:
            self.send({"id": number, "method": method, "params": params})
            return await self.waiting[number]
        finally:
            del self.waiting[number]

    async def live(self) -> None:
        """Starts it and reads what it says, until it ends."""
        log(f"{self.name}: started")
        try:
            with open(os.environ.get("AGENTSPACE_LSP_LOG") or os.devnull, "ab") as errors:  # noqa: ASYNC230  # A local file
                self.process = await asyncio.create_subprocess_exec(
                    *self.language.command(),
                    cwd=self.root or HERE,
                    env=os.environ | self.language.environment | {"TMPDIR": self.router.scratch or ""},
                    stdin=subprocess.PIPE,
                    stdout=subprocess.PIPE,
                    stderr=errors,
                )
            self.spawned.set()
            starting = asyncio.create_task(self.start())
            output, length = self.process.stdout, 0
            while output and (line := await output.readline()):
                if line.strip():
                    length = length_of(line, length)
                else:
                    message = await output.readexactly(length)
                    try:
                        self.heard(json.loads(message))
                    except Exception as problem:  # noqa: BLE001  # One that cannot be read costs no other
                        log(f"{self.name}: passed over a message: {type(problem).__name__}")
            starting.cancel()
        except (OSError, ValueError, asyncio.IncompleteReadError) as problem:
            log(f"{self.name}: {type(problem).__name__}")
        self.spawned.set()
        self.failed("ended by itself")

    def failed(self, how: str) -> None:
        if not self.closing:
            log(f"{self.name}: {how}")
            self.router.failures[self.language.name, self.root] += 1
            self.router.end(self)

    async def start(self) -> None:
        folders = [{"uri": to_uri(self.root), "name": os.path.basename(self.root)}] if self.root else None
        try:
            answer = await self.ask(
                "initialize",
                {
                    "processId": os.getpid(),
                    "rootUri": folders and folders[0]["uri"],
                    "rootPath": self.root,
                    "workspaceFolders": folders,
                    "initializationOptions": self.language.options,
                    "capabilities": CAPABILITIES,
                },
            )
        except Refused:
            self.failed("refused its start")
            return
        self.offers = answer["capabilities"]
        self.send({"method": "initialized", "params": {}})
        self.send({"method": "workspace/didChangeConfiguration", "params": {"settings": self.language.settings}})
        if not self.language.loaded_when or not self.root:
            self.now_loaded()

    def now_loaded(self) -> None:
        """Also after it has loaded again, for a changed Cargo.toml, which drops the check that was under way."""
        if self.loaded.is_set():
            return
        files = self.router.documents[self.language.name, self.root]
        if self.saved in files:
            files[self.saved] = True
        self.loaded.set()
        self.sync()

    def heard(self, message: Message) -> None:
        method, number = message.get("method"), message.get("id")
        params: Message = message.get("params") or {}
        if method is None:
            future = self.waiting.get(number) if isinstance(number, int) else None
            if future and not future.done():
                if error := message.get("error"):
                    future.set_exception(Refused(error.get("message"), error.get("code")))
                else:
                    future.set_result(message.get("result"))
        elif number is not None:  # What it asks of its client. Null is right for all but these two.
            answer = None
            if method == "workspace/configuration":
                answer = [self.language.setting(item.get("section")) for item in params["items"]]
            elif method == "workspace/workspaceFolders" and self.root:
                answer = [{"uri": to_uri(self.root), "name": os.path.basename(self.root)}]
            self.send({"id": number, "result": answer})
        elif method == "textDocument/publishDiagnostics":
            path = to_path(params["uri"])
            if path and checkout(path) == self.root:
                shown = [one for one in params["diagnostics"] if one.get("severity", 1) <= servers.WARNING]
                if params.get("version") in (None, self.versions[path]):
                    self.unreported.pop(path, None)
                if path in self.router.quiet and not self.language.checks:
                    self.router.quiet[path] = shown
                else:
                    self.router.publish(self, path, shown)
                if self.language.single:
                    self.sync()
                self.router.report()
        elif method == "$/progress" and params["value"]["kind"] in ("begin", "end"):
            (self.working.add if params["value"]["kind"] == "begin" else self.working.discard)(params["token"])
            self.router.report()
        elif method == "experimental/serverStatus":
            self.problem = (params.get("message") or "unknown") if params.get("health") == "error" else None
            if params["quiescent"]:
                self.now_loaded()
            else:
                self.loaded.clear()
        words = self.language.loaded_when
        if words and method in ("window/logMessage", "$/progress") and words in json.dumps(params):
            self.now_loaded()

    def sync(self, *, now: bool = False) -> bool:
        """Tells it what has changed on disk. False when that was so much that a new server takes its place.

        A file that the client has not edited is opened quietly. `now` is for a question, which needs all told."""
        key = (self.language.name, self.root)
        files, quiet = self.router.documents[key], self.router.quiet
        before: dict[str, tuple[int, int]] = {}
        changes: list[str] = []
        if self.root and self.language.watched:
            before, self.files = self.files, snapshot(self.root, self.language.watched)
            changes = [path for path in before.keys() | self.files.keys() if before.get(path) != self.files.get(path)]
            # A server that settles never forgets a file, so one that has gone needs a new server too.
            if len(changes) > MANY or (self.language.settles and any(path not in self.files for path in changes)):
                log(f"{self.name}: {len(changes)} files changed")
                self.router.end(self, again=True)
                if any(files.values()):
                    self.router.server(self.language, self.root)
                return False
            for path in changes:
                if path in self.files and path not in files:
                    files[path] = False
                    quiet.setdefault(path, None)
                    self.router.uris.setdefault(path, to_uri(path))
        texts = {path: text for path in files if (text := read(path)) is not None}
        for path in files.keys() - texts.keys():
            del files[path]
        for path in self.texts.keys() - files.keys():
            del self.texts[path]
            self.unreported.pop(path, None)
            self.send({"method": "textDocument/didClose", "params": {"textDocument": {"uri": self.router.uris[path]}}})
        for path in sorted(files, key=lambda one: one not in quiet):
            changed = self.texts.get(path) != texts[path]
            if not changed and not files[path]:
                continue
            if self.language.single and path not in quiet and not now and self.unreported.keys() - {path}:
                continue  # Its turn comes with the report on the one before
            if changed:
                self.tell(path, texts[path])
            if files[path] or (self.language.checks and path not in quiet):
                self.send(
                    {"method": "textDocument/didSave", "params": {"textDocument": {"uri": self.router.uris[path]}}}
                )
                files[path], self.saved = False, path
        if changes:
            self.send(
                {
                    "method": "workspace/didChangeWatchedFiles",
                    "params": {
                        "changes": [
                            {"uri": to_uri(path), "type": 3 if path not in self.files else 2 if path in before else 1}
                            for path in changes
                        ]
                    },
                }
            )
        return True

    def tell(self, path: str, text: str, times: int = 1) -> None:
        self.versions[path] += 1
        document = {"uri": self.router.uris[path], "version": self.versions[path]}
        if path in self.texts:
            self.send(
                {
                    "method": "textDocument/didChange",
                    "params": {"textDocument": document, "contentChanges": [{"text": text}]},
                }
            )
        else:
            self.send(
                {
                    "method": "textDocument/didOpen",
                    "params": {"textDocument": {**document, "languageId": self.language.id, "text": text}},
                }
            )
        self.texts[path] = text
        if self.language.settles or (not self.language.checks and path not in self.router.quiet):
            self.unreported[path] = (time.monotonic(), times)

    def look_after(self) -> None:
        """Each second: tells it again of a file that it has not reported on, and of what a shell command mended."""
        now = time.monotonic()
        late = [path for path, (since, _) in self.unreported.items() if now - since > REPORT]
        for path in late:
            times = self.unreported.pop(path)[1]
            if self.language.single and times < 3:
                if path == late[0]:
                    self.tell(path, self.texts[path], times + 1)
                else:  # Its turn comes next
                    self.unreported[path] = (now, times)
        holds = any(server is self and new for server, new in self.router.mistakes.values())
        if self.loaded.is_set() and (holds or any(self.router.documents[self.language.name, self.root].values())):
            self.sync()

    async def settled(self) -> None:
        """Waits a while until it has reported on all that it was told, which some do before they can answer."""
        with contextlib.suppress(TimeoutError):
            async with asyncio.timeout(3):
                while self.unreported and self.language.settles:  # noqa: ASYNC110  # Several places change it
                    await asyncio.sleep(0.02)

    async def close(self) -> None:
        """Ends it, politely first, and then what it has left behind."""
        await self.spawned.wait()
        if self.process:
            with contextlib.suppress(TimeoutError, Refused, OSError):
                async with asyncio.timeout(3):
                    await self.ask("shutdown", None)
                    self.send({"method": "exit"})
                    if self.process.stdin:
                        self.process.stdin.close()
                    await self.process.wait()
            if self.process.returncode is None:
                self.process.kill()
                await self.process.wait()
            while waited := next((one for one in self.router.all if not one.spawned.is_set()), None):
                await waited.spawned.wait()  # So that each server's number is known
            end_orphans({one.process.pid for one in self.router.all if one.process})
        self.router.all.discard(self)
        log(f"{self.name}: closed")


class Router:
    def __init__(self) -> None:
        self.languages, self.limits = servers.table()
        self.numbers = itertools.count(1)
        self.servers: dict[Place, Server] = {}  # By language and checkout
        self.all: set[Server] = set()  # Those and the ones that are being ended
        self.last: Server | None = None  # The one last used, for a question that names no file
        self.failures: collections.Counter[Place] = collections.Counter()
        # By the same: each file in use, and whether its edit is untold
        self.documents: collections.defaultdict[Place, dict[str, bool]] = collections.defaultdict(dict)
        self.uris: dict[str, str] = {}  # Each such file's URI as the client spells it
        self.tasks: dict[Number, asyncio.Task[None]] = {}  # The client's open questions, by its own number
        self.said: set[str] = set()
        self.closing: set[asyncio.Task[None]] = set()  # The tasks that end a server
        self.over = False  # Once it is ending, and starts nothing more
        # The last report on each open file that the client has not edited, which is not shown
        self.quiet: dict[str, list[Message] | None] = {}
        # By file: the server that reports them, and what hook.py shows
        self.mistakes: dict[str, tuple[Server, list[list[Any]]]] = {}
        self.written: Message | None = None  # What hook.py was last told
        self.folder = hook.session()
        self.scratch = str(self.folder / "tmp") if self.folder else None  # Where the servers leave what they leave

    def send(self, message: Message) -> None:
        sys.stdout.buffer.write(frame(message))
        sys.stdout.buffer.flush()

    def publish(self, server: Server, path: str, diagnostics: list[Message]) -> None:
        """Shows the client the mistakes of a file, and keeps them for hook.py.

        Errors go first, since Claude Code shows ten of a file, and those on lines that the last commit does not have
        before the others."""
        lines = [line.strip() for line in (server.texts.get(path) or "").splitlines()]
        old: set[str] = committed(path, server.root) if diagnostics else set()
        found: list[tuple[int, bool, int, Message, list[Any]]] = []
        for one in diagnostics:
            number, severity = one["range"]["start"]["line"], one.get("severity", 1)
            line, words = "".join(lines[number : number + 1]), " ".join(one["message"].split())
            kind = "Error" if severity == servers.ERROR else "Warning"
            found.append(
                (
                    severity,
                    line in old,
                    len(found),
                    one,
                    [
                        line not in old,
                        f"{number + 1}: {kind}: {words} ({one.get('source', server.language.name)})",
                        f"{words} {line}",
                    ],
                )
            )
        found.sort(key=lambda one: one[:3])
        self.mistakes[path] = (server, [one[4] for one in found])
        self.show(self.uris.get(path) or to_uri(path), [one[3] for one in found])

    def show(self, uri: str, diagnostics: list[Message]) -> None:
        self.send({"method": "textDocument/publishDiagnostics", "params": {"uri": uri, "diagnostics": diagnostics}})

    def report(self) -> None:
        """Writes what hook.py reads, when it is not what is there already."""
        content = {
            "busy": [
                one.root
                for one in self.servers.values()
                if not one.loaded.is_set()
                or one.working
                or one.unreported
                or any(self.documents[one.language.name, one.root].values())
            ],
            "files": {
                path: [server.root, found]
                for path, (server, found) in self.mistakes.items()
                if found and server in self.all and os.path.exists(path)
            },
        }
        if self.folder and content != self.written:
            with contextlib.suppress(OSError):
                hook.write(self.folder / "report.json", content)
                self.written = content

    def server(self, language: servers.Language, root: str | None) -> Server:
        """The server for a language and checkout, started if there is none."""
        key = (language.name, root)
        if key not in self.servers:
            if self.over:
                raise Refused("The session is ending")
            if root is None and not language.loose:
                raise Refused(f"This file is in no checkout, which the {language.name} server needs")
            if language.missing(root):
                raise Refused(
                    f"No language server for {language.name} on this host. To get them all: {servers.INSTALL}"
                )
            if self.failures[key] >= self.limits["failures"]:
                raise Refused(f"The {language.name} server ended by itself {self.failures[key]} times, so it stays off")
            self.servers[key] = Server(self, language, root)
            self.all.add(self.servers[key])
        self.last = self.servers[key]
        self.last.used = time.monotonic()
        self.trim()
        return self.last

    def trim(self) -> None:
        """Ends servers of a language that has them for too many checkouts, but none that is at work."""
        for language in {one.language for one in self.servers.values()}:
            alike = [one for one in self.servers.values() if one.language is language]
            idle = [one for one in alike if not one.in_use() and one is not self.last]
            idle.sort(key=lambda one: one.used)
            for one in idle[: max(0, len(alike) - int(self.limits["most"]))]:
                self.end(one)

    def end(self, server: Server, *, again: bool = False) -> None:
        """Takes a server out of use, and ends it in a task of its own, which close_all waits for.

        With `again` its questions go to the server that comes after it. An edit that it has not reported on is kept."""
        del self.servers[server.language.name, server.root]
        server.closing = True
        for question in () if again else list(server.questions):
            question.cancel()
        for future in server.waiting.values() if again else ():
            if not future.done():
                future.set_exception(Refused("Its server ended", MODIFIED))
        files = self.documents[server.language.name, server.root]
        for path in list(files):
            if path in self.quiet:
                del files[path], self.quiet[path]
            elif path in server.unreported or (server.working and path == server.saved):
                files[path] = True
        self.closing.add(asyncio.create_task(server.close()))
        self.report()

    def server_for(self, uri: str, *, edited: bool = False) -> Server:
        """The server for a file, which is one of its open files from now on."""
        path = to_path(uri)
        language = self.languages.get(os.path.splitext(path)[1].lower()) if path else None
        if path is None or language is None:
            raise Refused("There is no language server for this kind of file")
        root = checkout(path)
        server = self.server(language, root)
        self.uris[path] = uri
        files = self.documents[language.name, root]
        if edited:
            report = self.quiet.pop(path, None)
            if report is not None and server.texts.get(path) == read(path):
                self.publish(server, path, report)  # It was seen on disk before the word of the edit came
            elif path in server.texts:
                server.unreported.setdefault(path, (time.monotonic(), 1))
        elif path not in files:
            self.quiet.setdefault(path, None)
        files[path] = edited or files.get(path, False)
        return server

    def edited(self, uri: str) -> None:
        try:
            server = self.server_for(uri, edited=True)
            if server.loaded.is_set():
                server.sync()
            self.report()
        except Refused as why:
            language = self.languages.get(os.path.splitext(uri)[1].lower())
            if language and language.name not in self.said:
                self.said.add(language.name)
                start = {"line": 0, "character": 0}
                self.show(
                    uri,
                    [
                        {
                            "range": {"start": start, "end": start},
                            "severity": servers.WARNING,
                            "source": "agentspace",
                            "message": str(why),
                        }
                    ],
                )

    async def question(self, number: Number, method: str, params: Message) -> None:
        server: Server | None = None
        task = self.tasks[number]
        try:
            async with asyncio.timeout(self.limits["answer"]):
                while True:
                    if method != "workspace/symbol":
                        server = self.server_for((params.get("textDocument") or params["item"])["uri"])
                    elif self.last:
                        server = self.server(self.last.language, self.last.root)
                    else:
                        raise Refused("No file has been used yet, so there is no checkout to look in")
                    server.questions.add(task)
                    await server.loaded.wait()
                    if server.problem:
                        raise Refused(
                            f"The {server.language.name} server could not load this checkout: {server.problem}"
                        )
                    if server.offers.get(OFFERS[method]) in (None, False):  # PowerShell offers with an empty object
                        raise Refused(f"The {server.language.name} server does not offer {method}")
                    try:
                        if server.sync(now=True):
                            await server.settled()
                            result = await server.ask(method, params)
                            break
                    except Refused as why:
                        if why.code != MODIFIED:
                            raise
                    server.questions.discard(task)
                    await asyncio.sleep(0.2)
            if isinstance(result, list):
                entries = cast("list[Message]", result)
                result = [one for one in entries if not self.elsewhere(one, server.root)]
            self.send({"id": number, "result": result})
        except Refused as why:
            self.refuse(number, str(why))
        except TimeoutError:
            loaded = server and server.loaded.is_set()
            self.refuse(
                number,
                f"The {server.language.name if server else ''} server is "
                + ("slow to answer" if loaded else "still loading. Ask again later"),
            )
        finally:
            if server:
                server.questions.discard(task)
                if not self.over:
                    self.trim()

    def asked(self, number: Number, task: asyncio.Task[None]) -> None:
        """At the end of a question's task, which may be cancelled before it has begun."""
        del self.tasks[number]
        if task.cancelled():
            self.refuse(number, "The question was cancelled, or its server ended")
        elif problem := task.exception():
            log(f"A question failed: {type(problem).__name__}")
            self.refuse(number, "The router could not handle this question")

    def refuse(self, number: Number, words: str) -> None:
        self.send({"id": number, "error": {"code": ERROR, "message": words}})

    @staticmethod
    def elsewhere(entry: Message, root: str | None) -> bool:
        """Whether an answer names a file of another checkout inside this one, such as one in .claude/worktrees."""
        entry = entry.get("location") or entry.get("from") or entry.get("to") or entry
        path = to_path(entry.get("uri") or entry.get("targetUri") or "")
        return bool(root and path and path.startswith(root + os.sep) and checkout(path) != root)

    async def take(self, message: Message) -> bool:
        """Deals with a message of the client. False once it is the last one."""
        method, number = message.get("method"), message.get("id")
        params: Message = message.get("params") or {}
        if method == "initialize":
            self.send(
                {
                    "id": number,
                    "result": {
                        "capabilities": {
                            "textDocumentSync": {"openClose": True, "change": 1, "save": True},
                            **dict.fromkeys(OFFERS.values(), True),
                        }
                    },
                }
            )
        elif method in OFFERS and number is not None:
            task = self.tasks[number] = asyncio.create_task(self.question(number, method, params))
            task.add_done_callback(lambda task: self.asked(number, task))
        elif method in ("textDocument/didOpen", "textDocument/didChange", "textDocument/didSave"):
            self.edited(params["textDocument"]["uri"])
        elif method == "textDocument/didClose":
            for files in self.documents.values():
                files.pop(to_path(params["textDocument"]["uri"]) or "", None)
        elif method == "$/cancelRequest" and params["id"] in self.tasks:
            self.tasks[params["id"]].cancel()
        elif method == "shutdown":
            await self.close_all()
            self.send({"id": number, "result": None})
        elif number is not None and method:
            self.refuse(number, f"The router does not hand on {method}")
        return method != "exit"

    async def close_all(self) -> None:
        self.over = True
        for one in list(self.tasks.values()):
            one.cancel()
        for one in list(self.servers.values()):
            self.end(one)
        await asyncio.gather(*self.closing, return_exceptions=True)

    async def tidy(self) -> None:
        """Ends each server that nobody has used for a while, and looks after the others."""
        while True:
            await asyncio.sleep(1)
            for one in list(self.servers.values()):
                try:
                    if not one.in_use() and time.monotonic() - one.used > self.limits["idle"]:
                        self.end(one)
                    else:
                        one.look_after()
                except Exception as problem:  # noqa: BLE001  # The others go on
                    log(f"{one.name}: {type(problem).__name__}")
            self.trim()
            self.report()

    async def run(self) -> None:
        if self.scratch:
            os.makedirs(self.scratch, exist_ok=True)
        self.report()  # The hook of the edit that started this router may have written beside it already
        loop = asyncio.get_running_loop()
        inbox: asyncio.Queue[Message] = asyncio.Queue()

        def listen() -> None:
            """In a thread, since asyncio cannot read a stdin of every kind on every system."""
            length = 0
            with contextlib.suppress(OSError, ValueError):
                while line := sys.stdin.buffer.readline():
                    if line.strip():
                        length = length_of(line, length)
                    else:
                        loop.call_soon_threadsafe(inbox.put_nowait, json.loads(sys.stdin.buffer.read(length)))
            loop.call_soon_threadsafe(inbox.put_nowait, {"method": "exit"})

        threading.Thread(target=listen, daemon=True).start()
        for one in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
            loop.add_signal_handler(one, inbox.put_nowait, {"method": "exit"})
        tidying, more = asyncio.create_task(self.tidy()), True
        while more:
            message = await inbox.get()
            try:
                more = await self.take(message)
            except Exception as problem:  # noqa: BLE001  # The others go on, and the end is always seen to
                log(f"Passed over a message: {type(problem).__name__}")
        tidying.cancel()
        await self.close_all()
        if self.folder:
            shutil.rmtree(self.folder, ignore_errors=True)


if __name__ == "__main__":
    if sys.platform == "linux":
        adopt()
    asyncio.run(Router().run())
    os._exit(0)  # An ordinary exit would wait for the thread that reads stdin
