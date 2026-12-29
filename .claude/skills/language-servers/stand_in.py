"""A small language server for test_router.py, in place of a real one. It is told what to do by a JSON argument.

RFC 2119 keywords; the capitals are load-bearing.

- `journal`: the folder where it writes each message that it gets, and its process ID and start time.
- `offers`: its capabilities. `status`: it says by itself when it has loaded, once the file `load` exists.
- `child`: it starts a child in a process group of its own. `stubborn`: neither ends by itself.
- `asks`: it asks its client for things, under numbers that the router uses too.
- `also`: URIs of files that it gives a diagnostic for beside each file that is opened or changed.
- `answers`: what it answers, by method. Without one, an answer to a request holds its root, its process ID and its
  text of the file.
- `refuses`: it refuses `initialize`. `says`: what it logs once the file `load` exists.
- `late`: seconds that it takes to report on a file, and until then it knows nothing of it.
- `forgets`: with `late`, it reports only on the file that it was told of last.
- `slow`: seconds from a save until it gives a diagnostic for it, for which it says that it is at work.
- A word in a file's text makes it do something: CRASH, HANG, FLOOD, GARBAGE, BROKEN, NONSENSE, RELOAD, and
  "D<severity> <words>" on a line gives a diagnostic there. USE is a mistake while there is no DEF.

It MUST end by itself after LIFE seconds, so that a router that leaves it behind in a test leaves nothing for long.
"""

import json
import os
import pathlib
import signal
import subprocess
import sys
import threading
import time
import urllib.parse

LIFE = 60


def start_time(pid):
    """What tells a process from a later one with the same number, or None once it has ended."""
    try:
        fields = pathlib.Path(f"/proc/{pid}/stat").read_bytes().rpartition(b")")[2].split()
    except OSError:
        return None
    return None if fields[0] in (b"Z", b"X") else int(fields[19])


def main(orders):
    output, lock = sys.stdout.buffer, threading.Lock()
    journal = open(pathlib.Path(orders["journal"]) / f"{os.getpid()}.jsonl", "a", encoding="utf-8")
    texts, root, held = {}, None, []

    def note(entry):
        journal.write(json.dumps(entry) + "\n")
        journal.flush()

    def send(message):
        body = json.dumps({"jsonrpc": "2.0", **message}).encode()
        with lock:
            output.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
            output.flush()

    def later(seconds, message):
        timer = threading.Timer(seconds, send, [message])
        timer.daemon = True
        timer.start()

    def load():
        send({"method": "experimental/serverStatus", "params": {"quiescent": False, "health": "ok"}})
        while not os.path.exists(orders["load"]):
            time.sleep(0.02)
        problem = pathlib.Path(orders["load"]).read_text(encoding="utf-8")
        send(
            {
                "method": "experimental/serverStatus",
                "params": {"quiescent": True, "health": "error" if problem else "ok", "message": problem},
            }
        )

    def say():
        while not os.path.exists(orders["load"]):
            time.sleep(0.02)
        send({"method": "window/logMessage", "params": {"type": 3, "message": orders["says"]}})

    def look(uri):
        """Does what the text of a file says."""
        text = texts[uri]
        found = [
            {
                "range": {"start": {"line": line, "character": 0}, "end": {"line": line, "character": 1}},
                "severity": int(words[1]),
                "message": words[3:],
            }
            for line, words in enumerate(text.splitlines())
            if words[:1] == "D" and words[1:2].isdigit()
        ]
        found += [
            {"range": {"start": {"line": line, "character": 0}}, "severity": 1, "message": "Not defined"}
            for line, words in enumerate(text.splitlines())
            if words == "USE" and "DEF" not in text
        ]
        path = urllib.parse.unquote(urllib.parse.urlsplit(uri).path)
        # A server may spell a file's URI in its own way.
        send(
            {
                "method": "textDocument/publishDiagnostics",
                "params": {"uri": pathlib.Path(path).as_uri(), "diagnostics": found},
            }
        )
        for other in orders.get("also", []):
            send(
                {
                    "method": "textDocument/publishDiagnostics",
                    "params": {
                        "uri": other,
                        "diagnostics": [
                            {"range": {"start": {"line": 0, "character": 0}}, "severity": 1, "message": "Also"}
                        ],
                    },
                }
            )
        if "RELOAD" in text and not orders.get("reloaded"):
            orders["reloaded"] = True
            for loaded in (False, True):
                send({"method": "experimental/serverStatus", "params": {"quiescent": loaded, "health": "ok"}})
        if "CRASH" in text:
            os._exit(3)
        if "HANG" in text:
            time.sleep(LIFE)
        if "BROKEN" in text:
            output.write(b"Content-Length: many\r\n\r\n")
            output.flush()
        if "NONSENSE" in text:
            send({"method": "$/progress", "params": {"token": 1}})
            send({"method": "textDocument/publishDiagnostics", "params": {"uri": 7}})
        if "GARBAGE" in text:
            output.write(b"Loading ...\r\n\r\nContent-Length: 3\r\n\r\n{{{")
            output.flush()
            send({"method": "textDocument/publishDiagnostics", "params": {"uri": 7}})
            send({"id": [], "result": None})
            send({"id": 99999, "result": None})
        if "FLOOD" in text:

            def flood():
                while True:
                    send({"method": "window/logMessage", "params": {"message": "x" * 1000}})
                    send({"method": "textDocument/publishDiagnostics", "params": {"uri": uri, "diagnostics": []}})

            threading.Thread(target=flood, daemon=True).start()

    note(
        {
            "pid": os.getpid(),
            "start": start_time(os.getpid()),
            "folder": os.getcwd(),
            "variable": os.environ.get("STAND_IN"),
        }
    )
    threading.Timer(LIFE, os._exit, [4]).start()
    if orders.get("stubborn"):
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
    if orders.get("child"):
        child = subprocess.Popen(
            [sys.executable, "-c", f"import time; time.sleep({LIFE})"],
            process_group=0,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
        )
        note({"pid": child.pid, "start": start_time(child.pid)})
    while True:
        length = 0
        while (line := sys.stdin.buffer.readline()).strip():
            length = int(line.split(b":")[1])
        if not line:
            break
        message = json.loads(sys.stdin.buffer.read(length))
        note(message)
        method, params, number = message.get("method"), message.get("params") or {}, message.get("id")
        if method == "initialize" and orders.get("refuses"):
            send({"id": number, "error": {"code": -32603, "message": "Not here"}})
        elif method == "initialize":
            root = params["rootUri"]
            send({"id": number, "result": {"capabilities": {name: {} for name in orders["offers"]}}})
        elif method == "initialized":
            if orders.get("status"):
                threading.Thread(target=load, daemon=True).start()
            if orders.get("says"):
                threading.Thread(target=say, daemon=True).start()
            if orders.get("asks"):
                for one, asked in enumerate(orders["asks"], 1):
                    send({"id": one, "method": asked[0], "params": asked[1]})
        elif method in ("textDocument/didOpen", "textDocument/didChange"):
            uri = params["textDocument"]["uri"]
            text = (params["textDocument"] if method.endswith("Open") else params["contentChanges"][0])["text"]

            orders["newest"] = (uri, text)

            def learn(uri=uri, text=text):
                if orders.get("forgets") and orders["newest"] != (uri, text):
                    return
                texts[uri] = text
                look(uri)

            if orders.get("late"):
                threading.Timer(orders["late"], learn).start()
            else:
                learn()
        elif method == "textDocument/didSave" and orders.get("slow"):
            send({"method": "$/progress", "params": {"token": 1, "value": {"kind": "begin"}}})
            late = {"range": {"start": {"line": 0, "character": 0}}, "severity": 1, "message": "Late"}
            later(
                orders["slow"],
                {
                    "method": "textDocument/publishDiagnostics",
                    "params": {"uri": params["textDocument"]["uri"], "diagnostics": [late]},
                },
            )
            later(orders["slow"] + 0.1, {"method": "$/progress", "params": {"token": 1, "value": {"kind": "end"}}})
        elif method == "textDocument/didClose":
            texts.pop(params["textDocument"]["uri"], None)
        elif method == "$/cancelRequest":
            held = [one for one in held if one != params["id"]]
            send({"id": params["id"], "error": {"code": -32800, "message": "Cancelled by the server"}})
        elif method == "shutdown":
            if not orders.get("stubborn"):
                send({"id": number, "result": None})
        elif method == "exit":
            if not orders.get("stubborn"):
                break
        elif number is not None and method:
            uri = (params.get("textDocument") or params.get("item") or {}).get("uri")
            answer = {"root": root, "pid": os.getpid(), "uri": uri, "text": texts.get(uri)}
            if method == "textDocument/implementation":
                held.append(number)  # Never answered, unless it is cancelled
            elif method == "textDocument/references":
                later(0.3, {"id": number, "result": answer})
            else:
                send({"id": number, "result": orders.get("answers", {}).get(method, answer)})
    if orders.get("stubborn"):
        time.sleep(LIFE)
    os._exit(0)


if __name__ == "__main__":
    main(json.loads(sys.argv[1]))
