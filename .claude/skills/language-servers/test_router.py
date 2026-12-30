# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Tests of router.py with stand-in servers, on Linux.

    uv run .claude/skills/language-servers/test_router.py

Everything they write is in a temporary folder. They start no real language server, and signal no process but one that
they started and still hold.
"""

import concurrent.futures
import json
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from typing import Any

import hook
import servers
import stand_in

HERE = pathlib.Path(__file__).resolve().parent
ALL = [
    "definitionProvider",
    "implementationProvider",
    "referencesProvider",
    "hoverProvider",
    "workspaceSymbolProvider",
    "callHierarchyProvider",
]
HOVER = "textDocument/hover"
PUBLISHED = "textDocument/publishDiagnostics"
FOLDER = hook.FOLDER / str(os.getpid())  # Where the router and hook.py meet, both started by this process
WAIT = 20  # Seconds. Far longer than anything here takes, so that only a real fault reaches it


class Client:
    """The router under test, and the client's side of its streams."""

    def __init__(self, command, environment):
        self.process = subprocess.Popen(command, env=environment, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        assert self.process.stdin and self.process.stdout
        self.input, self.output = self.process.stdin, self.process.stdout
        self.got, self.changed, self.number = [], threading.Condition(), 0
        self.reader = threading.Thread(target=self.listen, daemon=True)
        self.reader.start()

    def listen(self):
        while True:
            length = 0
            while (line := self.output.readline()).strip():
                length = int(line.split(b":")[1])
            if not line:
                return
            message = json.loads(self.output.read(length))
            with self.changed:
                self.got.append(message)
                self.changed.notify_all()

    def send(self, message):
        body = json.dumps({"jsonrpc": "2.0", **message}).encode()
        self.input.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        self.input.flush()

    def ask(self, method, params=None, number=None):
        if number is None:
            self.number += 1
            number = self.number
        self.send({"id": number, "method": method, "params": params})
        return number

    def wait(self, wanted, seconds: float = WAIT) -> Any:
        """The first message for which wanted is true, taken out of those that came. None if none comes."""

        def found():
            return next((one for one in self.got if wanted(one)), None)

        with self.changed:
            self.changed.wait_for(found, seconds)
            message = found()
            if message is not None:
                self.got.remove(message)
            return message

    def answer(self, number, seconds: float = WAIT) -> Any:
        return self.wait(lambda one: "id" in one and one["id"] == number and type(one["id"]) is type(number), seconds)

    def about(self, path, method=HOVER, **more):
        """The answer to a request about a file."""
        return self.answer(self.ask(method, {"textDocument": {"uri": uri(path)}, **more}))

    def diagnostics(self, where, seconds: float = WAIT) -> Any:
        """The next diagnostics for a URI, as (severity, message)."""
        message = self.wait(lambda one: one.get("method") == PUBLISHED and one["params"]["uri"] == where, seconds)
        return message and [(one["severity"], one["message"]) for one in message["params"]["diagnostics"]]

    def edit(self, event, where, **more):
        self.send(
            {
                "method": f"textDocument/did{event}",
                "params": {"textDocument": {"uri": where, **more.pop("about", {})}, **more},
            }
        )

    def open(self, path, text=None):
        self.edit("Open", uri(path), about={"languageId": "x", "version": 1, "text": text or path.read_text()})

    def end(self):
        """Ends it as a client that is gone does, and says whether it ended in time."""
        self.input.close()
        try:
            self.process.wait(WAIT)
            return True
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()
            return False
        finally:
            self.reader.join(1)
            self.output.close()


def uri(path):
    return pathlib.Path(path).as_uri()


class RouterTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name).resolve()
        (self.folder / "journal").mkdir()
        self.clients = []
        self.addCleanup(lambda: [one.end() for one in self.clients if one.process.returncode is None])

    def router(self, limits=None, command=None, initialize=True, one=None, **orders):
        """A router whose languages are One (.one), Two (.two), which MUST NOT be loose, and Gone (.gone), not there."""
        orders = {"journal": str(self.folder / "journal"), "offers": ALL, **orders}
        argv = [sys.executable, str(HERE / "stand_in.py"), json.dumps(orders)]
        table = {
            "limits": limits or {},
            "languages": [
                {
                    "name": "One",
                    "id": "one",
                    "extensions": [".one"],
                    "argv": argv,
                    "watched": [".one"],
                    "settings": {"one": {"two": {"three": 3}}},
                    "environment": {"STAND_IN": "x"},
                    "loaded_when": "serverStatus" if orders.get("status") else orders.get("says", ""),
                    **(one or {}),
                },
                {"name": "Two", "id": "two", "extensions": [".two"], "argv": argv, "loose": False},
                {
                    "name": "Gone",
                    "id": "gone",
                    "extensions": [".gone"],
                    "argv": argv,
                    "needs": str(self.folder / "there"),
                },
            ],
        }
        (self.folder / "table.json").write_text(json.dumps(table))
        self.environment = os.environ | {
            "AGENTSPACE_LSP_TABLE": str(self.folder / "table.json"),
            "AGENTSPACE_LSP_LOG": str(self.folder / "log"),
        }
        client = Client(command or [sys.executable, str(HERE / "router.py")], self.environment)
        self.clients.append(client)
        if initialize:
            answer = client.answer(
                client.ask("initialize", {"capabilities": {"textDocument": {"hover": {}, "diagnostic": {}}}})
            )
            self.assertEqual(answer["result"]["capabilities"]["textDocumentSync"]["change"], 1)
            client.send({"method": "initialized", "params": {}})
        return client

    def commit(self, root):
        environment = os.environ | {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_SYSTEM": os.devnull}
        for arguments in (
            ["init", "-q"],
            ["add", "."],
            ["-c", "user.name=T", "-c", "user.email=t@example.invalid", "commit", "-qm", "One"],
        ):
            subprocess.run(["git", "-C", str(root), *arguments], env=environment, check=True)

    def checkout(self, name="repo", **files):
        """A folder with a `.git` folder and files with the text given, each named by its ending."""
        root = self.folder / name
        (root / ".git").mkdir(parents=True)
        for ending, text in files.items():
            (root / f"a.{ending}").write_text(text)
        return root

    def servers(self):
        """What each server that was started got, oldest first, with its process's own entry in front."""
        read = [
            [json.loads(line) for line in one.read_text().splitlines()] for one in (self.folder / "journal").iterdir()
        ]
        return sorted((one for one in read if one), key=lambda one: one[0]["start"])

    def got(self, method, server=0):
        return [one.get("params") for one in self.servers()[server] if one.get("method") == method]

    def until(self, true, seconds=WAIT):
        limit = time.monotonic() + seconds
        while time.monotonic() < limit:
            if true():
                return True
            time.sleep(0.02)
        return False

    def left(self):
        """The processes of all servers, and the children they told of, that still run."""
        return [
            one["pid"]
            for server in self.servers()
            for one in server
            if "start" in one and stand_in.start_time(one["pid"]) == one["start"]
        ]


class Checkouts(RouterTest):
    def test_each_worktree_has_a_server_of_its_own(self):
        root = self.folder / "main"
        root.mkdir()
        (root / "a.one").write_text("In main")
        tree = root / ".claude" / "worktrees" / "tree"
        self.commit(root)
        subprocess.run(["git", "-C", str(root), "worktree", "add", "-q", "--detach", str(tree)], check=True)
        self.assertTrue((tree / ".git").is_file())
        (tree / "a.one").write_text("In the worktree")
        by_hand = self.folder / "by-hand"
        by_hand.mkdir()
        (by_hand / ".git").write_text("gitdir: elsewhere")
        (by_hand / "a.one").write_text("By hand")
        client = self.router(limits={"most": 3})
        seen = [client.about(one / "a.one")["result"] for one in (root, tree, by_hand, root)]
        self.assertEqual([one["root"] for one in seen], [uri(root), uri(tree), uri(by_hand), uri(root)])
        self.assertEqual([one["text"] for one in seen], ["In main", "In the worktree", "By hand", "In main"])
        self.assertEqual(len({one["pid"] for one in seen}), 3)
        self.assertEqual([one[0]["folder"] for one in self.servers()], [str(root), str(tree), str(by_hand)])
        self.assertEqual(self.servers()[0][0]["variable"], "x")
        for server, one in enumerate((root, tree, by_hand)):
            said = self.got("initialize", server)[0]
            self.assertEqual((said["rootPath"], said["workspaceFolders"][0]["uri"]), (str(one), uri(one)))
            self.assertNotIn("diagnostic", said["capabilities"]["textDocument"])

    def test_nothing_is_started_before_a_file_is_used(self):
        self.router()
        time.sleep(0.3)
        self.assertEqual(self.servers(), [])

    def test_a_file_in_no_checkout(self):
        client = self.router()
        for ending in ("one", "two"):
            (self.folder / f"a.{ending}").write_text("Loose")
        answer = client.about(self.folder / "a.one")["result"]
        self.assertEqual((answer["root"], answer["text"]), (None, "Loose"))
        client.open(self.folder / "a.two")
        self.assertIn("is in no checkout", client.about(self.folder / "a.two")["error"]["message"])
        self.assertEqual(len(self.servers()), 1)

    def test_what_lies_in_a_checkout_inside_is_left_out(self):
        root, inner = self.checkout(one="Text"), self.checkout("repo/.claude/worktrees/tree", one="Text")
        entries = [
            {"uri": uri(root / "a.one")},
            {"uri": uri(inner / "a.one")},
            {"uri": "file:///usr/lib/x.one"},
            {"name": "No place"},
        ]
        symbols = [{"location": one} for one in entries[:3]]
        client = self.router(answers={"textDocument/definition": entries, "workspace/symbol": symbols})
        self.assertEqual(
            client.about(root / "a.one", "textDocument/definition")["result"], [entries[0], entries[2], entries[3]]
        )
        self.assertEqual(
            client.answer(client.ask("workspace/symbol", {"query": ""}))["result"], [symbols[0], symbols[2]]
        )

    def test_a_symbol_is_looked_for_where_the_last_file_was(self):
        roots = [self.checkout(name, one="Text") for name in ("first", "second")]
        client = self.router()
        self.assertIn("No file has been used", client.answer(client.ask("workspace/symbol", {}))["error"]["message"])
        for root in roots + roots[:1]:
            client.about(root / "a.one")
            self.assertEqual(client.answer(client.ask("workspace/symbol", {"query": "x"}))["result"]["root"], uri(root))

    def test_a_third_checkout_ends_the_one_longest_unused(self):
        roots = [self.checkout(name, one="Text") for name in ("first", "second", "third")]
        client = self.router()
        for root in (*roots[:2], roots[0], roots[2]):
            client.about(root / "a.one")
        self.assertTrue(self.until(lambda: len(self.left()) == 2))
        self.assertEqual([len(self.got("shutdown", one)) for one in range(3)], [0, 1, 0])

    def test_a_busy_server_counts_too_and_is_ended_after_its_question(self):
        roots = [self.checkout(name, one="Text") for name in ("first", "second", "third", "fourth")]
        client = self.router(limits={"answer": 2})
        client.about(roots[0] / "a.one")
        for root in roots[1:]:
            client.ask("textDocument/implementation", {"textDocument": {"uri": uri(root / "a.one")}})
        self.assertTrue(self.until(lambda: len(self.servers()) == 4 and len(self.left()) == 3))
        self.assertEqual(len(self.got("shutdown")), 1)
        self.assertTrue(self.until(lambda: len(self.left()) == 2))

    def test_odd_names(self):
        root = self.checkout("my repo ü")
        path = root / "a b%20#ü.one"
        path.write_text("D1 Bad")
        client = self.router()
        # Another right spelling than the one that Python, and so the stand-in, gives.
        where = uri(path).replace("%C3%BC", "%c3%bc").replace("a%20b", "%61%20b")
        self.assertNotEqual(where, uri(path))
        client.edit("Open", where, about={"languageId": "x", "version": 1, "text": "D1 Bad"})
        self.assertEqual(client.diagnostics(where), [(1, "Bad")])
        path.write_text("D1 Worse")
        answer = client.answer(client.ask(HOVER, {"textDocument": {"uri": where}}))["result"]
        self.assertEqual((answer["root"], answer["uri"], answer["text"]), (uri(root), where, "D1 Worse"))
        self.assertEqual(client.diagnostics(where), [(1, "Worse")])


class Loading(RouterTest):
    def test_a_request_is_held_until_the_server_has_loaded(self):
        root, load = self.checkout(one="Text"), self.folder / "load"
        client = self.router(status=True, load=str(load))
        number = client.ask(HOVER, {"textDocument": {"uri": uri(root / "a.one")}})
        self.assertIsNone(client.answer(number, 0.7))
        load.write_text("")
        self.assertEqual(client.answer(number)["result"]["text"], "Text")

    def test_a_request_is_refused_when_loading_takes_too_long(self):
        root = self.checkout(one="Text")
        client = self.router(limits={"answer": 1}, status=True, load=str(self.folder / "never"))
        self.assertIn("still loading", client.about(root / "a.one")["error"]["message"])
        (self.folder / "never").write_text("")
        self.assertEqual(client.about(root / "a.one")["result"]["text"], "Text")
        self.assertEqual(len(self.got(HOVER)), 1)

    def test_a_server_that_cannot_load_the_checkout(self):
        root, load = self.checkout(one="Text"), self.folder / "load"
        load.write_text("No manifest")
        client = self.router(status=True, load=str(load))
        self.assertIn("could not load this checkout: No manifest", client.about(root / "a.one")["error"]["message"])

    def test_a_request_without_an_answer(self):
        root = self.checkout(one="Text")
        client = self.router(limits={"answer": 1})
        self.assertIn("slow to answer", client.about(root / "a.one", "textDocument/implementation")["error"]["message"])
        self.assertEqual(client.about(root / "a.one")["result"]["text"], "Text")

    def test_cancelling(self):
        root, load = self.checkout(one="Text"), self.folder / "load"
        client = self.router(status=True, load=str(load))
        params = {"textDocument": {"uri": uri(root / "a.one")}}
        number = client.ask("textDocument/implementation", params)
        client.send({"method": "$/cancelRequest", "params": {"id": number}})
        self.assertIn("cancelled", client.answer(number)["error"]["message"])
        load.write_text("")
        client.about(root / "a.one")
        number = client.ask("textDocument/implementation", params)
        client.send({"method": "$/cancelRequest", "params": {"id": number}})
        self.assertIn("cancelled", client.answer(number)["error"]["message"])
        self.assertEqual(client.about(root / "a.one")["result"]["text"], "Text")

    def test_a_server_that_says_in_words_that_it_has_loaded(self):
        root, load = self.checkout(one="Text"), self.folder / "load"
        client = self.router(says="All is read", load=str(load))
        number = client.ask(HOVER, {"textDocument": {"uri": uri(root / "a.one")}})
        self.assertIsNone(client.answer(number, 0.5))
        load.write_text("")
        self.assertEqual(client.answer(number)["result"]["text"], "Text")
        (self.folder / "a.one").write_text("Loose")  # There is nothing for it to read there, and it may not say so
        load.unlink()
        self.assertEqual(client.about(self.folder / "a.one")["result"]["text"], "Loose")

    def test_a_server_that_settles_is_asked_once_it_has_reported(self):
        root = self.checkout(one="Text")
        client = self.router(late=0.5, one={"settles": True})
        self.assertEqual(client.about(root / "a.one")["result"]["text"], "Text")
        (root / "a.one").write_text("New")
        self.assertEqual(client.about(root / "a.one")["result"]["text"], "New")

    def test_a_question_waits_while_it_loads_again_and_a_problem_goes(self):
        root, load = self.checkout(one="Text"), self.folder / "load"
        load.write_text("No manifest")
        client = self.router(status=True, load=str(load))
        self.assertIn("No manifest", client.about(root / "a.one")["error"]["message"])
        (root / "a.one").write_text("RELOAD")
        client.open(root / "a.one")
        self.assertTrue(self.until(lambda: "result" in client.about(root / "a.one"), 5))

    def test_a_server_that_refuses_its_start(self):
        root = self.checkout(one="Text")
        client = self.router(refuses=True)
        begun = time.monotonic()
        for _ in range(3):
            self.assertIn("error", client.about(root / "a.one"))
        self.assertIn("ended by itself 3 times", client.about(root / "a.one")["error"]["message"])
        self.assertLess(time.monotonic() - begun, 15)

    def test_a_save_is_told_again_once_the_server_has_loaded_again(self):
        root, load = self.checkout(one="RELOAD"), self.folder / "load"
        load.write_text("")
        client = self.router(status=True, load=str(load))
        client.open(root / "a.one")
        client.edit("Save", uri(root / "a.one"))
        self.assertTrue(self.until(lambda: self.servers() and len(self.got("textDocument/didSave")) == 2))


class Disk(RouterTest):
    def test_a_changed_file_is_seen_before_a_request(self):
        root = self.checkout(one="Old")
        client = self.router()
        client.open(root / "a.one")
        self.assertEqual(client.about(root / "a.one")["result"]["text"], "Old")
        (root / "a.one").write_text("New")
        self.assertEqual(client.about(root / "a.one")["result"]["text"], "New")
        client.about(root / "a.one")
        self.assertEqual([one["textDocument"]["version"] for one in self.got("textDocument/didChange")], [2])

    def test_files_that_are_not_open_are_told_of(self):
        root = self.checkout(one="Text")
        (root / "b.one").write_text("Old")
        (root / "c.one").write_text("Old")
        client = self.router()
        client.about(root / "a.one")
        self.assertEqual(self.got("workspace/didChangeWatchedFiles"), [])
        (root / "b.one").write_text("Newer")
        (root / "c.one").unlink()
        (root / "d.one").write_text("New")
        (root / "target").mkdir()
        (root / "target" / "e.one").write_text("New")
        self.checkout("repo/inner", one="New")
        client.open(root / "a.one")
        client.edit("Save", uri(root / "a.one"))
        self.assertTrue(self.until(lambda: self.got("textDocument/didSave")))
        told = self.got("workspace/didChangeWatchedFiles")
        self.assertEqual(
            {(one["uri"], one["type"]) for one in told[0]["changes"]},
            {(uri(root / "b.one"), 2), (uri(root / "c.one"), 3), (uri(root / "d.one"), 1)},
        )
        client.about(root / "a.one")
        self.assertEqual(len(self.got("workspace/didChangeWatchedFiles")), 1)
        # Those that are there are opened too, so that it has their text when the next question comes.
        self.assertEqual(
            {(one["textDocument"]["uri"], one["textDocument"]["text"]) for one in self.got("textDocument/didOpen")},
            {(uri(root / "a.one"), "Text"), (uri(root / "b.one"), "Newer"), (uri(root / "d.one"), "New")},
        )

    def many(self, root):
        """More new files in a checkout than a server is told of, all there at once."""
        aside = self.folder / f"aside-{root.name}"
        aside.mkdir()
        for one in range(21):
            (aside / f"new{one}.one").write_text("New")
        aside.rename(root / "more")

    def test_very_many_changes_start_the_server_anew(self):
        root = self.checkout(one="Text")
        client = self.router()
        first = client.about(root / "a.one")["result"]["pid"]
        for one in range(21):
            (root / f"new{one}.one").write_text("New")
        answer = client.about(root / "a.one")["result"]
        self.assertNotEqual(answer["pid"], first)
        self.assertEqual(len(self.got("textDocument/didOpen", 1)), 1)
        for one in range(21):
            (root / f"new{one}.one").write_text("Newer")
        client.open(root / "a.one")
        self.assertTrue(self.until(lambda: len(self.servers()) == 3 and self.got("textDocument/didOpen", 2)))

    def test_a_deleted_file_starts_a_server_anew_that_forgets_none(self):
        root = self.checkout(one="Text")
        (root / "b.one").write_text("Text")
        client = self.router(one={"settles": True})
        first = client.about(root / "a.one")["result"]["pid"]
        (root / "b.one").unlink()
        self.assertNotEqual(client.about(root / "a.one")["result"]["pid"], first)

    def test_an_edit_is_kept_when_a_new_server_takes_over(self):
        """Many files change, or one that a server never forgets goes, while the server still loads or reports."""
        kinds: dict[str, dict[str, Any]] = {
            "loads": {"says": "Read", "load": str(self.folder / "load")},
            "reports": {"late": 1},
        }
        for name, more in kinds.items():
            with self.subTest(name):
                root = self.checkout(name, one="Text")
                client = self.router(**more)
                (root / "a.one").write_text("D1 Bad")
                client.open(root / "a.one")
                begun = len(self.servers())
                self.assertTrue(self.until(lambda: len(self.servers()) > begun or self.servers()))
                time.sleep(0.4)
                self.many(root)
                (self.folder / "load").touch()
                if name == "reports":
                    client.ask(HOVER, {"textDocument": {"uri": uri(root / "a.one")}})
                self.assertEqual(client.diagnostics(uri(root / "a.one"), 8), [(1, "Bad")])
                client.end()

    def test_an_unreported_edit_starts_the_new_server_by_itself(self):
        root = self.checkout(one="D1 Held")
        client = self.router(late=1.5)
        client.open(root / "a.one")
        self.assertEqual(client.diagnostics(uri(root / "a.one")), [(1, "Held")])
        (root / "b.one").write_text("D1 Bad")
        client.open(root / "b.one")
        self.many(root)  # The look at what a.one holds finds these, before there is a report on b.one
        self.assertEqual(client.diagnostics(uri(root / "b.one"), 8), [(1, "Bad")])
        self.assertEqual(len(self.servers()), 2)

    def test_a_question_goes_on_to_the_new_server(self):
        root = self.checkout(one="Text")
        client = self.router()
        client.about(root / "a.one")
        where = {"textDocument": {"uri": uri(root / "a.one")}}
        first = client.ask("textDocument/references", where)
        self.assertTrue(self.until(lambda: self.got("textDocument/references")))
        self.many(root)
        self.assertEqual(client.answer(client.ask(HOVER, where))["result"]["text"], "Text")
        self.assertEqual(client.answer(first)["result"]["text"], "Text")

    def test_edits_at_once_in_three_checkouts(self):
        roots = [self.checkout(name, one="D1 Bad") for name in ("first", "second", "third")]
        client = self.router(late=0.5)
        for root in roots:
            client.open(root / "a.one")
        self.assertEqual([client.diagnostics(uri(root / "a.one"), 8) for root in roots], [[(1, "Bad")]] * 3)
        self.assertTrue(self.until(lambda: len(self.left()) == 2))

    def test_a_server_that_forgets_is_told_of_one_file_at_a_time(self):
        root = self.checkout()
        client = self.router(late=0.3, forgets=True, one={"single": True})
        paths, begun = [root / f"{one}.one" for one in range(4)], time.monotonic()
        for path in paths:
            path.write_text("D1 Bad")
            client.open(path)
        self.assertEqual([client.diagnostics(uri(path), 8) for path in paths], [[(1, "Bad")]] * 4)
        self.assertLess(time.monotonic() - begun, 3.5)  # Well under the time after which it is told again
        for path in paths[:2]:  # It has loaded now. The second is on disk before the word of the first has come
            path.write_text("D1 Worse")
        for path in paths[:2]:
            client.open(path)
        self.assertEqual([client.diagnostics(uri(path), 12) for path in paths[:2]], [[(1, "Worse")]] * 2)
        new = [root / f"new{one}.one" for one in range(2)]
        for path in new:
            path.write_text("D1 New")
        for path in new:
            client.open(path)
        self.assertEqual([client.diagnostics(uri(path), 12) for path in new], [[(1, "New")]] * 2)

    def test_what_the_client_has_not_edited_is_not_shown(self):
        root = self.checkout(one="Text")
        (root / "b.one").write_text("D1 Bad")
        client = self.router()
        client.about(root / "b.one")
        (root / "b.one").write_text("D1 Worse")
        client.about(root / "a.one")
        self.assertIsNone(client.wait(lambda one: one.get("method") == PUBLISHED, 0.3))
        client.open(root / "b.one")  # The word of an edit that a question had already seen
        self.assertEqual(client.diagnostics(uri(root / "b.one")), [(1, "Worse")])

    def test_a_deleted_folder(self):
        root = self.checkout(one="Text")
        (root / "sub").mkdir()
        (root / "sub" / "b.one").write_text("Text")
        client = self.router()
        client.open(root / "sub" / "b.one")
        first = client.about(root / "a.one")["result"]["pid"]
        shutil.rmtree(root / "sub")
        self.assertEqual(client.about(root / "a.one")["result"]["pid"], first)

    def test_a_deleted_file_is_closed(self):
        root = self.checkout(one="Text")
        client = self.router()
        client.about(root / "a.one")
        (root / "a.one").unlink()
        self.assertIsNone(client.about(root / "a.one")["result"]["text"])
        (root / "b.one").write_text("Text")
        client.about(root / "b.one")
        self.assertEqual(self.got("textDocument/didClose"), [{"textDocument": {"uri": uri(root / "a.one")}}])

    def test_the_client_s_own_edits(self):
        root = self.checkout(one="Old")
        client, where = self.router(), uri(root / "a.one")
        client.open(root / "a.one")
        self.assertEqual(client.diagnostics(where), [])
        (root / "a.one").write_text("D1 New")
        client.edit("Change", where, about={"version": 9}, contentChanges=[{"text": "D1 New"}])
        self.assertEqual(client.diagnostics(where), [(1, "New")])
        client.edit("Close", where)
        (root / "b.one").write_text("Text")
        client.open(root / "b.one")
        self.assertTrue(self.until(lambda: self.got("textDocument/didClose")))


class Messages(RouterTest):
    def test_answers_are_not_mixed_up(self):
        roots = [self.checkout(f"repo{one}", one=f"Text {one}", two=f"Other {one}") for one in range(3)]
        client = self.router(asks=[["workspace/configuration", {"items": []}]] * 5)
        asked = {}
        for _ in range(5):
            for one, root in enumerate(roots):
                for ending, method, text in (("one", "textDocument/references", "Text"), ("two", HOVER, "Other")):
                    # Numbers that the router and the servers use too, and the same ones as text.
                    number = len(asked) // 2 + 1
                    number = number if len(asked) % 2 else str(number)
                    client.ask(method, {"textDocument": {"uri": uri(root / f"a.{ending}")}}, number)
                    asked[number] = f"{text} {one}"
        self.assertEqual({number: client.answer(number)["result"]["text"] for number in asked}, asked)
        self.assertEqual([one for one in client.got if "id" in one], [])

    def test_what_a_server_asks_is_answered(self):
        root = self.checkout(one="Text")
        sections = [{"section": "one.two"}, {"section": "one.two.three"}, {"section": "none.such"}, {}]
        asks = [
            ["workspace/configuration", {"items": sections}],
            ["workspace/workspaceFolders", None],
            ["window/workDoneProgress/create", {"token": 1}],
            ["one/unknown", {}],
        ]
        client = self.router(offers=["hoverProvider"], asks=asks)
        client.about(root / "a.one")
        self.assertTrue(self.until(lambda: len(self.replies()) == len(asks)))
        replies = self.replies()
        settings = {"one": {"two": {"three": 3}}}
        self.assertEqual(replies[1]["result"], [{"three": 3}, 3, None, settings])
        self.assertEqual(replies[2]["result"], [{"uri": uri(root), "name": "repo"}])
        self.assertEqual([replies[one]["result"] for one in (3, 4)], [None] * 2)
        self.assertEqual(self.got("workspace/didChangeConfiguration"), [{"settings": settings}])
        self.assertEqual([one for one in client.got if "id" in one and "method" in one], [])

    def replies(self):
        return {one["id"]: one for one in self.servers()[0] if "id" in one and "method" not in one}

    def test_what_a_server_does_not_offer(self):
        root = self.checkout(one="Text")
        client = self.router(offers=["hoverProvider"])
        self.assertIn(
            "The One server does not offer textDocument/definition",
            client.about(root / "a.one", "textDocument/definition")["error"]["message"],
        )
        self.assertIn("could not handle", client.answer(client.ask(HOVER, {}))["error"]["message"])
        self.assertIn("does not hand on", client.about(root / "a.one", "textDocument/rename")["error"]["message"])

    def test_errors_come_first_and_hints_not_at_all(self):
        root = self.checkout(one="D4 Hint\nD2 Warning\nD1 Error\nD3 Information\nD2 Second\nD1 Another")
        client = self.router()
        client.open(root / "a.one")
        self.assertEqual(
            client.diagnostics(uri(root / "a.one")), [(1, "Error"), (1, "Another"), (2, "Warning"), (2, "Second")]
        )

    def test_diagnostics_for_other_files(self):
        root, inner = self.checkout(one="Text"), self.checkout("repo/.claude/worktrees/tree", one="Text")
        client = self.router(also=[uri(inner / "a.one"), uri(root / "b.one")])
        client.open(root / "a.one")
        self.assertEqual(client.diagnostics(uri(root / "b.one")), [(1, "Also")])
        self.assertIsNone(client.diagnostics(uri(inner / "a.one"), 0.3))

    def test_a_message_without_sense_ends_nothing(self):
        root = self.checkout(one="NONSENSE")
        client = self.router()
        client.open(root / "a.one")
        client.send({"method": "textDocument/didOpen", "params": {"textDocument": {"uri": "file://[x/a.one"}}})
        client.send({"method": "textDocument/didOpen", "params": None})
        first = client.about(root / "a.one")["result"]["pid"]
        time.sleep(0.2)
        self.assertEqual(client.about(root / "a.one")["result"]["pid"], first)

    def test_a_file_is_opened_before_it_is_saved(self):
        root = self.checkout(one="Text")
        client = self.router()
        client.about(root / "a.one")
        (root / "a.one").write_text("New")
        client.edit("Save", uri(root / "a.one"))
        self.assertTrue(self.until(lambda: self.got("textDocument/didSave")))
        told = [one["method"] for one in self.servers()[0] if "textDocument/did" in one.get("method", "")]
        self.assertEqual([one.rpartition("/did")[2] for one in told], ["Open", "Change", "Save"])

    def test_one_bad_server_does_not_stop_the_others(self):
        good = self.checkout("good", one="Good")
        client = self.router(limits={"answer": 3, "most": 9})
        for word in ("FLOOD", "HANG", "GARBAGE", "BROKEN"):
            bad = self.checkout(word, one=word)
            client.open(bad / "a.one")
            if word == "HANG":  # More than a pipe holds, to a server that does not read
                for size in range(3):
                    (bad / "a.one").write_text("x" * (1_000_000 + size))
                    client.edit("Change", uri(bad / "a.one"))
            begun = time.monotonic()
            self.assertEqual(client.about(good / "a.one")["result"]["text"], "Good", word)
            self.assertLess(time.monotonic() - begun, 2, word)
        self.assertTrue(client.end())
        self.assertEqual(self.left(), [])


class Failures(RouterTest):
    def test_a_missing_program_is_said_once(self):
        root = self.checkout(gone="Text")
        (root / "b.gone").write_text("Text")
        client, where = self.router(), uri(root / "a.gone")
        words = "No language server for Gone on this host. To get them all: " + servers.INSTALL
        client.open(root / "a.gone")
        client.edit("Save", where)
        self.assertEqual(client.diagnostics(where), [(2, words)])
        client.edit("Change", where)
        client.open(root / "b.gone")
        self.assertEqual(client.about(root / "a.gone")["error"]["message"], words)
        self.assertIsNone(client.wait(lambda one: one.get("method") == PUBLISHED, 0.3))
        (self.folder / "there").touch()
        self.assertEqual(client.about(root / "a.gone")["result"]["text"], "Text")

    def test_a_server_that_ends_by_itself(self):
        root = self.checkout(one="Text")
        client, where = self.router(), uri(root / "a.one")
        client.open(root / "a.one")
        number = client.ask("textDocument/implementation", {"textDocument": {"uri": where}})
        self.assertTrue(self.until(lambda: self.servers() and self.got("textDocument/implementation")))
        answer: Any = None
        for turn in range(1, 4):
            (root / "a.one").write_text("CRASH")
            client.edit("Save", where)
            if turn == 1:
                self.assertIn("its server ended", client.answer(number, 3)["error"]["message"])
            self.assertTrue(self.until(lambda: len(self.servers()) == turn and not self.left()))
            time.sleep(0.2)
            (root / "a.one").write_text("Text")
            answer = client.about(root / "a.one")
            if turn < 3:
                self.assertEqual(answer["result"]["text"], "Text")
        self.assertIn("ended by itself 3 times", answer["error"]["message"])
        client.got.clear()
        client.edit("Change", where)
        self.assertIn("ended by itself 3 times", client.diagnostics(where)[0][1])
        client.edit("Change", where)
        self.assertIsNone(client.diagnostics(where, 0.3))
        self.assertEqual(len(self.servers()), 3)

    def test_a_server_that_is_not_used_is_stopped_and_comes_back(self):
        root = self.checkout(one="Text", two="Text")
        (root / "b.one").write_text("Second")
        client = self.router(limits={"idle": 1}, child=True)
        client.open(root / "a.one")
        client.open(root / "b.one")
        first = client.about(root / "a.one")["result"]["pid"]
        self.assertTrue(self.until(lambda: not self.left()))
        self.assertEqual(len(self.got("shutdown")), 1)
        answer = client.about(root / "a.one")["result"]
        self.assertNotEqual(answer["pid"], first)
        self.assertEqual(
            {one["textDocument"]["text"] for one in self.got("textDocument/didOpen", 1)}, {"Text", "Second"}
        )

    def test_a_server_at_a_question_is_not_idle(self):
        root = self.checkout(one="Text")
        client = self.router(limits={"idle": 0.5, "answer": 2})
        self.assertIn("slow to answer", client.about(root / "a.one", "textDocument/implementation")["error"]["message"])


class Ends(RouterTest):
    def begin(self, **orders):
        roots = [self.checkout(name, one="Text") for name in ("first", "second")]
        client = self.router(child=True, **orders)
        for root in roots:
            client.about(root / "a.one")
        self.assertEqual(len(self.left()), 4)
        return client

    def test_the_client_closes_the_stream(self):
        client = self.begin()
        self.assertTrue(client.end())
        self.assertEqual(self.left(), [])
        self.assertEqual([len(self.got("exit", one)) for one in range(2)], [1, 1])

    def test_servers_that_do_not_want_to_end(self):
        client = self.begin(stubborn=True)
        self.assertTrue(client.end())
        self.assertEqual(self.left(), [])

    def test_a_dead_client_with_more_in_the_pipe(self):
        root = self.checkout(one="Text")
        self.router(child=True, stubborn=True).end()  # For its table and environment
        hover = {"id": 2, "method": HOVER, "params": {"textDocument": {"uri": uri(root / "a.one")}}}
        code = f"""import json, subprocess
router = subprocess.Popen({[sys.executable, str(HERE / "router.py")]!r}, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
def send(message):
    body = json.dumps(message).encode()
    router.stdin.write(b"Content-Length: %d\\r\\n\\r\\n" % len(body) + body)
    router.stdin.flush()
send({{"id": 1, "method": "initialize"}})
send({hover!r})
got = b""
while b'"id": 2' not in got:
    got += router.stdout.read1()
for number in range(3, 1000):  # More answers than the pipe holds, so that one is still to be written when this ends
    send({{"id": number, "method": "none"}})
"""
        subprocess.run([sys.executable, "-c", code], env=self.environment, check=True)
        self.assertEqual(len(self.servers()), 1)
        self.assertTrue(self.until(lambda: not self.left(), 10))

    def test_a_question_that_comes_with_the_end(self):
        client = self.begin()
        late = self.checkout("late", one="Text")
        client.process.send_signal(signal.SIGSTOP)
        client.ask(HOVER, {"textDocument": {"uri": uri(late / "a.one")}})
        client.input.close()
        client.process.send_signal(signal.SIGCONT)
        client.process.wait(WAIT)
        client.end()
        self.assertEqual((self.left(), len(self.servers())), ([], 2))

    def test_the_client_says_goodbye(self):
        client = self.begin()
        self.assertIsNone(client.answer(client.ask("shutdown"))["result"])
        self.assertEqual(self.left(), [])
        self.assertIn("is ending", client.about(self.folder / "first" / "a.one")["error"]["message"])
        client.send({"method": "exit"})
        self.assertEqual(client.process.wait(WAIT), 0)
        client.end()

    def test_a_signal(self):
        """It goes to uv, which stands between Claude Code and the router."""
        client = self.begin(command=["uv", "run", "--quiet", "--script", str(HERE / "router.py")], stubborn=True)
        client.process.send_signal(signal.SIGTERM)
        client.process.wait(WAIT)
        self.assertEqual((self.left(), len(self.servers())), ([], 2))
        client.end()

    def test_the_client_is_killed(self):
        """The router's parent is killed, with uv between them, as Claude Code starts it."""
        root = self.checkout(one="Text")
        self.router(initialize=False, child=True).end()  # For its table and environment
        held = subprocess.Popen(
            [
                sys.executable,
                "-c",
                (
                    "import subprocess, sys, time\n"
                    f"p = subprocess.Popen({['uv', 'run', '--quiet', '--script', str(HERE / 'router.py')]!r}, "
                    "stdin=subprocess.PIPE, stdout=subprocess.DEVNULL)\n"
                    "p.stdin.write(sys.stdin.buffer.read())\np.stdin.flush()\ntime.sleep(60)"
                ),
            ],
            env=self.environment,
            stdin=subprocess.PIPE,
        )
        assert held.stdin
        with held:
            for message in (
                {"id": 1, "method": "initialize", "params": {}},
                {"id": 2, "method": HOVER, "params": {"textDocument": {"uri": uri(root / "a.one")}}},
            ):
                body = json.dumps(message).encode()
                held.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
            held.stdin.close()
            started = self.until(lambda: self.servers() and self.got(HOVER))
            held.kill()
        self.assertTrue(started)
        self.assertTrue(self.until(lambda: not self.left()))


class Hooks(RouterTest):
    """The router and hook.py meet in a folder named for the process that started both, here this one."""

    def hook(self, path=None, agent: str | None = "a1", event="PostToolUse", **more):
        about = {"hook_event_name": event, "agent_id": agent, "tool_input": {"file_path": str(path)}, **more}
        ran = subprocess.run(
            [sys.executable, str(HERE / "hook.py")],
            input=json.dumps(about),
            env=self.environment,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual((ran.returncode, ran.stderr), (0, ""))
        said = json.loads(ran.stdout or "null")
        return said and (said["reason"] if event == "SubagentStop" else said["hookSpecificOutput"]["additionalContext"])

    def edit(self, client, path, text):
        path.write_text(text)
        client.open(path)
        client.edit("Save", uri(path))

    def reported(self, words):
        report = FOLDER / "report.json"
        return self.until(lambda: report.exists() and words in report.read_text())

    def test_an_edit_shows_what_has_come_since_the_last_one(self):
        root, other = self.checkout(one="Text"), self.checkout("other", one="Text")
        client = self.router()
        self.assertIsNone(self.hook(root / "a.one"))
        self.edit(client, root / "a.one", "Text\nD1 First")
        self.edit(client, other / "a.one", "D1 Elsewhere")
        self.assertTrue(self.reported("First") and self.reported("Elsewhere"))
        (root / "b.one").write_text("Text")
        self.assertIsNone(self.hook(root / "b.one", agent=None))
        said = self.hook(root / "b.one")
        self.assertIn(f"{root / 'a.one'}:2: Error: First (One)", said)
        self.assertNotIn("Elsewhere", said)
        self.assertIsNone(self.hook(root / "b.one"))
        self.assertIn("First", self.hook(root / "b.one", agent="a2"))

    def test_the_end_waits_for_what_is_under_way_and_says_what_stands(self):
        root = self.checkout(one="Text")
        client = self.router(slow=2)
        self.hook(root / "a.one")
        self.edit(client, root / "a.one", "D1 Early")
        self.assertTrue(self.reported("Early"))
        self.assertIn("Early", self.hook(root / "a.one"))
        self.assertIn("Late", self.hook(event="SubagentStop"))
        self.assertIn("Late", self.hook(event="SubagentStop"))
        self.assertIsNone(self.hook(event="SubagentStop", stop_hook_active=True))
        self.assertIsNone(self.hook(event="SubagentStop", agent="has-edited-nothing"))

    def test_the_end_waits_for_a_server_that_has_not_reported(self):
        root = self.checkout(one="Text")
        client = self.router(late=1.5)
        client.about(root / "a.one")
        self.edit(client, root / "a.one", "D1 Bad")
        self.assertTrue(self.until(lambda: self.got("textDocument/didChange")))  # The router has heard of the edit
        self.hook(root / "a.one")
        self.assertIn("Bad", self.hook(event="SubagentStop"))

    def test_edits_made_at_once_are_all_remembered(self):
        root = self.checkout(one="Text")
        client = self.router()
        paths = [root / f"{one}.one" for one in range(8)]
        for path in paths:
            self.edit(client, path, "D1 Bad")
        self.assertTrue(self.until(lambda: self.reported("7.one")))
        with concurrent.futures.ThreadPoolExecutor(8) as many:
            list(many.map(self.hook, paths))
        said = self.hook(event="SubagentStop")
        self.assertEqual([path.name for path in paths if str(path) not in said], [])

    def test_an_edit_told_before_the_router_has_started_is_remembered(self):
        root = self.checkout(one="Text")
        self.router().end()  # For its environment
        self.hook(root / "a.one")
        self.edit(self.router(), root / "a.one", "D1 Bad")
        self.assertTrue(self.reported("Bad"))
        self.assertIn("Bad", self.hook(event="SubagentStop"))

    def test_the_end_does_not_wait_for_ever(self):
        root = self.checkout(one="Text")
        client = self.router(slow=30)
        self.edit(client, root / "a.one", "Text")
        self.assertTrue(self.until(lambda: self.servers() and self.got("textDocument/didSave")))
        self.hook(root / "a.one")
        begun = time.monotonic()
        self.assertIsNone(self.hook(event="SubagentStop"))
        self.assertTrue(9 < time.monotonic() - begun < 13)

    def test_other_checkouts_are_left_out_and_not_waited_for(self):
        root = self.checkout(one="Text")
        trees = [self.checkout(f"repo/.claude/worktrees/{name}", one="Text") for name in ("mine", "other")]
        client = self.router(limits={"most": 9}, status=True, load=str(self.folder / "load"))
        (self.folder / "load").write_text("")
        for one, words in ((root, "In main"), (trees[1], "In other"), (trees[0], "In mine")):
            self.edit(client, one / "a.one", f"D1 {words}")
            self.assertTrue(self.reported(words))
        self.assertEqual(self.hook(trees[0] / "a.one").count("Error"), 1)
        (self.folder / "load").unlink()
        self.edit(client, self.checkout("loading", one="Text") / "a.one", "Text")
        begun = time.monotonic()
        self.assertIn("In mine", self.hook(event="SubagentStop"))
        self.assertLess(time.monotonic() - begun, 4)

    def test_a_link_to_a_checkout(self):
        root = self.checkout(one="Text")
        (self.folder / "link").symlink_to(root)
        client = self.router()
        self.edit(client, self.folder / "link" / "a.one", "D1 Bad")
        self.assertTrue(self.reported("Bad"))
        self.assertIn("Bad", self.hook(self.folder / "link" / "a.one"))

    def test_many_mistakes_are_cut_short(self):
        root = self.checkout(one="Text")
        client = self.router()
        self.edit(client, root / "a.one", "D1 Bad\n" * 13)
        self.assertTrue(self.reported("Bad"))
        said = self.hook(root / "a.one")
        self.assertEqual((said.count("Bad"), "And 3 more." in said), (10, True))

    def committed(self, text):
        root = self.folder / "repo"
        root.mkdir()
        (root / "a.one").write_text(text)
        self.commit(root)
        return root, self.router()

    OLD = "On lines that you have not changed, so perhaps there before, or broken by an edit elsewhere:"

    def test_what_may_have_been_there_before_is_told_as_such_and_once(self):
        root, client = self.committed("D1 Old\nD1 Older\nText")
        self.edit(client, root / "a.one", "Text\nD1 Old\nD2 New\nD1 Older\nD1 Newer")
        self.assertTrue(self.reported("Newer"))
        new, _, old = self.hook(root / "a.one").partition(self.OLD)
        self.assertIn("a.one:3: Warning: New", new)
        self.assertEqual(
            [(new.count(word), old.count(word)) for word in ("Newer", "Old (", "Older")], [(1, 0), (0, 1), (0, 1)]
        )
        # Claude Code shows ten of a file, so the main session gets the new ones of a kind first.
        self.assertEqual([one[1] for one in client.diagnostics(uri(root / "a.one"))], ["Newer", "Old", "Older", "New"])
        self.edit(client, root / "a.one", "Text\n\nD1 Old\nD2 New\nD1 Older\nD1 Newer")
        self.assertTrue(self.reported("a.one") and self.reported("6: Error: Newer"))
        self.assertIsNone(self.hook(root / "a.one"))  # A line has moved, and nothing is new
        self.assertNotIn("Old", self.hook(event="SubagentStop"))

    def test_a_mistake_that_an_edit_makes_on_another_line_is_told(self):
        """The line itself is as the last commit has it. The stand-in reports on USE while no line is DEF."""
        root, client = self.committed("DEF\nUSE")
        self.edit(client, root / "a.one", "USE")
        self.assertTrue(self.reported("Not defined"))
        self.assertIn(
            f"{self.OLD}\n{root / 'a.one'}:1: Error: Not defined", self.hook(event="PostToolUse", path=root / "a.one")
        )

    def test_a_mistake_mended_by_a_shell_command_goes(self):
        root = self.checkout(one="Text")
        client = self.router()
        self.edit(client, root / "a.one", "D1 Bad")
        self.assertTrue(self.reported("Bad"))
        self.hook(root / "a.one")
        (root / "a.one").write_text("Text")
        self.assertIsNone(self.hook(event="SubagentStop"))

    def test_no_router_or_a_broken_report(self):
        root = self.checkout(one="Text")
        self.router().end()
        self.assertFalse(FOLDER.exists())
        self.assertIsNone(self.hook(root / "a.one"))
        FOLDER.mkdir(parents=True, exist_ok=True)
        (FOLDER / "report.json").write_text("{")
        self.assertIsNone(self.hook(root / "a.one"))
        self.assertIsNone(self.hook(event="SubagentStop"))
        shutil.rmtree(FOLDER)


@unittest.skipUnless(all(not one.missing(HERE) for one in servers.LANGUAGES), "Not every language server is here")
class Real(RouterTest):
    """The real servers' first answers, and those right after files have changed on disk."""

    def answers(self, first, files, line, column, method="textDocument/references"):
        root = self.folder / "repo"
        root.mkdir()
        for name, text in files.items():
            (root / name).write_text(text)
        self.commit(root)
        environment = {name: value for name, value in os.environ.items() if name != "AGENTSPACE_LSP_TABLE"}
        client = Client([sys.executable, str(HERE / "router.py")], environment)
        self.clients.append(client)
        client.answer(client.ask("initialize", {}))
        more = {"position": {"line": line, "character": column}, "context": {"includeDeclaration": True}}

        def ask():
            return len(client.about(root / first, method, **more)["result"] or [])

        yield ask()
        for name, text in files.items():
            (root / f"new-{name}").write_text(text)
        yield ask()
        for name in files:
            (root / f"new-{name}").unlink()
        yield ask()

    def test_python(self):
        files = {"a.py": "def one():\n    return 1\n", "b.py": "import a\na.one()\n"}
        self.assertEqual(list(self.answers("a.py", files, 0, 4)), [2, 3, 2])

    def test_shell(self):
        self.assertEqual(
            list(self.answers("a.sh", {"a.sh": "one() {\n  :\n}\n", "b.sh": ". ./a.sh\none\n"}, 0, 1)), [2, 4, 2]
        )

    def test_powershell(self):
        self.assertEqual(
            list(self.answers("a.ps1", {"a.ps1": "function Get-One {\n  1\n}\n", "b.ps1": "Get-One\n"}, 0, 11)),
            [2, 4, 2],
        )

    def test_toml(self):
        self.assertEqual(
            list(self.answers("a.toml", {"a.toml": "[one]\ntwo = 1\n"}, 0, 0, "textDocument/documentSymbol")), [1, 1, 1]
        )

    def test_rust_tells_of_each_crate_until_it_is_mended(self):
        """`second` is wrong by itself, and an edit of `first` breaks `third`. Only cargo tells of either."""
        root = self.folder / "repo"
        texts = {
            "first": "pub fn one() {}\n",
            "second": "pub fn two() {\n    let a = String::new();\n    drop(a);\n    drop(a);\n}\n",
            "third": "pub fn three() {\n    first::one();\n}\n",
        }
        paths = {name: root / name / "src/lib.rs" for name in texts}
        for name, text in texts.items():
            paths[name].parent.mkdir(parents=True)
            paths[name].write_text(text)
            needs = 'first = { path = "../first" }\n' if name == "third" else ""
            (root / name / "Cargo.toml").write_text(
                f'[package]\nname = "{name}"\nedition = "2024"\n\n[dependencies]\n{needs}'
            )
        (root / "Cargo.toml").write_text('[workspace]\nresolver = "3"\nmembers = ["first", "second", "third"]\n')
        shutil.copy(HERE.parents[2] / "rust-toolchain.toml", root)  # Its server is in no other toolchain
        self.commit(root)
        environment = {name: value for name, value in os.environ.items() if name != "AGENTSPACE_LSP_TABLE"}
        client = Client([sys.executable, str(HERE / "router.py")], environment)
        self.clients.append(client)
        client.answer(client.ask("initialize", {}))
        said: dict[str, list[str]] = {}

        def told(name, words):
            """Whether the last word on a crate comes to hold these, or with None comes to be nothing."""
            until = time.monotonic() + 3 * WAIT
            while time.monotonic() < until:
                if name in said and (any(words in one for one in said[name]) if words else not said[name]):
                    return True
                if (found := client.wait(lambda one: one.get("method") == PUBLISHED, 1)) is not None:
                    crate = pathlib.Path(found["params"]["uri"]).parts[-3]
                    said[crate] = [one["message"] for one in found["params"]["diagnostics"]]
            return False

        client.open(paths["second"])
        self.assertTrue(told("second", "moved value"), said)
        paths["first"].write_text("pub fn another() {}\n")
        client.open(paths["first"])
        self.assertTrue(told("third", "cannot find function `one`"), said)
        self.assertIn("moved value", " ".join(said["second"]))
        paths["first"].write_text(texts["first"])
        client.edit("Change", uri(paths["first"]), contentChanges=[{"text": texts["first"]}])
        self.assertTrue(told("third", None), said)
        self.assertIn("moved value", " ".join(said["second"]))


class Table(unittest.TestCase):
    def test_the_plugin_names_the_languages_of_the_table(self):
        plugin = json.loads((HERE / ".lsp.json").read_text())["agentspace"]
        languages = {ending: one.id for one in servers.LANGUAGES for ending in one.extensions}
        self.assertEqual(plugin["extensionToLanguage"], languages)
        self.assertGreater(plugin["requestTimeout"], servers.LIMITS["answer"] * 1000)


if __name__ == "__main__":
    unittest.main()
