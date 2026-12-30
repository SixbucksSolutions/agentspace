# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Move the Windows PowerShell 7 pin in a checkout without installing or committing anything (#0701, D255 H11).

uv run scripts/move-powershell.py <version> [--back] [--security] [--root <checkout>]
"""

import argparse
import codecs
import contextlib
import datetime
import pathlib
import re
import shutil
import sys
import tempfile

import versions

BASE = "https://github.com/PowerShell/PowerShell/releases/download"
SHA256 = r"[0-9a-fA-F]{64}"


class Refused(Exception):
    """A reason to leave the checkout untouched."""


def digest_of(version: str, security: bool) -> str:
    """Check GitHub's release record against the checksum file that PowerShell published."""
    record = versions.read_json(f"https://api.github.com/repos/PowerShell/PowerShell/releases/tags/v{version}")
    if record["tag_name"] != f"v{version}":
        raise Refused("GitHub returned a different release tag")
    if record["draft"] is not False or record["prerelease"] is not False:
        raise Refused("A draft or preview release cannot be pinned")
    age = datetime.datetime.now(datetime.UTC) - versions.when(record["published_at"])
    if age < versions.WAIT and not security:
        raise Refused("The release is under 3 days old. Only a security fix qualifies for --security")

    name = f"PowerShell-{version}-win-x64.zip"
    assets = [asset for asset in record["assets"] if asset["name"] == name]
    if len(assets) != 1:
        raise Refused(f"The release needs exactly one {name}")
    found = re.fullmatch(f"sha256:({SHA256})", assets[0].get("digest") or "")
    if not found:
        raise Refused("GitHub has no valid SHA-256 digest for the zip")
    digest = found[1].lower()

    data, _ = versions.fetch(f"{BASE}/v{version}/hashes.sha256")
    encoding = "utf-16" if data.startswith((codecs.BOM_UTF16_LE, codecs.BOM_UTF16_BE)) else "utf-8-sig"
    published = [
        match[1].lower()
        for line in data.decode(encoding).splitlines()
        if (match := re.fullmatch(rf"({SHA256})[ \t]+\*?{re.escape(name)}", line))
    ]
    if len(published) != 1:
        raise Refused(f"The release's hashes.sha256 needs exactly one digest for {name}")
    if published[0] != digest:
        raise Refused("The zip's digests differ between GitHub and hashes.sha256")
    return digest


def windows_pins(root: pathlib.Path) -> tuple[dict[pathlib.Path, str], str, str]:
    """Read every copy before changing any of them. D256 P4 names their common form."""
    scripts: dict[pathlib.Path, str] = {}
    pins: set[tuple[str, str]] = set()
    for path in (root / "box/windows").glob("*.ps1"):
        text = path.read_bytes().decode()
        assignments = re.findall(r"^\$PowerShell7(?:Version|ZipSha256|ReleaseBase)\s*=", text, re.M)
        if not assignments:
            continue
        numbers = re.findall(rf"^\$PowerShell7Version = '({versions.POWERSHELL_VERSION})'\r?$", text, re.M)
        hashes = re.findall(rf"^\$PowerShell7ZipSha256 = '({SHA256})'\r?$", text, re.M)
        bases = re.findall(r"^\$PowerShell7ReleaseBase = '([^']+)'\r?$", text, re.M)
        if len(assignments) != 3 or len(numbers) != 1 or len(hashes) != 1 or bases != [BASE]:
            raise Refused("A PowerShell pin is incomplete or malformed")
        scripts[path] = text
        pins.add((numbers[0], hashes[0]))
    if len(pins) != 1:
        raise Refused("The Windows scripts have no PowerShell pin or their pins disagree")
    old, digest = pins.pop()
    return scripts, old, digest


def operator(text: str, old: str, version: str) -> str:
    """Only the pin's section gives the current release. Other sections can cite earlier releases."""
    section = re.search(r"^### Which PowerShell 7 a host gets\r?\n.*?(?=^#{1,3} |\Z)", text, re.M | re.S)
    if not section:
        raise Refused("The PowerShell pin section is missing from docs/operator.md")
    url = f"{BASE}/v{old}/PowerShell-{old}-win-x64.zip"
    marked = rf"(\b(?:today|[Ff]or) )`{re.escape(old)}`"
    changed, count = re.subn(marked, rf"\g<1>`{version}`", section[0])
    if url not in changed or count != 2:
        raise Refused("The version or example URL in docs/operator.md disagrees with the pin")
    changed = changed.replace(url, url.replace(old, version))
    return text[: section.start()] + changed + text[section.end() :]


def move(root: pathlib.Path, version: str, back: bool, security: bool) -> None:
    """Check the release and all its destinations before the first write."""
    if not re.fullmatch(versions.POWERSHELL_VERSION, version):
        raise Refused("Expected a stable PowerShell 7 version, without a preview or release candidate suffix")
    scripts, old, old_digest = windows_pins(root)
    latest = versions.powershell_latest(versions.github("PowerShell/PowerShell"))
    if back:
        if versions.order(version) >= versions.order(old):
            raise Refused("--back requires an older version than the pin")
        if version.rpartition(".")[0] != latest.rpartition(".")[0] or versions.order(version) > versions.order(latest):
            raise Refused("D254 allows rollback only within the selected PowerShell branch")
    elif versions.order(version) < versions.order(old):
        raise Refused("An older release requires --back")
    elif version != latest:
        raise Refused(f"D254 selects PowerShell {latest}")

    digest = digest_of(version, security)
    changes: dict[pathlib.Path, str] = {}
    for path, text in scripts.items():
        changed = re.sub(r"(?m)^\$PowerShell7Version = '.*?'", f"$PowerShell7Version = '{version}'", text)
        changes[path] = re.sub(
            rf"(?m)^\$PowerShell7ZipSha256 = '{old_digest}'", f"$PowerShell7ZipSha256 = '{digest}'", changed
        )
    doc = root / "docs/operator.md"
    originals = {**scripts, doc: doc.read_bytes().decode()}
    changes[doc] = operator(originals[doc], old, version)
    with contextlib.ExitStack() as cleanup:
        staged: dict[pathlib.Path, pathlib.Path] = {}
        for path, text in changes.items():
            if not path.resolve().is_relative_to(root.resolve()) or path.is_symlink():
                raise Refused("A destination is a symbolic link or outside the checkout")
            if not path.stat().st_mode & 0o222:
                raise Refused("A destination is read-only")
            with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as temporary:
                staged[path] = pathlib.Path(temporary.name)
                cleanup.callback(staged[path].unlink, missing_ok=True)
                temporary.write(text.encode())
            shutil.copymode(path, staged[path])
        if any(path.read_bytes() != text.encode() for path, text in originals.items()):
            raise Refused("A destination changed while the release was being checked")
        # Each replacement is atomic. A power cut between files still needs a review of the diff.
        for path, source in staged.items():
            source.replace(path)
    print(f"PowerShell pin moved from {old} to {version} in {len(changes)} files. No commit made.")


def main() -> int:
    """Return nonzero on a refused move or a failed read or write."""
    parser = argparse.ArgumentParser(
        description="Move the Windows PowerShell 7 pin and its published digest.", allow_abbrev=False
    )
    parser.add_argument("version")
    parser.add_argument("--root", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parent.parent)
    parser.add_argument("--back", action="store_true", help="Roll back to an earlier patch on the selected branch")
    parser.add_argument("--security", action="store_true", help="Waive the three-day wait for a security fix")
    args = parser.parse_args()
    try:
        move(args.root, args.version, args.back, args.security)
    except (Refused, versions.NotFoundError) as error:
        print(f"PowerShell move refused. {error}", file=sys.stderr)
        return 1
    except OSError as error:
        print(f"PowerShell move failed. Check the checkout and network (error {error.errno}).", file=sys.stderr)
        return 1
    except (ValueError, KeyError, AttributeError, IndexError, TypeError) as error:
        print(f"PowerShell move refused. Malformed release data or pin ({type(error).__name__}).", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
