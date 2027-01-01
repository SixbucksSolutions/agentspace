# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Exercise both host clients as processes, against D262 P2's laptop end (#0732).

RFC 2119 keywords. The stand-in MUST bind only a private loopback port. No command
is run for the words in a request. The Windows suite also runs the PowerShell
program on Windows, where standard streams and process arguments differ.
"""

import concurrent.futures
import contextlib
import json
import os
import random
import select
import shutil
import socket
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

BOX = Path(__file__).resolve().parents[1]
MAX = 65536
NO_ANSWER = (
    b"agentspace: The laptop does not answer. Nothing was done. "
    b"It may be asleep, or have no connection to this host yet: try again in a minute.\n"
)
LOST = b"agentspace: The connection to the laptop was lost before the answer was whole. "
CHECK_LEASES = LOST + b'What you asked for may have been done: run "agentspace lease list --all" first.\n'
CHECK_COMMAND = LOST + b"The command may have run, or may still run.\n"
SSH = ["ssh", "builder", "cat"]
LIST = ["lease", "list"]


def frame(kind: bytes, data: bytes = b"") -> bytes:
    return kind + len(data).to_bytes(4, "big") + data


def end(code: int) -> bytes:
    return frame(b"x", code.to_bytes(4, "big"))


def read(sock: socket.socket, size: int) -> bytes:
    data = bytearray()
    while len(data) < size:
        piece = sock.recv(size - len(data))
        if not piece:
            raise AssertionError("Client closed the connection inside a frame")
        data.extend(piece)
    return bytes(data)


def read_frame(sock: socket.socket) -> tuple[bytes, bytes]:
    header = read(sock, 5)
    size = int.from_bytes(header[1:], "big")
    if size > MAX:
        raise AssertionError("Client sent a frame larger than 64 KiB")
    return header[:1], read(sock, size)


def ready(sock: socket.socket) -> bool:
    return bool(select.select([sock], [], [], 0.05)[0])


class Installation(unittest.TestCase):
    def test_linux_installs_executable_atomically(self):
        system = BOX / "system"
        lines = (system / "install.sh").read_text(encoding="utf-8").splitlines()
        self.assertIn("put_file 0755 agentspace /usr/local/bin/agentspace", [" ".join(line.split()) for line in lines])
        self.assertTrue(os.access(system / "agentspace", os.X_OK))


class LinuxClient(unittest.TestCase):
    program = ["/usr/bin/python3", "-I", str(BOX / "system" / "agentspace")]

    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))

    @contextlib.contextmanager
    def client(self, words, code=0, out=b"", err=b"", data=None, listen=True, port=None, closed=False, redirect=False):
        """Drain both pipes while the stand-in is active. None holds stdin open and idle."""
        with contextlib.ExitStack() as resources:
            server = resources.enter_context(socket.socket())
            server.bind(("127.0.0.1", 0))
            if listen:
                server.listen()
            server.settimeout(15)
            env = {
                "PATH": "/usr/bin:/bin",
                "HOME": str(self.home),
                "USERPROFILE": str(self.home),
                "AWS_CONFIG_FILE": str(self.home / "config"),
                "AWS_SHARED_CREDENTIALS_FILE": str(self.home / "credentials"),
                "AWS_EC2_METADATA_DISABLED": "true",
                "AGENTSPACE_STATE_DIR": str(self.home / "state"),
                "AGENTSPACE_SSH_DIR": str(self.home / "ssh"),
                "AGENTSPACE_LINE_PORT": str(server.getsockname()[1] if port is None else port),
                "LC_ALL": "C.UTF-8",
                "POWERSHELL_TELEMETRY_OPTOUT": "1",
            }
            stdin = subprocess.PIPE
            if data is None:
                stdin, writer = os.pipe()
                resources.callback(os.close, stdin)
                resources.callback(os.close, writer)
            destination = subprocess.PIPE
            error_stream = subprocess.PIPE
            if redirect:
                destination = resources.enter_context((self.home / "out").open("ab"))
                error_stream = resources.enter_context((self.home / "err").open("wb"))
            if closed:
                reader, destination = os.pipe()
                os.close(reader)
                resources.callback(os.close, destination)
            child = resources.enter_context(
                subprocess.Popen(
                    self.program + words,
                    cwd=self.home,
                    env=env,
                    stdin=stdin,
                    stdout=destination,
                    stderr=error_stream,
                )
            )
            pool = resources.enter_context(concurrent.futures.ThreadPoolExecutor(1))
            done = pool.submit(child.communicate, data)
            try:
                yield server
                stdout, stderr = done.result(timeout=15)
            finally:
                if child.poll() is None:
                    child.kill()  # Only the unreaped child that this test started.
            self.assertEqual(child.returncode, code)
            if redirect:
                stdout = (self.home / "out").read_bytes()
                stderr = (self.home / "err").read_bytes()
            self.assertTrue(stdout == (None if closed else out), "Wrong stdout bytes")
            self.assertTrue(stderr == err, "Wrong stderr bytes")
            if listen:
                self.assertFalse(ready(server), "Unexpected connection or retry")

    @contextlib.contextmanager
    def request(self, words, *, expected=None, **options):
        with self.client(words, **options) as server, server.accept()[0] as sock:
            sock.settimeout(15)
            line = bytearray()
            while b"\n" not in line:
                part = sock.recv(MAX + 1)
                self.assertTrue(part, "Missing or incomplete request")
                line.extend(part)
                self.assertLessEqual(len(line), MAX)
            if expected is None:
                expected = {"args": words}
            wire = json.dumps({"v": 1, **expected}, separators=(",", ":"), ensure_ascii=False).encode()
            self.assertTrue(bytes(line) == wire + b"\n", "Wrong first line or input before permission")
            yield sock

    @contextlib.contextmanager
    def started(self, words=LIST, **options):
        with self.request(words, **options) as sock:
            sock.sendall(frame(b"k"))
            self.assertEqual(read_frame(sock), (b"i", b""))
            yield sock

    def take_input(self, sock, expected=b"", echo=False):
        offset = 0
        while True:
            kind, data = read_frame(sock)
            if kind == b"e":
                self.assertEqual(data, b"")
                break
            self.assertEqual(kind, b"i")
            self.assertTrue(data, "Only the initial i can be empty")
            self.assertTrue(expected[offset : offset + len(data)] == data, "Wrong input bytes")
            offset += len(data)
            if echo:
                sock.sendall(frame(b"o", data))
        self.assertEqual(offset, len(expected))
        self.assertFalse(ready(sock), "More frames or a half-close after e")

    def test_args_and_mixed_binary_replies(self):
        words = ["copy", "make", "café 🐈", "", '--p="a b"', "line\nnext", "$(echo a);|", "a\\b"]
        block = bytes(range(256)) * 256
        with self.request(words, code=213, out=block + b"\n", err=b"\xff\r\x00") as sock:
            self.assertFalse(ready(sock), "Input before the first answer")
            for byte in frame(b"k"):
                sock.sendall(bytes([byte]))
                time.sleep(0.01)
            self.assertEqual(read_frame(sock), (b"i", b""))
            self.take_input(sock)
            sock.sendall(frame(b"o", block) + frame(b"r", b"\xff\r") + frame(b"k"))
            sock.sendall(frame(b"o", b"\n") + frame(b"r", b"\x00") + end(213))

    def test_help_and_empty_arguments(self):
        for words in ([], ["ssh", "-h"], ["ssh", "--help"], ["guide"], ["--help"]):
            with self.subTest(words=words), self.started(words, data=b"Ignored") as sock:
                self.take_input(sock)
                sock.sendall(end(0))

    def test_ssh_command_is_literal(self):
        words = ["ssh", "builder", "-oExample=one", "two three", "--plan=missing", "$x|a", "尾"]
        expected = {"ssh": {"host": "builder", "command": "-oExample=one two three --plan=missing $x|a 尾"}}
        with self.started(words, expected=expected, data=b"\xff\x00\r\n", code=255) as sock:
            self.take_input(sock, b"\xff\x00\r\n")
            sock.sendall(end(255))

    def test_ssh_usage(self):
        for suffix in ([], ["builder"], ["builder", ""], ["builder", "   "]):
            with (
                self.subTest(suffix=suffix),
                self.client(["ssh", *suffix], code=2, err=b"Usage: agentspace ssh <hostname> <command>\n"),
            ):
                pass

    def test_plan_is_only_input(self):
        for form, name, content in (
            (["--plan", "a b"], "a b", bytes(range(256)) * 1024),
            (["--plan=--path"], "--path", b"{}"),
            (["--plan=-"], "-", b""),
        ):
            (self.home / name).write_bytes(content)
            expected = {"args": ["lease", "create", "--plan", "-", "--wait"]}
            with (
                self.subTest(name=name),
                self.started(["lease", "create", *form, "--wait"], expected=expected, data=b"Ignored") as sock,
            ):
                self.take_input(sock, content)
                sock.sendall(end(0))

    def test_bad_plan_never_connects(self):
        (self.home / "large").write_bytes(b"x" * 262145)
        (self.home / "small").write_bytes(b"{}")
        os.mkfifo(self.home / "fifo")
        for name in ("missing", "fifo", ".", "large"):
            message = (
                b"The plan file is larger than 262144 bytes."
                if name == "large"
                else b"The plan file could not be read."
            )
            with (
                self.subTest(name=name),
                self.client(["lease", "create", "--plan", name], code=2, err=b"agentspace: " + message + b"\n"),
            ):
                pass
        for form in (["--plan"], ["--plan="], ["--plan", "--wait"], ["--plan=small", "--plan", "small"]):
            with (
                self.subTest(form=form),
                self.client(["lease", "create", *form], code=2, err=b"agentspace: Give --plan once with a file.\n"),
            ):
                pass

    def test_request_bound_counts_utf8_and_lf(self):
        word = "é" * ((MAX - len(b'{"v":1,"args":[""]}\n')) // 2)
        with self.started([word]) as sock:
            self.take_input(sock)
            sock.sendall(end(0))
        with self.client([word + "x"], code=2, err=b"agentspace: The request is too large.\n"):
            pass

    def test_refused_connection(self):
        with self.client(LIST, code=69, err=NO_ANSWER, listen=False):
            pass

    def test_refusal_in_place_of_k(self):
        refusal = b"agentspace: The laptop cannot run this now. Nothing was done.\n"
        with self.request(LIST, code=69, err=refusal) as sock:
            sock.sendall(frame(b"r", refusal) + end(69))
            self.assertEqual(sock.recv(1), b"", "A refusal must not start a command")

    def test_nonzero_exit_never_wraps_to_success(self):
        with self.started(code=1) as sock:
            self.take_input(sock)
            sock.sendall(end(256))
        with self.request(LIST, code=1, err=b"failed") as sock:
            sock.sendall(frame(b"r", b"failed") + end(0xFFFFFFFF))

    def test_redirected_files_keep_their_offset(self):
        (self.home / "out").write_bytes(b"first")
        with self.started(redirect=True, out=b"firstac", err=b"bd") as sock:
            self.take_input(sock)
            sock.sendall(frame(b"o", b"a") + frame(b"r", b"b") + frame(b"o", b"c") + frame(b"r", b"d") + end(0))

    def test_local_reader_closed(self):
        with self.started(code=141, closed=True) as sock:
            self.take_input(sock)
            sock.sendall(frame(b"o", b"line"))
            self.assertEqual(sock.recv(1), b"")

    def test_refusal_split_across_frames(self):
        message = b"a" * MAX
        with self.request(LIST, code=3, out=b"b", err=message + b"c") as sock:
            sock.sendall(frame(b"r", message) + frame(b"o", b"b") + frame(b"r", b"c") + end(3))
            self.assertEqual(sock.recv(1), b"")

    def test_first_frame_incomplete_or_invalid(self):
        hello = frame(b"k")
        for bad in [hello[:n] for n in range(len(hello))] + [frame(b"k", b"x"), frame(b"?"), frame(b"o", b"x")]:
            with self.subTest(bad=bad), self.request(LIST, code=69, err=NO_ANSWER) as sock:
                sock.sendall(bad)

    def test_cut_inside_refusal_is_no_answer(self):
        refusal = frame(b"r", b"no") + end(3)
        for n in range(1, len(refusal)):
            with self.subTest(cut=n), self.request(LIST, code=69, err=NO_ANSWER) as sock:
                sock.sendall(refusal[:n])

    def test_cut_at_every_byte_after_go(self):
        output = frame(b"o", b"ab")
        error = frame(b"r", b"cd")
        reply = output + error + frame(b"k") + end(0)
        for n in range(len(reply)):
            out = b"ab" if n >= len(output) else b""
            err = b"cd" if n >= len(output + error) else b""
            with self.subTest(cut=n), self.started(code=75, out=out, err=err + CHECK_LEASES) as sock:
                self.take_input(sock)
                sock.sendall(reply[:n])

    def test_malformed_frame_after_go(self):
        for bad in (frame(b"?"), frame(b"k", b"x")[:5], frame(b"i"), frame(b"x", b"x")[:5], b"o\x00\x01\x00\x01"):
            with self.subTest(bad=bad), self.started(code=75, err=CHECK_LEASES) as sock:
                self.take_input(sock)
                sock.sendall(bad)
                self.assertEqual(sock.recv(1), b"", "Invalid frame should end the call immediately")

    def test_first_answer_deadline_is_for_the_whole_frame(self):
        before = time.monotonic()
        with self.request(LIST, code=69, err=NO_ANSWER) as sock:
            start = time.monotonic()
            time.sleep(4)
            sock.sendall(b"k")
            self.assertEqual(sock.recv(1), b"")
            self.assertLess(time.monotonic() - start, 13)
        self.assertGreater(time.monotonic() - before, 9)

    def test_silence_after_start_is_not_a_refusal(self):
        before = time.monotonic()
        with self.started(code=75, err=CHECK_LEASES) as sock:
            self.take_input(sock)
            sock.settimeout(35)
            self.assertEqual(sock.recv(1), b"")
        self.assertGreater(time.monotonic() - before, 29)

    def test_slow_command_with_keepalive(self):
        with self.started() as sock:
            self.take_input(sock)
            time.sleep(6)
            sock.sendall(frame(b"k"))
            time.sleep(5)
            sock.sendall(end(0))

    def test_ssh_exit_or_cut_with_idle_stdin(self):
        expected = {"ssh": {"host": "builder", "command": "cat"}}
        for cut in (False, True):
            with (
                self.subTest(cut=cut),
                self.started(
                    SSH, expected=expected, code=75 if cut else 17, out=b"yes", err=CHECK_COMMAND if cut else b""
                ) as sock,
            ):
                sock.sendall(frame(b"o", b"yes") + (b"" if cut else end(17)))

    def test_ssh_100_mib_both_ways_before_and_during_input(self):
        data = random.Random(732).randbytes(100 * 1024 * 1024)
        prefix = bytes(range(256)) * 256
        expected = {"ssh": {"host": "builder", "command": "cat"}}
        with self.started(SSH, expected=expected, data=data, out=prefix * 128 + data) as sock:
            # More than the socket buffer before reading input catches a write-then-read client.
            for _ in range(128):
                sock.sendall(frame(b"o", prefix))
            self.take_input(sock, data, echo=True)
            sock.sendall(end(0))


@unittest.skipUnless(shutil.which("pwsh"), "The PowerShell client needs pwsh")
class PowerShellClient(LinuxClient):
    program = [
        shutil.which("pwsh") or "pwsh",
        "-NoProfile",
        "-NonInteractive",
        "-File",
        str(BOX / "windows" / "agentspace.ps1"),
    ]

    def test_native_powershell_pipeline(self):
        payload = bytes(range(256)) * 1024
        (self.home / "input.bin").write_bytes(payload)
        shutil.copyfile(self.program[-1], self.home / "agentspace.ps1")
        self.program = [
            *self.program[:3],
            "-Command",
            '/bin/cat input.bin | & "$PSHOME/pwsh" -NoProfile -File ./agentspace.ps1 ssh builder cat | /bin/cat',
        ]
        expected = {"ssh": {"host": "builder", "command": "cat"}}
        with self.started([], expected=expected, out=payload) as sock:
            self.take_input(sock, payload, echo=True)
            sock.sendall(end(0))


if __name__ == "__main__":
    unittest.main()
