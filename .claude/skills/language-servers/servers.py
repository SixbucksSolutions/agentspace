"""The language servers behind router.py, one entry for each language.

RFC 2119 keywords; the capitals are load-bearing.

For tests alone, AGENTSPACE_LSP_TABLE names a JSON file that takes the place of this table: {"languages": [the fields of
Language], "limits": {some of LIMITS}}. It MUST NOT be set for a session.
"""

import dataclasses
import json
import os
import pathlib
import shutil
import subprocess
import sys
from typing import Any, TypedDict, cast

import hook
import install

INSTALL = "uv run .claude/skills/language-servers/install.py"

LIMITS: dict[str, float] = {
    # Seconds for an answer, the wait for a server that still loads included. requestTimeout in .lsp.json MUST be more.
    "answer": 120,
    "idle": 10 * 60,  # Seconds without use, after which a server is ended to give its memory back
    "most": 2,  # Checkouts that have a server of one language at once. A third ends the one longest unused.
    "failures": 3,  # Times that a server may end by itself before it stays off
}
ERROR, WARNING = 1, 2


class Installed(TypedDict):
    """Where a server is: its argv, and a file that is there when it is installed."""

    argv: tuple[str, ...]
    needs: str


@dataclasses.dataclass(frozen=True, eq=False)
class Language:
    name: str
    id: str  # As LSP names it
    extensions: tuple[str, ...]
    argv: tuple[str, ...]
    options: dict[str, Any] = dataclasses.field(default_factory=dict[str, Any])  # Its initializationOptions
    settings: dict[str, Any] = dataclasses.field(
        default_factory=dict[str, Any]
    )  # What it is told when it asks for its settings
    environment: dict[str, str] = dataclasses.field(default_factory=dict[str, str])
    needs: str = ""  # A file that is there when it is installed
    probe: tuple[str, ...] = ()  # A command that succeeds in the checkout when it is installed
    # What it says once it has loaded, in a log message or its progress. rust-analyzer has a message for it. The others
    # have loaded once they answer `initialize`.
    loaded_when: str = ""
    single: bool = False  # Whether it forgets to report on a file when it is told of another
    settles: bool = False  # Whether it can answer on a file only once it has reported on it
    checks: bool = False  # Whether its mistakes come from a check of what is saved, which what is committed passes
    loose: bool = True  # Whether it can serve a file that is in no checkout
    watched: tuple[str, ...] = ()  # Endings of the files of which it uses more than the open one

    def command(self) -> list[str]:
        return [shutil.which(self.argv[0]) or self.argv[0], *self.argv[1:]]

    def missing(self, root: str | pathlib.Path | None) -> bool:
        if not shutil.which(self.argv[0]) or (self.needs and not os.path.exists(self.needs)):
            return True
        return bool(self.probe) and bool(
            subprocess.run(
                self.probe,
                cwd=root,
                env=os.environ | self.environment,
                stdin=subprocess.DEVNULL,
                capture_output=True,
                check=False,
            ).returncode
        )

    def setting(self, section: str | None) -> Any:
        found: Any = self.settings
        for part in section.split(".") if section else ():
            found = cast("dict[str, Any]", found).get(part) if isinstance(found, dict) else None
        return found


def program(tool: str, path: str, *arguments: str) -> Installed:
    """The argv and needs of a server that is a program of its own."""
    path = str(install.place(tool) / path)
    return {"argv": (path, *arguments), "needs": path}


def script(path: str, *arguments: str) -> Installed:
    """The argv and needs of a server that is a script of an npm package."""
    path = str(install.place("node-servers") / "node_modules" / path)
    return {"argv": ("node", path, *arguments), "needs": path}


# CloudFormation's short forms, which plain YAML does not know.
CLOUDFORMATION = [
    f"!{name} {kind}"
    for kind in ("scalar", "sequence", "mapping")
    for name in (
        "And",
        "Base64",
        "Cidr",
        "Condition",
        "Equals",
        "FindInMap",
        "GetAtt",
        "GetAZs",
        "If",
        "ImportValue",
        "Join",
        "Not",
        "Or",
        "Ref",
        "Select",
        "Split",
        "Sub",
    )
]

# rust-analyzer finds about half of the mistakes by itself. The rest comes from `cargo check` of the workspace at each
# edit, in target/rust-analyzer of the checkout, so that it and a session's own cargo do not wait for each other. Of the
# edited crate alone it would forget the mistakes of every other, and tell none that the edit makes there (D253 L9).
RUST = {
    "cargo": {"targetDir": True},
    "check": {"workspace": True},
    "cachePriming": {"enable": False},
    "files": {"watcher": "server"},
    "workspace": {"symbol": {"search": {"kind": "all_symbols"}}},
}

SHELLCHECK = str(install.place("shellcheck") / "shellcheck-v0.12.0" / "shellcheck")
LOGS = str(hook.session())  # Both files that it writes at every start go with the session
EDITOR_SERVICES = install.place("powershell-editor-services")

LANGUAGES = [
    Language(
        "Rust",
        "rust",
        (".rs",),
        ("rust-analyzer",),
        options=RUST,
        settings={"rust-analyzer": RUST},
        # rustup would get a missing toolchain by itself, at the first edit.
        environment={"CARGO_BUILD_JOBS": "4", "RUSTUP_AUTO_INSTALL": "0"},
        probe=("rust-analyzer", "--version"),
        loaded_when="serverStatus",
        checks=True,
        loose=False,
        watched=(".rs",),
    ),
    Language(
        "PowerShell",
        "powershell",
        (".ps1", ".psm1", ".psd1"),
        (
            "pwsh",
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-File",
            str(EDITOR_SERVICES / "PowerShellEditorServices" / "Start-EditorServices.ps1"),
            "-HostName",
            "agentspace",
            "-HostProfileId",
            "agentspace",
            "-HostVersion",
            "1.0.0",
            "-BundledModulesPath",
            str(EDITOR_SERVICES),
            "-LogPath",
            LOGS,
            "-LogLevel",
            "None",
            "-SessionDetailsPath",
            f"{LOGS}/session.json",
            "-LanguageServiceOnly",
            "-Stdio",
        ),
        single=True,
        needs=str(EDITOR_SERVICES),
        settings={"powershell": {"scriptAnalysis": {"enable": True}}},
        watched=(".ps1", ".psm1", ".psd1"),
    ),
    Language(
        "Python",
        "python",
        (".py",),
        **script("pyright/langserver.index.js", "--stdio"),
        settings={"python": {}, "pyright": {}},
        loaded_when="source file",
        watched=(".py",),
    ),
    Language(
        "Shell",
        "shellscript",
        (".sh", ".bash"),
        **script("bash-language-server/out/cli.js", "start"),
        settings={"bashIde": {"shellcheckPath": SHELLCHECK, "shfmt": {"path": ""}}},
        loaded_when="BackgroundAnalysis: Completed",
        settles=True,
        watched=(".sh", ".bash"),
    ),
    Language(
        "YAML",
        "yaml",
        (".yml", ".yaml"),
        **script("yaml-language-server/bin/yaml-language-server", "--stdio"),
        settings={"yaml": {"validate": True, "schemaStore": {"enable": False}, "customTags": CLOUDFORMATION}},
    ),
    Language(
        "JSON",
        "json",
        (".json",),
        **script("vscode-json-languageserver/bin/vscode-json-languageserver", "--stdio"),
        options={"provideFormatter": False},
        settings={"json": {"validate": {"enable": True}}},
    ),
    Language(
        "TOML",
        "toml",
        (".toml",),
        **program("tombi", f"tombi-cli-1.12.10-{install.machine()}-unknown-linux-musl/tombi", "lsp", "--offline"),
        settles=True,
    ),
    Language(
        "Markdown",
        "markdown",
        (".md",),
        **program("rumdl", "rumdl", "server", "--stdio"),
        loaded_when="Indexing complete",
        watched=(".md",),
    ),
]


def listed(value: Any) -> Any:
    """A value of a JSON file, with a tuple for a list."""
    return tuple(cast("list[Any]", value)) if isinstance(value, list) else value


def table() -> tuple[dict[str, Language], dict[str, float]]:
    """The languages by file name ending, and the limits."""
    languages, limits = LANGUAGES if sys.platform == "linux" else [], LIMITS
    if instead := os.environ.get("AGENTSPACE_LSP_TABLE"):
        read = json.loads(pathlib.Path(instead).read_text(encoding="utf-8"))
        languages = [Language(**{name: listed(value) for name, value in one.items()}) for one in read["languages"]]
        limits = LIMITS | read.get("limits", {})
    return {ending: language for language in languages for ending in language.extensions}, limits
