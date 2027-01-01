#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# A conformance check under D34 (E1.20-T01-S08, #0685; D249 W5, W6, W8, W9): `agentspace lease create` says how it read
# the request, and a request that leaves its size or its platform out needs a yes. It drives the program AGENTSPACE_CMD
# names, only through the harness's pieces, as a separate process, in a throwaway home. Every expectation is taken from
# lease-api.md, "Output" and "Command lines", never from a program's output.
#
#   RQ1  The line, byte for byte, for a table of requests, and it is stderr's first line. stdout is the document alone.
#   RQ2  It is written before a later failure too, whose error document is then stderr's last line.
#   RQ3  A usage error and a value that is refused have no line.
#   RQ4  With the size, the platform or both left out, no yes and no console: the one `usage` error, byte for byte, with
#        nothing recorded, locked, asked of AWS or started, and with stdin open and silent it ends at once.
#   RQ5  -y, --yes, -f and --force, in any case: the lease is made and the line has no question. They change no value that
#        a line names.
#   RQ6  -q and --quiet leave the line out, and nothing else: they are no yes, and errors and warnings stay.
#   RQ7  Only `--yes` of these switches also applies to `release` (D261 G5). None takes a value.
#   RQ8  A line that names its platform and its size is never asked.
#
# The question at a console is test-request-reading-console.ps1's. The harness takes the line off stderr for every
# `lease create` (harness.ps1, "The reading line"), so the cases here read RawStderr for the whole of it. Each case carries
# its plant tag in the form scripts\plant-verdict.ps1 reads; the `rq` plants are in conformance/lease-cli/plants/README.md,
# "The v1.20 request reading plants".
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into a throwaway home. No case reads a terminal
# or waits on one: every run's stdin is closed at once, or is a pipe this check holds open and writes nothing to, with a
# bounded wait. At that bound the check ends the one process it started, by the object Start returned, and that process's
# children. Every create that could reach a run is given a stand-in that makes no host. Every write calls
# Assert-ConformancePath at the call.
#
# Run: pwsh -NoProfile -File conformance/lease-cli/test-request-reading.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (no CA, for the case of a
# warning under --quiet).

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'harness.ps1')
. (Join-Path $PSScriptRoot 'lease-cli-common.ps1')
. (Join-Path $PSScriptRoot 'lease-check-support.ps1')
. (Join-Path $PSScriptRoot 'provision-standin.ps1')
. (Join-Path $PSScriptRoot 'lease-platform-common.ps1')
. (Join-Path (Split-Path -Parent $PSScriptRoot) 'console-name-common.ps1')

$script:RqProject = 'rqcase'
$script:RqGib = $script:ConformanceWindowsLeastGib
$out = 'lease-api.md#output'
$lines = 'lease-api.md#command-lines'
$lin = 'linux/arm64'
$win = 'windows/amd64'

# --- The line and the messages, byte for byte ---------------------------------------------------------------------

function Get-RqLine {
  param([Parameter(Mandatory)][string]$Cpu, [Parameter(Mandatory)][string]$Memory, [string]$Os = 'linux', [string]$Arch = 'arm64', [string]$Gpu = 'none', [string]$Project = $script:RqProject)
  $line = "That request is parsed as CPU: $Cpu, mem: $Memory, OS: $Os, arch: $Arch, GPU: $Gpu."
  if ($script:RqNamesHost) { $line += " Host $(Get-ConformanceHostName "$Os/$Arch") of $Project is new, and is made for this lease." }
  if ($Gpu -cne 'none') { $line += ' This GPU machine has its own NVMe disk at no extra cost. Add --ephemeral-local-nvme to use it.' }
  return $line
}

# The error of a line that leaves its size or its platform out, with no yes (lease-api.md, Messages): its document,
# compact, with its line feed. $Missing is what it names as left out.
function Get-RqLeftOutDocument {
  param([Parameter(Mandatory)][string]$Line, [Parameter(Mandatory)][ValidateSet('no --platform and no --size', 'no --platform', 'no --size')][string]$Missing, [string]$Advice = ': name what it needs, or add --yes to take it as parsed.')
  $field = if ($Missing -ceq 'no --size') { 'size' } else { 'platform' }
  $message = "No lease was made. $Line It names $Missing$Advice Run 'agentspace lease create --help'."
  return '{"code":"usage","message":' + (ConvertTo-Json -InputObject $message -Compress) + ',"field":"' + $field + '"}' + "`n"
}

# --- Running ------------------------------------------------------------------------------------------------------

# The home of these cases: the project listed for linux/amd64 alone, with no host, so agentspace knows it and a create
# on any other platform is unsatisfiable, and a stand-in for a provisioning run.
function Set-RqHome {
  param([Parameter(Mandatory)]$Lab)
  $script:RqNamesHost = Test-ConformanceHostFlag -ConformanceHome $Lab
  Set-ConformanceListedElsewhere -ConformanceHome $Lab -Name $script:RqProject
  return (New-PvStandIn -Lab $Lab -Name 'run')
}

function Invoke-RqCreate {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][AllowEmptyCollection()][AllowEmptyString()][string[]]$Extra, [Parameter(Mandatory)]$StandIn, [hashtable]$EnvVars = @{}, [string]$Project = $script:RqProject)
  Invoke-PvLease -Lab $Lab -Arguments (@('create', '--project', $Project) + $Extra) -StandIn $StandIn -EnvVars $EnvVars
}

# Runs `agentspace lease <Arguments>` with a standard input that is a pipe this check holds open and writes nothing to
# until the program has ended, so a program that reads it does not end. The wait is bounded; at the bound this ends that
# one process, by the object that started it, with its children.
function Invoke-RqSilent {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)][string[]]$Arguments, [hashtable]$EnvVars = @{}, [int]$TimeoutSeconds = 30)
  $override = @{
    AGENTSPACE_PROVISION_CMD = Initialize-ConformanceTripwire -ConformanceHome $Lab
    AGENTSPACE_SSH_CMD       = Get-ConformanceDefaultSsh -ConformanceHome $Lab
    AGENTSPACE_AWS_CMD       = Get-ConformanceDefaultAws -ConformanceHome $Lab
  }
  foreach ($k in @($EnvVars.Keys)) { $override[$k] = $EnvVars[$k] }
  $childEnv = Get-ConformanceChildEnvironment -ConformanceHome $Lab -Override $override
  $psi = [Diagnostics.ProcessStartInfo]::new()
  $psi.FileName = Get-ConformanceProgram -Variable 'AGENTSPACE_CMD'
  $line = Get-ConformanceLeaseArguments -ConformanceHome $Lab -Arguments (@('lease') + $Arguments)
  foreach ($a in $line) { $psi.ArgumentList.Add($a) }
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.RedirectStandardError = $true
  foreach ($name in $childEnv.Keys) {
    if ($null -eq $childEnv[$name]) { [void]$psi.Environment.Remove($name) } else { $psi.Environment[$name] = [string]$childEnv[$name] }
  }
  $p = [Diagnostics.Process]::Start($psi)
  $outStream = [IO.MemoryStream]::new()
  $errStream = [IO.MemoryStream]::new()
  $t1 = $p.StandardOutput.BaseStream.CopyToAsync($outStream)
  $t2 = $p.StandardError.BaseStream.CopyToAsync($errStream)
  $timedOut = -not $p.WaitForExit($TimeoutSeconds * 1000)
  if ($timedOut) {
    # Only the process started above, held by $p, and its children.
    try { $p.Kill($true) } catch { }
    [void]$p.WaitForExit(10000)
  }
  try { $p.StandardInput.Close() } catch { }
  [void]$t1.Wait(10000)
  [void]$t2.Wait(10000)
  $utf8 = [Text.UTF8Encoding]::new($false)
  $outBytes = $outStream.ToArray()
  $errBytes = $errStream.ToArray()
  $r = [pscustomobject]@{
    ExitCode = $(if ($timedOut) { -1 } else { $p.ExitCode }); Stdout = $utf8.GetString($outBytes); Stderr = $utf8.GetString($errBytes)
    StdoutBytes = $outBytes; StderrBytes = $errBytes; TimedOut = $timedOut; Json = $null; ErrorJson = $null
  }
  Split-ConformanceReading -Run $r -Create ($Arguments[0] -ieq 'create')
  $r.Json = ConvertFrom-ConformanceJson $r.Stdout
  $r.ErrorJson = ConvertFrom-ConformanceJson $r.Stderr
  return $r
}

# --- What a case compares -------------------------------------------------------------------------------------------

# The problems with a run that MUST be a usage error with no field and the message given, byte for byte.
function Get-RqUsageProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Message)
  $p = Get-ConformanceErrorProblems -Run $Run -Code 'usage'
  $want = '{"code":"usage","message":' + (ConvertTo-Json -InputObject $Message -Compress) + '}' + "`n"
  if ([string]$Run.RawStderr -cne $want) { $p.Add("Stderr is not the one error document with the message, byte for byte: $(ConvertTo-ConformanceMasked ([string]$Run.RawStderr).Trim())") }
  return , $p
}

# The problems with the line of a run that MUST have one: it is stderr's first line, byte for byte, with no question, no
# second such line follows, and stdout holds the document alone.
function Get-RqLineProblems {
  param([Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Line)
  $p = [System.Collections.Generic.List[string]]::new()
  if (-not ([string]$Run.RawStderr).StartsWith("$Line`n", [StringComparison]::Ordinal)) {
    $first = ([string]$Run.RawStderr -split "`n")[0]
    $p.Add("Stderr's first line is not '$Line': it is '$(ConvertTo-ConformanceMasked $first)'")
  }
  if (([string]$Run.Stderr).Contains('That request is parsed as')) { $p.Add('Stderr holds the line a second time, or with more after it') }
  if (([string]$Run.Stdout).Contains('That request is parsed as')) { $p.Add('Stdout holds the line') }
  return , $p
}

# The problems with a run that MUST have made a lease: a success, one lease document, and $Records records in the state
# file afterwards.
function Get-RqMadeProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Run, [Parameter(Mandatory)][int]$Records, [string]$Size = '')
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Run.ExitCode -ne 0) { $p.Add("Exit $($Run.ExitCode), not 0") }
  if (-not (Test-ConformanceOneLine $Run.Stdout)) { $p.Add('Stdout is not one line ending in one line feed') }
  elseif (-not (Test-ConformanceSchema -Json $Run.Stdout.TrimEnd("`n") -Schema 'lease.output.schema.json')) { $p.Add('Stdout is not a lease document') }
  if ($Size -and ($Run.Json -isnot [hashtable] -or $Run.Json['size'] -cne $Size)) { $p.Add("The lease is not at size $Size") }
  $have = Get-PvRecordCount -Lab $Lab
  if ($have -ne $Records) { $p.Add("The lease state file holds $have records, not $Records") }
  return , $p
}

# The problems with a run that MUST have been refused for what it left out: exit 2, nothing on stdout, stderr the one
# error document byte for byte, and no lease state file or lock made.
function Get-RqRefusedProblems {
  param([Parameter(Mandatory)]$Lab, [Parameter(Mandatory)]$Run, [Parameter(Mandatory)][string]$Document)
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Run.TimedOut) { $p.Add('The command did not end within its limit, with stdin open and silent') }
  if ($Run.ExitCode -ne 2) { $p.Add("Exit $($Run.ExitCode), not 2") }
  if ($Run.StdoutBytes.Length -ne 0) { $p.Add("Stdout holds $($Run.StdoutBytes.Length) bytes") }
  if ([string]$Run.RawStderr -cne $Document) { $p.Add("Stderr is not the one error document, byte for byte: $(ConvertTo-ConformanceMasked ([string]$Run.RawStderr).Trim())") }
  elseif (-not (Test-ConformanceSchema -Json $Document.TrimEnd("`n") -Schema 'error.output.schema.json')) { $p.Add('The document does not validate against error.output.schema.json') }
  foreach ($name in 'leases.json', 'leases.lock') {
    if (Test-Path -LiteralPath (Join-Path $Lab.StateDir $name)) { $p.Add("$name was made") }
  }
  return , $p
}

# ===== RQ1: the line =================================================================================================
Use-PvLab -NoCa -Name "RQ1 ($out; D249 W5):" -Body {
  param($lab)
  $standIn = Set-RqHome $lab
  $two = Join-Path $lab.Root 'rq-two.json'
  Write-PvText -Lab $lab -Path $two -Text '{"name":"rq-plan","turns":[{"name":"T1","stories":[{"name":"s1","subagents":[{"name":"a","model":"Opus","effort":"high"}]}]}]}'
  $w = @('--platform', $win)
  $l = @('--platform', $lin)
  $g = "$script:RqGib GiB"
  $rows = @(
    @{ X = $l + @('--size', 'm'); L = (Get-RqLine 4 '8 GiB'); T = 'rq4-line-form' }
    @{ X = @('--yes'); L = (Get-RqLine 2 '4 GiB'); T = 'rq4-line-form, rd1-linux-default-m' }
    @{ X = @('--platform', ' Linux/X86_64 ', '--yes'); L = (Get-RqLine 2 '4 GiB' -Arch 'amd64'); T = 'rq4-line-form, rd1-linux-default-m' }
    @{ X = $w + '--yes'; L = (Get-RqLine 8 $g -Os 'windows' -Arch 'amd64'); T = 'rq4-line-form, ws1-win-column-no-l, ws3-win-default-size-m' }
    @{ X = @('--platform', ' Windows/X86_64 ', '--size', 'XL'); L = (Get-RqLine 16 '64 GiB' -Os 'windows' -Arch 'amd64'); T = 'rq4-line-form' }
    @{ X = $w + @('--gpu', 'l4', '--yes'); L = (Get-RqLine 16 '64 GiB' -Os 'windows' -Arch 'amd64' -Gpu 'l4'); T = 'rq4-line-form, ws4-gpu-no-xl-default' }
    @{ X = $w + @('--gpu', 'L40S', '--size', 'xl'); L = (Get-RqLine 16 '128 GiB' -Os 'windows' -Arch 'amd64' -Gpu 'l40s'); T = 'rq4-line-form, rq5-cpu-from-floors' }
    @{ X = $l + @('--size', 'xl', '--memory', '100'); L = (Get-RqLine 16 '128 GiB'); T = 'rq4-line-form, rq5-cpu-from-floors' }
    @{ X = $w + @('--class', 'c', '--yes'); L = (Get-RqLine 32 '64 GiB' -Os 'windows' -Arch 'amd64'); T = 'rq4-line-form' }
    @{ X = $w + @('--class', 'r', '--size', 'l'); L = (Get-RqLine 8 '64 GiB' -Os 'windows' -Arch 'amd64'); T = 'rq4-line-form, rq5-cpu-from-floors' }
    @{ X = $w + @('--size', 'l', '--memory', '33'); L = (Get-RqLine 8 '64 GiB' -Os 'windows' -Arch 'amd64'); T = 'rq4-line-form, rq5-cpu-from-floors' }
    @{ X = $l + @('--plan', $two); L = (Get-RqLine 2 '8 GiB'); T = 'rq4-line-form, rq5-cpu-from-floors' }
    @{ X = $w + @('--plan', $two); L = (Get-RqLine 8 $g -Os 'windows' -Arch 'amd64'); T = 'rq4-line-form, ws1-win-column-no-l, ws5-plan-keeps-size' }
    @{ X = @('--platform', 'windows/arm64', '--size', 'm'); L = (Get-RqLine 4 '8 GiB' -Os 'windows' -Arch 'arm64'); T = 'rq4-line-form' }
    @{ X = $l + @('--size', 'xxl'); L = (Get-RqLine 'unknown' 'unknown'); T = '' }
    @{ X = $w + @('--size', 'm'); L = (Get-RqLine 4 '8 GiB' -Os 'windows' -Arch 'amd64'); T = 'rq4-line-form' }
    @{ X = $l + @('--size', 'm', '--memory', '65536'); L = (Get-RqLine 4 '65536 GiB'); T = 'rq4-line-form' }
    @{ X = $l + @('--gpu', 'l4', '--yes'); L = (Get-RqLine 16 '32 GiB' -Gpu 'l4'); T = 'rq4-line-form, ws4-gpu-no-xl-default' }
  )
  $results = [ordered]@{}
  foreach ($row in $rows) {
    $run = Invoke-RqCreate -Lab $lab -Extra $row.X -StandIn $standIn
    $p = Get-RqLineProblems -Run $run -Line $row.L
    if ($run.ExitCode -ne 0) { $p.Add("Exit $($run.ExitCode), not 0") }
    $shown = Format-ConformanceLine (@('lease', 'create', '--project', $script:RqProject) + @($row.X | ForEach-Object { if ($_ -ceq $two) { 'two.json' } else { $_ } }))
    $tag = if ($row.T) { "(plants $($row.T))" } else { '(no plant: the line has no figure that a plant of this file changes)' }
    $results["$shown writes first '$($row.L)' $tag"] = $p
  }
  return $results
}

# ===== RQ2: the line before a later failure ==========================================================================
Use-PvLab -NoCa -Name "RQ2 ($out; D249 W5): A create that fails after its values are checked" -Body {
  param($lab)
  $standIn = Set-RqHome $lab
  $line = Get-RqLine 4 '8 GiB'
  $named = @('--platform', $lin, '--size', 'm')
  $results = [ordered]@{}

  $run = Invoke-RqCreate -Lab $lab -Extra $named -StandIn $standIn -Project 'rqnone'
  $p = Get-RqLineProblems -Run $run -Line (Get-RqLine 4 '8 GiB' -Project 'rqnone')
  foreach ($x in (Get-ConformanceUnknownProjectProblems -Run $run -Project 'rqnone')) { $p.Add($x) }
  $results['for a project agentspace does not know writes the line, then the unknown_project document as stderr''s last line (plant rq2-line-after-checks)'] = $p

  $expired = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'expired' -Answer 'session-expired'
  $run = Invoke-RqCreate -Lab $lab -Extra $named -StandIn $standIn -EnvVars @{ AGENTSPACE_AWS_CMD = $expired }
  $p = Get-RqLineProblems -Run $run -Line $line
  foreach ($x in (Get-ConformanceErrorProblems -Run $run -Code 'sign_in_expired')) { $p.Add($x) }
  if (Test-Path -LiteralPath (Join-Path $lab.StateDir 'leases.json')) { $p.Add('A lease state file was made') }
  $results['with an expired sign-in writes the line, then the sign_in_expired document as stderr''s last line (plant rq2-line-after-checks)'] = $p

  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $lab -Path $lab.StateDir) | Out-Null
  [IO.File]::WriteAllText((Assert-ConformancePath -ConformanceHome $lab -Path (Join-Path $lab.StateDir 'leases.json')), "this is not json`n")
  $run = Invoke-RqCreate -Lab $lab -Extra $named -StandIn $standIn
  $p = Get-RqLineProblems -Run $run -Line $line
  foreach ($x in (Get-ConformanceErrorProblems -Run $run -Code 'internal')) { $p.Add($x) }
  $results['over a lease state file that is not valid writes the line, then the internal document as stderr''s last line (no plant: the file is read long after every place the line could be written from)'] = $p
  return $results
}

# ===== RQ3: no line ===================================================================================================
Use-PvLab -NoCa -Name "RQ3 ($out; D249 W5): A create that is refused for its line or a value writes no line:" -Body {
  param($lab)
  $standIn = Set-RqHome $lab
  $two = Join-Path $lab.Root 'rq-two.json'
  Write-PvText -Lab $lab -Path $two -Text '{"name":"rq-plan","turns":[{"name":"T1","stories":[{"name":"s1","subagents":[{"name":"a","model":"Opus","effort":"high"}]}]}]}'
  $named = @('--platform', $lin, '--size', 'm')
  $usage = '(no plant: the parser refuses the line before there is a request to say)'
  $value = '(plant rq3-refused-value-has-a-line)'
  $rows = @(
    @{ What = 'with an unknown option'; X = $named + '--bogus'; C = 'usage'; F = ''; T = $usage }
    @{ What = 'with --size twice'; X = $named + @('--size', 'm'); C = 'usage'; F = 'size'; T = $usage }
    @{ What = 'with a second positional argument'; X = $named + 'extra'; C = 'usage'; F = ''; T = $usage }
    @{ What = 'with --platform linux, which is no os/arch pair'; X = @('--platform', 'linux', '--size', 'm'); C = 'invalid_value'; F = 'platform'; T = $value }
    @{ What = 'with --size toolarge9'; X = @('--platform', $lin, '--size', 'toolarge9'); C = 'invalid_value'; F = 'size'; T = $value }
    @{ What = 'with --ttl 8'; X = $named + @('--ttl', '8'); C = 'invalid_value'; F = 'ttl'; T = $value }
    @{ What = 'with --ttl 8 --yes and no size or platform'; X = @('--ttl', '8', '--yes'); C = 'invalid_value'; F = 'ttl'; T = $value }
    @{ What = 'with --ttl 8 and no size or platform and no yes, whose value is reported, not what it left out'; X = @('--ttl', '8'); C = 'invalid_value'; F = 'ttl'; T = $value }
    @{ What = 'with a --turn that its plan does not have'; X = @('--platform', $lin, '--plan', $two, '--turn', 'nope'); C = 'invalid_value'; F = 'turn'; T = $value }
  )
  $results = [ordered]@{}
  foreach ($row in $rows) {
    $run = Invoke-RqCreate -Lab $lab -Extra $row.X -StandIn $standIn
    $p = Get-ConformanceErrorProblems -Run $run -Code $row.C -Field $row.F
    if ($run.Reading -cne '') { $p.Add('Stderr starts with a reading line') }
    if (([string]$run.RawStderr).Contains('"message":"No lease was made. That request')) { $p.Add('The error is the one for what the line left out') }
    $results["$($row.What), $($row.C) $($row.T)"] = $p
  }
  return $results
}

# ===== RQ4: left out, no console, no yes ===============================================================================
Use-PvLab -NoCa -Name "RQ4 ($out, $lines; D249 W6): With no console and no yes, stdin open and silent," -Body {
  param($lab)
  [void](Set-RqHome $lab)
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'rq4'
  $g = "$script:RqGib GiB"
  $rows = @(
    @{ X = @(); M = 'no --platform and no --size'; L = (Get-RqLine 2 '4 GiB'); T = 'rq6-left-out-not-asked, rq9-asks-with-no-console, rq4-line-form, rd1-linux-default-m' }
    @{ X = @('--size', 'm'); M = 'no --platform'; L = (Get-RqLine 4 '8 GiB'); T = 'rq6-left-out-not-asked, rq8-platform-left-out-taken, rq9-asks-with-no-console, rq4-line-form' }
    @{ X = @('--platform', $win); M = 'no --size'; L = (Get-RqLine 8 $g -Os 'windows' -Arch 'amd64'); T = 'rq6-left-out-not-asked, rq9-asks-with-no-console, rq17-field-always-platform, rq4-line-form, ws1-win-column-no-l, ws3-win-default-size-m' }
    @{ X = @('--platform', $win, '--resident'); M = 'no --size'; A = ', which a resident lease on windows/amd64 does not take: add --yes to take it as parsed.'; L = (Get-RqLine 16 '64 GiB' -Os 'windows' -Arch 'amd64'); T = 'rq6-left-out-not-asked, rq9-asks-with-no-console, rq17-field-always-platform, rq4-line-form, rd2-win-resident-l' }
    @{ X = @('--platform', $win, '--gpu', 'l4'); M = 'no --size'; L = (Get-RqLine 16 '64 GiB' -Os 'windows' -Arch 'amd64' -Gpu 'l4'); T = 'rq6-left-out-not-asked, rq9-asks-with-no-console, rq17-field-always-platform, rq4-line-form, ws4-gpu-no-xl-default' }
    @{ X = @('--platform', $win, '--class', 'r'); M = 'no --size'; L = (Get-RqLine 8 '64 GiB' -Os 'windows' -Arch 'amd64'); T = 'rq6-left-out-not-asked, rq9-asks-with-no-console, rq17-field-always-platform, rq4-line-form, rq5-cpu-from-floors, ws3-win-default-size-m' }
    @{ X = @('--platform', $lin, '--memory', '16'); M = 'no --size'; L = (Get-RqLine 2 '16 GiB'); T = 'rq6-left-out-not-asked, rq9-asks-with-no-console, rq17-field-always-platform, rq4-line-form, rq5-cpu-from-floors, rd1-linux-default-m' }
  )
  $results = [ordered]@{}
  foreach ($row in $rows) {
    $run = Invoke-RqSilent -Lab $lab -Arguments (@('create', '--project', $script:RqProject) + $row.X) -EnvVars @{ AGENTSPACE_AWS_CMD = $aws }
    $p = Get-RqRefusedProblems -Lab $lab -Run $run -Document $(if ($row.A) { Get-RqLeftOutDocument -Line $row.L -Missing $row.M -Advice $row.A } else { Get-RqLeftOutDocument -Line $row.L -Missing $row.M })
    $calls = Get-ConformanceAwsStandInCalls -ConformanceHome $lab -Name 'rq4'
    if ($calls.Count -ne 0) { $p.Add("AWS was asked $($calls.Count) time(s)") }
    if ((Get-ConformanceTripwireStarts -ConformanceHome $lab) -ne 0) { $p.Add('A provisioning run was started') }
    $shown = Format-ConformanceLine (@('lease', 'create', '--project', $script:RqProject) + $row.X)
    $results["$shown ends at once with the usage error, byte for byte, naming $($row.M), with no lease, lock, AWS call or run (plants $($row.T))"] = $p
  }
  return $results
}

# ===== RQ5: the yes ====================================================================================================
Use-PvLab -NoCa -Name "RQ5 ($lines; D249 W5, W8):" -Body {
  param($lab)
  $standIn = Set-RqHome $lab
  $left = Get-RqLine 2 '4 GiB'
  $results = [ordered]@{}
  $n = 0
  foreach ($row in @(
      @{ S = @('--yes'); T = 'rq4-line-form' }
      @{ S = @('-y'); T = 'rq4-line-form' }
      @{ S = @('--YES'); T = 'rq4-line-form' }
      @{ S = @('-Y'); T = 'rq4-line-form, rq10-short-lowercase-only' }
      @{ S = @('--force'); T = 'rq4-line-form, rq11-force-is-no-yes' }
      @{ S = @('-f'); T = 'rq4-line-form, rq11-force-is-no-yes' }
      @{ S = @('--Force'); T = 'rq4-line-form, rq11-force-is-no-yes' }
      @{ S = @('-F'); T = 'rq4-line-form, rq10-short-lowercase-only, rq11-force-is-no-yes' }
      @{ S = @('-y', '--force'); T = 'rq4-line-form' }
      @{ S = @('--yes', '-f'); T = 'rq4-line-form' })) {
    $n++
    $run = Invoke-RqSilent -Lab $lab -Arguments (@('create', '--project', $script:RqProject) + $row.S)
    $p = Get-RqMadeProblems -Lab $lab -Run $run -Records $n -Size 'xs'
    if ($run.TimedOut) { $p.Add('The command did not end within its limit') }
    if ([string]$run.RawStderr -cne "$left`n") { $p.Add("Stderr is not the line alone, with no question: $(ConvertTo-ConformanceMasked ([string]$run.RawStderr).Trim())") }
    $results["create $($row.S -join ' ') with no size or platform makes the lease at xs, and stderr is the line with no question (plants $($row.T))"] = $p
  }
  foreach ($row in @(
      @{ X = @('--platform', $win, '--size', '2xl', '--yes'); Size = '2xl'; L = (Get-RqLine 32 '64 GiB' -Os 'windows' -Arch 'amd64') }
      @{ X = @('--platform', $lin, '--size', 'l', '-f'); Size = 'l'; L = (Get-RqLine 8 '16 GiB') }
      @{ X = @('--size', 'xl', '-y'); Size = 'xl'; L = (Get-RqLine 16 '32 GiB') })) {
    $n++
    $run = Invoke-RqCreate -Lab $lab -Extra $row.X -StandIn $standIn
    $p = Get-RqMadeProblems -Lab $lab -Run $run -Records $n -Size $row.Size
    foreach ($x in (Get-RqLineProblems -Run $run -Line $row.L)) { $p.Add($x) }
    $results["create $($row.X -join ' ') keeps every value the line names: size $($row.Size) (plants rq4-line-form, rq18-yes-takes-smallest)"] = $p
  }
  return $results
}

# ===== RQ6: quiet ======================================================================================================
Use-PvLab -NoCa -Name "RQ6 ($out; D249 W9):" -Body {
  param($lab)
  $standIn = Set-RqHome $lab
  $named = @('--platform', $lin, '--size', 'm')
  $results = [ordered]@{}
  $n = 0
  foreach ($q in @('-q'), @('--quiet'), @('-Q'), @('--QUIET'), @('-q', '-y'), @('--quiet', '--force')) {
    $yes = $q.Count -gt 1
    $n++
    $x = if ($yes) { $q } else { $named + $q }
    $run = Invoke-RqCreate -Lab $lab -Extra $x -StandIn $standIn
    $p = Get-RqMadeProblems -Lab $lab -Run $run -Records $n -Size $(if ($yes) { 'xs' } else { 'm' })
    if ($run.RawStderr -cne '') { $p.Add("Stderr is not empty: $(ConvertTo-ConformanceMasked ([string]$run.RawStderr).Trim())") }
    $what = if ($yes) { "create $($q -join ' ') with no size or platform makes the lease" } else { "create --platform $lin --size m $($q -join ' ') makes the lease" }
    $results["$what, and stderr is empty (plant rq13-quiet-ignored)"] = $p
  }
  $run = Invoke-RqCreate -Lab $lab -Extra ($named + '--quiet') -StandIn $standIn -Project 'rqnone'
  $p = Get-ConformanceUnknownProjectProblems -Run $run -Project 'rqnone'
  if ($run.RawStderr -cne $run.Stderr) { $p.Add('A reading line stands before the error') }
  $results['create --quiet for a project agentspace does not know writes the error document alone (plant rq13-quiet-ignored)'] = $p
  return $results
}
Use-PvLab -NoCa -Name "RQ6 ($out, $lines; D249 W6, W9):" -Body {
  param($lab)
  [void](Set-RqHome $lab)
  $results = [ordered]@{}
  foreach ($q in '-q', '--quiet') {
    $run = Invoke-RqSilent -Lab $lab -Arguments @('create', '--project', $script:RqProject, $q)
    $doc = Get-RqLeftOutDocument -Line (Get-RqLine 2 '4 GiB') -Missing 'no --platform and no --size'
    $results["create $q with no size or platform and no yes is no yes: the usage error, whose message has the line, and no lease (plants rq6-left-out-not-asked, rq12-quiet-is-a-yes, rq4-line-form, rd1-linux-default-m)"] = Get-RqRefusedProblems -Lab $lab -Run $run -Document $doc
  }
  return $results
}
Use-PvLab -Name "RQ6 ($out; D249 W9): On a ready host, with the call that names the host refused," -Body {
  param($lab)
  [void](Add-ConformanceReadyHost -ConformanceHome $lab -Project 'rqready')
  $standIn = New-PvStandIn -Lab $lab -Name 'run'
  $aws = New-ConformanceAwsStandIn -ConformanceHome $lab -Name 'noname' -NameAnswer 'refused'
  $run = Invoke-RqCreate -Lab $lab -Extra @('--platform', $lin, '--size', 'm', '--quiet') -StandIn $standIn -EnvVars @{ AGENTSPACE_AWS_CMD = $aws } -Project 'rqready'
  $p = Get-RqMadeProblems -Lab $lab -Run $run -Records 2 -Size 'm'
  $want = Get-CnCreateWarning -Why 'refused'
  if ($run.RawStderr -cne $want) { $p.Add("Stderr is not the one warning line alone: $(ConvertTo-ConformanceMasked ([string]$run.RawStderr).Trim())") }
  return , @{ 'create --quiet makes the ready lease, and its warning stays on stderr, alone (plants rq13-quiet-ignored, rq19-quiet-drops-warnings)' = $p }
}

# ===== RQ7: scope of the switches =============================================================================================
Use-PvLab -NoCa -Name "RQ7 ($lines; D249 W5, W9):" -Body {
  param($lab)
  [void](Set-RqHome $lab)
  $id = '3f2a9c1e-7b4d-4e6a-8c2f-0a1b2c3d4e5f'
  $results = [ordered]@{}
  $others = @(
    @{ A = @('get', $id); Sub = 'lease get' }
    @{ A = @('renew', $id); Sub = 'lease renew' }
    @{ A = @('release', $id); Sub = 'lease release' }
    @{ A = @('touch', $id); Sub = 'lease touch' }
    @{ A = @('list'); Sub = 'lease list' })
  foreach ($o in $others) {
    $p = [System.Collections.Generic.List[string]]::new()
    foreach ($s in '-y', '--yes', '-f', '--force', '-q', '--quiet') {
      $run = Invoke-PvLease -Lab $lab -Arguments ($o.A + $s)
      if ($o.Sub -ceq 'lease release' -and $s -ceq '--yes') {
        foreach ($x in (Get-ConformanceErrorProblems -Run $run -Code 'not_found' -LeaseId $id)) { $p.Add("$($s): $x") }
        $message = ConvertTo-Json -InputObject "No lease has ID '$id'." -Compress
        $want = '{"code":"not_found","message":' + $message + ',"lease_id":"' + $id + '"}' + "`n"
        if ([string]$run.RawStderr -cne $want) { $p.Add('The confirmed release did not report the missing lease byte for byte') }
        continue
      }
      foreach ($x in (Get-RqUsageProblems -Run $run -Message "Unknown option '$s' for agentspace $($o.Sub). Run 'agentspace $($o.Sub) --help'.")) { $p.Add("$($s): $x") }
    }
    $scope = if ($o.Sub -ceq 'lease release') { 'takes only --yes of these six switches' } else { 'refuses all six switches' }
    $results["Agentspace $($o.Sub) $scope (-y, --yes, -f, --force, -q and --quiet), byte for byte (plant rq14-short-on-every-command)"] = $p
  }
  $p = [System.Collections.Generic.List[string]]::new()
  foreach ($s in '-y', '--yes', '-f', '--quiet') {
    $run = Invoke-AgentspaceCli -ConformanceHome $lab -Arguments @('project', 'create', 'demo', $s)
    foreach ($x in (Get-RqUsageProblems -Run $run -Message "Unknown option '$s' for agentspace project create. Run 'agentspace project create --help'.")) { $p.Add("$($s): $x") }
  }
  $results['agentspace project create takes none of -y, --yes, -f and --quiet (plant rq14-short-on-every-command)'] = $p

  $see = "Run 'agentspace lease create --help'."
  foreach ($row in @(
      @{ X = @('--yes=x'); M = "Option --yes takes no value. $see"; T = 'rq21-switch-takes-a-value' }
      @{ X = @('--FORCE='); M = "Option --force takes no value. $see"; T = 'rq21-switch-takes-a-value' }
      @{ X = @('--quiet=1'); M = "Option --quiet takes no value. $see"; T = 'rq21-switch-takes-a-value' }
      @{ X = @('-y=x'); M = "Unknown option '-y=x' for agentspace lease create. $see"; T = '' }
      @{ X = @('--yes', '--yes'); M = 'Option --yes is given twice. Give it once.'; T = 'rq15-repeat-taken' }
      @{ X = @('-y', '--yes'); M = 'Option --yes is given twice. Give it once.'; T = 'rq15-repeat-taken' }
      @{ X = @('--force', '-F'); M = 'Option --force is given twice. Give it once.'; T = 'rq15-repeat-taken' }
      @{ X = @('-q', '--quiet'); M = 'Option --quiet is given twice. Give it once.'; T = 'rq15-repeat-taken' })) {
    $run = Invoke-PvLease -Lab $lab -Arguments (@('create', '--project', $script:RqProject, '--platform', $lin, '--size', 'm') + $row.X)
    $tag = if ($row.T) { "(plant $($row.T))" } else { '(no plant: an argument that is no flag of create is the parser''s, as before)' }
    $p = Get-RqUsageProblems -Run $run -Message $row.M
    if ($run.Reading -cne '') { $p.Add('Stderr starts with a reading line') }
    $results["create $($row.X -join ' ') is a usage error with no field, byte for byte $tag"] = $p
  }
  $run = Invoke-PvLease -Lab $lab -Arguments @('create', '--project', $script:RqProject, '--platform', $lin, '--size', 'm', '--ttl', '-y')
  $results['create --ttl -y takes -y for the value of --ttl, which is invalid_value on ttl (no plant: a short form behind a flag with a value is read as before)'] = Get-ConformanceErrorProblems -Run $run -Code 'invalid_value' -Field 'ttl'
  return $results
}

# ===== RQ8: named, never asked =========================================================================================
Use-PvLab -NoCa -Name "RQ8 ($out; D249 W6): With no yes and stdin open and silent," -Body {
  param($lab)
  [void](Set-RqHome $lab)
  $two = Join-Path $lab.Root 'rq-two.json'
  Write-PvText -Lab $lab -Path $two -Text '{"name":"rq-plan","turns":[{"name":"T1","stories":[{"name":"s1","subagents":[{"name":"a","model":"Opus","effort":"high"}]}]}]}'
  $results = [ordered]@{}
  $n = 0
  foreach ($row in @(
      @{ X = @('--platform', $lin, '--size', 'm'); Size = 'm'; L = (Get-RqLine 4 '8 GiB'); T = 'rq7-asks-when-named, rq4-line-form' }
      @{ X = @('--PLATFORM=Windows/amd64', '--SIZE=xl'); Size = 'xl'; L = (Get-RqLine 16 '64 GiB' -Os 'windows' -Arch 'amd64'); T = 'rq7-asks-when-named, rq4-line-form' }
      @{ X = @('--platform', $lin, '--plan', $two); Size = 's'; L = (Get-RqLine 2 '8 GiB'); T = 'rq7-asks-when-named, rq20-plan-is-no-size, rq4-line-form, rq5-cpu-from-floors' }
      @{ X = @('--platform', $lin, '--size', 'm', '--resident'); Size = 'm'; L = (Get-RqLine 4 '8 GiB'); T = 'rq7-asks-when-named, rq4-line-form' })) {
    $n++
    $run = Invoke-RqSilent -Lab $lab -Arguments (@('create', '--project', $script:RqProject) + $row.X)
    $p = Get-RqMadeProblems -Lab $lab -Run $run -Records $n -Size $row.Size
    if ($run.TimedOut) { $p.Add('The command did not end within its limit, with stdin open and silent') }
    if ([string]$run.RawStderr -cne "$($row.L)`n") { $p.Add("Stderr is not the line alone, with no question: $(ConvertTo-ConformanceMasked ([string]$run.RawStderr).Trim())") }
    $shown = @($row.X | ForEach-Object { if ($_ -ceq $two) { 'two.json' } else { $_ } }) -join ' '
    $results["create $shown makes the lease and asks nothing (plants $($row.T))"] = $p
  }
  return $results
}

Exit-ConformanceRun
