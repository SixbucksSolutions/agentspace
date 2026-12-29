#!/usr/bin/env python3
# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""The check of all Rust code: every warning of the compiler, of Clippy and of rustdoc (#0669, D250). check.py runs it.

  uv run scripts/lint-rust.py [--root <folder>]

RFC 2119 keywords; the capitals are load-bearing. Which rule is on or off, and why, is in Cargo.toml, under
[workspace.lints]. The rules that are on for the programs alone are PROGRAMS, below.

- Three runs for each target: Clippy over the programs (`--lib --bins`) with the rules of PROGRAMS added, Clippy over
  everything (`--all-targets`), and rustdoc with the private items. How the code is laid out is an entry of check.py. The targets are this machine's own and Windows, since each
  has code that the other never compiles. Where rustup does not have the Windows one, the check fails. On Windows
  Linux's own code cannot be checked, and the check says so.
- Every crate MUST take the workspace's rules, by `[lints] workspace = true` in its Cargo.toml. One that does not is a find.
- All run at once, and each keeps a target folder of its own, below `lint-rust` in the target folder.
  Two trees MUST NOT share one through CARGO_TARGET_DIR: cargo takes what it found in the first for the second.
- A find that several runs give is printed once.
- **It does not take silence for "clean".** Each run also reads a small crate of its own, below target/lint-rust-proof,
  that has known faults, and when those are not found nothing that the run says counts. Flags in the environment that could turn
  rules off, or send it to another target, are not handed on.
- An exemption for a whole file of a program is `#![expect(...)]`: Clippy's rule on `allow` does not see `#![allow(...)]`, so
  the check looks for that by itself.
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
import re
import shutil
import subprocess
import sys
import tomllib
from typing import Any

WINDOWS = "x86_64-pc-windows-msvc"

# The finds, by rule, file, line, column and words, each with what is printed of it.
Finds = dict[tuple[str, str, int, int, str], str]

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
    "clippy::maybe_infinite_iter": "A program that never ends says nothing",
    "clippy::disallowed_methods": "clippy.toml names them, each with its reason",
    "clippy::float_arithmetic": "Sizes, times and money are whole numbers here, which a float rounds without a word",
    "clippy::cast_precision_loss": "The same",
    "dead_code_pub_in_binary": "Code that nothing uses is not kept. A test program is told of what only its fellows use",
    "unsafe_code": "Each module that calls Windows says so once, and no other has any",
}

# In the environment these can turn every rule off, or have one target read twice and the other never, without a word.
UNHEARD = re.compile(
    r"(CARGO_(ENCODED_|BUILD_|TARGET_\w+_)?)?RUSTFLAGS|CARGO_BUILD_TARGET|CLIPPY_ARGS|(CARGO_BUILD_)?RUSTC(_WORKSPACE)?(_WRAPPER)?"
)
# What each run reads: the words of its command, and the faults of FAULTY that it finds when it is in force.
PROGRAM, EVERYTHING, DOCS = "programs", "everything", "documentation"
RUNS = {
    PROGRAM: (["clippy", "--lib", "--bins"], ["dead_code", "clippy::needless_return", "clippy::unwrap_used"]),
    EVERYTHING: (["clippy", "--all-targets"], ["dead_code", "clippy::needless_return"]),
    DOCS: (["doc", "--no-deps", "--document-private-items"], ["rustdoc::broken_intra_doc_links"]),
}
FAULTY = "const UNREAD: u32 = 1;\n\n/// [`nowhere`]\npub fn sure(n: Option<u32>) -> u32 {\n    return n.unwrap();\n}\n"


def run(command: list[str], root: pathlib.Path, **more: str) -> tuple[int | None, str, str]:
    """A command's exit, stdout and stderr. One that cannot be started has the exit None."""
    env = {k: v for k, v in os.environ.items() if not UNHEARD.fullmatch(k)}
    try:
        done = subprocess.run(
            command, cwd=root, stdin=subprocess.DEVNULL, capture_output=True, env=env | more, check=False
        )
    except OSError as e:
        return None, "", f"{command[0]} could not be started: {type(e).__name__}"
    return done.returncode, done.stdout.decode("utf-8", "replace"), done.stderr.decode("utf-8", "replace")


def targets(root: pathlib.Path) -> tuple[str | None, list[str], list[str], list[str]]:
    """This machine's own target and Windows: those that can be run, what could not, and what this machine never can."""
    code, said, error = run(["rustc", "--version", "--verbose"], root)
    host = next((x.removeprefix("host: ").strip() for x in said.splitlines() if x.startswith("host: ")), None)
    if not host:
        return None, [], [f"rustc did not say what this machine is, exit {code}: {error.strip()}"], []
    installed = {host, *run(["rustup", "target", "list", "--installed"], root)[1].split()}
    missing = [
        f"{t}, which rustup does not have here (`rustup target add {t}`)" for t in [WINDOWS] if t not in installed
    ]
    never = ["Not run: Linux, whose own code Windows cannot check"] if host == WINDOWS else []
    return host, [t for t in dict.fromkeys([host, WINDOWS]) if t in installed], missing, never


def place(file: str | pathlib.Path, root: pathlib.Path) -> str:
    path = pathlib.Path(file)
    return path.relative_to(root).as_posix() if path.is_absolute() and path.is_relative_to(root) else path.as_posix()


def without_rules(cargo: str, root: pathlib.Path) -> tuple[Finds, list[str]]:
    """Crates that do not take the workspace's rules, on which no rule would be on."""
    code, said, error = run([cargo, "metadata", "--no-deps", "--locked", "--format-version", "1"], root)
    if code != 0:
        return {}, [f"cargo metadata, exit {code}: {error.strip()[-2000:]}"]
    finds: Finds = {}
    for package in json.loads(said)["packages"]:
        manifest = pathlib.Path(package["manifest_path"])
        if tomllib.loads(manifest.read_text("utf-8")).get("lints") != {"workspace": True}:
            where = place(manifest, root)
            finds["lints", where, 0, 0, ""] = (
                f"warning: {where} MUST have `[lints]` with `workspace = true` and nothing else\n"
            )
    return finds, []


def whole_file_allows(root: pathlib.Path) -> tuple[Finds, list[str]]:
    """`#![allow(...)]` in a file of a program. Clippy's rule on `allow` finds the form without `!` alone."""
    finds: Finds = {}
    for file in sorted(root.glob("crates/*/src/**/*.rs")):
        if "test" in file.relative_to(root / "crates").as_posix().split("/", 1)[1]:
            continue
        for number, line in enumerate(file.read_text("utf-8").splitlines(), 1):
            if re.match(r"\s*#!\[(cfg_attr\(.*\b)?allow\(", line):
                where = place(file, root)
                finds["allow", where, number, 1, ""] = (
                    f"warning: {where}:{number} MUST say `expect` and not `allow` for a whole file\n"
                )
    return finds, []


def command_of(cargo: str, target: str, kind: str, *more: str) -> list[str]:
    words = [cargo, *RUNS[kind][0], *more, "--message-format=json", "--target", target]
    return words + (["--", *[x for rule in PROGRAMS for x in ("-W", rule)]] if kind == PROGRAM else [])


def unproven(cargo: str, root: pathlib.Path, target: str, kind: str) -> list[str]:
    """The known faults that this run does not find. It reads the same settings of cargo as the real one."""
    folder = root / "target" / "lint-rust-proof" / f"{target}-{kind}"
    (folder / "src").mkdir(parents=True, exist_ok=True)
    (folder / "Cargo.toml").write_text(
        '[package]\nname = "proof"\nversion = "0.1.0"\nedition = "2024"\n\n[workspace]\n', "utf-8"
    )
    (folder / "src" / "lib.rs").write_text(FAULTY, "utf-8")
    said = run(command_of(cargo, target, kind), folder, CARGO_TARGET_DIR=str(folder / "target"))[1]
    return [rule for rule in RUNS[kind][1] if f'"code":"{rule}"' not in said]


def read(cargo: str, root: pathlib.Path, target: str, kind: str) -> tuple[Finds, list[str]]:
    """One run over the workspace: its finds, by rule, place and words, and why it could not run."""
    folder = pathlib.Path(root, os.environ.get("CARGO_TARGET_DIR") or "target") / "lint-rust" / f"{target}-{kind}"
    command = command_of(cargo, target, kind, "--workspace", "--locked", "--keep-going")
    code, said, error = run(
        command, root, CARGO_TARGET_DIR=str(folder), CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0"
    )
    finds: Finds = {}
    stopped = False
    for line in said.splitlines():
        message = json.loads(line).get("message") if line.startswith("{") else None
        if not message or message["level"] not in ("warning", "error"):
            continue
        stopped |= message["level"] == "error"
        span: dict[str, Any] = next(
            (s for s in message["spans"] if s["is_primary"]), {"file_name": "", "line_start": 0, "column_start": 0}
        )
        rule = (message["code"] or dict[str, str]()).get("code") or message["level"]
        finds[rule, place(span["file_name"], root), span["line_start"], span["column_start"], message["message"]] = (
            message["rendered"]
        )
    # What cargo itself warns of, such as a key in a Cargo.toml that it does not know, is on stderr alone.
    for line in error.splitlines():
        if line.startswith("warning: ") and not line.startswith("warning: build failed"):
            finds["cargo", "", 0, 0, line] = line + "\n"
    failed = [] if code == 0 or stopped else [f"The {kind} for {target}, exit {code}: {error.strip()[-2000:]}"]
    blind = unproven(cargo, root, target, kind)
    if blind:
        failed.append(
            f"The {kind} for {target}: {', '.join(blind)} is not found where it is, so what this run says shows nothing"
        )
    return finds, failed


def check(root: pathlib.Path) -> tuple[Finds, list[str], list[str]]:
    """All finds, all that could not be run, and what this machine never can."""
    cargo = shutil.which("cargo")
    if not cargo:
        return {}, ["cargo is not on PATH"], []
    host, here, missing, never = targets(root)
    if not host:
        return {}, missing, []
    with concurrent.futures.ThreadPoolExecutor(2 + len(RUNS) * len(here)) as pool:
        jobs = [pool.submit(without_rules, cargo, root), pool.submit(whole_file_allows, root)]
        jobs += [pool.submit(read, cargo, root, t, kind) for t in here for kind in RUNS]
        done = [job.result() for job in jobs]
    finds: Finds = {}
    for found, _ in done:
        finds |= found
    return finds, missing + [line for _, failed in done for line in failed], never


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument(
        "--root",
        type=pathlib.Path,
        default=pathlib.Path(__file__).resolve().parent.parent,
        help="the workspace to check (default: the one that this file is in)",
    )
    root = ap.parse_args().root.resolve()
    finds, failed, never = check(root)
    for key in sorted(finds, key=lambda k: (k[1], *k[2:4], k[0], k[4])):
        print(finds[key])
    for line in failed:
        print(f"COULD NOT RUN: {line}")
    for line in never:
        print(line)
    if finds:
        print(f"FAILED: {len(finds)} finds")
        for rule, n in collections.Counter(key[0] for key in finds).most_common():
            print(f"  {n:5} {rule}")
        return 1
    print("FAILED: not all of it could be run" if failed else "Clean")
    return 2 if failed else 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")  # pyright: ignore[reportAttributeAccessIssue, reportUnknownMemberType]  # A real one has it
    sys.exit(main())
