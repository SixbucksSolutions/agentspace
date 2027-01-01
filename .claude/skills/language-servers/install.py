# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
r"""Gets the language servers that router.py starts, each at a pinned version. Process tool, not product.

RFC 2119 keywords; the capitals are load-bearing.

    uv run .claude/skills/language-servers/install.py [--check]

- For a developer of agentspace, on Linux. A project's host does not get it.
- Each program goes to <folder>/<tool>-<version>/, as its archive has it. The folder is AGENTSPACE_DEV_TOOLS, else
  ~/.local/share/agentspace-dev-tools, which check.py uses too. A tool that is there is left alone.
- A download MUST have the SHA-256 written here, or nothing of it is kept. A tool is unpacked beside its place and then
  renamed, so a folder with its final name is whole.
- The servers that are npm packages are pinned by package-lock.json, which has a hash for each of them, and no script of
  a package is run.
- rust-analyzer and the source of Rust's own library are rustup's, for the toolchain that rust-toolchain.toml names.
- --check gets nothing. It says what is missing and exits 1 when something is.
"""

import argparse
import hashlib
import os
import pathlib
import platform
import shutil
import subprocess
import sys
import tempfile
import tomllib
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
GITHUB = "https://github.com/{}/releases/download/{}"

# Tool: version, address, and the SHA-256 for each kind of machine. "{machine}" in an address is that kind.
TOOLS: dict[str, tuple[str, str, dict[str, str]]] = {
    "powershell-editor-services": (
        "4.7.0",
        GITHUB.format("PowerShell/PowerShellEditorServices", "v4.7.0/PowerShellEditorServices.zip"),
        dict.fromkeys(("aarch64", "x86_64"), "5084f0326cc88539e9d880b08f6c52ce5be4672bb8ecee8921e35f8895a6b9d7"),
    ),
    "rumdl": (
        "0.4.4",
        GITHUB.format("rvben/rumdl", "v0.4.4/rumdl-v0.4.4-{machine}-unknown-linux-gnu.tar.gz"),
        {
            "aarch64": "3da7d55102f93641d27953b262a2f8dd4a7b6b56101744d5cad55d0bf80cb9a9",
            "x86_64": "ca0b6e1508e57ff0dfb370ac6567e08a969a8e89354b31ab41bbf3554e68388e",
        },
    ),
    "shellcheck": (
        "0.12.0",
        GITHUB.format("koalaman/shellcheck", "v0.12.0/shellcheck-v0.12.0.linux.{machine}.tar.gz"),
        {
            "aarch64": "67c620344c90f87fe229844d537bc45499c9e6bb93efeb136d0ccf05b6f51aed",
            "x86_64": "11b3672390576d2dc9d7172d52d51a90f917100b07e0f840a1a96bcc6bc9294e",
        },
    ),
    "tombi": (
        "1.12.10",
        GITHUB.format("tombi-toml/tombi", "v1.12.10/tombi-cli-1.12.10-{machine}-unknown-linux-musl.tar.gz"),
        {
            "aarch64": "a168fd635fc52626bd634f7b254e5af51f7847f16a0e21485e572a2433bad4a0",
            "x86_64": "632201daaf811923bce6a8104da1f4a62fdf2e0a443b840904dc07a73cf39a64",
        },
    ),
}
RUST_PARTS = ("rust-analyzer", "rust-src")


def tools_folder() -> pathlib.Path:
    chosen = os.environ.get("AGENTSPACE_DEV_TOOLS")
    return pathlib.Path(chosen) if chosen else pathlib.Path.home() / ".local" / "share" / "agentspace-dev-tools"


def machine() -> str:
    return {"arm64": "aarch64", "AMD64": "x86_64"}.get(platform.machine(), platform.machine())


def place(tool: str) -> pathlib.Path:
    """The folder of a tool of TOOLS, or of the npm packages, which are named "node-servers"."""
    if tool == "node-servers":
        version = hashlib.sha256((HERE / "package-lock.json").read_bytes()).hexdigest()[:12]
    else:
        version = TOOLS[tool][0]
    return tools_folder() / f"{tool}-{version}"


def download(tool: str, into: pathlib.Path) -> None:
    _, address, digests = TOOLS[tool]
    address = address.format(machine=machine())
    archive = into / address.rsplit("/", 1)[1]
    with (
        urllib.request.urlopen(address, timeout=60) as answer,  # noqa: S310  # Each address in TOOLS begins with https
        archive.open("wb") as file,
    ):
        shutil.copyfileobj(answer, file)
    found = hashlib.sha256(archive.read_bytes()).hexdigest()
    if found != digests[machine()]:
        raise SystemExit(f"{tool}: the download has SHA-256 {found}, not the pinned one. Nothing of it was kept.")
    if archive.suffix == ".zip":
        shutil.unpack_archive(archive, into / "whole")
    else:
        shutil.unpack_archive(archive, into / "whole", filter="data")


def npm(into: pathlib.Path) -> None:
    whole = into / "whole"
    whole.mkdir()
    for name in ("package.json", "package-lock.json"):
        shutil.copy(HERE / name, whole)
    subprocess.run(
        [
            shutil.which("npm") or "npm",
            "ci",
            "--ignore-scripts",
            "--no-audit",
            "--no-fund",
            "--cache",
            str(into / "cache"),
        ],
        cwd=whole,
        check=True,
        stdout=subprocess.DEVNULL,
    )


def get(tool: str) -> None:
    tools_folder().mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=f".{tool}-", dir=tools_folder()) as beside:
        into = pathlib.Path(beside)
        npm(into) if tool == "node-servers" else download(tool, into)
        os.sync()  # Else a power cut could leave a folder with its final name and empty files
        try:
            (into / "whole").rename(place(tool))
        except OSError:
            if not place(tool).is_dir():  # Another run that got there first is no error
                raise


def toolchain() -> str:
    return tomllib.loads((HERE.parents[2] / "rust-toolchain.toml").read_text(encoding="utf-8"))["toolchain"]["channel"]


def rust_missing() -> list[str]:
    has = subprocess.run(
        ["rustup", "component", "list", "--installed", "--toolchain", toolchain()],
        capture_output=True,
        text=True,
        check=False,
    ).stdout.split()
    return [part for part in RUST_PARTS if not any(one.startswith(part) for one in has)]


def main() -> int:
    choices = argparse.ArgumentParser(description="Gets the language servers of this repository's plugin.")
    choices.add_argument("--check", action="store_true", help="Say what is missing, and get nothing")
    check = choices.parse_args().check
    if sys.platform != "linux" or machine() not in ("aarch64", "x86_64"):
        raise SystemExit("The language servers are set up on Linux alone, on aarch64 and x86_64.")
    if not shutil.which("rustup"):
        raise SystemExit("rustup is not on PATH. box/bootstrap.sh installs it.")
    missing = [tool for tool in (*TOOLS, "node-servers") if not place(tool).is_dir()]
    parts = rust_missing()
    for tool in missing:
        print(f"{place(tool).name}: {'missing' if check else 'getting it'}", flush=True)
        if not check:
            get(tool)
    if parts:
        print(f"{' and '.join(parts)} of Rust {toolchain()}: {'missing' if check else 'getting them'}", flush=True)
        if not check:
            subprocess.run(["rustup", "component", "add", "--toolchain", toolchain(), *parts], check=True)
    if check and (missing or parts):
        return 1
    print(f"Every language server is there, in {tools_folder()} and in rustup's toolchain.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
