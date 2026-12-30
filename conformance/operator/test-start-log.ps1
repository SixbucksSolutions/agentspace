#Requires -Version 7
# RFC 2119 keywords in these comments; the capitals are load-bearing.
#
# Conformance check of E1.08-T02-S01 (#0473; D171 G3, D172 K4 and K12, and the story's contract): `start.log`, the
# log with one line for every `ec2 start-instances` a program of agentspace's asks for (docs/state.md, "The start
# log"; docs/operator.md, the laptop's files; docs/conformance.md, "v1.08-T02-S01's cases and plants"). It is run
# through the test seam, in a throwaway home, with the stand-ins of host-commands-common.ps1 (the ProxyCommand and
# `up`) and of host-provision-common.ps1 (a provisioning run, `sync` and `bootstrap`) for `aws`, `ssh` and `scp`.
#
# What it does: each case seeds the host registry and one instance's state, removes start.log, runs one program once
# and judges start.log's bytes, then each field of every line it holds: the number of lines, which MUST equal the
# number of `ec2 start-instances` calls the stand-in aws logged (the stand-in's own log, never the case's guess); the
# time, UTC and in whole seconds, within the run; `host=`; the words `start asked`; `program=`; `alias=`; `nested=`;
# `above=`; one LF per line; no byte order mark. A field check names the field that is wrong and never quotes the
# log's content. `above=` is judged as: not `-`, its first name the image file name of the process that started the
# program (this test's own pwsh, whose creation time the program can read, so never `?`), at most 12 names, and no
# name holds a backslash, a slash or a colon; a later name MAY be `?`, which ends the list. A case whose
# stand-in aws was never called FAILS and says so: it MUST NOT pass for lack of a call.
#
# Cases, with every plant each one fails under, `(plant <id>-<name>)` or `(plants <id>-<name>, <id>-<name>)`, or
# `(no plant: <why>)`:
#   1. The ProxyCommand starts a stopped host for a live lease: one line, program=agentspace-ssh-proxy, through the
#      host alias (alias=host) and through the lease's own alias (alias=lease, neither that alias, the host alias
#      nor the lease's ID anywhere in the file); with AGENTSPACE_NESTED set and not empty (nested=yes) and set and
#      empty (nested=no); a stopping host, whose one line comes after the wait; and a host on linux/amd64, whose
#      `host=` carries the platform (st1, st9, st10, st11, st12, st14, st15).
#   2. The ProxyCommand starts nothing, so it writes no line and makes no start.log: a running host with no lease, no
#      live lease, AGENTSPACE_NO_START set, a lease state file that is not valid, and a lease released while the
#      wait for `stopped` runs (st7, st15).
#   3. `agentspace-operator up -Host` starts a stopped host: one line, program=agentspace-operator, alias=-, with
#      AGENTSPACE_NESTED set and not (nested=yes and no), a stopping host, a host on linux/amd64, a `start-instances`
#      that fails (the line is there), and AGENTSPACE_STATE_DIR set to another folder (the line is in the home's
#      `.agentspace` and none is in the state folder) (st2, st10, st12, st14, st15).
#   4. `up` starts nothing, so it writes no line: a running host, and a stopped host whose provision.lock is held
#      (no plant: no planned plant touches either).
#   5. A provisioning run on a stopped host, step 5's start (st3); a quick start, made by a second run of the same
#      home once the first has recorded its fingerprint (st4); `sync -Host` and `bootstrap -Host` (st5) on a
#      stopped host. Each has as many lines as the stand-in logged `ec2 start-instances` calls. A run on a running
#      host, and a run that makes a new host (the start is CloudFormation's) write no line (no plant).
#   6. start.log is a folder: the start still succeeds, through the ProxyCommand and through `up`, with the same exit
#      code and streams as the same run with no such folder, and the folder is still a folder and empty (st8).
#
# The plants are one edit under crates\ each, conformance\operator\plants\patches\st1.patch to st16.patch, made by
# make-plants.ps1 there; their table, with the results each one fails, is in docs/conformance.md, "v1.08-T02-S01's
# cases and plants". A result is tagged with every plant that makes it fail and with no other, and
# `scripts\plant-verdict.ps1` refuses a plant that a result tagged with it passes. st13-age and st16-no-mark are shown
# by Rust tests alone: no case can make Windows give one process ID to a second process, or be started by a process
# whose creation time it may not read.
#   st1-proxy        The ProxyCommand's start is not logged.
#   st2-up           The operator's `up` start (the shared start-and-wait step) is not logged.
#   st3-provision    A provisioning run's step 5 start is not logged.
#   st4-quick        A quick start's start is not logged.
#   st5-sync         The start step of `sync` and `bootstrap` is not logged.
#   st7-before-gate  The line is written before the start gate is asked, so a refusal writes one.
#   st8-fails-start  A line that cannot be written fails the start.
#   st9-alias        A lease's alias is logged as `host`.
#   st10-nested      `nested=` is always `no`.
#   st11-program     The ProxyCommand's line names agentspace-operator.
#   st12-state-dir   The log is written into AGENTSPACE_STATE_DIR.
#   st13-age         A parent process is taken whatever its creation time (Rust test only).
#   st14-above       `above=` is always `-`.
#   st15-wait        The wait for `stopped` is taken for a start, and leaves a line of its own.
#   st16-no-mark     A running parent whose creation time cannot be read ends the names with no `?` (Rust test only).
#
# SAFETY. The harness points USERPROFILE, HOME, LOCALAPPDATA and APPDATA into the throwaway home and removes every
# AWS credential. Before any program that can reach AWS starts, the check confirms under the same environment that
# `aws sts get-caller-identity` fails for every AWS CLI the operator can run, and reports SKIPPED, running nothing,
# if it does not. Every instance ID and lease ID is made up, every write and delete calls Assert-ConformancePath at
# the call, and a failure reason names what differs from the spec and never quotes a program's output, a path or a
# line of start.log. The check lists, hashes and reads only start.log and the stand-ins' logs in the throwaway home;
# it never reads Terry's real `.agentspace`, and it never copies, hashes or opens an installed program.
#
# The programs under test are the ones AGENTSPACE_SSH_PROXY_CMD and AGENTSPACE_OPERATOR_CMD name; unset, each
# takes its default from conformance/defaults.ps1 (docs/conformance.md, "Naming the program under test").
#
# The lane runs only on Windows: each case's first act is New-ConformanceHome, which ends a run elsewhere with one
# SKIPPED line (Assert-ConformanceCanRun).
#
# Run as: pwsh -NoProfile -File conformance/operator/test-start-log.ps1
# Exit: 0 when every check passed, 1 when any failed, 2 when none failed and any was skipped (Exit-ConformanceRun,
# the file's last line, so that a failure reaches the lane).
. (Join-Path $PSScriptRoot 'host-commands-common.ps1')
. (Join-Path $PSScriptRoot 'platform-common.ps1')
. (Join-Path $PSScriptRoot 'host-provision-common.ps1')

$ErrorActionPreference = 'Stop'

# ---- Constants ----
$script:StSec = 'state.md#the-start-log'
$script:StHostAlias = 'agentspace-host.agentspace'
$script:StAmdAlias = 'agentspace-host.agentspace.linux-amd64'
# A made-up lease of the project, and the alias it has (agentspace-<project>-<first 8 hex digits of its ID>).
$script:StLeaseId = 'abc10001-0000-4000-8000-000000000001'
$script:StLeaseAlias = 'agentspace-agentspace-abc10001'
$script:StImage = [IO.Path]::GetFileName([Diagnostics.Process]::GetCurrentProcess().MainModule.FileName)
$script:StProxyName = 'agentspace-ssh-proxy'
$script:StOperatorName = 'agentspace-operator'

# ---- Judging a run: pure functions, which read no file and start no program ----

# The second a time falls in, as the form of start.log's lines writes it: the time with its sub-second part dropped.
function Get-StFloor([DateTime]$T) { [DateTime]::new($T.Ticks - ($T.Ticks % [TimeSpan]::TicksPerSecond), [DateTimeKind]::Utc) }

# The problems of one line of start.log, as text: $LineText is the line without its LF, $Number its place (1 for the
# first) and $Want holds Host, Program, Alias and Nested. $Facts holds T0 and T1 (the run's UTC bounds) and
# FirstImage (the image file name of the process that started the program). A problem names the field and never
# quotes the line.
function Get-StLineProblems {
  param([Parameter(Mandatory)][AllowEmptyString()][string]$LineText, [Parameter(Mandatory)][int]$Number, [Parameter(Mandatory)][hashtable]$Facts, [Parameter(Mandatory)][hashtable]$Want)
  $p = [System.Collections.Generic.List[string]]::new()
  $at = "Line $Number"
  $m = [regex]::Match($LineText, '^(?<t>\S*) host=(?<hostname>\S*) (?<w1>\S*) (?<w2>\S*) program=(?<prog>\S*) alias=(?<al>\S*) nested=(?<nest>\S*) above=(?<above>.*)$')
  if (-not $m.Success) {
    $lacks = @('host=', 'program=', 'alias=', 'nested=', 'above=' | Where-Object { -not $LineText.Contains(" $_") })
    $why = if ($lacks.Count -gt 0) { "; it lacks the field $($lacks -join ', ')" } else { '' }
    $p.Add("$at is not of the form <time> host=<host name> start asked program=<program> alias=<alias> nested=<yes or no> above=<names>$why")
    return $p.ToArray()
  }
  $t = $m.Groups['t'].Value
  if ($t -cnotmatch '^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$') { $p.Add("$at's time is not UTC in the form YYYY-MM-DDTHH:MM:SSZ") }
  else {
    $parsed = [DateTime]::MinValue
    if (-not [DateTime]::TryParseExact($t, "yyyy-MM-dd'T'HH:mm:ss'Z'", [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::AssumeUniversal -bor [Globalization.DateTimeStyles]::AdjustToUniversal, [ref]$parsed)) {
      $p.Add("$at's time is not a time of day")
    } else {
      if ($parsed -lt (Get-StFloor $Facts.T0)) { $p.Add("$at's time is before the run began") }
      if ($parsed -gt $Facts.T1) { $p.Add("$at's time is after the run ended") }
    }
  }
  if ($m.Groups['hostname'].Value -cne $Want.Host) { $p.Add("$at's host= is not the host's name") }
  if ($m.Groups['w1'].Value -cne 'start' -or $m.Groups['w2'].Value -cne 'asked') { $p.Add("$at's words are not 'start asked'") }
  if ($m.Groups['prog'].Value -cne $Want.Program) { $p.Add("$at's program= is not the program that made the call") }
  if ($m.Groups['al'].Value -cne $Want.Alias) { $p.Add("$at's alias= is not the kind of the alias the connection came through") }
  if ($m.Groups['nest'].Value -cne $Want.Nested) { $p.Add("$at's nested= does not say whether AGENTSPACE_NESTED was set and not empty") }
  $above = $m.Groups['above'].Value
  if ($above -ceq '' -or $above -ceq '-') { $p.Add("$at's above= is -, though the program was started by a process that is still there") }
  else {
    $names = @($above -split '<')
    if ($names.Count -gt 12) { $p.Add("$at's above= holds $($names.Count) names, more than 12") }
    if ([string]::IsNullOrEmpty($Facts.FirstImage)) { $p.Add("$at's above= cannot be judged: the check found no image name for its own process") }
    elseif ($names[0] -ine $Facts.FirstImage) { $p.Add("$at's above= does not begin with the image name of the process that started the program") }
    if (@($names | Where-Object { $_ -ceq '' }).Count -gt 0) { $p.Add("$at's above= holds an empty name") }
    if (@($names | Where-Object { $_ -match '[\\/:]' }).Count -gt 0) { $p.Add("$at's above= holds a name with a backslash, a slash or a colon, so it is not an image file name alone") }
    if (@($names | Select-Object -SkipLast 1 | Where-Object { $_ -ceq '?' }).Count -gt 0) { $p.Add("$at's above= holds a ? that is not its last name") }
  }
  $p.ToArray()
}

# The problems of one run, from the facts a case gathered: TimedOut, Exit, AwsCalls (every call the stand-in aws
# logged), Starts (its `ec2 start-instances` calls), Exists (anything at start.log's path), IsFolder, Bytes (the
# file's bytes, or $null), StateLog (a start.log in the state folder), T0, T1 and FirstImage. $Want holds Starts (the
# exact number of start calls) or StartsMin, and for a run that writes lines Host, Program, Alias and Nested; Exit (a
# number, or 'failed' for any other than 0); NoFile when the run MUST leave no start.log; Forbid, text that the file
# MUST NOT hold.
function Get-StProblems {
  param([Parameter(Mandatory)][hashtable]$Facts, [Parameter(Mandatory)][hashtable]$Want)
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Facts.TimedOut) { $p.Add('It timed out'); return $p.ToArray() }
  if ($Facts.AwsCalls -lt 1) { $p.Add('The stand-in aws was never called, so the case shows nothing'); return $p.ToArray() }
  if ($null -ne $Want['Exit']) {
    if ($Want.Exit -is [string]) { if ($Facts.Exit -eq 0) { $p.Add('Exit 0, not a failure') } }
    elseif ($Facts.Exit -ne $Want.Exit) { $p.Add("Exit $($Facts.Exit), not $($Want.Exit)") }
  }
  $starts = [int]$Facts.Starts
  if ($null -ne $Want['Starts']) { if ($starts -ne $Want.Starts) { $p.Add("ec2 start-instances was called $starts times, not $($Want.Starts)") } }
  else {
    $min = if ($null -ne $Want['StartsMin']) { [int]$Want.StartsMin } else { 1 }
    if ($starts -lt $min) { $p.Add("ec2 start-instances was called $starts times, fewer than $min, so the case shows nothing") }
  }
  if ($Facts.StateLog) { $p.Add('A start.log was written into the state folder: it belongs in the home''s .agentspace folder and moves with USERPROFILE alone') }
  if ($Want.NoFile) {
    if ($Facts.Exists) { $p.Add('start.log is there, though the run asked for no start') }
    return $p.ToArray()
  }
  if (-not $Facts.Exists) { $p.Add("start.log is not there, though ec2 start-instances was called $starts times"); return $p.ToArray() }
  if ($Facts.IsFolder -or $null -eq $Facts.Bytes) { $p.Add('start.log is not a file'); return $p.ToArray() }
  [byte[]]$bytes = $Facts.Bytes
  $skip = 0
  if ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF) { $p.Add('start.log begins with a byte order mark'); $skip = 3 }
  $text = $null
  try { $text = [Text.UTF8Encoding]::new($false, $true).GetString($bytes, $skip, $bytes.Length - $skip) } catch { $p.Add('start.log is not valid UTF-8'); return $p.ToArray() }
  if ($text.Length -eq 0) { $p.Add('start.log is empty'); return $p.ToArray() }
  if ($text.Contains("`r")) { $p.Add('start.log holds a carriage return: a line ends with one LF alone') }
  if (-not $text.EndsWith("`n")) { $p.Add('start.log does not end with a line feed') }
  $lines = @($text.Split("`n"))
  if ($text.EndsWith("`n")) { $lines = @($lines | Select-Object -First ($lines.Count - 1)) }
  if (@($lines | Where-Object { $_ -ceq '' }).Count -gt 0) { $p.Add('start.log holds an empty line') }
  if ($lines.Count -ne $starts) { $p.Add("start.log holds $($lines.Count) lines, not $starts, one for each ec2 start-instances call") }
  $n = 0
  foreach ($line in $lines) {
    $n++
    foreach ($m in @(Get-StLineProblems -LineText ([string]$line).TrimEnd("`r") -Number $n -Facts $Facts -Want $Want)) { if ($m) { $p.Add([string]$m) } }
  }
  foreach ($f in @($Want.Forbid)) {
    if ($f -and $text.IndexOf([string]$f, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $p.Add('start.log holds an alias or a lease ID: it MUST hold neither'); break }
  }
  $p.ToArray()
}

# The problems of a run with start.log a folder, against the same run with no such folder: $Base and $Facts hold
# TimedOut, Exit, Stdout, Stderr, Starts and AwsCalls; $Facts adds IsFolder and Children (what the folder holds).
function Get-StFolderProblems {
  param([Parameter(Mandatory)][hashtable]$Base, [Parameter(Mandatory)][hashtable]$Facts)
  $p = [System.Collections.Generic.List[string]]::new()
  if ($Base.TimedOut -or $Facts.TimedOut) { $p.Add('It timed out'); return $p.ToArray() }
  if ($Base.AwsCalls -lt 1 -or $Facts.AwsCalls -lt 1) { $p.Add('The stand-in aws was never called, so the case shows nothing'); return $p.ToArray() }
  if ($Base.Exit -ne 0 -or $Base.Starts -ne 1) { $p.Add("The run with no folder did not exit 0 after one start (exit $($Base.Exit), $($Base.Starts) starts), so the case shows nothing") }
  if ($Facts.Starts -ne 1) { $p.Add("With start.log a folder the host was asked to start $($Facts.Starts) times, not once") }
  if ($Facts.Exit -ne $Base.Exit) { $p.Add("With start.log a folder the exit code is $($Facts.Exit), not the $($Base.Exit) it is with none") }
  if ($Facts.Stdout -cne $Base.Stdout) { $p.Add('With start.log a folder stdout is not what it is with none') }
  if ($Facts.Stderr -cne $Base.Stderr) { $p.Add('With start.log a folder stderr is not what it is with none') }
  if (-not $Facts.IsFolder) { $p.Add('start.log is no longer a folder') }
  elseif ($Facts.Children -gt 0) { $p.Add('The folder at start.log holds something') }
  $p.ToArray()
}

# ---- The fixture's state (host-commands-common's framework) ----

function Get-StLeasesPath { Join-Path $script:Fx.H.StateDir 'leases.json' }
function Get-StSwapPath { Join-Path $script:Fx.Standins 'swap-leases.json' }
function Get-StLogPath { Join-Path $script:Fx.Agentspace 'start.log' }
# The stand-in aws's answers to the patch check of an instance, which `up` makes after a start.
function Get-StPatchAnswers([string]$Id) {
  @{
    "ssm send-command $Id" = @(New-Step (ConvertTo-Json -Compress -InputObject @{ Command = @{ CommandId = 'c0ffee00-1111-4222-8333-abcdefabcdef' } }))
    "ssm get-command-invocation $Id" = @(New-Step (ConvertTo-Json -Compress -InputObject @{ Status = 'Success'; StandardOutputContent = "patched`n" }))
  }
}
# Puts the case at its start: the registry (the box's record and the project's, whose instance is $Id and state
# $State), no start.log, no lease state file and no swap file. $Extra is more scenario.
function Reset-StCase {
  param([Parameter(Mandatory)][string]$State, [string]$Platform = 'linux/arm64', [string]$Id = $script:IdA, [hashtable]$Extra = @{})
  $fx = $script:Fx
  Reset-HostCase
  Remove-HomePath (Get-StLogPath)
  Remove-HomePath (Join-Path $fx.H.StateDir 'start.log')
  Remove-HomePath (Get-StLeasesPath)
  Remove-HomePath (Get-StSwapPath)
  $rec = if ($Platform -ceq 'linux/arm64') { New-HostRecord -Project 'agentspace' -InstanceId $Id } else { New-PfRecord -Project 'agentspace' -Platform $Platform -InstanceId $Id }
  Set-HostsRecords @((New-BoxRecord), $rec)
  Set-AwsScenario (Merge-Scenario (Get-HealthyAnswers -Id $Id -State $State) (Get-HealthyAnswers -Id $script:IdBox) (Get-StPatchAnswers $Id) $Extra)
}
# Writes a lease state file, as the lease CLI does. The records MUST validate against the schema, or this throws,
# since a bad record is the check's mistake.
function Write-StLeases([Parameter(Mandatory)][string]$Path, [string[]]$Record = @()) {
  $fx = $script:Fx
  $text = '{"version":0,"leases":[' + ($Record -join ',') + ']}' + "`n"
  if (-not (Test-ConformanceSchema -Json $text -Schema 'state/leases.state.schema.json')) { throw 'The seeded lease state file does not validate against its schema.' }
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $fx.H -Path (Split-Path -Parent $Path)) | Out-Null
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $fx.H -Path $Path), [Text.UTF8Encoding]::new($false).GetBytes($text))
}
function Write-StLeasesText([string]$Text) {
  $fx = $script:Fx
  New-Item -ItemType Directory -Force -Path (Assert-ConformancePath -ConformanceHome $fx.H -Path $fx.H.StateDir) | Out-Null
  [IO.File]::WriteAllBytes((Assert-ConformancePath -ConformanceHome $fx.H -Path (Get-StLeasesPath)), [Text.UTF8Encoding]::new($false).GetBytes($Text))
}
# A live `ready` lease of the project on a platform, and a released one.
function New-StLive([string]$Platform = 'linux/arm64', [string]$Id = $script:StLeaseId) {
  New-PfLease -Project 'agentspace' -State ready -Platform $Platform -Expires (Get-PfAhead 30) -Id $Id
}
function New-StReleased([string]$Id = $script:StLeaseId) {
  New-PfLease -Project 'agentspace' -State released -Expires (Get-PfAhead 30) -Released (Get-PfAgo 1) -Id $Id
}
# The step of the stand-in aws that answers `ec2 wait`, and in doing so replaces the lease state file with the swap
# file (the released copy of the lease), before it exits.
function New-StSwapStep {
  $s = New-Step
  $s.moveFrom = Get-StSwapPath
  $s.moveTo = Get-StLeasesPath
  $s
}

# Runs one program once, with the case's environment, and gathers the facts Get-StProblems judges. $StateDir is the
# state folder the run is given (the harness's own when not named).
function Invoke-StRun {
  param([Parameter(Mandatory)][ValidateSet('Proxy', 'Operator')][string]$Program, [Parameter(Mandatory)][string[]]$Arguments, [hashtable]$Environment = @{}, [string]$StateDir = '')
  $fx = $script:Fx
  $t0 = [DateTime]::UtcNow
  $r = if ($Program -ceq 'Proxy') {
    Invoke-ConformanceProgram -Variable 'AGENTSPACE_SSH_PROXY_CMD' -ConformanceHome $fx.H -Arguments $Arguments -Environment ($fx.Env + $Environment) -TimeoutSeconds 120
  } else {
    Invoke-HostRun -Arguments $Arguments -Environment $Environment
  }
  $t1 = [DateTime]::UtcNow
  $aws = @(Get-AwsCalls)
  $stateFolder = if ($StateDir) { $StateDir } else { $fx.H.StateDir }
  $path = Get-StLogPath
  $exists = Test-Path -LiteralPath $path
  $isFolder = Test-Path -LiteralPath $path -PathType Container
  $bytes = $null
  if ($exists -and -not $isFolder) { $bytes = [IO.File]::ReadAllBytes($path) }
  @{
    TimedOut = [bool]$r.TimedOut; Exit = $r.ExitCode; Stdout = [string]$r.Stdout; Stderr = [string]$r.Stderr
    AwsCalls = $aws.Count
    Starts = @($aws | Where-Object { @($_.a).Count -ge 2 -and $_.a[0] -ceq 'ec2' -and $_.a[1] -ceq 'start-instances' }).Count
    Exists = $exists; IsFolder = $isFolder; Bytes = $bytes
    Children = $(if ($isFolder) { @(Get-ChildItem -LiteralPath $path -Force -ErrorAction SilentlyContinue).Count } else { 0 })
    StateLog = (Test-Path -LiteralPath (Join-Path $stateFolder 'start.log'))
    T0 = $t0; T1 = $t1; FirstImage = $script:StImage
  }
}
function Write-StResult([string]$Name, $Problems) {
  if ($Problems.Count -eq 0) { Write-ConformanceResult -Name $Name -Status PASS }
  else { Write-ConformanceResult -Name $Name -Status FAIL -Reason (ConvertTo-ConformanceMasked ($Problems -join '; ')) }
}
function Write-StError([string]$Name, $Err) {
  $why = ((ConvertTo-ConformanceMasked $Err.Exception.Message) -replace '[A-Za-z]:\\[^\s''"]*', '<path>' -replace '\s+', ' ')
  Write-ConformanceResult -Name $Name -Status FAIL -Reason "The check hit an error: $why at line $($Err.InvocationInfo.ScriptLineNumber)"
}

# Runs one program once and judges it. $Setup puts the case at its start (it calls Reset-StCase). $Extra, when
# given, is a scriptblock that returns more problems, for what only the case can see.
function Test-StCase {
  param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][ValidateSet('Proxy', 'Operator')][string]$Program,
    [Parameter(Mandatory)][string[]]$Arguments,
    [Parameter(Mandatory)][hashtable]$Want,
    [Parameter(Mandatory)][scriptblock]$Setup,
    [hashtable]$Environment = @{},
    [string]$StateDir = '',
    [scriptblock]$Extra = $null
  )
  $fx = $script:Fx
  try {
    if ($Program -ceq 'Proxy' -and -not $fx.Proxy) { Write-ConformanceResult -Name $Name -Status FAIL -Reason 'Neither AGENTSPACE_SSH_PROXY_CMD nor its default names a program'; return }
    & $Setup
    $facts = Invoke-StRun -Program $Program -Arguments $Arguments -Environment $Environment -StateDir $StateDir
    $p = [System.Collections.Generic.List[string]]::new()
    foreach ($m in @(Get-StProblems -Facts $facts -Want $Want)) { if ($m) { $p.Add([string]$m) } }
    if ($Extra) { foreach ($m in @(& $Extra $facts)) { if ($m) { $p.Add([string]$m) } } }
    Write-StResult $Name $p
  } catch { Write-StError $Name $_ }
}

# A run with start.log a folder, against the same run with none.
function Test-StFolderCase {
  param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][ValidateSet('Proxy', 'Operator')][string]$Program,
    [Parameter(Mandatory)][string[]]$Arguments,
    [Parameter(Mandatory)][scriptblock]$Setup,
    [hashtable]$Environment = @{}
  )
  $fx = $script:Fx
  try {
    if ($Program -ceq 'Proxy' -and -not $fx.Proxy) { Write-ConformanceResult -Name $Name -Status FAIL -Reason 'Neither AGENTSPACE_SSH_PROXY_CMD nor its default names a program'; return }
    & $Setup
    $base = Invoke-StRun -Program $Program -Arguments $Arguments -Environment $Environment
    & $Setup
    New-HomeFolder (Get-StLogPath)
    $facts = Invoke-StRun -Program $Program -Arguments $Arguments -Environment $Environment
    Write-StResult $Name @(Get-StFolderProblems -Base $base -Facts $facts)
  } catch { Write-StError $Name $_ }
}

# ============ The ProxyCommand and `up`: the host-commands stand-ins ============
Invoke-HostFile -FileName 'test-start-log.ps1' -Body {
  param($fx)
  $fx | Add-Member -NotePropertyName Proxy -NotePropertyValue (Get-ConformanceProgram -Variable 'AGENTSPACE_SSH_PROXY_CMD') -Force
  $sec = $script:StSec
  $proxyArg = @($script:StHostAlias)
  $leaseArg = @($script:StLeaseAlias)
  $amdArg = @($script:StAmdAlias)
  $upArg = @('up', '-Host', 'agentspace')
  $proxyLine = @{ Host = 'agentspace'; Program = $script:StProxyName; Alias = 'host'; Nested = 'no'; Starts = 1; Exit = 0; Forbid = @($script:StHostAlias, $script:StLeaseAlias, $script:StLeaseId) }
  $upLine = @{ Host = 'agentspace'; Program = $script:StOperatorName; Alias = '-'; Nested = 'no'; Starts = 1; Exit = 0; Forbid = @($script:StHostAlias, $script:StLeaseAlias, $script:StLeaseId) }
  $noLineProxy = { param($Exit, $Starts = 0) @{ NoFile = $true; Starts = $Starts; Exit = $Exit } }

  # ---- 1. The ProxyCommand starts a stopped host for a live lease ----
  Test-StCase -Name "${sec}: The ProxyCommand starts a stopped host reached by its host alias for a live lease: one line, program=agentspace-ssh-proxy, alias=host, nested=no (plants st1-proxy, st11-program, st12-state-dir, st14-above)" -Program Proxy -Arguments $proxyArg -Want $proxyLine -Setup {
    Reset-StCase 'stopped'
    Write-StLeases (Get-StLeasesPath) @(New-StLive)
  }
  Test-StCase -Name "${sec}: The ProxyCommand starts a stopped host reached by the lease's own alias: alias=lease, and neither that alias, the host alias nor the lease's ID is anywhere in the file (plants st1-proxy, st9-alias, st11-program, st12-state-dir, st14-above)" -Program Proxy -Arguments $leaseArg -Want (Merge-Scenario $proxyLine @{ Alias = 'lease' }) -Setup {
    Reset-StCase 'stopped'
    Write-StLeases (Get-StLeasesPath) @(New-StLive)
  }
  Test-StCase -Name "${sec}: The ProxyCommand with AGENTSPACE_NESTED set and not empty starts a stopped host with no lease state file: nested=yes (plants st1-proxy, st10-nested, st11-program, st12-state-dir, st14-above)" -Program Proxy -Arguments $proxyArg -Want (Merge-Scenario $proxyLine @{ Nested = 'yes' }) -Environment @{ AGENTSPACE_NESTED = '1' } -Setup {
    Reset-StCase 'stopped'
  }
  Test-StCase -Name "${sec}: AGENTSPACE_NESTED set and empty is not set: nested=no, and the live lease is read (plants st1-proxy, st11-program, st12-state-dir, st14-above)" -Program Proxy -Arguments $proxyArg -Want $proxyLine -Environment @{ AGENTSPACE_NESTED = '' } -Setup {
    Reset-StCase 'stopped'
    Write-StLeases (Get-StLeasesPath) @(New-StLive)
  }
  Test-StCase -Name "${sec}: A stopping host reached through the ProxyCommand for a live lease gets its one line, after the wait for it to stop (plants st1-proxy, st11-program, st12-state-dir, st14-above, st15-wait)" -Program Proxy -Arguments $proxyArg -Want $proxyLine -Setup {
    Reset-StCase 'stopping'
    Write-StLeases (Get-StLeasesPath) @(New-StLive)
  } -Extra {
    param($Facts)
    if (@(Get-AwsCalls | Where-Object { @($_.a).Count -ge 2 -and $_.a[0] -ceq 'ec2' -and $_.a[1] -ceq 'wait' }).Count -ne 1) { 'The wait for the host to stop was not run once, so the case does not show a stopping host' }
  }
  Test-StCase -Name "${sec}: A host on linux/amd64 reached through the ProxyCommand for a live lease of that platform: host= is agentspace.linux-amd64 (plants st1-proxy, st11-program, st12-state-dir, st14-above)" -Program Proxy -Arguments $amdArg -Want (Merge-Scenario $proxyLine @{ Host = 'agentspace.linux-amd64' }) -Setup {
    Reset-StCase 'stopped' -Platform 'linux/amd64' -Id $script:IdB
    Write-StLeases (Get-StLeasesPath) @(New-StLive -Platform 'linux/amd64')
  }

  # ---- 2. The ProxyCommand starts nothing: no line, and no start.log ----
  Test-StCase -Name "${sec}: A running host reached through the ProxyCommand with no lease is not started, so no line is written and no start.log is made (no plant: a control, which every plant leaves passing)" -Program Proxy -Arguments $proxyArg -Want (& $noLineProxy 0) -Setup {
    Reset-StCase 'running'
  }
  Test-StCase -Name "${sec}: A stopped host with no live lease is refused by the start gate, so no line is written and no start.log is made (plant st7-before-gate)" -Program Proxy -Arguments $proxyArg -Want (& $noLineProxy 1) -Setup {
    Reset-StCase 'stopped'
  }
  Test-StCase -Name "${sec}: A stopping host with no live lease is refused before the wait, so no line is written and no start.log is made (plant st15-wait)" -Program Proxy -Arguments $proxyArg -Want (& $noLineProxy 1) -Setup {
    Reset-StCase 'stopping'
  }
  Test-StCase -Name "${sec}: AGENTSPACE_NO_START set refuses a stopped host that has a live lease, so no line is written and no start.log is made (plant st7-before-gate)" -Program Proxy -Arguments $proxyArg -Want (& $noLineProxy 1) -Environment @{ AGENTSPACE_NO_START = '1' } -Setup {
    Reset-StCase 'stopped'
    Write-StLeases (Get-StLeasesPath) @(New-StLive)
  }
  Test-StCase -Name "${sec}: A lease state file that is not valid refuses a stopped host, so no line is written and no start.log is made (plant st7-before-gate)" -Program Proxy -Arguments $proxyArg -Want (& $noLineProxy 1) -Setup {
    Reset-StCase 'stopped'
    Write-StLeasesText '{ this is not a lease state file'
  }
  Test-StCase -Name "${sec}: A lease released while the wait for a stopping host runs refuses the start after the wait, so no line is written and no start.log is made (plants st7-before-gate, st15-wait)" -Program Proxy -Arguments $proxyArg -Want (& $noLineProxy 1) -Setup {
    Reset-StCase 'stopping' -Extra @{ 'ec2 wait' = @(New-StSwapStep) }
    Write-StLeases (Get-StLeasesPath) @(New-StLive)
    Write-StLeases (Get-StSwapPath) @(New-StReleased)
  } -Extra {
    param($Facts)
    if (@(Get-AwsCalls | Where-Object { @($_.a).Count -ge 2 -and $_.a[0] -ceq 'ec2' -and $_.a[1] -ceq 'wait' }).Count -ne 1) { 'The wait for the host to stop was not run once, so the lease was never released during it' }
  }

  # ---- 3. `up` starts a stopped host ----
  Test-StCase -Name "${sec}: agentspace-operator up -Host starts a stopped host: one line, program=agentspace-operator, alias=-, nested=no (plants st2-up, st12-state-dir, st14-above)" -Program Operator -Arguments $upArg -Want $upLine -Setup {
    Reset-StCase 'stopped'
  }
  Test-StCase -Name "${sec}: agentspace-operator up -Host with AGENTSPACE_NESTED set starts a stopped host: nested=yes (plants st2-up, st10-nested, st12-state-dir, st14-above)" -Program Operator -Arguments $upArg -Want (Merge-Scenario $upLine @{ Nested = 'yes' }) -Environment @{ AGENTSPACE_NESTED = '1' } -Setup {
    Reset-StCase 'stopped'
  }
  Test-StCase -Name "${sec}: agentspace-operator up -Host of a stopping host gets its one line, after the wait (plants st2-up, st12-state-dir, st14-above, st15-wait)" -Program Operator -Arguments $upArg -Want $upLine -Setup {
    Reset-StCase 'stopping'
  } -Extra {
    param($Facts)
    if (@(Get-AwsCalls | Where-Object { @($_.a).Count -ge 2 -and $_.a[0] -ceq 'ec2' -and $_.a[1] -ceq 'wait' }).Count -ne 1) { 'The wait for the host to stop was not run once, so the case does not show a stopping host' }
  }
  Test-StCase -Name "${sec}: agentspace-operator up -Host -Platform linux/amd64 starts that platform's host: host= is agentspace.linux-amd64 (plants st2-up, st12-state-dir, st14-above)" -Program Operator -Arguments @('up', '-Host', 'agentspace', '-Platform', 'linux/amd64') -Want (Merge-Scenario $upLine @{ Host = 'agentspace.linux-amd64' }) -Setup {
    Reset-StCase 'stopped' -Platform 'linux/amd64' -Id $script:IdB
  }
  Test-StCase -Name "${sec}: A start-instances that fails still leaves its line, written before the call, and the run fails (plants st2-up, st12-state-dir, st14-above)" -Program Operator -Arguments $upArg -Want (Merge-Scenario $upLine @{ Exit = 'failed'; Starts = $null; StartsMin = 1 }) -Setup {
    Reset-StCase 'stopped' -Extra @{ 'ec2 start-instances' = @(New-Step '' 'An error occurred (InsufficientInstanceCapacity) when calling the StartInstances operation: made-up' 254) }
  }
  Test-StCase -Name "${sec}: With AGENTSPACE_STATE_DIR set to another folder the line is in the home's .agentspace folder and none is in the state folder (plants st2-up, st12-state-dir, st14-above)" -Program Operator -Arguments $upArg -Want $upLine -StateDir (Join-Path $fx.H.Root 'other-state') -Environment @{ AGENTSPACE_STATE_DIR = (Join-Path $fx.H.Root 'other-state') } -Setup {
    Reset-StCase 'stopped'
    New-HomeFolder (Join-Path $script:Fx.H.Root 'other-state')
  }

  # ---- 4. `up` starts nothing ----
  Test-StCase -Name "${sec}: agentspace-operator up -Host of a running host starts nothing, so no line is written and no start.log is made (no plant: a control, which every plant leaves passing)" -Program Operator -Arguments $upArg -Want (& $noLineProxy 0) -Setup {
    Reset-StCase 'running'
  }
  Test-StCase -Name "${sec}: agentspace-operator up -Host of a stopped host whose provision.lock is held is refused, so no line is written and no start.log is made (no plant: no planned plant touches the refusal, which comes before the start gate)" -Program Operator -Arguments $upArg -Want (& $noLineProxy 1) -Setup {
    Reset-StCase 'stopped'
    Hold-ProvisionLock 'agentspace'
  }

  # ---- 6. start.log is a folder ----
  Test-StFolderCase -Name "${sec}: With start.log a folder the ProxyCommand still starts the host, with the same exit code and streams as with none, and the folder stays a folder (plant st8-fails-start)" -Program Proxy -Arguments $proxyArg -Setup {
    Reset-StCase 'stopped'
    Write-StLeases (Get-StLeasesPath) @(New-StLive)
  }
  Test-StFolderCase -Name "${sec}: With start.log a folder agentspace-operator up -Host still starts the host, with the same exit code and streams as with none, and the folder stays a folder (plant st8-fails-start)" -Program Operator -Arguments $upArg -Setup {
    Reset-StCase 'stopped'
  }
}

# ============ A provisioning run, `sync` and `bootstrap`: the host-provision stand-ins ============

# Gathers a run's facts in a host-provision home, as Invoke-StRun does in the other framework.
function Get-StHpFacts($H, $S, $Run, [DateTime]$T0, [DateTime]$T1) {
  $calls = @(Get-HpCalls $S)
  $aws = @($calls | Where-Object { $_['kind'] -ceq 'aws' })
  $path = Join-Path $H.UserProfile '.agentspace\start.log'
  $exists = Test-Path -LiteralPath $path
  $isFolder = Test-Path -LiteralPath $path -PathType Container
  $bytes = $null
  if ($exists -and -not $isFolder) { $bytes = [IO.File]::ReadAllBytes($path) }
  @{
    TimedOut = [bool]$Run.TimedOut; Exit = $Run.ExitCode
    AwsCalls = $aws.Count
    Starts = @($aws | Where-Object { (($_['a'] | Select-Object -First 2) -join ' ') -ceq 'ec2 start-instances' }).Count
    Exists = $exists; IsFolder = $isFolder; Bytes = $bytes
    StateLog = (Test-Path -LiteralPath (Join-Path $H.StateDir 'start.log'))
    T0 = $T0; T1 = $T1; FirstImage = $script:StImage
  }
}
$script:StHpLine = @{ Host = 'agentspace'; Program = $script:StOperatorName; Alias = '-'; Nested = 'no'; StartsMin = 1; Exit = 0; Forbid = @($script:StHostAlias, $script:StLeaseAlias, $script:StLeaseId) }
# A home of a ready host, as the provisioning runs of this lane seed it.
function Initialize-StHpHome($H, $S, [hashtable]$Aws) {
  Initialize-HpHome -H $H -HostsText (Get-HpHostsText -BoxId $script:HpBoxId -Records @(New-HpRecord 'agentspace' 'ready' $script:HpHostId '2026-01-01T00:00:00Z'))
  New-HpClaudeMd $H
  Set-HpScenario -H $H -S $S -LockProject 'agentspace' -Scenario @{ aws = $Aws; rules = @() }
}
function Get-StHpAws([string[]]$States = @('running')) {
  $aws = Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId -Exists
  $aws['ec2 describe-instances'] = @($States | ForEach-Object { New-HpDescribe $_ })
  $aws
}
function Remove-StHpLog($H) {
  $f = Join-Path $H.UserProfile '.agentspace\start.log'
  if (Test-Path -LiteralPath $f) { Remove-Item -LiteralPath (Assert-ConformancePath -ConformanceHome $H -Path $f) -Recurse -Force }
}
# One run of $Arguments in a fresh home, judged against $Want.
function Test-StHpCase {
  param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string[]]$Arguments, [Parameter(Mandatory)][hashtable]$Want, [Parameter(Mandatory)][string[]]$States, [switch]$NewHost)
  Invoke-HpInHome -Name $Name -Body {
    param($h, $s)
    if ($NewHost) {
      Initialize-HpHome -H $h -HostsText (Get-HpHostsText -BoxId $script:HpBoxId)
      Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-HpHostAws -Project 'agentspace' -Id $script:HpHostId); rules = @() }
    } else {
      Initialize-StHpHome $h $s (Get-StHpAws $States)
    }
    $t0 = [DateTime]::UtcNow
    $r = Invoke-HpOperator -H $h -S $s -Arguments $Arguments
    $t1 = [DateTime]::UtcNow
    $facts = Get-StHpFacts $h $s $r $t0 $t1
    $p = [System.Collections.Generic.List[string]]::new()
    foreach ($m in @(Get-StProblems -Facts $facts -Want $Want)) { if ($m) { $p.Add([string]$m) } }
    Write-StResult $Name $p
  }
}
$secSt = $script:StSec

# The first answer is that of the read before the deploy (D252 A6), and the next two are the start step's.
Test-StHpCase -Name "${secSt}: A provisioning run on a stopped host gets one line for step 5's start: program=agentspace-operator, alias=-, nested=no, as many lines as ec2 start-instances calls (plants st3-provision, st12-state-dir, st14-above)" -Arguments @('provision', '-Host', 'agentspace') -Want $script:StHpLine -States @('stopped', 'stopped', 'running')

# A quick start: a second run on the home the first left, when the first recorded its fingerprint.
$script:StQuickName = "${secSt}: A quick start gets one line for its start, as many lines as ec2 start-instances calls (plants st4-quick, st12-state-dir, st14-above)"
Invoke-HpInHome -Name $script:StQuickName -Body {
  param($h, $s)
  Initialize-StHpHome $h $s (Get-StHpAws @('running'))
  $first = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
  $p = [System.Collections.Generic.List[string]]::new()
  $hostsText = if (Test-Path -LiteralPath (Get-HpHostsFile $h)) { [IO.File]::ReadAllText((Get-HpHostsFile $h)) } else { '' }
  if ($first.TimedOut -or $first.ExitCode -ne 0) { $p.Add('The first run, a full run on a running host, did not exit 0, so the case cannot make a quick start') }
  elseif ($hostsText -cnotmatch '"full_run_at":"[^"]*","fingerprint":\{') { $p.Add('The first run recorded no full_run_at and fingerprint, so the case cannot make a quick start') }
  else {
    Remove-StHpLog $h
    Set-HpScenario -H $h -S $s -LockProject 'agentspace' -Scenario @{ aws = (Get-StHpAws @('stopped', 'running')); rules = @() }
    $t0 = [DateTime]::UtcNow
    $r = Invoke-HpOperator -H $h -S $s -Arguments @('provision', '-Host', 'agentspace')
    $t1 = [DateTime]::UtcNow
    $facts = Get-StHpFacts $h $s $r $t0 $t1
    foreach ($m in @(Get-StProblems -Facts $facts -Want $script:StHpLine)) { if ($m) { $p.Add([string]$m) } }
    $log = Read-HpLog $h 'agentspace'
    if (@($log.Lines | Where-Object { $_.Step -ceq 'quick' -and $_.Outcome -ceq 'begun' }).Count -lt 1) { $p.Add('The second run made no quick start (its provision log has no quick begun line), so the case shows nothing') }
  }
  Write-StResult $script:StQuickName $p
}

Test-StHpCase -Name "${secSt}: sync -Host on a stopped host gets a line for each start it makes, as many lines as ec2 start-instances calls (plants st5-sync, st12-state-dir, st14-above)" -Arguments @('sync', '-Host', 'agentspace') -Want $script:StHpLine -States @('stopped', 'running')
Test-StHpCase -Name "${secSt}: bootstrap -Host on a stopped host gets a line for each start it makes, as many lines as ec2 start-instances calls (plants st5-sync, st12-state-dir, st14-above)" -Arguments @('bootstrap', '-Host', 'agentspace') -Want $script:StHpLine -States @('stopped', 'running')

# Runs that start nothing: no line and no start.log.
$script:StHpNone = @{ NoFile = $true; Starts = 0; Exit = 0 }
Test-StHpCase -Name "${secSt}: A provisioning run on a running host starts nothing, so no line is written and no start.log is made (no plant: a control, which every plant leaves passing)" -Arguments @('provision', '-Host', 'agentspace') -Want $script:StHpNone -States @('running')
Test-StHpCase -Name "${secSt}: A provisioning run that makes a new host asks for no start: CloudFormation starts the instance, so no line is written and no start.log is made (no plant: the start is CloudFormation's and no planned plant puts a line there)" -Arguments @('provision', '-Host', 'agentspace') -Want $script:StHpNone -States @('running') -NewHost

Exit-ConformanceRun
