#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""The check of all Rust code: how it is laid out, every warning of the compiler, and Clippy's rules (#0669, D250).

  uv run scripts/lint-rust.py [--root <folder>]

RFC 2119 keywords; the capitals are load-bearing. Which rule is on or off, and why, is in Cargo.toml, under
[workspace.lints]. The rules that are on for the programs alone are PROGRAMS, below.

- It runs `cargo fmt --all --check`, and Clippy twice for each target: over the programs (`--lib --bins`) with the rules
  of PROGRAMS added, and over everything (`--all-targets`). The targets are this machine's own and Windows, since each
  has code that the other never compiles. One that rustup does not have here is not run, and is named.
- Every crate MUST take the workspace's rules, by `[lints] workspace = true` in its Cargo.toml. One that does not is a find.
- All run at once, and each run of Clippy keeps a target folder of its own, below `lint-rust` in the target folder.
  Two trees MUST NOT share one through CARGO_TARGET_DIR: cargo takes what it found in the first for the second.
- A find that several runs give is printed once.
- It reads the finds from Clippy's JSON and not from cargo's exit: cargo ends that with 0 though there are warnings, even
  where .cargo/config.toml denies them.

Exit 0: clean. 1: a find or a warning. 2: something could not be run, and no find was made.
"""

import argparse
import collections
import concurrent.futures
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tomllib

WINDOWS = "x86_64-pc-windows-msvc"

# On for the programs and off in the tests, where an `unwrap` is how a test fails. Each one is `allow` in Cargo.toml.
PROGRAMS = {
    "clippy::unwrap_used": "A program says what went wrong and ends with its own exit code. It does not panic",
    "clippy::expect_used": "The same. A stop for what cannot happen gets its exemption",
    "clippy::panic": "The same",
    "clippy::unreachable": "The same",
    "clippy::unwrap_in_result": "The same, where an error could have been returned",
    "clippy::panic_in_result_fn": "The same, where an error could have been returned",
    "clippy::exit": "Only `main` ends the program. Elsewhere it skips every clean-up",
    "clippy::print_stdout": "A stray line would break the one JSON document that the lease CLI prints",
    "clippy::print_stderr": "What a person reads goes through each program's own printer",
    "clippy::use_debug": "`{:?}` is for us, not for a person who reads a message",
    "clippy::undocumented_unsafe_blocks": "Each `unsafe` block says why it is sound",
    "clippy::cast_ptr_alignment": "A Windows buffer that is read as a struct has to be aligned for it",
    "clippy::cast_possible_truncation": "A number that is cut short says nothing, and an index out of range at least stops",
    "clippy::clone_on_ref_ptr": "`Arc::clone(&x)` shows that no data is copied",
    "clippy::allow_attributes": "`expect` tells when an exemption is needed no more. A test file that several test programs "
                                "share needs `allow`: what one of them does not use, the next one does",
    "unsafe_code": "Each module that calls Windows says so once, and no other has any",
}


def run(command, root, **more):
    """A command's exit, stdout and stderr. One that cannot be started has the exit None."""
    try:
        done = subprocess.run(command, cwd=root, stdin=subprocess.DEVNULL, capture_output=True, env=dict(os.environ, **more))
    except OSError as e:
        return None, "", f"{command[0]} could not be started: {type(e).__name__}"
    return done.returncode, done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace")


def targets(root):
    """This machine's own target and Windows: those that can be run, and the lines that name the others."""
    code, said, error = run(["rustc", "--version", "--verbose"], root)
    host = next((x.removeprefix("host: ").strip() for x in said.splitlines() if x.startswith("host: ")), None)
    if not host:
        return None, [], [f"rustc did not say what this machine is, exit {code}: {error.strip()}"]
    installed = {host, *run(["rustup", "target", "list", "--installed"], root)[1].split()}
    missing = [f"Not run: {t}, which rustup does not have here (`rustup target add {t}`)" for t in [WINDOWS] if t not in installed]
    if host == WINDOWS:
        missing.append("Not run: Linux, whose own code Windows cannot check")
    return host, [t for t in dict.fromkeys([host, WINDOWS]) if t in installed], missing


def layout(cargo, root):
    """Files that `cargo fmt --all` would change."""
    code, said, error = run([cargo, "fmt", "--all", "--check", "--", "-l"], root)
    files = [pathlib.Path(x) for x in said.splitlines() if x.strip()]
    finds = {("fmt", place(f, root), 0, 0, ""): f"warning: {place(f, root)} is not laid out by `cargo fmt --all`\n" for f in files}
    return finds, [] if code == 0 or finds else [f"cargo fmt, exit {code}: {error.strip()[-2000:]}"]


def place(file, root):
    path = pathlib.Path(file)
    return path.relative_to(root).as_posix() if path.is_absolute() and path.is_relative_to(root) else path.as_posix()


def without_rules(cargo, root):
    """Crates that do not take the workspace's rules, on which no rule would be on."""
    code, said, error = run([cargo, "metadata", "--no-deps", "--locked", "--format-version", "1"], root)
    if code != 0:
        return {}, [f"cargo metadata, exit {code}: {error.strip()[-2000:]}"]
    finds = {}
    for package in json.loads(said)["packages"]:
        manifest = pathlib.Path(package["manifest_path"])
        if tomllib.loads(manifest.read_text("utf-8")).get("lints") != {"workspace": True}:
            where = place(manifest, root)
            finds["lints", where, 0, 0, ""] = f"warning: {where} MUST have `[lints]` with `workspace = true` and nothing else\n"
    return finds, []


def clippy(cargo, root, target, host, programs):
    """One run of Clippy: its finds, by rule, place and words, and why it could not run."""
    kind = "programs" if programs else "everything"
    folder = pathlib.Path(root, os.environ.get("CARGO_TARGET_DIR") or "target") / "lint-rust" / f"{target}-{kind}"
    command = [cargo, "clippy", "--workspace", "--locked", "--keep-going", "--message-format=json"]
    command += ["--target", target] if target != host else []
    command += ["--lib", "--bins", "--", *[x for rule in PROGRAMS for x in ("-W", rule)]] if programs else ["--all-targets"]
    code, said, error = run(command, root, CARGO_TARGET_DIR=str(folder), CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0")
    finds, stopped = {}, False
    for line in said.splitlines():
        message = json.loads(line).get("message") if line.startswith("{") else None
        if not message or message["level"] not in ("warning", "error"):
            continue
        stopped |= message["level"] == "error"
        span = next((s for s in message["spans"] if s["is_primary"]), {"file_name": "", "line_start": 0, "column_start": 0})
        rule = (message["code"] or {}).get("code") or message["level"]
        finds[rule, place(span["file_name"], root), span["line_start"], span["column_start"], message["message"]] = message["rendered"]
    # What cargo itself warns of, such as a key in a Cargo.toml that it does not know, is on stderr alone.
    for line in error.splitlines():
        if line.startswith("warning: ") and not line.startswith("warning: build failed"):
            finds["cargo", "", 0, 0, line] = line + "\n"
    failed = [] if code == 0 or stopped else [f"cargo clippy for {target}, {kind}, exit {code}: {error.strip()[-2000:]}"]
    return finds, failed


def check(root):
    """All finds and all that could not be run, and the lines that name a target that is not here."""
    cargo = shutil.which("cargo")
    if not cargo:
        return {}, ["cargo is not on PATH"], []
    host, here, missing = targets(root)
    if not host:
        return {}, missing, []
    with concurrent.futures.ThreadPoolExecutor(2 + 2 * len(here)) as pool:
        jobs = [pool.submit(layout, cargo, root), pool.submit(without_rules, cargo, root)]
        jobs += [pool.submit(clippy, cargo, root, t, host, programs) for t in here for programs in (True, False)]
        done = [job.result() for job in jobs]
    finds = {}
    for found, _ in done:
        finds |= found
    return finds, [line for _, failed in done for line in failed], missing


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parent.parent,
                    help="the workspace to check (default: the one that this file is in)")
    root = ap.parse_args().root.resolve()
    finds, failed, missing = check(root)
    for key in sorted(finds, key=lambda k: (k[1], *k[2:4], k[0], k[4])):
        print(finds[key])
    for line in failed:
        print(f"COULD NOT RUN: {line}")
    for line in missing:
        print(line)
    if finds:
        print(f"FAILED: {len(finds)} finds")
        for rule, n in collections.Counter(key[0] for key in finds).most_common():
            print(f"  {n:5} {rule}")
        return 1
    print("FAILED: not all of it could be run" if failed else "Clean")
    return 2 if failed else 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.exit(main())
