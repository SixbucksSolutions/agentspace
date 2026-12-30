# /// script
# requires-python = ">=3.15"
# dependencies = []
# ///
"""Exercise the conformance launchers with either CLI, on Linux with pwsh. Run with uv run scripts/test-conformance-host.py.

The Windows lane owns the actual console. Here its parent hands the child's argument list to the same strict
stand-in as the other launchers. The harness's Windows-only tripwire files are replaced by inert paths.
"""

import json
import os
import pathlib
import subprocess
import tempfile
import unittest

LANE = pathlib.Path(__file__).resolve().parents[1] / "conformance" / "lease-cli"

CLI = r"""#!/usr/bin/python3 -I
import json, os, pathlib, sys

top = pathlib.Path(__file__).parent
home = pathlib.Path(os.environ["HOME"])
assert home == top / "child" and home == pathlib.Path(os.environ["USERPROFILE"])
assert pathlib.Path(os.environ["AWS_CONFIG_FILE"]).is_relative_to(home)
args = sys.argv[1:]
with (top / "calls").open("a") as stream:
    print(json.dumps(args), file=stream)
if args == ["lease", "create", "--help"]:
    if os.environ["BUILD"] == "error":
        sys.exit(1)
    if os.environ["BUILD"] == "empty":
        sys.exit(0)
    print("Usage: agentspace lease create --project <name>",
          "--host <name>" if os.environ["BUILD"] == "named" else "--hosted <text>")
elif args[:2] == ["lease", "create"]:
    if args.count("--host") != int(os.environ["BUILD"] == "named"):
        sys.exit(2)
    print("{}")
else:
    sys.exit(3)
"""

START = r"""
$ErrorActionPreference = 'Stop'
. ./harness.ps1
function Initialize-ConformanceTripwire { param($ConformanceHome) '/bin/false' }
function Get-ConformanceDefaultSsh { param($ConformanceHome) '/bin/false' }
function Get-ConformanceDefaultAws { param($ConformanceHome) '/bin/false' }
$lab = @{ Root=$env:HOME; UserProfile="$env:HOME/child"; StateDir="$env:HOME/child/state"; SshDir="$env:HOME/child/ssh" }
$line = @('lease','create','--project','probe')
$r = Invoke-AgentspaceCli -ConformanceHome $lab -Arguments $line
if ($r.ExitCode -ne 0) { throw 'Wrapper create failed' }
$r = Invoke-ConformanceProgram -Variable AGENTSPACE_CMD -ConformanceHome $lab -Arguments ($line + @('--platform','linux/amd64'))
if ($r.ExitCode -ne 0) { throw 'Direct create failed' }

# Load only the launchers, without running the case bodies or touching a console.
foreach ($pair in @(
    @('test-request-reading.ps1','Invoke-RqSilent'),
    @('test-request-reading-console.ps1','Invoke-RqcAtConsole'),
    @('lease-cli-common.ps1','Get-ConformanceBeforeHost'),
    @('../operator/host-commands-common.ps1','Get-StatusBeforeHostNames'))) {
  $ast = [Management.Automation.Language.Parser]::ParseFile((Resolve-Path $pair[0]).Path, [ref]$null, [ref]$null)
  $fn = $ast.Find({ param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $pair[1] }, $true)
  . ([scriptblock]::Create($fn.Extent.Text))
}
# Preserve older checks without hiding a misplaced field, another platform's host or a bad time.
$lease = '{"project":"probe","host":"architect","state":"pending"}'
if ((Get-ConformanceBeforeHost $lease) -cne '{"project":"probe","state":"pending"}') { throw 'Lease projection' }
$wrong = '{"host":"architect","project":"probe","state":"pending"}'
if ((Get-ConformanceBeforeHost $wrong) -cne $wrong) { throw 'Misplaced host' }
$body = "State     running`n"
$arm = "Hostname  architect`nLast used now`n" + $body
$win = "Platform  windows/amd64`n"
$prefix = "Host      probe`n"
foreach ($when in @('', "Last used never`n", "Last used 5:51pm, 2026-12-30`n")) {
  $report = $prefix + $arm + $prefix + $win + "Hostname  gpu-desktop`n" + $when + $body
  if ((Get-StatusBeforeHostNames $report -All) -cne ($prefix + $body + $prefix + $win + $body)) { throw 'Status group' }
}
if ((Get-StatusBeforeHostNames $arm) -cne $body) { throw 'Single host' }
if ((Get-StatusBeforeHostNames ($win + $arm)) -cne ($win + $arm)) { throw 'Wrong host' }
if ((Get-StatusBeforeHostNames $arm.Replace('now','later')) -ceq $body) { throw 'Bad time' }
$r = Invoke-RqSilent -Lab $lab -Arguments @('create','--project','probe','--platform','windows/amd64')
if ($r.ExitCode -ne 0) { throw 'Pipe create failed' }
$script:RqcProject = 'probe'
# The spec stays in memory. Stop before any Windows-only console work starts.
function Assert-ConformancePath { param($ConformanceHome,$Path)
  if ($Path -ne "$env:HOME/console") { throw 'Unexpected path' }
  $Path
}
function Write-PvText { param($Lab,$Path,$Text)
  $spec = $Text | ConvertFrom-Json
  $child = Get-ConformanceChildEnvironment -ConformanceHome $Lab
  $answer = Start-ConformanceProcess -FilePath $spec.program -Arguments $spec.arguments -ChildEnvironment $child
  if ($answer.ExitCode -ne 0) { throw 'Console create failed' }
  throw 'Spec checked'
}
try {
  Invoke-RqcAtConsole -Lab $lab -Extra @() -Problems ([Collections.Generic.List[string]]::new())
  throw 'No console spec'
} catch { if ($_.Exception.Message -ne 'Spec checked') { throw } }
if ($env:BUILD -eq 'named') {
  $r = Invoke-AgentspaceCli -ConformanceHome $lab -Arguments ($line + @('--host','custom'))
  if ($r.ExitCode -ne 0) { throw 'Explicit host lost' }
  $r = Invoke-AgentspaceCli -ConformanceHome $lab -Arguments $line -OmitHost
  if ($r.ExitCode -ne 2) { throw 'Intentional omission lost' }
}
exit 0
"""


class Launchers(unittest.TestCase):
    def invoked(self, build: str, *, fails: bool = False) -> list[list[str]]:
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            (root / "child").mkdir()
            program = root / "agentspace"
            program.write_text(CLI)
            program.chmod(0o700)
            env = {
                "HOME": directory,
                "USERPROFILE": directory,
                "AWS_CONFIG_FILE": str(root / "config"),
                "PATH": os.environ["PATH"],
                "AGENTSPACE_CMD": str(program),
                "BUILD": build,
            }
            done = subprocess.run(
                ["pwsh", "-NoProfile", "-NonInteractive", "-Command", START],
                capture_output=True,
                env=env,
                cwd=LANE,
                timeout=60,
                check=False,
            )
            if done.returncode and not fails:
                for source in ("Wrapper", "Direct", "Pipe", "Console"):
                    if f"{source} create failed".encode() in done.stderr:
                        self.fail(f"{source} create failed with the {build} CLI")
            self.assertEqual(done.returncode != 0, fails, "Unexpected launcher result")
            return [json.loads(line) for line in (root / "calls").read_text().splitlines()]

    def test_only_create_gets_the_host_and_help_is_read_once(self) -> None:
        probe = ["lease", "create", "--help"]
        line = ["lease", "create", "--project", "probe"]
        extra = [[], ["--platform", "linux/amd64"], ["--platform", "windows/amd64"], []]
        self.assertEqual(self.invoked("old"), [probe, *(line + flags for flags in extra)])
        calls = self.invoked("named")
        self.assertEqual(calls[0], probe)
        self.assertEqual(calls[-2:], [[*line, "--host", "custom"], line])
        for args, flags, host in zip(
            calls[1:-2], extra, ("architect", "architect-amd64", "gpu-desktop", "architect"), strict=True
        ):
            at = args.index("--host")
            self.assertEqual(args[at + 1], host)
            self.assertEqual(args[:at] + args[at + 2 :], line + flags)

    def test_bad_help_runs_no_create(self) -> None:
        for build in ("error", "empty"):
            self.assertEqual(self.invoked(build, fails=True), [["lease", "create", "--help"]])


if __name__ == "__main__":
    unittest.main()
